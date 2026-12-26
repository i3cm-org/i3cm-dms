//! Kernel 0.13.0-beta.2 answers module code's `get` of an object deleted earlier in the same order
//! with the object as it was before, marked `"deleted": true`. [`Host::get`] keeps answering
//! `object.not_found` for it; [`Host::get_view`] gives the kernel's answer as it is.

use serde_json::json;

use super::fake::{Fake, ID};
use crate::{Host, error_id, is_deleted_view, on_gone};

fn doc() -> serde_json::Value {
    json!({ "id": ID, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }],
            "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": {} })
}

#[test]
fn a_deleted_view_is_not_found_for_get_and_kept_for_get_view() {
    let mut v = doc();
    v["deleted"] = json!(true);
    let f = Fake::new(v);
    let e = f.get(ID).unwrap_err();
    assert_eq!(error_id(&e).as_deref(), Some("object.not_found"), "{e}");
    assert!(crate::is_not_found(&e));
    let raw = f.get_view(ID).unwrap();
    assert!(is_deleted_view(&raw));
    assert_eq!(raw["types"][0]["type"], "dms:Document");
    // a live view passes unchanged, also with `deleted: false`
    let mut live = doc();
    live["deleted"] = json!(false);
    assert_eq!(Fake::new(live.clone()).get(ID).unwrap(), live);
    assert!(!is_deleted_view(&doc()));
}

/// The read model of the Fake answers as the kernel: deleted in the order, `get_view` shows the
/// object as before with the mark, `get` does not find it; created and deleted in the order, both
/// do not find it.
#[test]
fn an_object_deleted_in_the_open_order_reads_as_gone() {
    let mut f = Fake::new(doc());
    f.live = true;
    f.order(&json!([{ "op": "delete", "id": ID }])).unwrap();
    assert!(crate::is_not_found(&f.get(ID).unwrap_err()));
    let raw = f.get_view(ID).unwrap();
    assert_eq!(raw["deleted"], true);
    assert_eq!(raw["id"], ID);
}

/// `onGone` at the end of an order that deleted the document and, before it, one of its loose
/// images and its rendering record: the loose image is not deleted a second time, and the record
/// is not read as live (no detach of a task part in front of its delete).
#[test]
fn on_gone_passes_over_objects_its_order_deleted_already() {
    let me = super::fake::CARRIER_ACCOUNT;
    let mut img = json!({ "id": "img-1", "created_by": me, "types": [{ "type": "dms:Image" }],
        "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": {} });
    img["deleted"] = json!(true);
    let mut rec = json!({ "id": "rrec-1", "types": [{ "type": "dms:RenderRecord" }, { "type": "tasks:Task" }],
        "parts": [{ "type": "dms:RenderRecord", "attributes": { "documentId": ID } },
                  { "type": "tasks:Task", "attributes": { "status": "open" } }], "references": {} });
    rec["deleted"] = json!(true);
    let mut f = Fake::new(doc());
    f.typed_queries = true;
    for v in [img.clone(), rec.clone()] {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    let ops = f.ops();
    let trace = f.trace.borrow();
    assert!(
        trace.iter().any(|t| t == "get img-1") && trace.iter().any(|t| t == "get rrec-1"),
        "{trace:?}"
    );
    assert!(!ops.iter().any(|o| o["id"] == "img-1"), "{ops:?}");
    assert!(!ops.iter().any(|o| o["op"] == "detach"), "{ops:?}");
    assert!(out["deleted"].as_u64().unwrap() <= 1, "{out}");
}
