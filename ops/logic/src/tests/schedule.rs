use serde_json::{Value, json};

use super::fake::{Fake, ID, atomically};
use crate::schedule::{Mode, SWEEP_EVERY_MINUTES, SWEEP_MAX_WRITES, SWEEP_RRULE, SWEEP_WRITES_AFTER_SKIP, mode};
use crate::{SWEEP_STATE, error, sweep_schedule};

const RR: &str = "dms:RenderRecord";
const STATE: &str = "sweep-state";
const T0: u64 = 1_797_760_800;

fn at(seconds: i64) -> String {
    crate::time::rfc3339((T0 as i64 + seconds) as u64)
}

/// A rendering record whose document is gone.
fn orphan(id: &str) -> Value {
    json!({ "id": id, "types": [{ "type": RR }], "parts": [{ "type": RR, "attributes": { "documentId": format!("gone-{id}") } }], "references": {} })
}

fn state(attrs: Value) -> Value {
    json!({ "id": STATE, "types": [{ "type": SWEEP_STATE }], "parts": [{ "type": SWEEP_STATE, "attributes": attrs }] })
}

/// The carrier with these objects, its orders applied (deleted records leave the answers).
fn sweeper(objects: Vec<Value>) -> Fake {
    let mut f = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }] }));
    for v in objects {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    f.rooms = json!({ "dms": "r-dms", "dms-work": "r-work" });
    f.typed_queries = true;
    f.live = true;
    f
}

/// A run of the occurrence at minute `occurrence`, `late` seconds after it was due, as the kernel
/// runs it: one order, taken back whole when it fails.
fn run(f: &Fake, occurrence: i64, late: i64) -> Result<Value, String> {
    let before = f.state.borrow().clone();
    let scheduled = at(occurrence * 60);
    let now = at(occurrence * 60 + late);
    let out = atomically(&[f], || sweep_schedule(f, f, &json!({ "scheduled": scheduled }), &now));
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

/// The mode follows the lateness of the occurrence: the kernel tries an occurrence again while it
/// is due, so a late run is a try after failed ones. On time all writes, halved each minute, one
/// write from minute 5, the first item passed over from minute 7, a page from minute 10; early
/// counts as on time.
#[test]
fn the_mode_follows_the_lateness_of_the_occurrence() {
    assert_eq!(mode(0), Mode::Write(SWEEP_MAX_WRITES));
    assert_eq!(mode(-86_400), Mode::Write(SWEEP_MAX_WRITES));
    assert_eq!(mode(59), Mode::Write(32));
    assert_eq!(mode(60), Mode::Write(16));
    assert_eq!(mode(250), Mode::Write(2));
    assert_eq!(mode(300), Mode::Write(1));
    assert_eq!(mode(419), Mode::Write(1));
    assert_eq!(mode(420), Mode::SkipThen(SWEEP_WRITES_AFTER_SKIP));
    assert_eq!(mode(600), Mode::SkipPage);
    assert_eq!(mode(86_400), Mode::SkipPage);
    assert_eq!(SWEEP_RRULE, format!("FREQ=MINUTELY;INTERVAL={SWEEP_EVERY_MINUTES}"));
    let module = include_str!("../../../../i3cm/module.ts");
    assert!(
        module.contains(&format!("{{ op: \"sweepSchedule\", rrule: \"{SWEEP_RRULE}\" }}")),
        "module.ts declares the schedule with the interval the code counts with"
    );
}

/// A run with nothing to do, a full pass having ended within the day, reads the state and the
/// documents with the mark of new content (two queries, the second through the named filter), and
/// writes nothing. Without a full pass in the last day (or the state object) a run looks at every
/// part (one page each) and records the end of that pass, its only write.
#[test]
fn an_idle_run_writes_nothing() {
    let f = sweeper(vec![state(json!({ "ranAt": at(0), "passEndedAt": at(0) }))]);
    for occurrence in [15, 30, 60 * 23] {
        f.queries.borrow_mut().clear();
        let out = run(&f, occurrence, 5).unwrap();
        assert_eq!(
            (out["passEnded"].clone(), out["full"].clone()),
            (json!(true), json!(false)),
            "{out}"
        );
        assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
        let queries = f.queries.borrow();
        assert_eq!(queries.len(), 2, "{queries:?}");
        assert_eq!(queries[1]["where"], crate::retry::PENDING_FILTER);
    }
    // a day after the last full pass, and without the state object: a full pass, whose end is
    // written once
    for objects in [vec![state(json!({ "passEndedAt": at(0) }))], vec![]] {
        let f = sweeper(objects);
        let out = run(&f, 60 * 24, 5).unwrap();
        assert_eq!((out["passEnded"].clone(), out["full"].clone()), (json!(true), json!(true)), "{out}");
        assert_eq!(f.queries.borrow().len(), 6, "{:?}", f.queries.borrow());
        let ops = f.ops();
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert_eq!(ops[0]["types"][SWEEP_STATE]["passEndedAt"], at(60 * 24 * 60 + 5), "{ops:?}");
        // the next run looks at the marked documents only, and writes nothing
        f.orders.borrow_mut().clear();
        let out = run(&f, 60 * 24 + 15, 5).unwrap();
        assert_eq!(out["full"], false, "{out}");
        assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
    }
}

/// Between two full passes a run looks only at the documents with the mark of new content: a
/// record whose document is gone waits for the next full pass.
#[test]
fn records_wait_for_the_daily_full_pass() {
    let f = sweeper(vec![state(json!({ "passEndedAt": at(0) })), orphan("r1")]);
    run(&f, 15, 5).unwrap();
    assert!(!gone(&f, "r1"));
    run(&f, 60 * 24, 5).unwrap();
    assert!(gone(&f, "r1"));
}

/// The first run with work after a long quiet stretch is on time: it writes, and passes nothing
/// over; the state object is created with that write.
#[test]
fn work_after_a_quiet_stretch_is_written_in_full() {
    let f = sweeper(vec![state(json!({ "ranAt": at(0) })), orphan("r1"), orphan("r2")]);
    let out = run(&f, 60 * 24 * 7, 3).unwrap();
    assert_eq!((out["deleted"].clone(), out.get("skipped")), (json!(2), None), "{out}");
    assert!(gone(&f, "r1") && gone(&f, "r2"));
    let f = sweeper(vec![orphan("r1")]);
    run(&f, 15, 3).unwrap();
    assert!(gone(&f, "r1"));
    assert!(
        f.ops().iter().any(|o| o["op"] == "create" && o["room"] == "dms-work"),
        "{:?}",
        f.ops()
    );
}

/// A record under a lock: the tries of the occurrence that meet it fail and are taken back (the
/// kernel's `lock.held`, a passing conflict, not the module's error). Halved budgets bring the
/// items before it through, and the lateness of that run is handed on: the next occurrence passes
/// the locked record over once the lateness in all reaches 7 minutes, and writes the record after
/// it. The locked one comes back in the next pass.
#[test]
fn the_schedule_gets_past_a_locked_record() {
    let mut f = sweeper(vec![orphan("r1"), orphan("r2"), orphan("r3"), orphan("r4")]);
    f.fail_on = vec![("r3".into(), error("lock.held", "locked", json!({ "id": "r3" })))];
    for late in [10, 70, 130, 190] {
        let e = run(&f, 15, late).unwrap_err();
        assert_eq!(error_id(&e), "lock.held", "{late}: {e}");
        assert!(!gone(&f, "r1"));
    }
    // two writes: r1 and r2 come through; the cursor stays before r3, and the run hands its
    // lateness on
    let out = run(&f, 15, 250).unwrap();
    assert_eq!(
        (out["deleted"].clone(), out["next"].clone(), out["carriedLateness"].clone()),
        (json!(2), json!("render:r2"), json!(250)),
        "{out}"
    );
    // the next occurrence goes on from that lateness: the writes before r3 did not reset it, and
    // the try 170 seconds late (7 minutes in all) passes r3 over
    for late in [5, 65, 110] {
        assert_eq!(error_id(&run(&f, 30, late).unwrap_err()), "lock.held", "{late}");
    }
    let out = run(&f, 30, 170).unwrap();
    assert_eq!(
        (out["skipped"].clone(), out["deleted"].clone(), out["passEnded"].clone()),
        (json!(["r3"]), json!(1), json!(true)),
        "{out}"
    );
    assert!(gone(&f, "r4") && !gone(&f, "r3"));
    // the lateness handed on is used up
    assert_eq!(out.get("carriedLateness"), None, "{out}");
    // the next full pass, a day later, begins with r3 again; once the lock is gone, it goes
    let next = 30 + 60 * 24;
    assert_eq!(error_id(&run(&f, next, 5).unwrap_err()), "lock.held");
    f.fail_on.clear();
    let out = run(&f, next, 25).unwrap();
    assert_eq!(out["deleted"], 1, "{out}");
    assert!(gone(&f, "r3"));
}

/// Several locks in a row: passing over the first is not enough (the next write fails too); from
/// minute 10 the run passes over every item of the page that needs a write and writes nothing.
#[test]
fn several_locks_in_a_row_cost_one_occurrence() {
    let mut f = sweeper(vec![orphan("r1"), orphan("r2"), orphan("r3")]);
    f.fail_on = vec![
        ("r1".into(), error("lock.held", "locked", json!({ "id": "r1" }))),
        ("r2".into(), error("lock.held", "locked", json!({ "id": "r2" }))),
    ];
    assert_eq!(error_id(&run(&f, 15, 430).unwrap_err()), "lock.held");
    let out = run(&f, 15, 610).unwrap();
    assert_eq!(
        (out["skipped"].clone(), out["deleted"].clone()),
        (json!(["r1", "r2", "r3"]), json!(0)),
        "{out}"
    );
    assert!(f.ops().iter().all(|o| o["op"] != "delete"), "{:?}", f.ops());
}

/// A read that keeps failing on an item (other than not found) fails no run: the item is passed
/// over and named; the others are written.
#[test]
fn a_failing_read_is_passed_over() {
    let mut f = sweeper(vec![orphan("r1"), orphan("r2")]);
    f.fail_get = vec!["gone-r1".into()];
    let out = run(&f, 15, 5).unwrap();
    assert_eq!((out["skipped"].clone(), out["deleted"].clone()), (json!(["r1"]), json!(1)), "{out}");
    assert!(gone(&f, "r2") && !gone(&f, "r1"));
}

/// A run without its time is refused, and only the module's carrier runs the schedule.
#[test]
fn only_the_carrier_runs_the_schedule() {
    let f = sweeper(vec![orphan("r1")]);
    let e = sweep_schedule(&f, &f, &json!({}), &at(0)).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_params", "{e}");
    let mut person = Fake::new(json!({ "id": ID }));
    person.me = "acct-user".into();
    let e = sweep_schedule(&person, &f, &json!({ "scheduled": at(0) }), &at(0)).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied", "{e}");
    assert!(f.ops().is_empty());
}

/// A stored cursor the code does not know (left by another version) starts a new pass.
#[test]
fn an_unknown_cursor_starts_a_new_pass() {
    let f = sweeper(vec![
        state(json!({ "ranAt": at(0), "cursor": "records:x" })),
        orphan("r1"),
        orphan("r2"),
    ]);
    let out = run(&f, 15, 5).unwrap();
    assert_eq!(out["deleted"], 2, "{out}");
    assert!(gone(&f, "r1") && gone(&f, "r2"));
}
