use serde_json::{Value, json};

use super::fake::Fake;
use crate::import;

const NOW: &str = "2026-11-28T21:30:00Z";
const SRC: &str = "src-1";
const ROOM: &str = "room-src";
const DOC: &str = "doc-new";

fn source_view() -> Value {
    json!({ "id": SRC, "references": { "room": [ROOM] } })
}

fn doc_view(hash: Option<&str>) -> Value {
    json!({
        "id": DOC,
        "parts": [ { "type": "dms:Document", "attributes": { "title": "x", "contentHash": hash } } ],
        "content": { "sha256": "abc", "mediaType": "application/pdf" },
        "texts": [],
    })
}

fn other(id: &str, created: &str, source: Option<&str>, duplicate_of: Option<&str>) -> Value {
    let mut refs = json!({});
    if let Some(s) = source {
        refs["source"] = json!([s]);
    }
    if let Some(d) = duplicate_of {
        refs["duplicateOf"] = json!([d]);
    }
    json!({ "id": id, "created_at": created, "references": refs })
}

fn hosts(others: Vec<Value>) -> (Fake, Fake) {
    let caller = Fake::default().creating(json!({ "d": DOC }));
    let mut system = Fake::default().with(SRC, source_view()).with(DOC, doc_view(None));
    system.query_items = std::iter::once(json!({ "id": DOC, "created_at": "z", "references": {} }))
        .chain(others)
        .collect();
    (caller, system)
}

fn params() -> Value {
    json!({ "upload": "upl_1", "mediaType": "Application/PDF; x=y", "filename": "scan.pdf", "source": SRC, "concerns": ["c1", "c1", "c2"] })
}

#[test]
fn import_from_a_source_orders_in_the_planned_identities() {
    let (caller, system) = hosts(vec![]);
    let out = import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": DOC }));
    assert_eq!(
        caller.ops(),
        vec![
            json!({ "op": "create", "ref": "d", "room": ROOM, "types": { "dms:Document": { "title": "scan.pdf" } } }),
            json!({ "op": "content", "id": "d", "mediaType": "application/pdf", "upload": "upl_1", "filename": "scan.pdf" }),
            json!({ "op": "link", "reference": "dms:Document.concerns", "from": "d", "to": "c1" }),
            json!({ "op": "link", "reference": "dms:Document.concerns", "from": "d", "to": "c2" }),
        ]
    );
    let sys = system.ops();
    assert_eq!(
        sys[0],
        json!({ "op": "update", "id": SRC, "types": { "dms:ScanSource": { "lastImportAt": NOW } } }),
        "serialize first"
    );
    assert_eq!(
        sys[1],
        json!({ "op": "link", "reference": "dms:Document.source", "from": DOC, "to": SRC })
    );
    assert_eq!(
        sys[2],
        json!({ "op": "update", "id": DOC, "types": { "dms:Document": { "contentHash": "sha256:abc" } } })
    );
    assert_eq!(sys.len(), 3);
    assert_eq!(system.queries.borrow()[0]["where"], "contentHash = 'sha256:abc'");
}

#[test]
fn hash_already_set_by_the_hook_is_not_written_again() {
    let (caller, mut system) = hosts(vec![]);
    system.views.insert(DOC.into(), doc_view(Some("sha256:abc")));
    import(&caller, &system, &params(), NOW).unwrap();
    assert!(!system.ops().iter().any(|o| o["types"]["dms:Document"]["contentHash"].is_string()));
}

#[test]
fn duplicate_from_the_same_source_is_refused_with_the_id_only_if_readable() {
    let (caller, system) = hosts(vec![other("old", "a", Some(SRC), None)]);
    let e = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(
        e.contains("dms.duplicate") && e.contains("hint") && !e.contains("\"existing\""),
        "{e}"
    );

    let (caller, system) = hosts(vec![other("old", "a", Some(SRC), None)]);
    let caller = caller.with("old", json!({ "id": "old" }));
    let e = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(e.contains("\"existing\":\"old\""), "{e}");
}

#[test]
fn duplicate_from_another_source_points_to_the_oldest_original() {
    let (caller, system) = hosts(vec![
        other("b", "2026-01-02", Some("src-2"), None),
        other("a", "2026-01-01", None, None),
        other("c", "2026-01-03", Some("src-3"), Some("a")),
    ]);
    let out = import(&caller, &system, &params(), NOW).unwrap();
    assert!(out.get("duplicateOf").is_none(), "the caller cannot read the original");
    assert_eq!(
        system.ops().last().unwrap(),
        &json!({ "op": "link", "reference": "dms:Document.duplicateOf", "from": DOC, "to": "a" })
    );

    let (caller, system) = hosts(vec![other("a", "2026-01-01", None, None)]);
    let caller = caller.with("a", json!({ "id": "a" }));
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap()["duplicateOf"], "a");
}

#[test]
fn equal_creation_times_choose_the_smallest_id() {
    let (caller, system) = hosts(vec![other("y", "t", Some("s2"), None), other("x", "t", Some("s3"), None)]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "x");
}

#[test]
fn when_all_duplicates_point_to_an_original_that_one_is_taken() {
    let (caller, system) = hosts(vec![other("c", "t", Some("s2"), Some("root"))]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "root");
}

#[test]
fn without_a_source_nothing_is_refused_and_the_room_is_required() {
    let (caller, system) = hosts(vec![other("old", "a", None, None)]);
    let p = json!({ "upload": "u", "mediaType": "image/png", "room": "r1" });
    let out = import(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out["id"], DOC);
    assert_eq!(caller.ops()[0]["room"], "r1");
    assert_eq!(caller.ops()[0]["types"]["dms:Document"]["title"], "Document 2026-11-28");
    assert!(!system.ops().iter().any(|o| o["reference"] == "dms:Document.source"));

    let e = import(&caller, &system, &json!({ "upload": "u", "mediaType": "image/png" }), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"room\""), "{e}");
}

#[test]
fn parameters_are_checked_before_anything_is_written() {
    let (caller, system) = hosts(vec![]);
    for (p, param) in [
        (json!({ "mediaType": "a/b", "room": "r" }), "upload"),
        (json!({ "upload": "u", "room": "r" }), "mediaType"),
        (
            json!({ "upload": "u", "mediaType": "a/b", "room": "r", "documentDate": "28.11.2026" }),
            "documentDate",
        ),
        (
            json!({ "upload": "u", "mediaType": "a/b", "room": "r", "concerns": "c1" }),
            "concerns",
        ),
    ] {
        let e = import(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{e}");
    }
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

#[test]
fn title_and_date_are_taken_over() {
    let (caller, system) = hosts(vec![]);
    let p = json!({ "upload": "u", "mediaType": "a/b", "room": "r", "title": " Invoice ", "documentDate": "2026-11-20", "sender": "ACME" });
    import(&caller, &system, &p, NOW).unwrap();
    assert_eq!(
        caller.ops()[0]["types"]["dms:Document"],
        json!({ "title": "Invoice", "documentDate": "2026-11-20", "sender": "ACME" })
    );
}

#[test]
fn media_types_are_normalized() {
    assert_eq!(crate::import::normalize_media_type("Text/Plain; charset=UTF-8"), "text/plain");
    assert_eq!(crate::import::normalize_media_type("application/pdf"), "application/pdf");
}
