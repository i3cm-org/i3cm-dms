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

fn image(id: &str, refs: Value) -> Value {
    json!({
        "id": id,
        "types": [ { "type": "dms:Image", "implied": false } ],
        "parts": [ { "type": "dms:Image", "attributes": { "name": "p1.png" } } ],
        "content": { "sha256": "cccc", "mediaType": "image/png", "size": 10, "filename": "p1.png" },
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
/// content taken over, so without the hook a clone would never be rendered. A clone that has `md`
/// already gets its record with `hasMd`.
#[test]
fn a_cloned_document_gets_its_own_rendering_record() {
    let source = document(SOURCE, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[]);
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[])).with(SOURCE, source.clone());
    let out = run(&f, Some(SOURCE)).unwrap();
    assert_eq!(out["cloned"], true, "{out}");
    assert_eq!(out["content"]["records"], json!(["render"]), "{out}");
    let ops = f.ops();
    let create = ops.iter().find(|o| o["op"] == "create").expect("a record");
    assert_eq!(create["types"][RR]["documentId"], ID);
    assert_eq!(create["types"][RR]["hasMd"], false);
    assert_eq!(create["types"][RR]["inputSha256"], "bbbb");
    // nothing is written at the source
    assert!(ops.iter().all(|o| o["id"] != SOURCE && o["to"] != SOURCE), "{ops:?}");

    let f = Fake::new(document(
        ID,
        "application/pdf",
        &["dms:md", "dms:mdplain"],
        json!({}),
        json!({ "title": "a" }),
        &[],
    ))
    .with(SOURCE, source);
    run(&f, Some(SOURCE)).unwrap();
    let ops = f.ops();
    assert_eq!(ops.iter().find(|o| o["op"] == "create").unwrap()["types"][RR]["hasMd"], true);
    // the texts taken over stay
    assert!(ops.iter().all(|o| o["op"] != "text"), "{ops:?}");
}

/// A clone of an archive whose unpacking was still open: the kernel leaves the work type out (it is
/// marked `@noFreeze`), so the hook attaches it for the clone's content; otherwise the
/// transaction hook `checkArchives` would refuse the clone. An archive whose log of the same
/// content came along (with its parts) gets no work.
#[test]
fn a_cloned_archive_gets_its_unpacking() {
    let source = document(
        SOURCE,
        "application/zip",
        &[],
        json!({}),
        json!({ "title": "a" }),
        &[("dms:UnpackPending", json!({ "sha256": "bbbb" }))],
    );
    let f = Fake::new(document(ID, "application/zip", &[], json!({}), json!({ "title": "a" }), &[])).with(SOURCE, source);
    let out = run(&f, Some(SOURCE)).unwrap();
    assert!(out["content"]["records"].as_array().unwrap().contains(&json!("unpack")), "{out}");
    let attach = f.ops().into_iter().find(|o| o["op"] == "attach").expect("the work");
    assert_eq!(attach["id"], ID);
    assert_eq!(attach["type"], "dms:UnpackPending");
    assert_eq!(attach["values"]["sha256"], "bbbb");

    let log = (
        "dms:UnpackLog",
        json!({ "sha256": "bbbb", "tool": "t", "at": "2026-12-01T00:00:00Z", "partCount": 2, "byteCount": 9 }),
    );
    let source = document(
        SOURCE,
        "application/zip",
        &[],
        json!({}),
        json!({ "title": "a" }),
        std::slice::from_ref(&log),
    );
    let f = Fake::new(document(ID, "application/zip", &[], json!({}), json!({ "title": "a" }), &[log])).with(SOURCE, source);
    run(&f, Some(SOURCE)).unwrap();
    assert!(f.ops().iter().all(|o| o["op"] != "attach"), "{:?}", f.ops());
}

/// A part cloned with its archive hangs at the clone of the archive; its `archiveId` is set to the
/// clone's id, so that a search of the clone's parts finds it.
#[test]
fn a_part_cloned_with_its_archive_names_the_clone() {
    let attrs = json!({ "title": "p", "archiveId": ARCHIVE, "archivePath": "a/p.pdf", "archiveSha256": "aaaa" });
    let source = document(
        SOURCE,
        "application/pdf",
        &[],
        json!({ "container": [ARCHIVE] }),
        attrs.clone(),
        &[],
    );
    let f = Fake::new(document(
        ID,
        "application/pdf",
        &[],
        json!({ "container": [ARCHIVE_CLONE] }),
        attrs,
        &[],
    ))
    .with(SOURCE, source);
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
}

/// A file of an archive cloned alone would hang at the same archive as a second part at the same
/// path: refused, nothing written.
#[test]
fn a_part_is_cloned_only_with_its_archive() {
    let attrs = json!({ "title": "p", "archiveId": ARCHIVE, "archivePath": "a/p.pdf" });
    let source = document(
        SOURCE,
        "application/pdf",
        &[],
        json!({ "container": [ARCHIVE] }),
        attrs.clone(),
        &[],
    );
    let f = Fake::new(document(ID, "application/pdf", &[], json!({ "container": [ARCHIVE] }), attrs, &[])).with(SOURCE, source);
    let e = run(&f, Some(SOURCE)).unwrap_err();
    assert_eq!(error_id(&e), "dms.part_clone", "{e}");
    assert_eq!(crate::status_of("dms.part_clone"), 409);
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A loose part of a frozen archive cloned: `containerOf` and `looseOf` are not taken over, so the
/// clone is a document of its own, and loses what tied it to the archive.
#[test]
fn a_cloned_loose_part_is_a_document_of_its_own() {
    let attrs = json!({ "title": "p", "archiveId": ARCHIVE, "archivePath": "a/p.pdf", "archiveSha256": "aaaa" });
    let source = document(
        SOURCE,
        "application/pdf",
        &[],
        json!({ "containerOf": [ARCHIVE] }),
        json!({ "title": "p", "archiveId": ARCHIVE, "looseOf": ARCHIVE }),
        &[],
    );
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), attrs, &[])).with(SOURCE, source);
    let out = run(&f, Some(SOURCE)).unwrap();
    assert_eq!(out["archiveId"], "cleared", "{out}");
    assert_eq!(
        f.ops()[0],
        json!({ "op": "update", "id": ID, "types": { "dms:Document": { "archiveId": null, "archiveSha256": null, "archivePath": null } } })
    );
    // a plain document clone has nothing of an archive to clear
    let f = Fake::new(document(ID, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[])).with(
        SOURCE,
        document(SOURCE, "application/pdf", &[], json!({}), json!({ "title": "a" }), &[]),
    );
    let out = run(&f, Some(SOURCE)).unwrap();
    assert!(out.get("archiveId").is_none(), "{out}");
    assert!(f.ops().iter().all(|o| o["op"] != "update"), "{:?}", f.ops());
}

/// An image comes along with the clone of its document; cloned alone it would be a second image of
/// the same name at the same document (and a loose image belongs to its frozen document): refused.
#[test]
fn an_image_is_cloned_only_with_its_document() {
    let along = Fake::new(image(ID, json!({ "document": [ARCHIVE_CLONE] }))).with(SOURCE, image(SOURCE, json!({ "document": [ARCHIVE] })));
    assert_eq!(run(&along, Some(SOURCE)).unwrap(), json!({ "cloned": true }));
    assert!(along.ops().is_empty(), "{:?}", along.ops());

    let alone = Fake::new(image(ID, json!({ "document": [ARCHIVE] }))).with(SOURCE, image(SOURCE, json!({ "document": [ARCHIVE] })));
    assert_eq!(error_id(&run(&alone, Some(SOURCE)).unwrap_err()), "dms.part_clone");
    let loose = Fake::new(image(ID, json!({ "of": [ARCHIVE] }))).with(SOURCE, image(SOURCE, json!({ "of": [ARCHIVE] })));
    assert_eq!(error_id(&run(&loose, Some(SOURCE)).unwrap_err()), "dms.part_clone");
    assert!(alone.ops().is_empty() && loose.ops().is_empty());
}

/// `i3cm/types/documents.ts` with every run of white space made one space.
fn types() -> String {
    super::flat_of(include_str!("../../../../i3cm/types/documents.ts"))
}

/// The class decorators of `class` (between the end of its comment and `export class`).
fn deco_of(types: &str, class: &str) -> String {
    let from = types.find(&format!("export class {class} {{")).unwrap_or_else(|| panic!("{class}"));
    let start = types[..from].rfind("*/").unwrap() + 2;
    types[start..from].trim().to_string()
}

/// The declarations in the body of `class`, one per entry.
fn body_of(class: &str) -> Vec<String> {
    let src = include_str!("../../../../i3cm/types/documents.ts");
    let from = src.find(&format!("export class {class} {{")).unwrap();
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
///   from the module), the records and the failure marks of the upgrade (a second work item for the
///   same document);
/// - `@noClone` on the facets of earlier versions and on the log of a reading whose data lies with
///   the source in another module;
/// - no mark on the work types: they are `@noFreeze` facets, which a clone leaves out by default;
/// - documents, binders, images and the logs of unpacking clonable.
#[test]
fn the_types_carry_their_clone_marks() {
    let types = types();
    for class in ["Channel", "RenderRecord", "UnpackRecord", "UpgradeFailure"] {
        assert!(
            deco_of(&types, class).contains("@notClonable"),
            "{class}: {}",
            deco_of(&types, class)
        );
    }
    for class in ["Rendition", "UnpackAttempt", "EInvoiceLog"] {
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
    for class in [
        "Document",
        "Binder",
        "Image",
        "UnpackLog",
        "ChannelFault",
        "RejectedCases",
        "ScanSource",
    ] {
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

/// The hook is declared after creates of documents and images, as a hook operation that
/// impersonates the carrier `system`.
#[test]
fn the_clone_hook_is_declared() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "onCloned", impersonates: ["system"], hookOnly: true }"#));
    assert!(flat.contains(r#"{ type: "dms:Document", on: "create", phase: "after", op: "onCloned" }"#));
    assert!(flat.contains(r#"{ type: "dms:Image", on: "create", phase: "after", op: "onCloned" }"#));
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains("dms_logic::on_cloned_at(&Kernel(&system), &params, Some(&now()))"));
}
