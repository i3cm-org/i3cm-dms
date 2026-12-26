use serde_json::{Map, Value, json};

use super::fake::{Fake, ID, atomically};
use crate::records::{Decision, Healing, Start, read_record_state, record_media_type, render_start, retry_start, start_render};
use crate::{Host, RENDER_RECORD, UNPACK_RECORD, error, normalize_media_type};

const REC: &str = "rec-1";

fn document(media: &str, texts: &[&str]) -> Value {
    json!({ "id": ID, "rooms": ["room-d"], "content": { "mediaType": media, "sha256": "ab" }, "texts": texts })
}

fn record(id: &str, type_: &str, values: Value) -> Value {
    let mut values = values;
    values["documentId"] = json!(ID);
    json!({ "id": id, "_version": 7, "types": [{ "type": type_ }], "parts": [{ "type": type_, "attributes": values }] })
}

/// The carrier: reads the document (if given) and finds the records by `documentId`.
fn system(doc: Option<Value>, records: Vec<Value>) -> Fake {
    let mut f = Fake::default();
    if let Some(d) = doc {
        f = f.with(ID, d);
    }
    for r in records {
        let id = r["id"].as_str().unwrap().to_string();
        f.query_items.push(r.clone());
        f = f.with(&id, r);
    }
    f
}

/// A drone that reads the document, may write the record and has `derive` on the document.
fn drone() -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = vec![(REC.into(), "write".into()), (ID.into(), "derive".into())];
    f
}

fn answer(s: Start) -> Value {
    match s {
        Start::Answer(a) => a,
        Start::Proceed(_) => json!({ "proceed": true }),
    }
}

fn healed(system: &Fake) -> bool {
    system
        .ops()
        .iter()
        .any(|o| o["op"] == "update" && o["id"] == REC && o["types"][RENDER_RECORD]["hasMd"] == true)
}

/// A record saying `hasMd = false` at a document with `md`: success with `done: "md_present"`; the
/// order holds the correction (with the drifted media type) and no text or image.
#[test]
fn md_present_heals_the_record_and_answers_success() {
    let caller = drone();
    let sys = system(
        Some(document("Application/PDF", &["dms:md"])),
        vec![record(
            REC,
            RENDER_RECORD,
            json!({ "mediaType": "image/png", "hasMd": false, "mdTries": 0 }),
        )],
    );
    let out = atomically(&[&caller, &sys], || start_render(&caller, &sys, ID, false).map(answer)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "md_present" }));
    assert_eq!(
        sys.ops(),
        vec![json!({ "op": "update", "id": REC, "types": { RENDER_RECORD: { "hasMd": true, "mediaType": "application/pdf" } } })]
    );
    assert!(caller.ops().is_empty());
}

/// Negative check of the test host: it keeps no savepoints. An operation that writes the correction
/// and then answers with the error `dms.md_present` loses the correction. (That `render` answers
/// with success is shown once it is built on these functions.)
#[test]
fn an_error_answer_discards_the_correction() {
    let caller = drone();
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))],
    );
    let out = atomically(&[&caller, &sys], || {
        start_render(&caller, &sys, ID, false)?;
        Err::<Value, _>(error("dms.md_present", "the document has md already", json!({ "id": ID })))
    });
    assert!(out.unwrap_err().contains("dms.md_present"));
    assert!(!healed(&sys), "an error takes back the whole order");
}

/// A failed order poisons the call even when the code goes on.
#[test]
fn a_caught_order_failure_discards_the_call() {
    let caller = drone();
    let mut sys = system(
        Some(document("application/pdf", &["dms:md"])),
        vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))],
    );
    sys.fail_orders = Some(error("lock.held", "held", json!({})));
    let out = atomically(&[&caller, &sys], || {
        Ok::<_, String>(start_render(&caller, &sys, ID, false).is_err())
    });
    assert!(out.unwrap_err().contains("order.failed"));
    assert!(sys.ops().is_empty());
}

/// A task on the record (given up earlier; closed or open, a part of `tasks` the drone may not
/// write) does not refuse the work: the guard asks for the record type, `write@dms:RenderRecord`,
/// not for the whole record. So does the answer to a drone that cannot read the document.
#[test]
fn a_task_on_the_record_does_not_refuse_the_drone() {
    let with_task = || {
        let mut r = record(REC, RENDER_RECORD, json!({ "mediaType": "application/pdf", "hasMd": false }));
        r["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
        r["parts"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "type": "tasks:Task", "attributes": { "subject": "x", "status": "closed" } }));
        r
    };
    let drone = |reads_document: bool| {
        let mut f = if reads_document {
            Fake::new(json!({ "id": ID }))
        } else {
            Fake::default()
        };
        f.may_on = vec![(REC.into(), format!("write@{RENDER_RECORD}")), (ID.into(), "derive".into())];
        f.tasks_denied = true;
        f.query_items.push(with_task());
        f.with(REC, with_task())
    };
    let caller = drone(true);
    assert!(!caller.may(REC, "write").unwrap(), "the whole record asks for the task too");
    let sys = system(Some(document("application/pdf", &[])), vec![with_task()]);
    let out = start_render(&caller, &sys, ID, false).map(answer).unwrap();
    assert_eq!(out, json!({ "proceed": true }));
    // the document unread by the drone: done, nothing written
    let blind = drone(false);
    let sys = system(Some(document("application/pdf", &[])), vec![with_task()]);
    let out = start_render(&blind, &sys, ID, false).map(answer).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert!(sys.ops().is_empty());
    // the record type's right is still needed
    let mut none = drone(true);
    none.may_on.retain(|(_, a)| a == "derive");
    let sys = system(Some(document("application/pdf", &[])), vec![with_task()]);
    assert!(start_render(&none, &sys, ID, false).unwrap_err().contains("rights.denied"));
}

/// The caller's guard comes before any write of the carrier: without write on the record, or
/// without read on the document, nothing is written and nothing about the document is told.
#[test]
fn a_caller_without_rights_gets_denied_before_the_carrier_writes() {
    for doc in [Some(document("application/pdf", &["dms:md"])), None] {
        let sys = system(doc.clone(), vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))]);
        let reader = Fake::new(json!({ "id": ID }));
        let e = start_render(&reader, &sys, ID, false).unwrap_err();
        assert!(e.contains("rights.denied"), "{e}");
        assert!(sys.orders.borrow().is_empty(), "no order of the carrier");
    }
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))],
    );
    let blind = Fake {
        may_on: vec![(REC.into(), "write".into())],
        ..Fake::default()
    };
    assert!(start_render(&blind, &sys, ID, false).unwrap_err().contains("object.not_found"));
    assert!(sys.orders.borrow().is_empty());
}

/// The record said `hasMd = true` already: nothing to correct, the error stands, nothing written.
#[test]
fn md_present_with_a_record_in_step_is_an_error() {
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        vec![record(REC, RENDER_RECORD, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    let e = start_render(&drone(), &sys, ID, false).unwrap_err();
    assert!(e.contains("dms.md_present") && e.contains("\"status\":409"), "{e}");
    assert!(sys.ops().is_empty());
    // docling at a record docling after an earlier stage does not offer: the error as well
    let state = read_record_state(&sys, RENDER_RECORD, ID).unwrap();
    assert!(render_start(&state, true).unwrap_err().contains("dms.md_present"));
    // docling at a record it offers goes on (md from OCR judged ok); another family does not
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        vec![record(
            REC,
            RENDER_RECORD,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdStage": "ocr", "mdOutcome": "ok" }),
        )],
    );
    let state = read_record_state(&sys, RENDER_RECORD, ID).unwrap();
    assert_eq!(render_start(&state, true).unwrap(), Decision::Proceed);
    assert!(render_start(&state, false).unwrap_err().contains("dms.md_present"));
}

/// A gone document: its records of both kinds are deleted, with success.
#[test]
fn a_gone_document_deletes_its_records_with_success() {
    let caller = drone();
    let sys = system(
        None,
        vec![
            record(REC, RENDER_RECORD, json!({ "hasMd": false })),
            record("rec-u", UNPACK_RECORD, json!({})),
        ],
    );
    let out = atomically(&[&caller, &sys], || start_render(&caller, &sys, ID, false).map(answer)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert_eq!(
        sys.ops(),
        vec![json!({ "op": "delete", "id": REC }), json!({ "op": "delete", "id": "rec-u" })]
    );

    // the kernel's view: the renderer no longer reads the gone document; it reads its record
    let mut renderer = drone();
    renderer.views.clear();
    let sys = system(None, vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))]);
    let e = start_render(&renderer, &sys, ID, false).unwrap_err();
    assert_eq!(e, crate::not_found(ID), "a record it does not read tells nothing");
    renderer.query_items.push(sys.query_items[0].clone());
    let out = atomically(&[&renderer, &sys], || start_render(&renderer, &sys, ID, false).map(answer)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert_eq!(sys.ops(), vec![json!({ "op": "delete", "id": REC })]);
    // a document that exists but that the renderer cannot read: done, nothing deleted
    let sys = system(
        Some(document("application/pdf", &[])),
        vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))],
    );
    let out = start_render(&renderer, &sys, ID, false).map(answer).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert!(sys.ops().is_empty());

    // neither document nor record: not found
    assert!(
        start_render(&caller, &system(None, vec![]), ID, false)
            .unwrap_err()
            .contains("object.not_found")
    );
    // a document without a record: no family handles it
    let e = start_render(&caller, &system(Some(document("application/zip", &[])), vec![]), ID, false).unwrap_err();
    assert!(e.contains("dms.not_renderable") && e.contains("\"status\":409"), "{e}");
}

/// Only `object.not_found` means gone; another missing thing is an error that stands.
#[test]
fn only_object_not_found_means_gone() {
    struct Failing;
    impl crate::Host for Failing {
        fn get_view(&self, _id: &str) -> Result<Value, String> {
            Err(error("upload.not_found", "no upload", json!({})))
        }
        fn query(&self, _t: &str, _f: &Value) -> Result<Value, String> {
            Ok(json!([]))
        }
        fn order(&self, _ops: &Value) -> Result<Value, String> {
            panic!("no order")
        }
    }
    assert!(
        read_record_state(&Failing, RENDER_RECORD, ID)
            .unwrap_err()
            .contains("upload.not_found")
    );
    assert!(!crate::is_not_found("object.not_found as plain text"));
}

/// Copies that drifted apart go into the first update of `render`, which expects the version read;
/// nothing is written before.
#[test]
fn drifted_copies_go_into_the_first_update() {
    let sys = system(
        Some(document("Application/PDF; charset=binary", &[])),
        vec![record(REC, RENDER_RECORD, json!({ "mediaType": "image/png", "hasMd": true }))],
    );
    let Start::Proceed(state) = start_render(&drone(), &sys, ID, false).unwrap() else {
        panic!("proceed expected")
    };
    assert!(sys.ops().is_empty(), "nothing written yet");
    let mut attempt = Map::new();
    attempt.insert("mdStage".into(), json!("text"));
    assert_eq!(
        state.first_update(attempt).unwrap(),
        json!({ "ops": [{ "op": "update", "id": REC, "types": { RENDER_RECORD: { "hasMd": false, "mediaType": "application/pdf", "mdStage": "text", "inputSha256": "ab" } } }],
                "expectVersions": { REC: 7 } })
    );
    let sys = system(
        Some(document("application/pdf", &[])),
        vec![record(
            REC,
            RENDER_RECORD,
            json!({ "mediaType": "application/pdf", "hasMd": false }),
        )],
    );
    assert!(read_record_state(&sys, RENDER_RECORD, ID).unwrap().copies().is_empty());
}

/// More than one record for a document: the first by id is kept, the others are deleted by the
/// carrier after the guard.
#[test]
fn extra_records_are_deleted_after_the_guard() {
    let mut caller = drone();
    caller.may_on.push(("rec-2".into(), "write".into()));
    let sys = system(
        Some(document("application/pdf", &[])),
        vec![
            record("rec-2", RENDER_RECORD, json!({ "mediaType": "application/pdf", "hasMd": false })),
            record(REC, RENDER_RECORD, json!({ "mediaType": "application/pdf", "hasMd": false })),
        ],
    );
    let Start::Proceed(state) = start_render(&caller, &sys, ID, false).unwrap() else {
        panic!("proceed expected")
    };
    assert_eq!(state.record().unwrap().0, REC);
    assert_eq!(sys.ops(), vec![json!({ "op": "delete", "id": "rec-2" })]);
    // without write on the extra one: denied, nothing deleted
    let sys2 = system(
        Some(document("application/pdf", &[])),
        vec![record("rec-2", RENDER_RECORD, json!({})), record(REC, RENDER_RECORD, json!({}))],
    );
    assert!(start_render(&drone(), &sys2, ID, false).unwrap_err().contains("rights.denied"));
    assert!(sys2.orders.borrow().is_empty());
    assert_eq!(
        sys.queries.borrow()[0],
        json!({ "where": format!("documentId = '{ID}'"), "limit": 20 })
    );
}

/// `retry` resets: it proceeds with `md` present and heals only a gone document.
#[test]
fn retry_proceeds_where_render_heals() {
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))],
    );
    let state = read_record_state(&sys, RENDER_RECORD, ID).unwrap();
    assert_eq!(render_start(&state, false).unwrap(), Decision::Done(Healing::MdPresent));
    assert_eq!(retry_start(&state), Decision::Proceed);
    let gone = read_record_state(&system(None, vec![record(REC, RENDER_RECORD, json!({}))]), RENDER_RECORD, ID).unwrap();
    assert_eq!(retry_start(&gone), Decision::Done(Healing::DocumentGone));
    assert!(sys.ops().is_empty(), "deciding writes nothing");
}

/// The media type copied to records: lower case, without parameters.
#[test]
fn records_copy_the_media_type_normalized() {
    assert_eq!(normalize_media_type("Text/Plain; charset=utf-8"), "text/plain");
    assert_eq!(
        record_media_type(&document("Text/Plain; charset=utf-8", &[])).as_deref(),
        Some("text/plain")
    );
    assert_eq!(record_media_type(&json!({ "id": ID })), None);
}

/// The guard asks for `derive` on the document: a drone that may write its record but has no
/// `derive` is denied before anything is written, for frozen and other documents.
#[test]
fn the_guard_needs_derive_on_the_document() {
    for frozen in [false, true] {
        let mut doc = document("application/pdf", &[]);
        doc["frozen"] = json!(frozen);
        let sys = system(Some(doc), vec![record(REC, RENDER_RECORD, json!({ "hasMd": false }))]);
        let mut caller = Fake::new(json!({ "id": ID }));
        caller.may_on = vec![(REC.into(), "write".into())];
        let e = start_render(&caller, &sys, ID, false).unwrap_err();
        assert!(e.contains("rights.denied") && e.contains("derive"), "{e}");
        assert!(sys.orders.borrow().is_empty());
        caller.may_on.push((ID.into(), "derive".into()));
        assert!(matches!(start_render(&caller, &sys, ID, false).unwrap(), Start::Proceed(_)));
    }
}

/// The values that reset a record clear every field of an attempt and keep the copies.
#[test]
fn reset_values_clear_every_attempt_field() {
    use crate::records::{reset_render_values, reset_unpack_values};
    let r = reset_render_values("application/pdf", None);
    for f in [
        "mdStage",
        "mdOutcome",
        "mdTriedAt",
        "mdTool",
        "mdToolVersion",
        "mdPages",
        "mdChars",
        "mdTables",
        "mdNote",
        "imagesPending",
        "doclingOutcome",
        "doclingTries",
        "doclingBacklog",
        "doclingNote",
    ] {
        assert_eq!(r[f], Value::Null, "{f}");
    }
    assert_eq!(
        (r["mdTries"].clone(), r["hasMd"].clone(), r["mediaType"].clone()),
        (json!(0), json!(false), json!("application/pdf"))
    );
    let u = reset_unpack_values(Some("stale"), None);
    assert_eq!(u["unpackState"], "stale");
    assert_eq!(
        (u["unpackParts"].clone(), u["unpackTries"].clone(), u["unpackOutcome"].clone()),
        (json!(0), json!(0), Value::Null)
    );
}
