use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::mdplain::{NOTE_TOO_LARGE, Plain, cut};
use crate::records::reset_render_values;
use crate::{error, on_gone, on_text};

const RR: &str = "dms:RenderRecord";
const UR: &str = "dms:UnpackRecord";
const RREC: &str = "rrec-1";
const MD: &str = "# Invoice\n\n![Logo](images/logo.png/logo.png)\n\nTotal: 10";

fn doc(media: &str, texts: &[(&str, &str)]) -> Value {
    json!({ "id": ID, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }],
            "texts": texts.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            "content": { "sha256": "abc", "mediaType": media }, "references": {} })
}

fn record(type_: &str, id: &str, attrs: Value) -> Value {
    let mut a = attrs;
    a["documentId"] = json!(ID);
    json!({ "id": id, "_version": 3, "types": [{ "type": type_ }], "parts": [{ "type": type_, "attributes": a }], "references": { "document": [ID] } })
}

/// The carrier with the document, its texts and these records.
fn carrier(media: &str, texts: &[(&str, &str)], records: Vec<Value>) -> Fake {
    let mut f = Fake::new(doc(media, texts));
    for (t, content) in texts {
        f.texts.insert((ID.into(), (*t).into()), (*content).into());
    }
    for r in records {
        f.views.insert(r["id"].as_str().unwrap().into(), r.clone());
        f.query_items.push(r);
    }
    // the read model: orders are applied, after-hooks run
    f.live = true;
    f
}

fn plain(md: &str) -> String {
    let Plain::Text(t) = cut(md) else { panic!("text expected") };
    t
}

fn hook() -> Value {
    json!({ "id": ID, "type": "dms:Document", "on": "text", "textType": "dms:md", "phase": "after", "op": "onText" })
}

/// `md` written, on whatever way: the module cuts `mdplain` and the record says `hasMd`.
#[test]
fn written_md_gets_its_mdplain_and_the_record_says_so() {
    let f = carrier(
        "application/pdf",
        &[("dms:md", MD)],
        vec![record(RR, RREC, json!({ "mediaType": "application/pdf", "hasMd": false }))],
    );
    assert_eq!(on_text(&f, &hook()).unwrap(), json!({ "changed": true, "md": true }));
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": plain(MD) }),
            json!({ "op": "update", "id": RREC, "types": { RR: { "hasMd": true } } }),
        ]
    );
}

/// What is in step is not written again: that ends the hook chain.
#[test]
fn nothing_is_written_when_everything_is_in_step() {
    let f = carrier(
        "application/pdf",
        &[("dms:md", MD), ("dms:mdplain", &plain(MD))],
        vec![record(RR, RREC, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    assert_eq!(on_text(&f, &hook()).unwrap(), json!({ "changed": false }));
    assert!(f.orders.borrow().is_empty());
    // md ended, mdplain gone, the record reset already
    let mut attrs = Value::Object(reset_render_values("application/pdf", Some("abc")));
    attrs.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    let f = carrier("application/pdf", &[], vec![record(RR, RREC, attrs)]);
    assert_eq!(on_text(&f, &hook()).unwrap(), json!({ "changed": false }));
    assert!(f.orders.borrow().is_empty());
}

/// `md` ended by anyone (a clerk, a view, the kernel's text operation): `mdplain` ends and the
/// record is reset, so the document is back in its work list.
#[test]
fn ended_md_ends_mdplain_and_resets_the_record() {
    let f = carrier(
        "application/pdf",
        &[("dms:mdplain", "old")],
        vec![record(
            RR,
            RREC,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }),
        )],
    );
    assert_eq!(on_text(&f, &hook()).unwrap(), json!({ "changed": true, "md": false }));
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null }),
            json!({ "op": "update", "id": RREC, "types": { RR: reset_render_values("application/pdf", Some("abc")) } }),
        ]
    );
}

/// A document without a record whose media type a tool family handles gets one; a mail or a
/// type no family handles gets only its `mdplain`.
#[test]
fn a_document_without_a_record_gets_one_when_it_is_renderable() {
    let f = carrier("application/pdf", &[("dms:md", MD)], vec![]);
    on_text(&f, &hook()).unwrap();
    let ops = f.ops();
    assert_eq!(
        ops[1],
        json!({ "op": "create", "ref": "dms-rr-00000000-0000-0000-0000-000000000001", "room": "dms-work", "types": { RR: { "inputSha256": "abc", "documentId": ID, "mediaType": "application/pdf", "hasMd": true, "mdTries": 0 } } })
    );
    assert_eq!(
        ops[2],
        json!({ "op": "link", "reference": "dms:RenderRecord.document", "from": "dms-rr-00000000-0000-0000-0000-000000000001", "to": ID })
    );
    for media in ["message/rfc822", "application/x-unknown"] {
        let f = carrier(media, &[("dms:md", MD)], vec![]);
        on_text(&f, &hook()).unwrap();
        assert_eq!(f.ops().len(), 1, "{media}");
        assert_eq!(f.ops()[0]["textType"], "dms:mdplain");
    }
}

/// `md` too large to cut: `mdplain` is ended and the record carries the note.
#[test]
fn md_too_large_is_noted_at_the_record() {
    let big = "x".repeat(crate::mdplain::MAX_MD_BYTES + 1);
    let f = carrier(
        "application/pdf",
        &[("dms:md", &big), ("dms:mdplain", "old")],
        vec![record(RR, RREC, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    on_text(&f, &hook()).unwrap();
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null }),
            json!({ "op": "update", "id": RREC, "types": { RR: { "mdNote": NOTE_TOO_LARGE } } }),
        ]
    );
}

/// A record a drone holds the lock on: the whole write fails; the module adds a hint.
#[test]
fn a_held_lock_is_explained() {
    let mut f = carrier(
        "application/pdf",
        &[("dms:md", MD)],
        vec![record(RR, RREC, json!({ "mediaType": "application/pdf", "hasMd": false }))],
    );
    f.fail_orders = Some(error("lock.held", "locked", json!({ "id": RREC })));
    let e = on_text(&f, &hook()).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "lock.held");
    assert!(v["hint"].as_str().unwrap().contains("rendered"), "{e}");
    // other errors stay as they are
    f.fail_orders = Some(error("rights.denied", "no", json!({})));
    let e = on_text(&f, &hook()).unwrap_err();
    assert!(!e.contains("rendered"), "{e}");
}

#[test]
fn text_hook_on_a_gone_document_or_without_id() {
    let mut f = carrier("application/pdf", &[], vec![]);
    f.views.remove(ID);
    assert_eq!(on_text(&f, &hook()).unwrap()["changed"], false);
    assert!(on_text(&f, &json!({})).unwrap_err().contains("dms.bad_params"));
    assert!(on_gone(&f, &json!({ "deleted": true })).unwrap_err().contains("dms.bad_params"));
}

/// Leaving the filter `stored` by deletion: the records of both kinds go.
#[test]
fn a_deleted_document_takes_its_records_along() {
    let f = carrier(
        "application/zip",
        &[],
        vec![
            record(RR, RREC, json!({})),
            record(UR, "urec-1", json!({})),
            record(UR, "urec-2", json!({})),
        ],
    );
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 3 }));
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "delete", "id": RREC }),
            json!({ "op": "delete", "id": "urec-1" }),
            json!({ "op": "delete", "id": "urec-2" }),
        ]
    );
}

/// A record of the deleted document with an open task under `tasks` 0.8 (`tasks:Open`): read
/// before its delete, its task part is detached first in the same order; `deleted` counts the
/// deletions only.
#[test]
fn a_deleted_document_takes_records_with_an_open_task_along() {
    let mut given_up = record(RR, RREC, json!({ "mdTries": 3 }));
    given_up["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    given_up["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    given_up["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
        "attributes": { "subject": "s", "status": "open", "role": "dms:preparationResponsible" } }));
    let f = carrier("application/pdf", &[], vec![given_up, record(UR, "urec-1", json!({}))]);
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 2 }));
    let mut want = vec![json!({ "op": "detach", "id": RREC, "type": "tasks:Task" })];
    want.push(json!({ "op": "delete", "id": RREC }));
    want.push(json!({ "op": "delete", "id": "urec-1" }));
    assert_eq!(f.ops(), want);
}

/// Leaving the filter otherwise (the content was removed, the document moved out of sight): the
/// records stay.
#[test]
fn leaving_without_deletion_keeps_the_records() {
    let f = carrier("application/pdf", &[], vec![record(RR, RREC, json!({}))]);
    for p in [json!({ "id": ID }), json!({ "id": ID, "deleted": false })] {
        assert_eq!(on_gone(&f, &p).unwrap(), json!({ "deleted": 0 }));
    }
    assert!(f.orders.borrow().is_empty() && f.queries.borrow().is_empty());
}

#[test]
fn a_held_lock_on_a_record_of_a_deleted_document_is_explained() {
    let mut f = carrier("application/pdf", &[], vec![record(RR, RREC, json!({}))]);
    f.fail_orders = Some(error("lock.held", "locked", json!({ "id": RREC })));
    let e = on_gone(&f, &json!({ "id": ID, "deleted": true })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "lock.held");
    assert!(v["hint"].as_str().unwrap().contains("lock"), "{e}");
}

/// `md` ended at a record after docling: the reset empties the docling fields and the backlog mark
/// too, so that the document runs like a new one (the same reset as new content and `retry`).
#[test]
fn ended_md_empties_the_docling_fields() {
    let f = carrier(
        "image/jpeg",
        &[],
        vec![record(
            RR,
            RREC,
            json!({ "mediaType": "image/jpeg", "hasMd": true, "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1,
                    "doclingOutcome": "ok", "doclingTries": 1, "doclingBacklog": true, "doclingNote": "docling 2.1: timeout" }),
        )],
    );
    on_text(&f, &hook()).unwrap();
    let ops = f.ops();
    let reset = &ops.last().unwrap()["types"][RR];
    for field in [
        "doclingOutcome",
        "doclingTries",
        "doclingBacklog",
        "doclingNote",
        "mdStage",
        "mdOutcome",
    ] {
        assert!(reset.get(field).is_some_and(Value::is_null), "{field}: {reset}");
    }
    assert_eq!(reset["hasMd"], false);
}

/// A deleted document takes the failure marks `upgradeStock` left for it along.
#[test]
fn a_deleted_document_takes_its_failure_marks_along() {
    let mark = |id: &str, of: &str| {
        json!({ "id": id, "types": [{ "type": "dms:UpgradeFailure" }],
                "parts": [{ "type": "dms:UpgradeFailure", "attributes": { "objectId": of, "step": "mdplain" } }],
                "references": {} })
    };
    let f = carrier("application/pdf", &[], vec![mark("mark-1", ID), mark("mark-2", "other")]);
    let out = on_gone(&f, &json!({ "id": ID, "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "mark-1" })]);
}

/// `md` written on any way (a person typed it) after the rendering was given up: the record says
/// `hasMd`, and the task of the given-up rendering comes off in the same order. A deleted document
/// deletes its records, task parts and all: the task part detached right before the delete.
#[test]
fn md_written_after_giving_up_takes_the_task_off() {
    let mut rec = record(
        RR,
        RREC,
        json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 }),
    );
    rec["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    rec["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
        "attributes": { "subject": "s", "status": "open", "role": "dms:preparationResponsible" } }));
    let mut f = carrier("application/pdf", &[("dms:md", MD)], vec![rec.clone()]);
    f.live = true;
    on_text(&f, &hook()).unwrap();
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": plain(MD) }),
            json!({ "op": "update", "id": RREC, "types": { RR: { "hasMd": true } } }),
        ]
        .into_iter()
        .chain(crate::task::detach_ops(RREC))
        .collect::<Vec<_>>()
    );
    let mut f = carrier("application/pdf", &[], vec![rec]);
    f.views.remove(ID);
    on_gone(&f, &json!({ "id": ID, "deleted": true })).unwrap();
    let mut want = vec![json!({ "op": "detach", "id": RREC, "type": "tasks:Task" })];
    want.push(json!({ "op": "delete", "id": RREC }));
    assert_eq!(f.ops(), want);
}

/// A marked document (new content): a record still on earlier content is left alone, one that
/// caught up (`caughtUp`) is kept in step as without the mark.
#[test]
fn a_marked_document_keeps_only_a_caught_up_record_in_step() {
    let marked = |attrs: Value| {
        let mut f = carrier("application/pdf", &[("dms:md", MD)], vec![record(RR, RREC, attrs)]);
        let mut d = f.views[ID].clone();
        d["parts"][0]["attributes"]["contentPending"] = json!("application/pdf");
        f.views.insert(ID.into(), d);
        f
    };
    let f = marked(json!({ "mediaType": "application/pdf", "hasMd": false, "inputSha256": "old" }));
    on_text(&f, &hook()).unwrap();
    assert!(f.ops().iter().all(|o| o["id"] != RREC), "{:?}", f.ops());
    let f = marked(json!({ "mediaType": "application/pdf", "hasMd": false, "inputSha256": "abc", "caughtUp": true }));
    on_text(&f, &hook()).unwrap();
    assert!(
        f.ops()
            .contains(&json!({ "op": "update", "id": RREC, "types": { RR: { "hasMd": true } } })),
        "{:?}",
        f.ops()
    );
}

/// A record of the deleted document that a live reference points at (someone's task concerns it)
/// is not deleted, which would make the kernel refuse the deletion of the document: its link to
/// the document ends instead, the other records go, and the hook names it.
#[test]
fn a_referenced_record_of_a_deleted_document_lets_go_of_it() {
    let f = carrier(
        "application/zip",
        &[],
        vec![record(RR, RREC, json!({})), record(UR, "urec-1", json!({}))],
    );
    f.deleted_by_orders.borrow_mut().insert(ID.into());
    f.referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "urec-1".into()));
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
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
    assert!(!f.poisoned.get());
}

/// Records past the first 20 of a kind are not deleted by the hook: their link to the deleted
/// document ends in the same order (no question about references for them), and `sweepRecords`
/// deletes them; the deletion of the document is not refused for them.
#[test]
fn records_past_the_cap_let_go_of_the_deleted_document() {
    let records: Vec<Value> = (0..23).map(|i| record(RR, &format!("rr-{i:02}"), json!({}))).collect();
    let f = carrier("application/pdf", &[], records);
    f.deleted_by_orders.borrow_mut().insert(ID.into());
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 20, "unlinked": 3 }));
    let ops = f.ops();
    for i in 20..23 {
        assert!(
            ops.contains(&json!({ "op": "unlink", "id": format!("rr-{i:02}"), "end": "document" })),
            "{ops:?}"
        );
    }
    assert_eq!(f.blockers_asked.borrow().len(), 1, "one question, for the 20 deleted");
    assert!(f.blockers_asked.borrow()[0].iter().all(|r| r.as_str() < "rr-20"));
}

/// One order deletes two documents, each with a render record: when the hook runs for the second,
/// the first is gone (the carrier cannot read it) and its record, which its own hook takes, is
/// still there. That record is the module's own and stands in no one's way: both records go, with
/// no `referenced` and one question per hook.
#[test]
fn two_documents_deleted_in_one_order_take_their_records_along() {
    const OTHER: &str = "00000000-0000-0000-0000-0000000000ff";
    let mut other_record = record(RR, "rr-other", json!({}));
    other_record["parts"][0]["attributes"]["documentId"] = json!(OTHER);
    other_record["references"]["document"] = json!([OTHER]);
    let f = carrier("application/pdf", &[], vec![record(RR, RREC, json!({})), other_record]);
    // the other document went first in the same order; its hook has not run yet
    f.deleted_by_orders.borrow_mut().extend([ID.to_string(), OTHER.to_string()]);
    f.referrers.borrow_mut().extend([
        ("rr-other".into(), RR.into(), "document".into(), OTHER.into()),
        (RREC.into(), RR.into(), "document".into(), ID.into()),
    ]);
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(f.blockers_asked.borrow().len(), 1);
    let out = on_gone(&f, &json!({ "id": OTHER, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(f.blockers_asked.borrow().len(), 2);
    let ops = f.ops();
    assert!(
        ops.contains(&json!({ "op": "delete", "id": RREC })) && ops.contains(&json!({ "op": "delete", "id": "rr-other" })),
        "{ops:?}"
    );
    assert!(!f.poisoned.get());
}

/// Since the links of records are weak, the kernel has ended them by the time the hook runs: the
/// hook still finds the records by `documentId` and deletes them, and a referenced one gets an
/// unlink of a link that is gone already, which is no error and protects nothing.
#[test]
fn records_whose_link_the_kernel_ended_are_still_taken() {
    let ended = |t: &str, id: &str| {
        let mut r = record(t, id, json!({}));
        r["references"] = json!({ "document": [] });
        r
    };
    let f = carrier("application/zip", &[], vec![ended(RR, RREC), ended(UR, "urec-1")]);
    f.deleted_by_orders.borrow_mut().insert(ID.into());
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 2 }));
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "delete", "id": RREC }), json!({ "op": "delete", "id": "urec-1" })]
    );

    let f = carrier("application/zip", &[], vec![ended(RR, RREC), ended(UR, "urec-1")]);
    f.deleted_by_orders.borrow_mut().insert(ID.into());
    f.referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "urec-1".into()));
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out["deleted"], 1);
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "delete", "id": RREC }),
            json!({ "op": "unlink", "id": "urec-1", "end": "document" }),
        ]
    );
    assert!(!f.poisoned.get());
}
