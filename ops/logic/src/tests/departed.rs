//! The hook `onCarrierGone`: the module's links to a deleted account or group end in the same
//! order, at one question to the kernel.

use std::cell::RefCell;

use serde_json::{Value, json};

use super::fake::Fake;
use crate::{Host, on_carrier_gone};

const ACCOUNT: &str = "00000000-0000-0000-0000-00000000ac01";
const CH1: &str = "00000000-0000-0000-0000-00000000c001";
const CH2: &str = "00000000-0000-0000-0000-00000000c002";
const SRC: &str = "00000000-0000-0000-0000-00000000c003";

fn params() -> Value {
    json!({ "phase": "after", "on": "delete", "type": "base:Carrier", "id": ACCOUNT, "op": { "op": "delete", "id": ACCOUNT } })
}

fn refer(f: &Fake, holder: &str, type_: &str, field: &str, target: &str) {
    f.referrers
        .borrow_mut()
        .push((holder.into(), type_.into(), field.into(), target.into()));
}

fn view(id: &str, types: &[&str]) -> Value {
    let ts: Vec<Value> = types.iter().map(|t| json!({ "type": t, "implied": false })).collect();
    json!({ "id": id, "types": ts, "parts": [], "references": {} })
}

fn fake() -> Fake {
    Fake::default()
        .with(CH1, view(CH1, &["dms:Channel"]))
        .with(CH2, view(CH2, &["dms:Channel"]))
        .with(SRC, view(SRC, &["dms:Channel", "dms:ScanSource"]))
}

/// A carrier no object of the module names: one question, nothing written.
#[test]
fn a_carrier_nobody_of_the_module_names_costs_one_question() {
    let f = fake();
    refer(&f, "task-1", "tasks:Task", "concerns", ACCOUNT);
    let out = crate::blocked::per_call(|| on_carrier_gone(&f, &params())).unwrap();
    assert_eq!(out, json!({}));
    assert_eq!(*f.blockers_asked.borrow(), vec![vec![ACCOUNT.to_string()]]);
    assert!(f.orders.borrow().is_empty());
}

/// The readers of channels and the former list of a scan source end, the scan source first; other
/// holders (a task's `concerns`) are left to the kernel.
#[test]
fn readers_of_channels_and_scan_sources_are_released() {
    let f = fake();
    refer(&f, CH1, "dms:Channel", "channelReaders", ACCOUNT);
    refer(&f, SRC, "dms:Channel", "channelReaders", ACCOUNT);
    refer(&f, SRC, "dms:ScanSource", "readers", ACCOUNT);
    refer(&f, CH2, "dms:Channel", "channelReaders", "someone-else");
    refer(&f, "task-1", "tasks:Task", "concerns", ACCOUNT);
    let out = crate::blocked::per_call(|| on_carrier_gone(&f, &params())).unwrap();
    assert_eq!(out, json!({}));
    assert_eq!(f.blockers_asked.borrow().len(), 1);
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "unlink", "id": SRC, "end": "readers", "target": ACCOUNT }),
            json!({ "op": "unlink", "id": CH1, "end": "channelReaders", "target": ACCOUNT }),
            json!({ "op": "unlink", "id": SRC, "end": "channelReaders", "target": ACCOUNT }),
        ]
    );
    let left: Vec<String> = f.referrers.borrow().iter().map(|(h, _, fl, _)| format!("{h} {fl}")).collect();
    assert_eq!(left, vec![format!("{CH2} channelReaders"), "task-1 concerns".to_string()]);
}

/// Only what the module owns: a channel's room, a field of another type named like ours, and
/// another module's `readers` stay.
#[test]
fn other_ends_are_left_to_the_kernel() {
    let f = fake();
    refer(&f, CH1, "dms:Channel", "channelRoom", ACCOUNT);
    refer(&f, "x-1", "other:Thing", "readers", ACCOUNT);
    refer(&f, "x-2", "other:Thing", "channelReaders", ACCOUNT);
    refer(&f, CH2, "dms:Document", "concerns", ACCOUNT);
    let out = crate::blocked::per_call(|| on_carrier_gone(&f, &params())).unwrap();
    assert_eq!(out, json!({}));
    assert!(f.orders.borrow().is_empty());
}

/// A refused question leaves everything to the kernel; a detach asks nothing.
#[test]
fn a_refused_question_or_a_detach_writes_nothing() {
    let mut f = fake();
    refer(&f, CH1, "dms:Channel", "channelReaders", ACCOUNT);
    f.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    let out = crate::blocked::per_call(|| on_carrier_gone(&f, &params())).unwrap();
    assert_eq!(out, json!({}));
    assert!(f.orders.borrow().is_empty());

    let f = fake();
    refer(&f, CH1, "dms:Channel", "channelReaders", ACCOUNT);
    let mut p = params();
    p["op"] = json!({ "op": "detach", "id": ACCOUNT, "type": "base:PersonAccount" });
    let out = crate::blocked::per_call(|| on_carrier_gone(&f, &p)).unwrap();
    assert_eq!(out, json!({}));
    assert!(f.blockers_asked.borrow().is_empty() && f.orders.borrow().is_empty());
}

/// Without questions left in the call, nothing is asked.
#[test]
fn a_spent_budget_asks_nothing() {
    let f = fake();
    refer(&f, CH1, "dms:Channel", "channelReaders", ACCOUNT);
    let out = crate::blocked::per_call(|| {
        while crate::blocked::left().unwrap() > 0 {
            assert!(crate::blocked::take_question());
        }
        on_carrier_gone(&f, &params())
    })
    .unwrap();
    assert_eq!(out, json!({}));
    assert!(f.blockers_asked.borrow().is_empty());
}

/// A host that answers `blockers` from a script and records the orders.
struct Paged {
    answers: RefCell<Vec<Value>>,
    asked: RefCell<usize>,
    orders: RefCell<Vec<Value>>,
    refuse_order: bool,
}

fn paged(answers: Vec<Value>) -> Paged {
    Paged {
        answers: RefCell::new(answers),
        asked: RefCell::new(0),
        orders: RefCell::new(vec![]),
        refuse_order: false,
    }
}

impl Host for Paged {
    fn get(&self, id: &str) -> Result<Value, String> {
        Err(crate::error("object.not_found", "no", json!({ "id": id })))
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        if self.refuse_order {
            return Err(crate::error("object.frozen", "the object is frozen", json!({ "id": CH1 })));
        }
        Ok(json!({}))
    }
    fn blockers(&self, _ids: &[String]) -> Result<Value, String> {
        *self.asked.borrow_mut() += 1;
        let mut a = self.answers.borrow_mut();
        Ok(if a.is_empty() {
            json!({ "blockers": [], "total": 0, "more_hidden": false })
        } else {
            a.remove(0)
        })
    }
}

fn entry(holder: &str, type_: &str, field: &str, target: &str) -> Value {
    json!({ "object": holder, "type": type_, "field": field, "target": target })
}

/// An answer that lists fewer than it counts is asked again after the unlinks; a link ended once
/// is not ended again; entries naming another target or the carrier itself do not count; and the
/// questions end at the rounds.
#[test]
fn a_long_answer_is_asked_again_within_the_rounds() {
    let page = |holder: &str| {
        json!({ "blockers": [
            entry(holder, "dms:Channel", "channelReaders", ACCOUNT),
            entry(CH1, "dms:Channel", "channelReaders", ACCOUNT),
            entry(CH2, "dms:Channel", "channelReaders", "another"),
            entry(ACCOUNT, "dms:Channel", "channelReaders", ACCOUNT),
            entry(SRC, "dms:Channel", "channelReaders", ""),
        ], "total": 350, "more_hidden": false })
    };
    let h = paged(vec![page("a"), page("b"), page("c"), page("d"), page("e")]);
    let out = crate::blocked::per_call(|| on_carrier_gone(&h, &params())).unwrap();
    assert_eq!(*h.asked.borrow(), crate::departed::ROUNDS);
    assert_eq!(out, json!({}));
    let orders = h.orders.borrow();
    assert_eq!(orders.len(), 4);
    assert_eq!(orders[0].as_array().unwrap().len(), 2);
    assert_eq!(
        orders[1],
        json!([{ "op": "unlink", "id": "b", "end": "channelReaders", "target": ACCOUNT }])
    );

    // a complete answer ends the questions
    let h = paged(vec![
        json!({ "blockers": [entry(CH1, "dms:Channel", "channelReaders", ACCOUNT)], "total": 1, "more_hidden": true }),
    ]);
    let out = crate::blocked::per_call(|| on_carrier_gone(&h, &params())).unwrap();
    assert_eq!((*h.asked.borrow(), out), (1, json!({})));
    assert_eq!(h.orders.borrow().len(), 1);
}

/// More references than the rounds could reach, or a capped count: nothing is written, the kernel
/// refuses the delete at once.
#[test]
fn too_many_references_write_nothing() {
    let readers = json!([entry(CH1, "dms:Channel", "channelReaders", ACCOUNT)]);
    for answer in [
        json!({ "blockers": readers, "total": 401, "more_hidden": false }),
        json!({ "blockers": readers, "total": 1, "more_hidden": false, "total_capped": true }),
    ] {
        let h = paged(vec![answer]);
        let out = crate::blocked::per_call(|| on_carrier_gone(&h, &params())).unwrap();
        assert_eq!((*h.asked.borrow(), out), (1, json!({})));
        assert!(h.orders.borrow().is_empty());
    }
}

/// A full page without the module's links ends the questions: the rest refuses anyway.
#[test]
fn a_full_page_without_reader_links_ends_the_questions() {
    let items: Vec<Value> = (0..100)
        .map(|i| entry(&format!("doc-{i}"), "dms:Document", "concerns", ACCOUNT))
        .collect();
    let h = paged(vec![json!({ "blockers": items, "total": 150, "more_hidden": false })]);
    let out = crate::blocked::per_call(|| on_carrier_gone(&h, &params())).unwrap();
    assert_eq!((*h.asked.borrow(), out), (1, json!({})));
    assert!(h.orders.borrow().is_empty());
}

/// A failing unlink order fails the delete with a module error that names no ids.
#[test]
fn a_failing_unlink_names_no_ids() {
    let mut h = paged(vec![
        json!({ "blockers": [entry(CH1, "dms:Channel", "channelReaders", ACCOUNT)], "total": 1, "more_hidden": false }),
    ]);
    h.refuse_order = true;
    let e = crate::blocked::per_call(|| on_carrier_gone(&h, &params())).unwrap_err();
    assert!(e.contains("dms.readers_not_released"), "{e}");
    assert!(!e.contains(CH1) && !e.contains(ACCOUNT), "{e}");
    assert_eq!(crate::status_of("dms.readers_not_released"), 409);
}

/// Without an id the hook asks nothing.
#[test]
fn a_missing_or_empty_id_asks_nothing() {
    for p in [
        json!({ "on": "delete" }),
        json!({ "on": "delete", "id": "" }),
        json!({ "on": "delete", "id": 7 }),
    ] {
        let h = paged(vec![]);
        let out = crate::blocked::per_call(|| on_carrier_gone(&h, &p)).unwrap();
        assert_eq!((*h.asked.borrow(), out), (0, json!({})));
    }
}
