mod content;
mod fake;
mod import;
mod render;
mod source;

/// The declarations in `module.ts` that the component relies on: the carriers it impersonates, the
/// operations allowed to do so, and the hook. Read as text, as the catalog tool does.
#[test]
fn module_declares_carriers_operations_and_hook() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let (ns, name) = crate::CARRIER_SYSTEM.split_once(':').unwrap();
    assert!(flat.contains(r#"name: "dms", requires"#) && ns == "dms");
    assert!(flat.contains(&format!(r#"{{ name: "{name}", profiles: ["keeper"] }}"#)), "carrier");
    assert!(
        flat.contains(&format!(r#"{{ name: "onContent", impersonates: ["{name}"] }}"#)),
        "operation"
    );
    assert!(
        flat.contains(r#"{ type: "dms:Document", on: "content", phase: "after", op: "onContent" }"#),
        "hook"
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
