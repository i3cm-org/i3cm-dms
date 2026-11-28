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
        "id": ID, "room": "room-d", "types": types, "parts": parts, "texts": texts,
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
        "images": [ { "upload": "upl_i", "mediaType": "IMAGE/PNG", "name": "img-001.png", "page": 1, "caption": "Logo" } ],
    })
}

#[test]
fn ok_writes_record_and_images_as_the_renderer_and_texts_as_the_carrier() {
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    let out = render(&caller, &system, &ok_params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "tries": 1 }));
    assert_eq!(
        caller.ops(),
        vec![
            json!({ "op": "attach", "id": ID, "type": "dms:Rendition", "values": {
                "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1, "mdTriedAt": NOW, "mdTool": "docling",
                "mdToolVersion": "2.5", "mdPages": 3, "mdTables": 1 } }),
            json!({ "op": "create", "ref": "img0", "room": "room-d", "types": { "dms:Image": { "name": "img-001.png", "page": 1, "caption": "Logo" } } }),
            json!({ "op": "content", "id": "img0", "mediaType": "image/png", "filename": "img-001.png", "upload": "upl_i" }),
            json!({ "op": "link", "reference": "dms:Image.document", "from": "img0", "to": ID }),
        ]
    );
    assert_eq!(
        system.ops(),
        vec![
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
            json!({ "id": ID, "stage": "ocr", "outcome": "failed", "tool": "t", "images": [ { "upload": "u", "mediaType": "image/png", "name": "a.png" } ] }),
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
fn image_names_are_unique_in_the_call_and_at_the_document() {
    let mut p = ok_params();
    p["images"] = json!([ { "upload": "u1", "mediaType": "image/png", "name": "a.png" }, { "upload": "u2", "mediaType": "image/png", "name": "a.png" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("dms.image_name_taken"));

    let mut p = ok_params();
    p["images"] = json!([ { "upload": "u1", "mediaType": "image/png", "name": "old.png" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &["i1"]));
    let system = system.with(
        "i1",
        json!({ "parts": [ { "type": "dms:Image", "attributes": { "name": "old.png" } } ] }),
    );
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("dms.image_name_taken"));
    assert!(caller.ops().is_empty());

    let mut p = ok_params();
    p["images"] = json!([ { "upload": "u1", "mediaType": "image/png", "name": "../x.png" } ]);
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
    p["images"] = json!([ { "upload": "u1", "mediaType": "image/png", "name": "Img-1.png" }, { "upload": "u2", "mediaType": "image/png", "name": "img-1.PNG" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("dms.image_name_taken"));

    let mut p = ok_params();
    p["images"] = json!([ { "upload": "u1", "mediaType": "image/png", "name": "OLD.png" } ]);
    let (caller, system) = hosts(doc("application/pdf", &[], None, &["i1"]));
    let system = system.with(
        "i1",
        json!({ "parts": [ { "type": "dms:Image", "attributes": { "name": "old.png" } } ] }),
    );
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("dms.image_name_taken"));
}

#[test]
fn names_of_many_images_are_read_page_by_page_and_read_errors_are_not_swallowed() {
    let mut view = doc("application/pdf", &[], None, &["i0"]);
    view["referencesTruncated"] = json!(["images"]);
    let (caller, mut system) = hosts(view);
    system.images = (0..600).map(|i| format!("i{i}")).collect();
    for i in 0..600 {
        system.views.insert(
            format!("i{i}"),
            json!({ "parts": [ { "type": "dms:Image", "attributes": { "name": format!("n{i}.png") } } ] }),
        );
    }
    let mut p = ok_params();
    p["images"] = json!([ { "upload": "u1", "mediaType": "image/png", "name": "n599.png" } ]);
    assert!(render(&caller, &system, &p, NOW).unwrap_err().contains("dms.image_name_taken"));

    system.views.remove("i599");
    let e = render(&caller, &system, &p, NOW).unwrap_err();
    assert!(e.contains("object.not_found"), "{e}");
    assert!(caller.ops().is_empty());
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
        .map(|i| json!({ "upload": "u", "mediaType": "image/png", "name": format!("i{i}.png") }))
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
            json!({ "id": ID, "stage": "ocr", "outcome": "ok", "tool": "t", "md": "a", "mdplain": "a", "images": [ { "upload": "u", "mediaType": "png", "name": "a.png" } ] }),
            "\"param\":\"mediaType\"",
        ),
    ] {
        let (caller, system) = hosts(doc("application/pdf", &[], None, &[]));
        let e = render(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}
