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
