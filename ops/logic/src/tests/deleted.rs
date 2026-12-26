//! The hook `onDocumentDeleted`: right after a delete, the work of `onGone` for the module's own
//! objects that point at the document, at one question for a document nothing of the module names.

use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::{error, on_document_deleted, on_gone};

const RR: &str = "dms:RenderRecord";
const UR: &str = "dms:UnpackRecord";
const RREC: &str = "rrec-1";
const PART: &str = "00000000-0000-0000-0000-0000000000b1";

fn doc() -> Value {
    json!({ "id": ID, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }],
            "content": { "sha256": "abc", "mediaType": "application/zip" }, "references": {} })
}

fn record(type_: &str, id: &str, of: &str) -> Value {
    json!({ "id": id, "_version": 3, "types": [{ "type": type_ }],
            "parts": [{ "type": type_, "attributes": { "documentId": of } }], "references": { "document": [of] } })
}

/// The carrier after the order deleted `ID`: the records are queried, and their links to their
/// document are references the kernel names.
fn deleted_with(records: Vec<Value>) -> Fake {
    let mut f = Fake::new(doc());
    for r in records {
        let (id, t) = (
            r["id"].as_str().unwrap().to_string(),
            r["types"][0]["type"].as_str().unwrap().to_string(),
        );
        let of = r["references"]["document"][0].as_str().unwrap().to_string();
        f.referrers.borrow_mut().push((id.clone(), t, "document".into(), of));
        f.views.insert(id, r.clone());
        f.query_items.push(r);
    }
    f.live = true;
    f.deleted_by_orders.borrow_mut().insert(ID.into());
    f
}

fn params() -> Value {
    json!({ "phase": "after", "on": "delete", "type": "dms:Document", "id": ID, "op": { "op": "delete", "id": ID } })
}

fn run(f: &Fake) -> Result<Value, String> {
    crate::blocked::per_call(|| on_document_deleted(f, &params()))
}

fn gone(f: &Fake) -> Result<Value, String> {
    crate::blocked::per_call(|| on_gone(f, &json!({ "id": ID, "filter": "stored", "deleted": true })))
}

/// A document nothing of the module points at (no records, no loose objects): one question, no
/// query, no order.
#[test]
fn a_document_without_records_costs_one_question() {
    let f = deleted_with(vec![]);
    f.referrers
        .borrow_mut()
        .push(("task-1".into(), "tasks:Task".into(), "concerns".into(), ID.into()));
    assert_eq!(run(&f).unwrap(), json!({ "deleted": 0 }));
    assert_eq!(f.blockers_asked.borrow().len(), 1);
    assert!(f.queries.borrow().is_empty() && f.orders.borrow().is_empty());
}

/// With records the hook does what `onGone` does, in the same ops and answer; `onGone` at the end
/// of the order then finds nothing left and writes nothing.
#[test]
fn records_go_as_with_on_gone_and_on_gone_finds_nothing_after() {
    let recs = || vec![record(RR, RREC, ID), record(UR, "urec-1", ID), record(UR, "urec-2", ID)];
    let by_gone = deleted_with(recs());
    let want = gone(&by_gone).unwrap();
    let f = deleted_with(recs());
    let out = run(&f).unwrap();
    assert_eq!(out, want);
    assert_eq!(out, json!({ "deleted": 3 }));
    assert_eq!(f.ops(), by_gone.ops());
    let orders = f.orders.borrow().len();
    assert_eq!(gone(&f).unwrap(), json!({ "deleted": 0 }));
    assert_eq!(f.orders.borrow().len(), orders, "{:?}", f.ops());
    assert!(!f.poisoned.get());
    // the kernel's check at the end: nothing of the module points at the document any more
    let left = crate::Host::blockers(&f, &[ID.to_string()]).unwrap();
    assert_eq!(left["blockers"], json!([]), "{left}");
}

/// A record someone else points at lets go of the document instead of being deleted, as with
/// `onGone`; `onGone` after it ends the same link again, which is no error.
#[test]
fn a_referenced_record_lets_go_and_on_gone_repeats_it_harmlessly() {
    let f = deleted_with(vec![record(RR, RREC, ID), record(UR, "urec-1", ID)]);
    f.referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "urec-1".into()));
    let out = run(&f).unwrap();
    assert_eq!(
        out,
        json!({ "deleted": 1, "referenced": { "count": 0, "items": [], "moreHidden": true } })
    );
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "delete", "id": RREC }),
            json!({ "op": "unlink", "id": "urec-1", "end": "document" }),
        ]
    );
    gone(&f).unwrap();
    assert!(!f.poisoned.get());
    assert!(f.ops().iter().filter(|o| o["op"] == "delete").count() == 1, "{:?}", f.ops());
}

/// Records of a part deleted with the document (no hook of its own): their links end; `onGone`
/// deletes them at the end of the order.
#[test]
fn links_to_parts_deleted_along_end() {
    let f = deleted_with(vec![record(RR, "rr-part", PART)]);
    f.deleted_by_orders.borrow_mut().insert(PART.into());
    let out = run(&f).unwrap();
    assert_eq!(out, json!({ "deleted": 0, "unlinked": 1 }));
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "unlink", "id": "rr-part", "end": "document", "target": PART })]
    );
    assert!(f.queries.borrow().is_empty());
}

/// A detach of the type leaves the document; without an id the hook does nothing.
#[test]
fn a_detach_or_a_missing_id_asks_nothing() {
    let f = deleted_with(vec![record(RR, RREC, ID)]);
    let mut p = params();
    p["op"] = json!({ "op": "detach", "id": ID, "type": "dms:Document" });
    for p in [p, json!({ "on": "delete" }), json!({ "on": "delete", "id": "" })] {
        assert_eq!(
            crate::blocked::per_call(|| on_document_deleted(&f, &p)).unwrap(),
            json!({ "deleted": 0 })
        );
    }
    assert!(f.blockers_asked.borrow().is_empty() && f.orders.borrow().is_empty());
}

/// A refused question: the work of `onGone` for the document itself, as before.
#[test]
fn a_refused_question_does_the_work_of_on_gone() {
    let mut f = deleted_with(vec![record(RR, RREC, ID)]);
    f.refuse_blockers = Some(error("object.not_found", "no", json!({})));
    let out = run(&f).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": RREC })]);
}

/// A drone's lock on a record: the kernel's `lock.held` with the module's hint, as with `onGone`.
#[test]
fn a_held_lock_is_explained() {
    let mut f = deleted_with(vec![record(RR, RREC, ID)]);
    f.fail_orders = Some(error("lock.held", "locked", json!({ "id": RREC })));
    let e = run(&f).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "lock.held");
    assert!(v["hint"].as_str().unwrap().contains("lock"), "{e}");
}
