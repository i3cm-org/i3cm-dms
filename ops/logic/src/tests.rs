mod checks;
mod content;
mod fake;
mod filters;
mod import;
mod mdplain;
mod parts;
mod plain;
mod records;
mod render;
mod source;
mod unpack;

/// The declarations in `module.ts` that the component relies on: the carriers it impersonates, the
/// operations allowed to do so, and the hook. Read as text, as the catalog tool does.
#[test]
fn module_declares_carriers_operations_and_hook() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let (ns, name) = crate::CARRIER_SYSTEM.split_once(':').unwrap();
    assert!(flat.contains(r#"name: "dms", requires"#) && ns == "dms");
    assert!(flat.contains(&format!(r#"{{ name: "{name}", profiles: ["keeper"] }}"#)), "carrier");
    for op in ["import", "render", "setMdplain", "addParts", "finishUnpack", "onContent"] {
        assert!(
            flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["{name}"] }}"#)),
            "operation {op}"
        );
    }
    let rooms = crate::CARRIER_ROOMS.split_once(':').unwrap().1;
    assert!(
        flat.contains(&format!(r#"{{ name: "{rooms}", profiles: ["roomMaker"] }}"#)),
        "carrier rooms"
    );
    assert!(
        flat.contains(&format!(r#"{{ name: "createScanSource", impersonates: ["{rooms}"] }}"#)),
        "operation createScanSource"
    );
    assert!(
        flat.contains(r#"{ type: "dms:Document", on: "content", phase: "after", op: "onContent" }"#),
        "hook"
    );
    assert!(
        flat.contains(r#"{ type: "dms:Document", on: "link", end: "source", phase: "before", op: "checkSourceLink" }"#)
            && flat.contains(r#"{ name: "checkSourceLink" }"#),
        "hook on linking a source"
    );
    // a move checks every part of the object: clerks move rendered documents
    let clerk = &flat[flat.find(r#"name: "clerk""#).unwrap()..flat.find(r#"name: "sourceReader""#).unwrap()];
    assert!(
        clerk.contains(
            r#"art: ["place", "remove"], types: ["dms:Document", "dms:Rendition", "dms:UnpackAttempt", "dms:Image", "dms:Binder"]"#
        ),
        "clerk moves documents with their rendering record"
    );
    // the unpacker records attempts and creates nothing; the carrier creates and deletes parts only
    let unpacker = &flat[flat.find(r#"name: "unpacker""#).unwrap()..flat.find(r#"name: "importer""#).unwrap()];
    assert_eq!(unpacker.matches("dms:Document").count(), 1, "the unpacker names documents once");
    assert!(unpacker.contains(r#"{ sign: "+", art: ["read"], types: ["dms:Document"], room: "root" }"#));
    assert_eq!(unpacker.matches(r#"sign: "+""#).count(), 2, "two rights");
    assert!(flat.contains(r#"{ sign: "+", art: ["delete"], types: ["dms:Document"], room: "root", when: "container.exists()" }"#));
    // the core checks a conditional create of a carrier in a module operation at the end of the
    // order against the caller (the unpacker), who may not create documents: unconditional
    assert!(flat.contains(r#"{ sign: "+", art: ["create"], types: ["dms:Document"], room: "root" }"#));
    assert!(!flat.contains(r#"art: ["create", "delete"], types: ["dms:Document"]"#));
    // `import` reads the end `room` of a scan source as `system`; `get` lists only readable targets
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:Room"], room: "dms" }"#),
        "keeper reads rooms"
    );
}

/// The ladder of a PDF in the work lists: text layer, then OCR after `poor` or `empty`, then docling
/// after `poor` or `empty`; fresh PDFs only in the lists of the first step.
#[test]
fn pdf_ladder_runs_text_layer_then_ocr_then_docling() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let filter = |name: &str| -> String {
        let from = flat.find(&format!("{name}: {{")).unwrap_or_else(|| panic!("filter {name}"));
        let rest = &flat[from..];
        rest[..rest.find(" },").unwrap()].to_string()
    };
    let pdf = "_content.mediaType = 'application/pdf'";
    let layer = filter("needsMdTextLayer");
    assert!(
        layer.contains(&format!("{pdf} and (mdStage.empty() or (mdStage = 'text'")),
        "text layer first"
    );
    let after_layer = format!("({pdf} and mdStage = 'text' and mdOutcome in ('poor', 'empty'))");
    let after_ocr = format!("({pdf} and mdStage = 'ocr' and mdOutcome in ('poor', 'empty'))");
    for ocr in ["needsMdOcr", "needsMdOcrFirst"] {
        let f = filter(ocr);
        assert!(f.contains(&after_layer), "{ocr} after the text layer");
        assert!(
            !f.contains(&after_ocr) && !f.contains("mdStage = 'docling'"),
            "{ocr} not after OCR or docling"
        );
    }
    let docling = filter("needsMdDocling");
    assert!(docling.contains(&after_ocr), "docling after OCR");
    assert!(!docling.contains(&after_layer), "docling not straight after the text layer");
    // fresh PDFs: text layer, or OCR where no text layer renderer runs; never docling first
    let fresh_office = docling.split(" or ").next().unwrap();
    assert!(!fresh_office.contains("application/pdf") && fresh_office.contains("mdStage.empty()"));
    assert!(!filter("needsMdOcr").contains("'application/pdf') and mdStage.empty()"));
    assert!(filter("needsMdOcrFirst").contains("'application/pdf') and mdStage.empty()"));
    // a failure retries its own family and moves nothing up the ladder
    assert!(layer.contains("(mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3)") && !layer.contains("image/"));
    assert!(filter("needsMdOcr").contains("'application/pdf') and mdStage = 'ocr' and mdOutcome = 'failed' and mdTries < 3)"));
    assert!(docling.contains("mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3)"));
    for name in [
        "needsMdTextLayer",
        "needsMdOcr",
        "needsMdOcrFirst",
        "needsMdDocling",
        "needsMdConvert",
        "needsMdText",
        "needsMd",
    ] {
        let f = filter(name);
        assert_eq!(f.matches('(').count(), f.matches(')').count(), "{name}: parentheses");
    }
    let overview = filter("needsMd");
    assert!(overview.contains(&format!(
        "({pdf} and mdStage in ('text', 'ocr') and mdOutcome in ('poor', 'empty'))"
    )));
    // a retry only for the family that handles the media type, as in the work lists
    assert!(
        !overview.contains("(mdOutcome = 'failed' and mdTries < 3)"),
        "needsMd retries per family"
    );
    // docling ends the ladder: no list takes a document after docling judged it poor or empty
    for name in [
        "needsMdTextLayer",
        "needsMdOcr",
        "needsMdOcrFirst",
        "needsMdDocling",
        "needsMdConvert",
        "needsMdText",
        "needsMd",
    ] {
        let f = filter(name);
        assert!(!f.contains("mdStage = 'docling' and mdOutcome in"), "{name} after docling");
        assert!(!f.contains("mdStage in ('text', 'ocr', 'docling')"), "{name} after docling");
    }
    assert!(!filter("needsMdText").contains("application/pdf"));
    // text parts of mails go to the text family
    for media in [
        "message/delivery-status",
        "text/rfc822-headers",
        "text/calendar",
        "application/ics",
        "text/x-amp-html",
    ] {
        assert!(filter("needsMdText").contains(&format!("'{media}'")), "needsMdText {media}");
        assert_eq!(
            overview.matches(&format!("'{media}'")).count(),
            2,
            "needsMd {media}: listed and retried"
        );
        for other in [
            "needsMdTextLayer",
            "needsMdOcr",
            "needsMdOcrFirst",
            "needsMdDocling",
            "needsMdConvert",
        ] {
            assert!(!filter(other).contains(&format!("'{media}'")), "{other} {media}");
        }
    }
}

#[test]
fn time_stamps_are_rfc3339_in_utc() {
    use crate::time::rfc3339;
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(rfc3339(1_795_902_600), "2026-11-28T21:50:00Z");
    assert_eq!(rfc3339(4_107_542_399), "2100-02-28T23:59:59Z");
}

#[test]
fn time_stamps_are_read_as_times() {
    use crate::time::{is_date, parse_rfc3339};
    assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some((0, 0)));
    assert_eq!(parse_rfc3339("2026-11-28T21:50:00.5Z"), Some((1_795_902_600, 500_000_000)));
    assert_eq!(
        parse_rfc3339("2026-11-28T22:50:00.123456+01:00"),
        Some((1_795_902_600, 123_456_000))
    );
    assert!(parse_rfc3339("2026-11-28T10:00:00Z") < parse_rfc3339("2026-11-28T10:00:00.5Z"));
    for bad in [
        "2026-11-28",
        "2026-02-30T00:00:00Z",
        "2026-11-28T25:00:00Z",
        "2026-11-28T10:00:00",
        "2026-11-28T10:00:00.Z",
    ] {
        assert_eq!(parse_rfc3339(bad), None, "{bad}");
    }
    assert!(is_date("2024-02-29") && !is_date("2025-02-29") && !is_date("2100-02-29") && is_date("2000-02-29"));
    assert!(!is_date("2026-13-01") && !is_date("2026-04-31") && !is_date("2026-1-01") && !is_date("+026-01-01"));
}

/// Only `import` (as the caller) and `addParts` (as the carrier, parts only) create documents.
#[test]
fn documents_are_created_in_two_places_only() {
    let sources = [
        ("import.rs", include_str!("import.rs")),
        ("unpack.rs", include_str!("unpack.rs")),
        ("render.rs", include_str!("render.rs")),
        ("content.rs", include_str!("content.rs")),
        ("source.rs", include_str!("source.rs")),
        ("plain.rs", include_str!("plain.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("time.rs", include_str!("time.rs")),
        ("view.rs", include_str!("view.rs")),
        ("mdplain.rs", include_str!("mdplain.rs")),
        ("parts.rs", include_str!("parts.rs")),
        ("records.rs", include_str!("records.rs")),
        ("file.rs", include_str!("file.rs")),
        ("retry.rs", include_str!("retry.rs")),
    ];
    let creating: Vec<&str> = sources
        .iter()
        .filter(|(_, s)| s.contains(r#""op": "create""#) && s.contains("DOCUMENT: attrs"))
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(creating, vec!["import.rs", "unpack.rs"]);
}

/// An object lies in several rooms: the object view names `rooms`, and no code reads a single
/// `room` from it (`rooms_of` reads the list).
#[test]
fn no_code_reads_a_single_room() {
    let sources = [
        ("import.rs", include_str!("import.rs")),
        ("unpack.rs", include_str!("unpack.rs")),
        ("render.rs", include_str!("render.rs")),
        ("content.rs", include_str!("content.rs")),
        ("source.rs", include_str!("source.rs")),
        ("plain.rs", include_str!("plain.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("time.rs", include_str!("time.rs")),
        ("view.rs", include_str!("view.rs")),
        ("mdplain.rs", include_str!("mdplain.rs")),
        ("parts.rs", include_str!("parts.rs")),
        ("records.rs", include_str!("records.rs")),
        ("file.rs", include_str!("file.rs")),
        ("retry.rs", include_str!("retry.rs")),
        ("component", include_str!("../../component/src/lib.rs")),
    ];
    for (name, src) in sources {
        for pattern in [r#"get("room")"#, r#"["room"]"#, r#"get("_room")"#, ".room("] {
            assert!(!src.contains(pattern), "{name} reads a single room: {pattern}");
        }
    }
    let view = serde_json::json!({ "rooms": ["r1", { "id": "r2" }], "room": "old" });
    assert_eq!(crate::view::rooms_of(&view), vec!["r1", "r2"]);
    assert!(crate::view::rooms_of(&serde_json::json!({ "room": "old" })).is_empty());
}
