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
/// images and its rendering record: the kernel's query no longer lists them, so the hook deletes
/// only the loose image still live, and nothing it deleted already.
#[test]
fn on_gone_passes_over_objects_its_order_deleted_already() {
    let me = super::fake::CARRIER_ACCOUNT;
    let image = |id: &str| {
        json!({ "id": id, "created_by": me, "types": [{ "type": "dms:Image" }],
            "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": {} })
    };
    let mut gone_image = image("img-1");
    gone_image["deleted"] = json!(true);
    let mut rec = json!({ "id": "rrec-1", "types": [{ "type": "dms:RenderRecord" }, { "type": "tasks:Task" }],
        "parts": [{ "type": "dms:RenderRecord", "attributes": { "documentId": ID } },
                  { "type": "tasks:Task", "attributes": { "status": "open" } }], "references": {} });
    rec["deleted"] = json!(true);
    let mut f = Fake::new(doc());
    f.typed_queries = true;
    for v in [gone_image, image("img-2"), rec] {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    let out = on_gone(&f, &json!({ "id": ID, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "img-2" })]);
    assert_eq!(out, json!({ "deleted": 1 }));
}

/// `ends` of an object deleted earlier in the same order: not found, as `get`; `ends_view` lists
/// its links as the kernel does.
#[test]
fn ends_of_a_deleted_object_are_not_found() {
    let mut v = doc();
    v["references"] = json!({ "parts": ["p-1", "p-2"] });
    v["deleted"] = json!(true);
    let f = Fake::new(v);
    let e = f.ends(ID, "parts", 0, 10).unwrap_err();
    assert_eq!(error_id(&e).as_deref(), Some("object.not_found"), "{e}");
    assert_eq!(f.ends_view(ID, "parts", 0, 10).unwrap(), json!(["p-1", "p-2"]));
    // a live object answers its ends
    let mut live = doc();
    live["references"] = json!({ "parts": ["p-1"] });
    assert_eq!(Fake::new(live).ends(ID, "parts", 0, 10).unwrap(), json!(["p-1"]));
}
