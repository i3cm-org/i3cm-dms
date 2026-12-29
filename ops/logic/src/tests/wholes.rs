//! Parts of the module's wholes: an existing object becomes a part of a document or an image only
//! through the module's carriers, and a document or image type is not attached to an object of
//! another type (`guardDocument` on `link` at `container` and `document`, on an attach).

use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake};
use crate::wholes::{guard, guards};

const CHANNEL_ID: &str = "0b9f3c1e-5a4d-4e2b-9c11-7d2f6a8e4b10";
const DOC_ID: &str = "6f1e2d3c-4b5a-4978-8a6b-5c4d3e2f1a09";
const WHOLE_ID: &str = "a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d";
const ROOM_ID: &str = "11111111-2222-4333-8444-555555555555";
const PLAIN_CHANNEL: &str = "33333333-4444-4555-8666-777777777777";
const MAIL_ID: &str = "44444444-5555-4666-8777-888888888888";
const IMAGE_ID: &str = "55555555-6666-4777-8888-999999999999";
const PHOTO_ID: &str = "66666666-7777-4888-8999-aaaaaaaaaaaa";

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"].as_str().unwrap().to_string()
}

/// What the carrier `facets` reads: a channel made a document, a document, a room.
fn facets() -> Fake {
    Fake::default()
        .with(
            CHANNEL_ID,
            json!({ "id": CHANNEL_ID, "types": [{ "type": "dms:Channel" }, { "type": "dms:Document" }] }),
        )
        .with(DOC_ID, json!({ "id": DOC_ID, "types": [{ "type": "dms:Document" }] }))
        .with(ROOM_ID, json!({ "id": ROOM_ID, "types": [{ "type": "base:Room" }] }))
        .with(PLAIN_CHANNEL, json!({ "id": PLAIN_CHANNEL, "types": [{ "type": "dms:Channel" }] }))
        // created as a subtype: the subtype in `types`, the supertype's part in `parts`
        .with(
            MAIL_ID,
            json!({ "id": MAIL_ID, "types": [{ "type": "mail:Mail" }], "parts": [{ "type": "mail:Mail" }, { "type": "dms:Document" }] }),
        )
        .with(IMAGE_ID, json!({ "id": IMAGE_ID, "types": [{ "type": "dms:Image" }] }))
        .with(
            PHOTO_ID,
            json!({ "id": PHOTO_ID, "types": [{ "type": "photo:Photo" }], "parts": [{ "type": "photo:Photo" }, { "type": "dms:Image" }] }),
        )
}

fn clerk() -> Fake {
    Fake {
        me: "acct-clerk".into(),
        may: vec![
            "create@dms:Document".into(),
            "write@dms:Document".into(),
            "delete@dms:Document".into(),
        ],
        ..Fake::default()
    }
}

fn carrier() -> Fake {
    Fake {
        me: CARRIER_ACCOUNT.into(),
        ..Fake::default()
    }
}

/// Another module's carrier (`mail`).
fn mail_carrier() -> Fake {
    Fake {
        me: "acct-mail".into(),
        ..Fake::default()
    }
}

fn run(caller: &Fake, params: &Value) -> Result<Value, String> {
    let facets = facets();
    guard(
        caller,
        &|id: &str| crate::Host::get(&facets, id),
        &|| Ok(vec![CARRIER_ACCOUNT.to_string()]),
        &|account: &str| (account == "acct-mail").then(|| "mail".to_string()),
        params,
    )
}

/// The hook at the part's end of a link: `op` as the operation that made it.
fn part_link(reference: &str, end: &str, type_: &str, part: &str, op: Value) -> Value {
    json!({ "phase": "before", "on": "link", "type": type_, "id": part, "end": end, "other": WHOLE_ID,
            "reference": reference, "op": op })
}

fn container_link(from: &str) -> Value {
    let op = json!({ "op": "link", "reference": "dms:Document.container", "from": from, "to": WHOLE_ID });
    part_link("dms:Document.container", "container", "dms:Document", CHANNEL_ID, op)
}

fn image_link(from: &str) -> Value {
    let op = json!({ "op": "link", "reference": "dms:Image.document", "from": from, "to": WHOLE_ID });
    part_link("dms:Image.document", "document", "dms:Image", CHANNEL_ID, op)
}

/// The create hook of an attached type, as the kernel gives it for an `attach`.
fn attach(id: &str, type_: &str) -> Value {
    json!({ "phase": "before", "on": "create", "type": "dms:Document", "id": id,
            "op": { "op": "attach", "id": id, "types": { type_: {} } } })
}

/// The attach hook of `dms:Image`.
fn attach_hook(id: &str, type_: &str) -> Value {
    json!({ "phase": "before", "on": "attach", "type": "dms:Image", "id": id, "typeName": type_,
            "op": { "op": "attach", "id": id, "types": { type_: {} } } })
}

/// The attack: a clerk links an existing object (a channel made a document) as a part of a
/// throwaway document, to delete it with the whole. Refused at both part references, also when
/// the id is spelled in another form.
#[test]
fn a_clerk_does_not_make_an_existing_object_a_part() {
    for params in [
        container_link(CHANNEL_ID),
        image_link(CHANNEL_ID),
        container_link(&CHANNEL_ID.to_uppercase()),
        container_link(&CHANNEL_ID.replace('-', "")),
        container_link(&format!("{{{CHANNEL_ID}}}")),
        container_link(&format!("urn:uuid:{CHANNEL_ID}")),
    ] {
        assert!(guards(&params));
        let e = run(&clerk(), &params).unwrap_err();
        assert_eq!(error_id(&e), "dms.document_managed", "{params}");
        assert_eq!(crate::status_of("dms.document_managed"), 409);
    }
    // an existing document as well, not only one of another type
    let mut p = container_link(DOC_ID);
    p["id"] = json!(DOC_ID);
    assert_eq!(error_id(&run(&clerk(), &p).unwrap_err()), "dms.document_managed");
    let e: Value = serde_json::from_str(&run(&clerk(), &image_link(CHANNEL_ID)).unwrap_err()).unwrap();
    assert_eq!(e["params"]["what"], "document");
}

/// The module's carriers link existing objects as parts (its unpacking and rendering link new ones
/// anyway).
#[test]
fn the_carrier_links_an_existing_part() {
    assert!(run(&carrier(), &container_link(CHANNEL_ID)).is_ok());
    assert!(run(&carrier(), &image_link(CHANNEL_ID)).is_ok());
}

/// A part created in the same order (named by its local name) is linked by anyone the kernel lets
/// link, as the unpacking and rendering do.
#[test]
fn a_new_part_of_the_order_is_linked() {
    assert!(run(&clerk(), &container_link("part-1")).is_ok());
    assert!(run(&clerk(), &image_link("img")).is_ok());
    // a local name that is no id, though hex
    assert!(run(&clerk(), &container_link("deadbeef")).is_ok());
}

/// The links the kernel makes for a new object (a `create` with `sameWholeAs`, an object of a
/// clone): the operation is the `create`, the new object does not exist yet. They pass; so does a
/// link with the parameter `new` announced for a later kernel when it names the part's side
/// (`"id"`), but not one naming the whole's side or giving anything else.
#[test]
fn same_whole_and_clones_pass() {
    let create = json!({ "op": "create", "ref": "n", "sameRoomsAs": DOC_ID, "sameWholeAs": DOC_ID,
                         "types": { "dms:Document": { "title": "T" } } });
    let new_id = "99999999-8888-4777-8666-555555555555";
    let p = part_link("dms:Document.container", "container", "dms:Document", new_id, create);
    assert!(run(&clerk(), &p).is_ok());
    // a clone as its hooks see it: a create of the types taken over, in its first room
    let clone = json!({ "op": "create", "room": null, "types": { "dms:Document": { "title": "T" } } });
    assert!(
        run(
            &clerk(),
            &part_link("dms:Document.container", "container", "dms:Document", new_id, clone)
        )
        .is_ok()
    );
    // `new` naming the part's side
    let mut p = container_link(CHANNEL_ID);
    p["new"] = json!("id");
    assert!(run(&clerk(), &p).is_ok());
    // an operation the guard does not know, or none: not new
    for op in [json!({ "op": "update", "id": CHANNEL_ID }), Value::Null] {
        assert!(
            run(
                &clerk(),
                &part_link("dms:Document.container", "container", "dms:Document", CHANNEL_ID, op)
            )
            .is_err()
        );
    }
    // `new` naming the whole's side, an id, `true` or a guessed side name: not the part
    for n in [json!("other"), json!(CHANNEL_ID), json!(WHOLE_ID), json!(true), json!("holder")] {
        let mut p = container_link(CHANNEL_ID);
        p["new"] = n;
        assert!(run(&clerk(), &p).is_err());
    }
}

/// Other ends and events pass: the whole's end, other references, unlinking a part.
#[test]
fn other_links_and_unlinks_pass() {
    let mut whole_end = container_link(CHANNEL_ID);
    whole_end["end"] = json!("parts");
    assert!(!guards(&whole_end));
    assert!(run(&clerk(), &whole_end).is_ok());
    let mut other = container_link(CHANNEL_ID);
    other["reference"] = json!("dms:Document.duplicateOf");
    assert!(run(&clerk(), &other).is_ok());
    let mut unlink = container_link(CHANNEL_ID);
    unlink["on"] = json!("unlink");
    assert!(!guards(&unlink));
    assert!(run(&clerk(), &unlink).is_ok());
    // a plain create or update is not this guard's
    let create =
        json!({ "phase": "before", "on": "create", "type": "dms:Document", "op": { "op": "create", "types": { "dms:Document": {} } } });
    assert!(!guards(&create));
}

/// A document type is not attached to an object of another type (a channel, a room) by a clerk;
/// the module's carriers may.
#[test]
fn a_document_type_is_not_attached_to_a_channel() {
    for (id, t) in [
        (PLAIN_CHANNEL, "dms:Document"),
        (ROOM_ID, "dms:Document"),
        (ROOM_ID, "mail:Attachment"),
    ] {
        let p = attach(id, t);
        assert!(guards(&p));
        let e = run(&clerk(), &p).unwrap_err();
        assert_eq!(error_id(&e), "dms.document_managed", "{p}");
        assert!(run(&carrier(), &p).is_ok());
    }
    // an image type likewise, through the attach hook of dms:Image
    let p = attach_hook(ROOM_ID, "dms:Image");
    assert!(guards(&p));
    assert_eq!(error_id(&run(&clerk(), &p).unwrap_err()), "dms.document_managed");
    assert!(run(&carrier(), &p).is_ok());
    // a subtype of an image (the attach hook of dms:Image runs for it at an object that is no image)
    let p = attach_hook(PLAIN_CHANNEL, "photo:Photo");
    assert_eq!(error_id(&run(&clerk(), &p).unwrap_err()), "dms.document_managed");
    // a document subtype to a channel
    assert_eq!(
        error_id(&run(&clerk(), &attach(PLAIN_CHANNEL, "mail:Mail")).unwrap_err()),
        "dms.document_managed"
    );
}

/// What still attaches: a subtype of a document to a document, an object of the same order,
/// another module's carrier with a type of its own, other types on an image.
#[test]
fn attaches_that_pass() {
    assert!(run(&clerk(), &attach(DOC_ID, "mail:Attachment")).is_ok(), "a subtype to a document");
    assert!(run(&clerk(), &attach("x", "dms:Document")).is_ok(), "an object of the order");
    assert!(
        run(&mail_carrier(), &attach(ROOM_ID, "mail:Attachment")).is_ok(),
        "the mail carrier, its own type"
    );
    assert!(
        run(&mail_carrier(), &attach(ROOM_ID, "dms:Document")).is_err(),
        "not dms:Document itself"
    );
    // another type attached to an image (a task, say), also to one created as a subtype of it
    for id in [IMAGE_ID, PHOTO_ID] {
        assert!(run(&clerk(), &attach_hook(id, "tasks:Task")).is_ok(), "{id}");
        assert!(run(&clerk(), &attach_hook(id, "photo:Retouched")).is_ok(), "{id}");
    }
    // a document created as a subtype (`types` the subtype, `dms:Document` in `parts`) takes
    // another subtype from a clerk
    assert!(run(&clerk(), &attach(MAIL_ID, "mail:Attachment")).is_ok(), "a subtype to a mail");
    // an object the carrier does not find counts as no document
    assert!(run(&clerk(), &attach("22222222-3333-4444-8555-666666666666", "dms:Document")).is_err());
}

/// The hooks are declared, routed to `guardDocument`, and the component dispatches to this guard.
#[test]
fn the_part_hooks_are_declared() {
    let module = include_str!("../../../../i3cm/module.ts");
    for h in [
        r#"{ type: "dms:Document", on: "link", end: "container", phase: "before", op: "guardDocument" }"#,
        r#"{ type: "dms:Image", on: "link", end: "document", phase: "before", op: "guardDocument" }"#,
        r#"{ type: "dms:Image", on: "attach", phase: "before", op: "guardDocument" }"#,
        r#"{ type: "dms:Document", on: "create", phase: "before", op: "guardDocument" }"#,
    ] {
        assert!(module.contains(h), "{h}");
    }
    let types = include_str!("../../../../i3cm/types/documents.ts");
    assert_eq!(types.matches("@partOf").count(), 2, "the two part references");
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains("\"guardDocument\" if dms_logic::wholes::guards(&params) =>"));
    // the arms in order: a delete first, then the part guards, then the mark of new content (a
    // match takes the first arm that fits)
    let delete = component.find("\"guardDocument\" if params.get(\"on\")").unwrap();
    let parts = component.find("\"guardDocument\" if dms_logic::wholes::guards").unwrap();
    let pending = component
        .find("\"guardDocument\" if !dms_logic::content::gives_content_pending")
        .unwrap();
    assert!(delete < parts && parts < pending, "{delete} {parts} {pending}");
}

/// A document deleted with a whole of another reference (a kernel folder, say: the kernel runs
/// its delete hooks with `deletedWith`) needs the kernel's right to delete it as a whole object
/// (`may(id, "delete")`), as a delete by name of it would: the right on the whole, or on a type
/// attached to the part later, does not delete it. The module's carriers pass.
#[test]
fn a_document_deleted_with_a_whole_needs_the_right_on_the_document() {
    let facets = facets();
    let params = json!({ "phase": "before", "on": "delete", "type": "dms:Document", "id": DOC_ID,
                         "deletedWith": WHOLE_ID, "op": { "op": "delete", "id": WHOLE_ID } });
    let delete = |caller: &Fake, params: &Value| {
        crate::content::guard_delete(
            caller,
            &|id: &str| crate::Host::get(&facets, id),
            &|| Ok(vec![CARRIER_ACCOUNT.to_string()]),
            params,
        )
    };
    let person = |may: &[&str]| Fake {
        me: "acct-person".into(),
        may: may.iter().map(|a| a.to_string()).collect(),
        ..Fake::default()
    };
    // only an attached folder type's right: refused
    let e = delete(&person(&["delete@base:Folder"]), &params).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied", "{e}");
    assert_eq!(error_id(&delete(&person(&[]), &params).unwrap_err()), "rights.denied");
    // a right on one type alone is not the right on the whole object
    assert!(delete(&person(&["delete@dms:Document"]), &params).is_err());
    // the right on the whole object (a clerk: `delete` on an original type), the carrier
    assert!(delete(&person(&["delete@dms:Document", "delete"]), &params).is_ok());
    assert!(delete(&carrier(), &params).is_ok());
    // without the part's id: refused, the operation's id (the whole) does not stand in
    let mut no_id = params.clone();
    no_id.as_object_mut().unwrap().remove("id");
    assert!(delete(&person(&["delete"]), &no_id).is_err());
}

/// A hidden document deleted with a whole: the kernel answers `false` to a rights question on an
/// object the caller cannot see, so the hook refuses; deleted by name, a document `facets` does
/// not find is the kernel's.
#[test]
fn a_hidden_document_deleted_with_a_whole_is_refused() {
    let blind = Fake::default();
    let with_whole = json!({ "phase": "before", "on": "delete", "type": "dms:Document", "id": DOC_ID,
                             "deletedWith": WHOLE_ID, "op": { "op": "delete", "id": WHOLE_ID } });
    let by_name = json!({ "phase": "before", "on": "delete", "type": "dms:Document", "id": DOC_ID,
                          "op": { "op": "delete", "id": DOC_ID } });
    let delete = |caller: &Fake, params: &Value| {
        crate::content::guard_delete(
            caller,
            &|id: &str| crate::Host::get(&blind, id),
            &|| Ok(vec![CARRIER_ACCOUNT.to_string()]),
            params,
        )
    };
    let folder_admin = Fake {
        me: "acct-folders".into(),
        may: vec!["delete@base:Folder".into()],
        ..Fake::default()
    };
    assert_eq!(error_id(&delete(&folder_admin, &with_whole).unwrap_err()), "rights.denied");
    assert!(delete(&folder_admin, &by_name).is_ok());
    assert!(delete(&carrier(), &with_whole).is_ok());
}

/// Another module's subtype of a document, deleted by name: the right on one of its own types
/// outside `dms`, the base and the task part deletes it (the kernel then asks its own rule), also
/// when it carries types of further modules (a campaign's recipient, a send log) and a folder;
/// the right on the folder type alone does not. Deleted with a whole, the kernel's right on the
/// whole object counts, never one on an attached type.
#[test]
fn a_subtype_is_deleted_with_the_right_on_one_own_type() {
    let mail = Fake::default().with(
        MAIL_ID,
        json!({ "id": MAIL_ID,
                "types": [{ "type": "mail:Mail" }, { "type": "massmail:Recipient" }, { "type": "mail:SendLog" },
                          { "type": "base:Folder" }, { "type": "tasks:Task" }],
                "parts": [{ "type": "mail:Mail" }, { "type": "dms:Document" }] }),
    );
    let folder = Fake::default().with(
        MAIL_ID,
        json!({ "id": MAIL_ID, "types": [{ "type": "base:Folder" }], "parts": [{ "type": "base:Folder" }, { "type": "dms:Document" }] }),
    );
    let deleter = |arts: &[&str]| Fake {
        me: "acct-person".into(),
        may: arts.iter().map(|a| a.to_string()).collect(),
        ..Fake::default()
    };
    let by_name = json!({ "phase": "before", "on": "delete", "type": "dms:Document", "id": MAIL_ID,
                          "op": { "op": "delete", "id": MAIL_ID } });
    let mut with_whole = by_name.clone();
    with_whole["deletedWith"] = json!(WHOLE_ID);
    let delete = |caller: &Fake, facets: &Fake, params: &Value| {
        crate::content::guard_delete(
            caller,
            &|id: &str| crate::Host::get(facets, id),
            &|| Ok(vec![CARRIER_ACCOUNT.to_string()]),
            params,
        )
    };
    assert!(delete(&deleter(&["delete@mail:Mail"]), &mail, &by_name).is_ok());
    assert!(delete(&deleter(&["delete@massmail:Recipient"]), &mail, &by_name).is_ok());
    assert!(delete(&deleter(&["delete@base:Folder"]), &mail, &by_name).is_err());
    assert!(delete(&deleter(&["delete@base:Folder"]), &folder, &by_name).is_err());
    // with a whole: only the right on the whole object
    assert!(delete(&deleter(&["delete@base:Folder"]), &mail, &with_whole).is_err());
    assert!(delete(&deleter(&["delete@mail:Mail"]), &mail, &with_whole).is_err());
    assert!(delete(&deleter(&["delete@mail:Mail", "delete"]), &mail, &with_whole).is_ok());
}
