use serde_json::{Map, Value, json};

use super::fake::{Fake, ID, atomically};
use crate::records::{RenderStart, UnpackStart, reconcile_render, reconcile_unpack, record_media_type};
use crate::{error, normalize_media_type};

const REC: &str = "rec-1";

fn document(media: &str, texts: &[&str]) -> Value {
    json!({ "id": ID, "rooms": ["room-d"], "content": { "mediaType": media, "sha256": "ab" }, "texts": texts })
}

fn render_record(values: Value) -> Value {
    json!({ "id": REC, "_version": 7, "types": [{ "type": "dms:RenderRecord" }],
            "parts": [{ "type": "dms:RenderRecord", "attributes": values }], "references": { "document": [ID] } })
}

fn system(doc: Option<Value>, record: Option<Value>) -> Fake {
    let mut f = Fake::default();
    if let Some(d) = doc {
        f = f.with(ID, d);
    }
    if let Some(r) = record {
        f.query_items = vec![json!({ "id": REC })];
        f = f.with(REC, r);
    }
    f
}

/// The start of `render`: reconcile, answer `done` when the work is done.
fn render_start(system: &Fake) -> Result<Value, String> {
    match reconcile_render(system, ID)? {
        RenderStart::Done(answer) => Ok(answer),
        RenderStart::Proceed(_) => Ok(json!({ "proceed": true })),
    }
}

fn healed(system: &Fake) -> bool {
    system
        .ops()
        .iter()
        .any(|o| o["op"] == "update" && o["id"] == REC && o["types"]["dms:RenderRecord"]["hasMd"] == true)
}

/// A record saying `hasMd = false` at a document with `md`: success with `done: "md_present"`, the
/// order holds the correction and no text or image.
#[test]
fn md_present_heals_the_record_and_answers_success() {
    let caller = Fake::default();
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        Some(render_record(
            json!({ "documentId": ID, "mediaType": "application/pdf", "hasMd": false, "mdTries": 0 }),
        )),
    );
    let out = atomically(&[&caller, &sys], || render_start(&sys)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "md_present" }));
    assert!(healed(&sys), "the record is corrected: {:?}", sys.ops());
    assert_eq!(sys.ops().len(), 1, "one update, nothing else");
    assert!(
        !sys.ops()
            .iter()
            .chain(caller.ops().iter())
            .any(|o| o["op"] == "text" || o["op"] == "create")
    );
    assert!(caller.ops().is_empty());
}

/// Red probe: the test host keeps no savepoints. An operation that writes the correction and then
/// answers with the error `dms.md_present` loses the correction.
#[test]
fn an_error_answer_would_discard_the_correction() {
    let caller = Fake::default();
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        Some(render_record(json!({ "documentId": ID, "hasMd": false }))),
    );
    let out = atomically(&[&caller, &sys], || {
        render_start(&sys)?;
        Err::<Value, _>(error("dms.md_present", "the document has md already", json!({ "id": ID })))
    });
    assert!(out.unwrap_err().contains("dms.md_present"));
    assert!(!healed(&sys), "an error takes back the whole order");
}

/// The record said `hasMd = true` already: nothing to correct, the error stands and nothing is
/// written.
#[test]
fn md_present_with_a_record_in_step_is_an_error() {
    let sys = system(
        Some(document("application/pdf", &["dms:md"])),
        Some(render_record(
            json!({ "documentId": ID, "mediaType": "application/pdf", "hasMd": true }),
        )),
    );
    let e = render_start(&sys).unwrap_err();
    assert!(e.contains("dms.md_present") && e.contains("\"status\":409"), "{e}");
    assert!(sys.ops().is_empty());
}

/// A record whose document is gone is deleted, with success.
#[test]
fn a_gone_document_deletes_its_record_with_success() {
    let caller = Fake::default();
    let sys = system(None, Some(render_record(json!({ "documentId": ID, "hasMd": false }))));
    let out = atomically(&[&caller, &sys], || render_start(&sys)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert_eq!(sys.ops(), vec![json!({ "op": "delete", "id": REC })]);

    // neither document nor record: the kernel's error stands
    let none = system(None, None);
    assert!(render_start(&none).unwrap_err().contains("object.not_found"));
    // a document without a record: no family handles it
    let e = render_start(&system(Some(document("application/zip", &[])), None)).unwrap_err();
    assert!(e.contains("dms.not_renderable") && e.contains("\"status\":409"), "{e}");
}

/// Copies that drifted apart are corrected with the first update of `render`, which expects the
/// version read at the start; nothing is written before.
#[test]
fn drifted_copies_go_into_the_first_update() {
    let sys = system(
        Some(document("Application/PDF; charset=binary", &[])),
        Some(render_record(json!({ "documentId": ID, "mediaType": "image/png", "hasMd": true }))),
    );
    let RenderStart::Proceed(state) = reconcile_render(&sys, ID).unwrap() else {
        panic!("proceed expected")
    };
    assert!(sys.ops().is_empty(), "nothing written yet");
    assert_eq!(state.record, REC);
    let mut attempt = Map::new();
    attempt.insert("mdStage".into(), json!("text"));
    assert_eq!(
        state.first_update(attempt),
        json!({ "ops": [{ "op": "update", "id": REC, "types": { "dms:RenderRecord": { "hasMd": false, "mediaType": "application/pdf", "mdStage": "text" } } }],
                "expectVersions": { REC: 7 } })
    );
    // in step: no copies
    let sys = system(
        Some(document("application/pdf", &[])),
        Some(render_record(
            json!({ "documentId": ID, "mediaType": "application/pdf", "hasMd": false }),
        )),
    );
    let RenderStart::Proceed(state) = reconcile_render(&sys, ID).unwrap() else {
        panic!("proceed expected")
    };
    assert!(state.copies.is_empty());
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

fn unpack_record(values: Value) -> Value {
    json!({ "id": REC, "_version": 3, "types": [{ "type": "dms:UnpackRecord" }],
            "parts": [{ "type": "dms:UnpackRecord", "attributes": values }] })
}

/// A frozen archive (no loose parts): the record is closed with `skipped`, answered with success.
#[test]
fn a_frozen_archive_closes_its_record_with_success() {
    let caller = Fake::default();
    let mut doc = document("application/zip", &[]);
    doc["frozen"] = json!(true);
    let sys = system(
        Some(doc.clone()),
        Some(unpack_record(json!({ "documentId": ID, "unpackTries": 0 }))),
    );
    let out = atomically(&[&caller, &sys], || match reconcile_unpack(&sys, ID)? {
        UnpackStart::Done(a) => Ok(a),
        UnpackStart::Proceed(_) => panic!("done expected"),
    })
    .unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "frozen_archive" }));
    assert_eq!(
        sys.ops(),
        vec![
            json!({ "op": "update", "id": REC, "types": { "dms:UnpackRecord": { "unpackOutcome": "skipped", "unpackState": null, "unpackNote": "frozen" } } })
        ]
    );
    // closed already: nothing written, the same answer
    let sys = system(
        Some(doc),
        Some(unpack_record(
            json!({ "documentId": ID, "unpackOutcome": "skipped", "unpackNote": "frozen" }),
        )),
    );
    assert!(matches!(reconcile_unpack(&sys, ID).unwrap(), UnpackStart::Done(_)));
    assert!(sys.ops().is_empty());

    // gone, not an archive, not frozen
    let sys = system(None, Some(unpack_record(json!({ "documentId": ID }))));
    assert!(matches!(reconcile_unpack(&sys, ID).unwrap(), UnpackStart::Done(a) if a["done"] == "document_gone"));
    assert!(
        reconcile_unpack(&system(Some(document("application/pdf", &[])), None), ID)
            .unwrap_err()
            .contains("dms.not_an_archive")
    );
    let sys = system(
        Some(document("application/zip", &[])),
        Some(unpack_record(json!({ "documentId": ID }))),
    );
    assert!(matches!(reconcile_unpack(&sys, ID).unwrap(), UnpackStart::Proceed(s) if s.record == REC && s.version == Some(json!(3))));
}

/// The record is looked up by `documentId`, as the carrier.
#[test]
fn records_are_found_by_document_id() {
    let sys = system(
        Some(document("application/pdf", &[])),
        Some(render_record(json!({ "documentId": ID, "hasMd": false }))),
    );
    reconcile_render(&sys, ID).unwrap();
    let q = sys.queries.borrow();
    assert_eq!(q[0]["where"], format!("documentId = '{ID}'"));
}
