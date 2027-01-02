use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID, atomically};
use crate::render;
use crate::render::has_data_uri;

const NOW: &str = "2026-11-28T21:30:00Z";
const REC: &str = "rec-1";
const RR: &str = "dms:RenderRecord";
const HASH: &str = "sha256:abc";

/// The document as the carrier sees it; `rendition` is the state of its record.
fn doc(media: &str, texts: &[&str], rendition: Option<(&str, i64)>, images: &[&str]) -> Value {
    let mut v = json!({
        "id": ID, "rooms": ["room-d"], "types": [{ "type": "dms:Document" }],
        "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }], "texts": texts,
        "content": { "sha256": "abc", "mediaType": media },
        "references": if images.is_empty() { json!({}) } else { json!({ "images": images }) },
    });
    if let Some((stage, tries)) = rendition {
        v["_record"] = json!({ "mdStage": stage, "mdTries": tries, "mdNote": "old" });
    }
    v
}

/// The rendering record of a document view from [`doc`], version 7.
fn record_of(view: &Value) -> Value {
    let media = crate::normalize_media_type(view["content"]["mediaType"].as_str().unwrap_or(""));
    let mut attrs = json!({ "documentId": ID, "mediaType": media, "hasMd": crate::view::has_text(view, "dms:md"), "mdTries": 0 });
    // the record's work is on the document's current content
    if let Some(sha) = view["content"]["sha256"].as_str() {
        attrs["inputSha256"] = json!(sha);
    }
    if let Some(r) = view.get("_record").and_then(Value::as_object) {
        for (k, v) in r {
            attrs[k] = v.clone();
        }
    }
    json!({ "id": REC, "_version": 7, "types": [{ "type": RR }], "parts": [{ "type": RR, "attributes": attrs }], "references": { "document": [ID] } })
}

/// The renderer (reads the document, writes the record, has `derive`) and the carrier (reads the
/// document and finds its record).
fn hosts(view: Value) -> (Fake, Fake) {
    let mut caller = Fake::new(json!({ "id": ID }));
    caller.may_on = vec![(REC.into(), "write".into()), (ID.into(), "derive".into())];
    let record = record_of(&view);
    let mut system = Fake::new(view).with(REC, record.clone());
    system.query_items.push(record);
    system.live = super::fake::read_model();
    (caller, system)
}

fn ok_params() -> Value {
    json!({
        "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "docling", "toolVersion": "2.5", "pages": 3, "tables": 1,
        "md": "# A\n\n![](images/img-001.png/img-001.png)",
        "images": [ { "ticket": "tk_i", "mediaType": "IMAGE/PNG", "name": "img-001.png", "page": 1, "caption": "Logo" } ],
    })
}

/// Params of a call without texts.
fn bare(stage: &str, outcome: &str) -> Value {
    json!({ "id": ID, "contentHash": HASH, "stage": stage, "outcome": outcome, "tool": "t" })
}

/// The first write is one update of the record in the renderer's identity, bound to its version;
/// images and `md` follow as the carrier: linking an image to its document as a part needs the
/// right to write the document, which a renderer does not have. `mdplain` is left to the text hook.
#[test]
fn ok_writes_the_record_as_the_renderer_and_images_and_texts_as_the_carrier() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1 }));
    assert_eq!(
        *caller.orders.borrow(),
        vec![json!({ "ops": [{ "op": "update", "id": REC, "types": { RR: {
                "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1, "mdTriedAt": NOW, "mdTool": "docling", "hasMd": true,
                "mdToolVersion": "2.5", "mdNote": null, "imagesPending": null, "mdPages": 3, "mdChars": null, "mdTables": 1 } } }],
            "expectVersions": { REC: 7 } })]
    );
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-img-00000000-0000-0000-0000-000000000001-0", "room": "room-d", "types": { "dms:Image": { "name": "img-001.png", "page": 1, "caption": "Logo" } } }),
            json!({ "op": "content", "id": "dms-img-00000000-0000-0000-0000-000000000001-0", "mediaType": "image/png", "filename": "img-001.png", "ticket": "tk_i" }),
            json!({ "op": "link", "reference": "dms:Image.document", "from": "dms-img-00000000-0000-0000-0000-000000000001-0", "to": ID }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](images/img-001.png/img-001.png)" }),
        ]
    );
}

/// Tries count per family at the record (same family +1, a new family 1, the first 1); optional
/// values of an earlier attempt are cleared.
#[test]
fn tries_count_per_family_and_old_optional_values_are_cleared() {
    let (mut caller, mut system) = hosts(doc("application/pdf", &[], Some(("docling", 2)), &[]));
    system.share_live(&mut caller);
    assert_eq!(render(&caller, &system, &bare("docling", "failed"), NOW).unwrap()["tries"], 3);
    let op = &caller.ops()[0];
    assert_eq!(op["op"], "update");
    assert_eq!(op["types"][RR]["mdTries"], 3);
    assert!(op["types"][RR]["mdNote"].is_null() && op["types"][RR].get("mdNote").is_some());
    assert_eq!(op["types"][RR]["hasMd"], false);
    // no texts without ok; the third failure at the last stage gives the rendering up: the task of
    // the role responsible for the preparation, attached to the record by the carrier
    assert_eq!(
        system.ops(),
        crate::task::attach_ops(
            REC,
            &format!("Rendering of document {ID} given up: stage docling failed 3 times"),
            "dms:preparationResponsible"
        )
    );

    let (caller, system) = hosts(doc("application/pdf", &[], Some(("docling", 1)), &[]));
    assert_eq!(render(&caller, &system, &bare("text", "poor"), NOW).unwrap()["tries"], 1);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    assert_eq!(render(&caller, &system, &bare("text", "empty"), NOW).unwrap()["tries"], 1);
}

#[test]
fn checks_refuse_before_anything_is_written() {
    let cases: Vec<(Value, Value, &str)> = vec![
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t", "md": " " }),
            "dms.render_ok_without_texts",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t" }),
            "dms.render_ok_without_texts",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a" }),
            "\"param\":\"mdplain\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a" }),
            "\"param\":\"contentHash\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": "sha256:other", "stage": "docling", "outcome": "ok", "tool": "t", "md": "a" }),
            "dms.content_changed",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "empty", "tool": "t", "md": "a" }),
            "dms.render_payload_without_ok",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed", "tool": "t", "images": [ { "ticket": "u", "mediaType": "image/png", "name": "a.png" } ] }),
            "dms.render_payload_without_ok",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t", "md": "![](data:image/png;base64,AAAA)" }),
            "dms.md_inline_image",
        ),
        (
            doc("message/rfc822", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "text", "outcome": "ok", "tool": "t", "md": "a" }),
            "dms.render_mail",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "vision", "outcome": "ok", "tool": "t" }),
            "\"param\":\"stage\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "great", "tool": "t" }),
            "\"param\":\"outcome\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed", "tool": "t", "pages": -1 }),
            "\"param\":\"pages\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed" }),
            "\"param\":\"tool\"",
        ),
    ];
    for (view, p, expected) in cases {
        let (caller, system) = hosts(view);
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{expected}: nothing written");
    }
}

#[test]
fn image_names_are_unique_in_the_call() {
    let mut p = ok_params();
    p["images"] = json!([ { "ticket": "u1", "mediaType": "image/png", "name": "a.png" }, { "ticket": "u2", "mediaType": "image/png", "name": "a.png" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let e: serde_json::Value = serde_json::from_str(&render(&caller, &system, &p, NOW).unwrap_err()).unwrap();
    assert_eq!(
        (e["error_id"].as_str(), e["status"].as_i64()),
        (Some("dms.image_name_taken"), Some(400)),
        "a fault of the call"
    );

    let mut p = ok_params();
    p["images"] = json!([ { "ticket": "u1", "mediaType": "image/png", "name": "../x.png" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("images.name"));
}

#[test]
fn a_renderer_that_cannot_read_the_document_writes_nothing() {
    let system = Fake::new(doc("application/pdf", &[], None, &[]));
    let caller = Fake::default();
    assert!(render(&caller, &system, &ok_params(), NOW).is_err());
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

#[test]
fn data_uris_are_recognized_and_prose_is_not() {
    assert!(has_data_uri("![x](data:image/png;base64,AAA)"));
    assert!(has_data_uri("<img src=\"DATA:image/svg+xml,<svg/>\">"));
    assert!(!has_data_uri("Results (data: 5 items) follow."));
    assert!(!has_data_uri("metadata:image/png;"));
    assert!(!has_data_uri("data:text"));
}

#[test]
fn data_uris_without_media_type_or_with_spaces_are_recognized() {
    assert!(has_data_uri("![](data:;base64,SGVsbG8=)"));
    assert!(has_data_uri("![](data:,Hello)"));
    assert!(has_data_uri("![](data: image/png;base64,AAA)"));
    assert!(has_data_uri("![](data:x-custom/foo;base64,AAA)"));
    assert!(has_data_uri("![](data:image/svg+xml,%3Csvg%3E)"));
}

#[test]
fn image_names_are_plain_and_unique_regardless_of_case() {
    for bad in [
        ".hidden.png",
        "a\0b.png",
        "a\nb.png",
        "a)b.png",
        "a]b.png",
        "<x>.png",
        " a.png",
        "a?.png",
        &"x".repeat(201),
    ] {
        assert!(!crate::render::is_plain_name(bad), "{bad:?}");
    }
    for good in ["img-001.png", "Seite_2.jpeg", "a.b.c.webp", &"x".repeat(200)] {
        assert!(crate::render::is_plain_name(good), "{good:?}");
    }
    let mut p = ok_params();
    p["images"] = json!([ { "ticket": "u1", "mediaType": "image/png", "name": "Img-1.png" }, { "ticket": "u2", "mediaType": "image/png", "name": "img-1.PNG" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("dms.image_name_taken"));
}

/// A document rendered again (`md` ended by hand) still has the images of its earlier `md`; the
/// renderer numbers its images from `img-001` again. With `ok` the carrier deletes the old ones
/// (read page by page) after the renderer's order, in one order with the new images and the texts;
/// other outcomes leave them.
#[test]
fn ok_replaces_the_images_of_an_earlier_md() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let mut view = doc("application/pdf", &[], Some(("docling", 1)), &["i0"]);
    view["referencesTruncated"] = json!(["images"]);
    let (caller, mut system) = hosts(view);
    system.images = (0..500).map(|i| format!("i{i}")).collect();
    render(&caller, &system, &ok_params(), NOW).unwrap();
    assert!(
        system
            .ops()
            .iter()
            .any(|o| o["op"] == "create" && o["types"]["dms:Image"]["name"] == "img-001.png")
    );
    let orders = system.orders.borrow();
    assert_eq!(orders.len(), 1, "deletes, new images and texts in one order");
    let ops = orders[0].as_array().unwrap();
    let deleted: Vec<_> = ops
        .iter()
        .filter(|o| o["op"] == "delete")
        .map(|o| o["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(deleted, (0..500).map(|i| format!("i{i}")).collect::<Vec<_>>());
    assert_eq!(ops[500]["op"], "create", "the new images after the deletions");
    assert_eq!(ops[503]["textType"], "dms:md");
    assert_eq!(ops.len(), 504, "no mdplain: the text hook cuts it");
    drop(orders);

    let (caller, mut system) = hosts(doc("application/pdf", &[], None, &["i1"]));
    system.images = vec!["i1".into()];
    let p = json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "poor", "tool": "docling" });
    render(&caller, &system, &p, NOW).unwrap();
    assert!(system.ops().is_empty(), "poor keeps the images");
}

/// More earlier images than one call replaces: refused before anything is written.
#[test]
fn too_many_earlier_images_are_refused() {
    let mut view = doc("application/pdf", &[], None, &["i0"]);
    view["referencesTruncated"] = json!(["images"]);
    let (caller, mut system) = hosts(view);
    system.images = (0..501).map(|i| format!("i{i}")).collect();
    let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
    assert!(e.contains("dms.too_many_images") && e.contains("\"status\":422"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// When the renderer's order fails (a stale version, a lost lock), the carrier deletes nothing:
/// the kernel aborts the whole call, and the code does not go on.
#[test]
fn a_failing_renderer_order_leaves_the_earlier_images() {
    let (mut caller, mut system) = hosts(doc("application/pdf", &[], None, &["i1"]));
    system.images = vec!["i1".into()];
    caller.fail_orders = Some("version.changed".into());
    assert!(render(&caller, &system, &ok_params(), NOW).unwrap_err().contains("version.changed"));
    assert!(system.ops().is_empty());
}

/// The renderer's order is bound to the version of the record read before: two renderers without
/// a lock cannot both write, and new content (which writes the record) stops an old run.
#[test]
fn the_renderers_order_expects_the_version_read() {
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    render(&caller, &system, &ok_params(), NOW).unwrap();
    let orders = caller.orders.borrow();
    assert_eq!(orders.len(), 1, "the record is written once");
    assert_eq!(orders[0]["expectVersions"], json!({ REC: 7 }));
    assert_eq!(orders[0]["ops"][0]["op"], "update");
    assert_eq!(orders[0]["ops"].as_array().unwrap().len(), 1);
}

#[test]
fn ok_on_an_attached_record_updates_it() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let (caller, system) = hosts(doc("application/pdf", &[], Some(("text", 1)), &[]));
    let mut p = ok_params();
    p["stage"] = json!("text");
    p["images"] = json!([]);
    assert_eq!(render(&caller, &system, &p, NOW).unwrap()["tries"], 2);
    let op = &caller.ops()[0];
    assert_eq!(op["op"], "update");
    assert_eq!(op["types"][RR]["mdOutcome"], "ok");
    assert_eq!(system.ops().len(), 1, "md only");
}

#[test]
fn documents_without_content_and_wrong_types_are_refused() {
    let mut view = doc("application/pdf", &[], None, &[]);
    view["content"] = Value::Null;
    let (caller, system) = hosts(view);
    // content removed since the record was made: the record goes, the call succeeds with done
    // (an error would leave the record in the work list for ever, without a try counted)
    assert_eq!(
        render(&caller, &system, &ok_params(), NOW).unwrap(),
        json!({ "id": ID, "done": "no_content" })
    );
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })]);
    assert!(caller.ops().is_empty());
    // with a second record: that one goes on the way, the kept one after it, each once
    let mut view = doc("application/pdf", &[], None, &[]);
    view["content"] = Value::Null;
    let (mut caller, system) = hosts(view);
    caller.may_on.push(("rec-2".into(), "write".into()));
    let mut second = system.query_items[0].clone();
    second["id"] = json!("rec-2");
    let mut system = system.with("rec-2", second.clone());
    system.query_items.push(second);
    assert_eq!(
        render(&caller, &system, &ok_params(), NOW).unwrap(),
        json!({ "id": ID, "done": "no_content" })
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "rec-2" }), json!({ "op": "delete", "id": REC })]
    );

    let too_many: Vec<Value> = (0..=crate::render::MAX_IMAGES)
        .map(|i| json!({ "ticket": "u", "mediaType": "image/png", "name": format!("i{i}.png") }))
        .collect();
    for (p, expected) in [
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed", "tool": "t", "md": 123 }),
            "\"param\":\"md\"",
        ),
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed", "tool": "t", "toolVersion": 2.5 }),
            "\"param\":\"toolVersion\"",
        ),
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed", "tool": "t", "note": 1 }),
            "\"param\":\"note\"",
        ),
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a", "images": too_many }),
            "\"param\":\"images\"",
        ),
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a", "images": ["x"] }),
            "\"param\":\"images\"",
        ),
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a", "images": [ { "ticket": "u", "mediaType": "png", "name": "a.png" } ] }),
            "\"param\":\"mediaType\"",
        ),
    ] {
        let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

/// `poor` keeps its texts at the last stage of the media type (docling for a PDF and an image) and
/// as a provisional text at a PDF's text layer.
#[test]
fn poor_at_the_last_stage_stores_its_texts() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    for (media, stage) in [
        ("application/pdf", "docling"),
        ("image/tiff", "docling"),
        ("text/plain", "text"),
        ("application/pdf", "text"),
    ] {
        let (caller, system) = hosts(doc(media, &[], Some(("x", 1)), &["i1"]));
        let mut system = system;
        system.images = vec!["i1".into()];
        let p = json!({ "id": ID, "contentHash": HASH, "stage": stage, "outcome": "poor", "tool": "t", "md": "Konto 1" });
        render(&caller, &system, &p, NOW).unwrap();
        assert_eq!(caller.ops()[0]["types"][RR]["mdOutcome"], "poor", "{media}");
        assert_eq!(
            system.ops(),
            vec![
                json!({ "op": "delete", "id": "i1" }),
                json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "Konto 1" }),
            ],
            "{media}: images of an earlier md replaced, texts stored"
        );
    }
}

/// The text layer of a PDF judged `poor` keeps its texts as a provisional `md`: the record waits
/// for docling after an earlier stage. Texts with images, images alone, or texts with a `data:` URI
/// are checked as for `ok`; without texts `poor` hands the document on to docling.
#[test]
fn poor_with_texts_at_the_text_layer_is_a_provisional_text() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let (caller, system) = hosts(doc("Application/PDF", &[], None, &[]));
    let p = json!({ "id": ID, "contentHash": HASH, "stage": "text", "outcome": "poor", "tool": "t", "md": "a" });
    render(&caller, &system, &p, NOW).unwrap();
    let rec = &caller.ops()[0]["types"][RR];
    assert_eq!(
        (&rec["mdStage"], &rec["mdOutcome"], &rec["hasMd"]),
        (&json!("text"), &json!("poor"), &json!(true))
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "a" })]
    );
    let mut written = record_of(&doc("application/pdf", &["dms:md"], None, &[]))["parts"][0]["attributes"].clone();
    for (k, v) in rec.as_object().unwrap() {
        written[k] = v.clone();
    }
    assert!(super::filters::record_in("needsMdDoclingAfter", &written), "{written}");
    assert!(!super::filters::record_in("needsMdDocling", &written), "{written}");

    let image = json!([ { "ticket": "u", "mediaType": "image/png", "name": "a.png" } ]);
    for (p, expected) in [
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "text", "outcome": "poor", "tool": "t", "images": image }),
            "dms.render_ok_without_texts",
        ),
        (
            json!({ "id": ID, "contentHash": HASH, "stage": "text", "outcome": "poor", "tool": "t", "md": "![](data:image/png;base64,AAAA)" }),
            "dms.md_inline_image",
        ),
    ] {
        let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(&format!("\"{expected}\"")), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{expected}: nothing written");
    }

    // without texts poor stays poor (no last stage) and stores nothing
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    render(&caller, &system, &bare("text", "poor"), NOW).unwrap();
    assert_eq!(caller.ops()[0]["types"][RR]["mdOutcome"], "poor");
    assert!(system.ops().is_empty(), "poor without texts stores none");
    // texts with poor are checked like those of ok
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let p = json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "poor", "tool": "t", "md": " " });
    assert!(
        render(&caller, &system, &p, NOW)
            .unwrap_err()
            .contains("dms.render_ok_without_texts")
    );
}

/// The former tool family `ocr` is refused with its own error before anything is written, for every
/// outcome and media type; docling renders every PDF and image.
#[test]
fn the_stage_ocr_is_refused() {
    assert_eq!(crate::status_of("dms.bad_stage"), 422);
    for media in ["application/pdf", "image/jpeg", "text/plain"] {
        for outcome in ["ok", "poor", "empty", "skipped", "failed"] {
            let mut p = bare("ocr", outcome);
            if outcome == "ok" {
                p["md"] = json!("a");
            }
            let (caller, system) = hosts(doc(media, &[], Some(("ocr", 1)), &[]));
            let e = render(&caller, &system, &p, NOW).unwrap_err();
            assert!(e.contains("\"dms.bad_stage\"") && e.contains("\"hint\""), "{media} {outcome}: {e}");
            assert!(caller.ops().is_empty() && system.ops().is_empty(), "{media} {outcome}");
        }
    }
    assert!(!crate::render::handles("ocr", Some("image/png")), "no family ocr");
}

/// `poor` at the last stage stores its images like `ok`: created by the carrier in the document's
/// room, with their content, linked to the document; the images of an earlier md are deleted first.
#[test]
fn poor_at_the_last_stage_stores_its_images() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let (caller, system) = hosts(doc("application/pdf", &[], Some(("text", 1)), &["i1"]));
    let mut system = system;
    system.images = vec!["i1".into()];
    let mut p = ok_params();
    p["outcome"] = json!("poor");
    render(&caller, &system, &p, NOW).unwrap();
    let ops = caller.ops();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["op"], "update");
    assert_eq!(ops[0]["types"][RR]["mdOutcome"], "poor");
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "create", "ref": "dms-img-00000000-0000-0000-0000-000000000001-0", "room": "room-d", "types": { "dms:Image": { "name": "img-001.png", "page": 1, "caption": "Logo" } } }),
            json!({ "op": "content", "id": "dms-img-00000000-0000-0000-0000-000000000001-0", "mediaType": "image/png", "filename": "img-001.png", "ticket": "tk_i" }),
            json!({ "op": "link", "reference": "dms:Image.document", "from": "dms-img-00000000-0000-0000-0000-000000000001-0", "to": ID }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](images/img-001.png/img-001.png)" }),
        ]
    );
}

/// A tool family reports only on media types it handles, with every outcome; media type parameters
/// and case do not matter.
#[test]
fn a_stage_that_does_not_handle_the_media_type_is_refused() {
    assert_eq!(crate::status_of("dms.stage_mismatch"), 422);
    let texts = json!({ "md": "a" });
    for (media, stage) in [
        ("image/png", "text"),
        ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "convert"),
        ("application/msword", "docling"),
        ("text/plain", "docling"),
        ("message/delivery-status", "convert"),
        ("application/zip", "docling"),
        ("application/zip", "text"),
    ] {
        for outcome in ["ok", "poor", "failed", "empty", "skipped"] {
            let mut p = json!({ "id": ID, "contentHash": HASH, "stage": stage, "outcome": outcome, "tool": "t" });
            if outcome == "ok" || outcome == "poor" {
                p.as_object_mut().unwrap().extend(texts.as_object().unwrap().clone());
            }
            let (caller, system) = hosts(doc(media, &[], None, &[]));
            let e = render(&caller, &system, &p, NOW).unwrap_err();
            assert!(e.contains("\"dms.stage_mismatch\""), "{media} {stage} {outcome}: {e}");
            assert!(
                caller.ops().is_empty() && system.ops().is_empty(),
                "{media} {stage} {outcome}: nothing written"
            );
        }
    }
    // a mail is refused as a mail, with or without parameters
    let (caller, system) = hosts(doc("Message/RFC822; charset=utf-8", &[], None, &[]));
    let p = json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "failed", "tool": "t" });
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("\"dms.render_mail\""));
    for (media, stage) in [
        ("IMAGE/PNG", "docling"),
        ("image/png", "docling"),
        ("text/plain; charset=utf-8", "text"),
        ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "docling"),
        ("text/rtf", "convert"),
        ("text/calendar", "text"),
        ("application/pdf", "text"),
    ] {
        let (caller, system) = hosts(doc(media, &[], None, &[]));
        let p = json!({ "id": ID, "contentHash": HASH, "stage": stage, "outcome": "failed", "tool": "t" });
        render(&caller, &system, &p, NOW).unwrap_or_else(|e| panic!("{media} {stage}: {e}"));
    }
}

/// The former parameter `upload` of an image is refused with a hint before anything is written.
#[test]
fn render_refuses_upload() {
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let mut p = ok_params();
    p["images"][0]["upload"] = json!("tk_i");
    let e = render(&caller, &system, &p, NOW).unwrap_err();
    assert!(
        e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"upload\"") && e.contains("ticket"),
        "{e}"
    );
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// A record saying `hasMd = false` at a document with `md`: `render` answers with success and
/// `done: "md_present"`, and the call keeps the correction of the record; no text, no image.
#[test]
fn render_heals_md_present_with_success() {
    let (caller, system) = hosts(doc("application/pdf", &["dms:md"], None, &[]));
    // the record says hasMd = false although the document has md
    let mut rec = record_of(&doc("application/pdf", &[], None, &[]));
    rec["parts"][0]["attributes"]["hasMd"] = json!(false);
    let mut system = system.with(REC, rec.clone());
    system.query_items = vec![rec];
    let out = atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "md_present" }));
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": REC, "types": { RR: { "hasMd": true } } })]
    );
    assert!(caller.ops().is_empty());
    // a record in step: the error stands, nothing written
    let (caller, system) = hosts(doc("application/pdf", &["dms:md"], None, &[]));
    let e = atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap_err();
    assert!(e.contains("\"dms.md_present\"") && e.contains("dms:retry"), "{e}");
    assert!(system.ops().is_empty() && caller.ops().is_empty());
}

/// A record whose document is gone: success with `done: "document_gone"`, the record deleted.
#[test]
fn render_on_a_gone_document_deletes_the_record_with_success() {
    let (caller, mut system) = hosts(doc("application/pdf", &[], None, &[]));
    system.views.remove(ID);
    let out = atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })]);
    assert!(caller.ops().is_empty());
}

/// A document without a record (no tool family handles its media type): `dms.not_renderable`.
#[test]
fn a_document_without_a_record_is_not_renderable() {
    let (caller, mut system) = hosts(doc("application/zip", &[], None, &[]));
    system.query_items.clear();
    let e = render(&caller, &system, &bare("text", "failed"), NOW).unwrap_err();
    assert!(e.contains("\"dms.not_renderable\"") && e.contains("\"status\":409"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// A frozen document gets `md`, its record and its images in the loose form: each image created
/// in the document's first room with `looseOf`, linked as `of` (not `document`) and placed in the
/// other rooms; `md` links them as `loose-images/…`. The images it had as parts when it froze stay;
/// the answer has no `imagesOmitted`, and the record's `imagesPending` is emptied.
#[test]
fn a_frozen_document_gets_loose_images() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let mut view = doc("application/pdf", &[], None, &["i1"]);
    view["frozen"] = json!(true);
    view["rooms"] = json!(["room-d", "room-e"]);
    view["_record"] = json!({ "imagesPending": true });
    let (caller, mut system) = hosts(view);
    system.images = vec!["i1".into()];
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1 }));
    let rec = &caller.ops()[0]["types"][RR];
    assert_eq!((rec["imagesPending"].clone(), rec["mdNote"].clone()), (json!(null), json!(null)));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-img-00000000-0000-0000-0000-000000000001-0", "room": "room-d", "types": { "dms:Image": { "name": "img-001.png", "looseOf": ID, "page": 1, "caption": "Logo" } } }),
            json!({ "op": "content", "id": "dms-img-00000000-0000-0000-0000-000000000001-0", "mediaType": "image/png", "filename": "img-001.png", "ticket": "tk_i" }),
            json!({ "op": "link", "reference": "dms:Image.of", "from": "dms-img-00000000-0000-0000-0000-000000000001-0", "to": ID }),
            json!({ "op": "place", "id": "dms-img-00000000-0000-0000-0000-000000000001-0", "room": "room-e" }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](loose-images/img-001.png/img-001.png)" }),
        ]
    );
    // a document that is not frozen: parts as before, linked as document, no place, no relink
    let mut view = doc("application/pdf", &[], None, &[]);
    view["rooms"] = json!(["room-d", "room-e"]);
    let (caller, system) = hosts(view);
    render(&caller, &system, &ok_params(), NOW).unwrap();
    let ops = system.ops();
    assert_eq!(ops[2]["reference"], "dms:Image.document");
    assert!(ops.iter().all(|o| o["op"] != "place"));
    assert!(ops[0]["types"]["dms:Image"].get("looseOf").is_none());
    assert_eq!(ops[3]["content"], "# A\n\n![](images/img-001.png/img-001.png)");
    assert!(caller.ops()[0]["types"][RR]["imagesPending"].is_null());
}

/// The loose images of an earlier `md` of a frozen document are replaced: deleted, a frozen one
/// kept and counted; an image bound in both forms is refused before anything is written.
#[test]
fn a_frozen_document_replaces_its_loose_images() {
    let mut view = doc("application/pdf", &[], None, &["part-img"]);
    view["frozen"] = json!(true);
    view["references"]["looseImages"] = json!(["l1", "l2", "fx", "fn", "fz", "fb"]);
    let (caller, mut system) = hosts(view.clone());
    system.images = vec!["part-img".into()];
    // linked by someone else, with a mark of their own: no loose image of the document, it stays
    system.views.insert(
        "fx".into(),
        json!({ "id": "fx", "created_by": "acct-user", "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": { "of": [ID] } }),
    );
    // the carrier's without the mark, the carrier's for another document, and someone else's bound
    // in both forms (no dms.bad_binding: it is not the document's own)
    for (i, by, attrs, refs) in [
        ("fn", CARRIER_ACCOUNT, json!({}), json!({ "of": [ID] })),
        ("fz", CARRIER_ACCOUNT, json!({ "looseOf": "another" }), json!({ "of": [ID] })),
        ("fb", "acct-user", json!({ "looseOf": ID }), json!({ "of": [ID], "document": [ID] })),
    ] {
        system.views.insert(
            i.into(),
            json!({ "id": i, "created_by": by, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": attrs }], "references": refs }),
        );
    }
    system.views.insert(
        "l1".into(),
        json!({ "id": "l1", "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": { "of": [ID] } }),
    );
    system.views.insert(
        "l2".into(),
        json!({ "id": "l2", "frozen": true, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": { "of": [ID] } }),
    );
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1, "imagesKept": 1 }));
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "delete", "id": "l1" }));
    assert!(
        !ops.iter()
            .any(|o| ["part-img", "l2", "fx", "fn", "fz", "fb"].contains(&o["id"].as_str().unwrap_or(""))),
        "{ops:?}"
    );
    // bound in both forms
    let (caller, mut system) = hosts(view);
    system.views.insert(
        "l1".into(),
        json!({ "id": "l1", "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": { "of": [ID], "document": [ID] } }),
    );
    system.views.insert(
        "l2".into(),
        json!({ "id": "l2", "types": [{ "type": "dms:Image" }], "references": { "of": [ID] } }),
    );
    let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
    assert!(e.contains("\"dms.bad_binding\"") && e.contains("\"status\":409"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// When writing the texts fails (another holds a lock on the document) or
/// the record's version changed, the whole call goes back: no text, no image, and the record as
/// before (no try counted).
#[test]
fn a_failing_write_takes_back_the_whole_call() {
    let (caller, mut system) = hosts(doc("application/pdf", &[], None, &[]));
    system.fail_orders = Some(crate::error("lock.held", "the object is locked", json!({ "id": ID })));
    let e = atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap_err();
    assert!(e.contains("lock.held"), "{e}");
    assert!(caller.ops().is_empty(), "the record's update is taken back");
    let (mut caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    caller.fail_orders = Some(crate::error("version.changed", "changed", json!({ "id": REC })));
    let e = atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap_err();
    assert!(e.contains("version.changed"), "{e}");
    assert!(system.ops().is_empty(), "no text and no image after a stale record");
}

/// Without `derive` on the document the renderer is denied before anything is
/// written; without write on the record as well.
#[test]
fn render_needs_derive_and_the_record() {
    for drop in ["derive", "write"] {
        let (mut caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        caller.may_on.retain(|(_, a)| a != drop);
        let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
        assert!(e.contains("rights.denied"), "{drop}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

/// A call that stores no `md` leaves `imagesPending` (of a record from before the loose form) as
/// it is, at frozen and other documents; no answer names `imagesOmitted`.
#[test]
fn a_call_without_md_keeps_the_mark_of_pending_images() {
    for frozen in [true, false] {
        let mut view = doc("application/pdf", &[], Some(("text", 1)), &[]);
        view["frozen"] = json!(frozen);
        view["_record"]["imagesPending"] = json!(true);
        for outcome in ["failed", "empty", "skipped", "poor"] {
            let (caller, system) = hosts(view.clone());
            let out = render(&caller, &system, &bare("text", outcome), NOW).unwrap();
            assert!(out.get("imagesOmitted").is_none(), "{outcome}");
            let rec = &caller.ops()[0]["types"][RR];
            assert!(rec.get("imagesPending").is_none(), "{outcome}: the mark stays");
            assert!(system.ops().is_empty());
        }
    }
}

/// A document with `md` from an earlier stage; `record` holds the attributes of its record beyond
/// the copies.
fn with_md(media: &str, record: Value, images: &[&str]) -> Value {
    let mut v = doc(media, &["dms:md"], None, images);
    v["_record"] = record;
    v
}

fn docling(outcome: &str) -> Value {
    let mut p = bare("docling", outcome);
    p["tool"] = json!("docling");
    p
}

/// docling after an earlier stage, `ok`: a PDF after its text layer judged ok or poor, a PDF or an
/// image after OCR of an earlier version judged ok or poor, and a record of the backlog without a
/// stage are taken; the provisional `md` and the images
/// of the earlier stage are replaced, the record says `mdStage = docling`, `mdOutcome = ok`,
/// `doclingOutcome = ok` and counts the docling try.
#[test]
fn docling_after_an_earlier_stage_replaces_md_with_ok() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let cases = [
        ("application/pdf", json!({ "mdStage": "text", "mdOutcome": "ok", "mdTries": 1 })),
        ("application/pdf", json!({ "mdStage": "text", "mdOutcome": "poor", "mdTries": 1 })),
        ("application/pdf", json!({ "mdStage": "ocr", "mdOutcome": "ok", "mdTries": 1 })),
        ("image/jpeg", json!({ "mdStage": "ocr", "mdOutcome": "ok", "mdTries": 1 })),
        ("image/jpeg", json!({ "mdStage": "ocr", "mdOutcome": "poor", "mdTries": 2 })),
        ("image/tiff", json!({ "mdNote": "stage unknown", "doclingBacklog": true })),
        (
            "application/pdf",
            json!({ "mdStage": "ocr", "mdOutcome": "ok", "doclingOutcome": "failed", "doclingTries": 2, "doclingNote": "docling 2.4: timeout" }),
        ),
    ];
    for (media, record) in cases {
        let (caller, mut system) = hosts(with_md(media, record.clone(), &["i-old"]));
        system.images = vec!["i-old".into()];
        let mut p = ok_params();
        p["images"] = json!([]);
        let out = render(&caller, &system, &p, NOW).unwrap_or_else(|e| panic!("{media} {record}: {e}"));
        let tries = record.get("doclingTries").and_then(Value::as_i64).unwrap_or(0) + 1;
        assert_eq!(out, json!({ "id": ID, "tries": tries }), "{media} {record}");
        let rec = &caller.ops()[0]["types"][RR];
        assert_eq!(
            (
                rec["mdStage"].clone(),
                rec["mdOutcome"].clone(),
                rec["doclingOutcome"].clone(),
                rec["doclingTries"].clone()
            ),
            (json!("docling"), json!("ok"), json!("ok"), json!(tries)),
            "{media} {record}"
        );
        assert_eq!(rec["hasMd"], true);
        assert!(
            rec.get("doclingNote").is_some_and(Value::is_null),
            "{media} {record}: ok empties the note"
        );
        assert_eq!(caller.orders.borrow()[0]["expectVersions"], json!({ REC: 7 }));
        assert_eq!(
            system.ops(),
            vec![
                json!({ "op": "delete", "id": "i-old" }),
                json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](images/img-001.png/img-001.png)" }),
            ],
            "{media} {record}: the images of the earlier md go, md is replaced"
        );
    }
}

/// docling after an earlier stage, any other outcome: `md`, `mdStage` and `mdOutcome` stay, the
/// record keeps only the attempt (`doclingOutcome`, `doclingTries` counted from empty as 0), and
/// nothing is written as the carrier. With texts or images such a call is refused, also `poor`.
/// A provisional text of a PDF's text layer stays when docling does not deliver `ok`.
#[test]
fn docling_after_an_earlier_stage_keeps_md_without_ok() {
    for (media, stage, earlier) in [
        ("image/jpeg", "ocr", "poor"),
        ("application/pdf", "text", "ok"),
        ("application/pdf", "text", "poor"),
    ] {
        for outcome in ["skipped", "poor", "empty", "failed"] {
            let (caller, system) = hosts(with_md(media, json!({ "mdStage": stage, "mdOutcome": earlier, "mdTries": 1 }), &[]));
            let out = render(&caller, &system, &docling(outcome), NOW).unwrap();
            let case = format!("{media} {stage} {earlier}, docling {outcome}");
            assert_eq!(out, json!({ "id": ID, "tries": 1 }), "{case}");
            assert_eq!(
                caller.ops(),
                vec![json!({ "op": "update", "id": REC, "types": { RR: {
                    "doclingOutcome": outcome, "doclingTries": 1, "doclingNote": "docling" } } })],
                "{case}: only the attempt"
            );
            assert!(system.ops().is_empty(), "{case}: md stays");
            assert_eq!(
                caller.orders.borrow()[0]["expectVersions"],
                json!({ REC: 7 }),
                "{case}: bound to the version read"
            );
        }
    }
    // the tries go on from the record
    let (caller, system) = hosts(with_md(
        "application/pdf",
        json!({ "mdStage": "text", "mdOutcome": "ok", "doclingOutcome": "failed", "doclingTries": 2 }),
        &[],
    ));
    assert_eq!(render(&caller, &system, &docling("failed"), NOW).unwrap()["tries"], 3);
    assert_eq!(caller.ops()[0]["types"][RR]["doclingTries"], 3);
    // tool, version and note of the try are kept in doclingNote, each try overwrites the last one
    let (caller, system) = hosts(with_md(
        "application/pdf",
        json!({ "mdStage": "text", "mdOutcome": "ok", "mdTool": "pdftotext", "mdNote": "text layer",
                "doclingOutcome": "failed", "doclingTries": 1, "doclingNote": "docling 2.0: earlier" }),
        &[],
    ));
    let mut p = docling("failed");
    p["toolVersion"] = json!("2.1");
    p["note"] = json!("timeout after 600 s");
    render(&caller, &system, &p, NOW).unwrap();
    let rec = &caller.ops()[0]["types"][RR];
    assert_eq!(rec["doclingNote"], "docling 2.1: timeout after 600 s");
    assert!(
        rec.get("mdTool").is_none() && rec.get("mdNote").is_none(),
        "the earlier stage keeps its own"
    );
    let (caller, system) = hosts(with_md("image/png", json!({ "mdStage": "ocr", "mdOutcome": "ok" }), &[]));
    let mut p = docling("skipped");
    p["note"] = json!("too many pages");
    render(&caller, &system, &p, NOW).unwrap();
    assert_eq!(caller.ops()[0]["types"][RR]["doclingNote"], "docling: too many pages");
    // poor with texts, with or without images, would replace md: refused, nothing written (images
    // without md are refused before, as at every stage)
    for extra in [
        json!({ "md": "better?" }),
        json!({ "md": "better?", "images": [{ "ticket": "tk_i", "mediaType": "image/png", "name": "a.png" }] }),
    ] {
        let (caller, system) = hosts(with_md("image/jpeg", json!({ "mdStage": "ocr", "mdOutcome": "ok" }), &[]));
        let mut p = docling("poor");
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains("\"dms.render_payload_without_ok\""), "{extra}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{extra}: nothing written");
    }
}

/// docling at a document with `md` that docling after an earlier stage does not offer (another
/// renderer was faster, docling was there already, the third failure, a DOCX, a stage of its own, a
/// record marked false): the error `dms.md_present`, nothing written. Other families get the error
/// at every document with `md`. `done: "md_present"` comes only from a record that said
/// `hasMd = false`.
#[test]
fn docling_where_it_is_not_due_is_md_present() {
    let docx = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    let cases = [
        (
            "application/pdf",
            json!({ "mdStage": "ocr", "mdOutcome": "ok", "doclingOutcome": "ok", "doclingTries": 1 }),
        ),
        (
            "application/pdf",
            json!({ "mdStage": "ocr", "mdOutcome": "ok", "doclingOutcome": "skipped", "doclingTries": 1 }),
        ),
        (
            "image/jpeg",
            json!({ "mdStage": "ocr", "mdOutcome": "poor", "doclingOutcome": "failed", "doclingTries": 3 }),
        ),
        ("application/pdf", json!({ "mdStage": "docling", "mdOutcome": "ok" })),
        ("application/pdf", json!({ "mdStage": "docling", "mdOutcome": "poor" })),
        (docx, json!({ "mdStage": "docling", "mdOutcome": "ok" })),
        ("application/pdf", json!({})),
        (
            "application/pdf",
            json!({ "mdStage": "ocr", "mdOutcome": "ok", "doclingBacklog": false }),
        ),
        ("text/plain", json!({ "mdStage": "text", "mdOutcome": "ok" })),
    ];
    for (media, record) in cases {
        let (caller, system) = hosts(with_md(media, record.clone(), &[]));
        let e = atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap_err();
        assert!(
            e.contains("\"dms.md_present\"") && e.contains("\"status\":409"),
            "{media} {record}: {e}"
        );
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{media} {record}");
    }
    // another family at a record docling after an earlier stage offers: the error as well
    let (caller, system) = hosts(with_md("application/pdf", json!({ "mdStage": "text", "mdOutcome": "poor" }), &[]));
    let mut p = ok_params();
    p["stage"] = json!("text");
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("\"dms.md_present\""));
    // a record that said hasMd = false is healed with done, also for docling
    let (caller, system) = hosts(with_md("application/pdf", json!({ "mdStage": "ocr", "mdOutcome": "ok" }), &[]));
    let mut rec = record_of(&with_md("application/pdf", json!({ "mdStage": "ocr", "mdOutcome": "ok" }), &[]));
    rec["parts"][0]["attributes"]["hasMd"] = json!(false);
    let mut system = system.with(REC, rec.clone());
    system.query_items = vec![rec];
    let out = atomically(&[&caller, &system], || render(&caller, &system, &docling("skipped"), NOW)).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "md_present" }));
    assert!(caller.ops().is_empty());
}

/// Images go to docling at once: a fresh JPEG, and one with a record of the former OCR without
/// `md` (also after three failures), are taken by docling through the ladder and get `md`; a
/// docling `poor` with `md` is the image's text (docling is its last stage).
#[test]
fn images_go_to_docling_at_once() {
    for rendition in [None, Some(("ocr", 3)), Some(("ocr", 1))] {
        let (caller, system) = hosts(doc("image/jpeg", &[], rendition, &[]));
        let out = render(&caller, &system, &ok_params(), NOW).unwrap();
        assert_eq!(out["tries"], 1, "{rendition:?}");
        let rec = &caller.ops()[0]["types"][RR];
        assert_eq!((rec["mdStage"].clone(), rec["hasMd"].clone()), (json!("docling"), json!(true)));
        assert!(rec.get("doclingOutcome").is_none(), "through the ladder, not docling after");
        assert!(system.ops().iter().any(|o| o["op"] == "text"));
    }

    let (caller, system) = hosts(doc("image/jpeg", &[], None, &[]));
    let p = json!({ "id": ID, "contentHash": HASH, "stage": "docling", "outcome": "poor", "tool": "t", "md": "Konto 1" });
    render(&caller, &system, &p, NOW).unwrap();
    let mut rec = caller.ops()[0]["types"][RR].as_object().unwrap().clone();
    assert_eq!(
        (rec["mdStage"].clone(), rec["mdOutcome"].clone(), rec["hasMd"].clone()),
        (json!("docling"), json!("poor"), json!(true))
    );
    rec.insert("mediaType".into(), json!("image/jpeg"));
    assert_eq!(crate::docling::docling_after(|n| rec.get(n).filter(|v| !v.is_null())), None);
}

/// docling after an earlier stage at a frozen document: `md` is replaced (a derived text), the
/// loose images of the earlier `md` are replaced by new loose images, the parts stay; the record's
/// `imagesPending` is emptied.
#[test]
fn docling_after_an_earlier_stage_at_a_frozen_document() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let mut view = with_md(
        "application/pdf",
        json!({ "mdStage": "text", "mdOutcome": "ok", "imagesPending": true }),
        &["i-old"],
    );
    view["frozen"] = json!(true);
    view["references"]["looseImages"] = json!(["l-old"]);
    let (caller, mut system) = hosts(view);
    system.images = vec!["i-old".into()];
    system.views.insert(
        "l-old".into(),
        json!({ "id": "l-old", "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": { "looseOf": ID } }], "references": { "of": [ID] } }),
    );
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1 }));
    let rec = &caller.ops()[0]["types"][RR];
    assert_eq!(
        (rec["doclingOutcome"].clone(), rec["imagesPending"].clone()),
        (json!("ok"), json!(null))
    );
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "delete", "id": "l-old" }));
    assert_eq!(ops[3]["reference"], "dms:Image.of");
    assert_eq!(
        ops.last().unwrap(),
        &json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](loose-images/img-001.png/img-001.png)" })
    );
    assert!(!ops.iter().any(|o| o["id"] == "i-old"));
}

/// Two renderers at docling after an earlier stage: the first update is bound to the version read,
/// so the slower one gets `version.changed` and nothing is written, for `ok` and for other outcomes.
#[test]
fn docling_after_an_earlier_stage_loses_a_race_without_writing() {
    for p in [ok_params(), docling("failed")] {
        let (mut caller, system) = hosts(with_md(
            "application/pdf",
            json!({ "mdStage": "ocr", "mdOutcome": "ok" }),
            &["i-old"],
        ));
        caller.fail_orders = Some(crate::error("version.changed", "changed", json!({ "id": REC })));
        let e = atomically(&[&caller, &system], || render(&caller, &system, &p, NOW)).unwrap_err();
        assert!(e.contains("version.changed"), "{p}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{p}: nothing written");
    }
}

/// A frozen image of an earlier `md` cannot be deleted: `ok` keeps it, deletes the others and
/// counts it in `imagesKept`, as `retry` does; without frozen images the answer has no
/// `imagesKept`.
#[test]
fn ok_keeps_frozen_images_of_an_earlier_md() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let frozen_image = json!({ "id": "i1", "types": [{ "type": "dms:Image" }], "frozen": true });
    let (caller, system) = hosts(with_md(
        "application/pdf",
        json!({ "mdStage": "ocr", "mdOutcome": "ok" }),
        &["i1", "i2"],
    ));
    let mut system = system.with("i1", frozen_image.clone());
    system.images = vec!["i1".into(), "i2".into()];
    let mut p = ok_params();
    p["images"] = json!([]);
    let out = render(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1, "imagesKept": 1 }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "delete", "id": "i2" }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](images/img-001.png/img-001.png)" }),
        ]
    );
    // on the ladder as well
    let (caller, system) = hosts(doc("application/pdf", &[], None, &["i1"]));
    let mut system = system.with("i1", frozen_image);
    system.images = vec!["i1".into()];
    let out = render(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out["imagesKept"], 1);
    assert!(system.ops().iter().all(|o| o["op"] != "delete"));
    // none frozen: no imagesKept
    let (caller, mut system) = hosts(doc("application/pdf", &[], None, &["i2"]));
    system.images = vec!["i2".into()];
    assert!(render(&caller, &system, &p, NOW).unwrap().get("imagesKept").is_none());
}

/// The limit of 500 counts only the images of an earlier `md` that are deleted: 501 frozen ones and
/// one plain one are no reason to refuse; the plain one goes, the frozen ones stay and are counted.
#[test]
fn frozen_earlier_images_do_not_count_against_the_limit() {
    let mut view = doc("application/pdf", &[], None, &["f0"]);
    view["referencesTruncated"] = json!(["images"]);
    let (caller, mut system) = hosts(view);
    system.images = (0..501).map(|i| format!("f{i}")).chain(["plain".to_string()]).collect();
    for i in 0..501 {
        let id = format!("f{i}");
        system = system.with(&id, json!({ "id": id, "types": [{ "type": "dms:Image" }], "frozen": true }));
    }
    let mut p = ok_params();
    p["images"] = json!([]);
    let out = render(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out["imagesKept"], 501);
    let deleted: Vec<Value> = system.ops().into_iter().filter(|o| o["op"] == "delete").collect();
    assert_eq!(deleted, vec![json!({ "op": "delete", "id": "plain" })]);
}

/// `poor` without `md` at the last stage of an image (docling) is booked as `empty` with `poor
/// without md` in `mdNote`; no list takes the record. At a PDF's text layer `poor` without texts
/// stays `poor` and hands the document on to docling.
#[test]
fn poor_without_md_at_the_last_stage_is_empty() {
    let (caller, system) = hosts(doc("image/jpeg", &[], None, &[]));
    let mut p = bare("docling", "poor");
    p["note"] = json!("blurred");
    let out = render(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1 }));
    let rec = caller.ops()[0]["types"][RR].clone();
    assert_eq!(
        (
            rec["mdStage"].clone(),
            rec["mdOutcome"].clone(),
            rec["hasMd"].clone(),
            rec["mdNote"].clone()
        ),
        (json!("docling"), json!("empty"), json!(false), json!("blurred; poor without md"))
    );
    assert!(system.ops().is_empty(), "nothing stored");
    let mut record = rec.clone();
    record["mediaType"] = json!("image/jpeg");
    assert!(!super::filters::record_in("needsMdDocling", &record), "closed");
    assert!(!super::filters::record_in("needsMd", &record), "closed");
    // the text layer of a PDF: poor stays poor, and the record goes on to docling
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    render(&caller, &system, &bare("text", "poor"), NOW).unwrap();
    let rec = caller.ops()[0]["types"][RR].clone();
    assert_eq!((rec["mdOutcome"].clone(), rec["mdNote"].clone()), (json!("poor"), Value::Null));
    let mut record = rec.clone();
    record["mediaType"] = json!("application/pdf");
    assert!(super::filters::record_in("needsMdDocling", &record), "the PDF goes on to docling");
}

/// `poor` without `md` at the other last stages, docling of a PDF or an image and the only family of a type
/// with one family (docling of a DOCX, conversion of an ODT), is booked as `empty` as well, with `poor without md` in
/// `mdNote`; no work list takes such a record, it stays closed as it did with `poor`.
#[test]
fn poor_without_md_at_other_last_stages_is_empty_and_in_no_list() {
    const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    const ALL: [&str; 7] = [
        "needsMdTextLayer",
        "needsMdDocling",
        "needsMdConvert",
        "needsMdText",
        "needsMd",
        "needsMdDoclingAfter",
        "needsMdDoclingBacklog",
    ];
    let cases = [
        ("application/pdf", "docling", Some(("ocr", 1))),
        ("image/png", "docling", None),
        (DOCX, "docling", None),
        ("application/vnd.oasis.opendocument.text", "convert", None),
    ];
    for (media, stage, earlier) in cases {
        let (caller, system) = hosts(doc(media, &[], earlier, &[]));
        let out = render(&caller, &system, &bare(stage, "poor"), NOW).unwrap_or_else(|e| panic!("{media}: {e}"));
        let rec = caller.ops()[0]["types"][RR].clone();
        assert_eq!(out["id"], ID, "{media}");
        assert_eq!(
            (rec["mdStage"].clone(), rec["mdOutcome"].clone(), rec["hasMd"].clone()),
            (json!(stage), json!("empty"), json!(false)),
            "{media}"
        );
        assert!(
            rec["mdNote"]
                .as_str()
                .is_some_and(|n| n.contains(crate::render::NOTE_POOR_WITHOUT_MD)),
            "{media}: {rec}"
        );
        assert!(system.ops().is_empty(), "{media}: nothing stored");
        let mut record = rec.clone();
        record["mediaType"] = json!(media);
        for list in ALL {
            assert!(!super::filters::record_in(list, &record), "{media} in {list}");
        }
    }
}

/// A rendering given up gets its task (above, `tries_count_per_family_and_old_optional_values_are_cleared`);
/// a later success takes it off; a PDF's text layer failing three times hands on to docling and
/// gets none; a task part of another module is left as it is.
///
/// One owner per write: storing `md` runs the hook on `md` within the order, and the hook takes the
/// task off; `render` plans its own task write from a fresh read afterwards and finds nothing left
/// to do. A second `detach` would fail the whole call (`type.not_attached`), as the live test host
/// answers like the kernel.
#[test]
fn rendering_given_up_carries_a_task_until_it_comes_through() {
    let with_task = |system: Fake, role: &str| {
        let mut system = system;
        let v = system.views.get_mut(REC).unwrap();
        v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
        v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
            "attributes": { "subject": "s", "status": "open", "role": role } }));
        let v = v.clone();
        system.query_items = vec![v];
        system
    };
    let mut d = doc("application/pdf", &[], Some(("docling", 3)), &[]);
    d["_record"]["mdOutcome"] = json!("failed");
    let (mut caller, system) = hosts(d.clone());
    let mut system = with_task(system, "dms:preparationResponsible");
    system.share_live(&mut caller);
    let out = super::fake::atomically(&[&caller, &system], || render(&caller, &system, &ok_params(), NOW)).unwrap();
    let ops = system.ops();
    let detaches: Vec<&Value> = ops.iter().filter(|o| o["op"] == "detach").collect();
    assert_eq!(
        detaches,
        vec![&json!({ "op": "detach", "id": REC, "type": "tasks:Task" })],
        "{ops:?}"
    );
    assert_eq!(out.get("task"), None, "the hook on md took it off: {out}");
    // the text layer of a PDF failing a third time: docling comes next, nothing is given up
    let (caller, system) = hosts(doc("application/pdf", &[], Some(("text", 2)), &[]));
    render(&caller, &system, &bare("text", "failed"), NOW).unwrap();
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    // another module's task: untouched, also when the rendering is given up
    let (mut caller, system) = hosts(doc("application/pdf", &[], Some(("docling", 2)), &[]));
    let mut system = with_task(system, "audit:reviewer");
    system.share_live(&mut caller);
    let out = render(&caller, &system, &bare("docling", "failed"), NOW).unwrap();
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    assert_eq!(out["task"], "foreign");
}

/// A PDF whose rendering record's work is on earlier content (`inputSha256` `old`, given up after
/// three docling failures): the content hook marked the document (`contentPending`) and left the
/// record, on which a renderer may hold the lock.
fn stale(marked: bool, frozen: bool) -> Value {
    let mut v = doc("application/pdf", &[], None, &[]);
    v["_record"] = json!({ "inputSha256": "old", "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3, "doclingOutcome": "failed", "doclingTries": 1 });
    if marked {
        v["parts"][0]["attributes"]["contentPending"] = json!("application/pdf");
    }
    v["frozen"] = json!(frozen);
    v
}

/// The next renderer that names the current content works on the stale record as on a reset one:
/// its first write resets the record with the attempt (tries counted from 0, the new hash), the
/// carrier empties the mark. A renderer still on the earlier content gets `dms.content_changed`
/// and writes nothing.
#[test]
fn a_stale_record_is_reset_by_the_next_call_with_the_current_content() {
    use crate::Host;
    let (caller, system) = hosts(stale(true, false));
    let e = render(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:old", "stage": "text", "outcome": "failed", "tool": "t" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.content_changed\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());

    let (mut caller, mut system) = hosts(stale(true, false));
    system.share_live(&mut caller);
    let out = render(&caller, &system, &bare("text", "failed"), NOW).unwrap();
    assert_eq!(out["tries"], 1, "{out}");
    let first = &caller.ops()[0]["types"][RR];
    for (k, v) in [
        ("inputSha256", json!("abc")),
        ("mdStage", json!("text")),
        ("mdTries", json!(1)),
        ("doclingOutcome", Value::Null),
        ("doclingTries", Value::Null),
    ] {
        assert_eq!(first.get(k), Some(&v), "{k}: {first}");
    }
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": null } } }))
    );
    let rec = system.get(REC).unwrap();
    assert!(!crate::records::is_stale(&rec, RR, &system.get(ID).unwrap()), "caught up");
    // back in the list of its family by its own fields: a first failure of the text layer
    assert!(super::filters::record_in("needsMdTextLayer", &rec["parts"][0]["attributes"]));
}

/// A renderer that crashed on the earlier content never reports: once its lock expires, the work
/// lists offer the record by the document's mark, in the family that starts the new media type,
/// whatever the record's own fields say (here: given up); a record that caught up goes by its own
/// fields again.
#[test]
fn a_marked_record_is_in_the_work_list_until_it_caught_up() {
    let mut attrs = record_of(&stale(true, false))["parts"][0]["attributes"].clone();
    assert!(!super::filters::record_in("needsMdTextLayer", &attrs), "given up, unmarked");
    attrs["document.contentPending"] = json!("application/pdf");
    assert!(super::filters::record_in("needsMdTextLayer", &attrs));
    assert!(super::filters::record_in("needsMd", &attrs));
    for list in [
        "needsMdDocling",
        "needsMdConvert",
        "needsMdText",
        "needsMdDoclingAfter",
        "needsMdDoclingBacklog",
    ] {
        assert!(!super::filters::record_in(list, &attrs), "{list}");
    }
    // new content of another media type: the family of the new type, not of the record's copy
    attrs["document.contentPending"] = json!("image/png");
    assert!(super::filters::record_in("needsMdDocling", &attrs) && !super::filters::record_in("needsMdTextLayer", &attrs));
    attrs["caughtUp"] = json!(true);
    assert!(
        !super::filters::record_in("needsMdDocling", &attrs),
        "caught up: its own fields again"
    );
}

/// A document frozen after its new content cannot lose the mark: the record says `caughtUp` in
/// the renderer's first write, and the carrier writes nothing at the document.
#[test]
fn a_frozen_document_keeps_the_mark_and_its_record_says_caught_up() {
    let (mut caller, mut system) = hosts(stale(true, true));
    system.share_live(&mut caller);
    render(&caller, &system, &bare("text", "failed"), NOW).unwrap();
    assert_eq!(caller.ops()[0]["types"][RR]["caughtUp"], true);
    assert!(
        system.ops().iter().all(|o| o["id"] != ID || o["op"] == "text"),
        "{:?}",
        system.ops()
    );
}

/// The record of a kind the new media type no longer has (an unpacking record of a PDF that was a
/// ZIP, without parts) goes when the rendering record catches up.
#[test]
fn catching_up_deletes_the_record_of_the_other_kind() {
    let (caller, mut system) = hosts(stale(true, false));
    let ur = json!({ "id": "urec-9", "_version": 2, "types": [{ "type": "dms:UnpackRecord" }],
        "parts": [{ "type": "dms:UnpackRecord", "attributes": { "documentId": ID, "inputSha256": "old", "unpackOutcome": "ok", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1 } }] });
    system.views.insert("urec-9".into(), ur.clone());
    system.query_items.push(ur);
    render(&caller, &system, &bare("text", "failed"), NOW).unwrap();
    assert!(
        system.ops().contains(&json!({ "op": "delete", "id": "urec-9" })),
        "{:?}",
        system.ops()
    );
}

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// A stale record taken by the mark of new content of another media type, for a tool family that
/// does not handle it (the PDF's text layer for what is a DOCX now): no refusal that would stop the
/// drone; the record catches up in the renderer's own write (nothing of the call stored), the mark
/// is emptied, and the call answers `done: "content_changed"`. A record in step is refused as
/// before.
#[test]
fn a_stage_of_earlier_content_catches_the_record_up_instead_of_stopping() {
    let mut v = stale(true, false);
    v["content"]["mediaType"] = json!(DOCX);
    v["parts"][0]["attributes"]["contentPending"] = json!(DOCX);
    let (mut caller, mut system) = hosts(v);
    system.share_live(&mut caller);
    let out = render(&caller, &system, &bare("text", "failed"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "content_changed" }));
    let first = &caller.ops()[0]["types"][RR];
    for (k, v) in [
        ("inputSha256", json!("abc")),
        ("mediaType", json!(DOCX)),
        ("mdStage", Value::Null),
        ("mdTries", json!(0)),
    ] {
        assert_eq!(first.get(k), Some(&v), "{k}: {first}");
    }
    assert!(first.get("mdOutcome").is_none_or(Value::is_null), "{first}");
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": null } } })),
        "{:?}",
        system.ops()
    );
    assert!(system.ops().iter().all(|o| o["op"] != "text"), "nothing stored: {:?}", system.ops());
    // the renderer holds the lock on the record: a write of the carrier to it would meet that lock
    // (the kernel hands the caller's locks on only through `impersonate`, and a hook gets none), so
    // the record is written in the renderer's own order only
    // (as probed: a PNG's record, the new content plain text, the call of docling)
    let mut v = stale(true, false);
    v["content"]["mediaType"] = json!("text/plain");
    v["parts"][0]["attributes"]["contentPending"] = json!("text/plain");
    v["_record"]["mediaType"] = json!("image/png");
    let (mut caller, mut system) = hosts(v);
    system.fail_at = Some((REC.into(), crate::error("lock.held", "the object is locked", json!({ "id": REC }))));
    system.share_live(&mut caller);
    let out = render(&caller, &system, &bare("docling", "failed"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "content_changed" }));
    assert!(system.ops().iter().all(|o| o["id"] != REC), "{:?}", system.ops());
    // the same call at a record in step: the drone's own mismatch
    let mut v = doc(DOCX, &[], None, &[]);
    v["_record"] = json!({ "inputSha256": "abc" });
    let (caller, system) = hosts(v);
    let e = render(&caller, &system, &bare("text", "failed"), NOW).unwrap_err();
    assert!(e.contains("\"dms.stage_mismatch\""), "{e}");
}

/// An image of the earlier `md` that a live reference points at stays and is named for a caller
/// who reads it; the others are replaced in the same order, which the kernel takes.
#[test]
fn a_referenced_image_of_the_earlier_md_stays() {
    let _off = super::fake::without_read_model();
    let (caller, mut system) = hosts(doc("application/pdf", &[], Some(("docling", 1)), &["i0", "i1"]));
    system.images = vec!["i0".into(), "i1".into()];
    system
        .referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "i1".into()));
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(
        (&out["referenced"]["count"], &out["referenced"]["moreHidden"]),
        (&json!(0), &json!(true)),
        "{out}"
    );
    let ops = system.ops();
    assert_eq!(crate::blocked::deleted_ids(&ops), vec!["i0"]);
    assert!(!ops.iter().any(|o| o["id"] == "i1"));
    assert!(!system.poisoned.get());
}

/// An image of the earlier `md` that carries an open task stays (since 0.7.0-alpha.21): the
/// renderer cannot close the task, so the call goes through, the image is named in `referenced`
/// for a caller who reads it, and the other images are replaced.
#[test]
fn an_image_of_the_earlier_md_with_an_open_task_stays() {
    let _off = super::fake::without_read_model();
    let (mut caller, mut system) = hosts(doc("application/pdf", &[], Some(("docling", 1)), &["i0", "i1"]));
    system.images = vec!["i0".into(), "i1".into()];
    system.views.insert(
        "i1".into(),
        json!({ "id": "i1", "types": [{ "type": "dms:Image" }, { "type": "tasks:Task" }, { "type": "tasks:Open" }],
                "parts": [{ "type": "tasks:Task", "attributes": { "subject": "check", "status": "open" } }],
                "references": { "document": [ID] } }),
    );
    caller.views.insert("i1".into(), json!({ "id": "i1" }));
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out["referenced"], json!({ "count": 1, "items": [{ "id": "i1" }] }), "{out}");
    let ops = system.ops();
    assert_eq!(crate::blocked::deleted_ids(&ops), vec!["i0"]);
    assert!(!ops.iter().any(|o| o["id"] == "i1"), "{ops:?}");
    assert!(!system.poisoned.get());
}

/// A document or record in a protected room: the renderer's questions answer no under the
/// protection, and `render` answers the kernel's `room.protected` instead of `rights.denied`
/// (art `derive` for the document, `write` for the record), so that the renderer lays the
/// document aside; nothing is written. Without the protection the refusal stays.
#[test]
fn render_in_a_protected_room_answers_room_protected() {
    for drop in ["derive", "write"] {
        let (mut caller, mut system) = hosts(doc("application/pdf", &[], None, &[]));
        caller.may_on.retain(|(_, a)| a != drop);
        // the record lies with its document
        for v in system.views.values_mut().chain(system.query_items.iter_mut()) {
            if v["id"] == REC {
                v["rooms"] = json!(["room-d"]);
            }
        }
        system.protected = vec![("room-d".into(), "room-d".into())];
        caller.protection_unknown = true;
        let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
        let v: Value = serde_json::from_str(&e).unwrap();
        if drop == "derive" {
            // `derive` stays granted in a protected room: a refusal is a real one
            assert_eq!(v["error_id"], "rights.denied", "{e}");
        } else {
            assert_eq!(
                (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
                (Some("room.protected"), Some("room-d"), Some("write")),
                "{drop}: {e}"
            );
        }
        assert!(caller.ops().is_empty() && system.ops().is_empty());
        system.protected.clear();
        let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
        assert!(e.contains("rights.denied"), "{drop}: {e}");
    }
}

/// A write-protected record (kernel 0.13.0-beta.7, `protectedBy`), lying also in a free room: the
/// renderer's refused write answers `room.protected` naming `protectedBy`; without it, the free
/// room keeps the refusal `rights.denied`.
#[test]
fn render_of_a_write_protected_record_answers_room_protected() {
    for marked in [true, false] {
        let (mut caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        caller.may_on.retain(|(_, a)| a != "write");
        let mut system = system;
        for v in system.views.values_mut().chain(system.query_items.iter_mut()) {
            if v["id"] == REC {
                v["rooms"] = json!(["room-d", "room-f"]);
                if marked {
                    v["protectedBy"] = json!("room-d");
                }
            }
        }
        system.protected = vec![("room-d".into(), "room-d".into())];
        caller.protection_unknown = true;
        let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
        let v: Value = serde_json::from_str(&e).unwrap();
        if marked {
            assert_eq!(
                (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
                (Some("room.protected"), Some("room-d"), Some("write")),
                "{e}"
            );
        } else {
            assert_eq!(v["error_id"], "rights.denied", "{e}");
        }
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

/// A document in a protected and a free room: its new images are created in the free room, also
/// when the protected one comes first (up to 0.8.0-alpha.5 in the first room, which the kernel
/// refused with `room.protected`). A frozen document's loose images need every room free: one
/// protected room answers `room.protected` (art `place`) before anything is written.
#[test]
fn images_go_into_the_free_room_of_a_document_in_a_protected_and_a_free_room() {
    let _off = super::fake::without_read_model();
    let mut view = doc("application/pdf", &[], None, &[]);
    view["rooms"] = json!(["room-d", "room-e"]);
    let (caller, mut system) = hosts(view);
    system.images = vec!["i1".into()];
    system.protected = vec![("room-d".into(), "room-d".into())];
    render(&caller, &system, &ok_params(), NOW).unwrap();
    let creates: Vec<Value> = system.ops().into_iter().filter(|o| o["op"] == "create").collect();
    assert!(!creates.is_empty());
    assert!(creates.iter().all(|c| c["room"] == "room-e"), "{creates:?}");
    let mut view = doc("application/pdf", &[], None, &["i1"]);
    view["frozen"] = json!(true);
    view["rooms"] = json!(["room-d", "room-e"]);
    let (caller, mut system) = hosts(view);
    system.images = vec!["i1".into()];
    system.protected = vec![("room-e".into(), "room-e".into())];
    let e = render(&caller, &system, &ok_params(), NOW).unwrap_err();
    assert_eq!(e, crate::protection::protected_error("room-e", "place"));
    assert!(
        system.ops().is_empty() && caller.ops().is_empty(),
        "{:?} {:?}",
        system.ops(),
        caller.ops()
    );
}
