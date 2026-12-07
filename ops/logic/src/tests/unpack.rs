use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::unpack::{MAX_TREE_BYTES, MAX_TREE_PARTS, file_name, is_archive, is_archive_path};
use crate::{add_parts, finish_unpack, status_of};

const NOW: &str = "2026-12-02T23:00:00Z";
const TOP: &str = "00000000-0000-0000-0000-0000000000aa";

/// An archive as the carrier sees it: media type, its container (if a part), its parts, the
/// unpacking record.
fn archive(media: &str, container: Option<&str>, parts: &[&str], record: Option<Value>) -> Value {
    let mut types = vec![json!({ "type": "dms:Document" })];
    let mut parts_ = vec![json!({ "type": "dms:Document", "attributes": { "title": "a.zip", "contentHash": "sha256:ab'c" } })];
    if let Some(r) = record {
        types.push(json!({ "type": "dms:UnpackAttempt" }));
        parts_.push(json!({ "type": "dms:UnpackAttempt", "attributes": r }));
    }
    let mut refs = json!({});
    if let Some(c) = container {
        refs["container"] = json!([c]);
    }
    if !parts.is_empty() {
        refs["parts"] = json!(parts);
    }
    json!({
        "id": ID, "rooms": ["room-a"], "_version": 4, "types": types, "parts": parts_, "texts": [],
        "content": { "sha256": "abc", "mediaType": media }, "references": refs,
    })
}

fn hosts(view: Value) -> (Fake, Fake) {
    (
        Fake::new(json!({ "id": ID })),
        Fake::new(view).creating(json!({ "p0": "part-0", "p1": "part-1" })),
    )
}

fn part(path: &str, size: i64) -> Value {
    json!({ "ticket": format!("tk_{size}"), "mediaType": "Application/PDF", "path": path, "size": size })
}

fn params(parts: Vec<Value>) -> Value {
    json!({ "id": ID, "tool": "unzip", "toolVersion": "1", "parts": parts })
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
        vec![
            json!({ "ops": [ { "op": "attach", "id": ID, "type": "dms:UnpackAttempt", "values": {
            "unpackOutcome": "partial", "unpackParts": 2, "unpackBytes": 15, "unpackTriedAt": NOW, "unpackTool": "unzip",
            "unpackToolVersion": "1", "unpackTreeParts": 2, "unpackTreeBytes": 15, "unpackTries": 0 } } ],
            "expectVersions": { ID: 4 } })
        ]
    );
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "p0", "room": "room-a", "types": { "dms:Document": { "title": "b.pdf", "archivePath": "a/b.pdf", "archiveId": ID } } }),
            json!({ "op": "content", "id": "p0", "mediaType": "application/pdf", "filename": "b.pdf", "ticket": "tk_10" }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": "p0", "to": ID }),
            json!({ "op": "create", "ref": "p1", "room": "room-a", "types": { "dms:Document": { "title": "c.pdf", "archivePath": "c.pdf", "archiveId": ID } } }),
            json!({ "op": "content", "id": "p1", "mediaType": "application/pdf", "filename": "c.pdf", "ticket": "tk_5" }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": "p1", "to": ID }),
            json!({ "op": "update", "id": ID, "types": { "dms:Document": { "unpackState": "started" } } }),
        ]
    );
    assert!(system.queries.borrow().is_empty(), "an archive without parts needs no search");
}

#[test]
fn a_later_group_adds_to_the_counts_and_searches_the_paths_it_brings() {
    let record = json!({ "unpackOutcome": "partial", "unpackParts": 3, "unpackBytes": 100, "unpackTreeParts": 3,
                         "unpackTreeBytes": 100, "unpackTries": 1, "unpackTool": "unzip" });
    let (caller, mut system) = hosts(archive("application/zip", None, &["x1", "x2", "x3"], Some(record)));
    // a part with one of the paths, but of another archive with the same content
    system.query_items = vec![
        json!({ "id": "other", "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "it's\\x.pdf" } } ],
                                      "references": { "container": ["another-archive"] } }),
    ];
    let mut p = params(vec![part("it's\\x.pdf", 1)]);
    p["parts"][0]["path"] = json!("it's/x.pdf");
    add_parts(&caller, &system, &p, NOW).unwrap();
    let q = &system.queries.borrow()[0];
    assert_eq!(q["where"], format!("archiveId = '{ID}' and archivePath in ('it\\'s/x.pdf')"));
    assert_eq!(q["references"], true);
    let op = &caller.ops()[0];
    assert_eq!(op["op"], "update");
    assert_eq!(
        op["types"]["dms:UnpackAttempt"],
        json!({ "unpackOutcome": "partial", "unpackParts": 4, "unpackBytes": 101, "unpackTriedAt": NOW, "unpackTool": "unzip",
                "unpackToolVersion": "1", "unpackTreeParts": 4, "unpackTreeBytes": 101 })
    );
}

#[test]
fn paths_the_archive_has_refuse_the_call_before_anything_is_written() {
    let (caller, mut system) = hosts(archive("application/zip", None, &["x1"], Some(json!({ "unpackParts": 1 }))));
    system.query_items = vec![
        json!({ "id": "x1", "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "a.pdf" } } ],
                "references": { "container": [ID] } }),
        json!({ "id": "y", "parts": [ { "type": "dms:Document", "attributes": { "archivePath": "b.pdf" } } ],
                "references": { "container": ["elsewhere"] } }),
    ];
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1), part("b.pdf", 1)]), NOW).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "dms.duplicate_part");
    assert_eq!(v["status"], 409);
    assert_eq!(v["params"]["existing"], json!([ { "path": "a.pdf", "id": "x1" } ]));
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

#[test]
fn a_nested_archive_counts_its_tree_on_the_outermost_archive() {
    let top = json!({ "id": TOP, "_version": 9, "types": [ { "type": "dms:Document" }, { "type": "dms:UnpackAttempt" } ],
                      "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": "ok", "unpackTreeParts": 7, "unpackTreeBytes": 70 } } ],
                      "references": { "parts": [ID] } });
    let (caller, system) = hosts(archive("application/x-tar", Some(TOP), &[], None));
    let system = system.with(TOP, top);
    add_parts(&caller, &system, &params(vec![part("n.txt", 3)]), NOW).unwrap();
    let record = &caller.ops()[0]["values"];
    assert!(record.get("unpackTreeParts").is_none(), "the inner archive keeps no tree counts");
    let orders = system.orders.borrow();
    assert_eq!(orders[0]["expectVersions"], json!({ TOP: 9 }));
    let ops = orders[0]["ops"].as_array().unwrap();
    assert_eq!(
        ops.last().unwrap(),
        &json!({ "op": "update", "id": TOP, "types": { "dms:UnpackAttempt": { "unpackTreeParts": 8, "unpackTreeBytes": 73 } } })
    );
}

#[test]
fn the_tree_is_limited_in_parts_and_bytes() {
    for (tree_parts, tree_bytes, size) in [(MAX_TREE_PARTS - 1, 0, 1), (0, MAX_TREE_BYTES - 10, 11)] {
        let top = json!({ "id": TOP, "types": [ { "type": "dms:UnpackAttempt" } ],
                          "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": "skipped", "unpackTreeParts": tree_parts, "unpackTreeBytes": tree_bytes } } ],
                          "references": {} });
        let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
        let system = system.with(TOP, top);
        let e = add_parts(&caller, &system, &params(vec![part("a", size), part("b", 0)]), NOW).unwrap_err();
        assert!(e.contains("\"dms.too_many_parts\""), "{e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.too_many_parts"), 422);
}

#[test]
fn a_circle_of_containers_is_refused() {
    let top = json!({ "id": TOP, "types": [], "parts": [], "references": { "container": [ID] } });
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = system.with(TOP, top);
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
    for (view, expected) in [
        (archive("application/pdf", None, &[], None), "\"dms.not_an_archive\""),
        (
            {
                let mut v = archive("application/zip", None, &[], None);
                v["content"] = Value::Null;
                v
            },
            "\"dms.no_content\"",
        ),
    ] {
        let (caller, system) = hosts(view);
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        let e = finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "ok" }), NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.not_an_archive"), 422);
    assert_eq!(status_of("dms.duplicate_part"), 409);
}

#[test]
fn a_caller_that_cannot_read_the_archive_writes_nothing() {
    let caller = Fake::default();
    let system = Fake::new(archive("application/zip", None, &[], None));
    assert!(add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).is_err());
    assert!(finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "ok" }), NOW).is_err());
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

#[test]
fn finishing_writes_the_record_and_the_table_of_contents() {
    let record = json!({ "unpackOutcome": "partial", "unpackParts": 2, "unpackBytes": 9, "unpackTries": 1, "unpackNote": "old" });
    let (caller, system) = hosts(archive("application/zip", None, &["x1", "x2"], Some(record)));
    let p = json!({ "id": ID, "outcome": "ok", "tool": "unzip", "total": 2, "md": "| Path |\n|---|\n| [a](x1) |" });
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap(), json!({ "id": ID, "tries": 2 }));
    assert_eq!(
        *caller.orders.borrow(),
        vec![json!({ "ops": [ { "op": "update", "id": ID, "types": { "dms:UnpackAttempt": {
            "unpackOutcome": "ok", "unpackTries": 2, "unpackTriedAt": NOW, "unpackToolVersion": null, "unpackNote": null,
            "unpackTotal": 2, "unpackTool": "unzip" } } } ], "expectVersions": { ID: 4 } })]
    );
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": "| Path |\n|---|\n| [a](x1) |" }),
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": "| Path |\n|---|\n| [a](x1) |" }),
        ]
    );
}

#[test]
fn finishing_without_a_record_attaches_one_and_failures_carry_no_texts() {
    let (caller, system) = hosts(archive("application/gzip; x=1", None, &[], None));
    let long = "n".repeat(3000);
    let p = json!({ "id": ID, "outcome": "failed", "note": long });
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap()["tries"], 1);
    let op = &caller.ops()[0];
    assert_eq!(op["op"], "attach");
    assert_eq!(op["values"]["unpackParts"], 0);
    assert_eq!(op["values"]["unpackBytes"], 0);
    assert_eq!(op["values"]["unpackNote"].as_str().unwrap().len(), 2000);
    assert!(op["values"].get("unpackTotal").is_none());
    assert!(system.ops().is_empty());

    for (p, expected) in [
        (json!({ "id": ID, "outcome": "failed", "md": "x" }), "\"dms.unpack_payload\""),
        (json!({ "id": ID, "outcome": "empty", "md": "x" }), "\"dms.unpack_payload\""),
        (json!({ "id": ID, "outcome": "partial" }), "\"param\":\"outcome\""),
        (json!({ "id": ID, "outcome": "ok", "mdplain": "x" }), "\"param\":\"md\""),
        (json!({ "id": ID, "outcome": "ok", "total": -1 }), "\"param\":\"total\""),
        (
            json!({ "id": ID, "outcome": "ok", "md": "![](data:image/png;base64,AA)" }),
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
    let p = json!({ "id": ID, "outcome": "skipped", "note": "archive.limit", "md": "a", "mdplain": "b" });
    finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(system.ops()[1]["content"], "b");
}

#[test]
fn archive_paths_and_file_names() {
    assert!(is_archive(Some("Application/ZIP")) && is_archive(Some("application/x-compressed-tar; q=1")));
    assert!(!is_archive(Some("application/x-7z-compressed")) && !is_archive(Some("application/ms-tnef")) && !is_archive(None));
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
    let q = system.queries.borrow()[0]["where"].as_str().unwrap().to_string();
    assert_eq!(q, format!("archiveId = '{ID}' and archivePath in ('a.pdf')"));
    assert!(!q.contains("container."), "{q}");
}

#[test]
fn a_closed_attempt_takes_no_more_parts_and_no_second_end() {
    for outcome in ["ok", "empty", "skipped"] {
        let (caller, system) = hosts(archive("application/zip", None, &[], Some(json!({ "unpackOutcome": outcome }))));
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains("\"dms.unpack_closed\""), "{outcome}: {e}");
        let e = finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "failed" }), NOW).unwrap_err();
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

#[test]
fn an_inner_archive_waits_for_a_record_on_the_outermost() {
    let top = json!({ "id": TOP, "types": [ { "type": "dms:Document" } ], "parts": [], "references": {} });
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = system.with(TOP, top);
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
    let top = json!({ "id": TOP, "types": [ { "type": "dms:UnpackAttempt" } ],
                      "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": "partial" } } ], "references": {} });
    let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
    let system = system.with(TOP, top);
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.outermost_in_progress\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.outermost_in_progress"), 409);
}

/// An archive with parts leaves the work list for good; an archive inside waits for it.
#[test]
fn archives_inside_wait_and_are_released_when_the_outer_one_is_finished() {
    let mut view = archive("application/zip", None, &[], None);
    view["parts"][0]["attributes"]["unpackState"] = json!("started");
    let (caller, system) = hosts(view);
    let mut p = params(vec![part("inner.zip", 1)]);
    p["parts"][0]["mediaType"] = json!("application/zip");
    add_parts(&caller, &system, &p, NOW).unwrap();
    let ops = system.ops();
    assert_eq!(ops[0]["types"]["dms:Document"]["unpackState"], "waiting");
    assert!(!ops.iter().any(|o| o["op"] == "update"), "started already: not written again");

    let (caller, mut system) = hosts(archive(
        "application/zip",
        None,
        &["in1"],
        Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 })),
    ));
    system.query_items = vec![json!({ "id": "in1" })];
    finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "failed" }), NOW).unwrap();
    assert_eq!(
        system.queries.borrow()[0]["where"],
        format!("archiveId = '{ID}' and unpackState = 'waiting'")
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": "in1", "types": { "dms:Document": { "unpackState": null } } })]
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
    let e = finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "empty" }), NOW).unwrap_err();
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
        json!({ "op": "create", "ref": "p0", "room": "room-a", "types": { "dms:Document": { "title": "a.pdf", "archivePath": "a.pdf", "archiveId": ID } } })
    );
    assert!(
        !ops.to_vec()
            .iter()
            .any(|o| o.to_string().contains("room-of-my-choice") || o.to_string().contains("another-archive"))
    );
}

/// The caller's own order comes first: when the kernel refuses it, the carrier writes nothing.
#[test]
fn a_refused_caller_order_leaves_the_carrier_idle() {
    for finish in [false, true] {
        // with parts: addParts searches the paths before it writes, finishUnpack the waiting
        // archives only after the caller's order
        let rec = Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 }));
        let (mut caller, system) = hosts(archive("application/zip", None, &["x"], rec));
        caller.fail_orders = Some(r#"{"error_id":"rights.denied","description":"not allowed or not found"}"#.into());
        let e = if finish {
            finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "ok" }), NOW).unwrap_err()
        } else {
            add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err()
        };
        assert!(e.contains("rights.denied"), "{e}");
        assert!(system.orders.borrow().is_empty(), "finish={finish}");
        assert_eq!(system.queries.borrow().len(), usize::from(!finish), "finish={finish}");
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
    let mut view = archive("application/zip", Some(TOP), &[], None);
    view["parts"][0]["attributes"]["unpackState"] = json!("waiting");
    for finish in [false, true] {
        let (caller, system) = hosts(view.clone());
        let e = if finish {
            finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "failed" }), NOW).unwrap_err()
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
    const MID: &str = "00000000-0000-0000-0000-0000000000bb";
    let top = json!({ "id": TOP, "_version": 9, "types": [ { "type": "dms:UnpackAttempt" } ],
                      "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": "ok" } } ], "references": {} });
    for outcome in [None, Some("partial")] {
        let mut attrs = json!({});
        if let Some(o) = outcome {
            attrs["unpackOutcome"] = json!(o);
        }
        let mid = json!({ "id": MID, "types": [ { "type": "dms:UnpackAttempt" } ],
                          "parts": [ { "type": "dms:UnpackAttempt", "attributes": attrs } ], "references": { "container": [TOP] } });
        let (caller, system) = hosts(archive("application/zip", Some(MID), &[], None));
        let system = system.with(MID, mid).with(TOP, top.clone());
        let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
        assert!(e.contains("\"dms.container_in_progress\""), "{outcome:?} {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
    assert_eq!(status_of("dms.container_in_progress"), 409);
}

#[test]
fn a_view_without_a_version_is_not_written_unbound() {
    let mut view = archive("application/zip", None, &[], None);
    view.as_object_mut().unwrap().remove("_version");
    let (caller, system) = hosts(view);
    let e = add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.order_result\""), "{e}");
    assert!(caller.orders.borrow().is_empty() && system.orders.borrow().is_empty());
}

/// Exactly at the limits of the tree the call is taken; one more is refused (see above).
#[test]
fn the_tree_may_be_filled_exactly() {
    for (tree_parts, tree_bytes, size) in [(MAX_TREE_PARTS - 2, 0, 1), (0, MAX_TREE_BYTES - 10, 10)] {
        let top = json!({ "id": TOP, "_version": 3, "types": [ { "type": "dms:UnpackAttempt" } ],
                          "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": "skipped", "unpackTreeParts": tree_parts, "unpackTreeBytes": tree_bytes } } ],
                          "references": {} });
        let (caller, system) = hosts(archive("application/zip", Some(TOP), &[], None));
        let system = system.with(TOP, top);
        add_parts(&caller, &system, &params(vec![part("a", size), part("b", 0)]), NOW).unwrap();
        let ops = system.ops();
        assert_eq!(ops.last().unwrap()["id"], TOP);
        let last = &ops.last().unwrap()["types"]["dms:UnpackAttempt"];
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
    system.query_items = (0..600).map(other).chain([mine]).collect();
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.duplicate_part\"") && e.contains("z-mine"), "{e}");
    assert_eq!(system.queries.borrow().len(), 2);

    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], None));
    system.query_items = (0..20 * 500 + 1).map(other).collect();
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(e.contains("\"dms.too_many_duplicates\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.too_many_duplicates"), 422);
}

/// The release of waiting archives pages as well and refuses more than 20 pages.
#[test]
fn the_release_of_waiting_archives_pages_and_has_an_end() {
    let rec = Some(json!({ "unpackOutcome": "partial", "unpackParts": 1 }));
    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], rec.clone()));
    system.query_items = (0..501).map(|i| json!({ "id": format!("w{i:05}") })).collect();
    finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "ok" }), NOW).unwrap();
    assert_eq!(system.ops().len(), 501);
    assert_eq!(system.queries.borrow().len(), 2);

    let (caller, mut system) = hosts(archive("application/zip", None, &["x"], rec));
    system.query_items = (0..20 * 500 + 1).map(|i| json!({ "id": format!("w{i:05}") })).collect();
    let e = finish_unpack(&caller, &system, &json!({ "id": ID, "outcome": "ok" }), NOW).unwrap_err();
    assert!(e.contains("\"dms.too_many_parts\""), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// Finished archives between this one and the outermost let the call through.
#[test]
fn finished_archives_between_let_the_call_through() {
    const MID: &str = "00000000-0000-0000-0000-0000000000bb";
    let top = json!({ "id": TOP, "_version": 9, "types": [ { "type": "dms:UnpackAttempt" } ],
                      "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": "ok" } } ], "references": {} });
    for outcome in ["ok", "skipped", "failed"] {
        let mid = json!({ "id": MID, "types": [ { "type": "dms:UnpackAttempt" } ],
                          "parts": [ { "type": "dms:UnpackAttempt", "attributes": { "unpackOutcome": outcome } } ], "references": { "container": [TOP] } });
        let (caller, system) = hosts(archive("application/zip", Some(MID), &[], None));
        let system = system.with(MID, mid).with(TOP, top.clone());
        add_parts(&caller, &system, &params(vec![part("a", 1)]), NOW).unwrap();
        assert_eq!(system.orders.borrow()[0]["expectVersions"], json!({ TOP: 9 }), "{outcome}");
    }
}

/// An archive a clerk unlinked from its container waits no more.
#[test]
fn an_unlinked_waiting_archive_can_be_unpacked() {
    let mut view = archive("application/zip", None, &[], None);
    view["parts"][0]["attributes"]["unpackState"] = json!("waiting");
    let (caller, system) = hosts(view);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert!(system.ops().iter().any(|o| o["types"]["dms:Document"]["unpackState"] == "started"));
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
