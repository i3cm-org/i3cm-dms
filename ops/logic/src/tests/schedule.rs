use serde_json::{Value, json};

use super::fake::{Fake, ID, atomically};
use crate::schedule::{Mode, SWEEP_EVERY_MINUTES, SWEEP_MAX_WRITES, SWEEP_RRULE, mode};
use crate::{SWEEP_STATE, error, sweep_schedule};

const RR: &str = "dms:RenderRecord";
const STATE: &str = "sweep-state";

fn at(minutes: i64) -> String {
    crate::time::rfc3339((1_797_760_800 + minutes * 60) as u64)
}

/// A rendering record whose document is gone.
fn orphan(id: &str) -> Value {
    json!({ "id": id, "types": [{ "type": RR }], "parts": [{ "type": RR, "attributes": { "documentId": format!("gone-{id}") } }], "references": {} })
}

/// The carrier with three records whose documents are gone, the state of the sweep after a run at
/// minute 0, and its orders applied (deleted records leave the answers).
fn sweeper() -> Fake {
    let mut f = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }] }));
    let state = json!({ "id": STATE, "types": [{ "type": SWEEP_STATE }],
                        "parts": [{ "type": SWEEP_STATE, "attributes": { "ranAt": at(0), "writes": 1 } }] });
    for v in [orphan("r1"), orphan("r2"), orphan("r3"), state] {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    f.rooms = json!({ "dms": "r-dms", "dms-work": "r-work" });
    f.typed_queries = true;
    f.live = true;
    f
}

/// A run at `minute`, as the kernel runs it: one order, taken back whole when it fails.
fn run(f: &Fake, minute: i64) -> Result<Value, String> {
    let before = f.state.borrow().clone();
    let out = atomically(&[f], || sweep_schedule(f, f, &json!({ "scheduled": at(minute) })));
    if out.is_err() {
        *f.state.borrow_mut() = before;
    }
    out
}

fn gone(f: &Fake, id: &str) -> bool {
    f.state.borrow().get(id).is_some_and(Value::is_null)
}

fn error_id(e: &str) -> String {
    crate::error_id(e).unwrap_or_default()
}

/// The mode follows the gap since the last run that came through: on time up to twice the writes,
/// one occurrence failed in between one write, two or more a pass over the first item.
#[test]
fn the_mode_follows_the_failed_occurrences() {
    let i = SWEEP_EVERY_MINUTES * 60;
    assert_eq!(mode(i, 1), Mode::Write(2));
    assert_eq!(mode(i + i / 2, 4), Mode::Write(8));
    assert_eq!(mode(i, SWEEP_MAX_WRITES), Mode::Write(SWEEP_MAX_WRITES));
    assert_eq!(mode(2 * i, 8), Mode::Write(1));
    assert_eq!(mode(3 * i, 8), Mode::Skip);
    assert_eq!(mode(48 * i, 8), Mode::Skip);
    // an on-demand run between two occurrences
    assert_eq!(mode(-60, 2), Mode::Write(4));
    assert_eq!(SWEEP_RRULE, format!("FREQ=MINUTELY;INTERVAL={SWEEP_EVERY_MINUTES}"));
    let module = include_str!("../../../../i3cm/module.ts");
    assert!(
        module.contains(&format!("{{ op: \"sweepSchedule\", rrule: \"{SWEEP_RRULE}\" }}")),
        "module.ts declares the schedule with the interval the code counts with"
    );
}

/// A record under a lock held for good: the runs that meet it fail and are taken back (the
/// kernel's `lock.held`, a passing conflict, not the module's error), the next one writes one item
/// and comes through, and after two failed occurrences a run passes over the locked record. The
/// records after it are reached; the locked one comes back in the next pass.
#[test]
fn the_schedule_gets_past_a_locked_record() {
    let mut f = sweeper();
    f.fail_on = vec![("r2".into(), error("lock.held", "locked", json!({ "id": "r2" })))];
    // up to two writes: r1, then r2 fails the run, r1 with it
    let e = run(&f, 15).unwrap_err();
    assert_eq!(error_id(&e), "lock.held", "{e}");
    assert!(!gone(&f, "r1"));
    // one occurrence failed: one write
    let out = run(&f, 30).unwrap();
    assert_eq!(
        (out["deleted"].clone(), out["mode"].clone()),
        (json!(1), json!({ "writes": 1 })),
        "{out}"
    );
    assert!(gone(&f, "r1"));
    assert_eq!(out["next"], "render:r1");
    // twice: r2 first, the run fails
    assert_eq!(error_id(&run(&f, 45).unwrap_err()), "lock.held");
    assert_eq!(error_id(&run(&f, 60).unwrap_err()), "lock.held");
    // two failed occurrences: r2 passed over, nothing written
    let out = run(&f, 75).unwrap();
    assert_eq!(
        (
            out["mode"].clone(),
            out["skipped"].clone(),
            out["deleted"].clone(),
            out["next"].clone()
        ),
        (json!("skip"), json!("r2"), json!(0), json!("render:r2")),
        "{out}"
    );
    assert!(!gone(&f, "r2"));
    // on time again: r3 is reached, and the pass ends
    let out = run(&f, 90).unwrap();
    assert_eq!((out["deleted"].clone(), out["passEnded"].clone()), (json!(1), json!(true)), "{out}");
    assert!(out.get("next").is_none(), "{out}");
    assert!(gone(&f, "r3") && !gone(&f, "r2"));
    // the next pass begins with r2 again; once the lock is gone, it goes
    let e = run(&f, 105).unwrap_err();
    assert_eq!(error_id(&e), "lock.held");
    f.fail_on.clear();
    let out = run(&f, 120).unwrap();
    assert_eq!(out["deleted"], 1, "{out}");
    assert!(gone(&f, "r2"));
    // the state as the last run left it
    let state = f.state.borrow().get(STATE).cloned().unwrap();
    assert_eq!(crate::view::attribute(&state, SWEEP_STATE, "ranAt"), Some(&json!(at(120))));
    assert_eq!(crate::view::attribute(&state, SWEEP_STATE, "cursor"), Some(&json!("render:r2")));
}

/// The first run only creates the state object in the work room; a run without its time is
/// refused, and only the module's carrier runs the schedule.
#[test]
fn the_first_run_creates_the_state_and_only_the_carrier_runs() {
    let mut f = sweeper();
    f.query_items.retain(|v| v["id"] != STATE);
    f.views.remove(STATE);
    f.live = false;
    let out = sweep_schedule(&f, &f, &json!({ "scheduled": at(0) })).unwrap();
    assert_eq!(out, json!({ "started": true }));
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "create", "ref": "state", "room": "dms-work",
                     "types": { SWEEP_STATE: { "ranAt": at(0), "writes": 1 } } })]
    );
    let e = sweep_schedule(&f, &f, &json!({})).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_params", "{e}");
    let mut person = Fake::new(json!({ "id": ID }));
    person.me = "acct-user".into();
    let e = sweep_schedule(&person, &f, &json!({ "scheduled": at(0) })).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied", "{e}");
    assert_eq!(f.ops().len(), 1);
}

/// A stored cursor the code does not know (left by another version) starts a new pass.
#[test]
fn an_unknown_cursor_starts_a_new_pass() {
    let f = sweeper();
    f.state.borrow_mut().insert(
        STATE.into(),
        json!({ "id": STATE, "types": [{ "type": SWEEP_STATE }],
                "parts": [{ "type": SWEEP_STATE, "attributes": { "ranAt": at(0), "writes": 1, "cursor": "records:x" } }] }),
    );
    let out = run(&f, 15).unwrap();
    assert_eq!(out["deleted"], 2, "{out}");
    assert!(gone(&f, "r1") && gone(&f, "r2"));
}
