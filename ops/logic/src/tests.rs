mod content;
mod fake;
mod import;
mod plain;
mod render;
mod source;
mod vision;

/// The declarations in `module.ts` that the component relies on: the carriers it impersonates, the
/// operations allowed to do so, and the hook. Read as text, as the catalog tool does.
#[test]
fn module_declares_carriers_operations_and_hook() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let (ns, name) = crate::CARRIER_SYSTEM.split_once(':').unwrap();
    assert!(flat.contains(r#"name: "dms", requires"#) && ns == "dms");
    assert!(flat.contains(&format!(r#"{{ name: "{name}", profiles: ["keeper"] }}"#)), "carrier");
    for op in [
        "import",
        "render",
        "setMdplain",
        "visionJob",
        "storeVision",
        "failVision",
        "onContent",
    ] {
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
    // a move checks every part of the object: clerks move rendered and described documents
    let clerk = &flat[flat.find(r#"name: "clerk""#).unwrap()..flat.find(r#"name: "sourceReader""#).unwrap()];
    assert!(
        clerk.contains(
            r#"art: ["place", "remove"], types: ["dms:Document", "dms:Rendition", "dms:VisionAttempt", "dms:Image", "dms:Binder"]"#
        ),
        "clerk moves documents with their records"
    );
    // `import` reads the end `room` of a scan source as `system`; `get` lists only readable targets
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:Room"], room: "dms" }"#),
        "keeper reads rooms"
    );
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
