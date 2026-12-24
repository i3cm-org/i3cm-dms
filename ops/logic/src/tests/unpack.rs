use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID};
use crate::unpack::{MAX_TREE_BYTES, MAX_TREE_PARTS, file_name, is_archive, is_archive_path};
use crate::{add_parts, finish_unpack, status_of};

const NOW: &str = "2026-12-02T23:00:00Z";
const TOP: &str = "00000000-0000-0000-0000-0000000000aa";
const MID: &str = "00000000-0000-0000-0000-0000000000bb";
const UR: &str = "dms:UnpackRecord";
/// The unpacking record of the archive `ID`, version 7.
const REC: &str = "urec-1";
const TOP_REC: &str = "urec-top";
const MID_REC: &str = "urec-mid";

/// An archive as the carrier sees it: media type, its container (if a part), its parts; `record`
/// holds the attributes of its unpacking record beyond `documentId` (kept in `_record` until
/// [`hosts`] makes the record of it).
fn archive(media: &str, container: Option<&str>, parts: &[&str], record: Option<Value>) -> Value {
    let mut refs = json!({});
    if let Some(c) = container {
        refs["container"] = json!([c]);
    }
    if !parts.is_empty() {
        refs["parts"] = json!(parts);
    }
    json!({
        "id": ID, "rooms": ["room-a"], "_version": 4, "types": [ { "type": "dms:Document" } ],
        "parts": [ { "type": "dms:Document", "attributes": { "title": "a.zip", "contentHash": "sha256:ab'c" } } ], "texts": [],
        "content": { "sha256": "abc", "mediaType": media }, "references": refs, "_record": record.unwrap_or(json!({})),
    })
}

/// The unpacking record `id` of document `document`.
fn record(id: &str, document: &str, version: Option<i64>, attrs: Value) -> Value {
    let mut a = attrs;
    a["documentId"] = json!(document);
    // the record's work is on the archive's current content (`abc`) unless `attrs` names it
    if a.get("inputSha256").is_none() {
        a["inputSha256"] = json!("abc");
    }
    let mut v = json!({ "id": id, "types": [ { "type": UR } ], "parts": [ { "type": UR, "attributes": a } ], "references": { "document": [document] } });
    if let Some(n) = version {
        v["_version"] = json!(n);
    }
    v
}

/// The unpacker (reads the archive, writes its record, has `derive`) and the carrier (reads the
/// archive and finds its record `REC`, version 7).
fn hosts(mut view: Value) -> (Fake, Fake) {
    let attrs = view.as_object_mut().unwrap().remove("_record").unwrap_or(json!({}));
    let mut caller = Fake::new(json!({ "id": ID }));
    caller.may_on = vec![(REC.into(), "write".into()), (ID.into(), "derive".into())];
    let rec = record(REC, ID, Some(7), attrs);
    let mut system = Fake::new(view).with(REC, rec.clone()).creating(
        json!({ "dms-part-00000000-0000-0000-0000-000000000001-0": "part-0", "dms-part-00000000-0000-0000-0000-000000000001-1": "part-1" }),
    );
    system.query_items.push(rec);
    system.live = super::fake::read_model();
    (caller, system)
}

/// Adds a document `id` (an archive inside `up`, if given) and, with `attrs`, its record `rec` to
/// the carrier.
fn container(mut system: Fake, id: &str, up: Option<&str>, rec: Option<(&str, Option<i64>, Value)>) -> Fake {
    let refs = up.map_or(json!({}), |u| json!({ "container": [u] }));
    system.views.insert(
        id.into(),
        json!({ "id": id, "types": [ { "type": "dms:Document" } ], "parts": [], "references": refs }),
    );
    if let Some((r, version, attrs)) = rec {
        let v = record(r, id, version, attrs);
        system.views.insert(r.into(), v.clone());
        system.query_items.push(v);
    }
    system
}

/// The query of the duplicate search (the others look for records).
fn path_query(system: &Fake) -> Value {
    system
        .queries
        .borrow()
        .iter()
        .find(|q| q["where"].as_str().is_some_and(|w| w.contains("archivePath")))
        .cloned()
        .expect("a search for paths")
}

fn part(path: &str, size: i64) -> Value {
    json!({ "ticket": format!("tk_{size}"), "mediaType": "Application/PDF", "path": path, "size": size })
}

fn params(parts: Vec<Value>) -> Value {
    json!({ "id": ID, "contentHash": "sha256:abc", "tool": "unzip", "toolVersion": "1", "parts": parts })
}

#[test]
fn parts_are_created_as_the_carrier_and_counted_in_the_callers_record() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let out = add_parts(&caller, &system, &params(vec![part("a/b.pdf", 10), part("c.pdf", 5)]), NOW).unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "a/b.pdf", "id": "part-0" }, { "path": "c.pdf", "id": "part-1" } ] })
    );
    assert_eq!(
        *caller.orders.borrow(),
        vec![json!({ "ops": [ { "op": "update", "id": REC, "types": { UR: {
            "unpackOutcome": "partial", "unpackParts": 2, "unpackBytes": 15, "unpackTriedAt": NOW, "unpackTool": "unzip",
            "unpackToolVersion": "1", "unpackTreeParts": 2, "unpackTreeBytes": 15 } } } ],
            "expectVersions": { REC: 7 } })]
    );
    // the link to the archive before the content: the content hook finds an archive among the
    // parts inside this one; the document's own attributes stay untouched
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-part-00000000-0000-0000-0000-000000000001-0", "room": "room-a", "types": { "dms:Document": { "title": "b.pdf", "archivePath": "a/b.pdf", "archiveId": ID } } }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": "dms-part-00000000-0000-0000-0000-000000000001-0", "to": ID }),
            json!({ "op": "content", "id": "dms-part-00000000-0000-0000-0000-000000000001-0", "mediaType": "application/pdf", "filename": "b.pdf", "ticket": "tk_10" }),
            json!({ "op": "create", "ref": "dms-part-00000000-0000-0000-0000-000000000001-1", "room": "room-a", "types": { "dms:Document": { "title": "c.pdf", "archivePath": "c.pdf", "archiveId": ID } } }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": "dms-part-00000000-0000-0000-0000-000000000001-1", "to": ID }),
            json!({ "op": "content", "id": "dms-part-00000000-0000-0000-0000-000000000001-1", "mediaType": "application/pdf", "filename": "c.pdf", "ticket": "tk_5" }),
        ]
    );
    let queries = system.queries.borrow();
    assert_eq!(
        *queries,
        vec![json!({ "where": format!("documentId = '{ID}'"), "limit": 20 })],
        "an archive without parts needs no search"
    );
}

#[test]
fn a_later_group_adds_to_the_counts_and_searches_the_paths_it_brings() {
    let rec = json!({ "unpackOutcome": "partial", "unpackParts": 3, "unpackBytes": 100, "unpackTreeParts": 3,
                      "unpackTreeBytes": 100, "unpackTries": 1, "unpackTool": "unzip" });
    let (caller, mut system) = hosts(archive("application/zip", None, &["x1", "x2", "x3"], Some(rec)));
    // a part with one of the paths, but of another archive with the same content
    system.query_items.push(
        json!({ "id": "other", "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "it's\\x.pdf" } } ],
                "references": { "container": ["another-archive"] } }),
    );
    let mut p = params(vec![part("it's\\x.pdf", 1)]);
    p["parts"][0]["path"] = json!("it's/x.pdf");
    add_parts(&caller, &system, &p, NOW).unwrap();
    let q = path_query(&system);
    assert_eq!(q["where"], format!("archiveId = '{ID}' and archivePath in ('it\\'s/x.pdf')"));
    assert_eq!(q["references"], true);
    let op = &caller.ops()[0];
    assert_eq!((op["op"].as_str(), op["id"].as_str()), (Some("update"), Some(REC)));
    assert_eq!(
        op["types"][UR],
        json!({ "unpackOutcome": "partial", "unpackParts": 4, "unpackBytes": 101, "unpackTriedAt": NOW, "unpackTool": "unzip",
                "unpackToolVersion": "1", "unpackTreeParts": 4, "unpackTreeBytes": 101 })
    );
}

#[test]
fn paths_the_archive_has_refuse_the_call_before_anything_is_written() {
    let (caller, mut system) = hosts(archive("application/zip", None, &["x1"], Some(json!({ "unpackParts": 1 }))));
    system.query_items.extend([
        json!({ "id": "x1", "created_by": CARRIER_ACCOUNT, "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "a.pdf", "looseOf": ID } } ],
                "references": { "container": [ID] } }),
        json!({ "id": "y", "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "b.pdf" } } ],
                "references": { "container": ["elsewhere"] } }),
    ]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1), part("b.pdf", 1)]), NOW).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "dms.duplicate_part");
    assert_eq!(v["status"], 409);
    assert_eq!(v["params"]["existing"], json!([ { "path": "a.pdf", "id": "x1" } ]));
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// The counts of the tree stand only at the record of the outermost archive.
#[test]
fn a_nested_archive_counts_its_tree_on_the_outermost_record() {
    let (caller, system) = hosts(archive("application/x-tar", Some(TOP), &[], None));
    let top = json!({ "unpackOutcome": "ok", "unpackTreeParts": 7, "unpackTreeBytes": 70 });
    let system = container(system, TOP, None, Some((TOP_REC, Some(9), top)));
    add_parts(&caller, &system, &params(vec![part("n.txt", 3)]), NOW).unwrap();
    let values = &caller.ops()[0]["types"][UR];
    assert!(
        values.get("unpackTreeParts").is_none(),
        "the inner archive's record keeps no tree counts"
    );
    let orders = system.orders.borrow();
    assert_eq!(orders[0]["expectVersions"], json!({ TOP_REC: 9 }));
    let ops = orders[0]["ops"].as_array().unwrap();
    assert_eq!(
        ops.last().unwrap(),
        &json!({ "op": "update", "id": TOP_REC, "types": { UR: { "unpackTreeParts": 8, "unpackTreeBytes": 73 } } })
    );
}

#[test]
fn the_tree_is_limited_in_parts_and_bytes() {
    for (tree_parts, tree_bytes, size) in [(MAX_TREE_PARTS - 1, 0, 1), (0, MAX_TREE_BYTES - 10, 11)] {
        let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
        let top = json!({ "unpackOutcome": "skipped", "unpackTreeParts": tree_parts, "unpackTreeBytes": tree_bytes });
        let system = container(system, TOP, None, Some((TOP_REC, Some(9), top)));
        let e = add_parts(&caller, &system, &params(vec![part("a", size), part("b", 0)]), NOW).unwrap_err();
        assert!(e.contains("\"dms.too_many_parts\""), "{e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.too_many_parts"), 422);
}

#[test]
fn a_circle_of_containers_is_refused() {
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = container(system, TOP, Some(ID), None);
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.container_chain\""), "{e}");
}

#[test]
fn bad_parts_and_documents_that_are_no_archives_are_refused() {
    let many: Vec<Value> = (0..51).map(|i| part(&format!("f{i}"), 1)).collect();
    let mut bad_name = part("a.pdf", 1);
    bad_name["filename"] = json!("../a.pdf");
    let mut no_size = part("a.pdf", 1);
    no_size["size"] = json!(-1);
    let long = "a/".repeat(600);
    for (parts, expected) in [
        (vec![], "\"param\":\"parts\""),
        (many, "\"param\":\"parts\""),
        (vec![part("/abs.pdf", 1)], "\"param\":\"parts.path\""),
        (vec![part("a/../b.pdf", 1)], "\"param\":\"parts.path\""),
        (vec![part("a//b.pdf", 1)], "\"param\":\"parts.path\""),
        (vec![part("a\\b.pdf", 1)], "\"param\":\"parts.path\""),
        (vec![part("a\u{7}.pdf", 1)], "\"param\":\"parts.path\""),
        (vec![part(&format!("{long}x"), 1)], "\"param\":\"parts.path\""),
        (vec![part("a.pdf", 1), part("a.pdf", 2)], "\"param\":\"parts.path\""),
        (vec![no_size], "\"param\":\"parts.size\""),
        (vec![bad_name], "\"param\":\"parts.filename\""),
    ] {
        let (caller, system) = hosts(archive("application/zip", None, &[], None));
        let e = add_parts(&caller, &system, &params(parts), NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    // a document without an unpacking record is no archive in the work list
    let (caller, mut system) = hosts(archive("application/zip", None, &[], None));
    system.query_items.clear();
    // a document of another media type with a record (an archive without content: see
    // `an_archive_without_content_loses_its_record_and_stores_nothing`)
    {
        let expected = "\"dms.not_an_archive\"";
        let (caller, system) = hosts(archive("application/pdf", None, &[], None));
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        let e = finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
            NOW,
        )
        .unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.not_an_archive\""), "{e}");
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.not_an_archive\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.not_an_archive"), 422);
    assert_eq!(status_of("dms.duplicate_part"), 409);
}

#[test]
fn a_caller_that_cannot_read_the_archive_writes_nothing() {
    let (_, system) = hosts(archive("application/zip", None, &[], None));
    let caller = Fake::default();
    assert!(add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).is_err());
    assert!(
        finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
            NOW
        )
        .is_err()
    );
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// An unpacker writes the derived texts of the archive with `derive` and its record with `write`;
/// without either nothing is written.
#[test]
fn unpacking_needs_derive_on_the_archive_and_write_on_its_record() {
    for keep in [0, 1] {
        let (mut caller, system) = hosts(archive("application/zip", None, &[], None));
        caller.may_on.remove(keep);
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains("\"rights.denied\""), "{e}");
        let e = finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
            NOW,
        )
        .unwrap_err();
        assert!(e.contains("\"rights.denied\""), "{e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

#[test]
fn finishing_writes_the_record_and_the_table_of_contents() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let rec = json!({ "unpackOutcome": "partial", "unpackParts": 2, "unpackBytes": 9, "unpackTries": 1, "unpackNote": "old" });
    let (caller, system) = hosts(archive("application/zip", None, &["x1", "x2"], Some(rec)));
    let p = json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "tool": "unzip", "total": 2, "md": "| Path |\n|---|\n| [a](x1) |" });
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap(), json!({ "id": ID, "tries": 2 }));
    assert_eq!(
        *caller.orders.borrow(),
        vec![json!({ "ops": [ { "op": "update", "id": REC, "types": { UR: {
            "unpackOutcome": "ok", "unpackTries": 2, "unpackTriedAt": NOW, "unpackToolVersion": null, "unpackNote": null,
            "unpackTotal": 2, "unpackTool": "unzip" } } } ], "expectVersions": { REC: 7 } })]
    );
    // mdplain is the text hook's
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "| Path |\n|---|\n| [a](x1) |" })]
    );
}

#[test]
fn a_failed_attempt_carries_no_texts_and_mdplain_is_refused() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let (caller, system) = hosts(archive("application/gzip; x=1", None, &[], None));
    let long = "n".repeat(3000);
    let p = json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed", "note": long });
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap()["tries"], 1);
    let op = &caller.ops()[0];
    assert_eq!((op["op"].as_str(), op["id"].as_str()), (Some("update"), Some(REC)));
    let values = &op["types"][UR];
    assert_eq!(values["unpackNote"].as_str().unwrap().len(), 2000);
    assert!(values["unpackTotal"].is_null());
    assert!(system.ops().is_empty());

    for (p, expected) in [
        (
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed", "md": "x" }),
            "\"dms.unpack_payload\"",
        ),
        (
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "empty", "md": "x" }),
            "\"dms.unpack_payload\"",
        ),
        (
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "partial" }),
            "\"param\":\"outcome\"",
        ),
        (
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "md": "x", "mdplain": "x" }),
            "\"param\":\"mdplain\"",
        ),
        (
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "total": -1 }),
            "\"param\":\"total\"",
        ),
        (
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "md": "![](data:image/png;base64,AA)" }),
            "\"dms.md_inline_image\"",
        ),
    ] {
        let (caller, system) = hosts(archive("application/zip", None, &[], None));
        let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    // skipped keeps what it read: the table of contents names the parts already stored
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let p = json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "skipped", "note": "archive.limit", "md": "a" });
    finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "a" })]
    );
}

#[test]
fn archive_paths_and_file_names() {
    assert!(is_archive(Some("Application/ZIP")) && is_archive(Some("application/x-compressed-tar; q=1")));
    // dms knows archives by their media type only: a 7z archive is one, a TNEF attachment is not
    assert!(is_archive(Some("application/x-7z-compressed")) && crate::records::unpackable(Some("Application/X-7z-Compressed")));
    assert!(!is_archive(Some("application/ms-tnef")) && !is_archive(Some("application/x-rar-compressed")) && !is_archive(None));
    assert!(is_archive_path("a/b c/d.pdf") && is_archive_path("x (2).pdf") && is_archive_path("..a/b.."));
    for bad in ["", "/a", "a/", "a//b", "./a", "a/./b", "a/..", "a\\b", "a\u{0}b"] {
        assert!(!is_archive_path(bad), "{bad:?}");
    }
    assert_eq!(file_name("dir/Report: 2026?.pdf"), "Report_ 2026_.pdf");
    assert_eq!(file_name("dir/.hidden"), "hidden");
    assert_eq!(file_name("..."), "part");
    assert_eq!(
        file_name(&format!("{}a", "x ".repeat(100))).chars().last(),
        Some('x'),
        "no trailing space after cutting"
    );
    assert!(file_name(&"x".repeat(300)).len() <= 200);
}

/// Queries do not follow references: the search names only the parts' own attributes.
#[test]
fn the_search_uses_only_own_attributes_and_runs_when_the_parts_end_is_cut_short() {
    let mut view = archive("application/zip", None, &[], Some(json!({ "unpackOutcome": "partial" })));
    view["referencesTruncated"] = json!(["parts"]);
    let (caller, system) = hosts(view);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    let q = path_query(&system)["where"].as_str().unwrap().to_string();
    assert_eq!(q, format!("archiveId = '{ID}' and archivePath in ('a.pdf')"));
    assert!(!q.contains("container."), "{q}");
}

#[test]
fn a_closed_attempt_takes_no_more_parts_and_no_second_end() {
    for outcome in ["ok", "empty", "skipped"] {
        let (caller, system) = hosts(archive("application/zip", None, &[], Some(json!({ "unpackOutcome": outcome }))));
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains("\"dms.unpack_closed\""), "{outcome}: {e}");
        let e = finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
            NOW,
        )
        .unwrap_err();
        assert!(e.contains("\"dms.unpack_closed\""), "{outcome}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.unpack_closed"), 409);
    // failed and partial stay open
    for outcome in ["partial", "failed"] {
        let (caller, system) = hosts(archive("application/zip", None, &[], Some(json!({ "unpackOutcome": outcome }))));
        add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap();
    }
}

/// Leftover parts of earlier content (`stale`) keep new parts out until a clerk clears them.
#[test]
fn a_stale_record_takes_no_parts_and_no_end() {
    let (caller, system) = hosts(archive("application/zip", None, &[], Some(json!({ "unpackState": "stale" }))));
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.unpack_stale\"") && e.contains("dms:retry"), "{e}");
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.unpack_stale\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.unpack_stale"), 409);
}

/// A frozen archive is unpacked into loose parts: each part is created in the archive's first
/// room with `looseOf`, linked as `containerOf` (not `container`) before its content, and placed
/// in the archive's other rooms; the answer has no `done`. The record is written as at any other
/// archive.
#[test]
fn a_frozen_archive_gets_loose_parts() {
    let mut view = archive("application/zip", None, &[], None);
    view["frozen"] = json!(true);
    view["rooms"] = json!(["room-a", "room-b"]);
    let (caller, system) = hosts(view);
    let out = add_parts(&caller, &system, &params(vec![part("a/b.pdf", 10)]), NOW).unwrap();
    assert_eq!(out, json!({ "parts": [ { "path": "a/b.pdf", "id": "part-0" } ] }));
    assert_eq!(caller.ops()[0]["types"][UR]["unpackOutcome"], "partial");
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-part-00000000-0000-0000-0000-000000000001-0", "room": "room-a", "types": { "dms:Document": { "title": "b.pdf", "archivePath": "a/b.pdf", "archiveId": ID, "looseOf": ID } } }),
            json!({ "op": "link", "reference": "dms:Document.containerOf", "from": "dms-part-00000000-0000-0000-0000-000000000001-0", "to": ID }),
            json!({ "op": "place", "id": "dms-part-00000000-0000-0000-0000-000000000001-0", "room": "room-b" }),
            json!({ "op": "content", "id": "dms-part-00000000-0000-0000-0000-000000000001-0", "mediaType": "application/pdf", "filename": "b.pdf", "ticket": "tk_10" }),
        ]
    );
    // not frozen, two rooms: parts as before, no place (the kernel lists them in all rooms)
    let mut view = archive("application/zip", None, &[], None);
    view["rooms"] = json!(["room-a", "room-b"]);
    let (caller, system) = hosts(view);
    add_parts(&caller, &system, &params(vec![part("c.pdf", 1)]), NOW).unwrap();
    let ops = system.ops();
    assert!(ops.iter().all(|o| o["op"] != "place"), "{ops:?}");
    assert_eq!(ops[1]["reference"], "dms:Document.container");
    assert!(ops[0]["types"]["dms:Document"].get("looseOf").is_none());
}

/// An empty list of parts is `dms.bad_params` at every archive, frozen or not; `finishUnpack` at a
/// frozen archive closes the attempt like at any other and writes its table of contents.
#[test]
fn a_frozen_archive_is_finished_like_any_other() {
    for frozen in [false, true] {
        let mut view = archive(
            "application/zip",
            None,
            &[],
            Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 })),
        );
        view["frozen"] = json!(frozen);
        let (caller, system) = hosts(view.clone());
        let e = add_parts(&caller, &system, &json!({ "id": ID, "parts": [] }), NOW).unwrap_err();
        assert!(
            e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"parts\""),
            "{frozen}: {e}"
        );
        assert!(caller.ops().is_empty() && system.ops().is_empty());
        let (caller, system) = hosts(view);
        let out = finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "md": "x" }),
            NOW,
        )
        .unwrap();
        assert_eq!(out, json!({ "id": ID, "tries": 1 }), "{frozen}");
        assert_eq!(caller.ops()[0]["types"][UR]["unpackOutcome"], "ok");
        assert_eq!(
            system.ops()[0],
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "x" })
        );
    }
}

/// The chain of archives follows `containerOf` as well: a loose part that is an archive waits for
/// its frozen archive and counts its tree there.
#[test]
fn the_chain_follows_loose_parts() {
    let mut view = archive("application/x-tar", None, &[], None);
    view["references"]["containerOf"] = json!([TOP]);
    let (caller, system) = hosts(view);
    let system = container(system, TOP, None, Some((TOP_REC, Some(9), json!({ "unpackOutcome": "partial" }))));
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.outermost_in_progress\""), "{e}");
    // finished: the counts of the tree go to the outermost record
    let mut view = archive("application/x-tar", None, &[], None);
    view["references"]["containerOf"] = json!([TOP]);
    let (caller, system) = hosts(view);
    let system = container(
        system,
        TOP,
        None,
        Some((
            TOP_REC,
            Some(9),
            json!({ "unpackOutcome": "ok", "unpackTreeParts": 5, "unpackTreeBytes": 50 }),
        )),
    );
    add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap();
    let ops = system.ops();
    let top = ops.iter().find(|o| o["id"] == TOP_REC).expect("the outermost record");
    assert_eq!(top["types"][UR]["unpackTreeParts"], 6);
    // waiting for the frozen archive it is a loose part of
    let mut view = archive("application/x-tar", None, &[], Some(json!({ "unpackState": "waiting" })));
    view["references"]["containerOf"] = json!([TOP]);
    let (caller, system) = hosts(view);
    let system = container(system, TOP, None, Some((TOP_REC, Some(9), json!({ "unpackOutcome": "ok" }))));
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.archive_waiting\""), "{e}");
}

/// The duplicate search also knows the loose parts of a frozen archive.
#[test]
fn paths_of_loose_parts_refuse_the_call() {
    let mut view = archive("application/zip", None, &[], Some(json!({ "unpackParts": 1 })));
    view["frozen"] = json!(true);
    view["references"]["looseParts"] = json!(["x1"]);
    let (caller, mut system) = hosts(view);
    system.query_items.push(
        json!({ "id": "x1", "created_by": CARRIER_ACCOUNT, "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "a.pdf", "looseOf": ID } } ],
                "references": { "containerOf": [ID] } }),
    );
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    // the same path at an object someone else linked by containerOf: no part of the archive
    for item in system.query_items.iter_mut().filter(|i| i["id"] == "x1") {
        item["created_by"] = json!("acct-user");
    }
    let r = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW);
    assert!(r.as_ref().err().is_none_or(|e| !e.contains("dms.duplicate_part")), "{r:?}");
}

/// An archive deleted meanwhile: its records go, the call answers with success and `done`.
#[test]
fn a_gone_archive_deletes_its_records_with_done() {
    let (caller, mut system) = hosts(archive("application/zip", None, &[], None));
    system.views.remove(ID);
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })]);
    assert!(caller.ops().is_empty());
}

#[test]
fn an_inner_archive_waits_for_a_record_on_the_outermost() {
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = container(system, TOP, None, None);
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.outermost_not_unpacked\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.outermost_not_unpacked"), 422);
}

#[test]
fn a_part_larger_than_the_tree_may_hold_is_refused_as_a_parameter() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let e = add_parts(
        &caller,
        &system,
        &params(vec![part("a", MAX_TREE_BYTES + 1), part("b", i64::MAX)]),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"param\":\"parts.size\""), "{e}");
}

#[test]
fn an_inner_archive_waits_while_the_outermost_is_being_unpacked() {
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = container(system, TOP, None, Some((TOP_REC, Some(9), json!({ "unpackOutcome": "partial" }))));
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.outermost_in_progress\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.outermost_in_progress"), 409);
}

/// The module links a part to its archive before its content; the content hook gives an archive
/// among the parts its record with `waiting`. Finishing the outer archive ends `waiting` at the
/// records of the archives inside.
#[test]
fn archives_inside_wait_and_are_released_when_the_outer_one_is_finished() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let mut p = params(vec![part("inner.zip", 1)]);
    p["parts"][0]["mediaType"] = json!("application/zip");
    add_parts(&caller, &system, &p, NOW).unwrap();
    let ops = system.ops();
    assert_eq!(
        ops.iter().map(|o| o["op"].as_str().unwrap()).collect::<Vec<_>>(),
        vec!["create", "link", "content"]
    );
    assert!(
        ops.iter().all(|o| !o.to_string().contains("unpackState")),
        "no state at the document"
    );

    let rec = Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 }));
    let (caller, mut system) = hosts(archive("application/zip", None, &["in1"], rec));
    system.query_items.extend([
        json!({ "id": "in1" }),
        record("urec-in1", "in1", Some(2), json!({ "unpackState": "waiting" })),
        record("urec-x", "x", Some(2), json!({ "unpackState": "waiting" })),
    ]);
    finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
        NOW,
    )
    .unwrap();
    let queries = system.queries.borrow();
    assert!(
        queries[1]["where"]
            .as_str()
            .unwrap()
            .starts_with(&format!("archiveId = '{ID}' and _content.mediaType in ('application/zip', ")),
        "{}",
        queries[1]
    );
    assert_eq!(queries[2]["where"], "unpackState = 'waiting' and documentId in ('in1')");
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": "urec-in1", "types": { UR: { "unpackState": null } } })]
    );
}

#[test]
fn an_archive_with_parts_is_not_empty() {
    let (caller, system) = hosts(archive(
        "application/zip",
        None,
        &["x"],
        Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 })),
    ));
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "empty" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.unpack_outcome\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.unpack_outcome"), 422);
}

/// The carrier may create documents anywhere; the module creates only parts, each with its link
/// to the archive in the same order.
#[test]
fn the_carrier_creates_only_parts_linked_to_their_archive() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    add_parts(&caller, &system, &params(vec![part("a.txt", 1), part("b/c.txt", 2)]), NOW).unwrap();
    assert!(caller.ops().iter().all(|o| o["op"] != "create"), "the caller creates no document");
    let ops = system.ops();
    let creates: Vec<&Value> = ops.iter().filter(|o| o["op"] == "create").collect();
    assert_eq!(creates.len(), 2);
    for c in creates {
        assert_eq!(c["types"].as_object().unwrap().keys().collect::<Vec<_>>(), vec!["dms:Document"]);
        assert!(c["types"]["dms:Document"]["archiveId"] == ID);
        assert!(
            ops.iter()
                .any(|o| o["op"] == "link" && o["reference"] == "dms:Document.container" && o["from"] == c["ref"] && o["to"] == ID),
            "{c}"
        );
    }
}

/// What a caller sends besides the documented fields does not reach the carrier's order.
#[test]
fn foreign_fields_of_the_caller_are_ignored() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let mut p = params(vec![part("a.pdf", 1)]);
    p["room"] = json!("room-of-my-choice");
    p["parts"][0]["room"] = json!("room-of-my-choice");
    p["parts"][0]["archiveId"] = json!("another-archive");
    p["parts"][0]["unpackState"] = json!("started");
    p["parts"][0]["types"] = json!({ "dms:Binder": {} });
    add_parts(&caller, &system, &p, NOW).unwrap();
    let ops = system.ops();
    assert_eq!(
        ops[0],
        json!({ "op": "create", "ref": "dms-part-00000000-0000-0000-0000-000000000001-0", "room": "room-a", "types": { "dms:Document": { "title": "a.pdf", "archivePath": "a.pdf", "archiveId": ID } } })
    );
    assert!(!ops.to_vec().iter().any(|o| o.to_string().contains("room-of-my-choice")
        || o.to_string().contains("another-archive")
        || o.to_string().contains("started")));
}

/// The caller's own order comes first: when the kernel refuses it, the carrier writes nothing.
#[test]
fn a_refused_caller_order_leaves_the_carrier_idle() {
    for finish in [false, true] {
        // with parts: addParts searches the paths before it writes, finishUnpack the waiting
        // archives only after the caller's order; both look for the record first
        let rec = Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 }));
        let (mut caller, system) = hosts(archive("application/zip", None, &["x"], rec));
        caller.fail_orders = Some(r#"{"error_id":"rights.denied","description":"not allowed or not found"}"#.into());
        let e = if finish {
            finish_unpack(
                &caller,
                &system,
                &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
                NOW,
            )
            .unwrap_err()
        } else {
            add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err()
        };
        assert!(e.contains("rights.denied"), "{e}");
        assert!(system.orders.borrow().is_empty(), "finish={finish}");
        assert_eq!(system.queries.borrow().len(), 1 + usize::from(!finish), "finish={finish}");
    }
}

#[test]
fn the_content_taken_must_still_be_the_archives() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let mut p = params(vec![part("a.pdf", 1)]);
    p["contentHash"] = json!("sha256:abc");
    add_parts(&caller, &system, &p, NOW).unwrap();
    for finish in [false, true] {
        let (caller, system) = hosts(archive("application/zip", None, &[], None));
        let e = if finish {
            finish_unpack(
                &caller,
                &system,
                &json!({ "id": ID, "outcome": "ok", "contentHash": "sha256:old" }),
                NOW,
            )
            .unwrap_err()
        } else {
            let mut p = params(vec![part("a.pdf", 1)]);
            p["contentHash"] = json!("sha256:old");
            add_parts(&caller, &system, &p, NOW).unwrap_err()
        };
        assert!(e.contains("\"dms.content_changed\""), "{e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.content_changed"), 409);
}

#[test]
fn a_waiting_archive_is_refused() {
    let view = archive("application/zip", Some(TOP), &[], Some(json!({ "unpackState": "waiting" })));
    for finish in [false, true] {
        let (caller, system) = hosts(view.clone());
        let e = if finish {
            finish_unpack(
                &caller,
                &system,
                &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
                NOW,
            )
            .unwrap_err()
        } else {
            add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err()
        };
        assert!(e.contains("\"dms.archive_waiting\""), "{e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.archive_waiting"), 409);
}

/// The archive directly around this one counts, not only the outermost.
#[test]
fn an_unfinished_archive_between_refuses_the_call() {
    for mid in [None, Some(json!({})), Some(json!({ "unpackOutcome": "partial" }))] {
        let (caller, system) = hosts(archive("application/zip", Some(MID), &[], None));
        let system = container(system, MID, Some(TOP), mid.clone().map(|a| (MID_REC, Some(2), a)));
        let system = container(system, TOP, None, Some((TOP_REC, Some(9), json!({ "unpackOutcome": "ok" }))));
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains("\"dms.container_in_progress\""), "{mid:?} {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.container_in_progress"), 409);
}

/// The counts of the tree are bound to the version of the outermost record; a view without a
/// version is refused rather than written unbound.
#[test]
fn an_outermost_record_without_a_version_is_not_written_unbound() {
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = container(system, TOP, None, Some((TOP_REC, None, json!({ "unpackOutcome": "ok" }))));
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.order_result\""), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// Exactly at the limits of the tree the call is taken; one more is refused (see above).
#[test]
fn the_tree_may_be_filled_exactly() {
    for (tree_parts, tree_bytes, size) in [(MAX_TREE_PARTS - 2, 0, 1), (0, MAX_TREE_BYTES - 10, 10)] {
        let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
        let top = json!({ "unpackOutcome": "skipped", "unpackTreeParts": tree_parts, "unpackTreeBytes": tree_bytes });
        let system = container(system, TOP, None, Some((TOP_REC, Some(3), top)));
        add_parts(&caller, &system, &params(vec![part("a", size), part("b", 0)]), NOW).unwrap();
        let ops = system.ops();
        assert_eq!(ops.last().unwrap()["id"], TOP_REC);
        let last = &ops.last().unwrap()["types"][UR];
        assert_eq!(last["unpackTreeParts"], json!(tree_parts + 2));
        assert_eq!(last["unpackTreeBytes"], json!(tree_bytes + size));
    }
}

/// The search for paths reads page after page and gives up loudly after 20 pages.
#[test]
fn the_search_for_paths_pages_and_has_an_end() {
    let other = |i: usize| json!({ "id": format!("o{i:05}"), "references": { "container": ["another-archive"] } });
    let mine = json!({ "id": "z-mine", "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "a.pdf" } } ],
                       "references": { "container": [ID] } });
    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], None));
    system.query_items.extend((0..600).map(other).chain([mine]));
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\"") && e.contains("z-mine"), "{e}");
    assert_eq!(system.queries.borrow().len(), 1 + 2);

    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], None));
    system.query_items.extend((0..20 * 500 + 1).map(other));
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.too_many_duplicates\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.too_many_duplicates"), 422);
}

/// The release of waiting archives pages through the archives inside, asks for their records in
/// groups of 50 and refuses more than 20 pages.
#[test]
fn the_release_of_waiting_archives_pages_and_has_an_end() {
    let rec = Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 }));
    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], rec.clone()));
    system.query_items.extend((0..501).map(|i| json!({ "id": format!("w{i:05}") })));
    system.query_items.extend((0..501).map(|i| {
        record(
            &format!("r{i:05}"),
            &format!("w{i:05}"),
            Some(1),
            json!({ "unpackState": "waiting" }),
        )
    }));
    finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!(system.ops().len(), 501);
    // the record, two pages of archives, eleven groups of records
    assert_eq!(system.queries.borrow().len(), 1 + 2 + 11);

    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], rec));
    system
        .query_items
        .extend((0..20 * 500 + 1).map(|i| json!({ "id": format!("w{i:05}") })));
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.too_many_parts\""), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// Finished archives between this one and the outermost let the call through.
#[test]
fn finished_archives_between_let_the_call_through() {
    for outcome in ["ok", "skipped", "failed"] {
        let (caller, system) = hosts(archive("application/zip", Some(MID), &[], None));
        let system = container(
            system,
            MID,
            Some(TOP),
            Some((MID_REC, Some(2), json!({ "unpackOutcome": outcome }))),
        );
        let system = container(system, TOP, None, Some((TOP_REC, Some(9), json!({ "unpackOutcome": "ok" }))));
        add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap();
        assert_eq!(system.orders.borrow()[0]["expectVersions"], json!({ TOP_REC: 9 }), "{outcome}");
    }
}

/// An archive a clerk unlinked from its container waits no more.
#[test]
fn an_unlinked_waiting_archive_can_be_unpacked() {
    let (caller, system) = hosts(archive("application/zip", None, &[], Some(json!({ "unpackState": "waiting" }))));
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(caller.ops()[0]["types"][UR]["unpackOutcome"], "partial");
    assert!(system.ops().iter().any(|o| o["op"] == "create"));
}

/// Content without a hash, or a hash that is not a string, never matches.
#[test]
fn a_content_hash_needs_a_hash_to_match() {
    let mut view = archive("application/zip", None, &[], None);
    view["content"].as_object_mut().unwrap().remove("sha256");
    let (caller, system) = hosts(view);
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "outcome": "ok", "contentHash": "sha256:abc" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.content_changed\""), "{e}");
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let e = finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "ok", "contentHash": 7 }), NOW).unwrap_err();
    assert!(e.contains("contentHash"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// The former parameter `upload` of a part is refused with a hint before anything is written.
#[test]
fn add_parts_refuses_upload() {
    let (caller, system) = hosts(archive("application/zip", None, &[], None));
    let mut p = part("a.pdf", 3);
    p["upload"] = json!("tk_3");
    let e = add_parts(&caller, &system, &params(vec![p]), NOW).unwrap_err();
    assert!(
        e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"upload\"") && e.contains("ticket"),
        "{e}"
    );
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// Three parts in one call: the content of each runs the content hook in the same call, which
/// creates a rendering record per part; every local name of the call is its own.
#[test]
fn three_parts_and_their_content_hooks_in_one_call() {
    let (caller, mut system) = hosts(archive("application/zip", None, &[], None));
    // the former local names too, so that a former build meets the hooks rather than a missing name
    system.created = Value::Object(
        (0..3)
            .flat_map(|i| {
                [
                    (format!("dms-part-{ID}-{i}"), json!(format!("part-{i}"))),
                    (format!("p{i}"), json!(format!("part-{i}"))),
                ]
            })
            .collect(),
    );
    for i in 0..3 {
        let mut v = super::content::view(None, "application/pdf", &[], &[], false);
        v["id"] = json!(format!("part-{i}"));
        system.views.insert(format!("part-{i}"), v);
    }
    let p = params(vec![part("a.pdf", 1), part("b.pdf", 2), part("c.pdf", 3)]);
    let out = super::fake::atomically(&[&caller, &system], || {
        let out = add_parts(&caller, &system, &p, NOW)?;
        for i in 0..3 {
            crate::on_content(&system, &json!({ "id": format!("part-{i}") }))?;
        }
        Ok(out)
    })
    .unwrap();
    assert_eq!(out["parts"].as_array().unwrap().len(), 3);
    let creates = system.ops().iter().filter(|o| o["op"] == "create").count();
    assert_eq!(creates, 6, "three parts and their rendering records");
}

/// An archive whose content was removed after its unpacking record was made, with a part stored
/// already and a table of contents.
fn without_content() -> Value {
    let mut v = archive(
        "application/zip",
        None,
        &["p1"],
        Some(json!({ "unpackOutcome": "partial", "unpackParts": 1, "unpackBytes": 3, "unpackTries": 1 })),
    );
    v["content"] = Value::Null;
    v["texts"] = json!(["dms:md", "dms:mdplain"]);
    v
}

/// Content removed since the record was made: `addParts` and `finishUnpack` delete that record and
/// answer `done: "no_content"` (an error would leave it in the work list for ever, without a try
/// counted, and the unpacker would come back again and again). The parts stored already and the
/// texts stay; none of the call's parts is stored; the caller writes nothing, no try is counted.
#[test]
fn an_archive_without_content_loses_its_record_and_stores_nothing() {
    let (caller, system) = hosts(without_content());
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 1), part("b.pdf", 2)]), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "no_content" }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })]);
    assert!(caller.ops().is_empty(), "no try counted");

    for outcome in ["ok", "empty", "skipped", "failed"] {
        let (caller, system) = hosts(without_content());
        let out = finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "outcome": outcome, "contentHash": "sha256:abc" }),
            NOW,
        )
        .unwrap();
        assert_eq!(out, json!({ "id": ID, "done": "no_content" }), "{outcome}");
        assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })], "{outcome}");
        assert!(caller.ops().is_empty(), "{outcome}: no try counted");
    }
    // a table of contents sent with the end is not stored either
    let (caller, system) = hosts(without_content());
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "md": "# a.zip" }),
        NOW,
    )
    .unwrap();
    assert_eq!(out["done"], "no_content");
    assert!(system.ops().iter().all(|o| o["op"] == "delete" && o["id"] == REC));
}

/// With a second unpacking record: that one goes on the way, the kept one after it, each once;
/// no rendering record is touched.
#[test]
fn an_archive_without_content_loses_only_its_unpacking_records() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let (mut caller, system) = hosts(without_content());
    caller.may_on.push(("urec-2".into(), "write".into()));
    let second = record("urec-2", ID, Some(2), json!({}));
    let rendering = json!({ "id": "rrec-1", "types": [ { "type": "dms:RenderRecord" } ],
        "parts": [ { "type": "dms:RenderRecord", "attributes": { "documentId": ID } } ], "references": { "document": [ID] } });
    let mut system = system.with("urec-2", second.clone()).with("rrec-1", rendering.clone());
    system.query_items.push(second);
    system.query_items.push(rendering);
    for call in ["addParts", "finishUnpack"] {
        system.orders.borrow_mut().clear();
        let out = if call == "addParts" {
            add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW)
        } else {
            finish_unpack(
                &caller,
                &system,
                &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
                NOW,
            )
        }
        .unwrap();
        assert_eq!(out, json!({ "id": ID, "done": "no_content" }), "{call}");
        assert_eq!(
            system.ops(),
            vec![json!({ "op": "delete", "id": "urec-2" }), json!({ "op": "delete", "id": REC })],
            "{call}"
        );
    }
}

/// The checks before the answer stay in their order: the parameters, the rights, a gone archive,
/// an empty list of parts come first; a held lock is explained.
#[test]
fn an_archive_without_content_is_checked_first() {
    // parameters
    let (caller, system) = hosts(without_content());
    let e = add_parts(&caller, &system, &params(vec![part("/abs.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"parts.path\""), "{e}");
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "done" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"param\":\"outcome\""), "{e}");
    // an empty list of parts
    let e = add_parts(&caller, &system, &params(vec![]), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"parts\""), "{e}");
    assert!(system.ops().is_empty());
    // rights: without derive, nothing is deleted
    let (mut caller, system) = hosts(without_content());
    caller.may_on.retain(|(_, r)| r != "derive");
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(system.ops().is_empty());
    // a held lock: the order fails with the module's hint
    let (caller, mut system) = hosts(without_content());
    system.fail_orders = Some(crate::error("lock.held", "locked", json!({ "id": REC })));
    let e = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "lock.held");
    assert!(v["hint"].as_str().unwrap().contains("try again"), "{e}");
}

/// Red probe: the answer of the versions before, the error `dms.no_content`, takes back the whole
/// order of the call, a deletion of the record too: the record stays, and the archive comes back
/// to the unpackers. Only an answer with success lets the deletion stand.
#[test]
fn an_error_answer_would_keep_the_record_of_an_archive_without_content() {
    use crate::Host;
    let (caller, system) = hosts(without_content());
    let old = super::fake::atomically(&[&caller, &system], || {
        system.order(&json!([{ "op": "delete", "id": REC }]))?;
        Err::<Value, String>(crate::error(
            "dms.no_content",
            "the document has no content to unpack",
            json!({ "id": ID }),
        ))
    });
    assert!(old.unwrap_err().contains("\"dms.no_content\""));
    assert!(system.ops().is_empty(), "the record is still there");
    for call in ["addParts", "finishUnpack"] {
        let (caller, system) = hosts(without_content());
        let new = super::fake::atomically(&[&caller, &system], || {
            if call == "addParts" {
                add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW)
            } else {
                finish_unpack(
                    &caller,
                    &system,
                    &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
                    NOW,
                )
            }
        });
        assert_eq!(new.unwrap(), json!({ "id": ID, "done": "no_content" }), "{call}");
        assert_eq!(
            system.ops(),
            vec![json!({ "op": "delete", "id": REC })],
            "{call}: the record is gone"
        );
    }
}

/// The way through: an archive loses its content, the unpacker's call deletes its record; new
/// content of an archive media type gives it a new record (the content hook), which names a new
/// run: the parts stored before are reconciled by the next unpacking, never deleted in the hook.
#[test]
fn an_archive_without_content_gets_a_new_record_with_new_content() {
    let (caller, system) = hosts(without_content());
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(out["done"], "no_content");
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })]);

    // the record is gone; new content comes, the archive still lists its parts
    let hook_on = |sha: &str, parts: &[String], frozen: bool| {
        let mut view = without_content();
        view["content"] = json!({ "sha256": sha, "mediaType": "application/zip" });
        view["parts"][0]["attributes"]["contentHash"] = json!("sha256:abc");
        view["references"] = json!({ "parts": parts });
        let mut hook = Fake::new(view);
        for p in parts {
            hook = hook.with(
                p,
                json!({ "id": p, "types": [{ "type": "dms:Document" }], "frozen": frozen, "references": { "container": [ID], "parts": [] } }),
            );
        }
        let out = crate::on_content(
            &hook,
            &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
        )
        .unwrap();
        assert_eq!(out["records"], json!(["unpack"]), "{sha}");
        let ops = hook.ops();
        let created = ops
            .iter()
            .find(|o| o["op"] == "create" && o["types"][UR]["documentId"] == ID)
            .unwrap_or_else(|| panic!("{sha}: a new record in {ops:?}"))["types"][UR]
            .clone();
        (out, ops, created.get("unpackState").cloned())
    };
    let one = vec!["p1".to_string()];

    // the record is gone, so the earlier content is unknown: nothing is replaced, the parts stay
    // and the new record names a new run, so that the next unpacking keeps the parts whose path
    // and bytes are unchanged and deletes the others
    for (sha, frozen) in [("abc", false), ("def", false), ("def", true)] {
        let (out, ops, state) = hook_on(sha, &one, frozen);
        assert_eq!(out["replaced"], false, "{sha}");
        assert_eq!(state, None, "not stale");
        assert!(ops.iter().all(|o| o["op"] != "delete"), "{ops:?}");
        let created = ops.iter().find(|o| o["op"] == "create").unwrap();
        assert_eq!(created["types"][UR]["unpackRun"], 1);
    }
}

/// An archive inside another, `waiting`, without content: the record is deleted before the
/// waiting check, so the archive does not stay waiting in the work list either.
#[test]
fn a_waiting_archive_without_content_loses_its_record() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let mut view = archive("application/zip", Some(TOP), &[], Some(json!({ "unpackState": "waiting" })));
    view["content"] = Value::Null;
    let (caller, system) = hosts(view);
    let system = container(system, TOP, None, Some((TOP_REC, Some(3), json!({}))));
    for call in ["addParts", "finishUnpack"] {
        system.orders.borrow_mut().clear();
        let out = if call == "addParts" {
            add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW)
        } else {
            finish_unpack(
                &caller,
                &system,
                &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
                NOW,
            )
        }
        .unwrap();
        assert_eq!(out, json!({ "id": ID, "done": "no_content" }), "{call}");
        assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": REC })], "{call}");
        assert!(caller.ops().is_empty(), "{call}");
    }
}

/// A record with a task part.
fn tasked(mut system: Fake, role: &str, subject: &str) -> Fake {
    let v = system.views.get_mut(REC).unwrap();
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
        "attributes": { "subject": subject, "status": "open", "role": role } }));
    let v = v.clone();
    system.query_items.retain(|x| x["id"] != REC);
    system.query_items.push(v);
    system
}

/// The third failure gives the unpacking up: the carrier attaches the task of the role responsible
/// for the preparation to the record (never to the archive), from a fresh read after the record is
/// written, in the same call; a later success takes it off; a task part of another module is left
/// as it is. The subject names the document's id, never its title or file name.
#[test]
fn unpacking_given_up_carries_a_task_until_it_comes_through() {
    let subject = format!("Unpacking of document {ID} given up: failed 3 times");
    let given_up = crate::task::attach_ops(REC, &subject, "dms:preparationResponsible");
    let live = |(mut caller, mut system): (Fake, Fake)| {
        system.share_live(&mut caller);
        (caller, system)
    };
    for (tries, attached) in [(1, false), (2, true)] {
        let (caller, system) = live(hosts(archive(
            "application/zip",
            None,
            &[],
            Some(json!({ "unpackOutcome": "failed", "unpackTries": tries })),
        )));
        let out = finish_unpack(
            &caller,
            &system,
            &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
            NOW,
        )
        .unwrap();
        assert_eq!(system.ops(), if attached { given_up.clone() } else { vec![] }, "tries {tries}");
        assert_eq!(out.get("task").is_some(), attached);
    }
    // tried again after it was given up (an unpacker took it anyway): the task goes on success
    let rec = json!({ "unpackOutcome": "failed", "unpackTries": 3 });
    let (mut caller, system) = hosts(archive("application/zip", None, &[], Some(rec.clone())));
    let mut system = tasked(system, "dms:preparationResponsible", &subject);
    system.share_live(&mut caller);
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "empty" }),
        NOW,
    )
    .unwrap();
    assert_eq!(system.ops(), crate::task::detach_ops(REC));
    assert_eq!(out["task"], "detached");
    // another module's task at the record, or another role of the module: neither changed nor
    // taken off, and none beside it
    for role in ["audit:reviewer", "dms:stockResponsible"] {
        for outcome in ["failed", "empty"] {
            let (mut caller, system) = hosts(archive(
                "application/zip",
                None,
                &[],
                Some(json!({ "unpackOutcome": "failed", "unpackTries": 2 })),
            ));
            let mut system = tasked(system, role, "theirs");
            system.share_live(&mut caller);
            let out = finish_unpack(
                &caller,
                &system,
                &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": outcome }),
                NOW,
            )
            .unwrap();
            assert!(system.ops().is_empty(), "{outcome}: {:?}", system.ops());
            assert_eq!(
                out.get("task").cloned(),
                (outcome == "failed").then(|| json!("foreign")),
                "{role} {outcome}"
            );
        }
    }
}

/// A part of the archive at `path`, with the content hash `sha`, stored in run `run` (if any).
fn stored_part(id: &str, path: &str, sha: &str, run: Option<i64>, frozen: bool) -> Value {
    let mut attrs = json!({ "archivePath": path, "archiveId": ID, "title": path });
    if let Some(r) = run {
        attrs["archiveRun"] = json!(r);
    }
    json!({ "id": id, "frozen": frozen, "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": attrs }],
            "content": { "sha256": sha, "mediaType": "application/pdf" }, "references": { "container": [ID], "parts": [] } })
}

/// An archive with new content (its record in run 2) and parts of the earlier content (run 1).
fn reconciling(parts: Vec<Value>, record: Value) -> (Fake, Fake) {
    let ids: Vec<&str> = parts.iter().map(|p| p["id"].as_str().unwrap()).collect();
    let (caller, mut system) = hosts(archive("application/zip", None, &ids, Some(record)));
    system.created["dms-part-00000000-0000-0000-0000-000000000001-2"] = json!("part-2");
    for p in parts {
        system.views.insert(p["id"].as_str().unwrap().into(), p.clone());
        system.query_items.push(p);
    }
    (caller, system)
}

fn with_sha(mut p: Value, sha: &str) -> Value {
    p["sha256"] = json!(sha);
    p
}

/// New content of an archive: the next unpacking keeps a part of the earlier run whose path and
/// bytes are unchanged (confirmed for this run, no new part), replaces one with other bytes or
/// without a hash, and refuses a path stored in this run already, as before.
#[test]
fn adding_parts_after_new_content_keeps_the_unchanged_ones() {
    let same = "1".repeat(64);
    let other = "2".repeat(64);
    let (caller, system) = reconciling(
        vec![
            stored_part("k1", "keep.pdf", &same, Some(1), false),
            stored_part("r1", "change.pdf", &same, None, false),
            stored_part("r2", "nohash.pdf", &same, Some(1), false),
        ],
        json!({ "unpackRun": 2 }),
    );
    let out = add_parts(
        &caller,
        &system,
        &params(vec![
            with_sha(part("keep.pdf", 1), &same.to_uppercase()),
            with_sha(part("change.pdf", 2), &other),
            part("nohash.pdf", 3),
        ]),
        NOW,
    )
    .unwrap();
    assert_eq!(out["parts"][0], json!({ "path": "keep.pdf", "id": "k1", "kept": true }));
    assert_eq!(out["replaced"], 2);
    let ops = system.ops();
    assert!(
        ops.contains(&json!({ "op": "update", "id": "k1", "types": { "dms:Document": { "archiveRun": 2 } } })),
        "{ops:?}"
    );
    assert!(ops.contains(&json!({ "op": "delete", "id": "r1" })) && ops.contains(&json!({ "op": "delete", "id": "r2" })));
    let created: Vec<&Value> = ops.iter().filter(|o| o["op"] == "create").collect();
    assert_eq!(created.len(), 2, "{ops:?}");
    assert!(created.iter().all(|c| c["types"]["dms:Document"]["archiveRun"] == 2));
    // the record counts every part of the call, kept ones included
    assert_eq!(caller.ops()[0]["types"][UR]["unpackParts"], 3);

    // a path stored in this run already: refused as before, also with the same bytes
    let (caller, system) = reconciling(vec![stored_part("n1", "new.pdf", &same, Some(2), false)], json!({ "unpackRun": 2 }));
    let e = add_parts(&caller, &system, &params(vec![with_sha(part("new.pdf", 1), &same)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\""), "{e}");
    // a frozen part of the earlier run with the same bytes: there already, as before (it cannot
    // be confirmed for this run)
    let (caller, system) = reconciling(vec![stored_part("f0", "f0.pdf", &same, Some(1), true)], json!({ "unpackRun": 2 }));
    let e = add_parts(&caller, &system, &params(vec![with_sha(part("f0.pdf", 1), &same)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\""), "{e}");
    // a frozen part of the earlier run with other bytes: refused, it cannot go
    let (caller, system) = reconciling(vec![stored_part("f1", "f.pdf", &same, Some(1), true)], json!({ "unpackRun": 2 }));
    let e = add_parts(&caller, &system, &params(vec![with_sha(part("f.pdf", 1), &other)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\""), "{e}");
    // an archive whose content never changed (no run): a stored path refuses, as before
    let (caller, system) = reconciling(vec![stored_part("p1", "p.pdf", &same, None, false)], json!({}));
    let e = add_parts(&caller, &system, &params(vec![with_sha(part("p.pdf", 1), &same)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\""), "{e}");
    // a malformed hash
    let (caller, system) = reconciling(vec![], json!({ "unpackRun": 2 }));
    let e = add_parts(&caller, &system, &params(vec![with_sha(part("x.pdf", 1), "xyz")]), NOW).unwrap_err();
    assert!(e.contains("parts.sha256"), "{e}");
}

/// Closing the attempt after new content deletes the parts of the earlier run that this run
/// neither kept nor replaced, at most 50 per call (an answer with `partsMore` wrote nothing else);
/// frozen ones stay; `failed` and `skipped` at the limit (`archive.limit`) leave them, another
/// `skipped` deletes them.
#[test]
fn finishing_after_new_content_deletes_the_parts_left_from_earlier_content() {
    let sha = "1".repeat(64);
    let mut parts = vec![
        stored_part("now", "now.pdf", &sha, Some(2), false),
        stored_part("fz", "fz.pdf", &sha, Some(1), true),
    ];
    parts.extend((0..3).map(|i| stored_part(&format!("old{i}"), &format!("old{i}.pdf"), &sha, None, false)));
    let rec = json!({ "unpackRun": 2, "unpackOutcome": "partial", "unpackParts": 1 });
    let (caller, system) = reconciling(parts.clone(), rec.clone());
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!((out["partsDeleted"].clone(), out["partsKept"].clone()), (json!(3), json!(1)));
    let deleted: Vec<Value> = system
        .ops()
        .into_iter()
        .filter(|o| o["op"] == "delete")
        .map(|o| o["id"].clone())
        .collect();
    assert_eq!(deleted, vec![json!("old0"), json!("old1"), json!("old2")]);
    assert_eq!(caller.ops()[0]["types"][UR]["unpackOutcome"], "ok");
    // skipped (stopped at the limit): nothing deleted, the earlier parts not reached stay
    let (caller, system) = reconciling(parts.clone(), rec.clone());
    finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "skipped",
                 "note": "archive.limit; not taken: big.bin" }),
        NOW,
    )
    .unwrap();
    assert!(system.ops().iter().all(|o| o["op"] != "delete"), "{:?}", system.ops());
    assert_eq!(caller.ops()[0]["types"][UR]["unpackOutcome"], "skipped");
    // skipped for another reason (the new content cannot be read): the earlier parts go
    let (caller, system) = reconciling(parts.clone(), rec.clone());
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "skipped", "note": "archive.encrypted" }),
        NOW,
    )
    .unwrap();
    assert_eq!(out["partsDeleted"], 3, "{out}");
    // failed: nothing deleted
    let (caller, system) = reconciling(parts, json!({ "unpackRun": 2, "unpackOutcome": "partial", "unpackParts": 0 }));
    finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "failed" }),
        NOW,
    )
    .unwrap();
    assert!(system.ops().iter().all(|o| o["op"] != "delete"));
    // more than one call deletes: the answer asks for the same call again, the record waits
    let many: Vec<Value> = (0..60)
        .map(|i| stored_part(&format!("m{i:02}"), &format!("m{i:02}.pdf"), &sha, Some(1), false))
        .collect();
    let (caller, system) = reconciling(many, rec);
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!((out["partsDeleted"].clone(), out["partsMore"].clone()), (json!(50), json!(true)));
    assert!(caller.ops().is_empty(), "the record waits for the last call");
}

/// The unpacker names the content it unpacked: without `contentHash` the call is refused, and a
/// hash other than the archive's current content, or than the content its record's work is on,
/// is `dms.content_changed`; nothing is written. (Else parts of the earlier content would be kept
/// as this run's, or the parts of the new one deleted as leftovers.)
#[test]
fn the_unpacker_names_the_content_it_unpacked() {
    for call in ["add", "finish"] {
        let go = |rec: Value, hash: Option<&str>| {
            let (caller, system) = hosts(archive("application/zip", None, &[], Some(rec)));
            let mut p = if call == "add" {
                params(vec![part("a.pdf", 1)])
            } else {
                json!({ "id": ID, "outcome": "failed" })
            };
            match hash {
                Some(h) => p["contentHash"] = json!(h),
                None => {
                    p.as_object_mut().unwrap().remove("contentHash");
                }
            }
            let r = if call == "add" {
                add_parts(&caller, &system, &p, NOW)
            } else {
                finish_unpack(&caller, &system, &p, NOW)
            };
            assert!(caller.ops().is_empty() && system.ops().is_empty(), "{call}: {r:?}");
            r.unwrap_err()
        };
        let e = go(json!({}), None);
        assert!(e.contains("\"dms.bad_params\"") && e.contains("contentHash"), "{call}: {e}");
        let e = go(json!({}), Some("sha256:old"));
        assert!(e.contains("\"dms.content_changed\""), "{call}: {e}");
        // a record on other content than the archive's (new content it has not caught up with)
        // is no refusal: the call names the current content, and the record catches up
        // (`stale.rs`)
    }
}

/// Replacing a part that is an archive with more than 50 parts inside takes several calls: each
/// deletes 50 as the carrier and answers `partsMore`, writing nothing else; then the call goes
/// through.
#[test]
fn replacing_a_big_inner_archive_takes_several_calls() {
    let same = "1".repeat(64);
    let other = "2".repeat(64);
    let kids: Vec<String> = (0..60).map(|i| format!("c{i:02}")).collect();
    let mut big = stored_part("big", "big.zip", &same, Some(1), false);
    big["references"]["parts"] = json!(kids);
    let mut all = vec![big];
    for k in &kids {
        let mut c = stored_part(k, &format!("{k}.pdf"), &same, None, false);
        c["references"]["container"] = json!(["big"]);
        c["parts"][0]["attributes"]["archiveId"] = json!("big");
        all.push(c);
    }
    let (caller, system) = reconciling(all, json!({ "unpackRun": 2 }));
    let out = add_parts(&caller, &system, &params(vec![with_sha(part("big.zip", 1), &other)]), NOW).unwrap();
    assert_eq!(
        (out["partsDeleted"].clone(), out["partsMore"].clone()),
        (json!(50), json!(true)),
        "{out}"
    );
    assert!(caller.ops().is_empty(), "the record waits");
    assert!(system.ops().iter().all(|o| o["op"] == "delete"));
}

/// A part without a ticket: a query whether the part is there already.
fn query(path: &str, size: i64, sha: &str) -> Value {
    json!({ "mediaType": "application/pdf", "path": path, "size": size, "sha256": sha })
}

/// Only queries: nothing is created or deleted; a part of an earlier run with the same path and
/// bytes is `kept` (confirmed for this run, counted), every other path `needsUpload`; the record
/// says `partial` as with any group, and counts the confirmed part.
#[test]
fn a_call_of_queries_only_creates_and_deletes_nothing() {
    let same = "1".repeat(64);
    let other = "2".repeat(64);
    let (caller, system) = reconciling(
        vec![
            stored_part("k1", "keep.pdf", &same, Some(1), false),
            stored_part("c1", "change.pdf", &same, Some(1), false),
        ],
        json!({ "unpackRun": 2 }),
    );
    let out = add_parts(
        &caller,
        &system,
        &params(vec![
            query("keep.pdf", 7, &same),
            query("change.pdf", 2, &other),
            query("new.pdf", 3, &other),
        ]),
        NOW,
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "parts": [
            { "path": "keep.pdf", "id": "k1", "kept": true },
            { "path": "change.pdf", "needsUpload": true },
            { "path": "new.pdf", "needsUpload": true },
        ] })
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": "k1", "types": { "dms:Document": { "archiveRun": 2 } } })],
        "only the confirmation"
    );
    let first = &caller.ops()[0]["types"][UR];
    assert_eq!(
        (
            first["unpackOutcome"].clone(),
            first["unpackParts"].clone(),
            first["unpackBytes"].clone()
        ),
        (json!("partial"), json!(1), json!(7))
    );
    // a query of a path this run stored already with the same bytes: kept, not counted again
    let (caller, system) = reconciling(
        vec![stored_part("n1", "n.pdf", &same, Some(2), false)],
        json!({ "unpackRun": 2, "unpackParts": 1 }),
    );
    let out = add_parts(&caller, &system, &params(vec![query("n.pdf", 1, &same)]), NOW).unwrap();
    assert_eq!(out["parts"][0], json!({ "path": "n.pdf", "id": "n1", "kept": true }));
    assert!(system.ops().is_empty() && caller.ops()[0]["types"][UR]["unpackParts"] == 1);
    // ... with other bytes: it is there already, as for an upload
    let (caller, system) = reconciling(vec![stored_part("n1", "n.pdf", &same, Some(2), false)], json!({ "unpackRun": 2 }));
    let e = add_parts(&caller, &system, &params(vec![query("n.pdf", 1, &other)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\""), "{e}");
    // a frozen part of an earlier run with the same bytes stays anyway: kept, nothing written
    let (caller, system) = reconciling(vec![stored_part("f0", "f0.pdf", &same, Some(1), true)], json!({ "unpackRun": 2 }));
    let out = add_parts(&caller, &system, &params(vec![query("f0.pdf", 1, &same)]), NOW).unwrap();
    assert_eq!(out["parts"][0]["kept"], true);
    assert!(system.ops().is_empty());
    // a query needs the hash; at most 50 entries, queries and uploads together
    let (caller, system) = reconciling(vec![], json!({ "unpackRun": 2 }));
    let e = add_parts(
        &caller,
        &system,
        &params(vec![json!({ "mediaType": "application/pdf", "path": "x.pdf", "size": 1 })]),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.bad_params\"") && e.contains("parts.sha256"), "{e}");
    let many: Vec<Value> = (0..51)
        .map(|i| {
            if i % 2 == 0 {
                query(&format!("q{i}.pdf"), 1, &same)
            } else {
                part(&format!("t{i}.pdf"), 1)
            }
        })
        .collect();
    let e = add_parts(&caller, &system, &params(many), NOW).unwrap_err();
    assert!(e.contains("\"dms.bad_params\""), "{e}");
}

/// One call may mix queries and uploads: the uploads are stored, the queries answered.
#[test]
fn a_mixed_call_stores_the_uploads_and_answers_the_queries() {
    let same = "1".repeat(64);
    let (caller, system) = reconciling(
        vec![stored_part("k1", "keep.pdf", &same, Some(1), false)],
        json!({ "unpackRun": 2 }),
    );
    let out = add_parts(
        &caller,
        &system,
        &params(vec![query("keep.pdf", 4, &same), part("up.pdf", 6), query("miss.pdf", 1, &same)]),
        NOW,
    )
    .unwrap();
    assert_eq!(out["parts"][0], json!({ "path": "keep.pdf", "id": "k1", "kept": true }));
    assert_eq!(out["parts"][1]["path"], "up.pdf");
    assert!(out["parts"][1]["id"].is_string());
    assert_eq!(out["parts"][2], json!({ "path": "miss.pdf", "needsUpload": true }));
    let created: Vec<Value> = system.ops().into_iter().filter(|o| o["op"] == "create").collect();
    assert_eq!(created.len(), 1, "only the upload");
    assert_eq!(created[0]["types"]["dms:Document"]["archivePath"], "up.pdf");
    assert_eq!(caller.ops()[0]["types"][UR]["unpackParts"], 2);
}

/// A part a query confirmed stays when the attempt closes; a part of the earlier run nobody
/// confirmed goes as a leftover.
#[test]
fn a_part_confirmed_by_a_query_stays_at_finish_unpack() {
    use crate::Host;
    let same = "1".repeat(64);
    let (mut caller, mut system) = reconciling(
        vec![
            stored_part("k1", "keep.pdf", &same, Some(1), false),
            stored_part("l1", "left.pdf", &same, Some(1), false),
        ],
        json!({ "unpackRun": 2 }),
    );
    system.share_live(&mut caller);
    add_parts(&caller, &system, &params(vec![query("keep.pdf", 1, &same)]), NOW).unwrap();
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!(out["partsDeleted"], 1, "{out}");
    assert!(system.ops().contains(&json!({ "op": "delete", "id": "l1" })));
    assert!(!system.ops().contains(&json!({ "op": "delete", "id": "k1" })));
    assert!(system.get("k1").is_ok());
}

/// A confirmation counts only for the run it was made in: a part confirmed in an earlier run
/// (`archiveRun` 2) and not again in this one (run 3) is a leftover.
#[test]
fn a_confirmation_of_an_older_run_does_not_count() {
    let same = "1".repeat(64);
    let (caller, system) = reconciling(
        vec![stored_part("k1", "keep.pdf", &same, Some(2), false)],
        json!({ "unpackRun": 3 }),
    );
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!(out["partsDeleted"], 1, "{out}");
    assert!(system.ops().contains(&json!({ "op": "delete", "id": "k1" })));
}

/// New content after a part was confirmed: the record is stale (`inputSha256` of the earlier
/// content, the archive marked). The unpacker still on the earlier content gets
/// `dms.content_changed`; the next call with the current content resets the record and counts the
/// run up, so the confirmation of the earlier run no longer counts: unconfirmed again, the part is
/// a leftover at the end.
#[test]
fn new_content_invalidates_the_confirmations() {
    use crate::Host;
    let same = "1".repeat(64);
    let rec = json!({ "unpackRun": 2, "unpackOutcome": "partial", "unpackParts": 1, "unpackBytes": 1, "inputSha256": "old" });
    let (caller, system) = reconciling(vec![stored_part("k1", "keep.pdf", &same, Some(2), false)], rec.clone());
    let e = add_parts(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:old", "parts": [query("keep.pdf", 1, &same)] }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.content_changed\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());

    let (mut caller, mut system) = reconciling(vec![stored_part("k1", "keep.pdf", &same, Some(2), false)], rec);
    let mut doc = system.views[ID].clone();
    doc["parts"][0]["attributes"]["contentPending"] = json!("application/zip");
    system.views.insert(ID.into(), doc);
    system.share_live(&mut caller);
    let out = finish_unpack(
        &caller,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok" }),
        NOW,
    )
    .unwrap();
    assert_eq!(out["partsDeleted"], 1, "{out}");
    let first = &caller.ops()[0]["types"][UR];
    assert_eq!(
        (
            first["unpackRun"].clone(),
            first["inputSha256"].clone(),
            first["unpackOutcome"].clone()
        ),
        (json!(3), json!("abc"), json!("ok"))
    );
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": null } } }))
    );
    assert!(system.get("k1").is_err(), "deleted");
}

/// An unpacker that crashed on the earlier content never reports: once its lock expires, the
/// record (still `partial`, of the earlier content) is offered by the archive's mark, and the next
/// unpacker's first call with the new content resets it (the parts of the earlier run are
/// reconciled as after any new content).
#[test]
fn a_crashed_unpacking_is_picked_up_again_with_the_new_content() {
    use crate::Host;
    let same = "1".repeat(64);
    let rec = json!({ "unpackRun": 1, "unpackOutcome": "partial", "unpackParts": 1, "unpackBytes": 1, "inputSha256": "old" });
    let mut attrs = record(REC, ID, Some(7), rec.clone())["parts"][0]["attributes"].clone();
    assert!(!super::filters::unpack_in(&attrs), "partial: out of the list");
    attrs["document.contentPending"] = json!("application/zip");
    assert!(super::filters::unpack_in(&attrs), "by the mark");

    let (mut caller, mut system) = reconciling(vec![stored_part("p1", "a.pdf", &same, Some(1), false)], rec);
    let mut doc = system.views[ID].clone();
    doc["parts"][0]["attributes"]["contentPending"] = json!("application/zip");
    system.views.insert(ID.into(), doc);
    system.share_live(&mut caller);
    let out = add_parts(&caller, &system, &params(vec![with_sha(part("a.pdf", 1), &same)]), NOW).unwrap();
    assert_eq!(out["parts"][0]["kept"], true, "{out}");
    let first = &caller.ops()[0]["types"][UR];
    assert_eq!(
        (
            first["unpackRun"].clone(),
            first["unpackParts"].clone(),
            first["inputSha256"].clone()
        ),
        (json!(2), json!(1), json!("abc"))
    );
    let rv = system.get(REC).unwrap();
    assert!(!crate::records::is_stale(&rv, UR, &system.get(ID).unwrap()));
    assert!(!super::filters::unpack_in(&rv["parts"][0]["attributes"]), "partial again, taken");
}

/// A stale record of an archive inside one that is not finished catches up as `waiting`, as a new
/// one would (`waiting` is not lost with the reset): the reset is written alone, and the call is
/// answered `done: "archive_waiting"`; the archive comes back when the outer one is finished.
#[test]
fn a_stale_archive_inside_an_unfinished_one_catches_up_as_waiting() {
    let mut view = archive(
        "application/zip",
        Some(TOP),
        &[],
        Some(json!({ "inputSha256": "old", "unpackOutcome": "failed", "unpackTries": 1 })),
    );
    view["parts"][0]["attributes"]["contentPending"] = json!("application/zip");
    let (mut caller, system) = hosts(view);
    let mut system = container(system, TOP, None, Some((TOP_REC, Some(9), json!({}))));
    system.share_live(&mut caller);
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "archive_waiting" }));
    let first = &caller.ops()[0]["types"][UR];
    assert_eq!(
        (
            first["unpackState"].clone(),
            first["inputSha256"].clone(),
            first["unpackOutcome"].clone()
        ),
        (json!("waiting"), json!("abc"), Value::Null)
    );
    assert!(caller.ops().iter().all(|o| o["op"] != "create"), "{:?}", caller.ops());
}

/// A confirmed part counts with its stored size, not with the query's `size`, which is checked but
/// not compared.
#[test]
fn a_confirmed_part_counts_with_its_stored_size() {
    let same = "1".repeat(64);
    let mut stored = stored_part("k1", "keep.pdf", &same, Some(1), false);
    stored["content"]["size"] = json!(700);
    let (caller, system) = reconciling(vec![stored], json!({ "unpackRun": 2 }));
    let out = add_parts(&caller, &system, &params(vec![query("keep.pdf", 4, &same), part("up.pdf", 6)]), NOW).unwrap();
    assert_eq!(out["parts"][0]["kept"], true, "{out}");
    let first = &caller.ops()[0]["types"][UR];
    assert_eq!(
        (first["unpackParts"].clone(), first["unpackBytes"].clone()),
        (json!(2), json!(706)),
        "{first}"
    );
}

/// A call of queries that changes nothing (the part confirmed already, or only `needsUpload`
/// answers) on an open attempt writes nothing: the record keeps its version. The first query of
/// an attempt opens it (`partial`), as an upload does.
#[test]
fn a_repeated_query_writes_nothing() {
    let same = "1".repeat(64);
    let (caller, system) = reconciling(
        vec![stored_part("k1", "keep.pdf", &same, Some(2), false)],
        json!({ "unpackRun": 2, "unpackOutcome": "partial", "unpackParts": 1, "unpackBytes": 1 }),
    );
    let out = add_parts(
        &caller,
        &system,
        &params(vec![query("keep.pdf", 1, &same), query("miss.pdf", 1, &same)]),
        NOW,
    )
    .unwrap();
    assert_eq!(out["parts"][0]["kept"], true, "{out}");
    assert_eq!(out["parts"][1]["needsUpload"], true, "{out}");
    assert!(caller.ops().is_empty(), "{:?}", caller.ops());
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    // no attempt yet: the first query opens it
    let (caller, system) = reconciling(vec![], json!({ "unpackRun": 1 }));
    add_parts(&caller, &system, &params(vec![query("miss.pdf", 1, &same)]), NOW).unwrap();
    assert_eq!(caller.ops()[0]["types"][UR]["unpackOutcome"], "partial");
}

/// A record whose end `document` was ended while its document is there gets the link back in the
/// sweep, marked or not (the work lists read the mark only through that end), unless the document
/// has another record of the kind. A kernel that refuses the query for an empty end is served by
/// looking at every record (`fullScan`), which relinks as well.
#[test]
fn sweep_links_back_a_record_without_its_document() {
    use crate::sweep_records;
    let setup = |other: bool| {
        let mut view = archive("application/zip", None, &[], None);
        view.as_object_mut().unwrap().remove("_record");
        let mut system = Fake::new(view);
        let mut recs = vec![
            json!({ "id": REC, "types": [{ "type": UR }], "parts": [{ "type": UR, "attributes": { "documentId": ID, "inputSha256": "abc", "unpackOutcome": "ok" } }], "references": {} }),
        ];
        if other {
            recs.push(record("urec-2", ID, Some(1), json!({})));
        }
        for r in recs {
            system.views.insert(r["id"].as_str().unwrap().into(), r.clone());
            system.query_items.push(r);
        }
        system.rooms = json!({ "dms": "r-dms" });
        system
    };
    let mut clerk = Fake::new(json!({ "id": ID }));
    clerk.may_on = vec![("r-dms".into(), "create@dms:Binder".into())];
    clerk.room_ids = ["r-a", "r-dms"].map(String::from).to_vec();
    clerk.rooms = json!({ "dms": "r-dms" });
    let link = json!({ "op": "link", "reference": "dms:UnpackRecord.document", "from": REC, "to": ID });
    let system = setup(false);
    let out = sweep_records(&clerk, &system, &json!({ "after": "unpack:" })).unwrap();
    assert_eq!(out["relinked"], 1, "{out}");
    assert_eq!(system.ops(), vec![link.clone()]);
    // another record of the kind is linked: left
    let system = setup(true);
    let out = sweep_records(&clerk, &system, &json!({ "after": "unpack:" })).unwrap();
    assert!(out.get("relinked").is_none(), "{out}");
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    // the query for an empty end refused: every record looked at, and relinked all the same
    let mut system = setup(false);
    system.refuse_where = Some(("document.empty()".into(), crate::error("query.path_not_allowed", "no", json!({}))));
    let out = sweep_records(&clerk, &system, &json!({ "after": "unpack:" })).unwrap();
    assert_eq!((out["relinked"].clone(), out["fullScan"].clone()), (json!(1), json!(true)), "{out}");
    assert_eq!(system.ops(), vec![link]);
}
