//! Clones (`{"op": "clone"}` of the kernel): where the types carry the clone marks, and what the
//! hook `onCloned` does for each object of a clone.

use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::on_cloned;

/// The source of the clone `ID`.
const SOURCE: &str = "00000000-0000-0000-0000-0000000000c1";
const ARCHIVE: &str = "00000000-0000-0000-0000-0000000000a1";
const ARCHIVE_CLONE: &str = "00000000-0000-0000-0000-0000000000a2";
const RR: &str = "dms:RenderRecord";

/// A document view: `media`, `texts`, the references and the attributes of `dms:Document` given,
/// and the further types `types` with their attributes.
fn document(id: &str, media: &str, texts: &[&str], refs: Value, attrs: Value, types: &[(&str, Value)]) -> Value {
    let mut ts = vec![json!({ "type": "dms:Document", "implied": false })];
    let mut parts = vec![json!({ "type": "dms:Document", "attributes": attrs })];
    for (t, a) in types {
        ts.push(json!({ "type": t, "implied": false }));
        parts.push(json!({ "type": t, "attributes": a }));
    }
    json!({
        "id": id,
        "types": ts,
        "parts": parts,
        "content": { "sha256": "bbbb", "mediaType": media, "size": 10, "filename": "a.bin" },
        "texts": texts,
        "references": refs,
    })
}

fn run(f: &Fake, from: Option<&str>) -> Result<Value, String> {
    let mut params = json!({ "phase": "after", "on": "create", "type": "dms:Document", "id": ID, "op": "onCloned" });
    if let Some(s) = from {
        params["clonedFrom"] = json!(s);
    }
    on_cloned(f, &params)
}

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"].as_str().unwrap().to_string()
}

/// An object that is no clone (an import, a part an unpacker stores, an image a renderer stores)
/// passes at once: the hook reads and writes nothing.
#[test]
fn a_create_that_is_no_clone_passes() {
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[]));
    assert_eq!(run(&f, None).unwrap(), json!({ "cloned": false }));
    let mut p = json!({ "id": ID, "clonedFrom": "" });
    assert_eq!(on_cloned(&f, &p).unwrap(), json!({ "cloned": false }));
    p["clonedFrom"] = Value::Null;
    assert_eq!(on_cloned(&f, &p).unwrap(), json!({ "cloned": false }));
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // the component answers without impersonating the carrier
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains(
        r#""onCloned" if params.get("clonedFrom").and_then(Value::as_str).is_none_or(str::is_empty) => Ok(json!({ "cloned": false })),"#
    ));
}

/// A clone of a document gets the records new content gets: the content hook does not run for
/// content taken over, so without the hook a clone would never be rendered. It is rendered anew:
/// its record says `hasMd = false` and the `md` taken over (whose images were not cloned) is ended
/// in the same order, after the record is made. The records are not looked up.
#[test]
fn a_cloned_document_is_rendered_anew() {
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[]));
    let out = run(&f, Some(SOURCE)).unwrap();
    assert_eq!(out["cloned"], true, "{out}");
    assert_eq!(out["content"]["records"], json!(["render"]), "{out}");
    let ops = f.ops();
    let create = ops.iter().find(|o| o["op"] == "create").expect("a record");
    assert_eq!(create["types"][RR]["documentId"], ID);
    assert_eq!(create["types"][RR]["hasMd"], false);
    assert_eq!(create["types"][RR]["inputSha256"], "bbbb");
    assert!(
        ops.iter().all(|o| o["id"] != SOURCE && o["to"] != SOURCE),
        "nothing at the source: {ops:?}"
    );
    assert!(f.queries.borrow().is_empty(), "no records looked up: {:?}", f.queries.borrow());

    let f = Fake::new(document(
        ID,
        "application/pdf",
        &["dms:md", "dms:mdplain"],
        json!({}),
        json!({ "title": "a" }),
        &[],
    ));
    run(&f, Some(SOURCE)).unwrap();
    let ops = f.ops();
    let record = ops.iter().position(|o| o["op"] == "create").unwrap();
    assert_eq!(ops[record]["types"][RR]["hasMd"], false);
    let ended = ops
        .iter()
        .position(|o| o == &json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }));
    assert!(ended.is_some_and(|e| e > record), "md ended after the record: {ops:?}");
    assert_eq!(f.orders.borrow().len(), 1, "one order");

    // a mail is not rendered: its texts stay
    let mut mail = document(
        ID,
        "message/rfc822",
        &["dms:md", "dms:mdplain"],
        json!({}),
        json!({ "title": "a" }),
        &[],
    );
    mail["content"]["mediaType"] = json!("message/rfc822");
    let f = Fake::new(mail);
    run(&f, Some(SOURCE)).unwrap();
    assert!(f.ops().iter().all(|o| o["op"] != "text"), "{:?}", f.ops());
}

/// A clone of an archive is unpacked anew: the kernel leaves the work type (a `@noFreeze` facet)
/// and the log (`@noClone`) out, so the hook attaches the work for the clone's content; otherwise
/// the transaction hook `checkArchives` would refuse the clone. Its table of contents stays until
/// the unpacking replaces it.
#[test]
fn a_cloned_archive_is_unpacked_anew() {
    let f = Fake::new(document(
        ID,
        "application/zip",
        &["dms:md"],
        json!({}),
        json!({ "title": "a" }),
        &[],
    ));
    let out = run(&f, Some(SOURCE)).unwrap();
    assert!(out["content"]["records"].as_array().unwrap().contains(&json!("unpack")), "{out}");
    let ops = f.ops();
    let attach = ops.iter().find(|o| o["op"] == "attach").expect("the work");
    assert_eq!(
        attach,
        &json!({ "op": "attach", "id": ID, "type": "dms:UnpackPending", "values": { "sha256": "bbbb" } })
    );
    assert!(ops.iter().all(|o| o["op"] != "text"), "{ops:?}");
}

/// An archive inside an archive, cloned with the outer one: it gets the id of the outer clone and
/// its own unpacking, in one order.
#[test]
fn a_nested_archive_cloned_with_its_whole() {
    let attrs = json!({ "title": "inner.zip", "archiveId": ARCHIVE, "archivePath": "inner.zip", "archiveSha256": "aaaa" });
    let outer = document(
        ARCHIVE_CLONE,
        "application/zip",
        &[],
        json!({}),
        json!({ "title": "outer.zip" }),
        &[],
    );
    let mut outer = outer;
    outer["content"]["sha256"] = json!("aaaa");
    let f = Fake::new(document(
        ID,
        "application/zip",
        &[],
        json!({ "container": [ARCHIVE_CLONE] }),
        attrs,
        &[],
    ))
    .with(ARCHIVE_CLONE, outer);
    let out = run(&f, Some(SOURCE)).unwrap();
    assert_eq!(out["archiveId"], "set", "{out}");
    let ops = f.ops();
    assert_eq!(
        ops[0],
        json!({ "op": "update", "id": ID, "types": { "dms:Document": { "archiveId": ARCHIVE_CLONE } } })
    );
    assert!(
        ops.iter().any(|o| o["op"] == "attach" && o["type"] == "dms:UnpackPending"),
        "{ops:?}"
    );
    assert_eq!(f.orders.borrow().len(), 1, "one order");
}

/// A part cloned with its archive hangs at the clone of the archive while its `archiveId` names the
/// source's archive: set to the clone's id in the order of the content work, without reading the
/// source.
#[test]
fn a_part_cloned_with_its_archive_names_the_clone() {
    let attrs = json!({ "title": "p", "archiveId": ARCHIVE, "archivePath": "a/p.pdf", "archiveSha256": "aaaa" });
    let f = Fake::new(document(
        ID,
        "application/pdf",
        &[],
        json!({ "container": [ARCHIVE_CLONE] }),
        attrs,
        &[],
    ));
    let out = run(&f, Some(SOURCE)).unwrap();
    assert_eq!(out["archiveId"], "set", "{out}");
    let ops = f.ops();
    assert_eq!(
        ops[0],
        json!({ "op": "update", "id": ID, "types": { "dms:Document": { "archiveId": ARCHIVE_CLONE } } })
    );
    // path and hash of the archive's content stay: the clone of the archive has the same content
    assert!(ops[0]["types"]["dms:Document"].get("archivePath").is_none());
    assert!(ops.iter().any(|o| o["op"] == "create"), "and its record: {ops:?}");
    assert_eq!(f.orders.borrow().len(), 1, "one order");
}

/// A file of an archive cloned alone would hang at the same archive as a second part at the same
/// path: refused, nothing written. The kernel's marker tells: only the object the clone operation
/// names gets `op.ref`. Values the clone gives (an `archiveId` of another archive in `types`) do
/// not hide it; a part cloned along with its archive has no `ref` and passes. The source is not
/// read.
#[test]
fn a_part_is_cloned_only_with_its_archive() {
    let named = |f: &Fake| {
        on_cloned(
            f,
            &json!({ "phase": "after", "on": "create", "type": "dms:Document", "id": ID, "clonedFrom": SOURCE,
                     "op": { "op": "create", "ref": "c", "room": "room-a", "types": {} } }),
        )
    };
    for archive_id in [json!(ARCHIVE), json!(ARCHIVE_CLONE), Value::Null] {
        let attrs = json!({ "title": "p", "archiveId": archive_id, "archivePath": "a/p.pdf" });
        let f = Fake::new(document(ID, "application/pdf", &[], json!({ "container": [ARCHIVE] }), attrs, &[]));
        let e = named(&f).unwrap_err();
        assert_eq!(error_id(&e), "dms.part_clone", "{archive_id}: {e}");
        assert!(f.ops().is_empty(), "{:?}", f.ops());
    }
    assert_eq!(crate::status_of("dms.part_clone"), 409);
    // a part cloned along (no `ref`) whose `archiveId` happens to name the archive it hangs at
    let attrs = json!({ "title": "p", "archiveId": ARCHIVE, "archivePath": "a/p.pdf" });
    let f = Fake::new(document(ID, "application/pdf", &[], json!({ "container": [ARCHIVE] }), attrs, &[]));
    let mut p = json!({ "id": ID, "clonedFrom": SOURCE, "op": { "op": "create", "room": "room-a", "types": {} } });
    assert!(on_cloned(&f, &p).unwrap().get("archiveId").is_none());
    // `ref: null` is no ref
    p["op"]["ref"] = Value::Null;
    assert!(on_cloned(&f, &p).is_ok());
    // a document the operation names that lies in no archive passes
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[]));
    assert_eq!(named(&f).unwrap()["cloned"], true);
}

/// A loose part of a frozen archive cloned: `containerOf` and `looseOf` are not taken over, so the
/// clone is a document of its own, and loses what tied it to the archive.
#[test]
fn a_cloned_loose_part_is_a_document_of_its_own() {
    let attrs = json!({ "title": "p", "archiveId": ARCHIVE, "archivePath": "a/p.pdf", "archiveSha256": "aaaa" });
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), attrs, &[]));
    let out = run(&f, Some(SOURCE)).unwrap();
    assert_eq!(out["archiveId"], "cleared", "{out}");
    assert_eq!(
        f.ops()[0],
        json!({ "op": "update", "id": ID, "types": { "dms:Document": { "archiveId": null, "archiveSha256": null, "archivePath": null } } })
    );
    // a plain document clone has nothing of an archive to clear
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[]));
    let out = run(&f, Some(SOURCE)).unwrap();
    assert!(out.get("archiveId").is_none(), "{out}");
    assert!(f.ops().iter().all(|o| o["op"] != "update"), "{:?}", f.ops());
}

/// A clone in the room of a channel whose switch `einvoiceDetection` is on gets the reading of
/// e-invoices like a new document there (the log of the source is not taken over).
#[test]
fn a_clone_in_a_detecting_channel_room_gets_the_einvoice_work() {
    let mut v = document(ID, "application/pdf", &[], json!({}), json!({ "title": "Invoice" }), &[]);
    v["rooms"] = json!(["room-ch"]);
    let channel = json!({ "id": "ch-1", "types": [ { "type": "dms:Channel" } ],
        "parts": [ { "type": "dms:Channel", "attributes": { "name": "Invoices", "kind": "mailbox", "state": "active", "einvoiceDetection": true } } ],
        "references": { "channelRoom": ["room-ch"] } });
    let room = json!({ "id": "room-ch", "types": [ { "type": "base:Room" } ], "references": { "channel": ["ch-1"] } });
    let f = Fake::new(v).with("ch-1", channel).with("room-ch", room);
    let out = run(&f, Some(SOURCE)).unwrap();
    assert!(out["content"]["records"].as_array().unwrap().contains(&json!("einvoice")), "{out}");
    assert!(
        f.ops()
            .contains(&json!({ "op": "attach", "id": ID, "type": "dms:EInvoicePending", "values": { "einvoiceSha256": "bbbb" } }))
    );
}

/// A clone whose order gives `contentPending` in `types` (values the clone operation gives are in
/// `op.types` of the create hooks): refused by `guardDocument` for anyone but the module.
#[test]
fn a_clone_cannot_give_the_mark_of_new_content() {
    let params = json!({ "phase": "before", "on": "create", "type": "dms:Document", "clonedFrom": SOURCE,
        "op": { "op": "create", "ref": "c", "room": "room-a", "types": { "dms:Document": { "title": "a", "contentPending": "application/pdf" } } } });
    assert!(crate::content::gives_content_pending(&params));
    let caller = Fake {
        me: "clerk-1".into(),
        ..Default::default()
    };
    let e = crate::guard_document(&caller, &Fake::default(), &["carrier-1".to_string()], &params).unwrap_err();
    assert_eq!(error_id(&e), "dms.document_managed", "{e}");
    // without it (the attribute is not taken over) the guard has nothing to look at
    let mut plain = params.clone();
    plain["op"]["types"]["dms:Document"] = json!({ "title": "a" });
    assert!(!crate::content::gives_content_pending(&plain));
}

/// `i3cm/types/documents.ts` with every run of white space made one space.
fn types() -> String {
    super::flat_of(include_str!("../../../../i3cm/types/documents.ts"))
}

/// The class decorators of `class` (between the end of its comment and `export class`).
fn deco_of(types: &str, class: &str) -> String {
    let from = types
        .find(&format!("export class {class} {{"))
        .or_else(|| types.find(&format!("export class {class} extends ")))
        .unwrap_or_else(|| panic!("{class}"));
    let start = types[..from].rfind("*/").unwrap() + 2;
    types[start..from].trim().to_string()
}

/// The declarations in the body of `class`, one per entry.
fn body_of(class: &str) -> Vec<String> {
    let src = include_str!("../../../../i3cm/types/documents.ts");
    let from = src
        .find(&format!("export class {class} {{"))
        .or_else(|| src.find(&format!("export class {class} extends ")))
        .unwrap();
    let body = &src[from..from + src[from..].find("\n}").unwrap()];
    body.lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('/') && !l.starts_with('*'))
        .map(String::from)
        .collect()
}

/// The name a declaration of a body declares.
fn name_of(decl: &str) -> &str {
    let mut d = decl;
    while let Some(rest) = d.strip_prefix('@') {
        d = rest.split_once(' ').map_or("", |(_, r)| r);
    }
    d.split(['!', '?', ':']).next().unwrap()
}

/// The clone marks of the module's types, as the developer documentation lists them:
/// - `@notClonable` on what a copy would break or falsify: the channel (its room takes one channel,
///   its released documents one channel each, its readers' rights and the room's filing rule come
///   from the module), the images (a clone is rendered anew; a clerk may not create images), the
///   records and the failure marks of the upgrade (a second work item for the same document);
/// - `@noClone` on the facets of earlier versions and on the logs (a clone is unpacked and read
///   anew; a clerk may not create them);
/// - no mark on the work types: they are `@noFreeze` facets, which a clone leaves out by default;
/// - documents and binders clonable: a clone needs `create` on these types only.
#[test]
fn the_types_carry_their_clone_marks() {
    let types = types();
    for class in ["Channel", "Image", "RenderRecord", "UnpackRecord", "UpgradeFailure"] {
        assert!(
            deco_of(&types, class).contains("@notClonable"),
            "{class}: {}",
            deco_of(&types, class)
        );
    }
    for class in ["Rendition", "UnpackAttempt", "EInvoiceLog", "UnpackLog"] {
        let d = deco_of(&types, class);
        assert!(d.contains("@noClone") && d.contains("@requires(Document)"), "{class}: {d}");
    }
    for class in ["UnpackPending", "EInvoicePending"] {
        let d = deco_of(&types, class);
        assert!(
            d.contains("@requires(Document) @noFreeze"),
            "a work type left out by default: {class}: {d}"
        );
        assert!(!d.contains("@noClone"), "{class}: the default leaves it out: {d}");
    }
    for class in ["Document", "Binder", "ChannelFault", "RejectedCases", "ScanSource"] {
        let d = deco_of(&types, class);
        assert!(!d.contains("@noClone") && !d.contains("@notClonable"), "{class}: {d}");
    }
    assert!(!types.contains("@keepOnClone"));
    // no value unique per room or tenant: a clone into the same room never collides (every
    // duplicate of a content is stored)
    assert!(!types.contains("@unique"), "a unique value would collide in a clone");

    // the attributes and references of a document a clone does not take over
    let left_out = [
        "source",
        "channel",
        "archiveRun",
        "containerOf",
        "looseOf",
        "unpackState",
        "contentPending",
    ];
    for decl in body_of("Document") {
        let name = name_of(&decl).to_string();
        assert_eq!(
            decl.contains("@noClone"),
            left_out.contains(&name.as_str()),
            "Document.{name}: {decl}"
        );
        if decl.contains("@noClone") {
            assert!(decl.starts_with("@noClone"), "first, so the other checks find the rest: {decl}");
            assert!(
                !decl.contains("@partOf") && !decl.contains("!:"),
                "never on a part or required: {decl}"
            );
        }
    }
    // no other type marks an attribute or a reference
    for class in ["Image", "Binder", "UnpackLog", "Channel", "RenderRecord"] {
        for decl in body_of(class) {
            assert!(!decl.contains("@noClone"), "{class}: {decl}");
        }
    }
    // the decorators come from the kernel's library
    let first = include_str!("../../../../i3cm/types/documents.ts").lines().next().unwrap();
    assert!(
        first.contains(" noClone, notClonable,") && first.ends_with(r#"} from "@i3cm/lib";"#),
        "{first}"
    );
}

/// The hook is declared after creates of documents, as a hook operation that
/// impersonates the carrier `system`.
#[test]
fn the_clone_hook_is_declared() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "onCloned", impersonates: ["system"], hookOnly: true }"#));
    assert!(flat.contains(r#"{ type: "dms:Document", on: "create", phase: "after", op: "onCloned" }"#));
    assert!(!flat.contains(r#"{ type: "dms:Image", on: "create""#), "images are not clonable");
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains("dms_logic::on_cloned_at(&Kernel(&system), &params, Some(&now()))"));
}
