//! Operation `sweepSchedule {scheduled}`: the module's schedule for the sweep, run by the kernel
//! every [`SWEEP_EVERY_MINUTES`] minutes (`FREQ=MINUTELY;INTERVAL=15`) as the module's first
//! carrier, `system`, in one order. It goes through the same steps as a clerk's `sweepRecords`
//! ([`sweep_step`]), from a cursor it keeps in the module's own state object (`dms:SweepState`
//! in the work room), and needs no operator's job and no person.
//!
//! **Idle runs write nothing.** Many tenants share one machine: a run that finds nothing to write
//! reads the state and one page per part of the sweep, and writes nothing, the state included.
//! The state is written only by a run that writes or passes over an item, or whose cursor moved
//! (a scan that ran out of its budget in the middle of a large stock). After its last write a run
//! looks on without writing ([`StepHow::Peek`]) until the next item that needs a write or the end
//! of the pass, so that the cursor it stores is where the next run has work, or empty at the end
//! of a pass; an idle run then starts at the beginning and ends there, unchanged. A tenant
//! without the state object gets it from its first run that writes.
//!
//! **A lock on one item.** A step writes at most one item, and a refused write fails the whole
//! run: the kernel has no savepoints. The kernel's scheduler treats `lock.held` as a passing
//! conflict: the run writes nothing, counts nothing (no notice, no rest), and the occurrence stays
//! open; each scheduler pass (every 20 s or so) tries it again, with the same `scheduled` time,
//! until the next occurrence is due. The run passes the kernel's own `lock.held` on, and tells how
//! often the occurrence was tried by its lateness, the time now less `scheduled`:
//!
//! * less than a minute late: up to [`SWEEP_MAX_WRITES`] writes; each further minute halves them
//!   (16, 8, 4, 2), and from minute 5 one write: a run that failed at a later item comes through
//!   with the items before it within the occurrence, whatever the position of the locked item;
//! * from minute 7: the first item from the cursor that needs a write is passed over (`skipped`,
//!   the one the tries before failed at), then up to [`SWEEP_WRITES_AFTER_SKIP`] items are written;
//! * from minute 10 ([`SWEEP_SKIP_PAGE_AFTER_SECONDS`]): every item of the first page from the
//!   cursor that needs a write is passed over, nothing is written, and the cursor moves past that
//!   page: several locks in a row never hold the sweep up for longer than one occurrence.
//!
//! Items passed over come back in the next pass. So a lock costs at most one occurrence (7 to 10
//! minutes) and never stops the sweep; the items after it are reached. A
//! fresh occurrence after a quiet stretch is on time and writes in full. A run after the
//! scheduler itself was down, or held up by many tenants, may be late without having failed: it
//! writes less, or passes over one page, whose items come back in the next pass. An on-demand run
//! (`scheduled` now) is on time; a `scheduled` in the future counts as on time.
//!
//! **Budget.** A run looks at most [`SWEEP_MAX_STEPS`] pages and ends after [`SWEEP_RUN_MILLIS`]
//! milliseconds once it has made one step (well inside the kernel's limit for an order of module
//! code). An item whose read fails (other than not found) is passed over and named in `skipped`
//! in every mode, so that it fails no run; it comes back in the next pass. A failure the kernel
//! counts (another refused write, a page that cannot be read) gives the tenant administrators a
//! notice, and after three in a row the schedule rests until resumed. A clerk's `sweepRecords`
//! stays as it is, with its own cursor.

use serde_json::{Value, json};

use crate::retry::{StepHow, SweepError, SweepStep, sweep_step, valid_cursor};
use crate::time::parse_rfc3339;
use crate::view::attribute;
use crate::{Host, SWEEP_STATE, WORK_ROOM, error};

/// Minutes between two runs; the module declares the schedule with the same interval.
pub const SWEEP_EVERY_MINUTES: i64 = 15;
/// The rule of the schedule in `module.ts`.
pub const SWEEP_RRULE: &str = "FREQ=MINUTELY;INTERVAL=15";
/// Items written at most per run.
pub const SWEEP_MAX_WRITES: u64 = 32;
/// Lateness of the occurrence from which a run writes one item only.
pub const SWEEP_ONE_AFTER_SECONDS: i64 = 300;
/// Lateness from which a run passes over the first item that needs a write.
pub const SWEEP_SKIP_AFTER_SECONDS: i64 = 420;
/// Items written after the one passed over.
pub const SWEEP_WRITES_AFTER_SKIP: u64 = 4;
/// Lateness from which a run passes over a page and writes nothing.
pub const SWEEP_SKIP_PAGE_AFTER_SECONDS: i64 = 600;
/// Seconds after the end of a full pass (every part) before the next one starts; runs in between
/// look only at the documents with the mark of new content.
pub const SWEEP_FULL_PASS_SECONDS: i64 = 86_400 - 15 * 60;
/// The cursor of a pass that looks only at the documents with the mark of new content.
const PENDING_START: &str = "pending:";
/// The value of the state with the lateness handed on.
const CARRIED: &str = "carriedLateness";
/// The value of the state that tells a stored cursor belongs to a full pass.
const FULL_PASS: &str = "fullPass";
/// Pages looked at most per run.
pub const SWEEP_MAX_STEPS: u64 = 40;
/// The time budget of a run, in milliseconds, where the host has a clock.
pub const SWEEP_RUN_MILLIS: u64 = 2_000;

/// How a run goes, from the lateness of its occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Up to this many writes.
    Write(u64),
    /// Pass over the first item that needs a write, then up to this many writes.
    SkipThen(u64),
    /// Pass over the items of the first page that need a write, write nothing.
    SkipPage,
}

/// The mode of a run `late_seconds` after its occurrence was due (negative: on time).
pub fn mode(late_seconds: i64) -> Mode {
    let late = late_seconds.max(0);
    if late >= SWEEP_SKIP_PAGE_AFTER_SECONDS {
        Mode::SkipPage
    } else if late >= SWEEP_SKIP_AFTER_SECONDS {
        Mode::SkipThen(SWEEP_WRITES_AFTER_SKIP)
    } else if late >= SWEEP_ONE_AFTER_SECONDS {
        Mode::Write(1)
    } else {
        Mode::Write((SWEEP_MAX_WRITES >> (late / 60)).max(1))
    }
}

/// `sweepSchedule {scheduled} -> {deleted, …, steps, writes, mode, skipped?, passEnded?, next?}`
/// (see the module documentation above); `now` is the time of the run. Only the module's carrier
/// runs it: the kernel's scheduler, or a tenant administrator's on-demand run of the schedule in a
/// development tenant, both as the carrier; anyone else is refused (`rights.denied`) and uses
/// `sweepRecords`.
pub fn sweep_schedule(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    if caller.me()? != system.me()? {
        return Err(error(
            "rights.denied",
            "the sweep's schedule runs as the module's carrier only",
            json!({ "hint": "call sweepRecords as a clerk in the module room instead" }),
        ));
    }
    let scheduled = params.get("scheduled").and_then(Value::as_str).unwrap_or("");
    let Some((due, _)) = parse_rfc3339(scheduled) else {
        return Err(error(
            "dms.bad_params",
            "the schedule needs the time of its occurrence",
            json!({ "param": "scheduled", "hint": "the kernel passes scheduled to every run of a schedule" }),
        ));
    };
    let own_late = parse_rfc3339(now).map_or(0, |(n, _)| n - due).max(0);
    let state = read_state(system)?;
    let value = |k: &str| state.as_ref().and_then(|(_, v)| v.get(k));
    // the lateness an earlier occurrence reached before it came through by writing less: the item
    // after its last write is the one its tries failed at, so this run goes on from there
    let carry = value(CARRIED).and_then(Value::as_i64).unwrap_or(0).max(0);
    let late = own_late + carry;
    let mode = mode(late);
    let stored = value("cursor")
        .and_then(Value::as_str)
        .filter(|c| valid_cursor(c))
        .map(String::from);
    let now_secs = parse_rfc3339(now).map_or(due, |(n, _)| n);
    // a full pass is due when none ended in the last day (or ever)
    let full_due = value("passEndedAt")
        .and_then(Value::as_str)
        .and_then(parse_rfc3339)
        .is_none_or(|(e, _)| now_secs - e >= SWEEP_FULL_PASS_SECONDS);
    // a pass under way goes on where it stopped; otherwise a full pass when due, else only the
    // documents with the mark of new content (one query)
    let full = match &stored {
        Some(_) => value(FULL_PASS).and_then(Value::as_bool) == Some(true),
        None => full_due,
    };
    let start = stored.clone().or_else(|| (!full).then(|| PENDING_START.to_string()));
    let mut cursor = start.clone();
    let mut held_up = false;

    let began = system.millis();
    let late_run = || began.is_some_and(|b| system.millis().is_some_and(|n| n.saturating_sub(b) >= SWEEP_RUN_MILLIS));
    let budget = match mode {
        Mode::Write(n) | Mode::SkipThen(n) => n,
        Mode::SkipPage => 0,
    };
    let mut total = SweepStep::default();
    let mut steps = 0u64;
    let mut writes = 0u64;
    let mut skipped: Vec<String> = vec![];
    let mut pass_ended = false;
    while steps < SWEEP_MAX_STEPS && !(steps > 0 && late_run()) {
        let how = match mode {
            Mode::SkipPage if skipped.is_empty() => StepHow::SkipPage,
            Mode::SkipThen(_) if skipped.is_empty() => StepHow::Skip,
            Mode::Write(_) | Mode::SkipThen(_) if writes < budget => StepHow::Write,
            _ => StepHow::Peek,
        };
        let step = match sweep_step(system, cursor.as_deref(), how, true) {
            Ok(s) => s,
            // the kernel's own error: a lock or a newer version is a passing conflict for it
            Err(SweepError::Write { error, .. }) | Err(SweepError::Other(error)) => return Err(error),
        };
        steps += 1;
        if step.found.is_some() {
            // work for the next run: the cursor stays where this step began
            held_up = writes >= budget && budget < SWEEP_MAX_WRITES;
            break;
        }
        total.add(&step);
        if step.wrote {
            writes += 1;
        }
        skipped.extend(step.skipped.iter().cloned());
        cursor = step.next.clone();
        if cursor.is_none() {
            pass_ended = true;
            break;
        }
    }

    // a run that came through by writing less while late (tries of this occurrence failed) hands
    // its lateness on, so that the item it stopped before keeps its escalation
    let new_carry = if own_late >= 60 && matches!(mode, Mode::Write(_)) && held_up {
        late
    } else {
        0
    };
    // a pass of the marked documents that found work at its start stores no cursor: it starts
    // there anyway
    let cursor_after = cursor.clone().filter(|c| full || stored.is_some() || c != PENDING_START);
    let full_ended = pass_ended && full;
    // written only when something changed: an idle run writes nothing (a full pass records its
    // end, once a day)
    if writes > 0 || !skipped.is_empty() || cursor_after != stored || new_carry != carry || full_ended {
        let mut values = json!({
            "cursor": cursor_after,
            "ranAt": now,
            CARRIED: if new_carry > 0 { json!(new_carry) } else { Value::Null },
            FULL_PASS: if full && cursor_after.is_some() { json!(true) } else { Value::Null },
        });
        if full_ended {
            values["passEndedAt"] = json!(now);
        }
        if state.is_none() {
            // a create names no empty values
            if let Some(m) = values.as_object_mut() {
                m.retain(|_, v| !v.is_null());
            }
        }
        let op = match &state {
            Some((id, _)) => json!({ "op": "update", "id": id, "types": { SWEEP_STATE: values } }),
            None => json!({ "op": "create", "ref": "state", "room": WORK_ROOM, "types": { SWEEP_STATE: values } }),
        };
        system.order(&json!([op]))?;
    }

    let mut out = total.counts();
    out["steps"] = json!(steps);
    out["writes"] = json!(writes);
    out["mode"] = match mode {
        Mode::Write(n) => json!({ "writes": n }),
        Mode::SkipThen(n) => json!({ "skipFirst": true, "writes": n }),
        Mode::SkipPage => json!("skipPage"),
    };
    if !skipped.is_empty() {
        out["skipped"] = json!(skipped);
    }
    if pass_ended {
        out["passEnded"] = json!(true);
    }
    out["full"] = json!(full);
    if new_carry > 0 {
        out[CARRIED] = json!(new_carry);
    }
    if let Some(c) = cursor {
        out["next"] = json!(c);
    }
    Ok(out)
}

/// The state object's id and values.
type State = (String, serde_json::Map<String, Value>);

/// The state object of the sweep, with its values, as the carrier reads it (the first by id, should
/// there be more).
fn read_state(system: &dyn Host) -> Result<Option<State>, String> {
    let page = system.query(SWEEP_STATE, &json!({ "limit": 1 }))?;
    let Some(item) = page.get("items").and_then(Value::as_array).and_then(|a| a.first()) else {
        return Ok(None);
    };
    let Some(id) = item.get("id").and_then(Value::as_str) else {
        return Ok(None);
    };
    let values = ["cursor", "ranAt", "passEndedAt", CARRIED, FULL_PASS]
        .iter()
        .filter_map(|k| attribute(item, SWEEP_STATE, k).map(|v| (k.to_string(), v.clone())))
        .collect();
    Ok(Some((id.to_string(), values)))
}
