use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::render;
use crate::render::has_data_uri;

const NOW: &str = "2026-11-28T21:30:00Z";

/// The document as the carrier sees it.
fn doc(media: &str, texts: &[&str], rendition: Option<(&str, i64)>, images: &[&str]) -> Value {
    let mut types = vec![json!({ "type": "dms:Document" })];
    let mut parts = vec![json!({ "type": "dms:Document", "attributes": { "title": "x" } })];
    if let Some((stage, tries)) = rendition {
        types.push(json!({ "type": "dms:Rendition" }));
        parts.push(json!({ "type": "dms:Rendition", "attributes": { "mdStage": stage, "mdTries": tries, "mdNote": "old" } }));
    }
    json!({
        "id": ID, "rooms": ["room-d"], "types": types, "parts": parts, "texts": texts,
        "content": { "sha256": "abc", "mediaType": media },
        "references": if images.is_empty() { json!({}) } else { json!({ "images": images }) },
    })
}

fn hosts(view: Value) -> (Fake, Fake) {
    (Fake::new(json!({ "id": ID })), Fake::new(view))
}

fn ok_params() -> Value {
    json!({
        "id": ID, "stage": "docling", "outcome": "ok", "tool": "docling", "toolVersion": "2.5", "pages": 3, "tables": 1,
        "md": "# A\n\n![](images/img-001.png/img-001.png)", "mdplain": "# A",
        "images": [ { "ticket": "tk_i", "mediaType": "IMAGE/PNG", "name": "img-001.png", "page": 1, "caption": "Logo" } ],
    })
}

/// The record in the renderer's identity; images and texts as the carrier: linking an image to its
/// document as a part needs the right to write the document, which a renderer does not have.
#[test]
fn ok_writes_the_record_as_the_renderer_and_images_and_texts_as_the_carrier() {
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1 }));
    assert_eq!(
        caller.ops(),
        vec![json!({ "op": "attach", "id": ID, "type": "dms:Rendition", "values": {
                "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1, "mdTriedAt": NOW, "mdTool": "docling",
                "mdToolVersion": "2.5", "mdPages": 3, "mdTables": 1 } })]
    );
    assert!(
        caller
            .ops()
            .iter()
            .all(|o| o["op"] != "create" && o["op"] != "link" && o["op"] != "content"),
        "the renderer creates no image"
    );
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "img0", "room": "room-d", "types": { "dms:Image": { "name": "img-001.png", "page": 1, "caption": "Logo" } } }),
            json!({ "op": "content", "id": "img0", "mediaType": "image/png", "filename": "img-001.png", "ticket": "tk_i" }),
            json!({ "op": "link", "reference": "dms:Image.document", "from": "img0", "to": ID }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](images/img-001.png/img-001.png)" }),
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": "# A" }),
        ]
    );
}

#[test]
fn tries_count_per_family_and_old_optional_values_are_cleared() {
    let (caller, system) = hosts(doc("application/pdf", &[], Some(("docling", 2)), &[]));
    let p = json!({ "id": ID, "stage": "docling", "outcome": "failed", "tool": "docling" });
    assert_eq!(render(&caller, &system, &p, NOW).unwrap()["tries"], 3);
    let op = &caller.ops()[0];
    assert_eq!(op["op"], "update");
    assert_eq!(op["types"]["dms:Rendition"]["mdTries"], 3);
    assert!(op["types"]["dms:Rendition"]["mdNote"].is_null() && op["types"]["dms:Rendition"].get("mdNote").is_some());
    assert!(system.ops().is_empty(), "no texts without ok");

    let (caller, system) = hosts(doc("application/pdf", &[], Some(("docling", 1)), &[]));
    let p = json!({ "id": ID, "stage": "ocr", "outcome": "poor", "tool": "ocrmypdf" });
    assert_eq!(render(&caller, &system, &p, NOW).unwrap()["tries"], 1);
}

#[test]
fn checks_refuse_before_anything_is_written() {
    let cases: Vec<(Value, Value, &str)> = vec![
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a" }),
            "dms.render_ok_without_texts",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a", "mdplain": " " }),
            "dms.render_ok_without_texts",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "docling", "outcome": "empty", "tool": "t", "md": "a" }),
            "dms.render_payload_without_ok",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t", "images": [ { "ticket": "u", "mediaType": "image/png", "name": "a.png" } ] }),
            "dms.render_payload_without_ok",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "docling", "outcome": "ok", "tool": "t", "md": "![](data:image/png;base64,AAAA)", "mdplain": "x" }),
            "dms.md_inline_image",
        ),
        (
            doc("application/pdf", &["dms:md"], None, &[]),
            json!({ "id": ID, "stage": "docling", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a" }),
            "dms.md_present",
        ),
        (
            doc("message/rfc822", &[], None, &[]),
            json!({ "id": ID, "stage": "text", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a" }),
            "dms.render_mail",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "vision", "outcome": "ok", "tool": "t" }),
            "\"param\":\"stage\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "ocr", "outcome": "great", "tool": "t" }),
            "\"param\":\"outcome\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t", "pages": -1 }),
            "\"param\":\"pages\"",
        ),
        (
            doc("application/pdf", &[], None, &[]),
            json!({ "id": ID, "stage": "ocr", "outcome": "failed" }),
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
    assert_eq!(ops.len(), 505);
    drop(orders);

    let (caller, mut system) = hosts(doc("application/pdf", &[], None, &["i1"]));
    system.images = vec!["i1".into()];
    let p = json!({ "id": ID, "stage": "docling", "outcome": "poor", "tool": "docling" });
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

/// The renderer's order is bound to the version of the document read before: two renderers
/// without a lock cannot both write.
#[test]
fn the_renderers_order_expects_the_version_read() {
    let mut view = doc("application/pdf", &[], None, &[]);
    view["_version"] = json!(7);
    let (caller, system) = hosts(view);
    render(&caller, &system, &ok_params(), NOW).unwrap();
    let orders = caller.orders.borrow();
    assert_eq!(orders[0]["expectVersions"], json!({ ID: 7 }));
    assert_eq!(orders[0]["ops"][0]["op"], "attach");
}

#[test]
fn ok_on_an_attached_record_updates_it() {
    let (caller, system) = hosts(doc("application/pdf", &[], Some(("ocr", 1)), &[]));
    let mut p = ok_params();
    p["stage"] = json!("ocr");
    p["images"] = json!([]);
    assert_eq!(render(&caller, &system, &p, NOW).unwrap()["tries"], 2);
    let op = &caller.ops()[0];
    assert_eq!(op["op"], "update");
    assert_eq!(op["types"]["dms:Rendition"]["mdOutcome"], "ok");
    assert_eq!(system.ops().len(), 2, "both texts");
}

#[test]
fn documents_without_content_and_wrong_types_are_refused() {
    let mut view = doc("application/pdf", &[], None, &[]);
    view["content"] = Value::Null;
    let (caller, system) = hosts(view);
    assert!(render(&caller, &system, &ok_params(), NOW).unwrap_err().contains("dms.no_content"));

    let too_many: Vec<Value> = (0..=crate::render::MAX_IMAGES)
        .map(|i| json!({ "ticket": "u", "mediaType": "image/png", "name": format!("i{i}.png") }))
        .collect();
    for (p, expected) in [
        (
            json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t", "md": 123 }),
            "\"param\":\"md\"",
        ),
        (
            json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t", "toolVersion": 2.5 }),
            "\"param\":\"toolVersion\"",
        ),
        (
            json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t", "note": 1 }),
            "\"param\":\"note\"",
        ),
        (
            json!({ "id": ID, "stage": "ocr", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a", "images": too_many }),
            "\"param\":\"images\"",
        ),
        (
            json!({ "id": ID, "stage": "ocr", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a", "images": ["x"] }),
            "\"param\":\"images\"",
        ),
        (
            json!({ "id": ID, "stage": "ocr", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a", "images": [ { "ticket": "u", "mediaType": "png", "name": "a.png" } ] }),
            "\"param\":\"mediaType\"",
        ),
    ] {
        let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

/// `poor` keeps its texts at the last stage of the media type: docling for a PDF, OCR for an image.
#[test]
fn poor_at_the_last_stage_stores_its_texts() {
    for (media, stage) in [("application/pdf", "docling"), ("image/tiff", "ocr"), ("text/plain", "text")] {
        let (caller, system) = hosts(doc(media, &[], Some(("x", 1)), &["i1"]));
        let mut system = system;
        system.images = vec!["i1".into()];
        let p = json!({ "id": ID, "stage": stage, "outcome": "poor", "tool": "t", "md": "Konto 1", "mdplain": "Konto 1" });
        render(&caller, &system, &p, NOW).unwrap();
        assert_eq!(caller.ops()[0]["types"]["dms:Rendition"]["mdOutcome"], "poor", "{media}");
        assert_eq!(
            system.ops(),
            vec![
                json!({ "op": "delete", "id": "i1" }),
                json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "Konto 1" }),
                json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": "Konto 1" }),
            ],
            "{media}: images of an earlier md replaced, texts stored"
        );
    }
}

/// On an intermediate stage (a PDF's text layer or OCR) `poor` with texts is refused, since `md`
/// would end the ladder; without texts it hands the document on as before.
#[test]
fn poor_with_texts_on_an_intermediate_stage_is_refused() {
    for stage in ["text", "ocr"] {
        let (caller, system) = hosts(doc("Application/PDF", &[], None, &[]));
        let p = json!({ "id": ID, "stage": stage, "outcome": "poor", "tool": "t", "md": "a", "mdplain": "a" });
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains("dms.poor_not_final"), "{stage}: {e}");
        assert_eq!(crate::status_of("dms.poor_not_final"), 422);
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{stage}: nothing written");

        // texts with images, images alone, or texts with a data: URI are refused as well, each with
        // its own error, before anything is written
        let image = json!([ { "ticket": "u", "mediaType": "image/png", "name": "a.png" } ]);
        for (p, expected) in [
            (
                json!({ "id": ID, "stage": stage, "outcome": "poor", "tool": "t", "md": "a", "mdplain": "a", "images": image }),
                "dms.poor_not_final",
            ),
            (
                json!({ "id": ID, "stage": stage, "outcome": "poor", "tool": "t", "images": image }),
                "dms.render_ok_without_texts",
            ),
            (
                json!({ "id": ID, "stage": stage, "outcome": "poor", "tool": "t", "md": "![](data:image/png;base64,AAAA)", "mdplain": "a" }),
                "dms.md_inline_image",
            ),
        ] {
            let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
            let e = render(&caller, &system, &p, NOW).unwrap_err();
            assert!(e.contains(&format!("\"{expected}\"")), "{stage}: {expected}: {e}");
            assert!(
                caller.ops().is_empty() && system.ops().is_empty(),
                "{stage}: {expected}: nothing written"
            );
        }

        let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        let p = json!({ "id": ID, "stage": stage, "outcome": "poor", "tool": "t" });
        render(&caller, &system, &p, NOW).unwrap();
        assert!(system.ops().is_empty(), "{stage}: poor without texts stores none");
    }
    // texts with poor are checked like those of ok
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let p = json!({ "id": ID, "stage": "docling", "outcome": "poor", "tool": "t", "md": "a" });
    assert!(
        render(&caller, &system, &p, NOW)
            .unwrap_err()
            .contains("dms.render_ok_without_texts")
    );
}

/// `poor` at the last stage stores its images like `ok`: created by the carrier in the document's
/// room, with their content, linked to the document; the images of an earlier md are deleted first.
#[test]
fn poor_at_the_last_stage_stores_its_images() {
    let (caller, system) = hosts(doc("application/pdf", &[], Some(("ocr", 1)), &["i1"]));
    let mut system = system;
    system.images = vec!["i1".into()];
    let mut p = ok_params();
    p["outcome"] = json!("poor");
    render(&caller, &system, &p, NOW).unwrap();
    let ops = caller.ops();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["op"], "update");
    assert_eq!(ops[0]["types"]["dms:Rendition"]["mdOutcome"], "poor");
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "create", "ref": "img0", "room": "room-d", "types": { "dms:Image": { "name": "img-001.png", "page": 1, "caption": "Logo" } } }),
            json!({ "op": "content", "id": "img0", "mediaType": "image/png", "filename": "img-001.png", "ticket": "tk_i" }),
            json!({ "op": "link", "reference": "dms:Image.document", "from": "img0", "to": ID }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "# A\n\n![](images/img-001.png/img-001.png)" }),
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": "# A" }),
        ]
    );
}

/// A tool family reports only on media types it handles, with every outcome; media type parameters
/// and case do not matter.
#[test]
fn a_stage_that_does_not_handle_the_media_type_is_refused() {
    assert_eq!(crate::status_of("dms.stage_mismatch"), 422);
    let texts = json!({ "md": "a", "mdplain": "a" });
    for (media, stage) in [
        ("image/png", "text"),
        ("image/png", "docling"),
        ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "convert"),
        ("application/msword", "docling"),
        ("text/plain", "ocr"),
        ("message/delivery-status", "convert"),
        ("application/zip", "docling"),
        ("application/zip", "text"),
    ] {
        for outcome in ["ok", "poor", "failed", "empty", "skipped"] {
            let mut p = json!({ "id": ID, "stage": stage, "outcome": outcome, "tool": "t" });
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
    let p = json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t" });
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("\"dms.render_mail\""));
    for (media, stage) in [
        ("IMAGE/PNG", "ocr"),
        ("text/plain; charset=utf-8", "text"),
        ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "docling"),
        ("text/rtf", "convert"),
        ("text/calendar", "text"),
        ("application/pdf", "text"),
    ] {
        let (caller, system) = hosts(doc(media, &[], None, &[]));
        let p = json!({ "id": ID, "stage": stage, "outcome": "failed", "tool": "t" });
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
