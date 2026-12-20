//! Operation `sweepSchedule {scheduled}`: the module's schedule for the sweep, run by the kernel
//! every [`SWEEP_EVERY_MINUTES`] minutes (`FREQ=MINUTELY;INTERVAL=15`) as the module's first
//! carrier, `system`, in one order. It goes through the same steps as a clerk's `sweepRecords`
//! ([`sweep_step`]), from a cursor it keeps in the module's own state object (`dms:SweepState`
//! in the work room), and needs no operator's job and no person.
//!
//! **A lock on one item.** A step writes at most one item, and a refused write fails the whole run:
//! the kernel has no savepoints, and a run that meets a lock (`lock.held`, a passing conflict)
//! writes nothing, its state included, and counts nothing; the kernel tries the occurrence again
//! while it is due. The run cannot count its own failures, so it reads them from the time of the
//! last run that came through (`ranAt`, the `scheduled` time of that run), compared with its own
//! `scheduled` time:
//!
//! * the previous occurrence came through (the gap is at most one and a half intervals): up to
//!   twice the writes of that run ([`SWEEP_MAX_WRITES`] at most);
//! * one occurrence in between failed: one write, the first item from the cursor: a run with many
//!   writes that failed at a later item comes through this way and moves the cursor on, one item
//!   at a time, then doubling again;
//! * two or more failed in between: the run passes over the first item from the cursor that needs
//!   a write (`skipped`, the item the earlier runs failed at, once all before it came through),
//!   writes nothing else, and stores the cursor past it. The item comes back in the next full pass.
//!
//! So a lock held for good costs at most a few occurrences (about 45 minutes) and never stops the
//! sweep: documents after the locked item are reached. A first run only creates the state object
//! (a run that met a lock before it existed could not tell its failures). The time a run got
//! through is its `scheduled` time, which the kernel keeps for every try of an occurrence; a long
//! pause of the scheduler reads like failed occurrences and costs one item passed over.
//!
//! **Budget.** A run looks at most [`SWEEP_MAX_STEPS`] pages, writes at most its budget of items,
//! ends after [`SWEEP_RUN_MILLIS`] milliseconds once it has made one step (well inside the
//! kernel's limit for an order of module code), and ends at the end of a pass (`passEndedAt`); the
//! next run starts a new pass. A clerk's `sweepRecords` stays as it is, with its own cursor.

use serde_json::{Value, json};

use crate::retry::{SweepError, SweepStep, sweep_step, valid_cursor};
use crate::time::parse_rfc3339;
use crate::view::attribute;
use crate::{Host, SWEEP_STATE, WORK_ROOM, error};

/// Minutes between two runs; the module declares the schedule with the same interval.
pub const SWEEP_EVERY_MINUTES: i64 = 15;
/// The rule of the schedule in `module.ts`.
pub const SWEEP_RRULE: &str = "FREQ=MINUTELY;INTERVAL=15";
/// Items written at most per run.
pub const SWEEP_MAX_WRITES: u64 = 32;
/// Pages looked at most per run.
pub const SWEEP_MAX_STEPS: u64 = 40;
/// The time budget of a run, in milliseconds, where the host has a clock.
pub const SWEEP_RUN_MILLIS: u64 = 4_000;

/// How a run goes, from the gap since the last run that came through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Up to this many writes.
    Write(u64),
    /// Pass over the first item that needs a write, write nothing.
    Skip,
}

/// The mode of a run `gap_seconds` after the last run that came through, which wrote up to
/// `last_writes` items.
pub fn mode(gap_seconds: i64, last_writes: u64) -> Mode {
    let interval = SWEEP_EVERY_MINUTES * 60;
    // half intervals, so that a run a little late is still on time
    if gap_seconds * 2 <= interval * 3 {
        Mode::Write((last_writes.max(1) * 2).min(SWEEP_MAX_WRITES))
    } else if gap_seconds * 2 <= interval * 5 {
        Mode::Write(1)
    } else {
        Mode::Skip
    }
}

/// `sweepSchedule {scheduled} -> {deleted, …, steps, writes, mode, skipped?, passEnded?, next?}`
/// (see the module documentation above). Only the module's carrier runs it: the kernel's
/// scheduler, or a tenant administrator's on-demand run of the schedule in a development tenant,
/// both as the carrier; anyone else is refused (`rights.denied`) and uses `sweepRecords`.
pub fn sweep_schedule(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    if caller.me()? != system.me()? {
        return Err(error(
            "rights.denied",
            "the sweep's schedule runs as the module's carrier only",
            json!({ "hint": "call sweepRecords as a clerk in the module room instead" }),
        ));
    }
    let scheduled = params.get("scheduled").and_then(Value::as_str).unwrap_or("");
    let Some((now, _)) = parse_rfc3339(scheduled) else {
        return Err(error(
            "dms.bad_params",
            "the schedule needs the time of its occurrence",
            json!({ "param": "scheduled", "hint": "the kernel passes scheduled to every run of a schedule" }),
        ));
    };
    let Some((state, values)) = read_state(system)? else {
        // the first run: only the state object
        system.order(&json!([{ "op": "create", "ref": "state", "room": WORK_ROOM,
            "types": { SWEEP_STATE: { "ranAt": scheduled, "writes": 1 } } }]))?;
        return Ok(json!({ "started": true }));
    };
    let ran_at = values.get("ranAt").and_then(Value::as_str).and_then(parse_rfc3339).map(|(s, _)| s);
    let last_writes = values.get("writes").and_then(Value::as_u64).unwrap_or(1);
    let mode = match ran_at {
        Some(r) => mode(now - r, last_writes),
        None => Mode::Write(1),
    };
    let mut cursor = values
        .get("cursor")
        .and_then(Value::as_str)
        .filter(|c| valid_cursor(c))
        .map(String::from);

    let began = system.millis();
    let late = || began.is_some_and(|b| system.millis().is_some_and(|n| n.saturating_sub(b) >= SWEEP_RUN_MILLIS));
    let budget = match mode {
        Mode::Write(n) => n,
        Mode::Skip => 0,
    };
    let mut total = SweepStep::default();
    let mut steps = 0u64;
    let mut writes = 0u64;
    let mut skipped = None;
    let mut pass_ended = false;
    while steps < SWEEP_MAX_STEPS && !(steps > 0 && late()) {
        let step = match sweep_step(system, cursor.as_deref(), mode == Mode::Skip) {
            Ok(s) => s,
            // the kernel's own error: a lock or a newer version is a passing conflict for it
            Err(SweepError::Write { error, .. }) | Err(SweepError::Other(error)) => return Err(error),
        };
        steps += 1;
        total.add(&step);
        if step.wrote {
            writes += 1;
        }
        cursor = step.next.clone();
        if step.skipped.is_some() {
            skipped = step.skipped;
            break;
        }
        if cursor.is_none() {
            pass_ended = true;
            break;
        }
        if mode != Mode::Skip && writes >= budget {
            break;
        }
    }

    let mut values = json!({ "cursor": cursor, "ranAt": scheduled, "writes": budget.max(1) });
    if pass_ended {
        values["passEndedAt"] = json!(scheduled);
    }
    system.order(&json!([{ "op": "update", "id": state, "types": { SWEEP_STATE: values } }]))?;

    let mut out = total.counts();
    out["steps"] = json!(steps);
    out["writes"] = json!(writes);
    out["mode"] = match mode {
        Mode::Write(n) => json!({ "writes": n }),
        Mode::Skip => json!("skip"),
    };
    if let Some(s) = skipped {
        out["skipped"] = json!(s);
    }
    if pass_ended {
        out["passEnded"] = json!(true);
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
    let values = ["cursor", "ranAt", "writes", "passEndedAt"]
        .iter()
        .filter_map(|k| attribute(item, SWEEP_STATE, k).map(|v| (k.to_string(), v.clone())))
        .collect();
    Ok(Some((id.to_string(), values)))
}
