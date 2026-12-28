//! The optional attributes named on every attach (`crate::declared`).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::declared::{OPTIONAL, attach, optional};
use crate::{UNPACK_LOG, UNPACK_PENDING};

/// The optional attributes of each class of `i3cm/types/*.ts` (references left out), as
/// `dms:<Class>`.
fn declared_optionals() -> Vec<(String, BTreeSet<String>)> {
    let ts = include_str!("../../../../i3cm/types/documents.ts");
    let mut out = vec![];
    let mut current: Option<(String, BTreeSet<String>)> = None;
    for line in ts.lines() {
        if let Some(rest) = line.strip_prefix("export class ") {
            let name = rest.split_whitespace().next().unwrap();
            current = Some((format!("dms:{name}"), BTreeSet::new()));
            continue;
        }
        if line.starts_with('}') {
            if let Some(c) = current.take() {
                out.push(c);
            }
            continue;
        }
        let Some((_, set)) = current.as_mut() else { continue };
        // `  @indexed name?: Type;`: the last word before `?:` is the attribute
        if let Some((head, ty)) = line.split_once("?:")
            && !ty.trim_start().starts_with("Ref<")
        {
            set.insert(head.split_whitespace().last().unwrap().to_string());
        }
    }
    out
}

/// The lists follow the type declarations, and every type attached with `requires` (and
/// `dms:Channel`, attached to objects of other modules) has one.
#[test]
fn the_optional_attributes_follow_the_types() {
    let declared = declared_optionals();
    for (t, attrs) in OPTIONAL {
        let (_, want) = declared
            .iter()
            .find(|(n, _)| n == t)
            .unwrap_or_else(|| panic!("{t} is not declared"));
        let have: BTreeSet<String> = attrs.iter().map(|a| a.to_string()).collect();
        assert_eq!(&have, want, "{t}");
    }
    let ts = include_str!("../../../../i3cm/types/documents.ts");
    let lines: Vec<&str> = ts.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("export class ")
            && i > 0
            && (lines[i - 1].contains("@requires(") || rest.starts_with("Channel "))
        {
            let t = format!("dms:{}", rest.split_whitespace().next().unwrap());
            assert!(OPTIONAL.iter().any(|(n, _)| *n == t), "{t} has no list");
        }
    }
}

/// No attach is written by hand: every one goes through `declared::attach` (the module's task,
/// a type of the module `tasks`, names its attributes itself in `task::attach_ops`).
#[test]
fn every_attach_names_the_optional_attributes() {
    for (name, src) in [
        ("archives.rs", include_str!("../archives.rs")),
        ("docling.rs", include_str!("../docling.rs")),
        ("file.rs", include_str!("../file.rs")),
        ("gone.rs", include_str!("../gone.rs")),
        ("lib.rs", include_str!("../lib.rs")),
        ("mdplain.rs", include_str!("../mdplain.rs")),
        ("binder.rs", include_str!("../binder.rs")),
        ("placement.rs", include_str!("../placement.rs")),
        ("seats.rs", include_str!("../seats.rs")),
        ("records.rs", include_str!("../records.rs")),
        ("text.rs", include_str!("../text.rs")),
        ("time.rs", include_str!("../time.rs")),
        ("view.rs", include_str!("../view.rs")),
        ("channel.rs", include_str!("../channel.rs")),
        ("content.rs", include_str!("../content.rs")),
        ("fault.rs", include_str!("../fault.rs")),
        ("import.rs", include_str!("../import.rs")),
        ("loose.rs", include_str!("../loose.rs")),
        ("release.rs", include_str!("../release.rs")),
        ("render.rs", include_str!("../render.rs")),
        ("retry.rs", include_str!("../retry.rs")),
        ("source.rs", include_str!("../source.rs")),
        ("unpack.rs", include_str!("../unpack.rs")),
        ("upgrade.rs", include_str!("../upgrade.rs")),
    ] {
        assert!(!src.contains(r#""op": "attach""#), "{name} writes an attach by hand");
    }
    let op = attach("x", UNPACK_LOG, json!({ "sha256": "abc", "notes": [ { "code": "a" } ] }));
    assert_eq!(
        op,
        json!({ "op": "attach", "id": "x", "type": UNPACK_LOG,
                "values": { "sha256": "abc", "notes": [ { "code": "a" } ], "toolVersion": null, "total": null,
                            "unpackKept": null, "unpackKeptMore": null } })
    );
    assert!(optional(UNPACK_PENDING).is_empty() && optional("dms:Unknown").is_empty());
}

/// A log with notes, detached, and attached again without them: on a kernel that keeps a detached
/// type's values the notes would come back; named as `null` they are gone. On a kernel whose
/// re-attached types start empty, the same.
#[test]
fn a_log_attached_again_does_not_bring_back_its_notes() {
    for fresh in [false, true] {
        let log = json!({ "sha256": "abc", "tool": "unknown", "at": "t0", "partCount": 0, "byteCount": 0,
                          "notes": [ { "code": "archive.recursive" } ] });
        let mut f = Fake::new(json!({ "id": ID, "types": [ { "type": "dms:Document" }, { "type": UNPACK_LOG } ],
            "parts": [ { "type": "dms:Document", "attributes": {} }, { "type": UNPACK_LOG, "attributes": log } ] }));
        f.live = true;
        f.fresh_attach = fresh;
        use crate::Host;
        f.order(&json!([{ "op": "detach", "id": ID, "type": UNPACK_LOG }])).unwrap();
        let fresh_values = json!({ "sha256": "def", "tool": "unzip", "at": "t1", "partCount": 2, "byteCount": 4 });
        // by hand, leaving the notes out: the old kernel brings them back
        let mut raw = f.order(&json!([{ "op": "attach", "id": ID, "type": UNPACK_LOG, "values": fresh_values.clone() }]));
        let notes = |f: &Fake| crate::view::attribute(&f.get(ID).unwrap(), UNPACK_LOG, "notes").cloned();
        assert!(raw.is_ok());
        assert_eq!(notes(&f).is_some(), !fresh, "fresh {fresh}");
        f.order(&json!([{ "op": "detach", "id": ID, "type": UNPACK_LOG }])).unwrap();
        raw = f.order(&json!([attach(ID, UNPACK_LOG, fresh_values.clone())]));
        assert!(raw.is_ok());
        assert_eq!(notes(&f), None, "fresh {fresh}");
        let v = f.get(ID).unwrap();
        assert_eq!(crate::view::attribute(&v, UNPACK_LOG, "tool"), Some(&Value::from("unzip")));
    }
}
