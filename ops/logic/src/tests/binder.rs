//! `intoBinder`: an upload into a binder becomes a document in every room of the binder, created
//! where the caller may create documents, and is filed into the binder by the carrier.

use serde_json::{Value, json};

use super::fake::Fake;
use crate::into_binder;

const NOW: &str = "2026-12-28T10:00:00Z";

fn room(id: &str, parent: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": { "parent": [parent] } })
}

/// The carrier `system`: a binder lying in `rooms`, the plain rooms `room-a` and `room-b`, a
/// channel's room `room-ch`, and the document the import creates (`doc-new`).
fn system(rooms: &[&str]) -> Fake {
    let mut s = Fake::default()
        .with("binder-1", json!({ "id": "binder-1", "types": [{ "type": "dms:Binder" }], "rooms": rooms }))
        .with("room-a", room("room-a", "room-x"))
        .with("room-b", room("room-b", "room-x"))
        .with("room-dms", room("room-dms", "root"))
        .with(
            "room-ch",
            json!({ "id": "room-ch", "types": [{ "type": "base:Room" }], "references": { "parent": ["room-dms"], "channel": ["ch-1"] } }),
        )
        .with("ch-1", json!({ "id": "ch-1", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": ["room-ch"] } }))
        .with(
            "doc-new",
            json!({ "id": "doc-new", "types": [{ "type": "dms:Document" }], "content": { "sha256": "abcd", "mediaType": "application/pdf" } }),
        )
        .creating(json!({ "dms-import": "doc-new" }));
    s.rooms = json!({ "dms": "room-dms", "dms-work": "room-work", "dms-nobody": "room-nobody" });
    s
}

/// The identity of the call, which answers for the caller who uploads.
fn caller(may: &[(&str, &str)]) -> Fake {
    Fake {
        may_caller_on: may.iter().map(|(i, a)| (i.to_string(), a.to_string())).collect(),
        ..Fake::default()
    }
}

fn upload() -> Value {
    json!({ "folder": "binder-1", "ticket": "tk_1", "filename": "a.pdf", "mediaType": "application/pdf" })
}

/// The document lies in every room of the binder where the caller may create documents, but the
/// channel's room and the reserved rooms: created in the first, placed in the others and filed by
/// the carrier; the answer says whether the caller reads it.
#[test]
fn the_document_lies_in_every_room_of_the_binder() {
    let s = system(&["room-a", "room-ch", "room-b", "room-work"]);
    let c = caller(&[
        ("room-b", "create@dms:Document"),
        ("room-a", "create@dms:Document"),
        ("doc-new", "read"),
    ]);
    let out = into_binder(&c, &s, &upload(), NOW).unwrap();
    assert_eq!(out, json!({ "object": "doc-new", "readable": true }));
    let ops = s.ops();
    let create = ops.iter().find(|o| o["op"] == "create").unwrap();
    assert_eq!(create["room"], "room-a", "created where the caller may create: {ops:?}");
    assert!(create["types"]["dms:Document"].is_object());
    assert!(
        ops.iter().all(|o| o["op"] != "link" || o["reference"] != "dms:Document.channel"),
        "no channel"
    );
    assert!(ops.iter().all(|o| o["reference"] != "dms:Document.concerns"), "no concerns");
    let tail: Vec<Value> = ops.iter().rev().take(2).rev().cloned().collect();
    assert_eq!(
        tail,
        vec![
            json!({ "op": "place", "id": "doc-new", "room": "room-b" }),
            json!({ "op": "link", "reference": "base:Folder.items", "from": "binder-1", "to": "doc-new" }),
        ]
    );
    assert!(c.ops().is_empty(), "the caller writes nothing itself");
}

/// A caller who may not read the document afterwards still uploads: the carrier files it.
#[test]
fn the_answer_says_whether_the_caller_reads_it() {
    let s = system(&["room-a"]);
    let out = into_binder(&caller(&[("room-a", "create@dms:Document")]), &s, &upload(), NOW).unwrap();
    assert_eq!(out, json!({ "object": "doc-new", "readable": false }));
    assert_eq!(
        s.ops().last().unwrap(),
        &json!({ "op": "link", "reference": "base:Folder.items", "from": "binder-1", "to": "doc-new" })
    );
}

/// No room left: the module room `dms`, where the right is asked.
#[test]
fn without_a_room_left_the_module_room() {
    let s = system(&["room-ch", "room-nobody"]);
    let out = into_binder(&caller(&[("room-dms", "create@dms:Document")]), &s, &upload(), NOW).unwrap();
    assert_eq!(out["object"], "doc-new");
    let ops = s.ops();
    assert_eq!(ops.iter().find(|o| o["op"] == "create").unwrap()["room"], "room-dms");
    assert!(ops.iter().all(|o| o["op"] != "place"), "{ops:?}");
}

/// The right to create documents counts only in a room where the document is created: a right in
/// the channel's room (passed over) or none at all refuses the upload before anything is written.
#[test]
fn the_create_right_counts_in_a_room_of_the_document() {
    for may in [vec![("room-ch", "create@dms:Document")], vec![]] {
        let s = system(&["room-a", "room-ch"]);
        let e = into_binder(&caller(&may), &s, &upload(), NOW).unwrap_err();
        assert!(e.contains("rights.denied") && e.contains("create"), "{e}");
        assert!(s.ops().is_empty(), "{:?}", s.ops());
    }
}

/// The caller comes from the context only; a frozen folder or an object that is no folder is
/// refused.
#[test]
fn the_caller_is_no_input() {
    let s = system(&["room-a"]);
    let c = caller(&[("room-a", "create@dms:Document")]);
    let mut p = upload();
    p["caller"] = json!("acct-other");
    let e = into_binder(&c, &s, &p, NOW).unwrap_err();
    assert!(e.contains("\"param\":\"caller\""), "{e}");
    let s = system(&["room-a"]).with(
        "binder-1",
        json!({ "id": "binder-1", "types": [{ "type": "dms:Binder" }], "rooms": ["room-a"], "frozen": true }),
    );
    let e = into_binder(&c, &s, &upload(), NOW).unwrap_err();
    assert!(e.contains("object.frozen"), "{e}");
    let mut p = upload();
    p["folder"] = json!("doc-new");
    let e = into_binder(&c, &system(&["room-a"]), &p, NOW).unwrap_err();
    assert!(e.contains("\"param\":\"folder\""), "{e}");
    assert!(s.ops().is_empty());
}

/// A room of the binder where the caller may not create documents gets no placement: the upload
/// gives no one more reading than the caller could.
#[test]
fn only_rooms_where_the_caller_may_create_get_the_document() {
    let s = system(&["room-a", "room-b"]);
    let c = caller(&[("room-b", "create@dms:Document")]);
    into_binder(&c, &s, &upload(), NOW).unwrap();
    let ops = s.ops();
    assert_eq!(ops.iter().find(|o| o["op"] == "create").unwrap()["room"], "room-b");
    assert!(ops.iter().all(|o| o["op"] != "place"), "{ops:?}");
}

/// Only a binder or a type that extends it takes an upload; a free folder of the kernel is refused
/// before anything is written.
#[test]
fn only_binders_take_an_upload() {
    let c = caller(&[("room-a", "create@dms:Document")]);
    let s = system(&["room-a"]).with(
        "binder-1",
        json!({ "id": "binder-1", "types": [{ "type": "base:Folder" }], "rooms": ["room-a"] }),
    );
    let e = into_binder(&c, &s, &upload(), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"folder\""), "{e}");
    assert!(s.ops().is_empty());
    // a subtype of the binder, read with its part `dms:Binder`
    let s = system(&["room-a"]).with(
        "binder-1",
        json!({ "id": "binder-1", "types": [{ "type": "x:Ledger" }], "parts": [{ "type": "dms:Binder", "attributes": {} }], "rooms": ["room-a"] }),
    );
    assert!(into_binder(&c, &s, &upload(), NOW).is_ok());
}
