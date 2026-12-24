//! The unpacking of archives since 0.7.0: `addParts`, `finishUnpack`, the work type
//! `dms:UnpackPending`, the log `dms:UnpackLog`, `archiveSha256` at the parts and the transaction
//! hook `checkArchives`.

use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID};
use crate::unpack::{file_name, is_archive, is_archive_path};
use crate::{UNPACK_FAILURE, UNPACK_LOG, UNPACK_PENDING, add_parts, check_archives, finish_unpack, status_of};

const NOW: &str = "2026-12-02T23:00:00Z";
const DOC: &str = "dms:Document";
const PART0: &str = "dms-part-00000000-0000-0000-0000-000000000001-0";
const PART1: &str = "dms-part-00000000-0000-0000-0000-000000000001-1";

/// An archive with content `abc` that carries `dms:UnpackPending` for it, with `parts`.
fn archive(media: &str, parts: &[&str]) -> Value {
    let mut refs = json!({});
    if !parts.is_empty() {
        refs["parts"] = json!(parts);
    }
    json!({
        "id": ID, "rooms": ["room-a"], "_version": 4,
        "types": [ { "type": DOC }, { "type": UNPACK_PENDING } ],
        "parts": [ { "type": DOC, "attributes": { "title": "a.zip" } },
                   { "type": UNPACK_PENDING, "attributes": { "sha256": "abc" } } ],
        "texts": [], "content": { "sha256": "abc", "mediaType": media }, "references": refs,
    })
}

/// Takes type `t` off a view.
fn without(mut v: Value, t: &str) -> Value {
    for key in ["types", "parts"] {
        v[key].as_array_mut().unwrap().retain(|x| x["type"] != t);
    }
    v
}

/// Puts type `t` with `attrs` on a view.
fn with_type(mut v: Value, t: &str, attrs: Value) -> Value {
    v = without(v, t);
    v["types"].as_array_mut().unwrap().push(json!({ "type": t }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": t, "attributes": attrs }));
    v
}

/// A stored part of the archive `ID`: its path, the hash of its content, the archive content it
/// belongs to.
fn stored(id: &str, path: &str, sha: &str, archive_sha: Option<&str>, frozen: bool) -> Value {
    let mut a = json!({ "archivePath": path, "archiveId": ID });
    if let Some(s) = archive_sha {
        a["archiveSha256"] = json!(s);
    }
    let mut v = json!({ "id": id, "types": [ { "type": DOC } ], "parts": [ { "type": DOC, "attributes": a } ],
                        "content": { "sha256": sha, "size": 10, "mediaType": "application/pdf" },
                        "references": { "container": [ID] } });
    if frozen {
        v["frozen"] = json!(true);
    }
    v
}

/// The unpacker (reads the archive, writes its work type, has `derive`) and the carrier.
fn hosts(view: Value, parts: Vec<Value>) -> (Fake, Fake) {
    let mut caller = Fake::new(json!({ "id": ID }));
    caller.may_on = vec![(ID.into(), format!("write@{UNPACK_PENDING}")), (ID.into(), "derive".into())];
    let mut system = Fake::new(view).creating(json!({ PART0: "part-0", PART1: "part-1" }));
    system.me = CARRIER_ACCOUNT.into();
    system.typed_queries = true;
    for p in parts {
        system.views.insert(p["id"].as_str().unwrap().into(), p.clone());
        system.query_items.push(p);
    }
    (caller, system)
}

fn part(path: &str, size: i64) -> Value {
    json!({ "ticket": format!("tk_{size}"), "mediaType": "Application/PDF", "path": path, "size": size })
}

fn query(path: &str, sha: &str) -> Value {
    json!({ "mediaType": "application/pdf", "path": path, "size": 10, "sha256": sha })
}

fn params(parts: Vec<Value>) -> Value {
    json!({ "id": ID, "contentHash": "sha256:abc", "tool": "unzip", "toolVersion": "1", "parts": parts })
}

fn finish(outcome: &str) -> Value {
    json!({ "id": ID, "contentHash": "sha256:abc", "outcome": outcome, "tool": "unzip", "toolVersion": "1" })
}

fn hex(c: char) -> String {
    c.to_string().repeat(64)
}

fn err_id(e: &str) -> String {
    crate::error_id(e).unwrap_or_default()
}

#[test]
fn parts_are_created_as_the_carrier_with_the_hash_of_the_archive() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let out = add_parts(&caller, &system, &params(vec![part("a/b.pdf", 10), part("c.pdf", 5)]), NOW).unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "a/b.pdf", "id": "part-0" }, { "path": "c.pdf", "id": "part-1" } ] })
    );
    assert!(caller.orders.borrow().is_empty(), "the caller writes nothing");
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": PART0, "room": "room-a", "types": { DOC: { "title": "b.pdf", "archivePath": "a/b.pdf", "archiveId": ID, "archiveSha256": "abc" } } }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": PART0, "to": ID }),
            json!({ "op": "content", "id": PART0, "mediaType": "application/pdf", "filename": "b.pdf", "ticket": "tk_10" }),
            json!({ "op": "create", "ref": PART1, "room": "room-a", "types": { DOC: { "title": "c.pdf", "archivePath": "c.pdf", "archiveId": ID, "archiveSha256": "abc" } } }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": PART1, "to": ID }),
            json!({ "op": "content", "id": PART1, "mediaType": "application/pdf", "filename": "c.pdf", "ticket": "tk_5" }),
        ]
    );
    assert!(system.queries.borrow().is_empty(), "an archive without parts needs no search");
}

#[test]
fn the_content_unpacked_must_be_the_archives_and_its_works() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = params(vec![part("a.pdf", 1)]);
    p.as_object_mut().unwrap().remove("contentHash");
    let e = add_parts(&caller, &system, &p, NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.bad_params", "{e}");
    p["contentHash"] = json!("sha256:other");
    assert_eq!(err_id(&add_parts(&caller, &system, &p, NOW).unwrap_err()), "dms.content_changed");
    // the work names other content than the archive has
    let view = with_type(archive("application/zip", &[]), UNPACK_PENDING, json!({ "sha256": "old" }));
    let (caller, system) = hosts(view, vec![]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.content_changed");
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.content_changed");
    assert!(system.ops().is_empty());
}

#[test]
fn an_archive_not_up_for_unpacking_is_refused() {
    // no work type: unpacked already, or not up
    let (caller, system) = hosts(without(archive("application/zip", &[]), UNPACK_PENDING), vec![]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.unpack_closed");
    assert_eq!(status_of("dms.unpack_closed"), 409);
    // the kernel's failure stands
    let (caller, system) = hosts(with_type(archive("application/zip", &[]), UNPACK_FAILURE, json!({})), vec![]);
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.failure_open");
    assert!(e.contains("/v1/failures/"), "{e}");
    assert_eq!(status_of("dms.failure_open"), 409);
    // no archive
    let (caller, system) = hosts(archive("application/pdf", &[]), vec![]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.not_an_archive");
    assert!(system.ops().is_empty());
}

#[test]
fn a_gone_archive_or_one_without_content_is_done() {
    let (caller, mut system) = hosts(archive("application/zip", &[]), vec![]);
    system.views.clear();
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "document_gone" }));
    let mut view = archive("application/zip", &[]);
    view.as_object_mut().unwrap().remove("content");
    let (caller, system) = hosts(view, vec![]);
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "no_content" }));
    assert_eq!(system.ops(), vec![json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING })]);
}

#[test]
fn unpacking_needs_write_on_the_work_type_and_derive() {
    for keep in [0, 1] {
        let (mut caller, system) = hosts(archive("application/zip", &[]), vec![]);
        caller.may_on.remove(keep);
        let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
        assert_eq!(err_id(&e), "rights.denied", "{e}");
        assert!(system.ops().is_empty());
    }
}

#[test]
fn bad_parts_are_refused_before_anything_is_read() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    for bad in [
        json!([]),
        json!([part("/a.pdf", 1)]),
        json!([part("a.pdf", 1), part("a.pdf", 2)]),
        json!([{ "ticket": "tk", "mediaType": "application/pdf", "path": "a.pdf" }]),
        json!([{ "mediaType": "application/pdf", "path": "a.pdf", "size": 1 }]),
        json!([{ "upload": "u", "mediaType": "application/pdf", "path": "a.pdf", "size": 1 }]),
        json!([{ "ticket": "tk", "mediaType": "application/pdf", "path": "a.pdf", "size": 1, "sha256": "xyz" }]),
    ] {
        let mut p = params(vec![]);
        p["parts"] = bad.clone();
        let e = add_parts(&caller, &system, &p, NOW).unwrap_err();
        assert_eq!(err_id(&e), "dms.bad_params", "{bad}: {e}");
    }
    let many: Vec<Value> = (0..51).map(|i| part(&format!("p{i}.pdf"), i)).collect();
    assert_eq!(
        err_id(&add_parts(&caller, &system, &params(many), NOW).unwrap_err()),
        "dms.bad_params"
    );
    assert!(system.ops().is_empty());
}

#[test]
fn a_part_of_earlier_content_with_the_same_bytes_is_confirmed() {
    let parts = vec![
        stored("p-same", "a.pdf", &hex('a'), None, false),
        stored("p-other", "b.pdf", &hex('b'), Some("old"), false),
    ];
    let (caller, system) = hosts(archive("application/zip", &["p-same", "p-other"]), parts);
    let out = add_parts(
        &caller,
        &system,
        &params(vec![query("a.pdf", &hex('a')), query("b.pdf", &hex('c'))]),
        NOW,
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "a.pdf", "id": "p-same", "kept": true }, { "path": "b.pdf", "needsUpload": true } ] })
    );
    // only the confirmation: the part of other bytes waits for an upload or for finishUnpack
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": "p-same", "types": { DOC: { "archiveSha256": "abc", "archiveRun": null } } })]
    );
    let q = system.queries.borrow()[0].clone();
    assert_eq!(
        q["where"],
        json!(format!("archiveId = '{ID}' and archivePath in ('a.pdf', 'b.pdf')"))
    );
}

#[test]
fn an_upload_replaces_a_part_of_earlier_content_with_other_bytes() {
    let parts = vec![stored("p-old", "a.pdf", &hex('a'), Some("old"), false)];
    let (caller, system) = hosts(archive("application/zip", &["p-old"]), parts);
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 10)]), NOW).unwrap();
    assert_eq!(out, json!({ "parts": [ { "path": "a.pdf", "id": "part-0" } ], "replaced": 1 }));
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "delete", "id": "p-old" }));
    assert_eq!(ops[1]["op"], "create");
}

#[test]
fn a_part_of_the_current_content_is_there_already() {
    let parts = vec![stored("p-now", "a.pdf", &hex('a'), Some("abc"), false)];
    let (caller, system) = hosts(archive("application/zip", &["p-now"]), parts);
    // an upload, or a query of other bytes: a duplicate
    for p in [part("a.pdf", 10), query("a.pdf", &hex('b'))] {
        let e = add_parts(&caller, &system, &params(vec![p]), NOW).unwrap_err();
        assert_eq!(err_id(&e), "dms.duplicate_part", "{e}");
        assert!(e.contains("p-now"), "{e}");
    }
    // a query of the same bytes: kept, nothing written
    let out = add_parts(&caller, &system, &params(vec![query("a.pdf", &hex('a'))]), NOW).unwrap();
    assert_eq!(out, json!({ "parts": [ { "path": "a.pdf", "id": "p-now", "kept": true } ] }));
    assert!(system.ops().is_empty());
}

#[test]
fn finishing_writes_the_log_and_the_table_of_contents_and_ends_the_work() {
    let parts = vec![
        stored("p-now", "a.pdf", &hex('a'), Some("abc"), false),
        stored("p-old", "b.pdf", &hex('b'), Some("old"), false),
        stored("p-none", "c.pdf", &hex('c'), None, false),
        stored("p-frozen", "d.pdf", &hex('d'), None, true),
    ];
    let (caller, system) = hosts(archive("application/zip", &["p-now", "p-old", "p-none", "p-frozen"]), parts);
    let mut p = finish("ok");
    p["md"] = json!("# a.zip\n\n- a.pdf\n");
    p["total"] = json!(4);
    p["notes"] = json!([{ "code": "link.skipped", "path": "x/l" }]);
    p["note"] = json!("encoding: cp437");
    let out = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "parts": 1, "bytes": 10, "partsDeleted": 2, "partsKept": 1 }));
    assert!(caller.orders.borrow().is_empty());
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "delete", "id": "p-old" }),
            json!({ "op": "delete", "id": "p-none" }),
            json!({ "op": "attach", "id": ID, "type": UNPACK_LOG, "values": {
                "sha256": "abc", "tool": "unzip", "toolVersion": "1", "at": NOW, "partCount": 1, "byteCount": 10, "total": 4,
                "notes": [ { "code": "link.skipped", "path": "x/l" }, { "code": "legacy.note" } ] } }),
            json!({ "op": "text", "id": ID, "textType": crate::TEXT_MD, "content": "# a.zip\n\n- a.pdf\n" }),
            json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING }),
        ]
    );
}

/// The deprecated free-text `note` never becomes a code of its own: a known earlier reason at its
/// start is kept, anything else (such as an entry name of the archive) becomes `legacy.note`.
#[test]
fn the_free_text_note_gives_a_known_reason_or_legacy_note() {
    for (note, code) in [
        ("archive.limit: 3 GiB", "archive.limit"),
        ("archive.encrypted", "archive.encrypted"),
        ("docs/secret-plan.pdf: crc error", "legacy.note"),
        ("archive.damaged", "legacy.note"),
    ] {
        let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
        let mut p = finish("empty");
        p["note"] = json!(note);
        finish_unpack(&caller, &system, &p, NOW).unwrap();
        let log = system
            .ops()
            .into_iter()
            .find(|o| o["op"] == "attach" && o["type"] == UNPACK_LOG)
            .expect("a log");
        assert_eq!(log["values"]["notes"], json!([{ "code": code }]), "{note}: {log}");
        assert!(!log.to_string().contains("secret-plan"), "{log}");
    }
}

#[test]
fn the_free_text_note_adds_no_code_twice() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = finish("empty");
    p["notes"] = json!([{ "code": "archive.limit" }]);
    p["note"] = json!("archive.limit: 3 GiB");
    finish_unpack(&caller, &system, &p, NOW).unwrap();
    let log = system
        .ops()
        .into_iter()
        .find(|o| o["op"] == "attach" && o["type"] == UNPACK_LOG)
        .expect("a log");
    assert_eq!(log["values"]["notes"], json!([{ "code": "archive.limit" }]), "{log}");
}

#[test]
fn a_note_keeps_its_count_and_a_bad_count_is_refused() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = finish("empty");
    let mut notes: Vec<Value> = (0..99)
        .map(|i| json!({ "code": "link.skipped", "path": format!("l{i}") }))
        .collect();
    notes.push(json!({ "code": "link.skipped.more", "count": 17 }));
    p["notes"] = json!(notes);
    finish_unpack(&caller, &system, &p, NOW).unwrap();
    let ops = system.ops();
    let stored = ops[0]["values"]["notes"].as_array().unwrap();
    assert_eq!(stored.len(), 100);
    assert_eq!(stored[99], json!({ "code": "link.skipped.more", "count": 17 }));
    assert_eq!(stored[0], json!({ "code": "link.skipped", "path": "l0" }));

    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = finish("empty");
    p["notes"] = json!([{ "code": "part.kept_other_bytes", "path": "a.txt", "id": "p-1", "count": 0 }]);
    finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(
        system.ops()[0]["values"]["notes"],
        json!([{ "code": "part.kept_other_bytes", "path": "a.txt", "id": "p-1", "count": 0 }])
    );

    for bad in [json!(-1), json!(1.5), json!("3"), json!(true), json!([1])] {
        let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
        let mut p = finish("empty");
        p["notes"] = json!([{ "code": "link.skipped.more", "count": bad }]);
        let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
        assert_eq!(err_id(&e), "dms.bad_params", "{bad}: {e}");
        assert!(system.ops().is_empty());
    }
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = finish("empty");
    let notes: Vec<Value> = (0..101).map(|_| json!({ "code": "link.skipped", "count": 1 })).collect();
    p["notes"] = json!(notes);
    assert_eq!(err_id(&finish_unpack(&caller, &system, &p, NOW).unwrap_err()), "dms.bad_params");
}

#[test]
fn a_second_unpacking_replaces_the_log() {
    let view = with_type(
        archive("application/zip", &[]),
        UNPACK_LOG,
        json!({ "sha256": "old", "tool": "x", "at": NOW, "partCount": 3, "byteCount": 9 }),
    );
    let (caller, system) = hosts(view, vec![]);
    let mut p = finish("empty");
    p.as_object_mut().unwrap().remove("tool");
    let out = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "parts": 0, "bytes": 0 }));
    assert_eq!(
        system.ops()[0],
        json!({ "op": "update", "id": ID, "types": { UNPACK_LOG: {
            "sha256": "abc", "tool": "unknown", "toolVersion": "1", "at": NOW, "partCount": 0, "byteCount": 0, "total": null, "notes": null } } })
    );
}

#[test]
fn a_failed_attempt_goes_to_the_kernel_and_an_archive_with_parts_is_not_empty() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    for outcome in ["failed", "skipped"] {
        let e = finish_unpack(&caller, &system, &finish(outcome), NOW).unwrap_err();
        assert_eq!(err_id(&e), "dms.unpack_outcome", "{e}");
        assert!(e.contains("/fail"), "{e}");
    }
    assert_eq!(
        err_id(&finish_unpack(&caller, &system, &finish("partial"), NOW).unwrap_err()),
        "dms.bad_params"
    );
    let mut p = finish("empty");
    p["md"] = json!("# x");
    assert_eq!(err_id(&finish_unpack(&caller, &system, &p, NOW).unwrap_err()), "dms.unpack_payload");
    let mut p = finish("ok");
    p["mdplain"] = json!("x");
    assert_eq!(err_id(&finish_unpack(&caller, &system, &p, NOW).unwrap_err()), "dms.bad_params");
    let mut p = finish("ok");
    p["notes"] = json!([{ "code": "" }]);
    assert_eq!(err_id(&finish_unpack(&caller, &system, &p, NOW).unwrap_err()), "dms.bad_params");
    p["notes"] = json!([{ "code": "a", "other": 1 }]);
    assert_eq!(err_id(&finish_unpack(&caller, &system, &p, NOW).unwrap_err()), "dms.bad_params");

    let parts = vec![stored("p-now", "a.pdf", &hex('a'), Some("abc"), false)];
    let (caller, system) = hosts(archive("application/zip", &["p-now"]), parts);
    let e = finish_unpack(&caller, &system, &finish("empty"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.unpack_outcome");
    assert!(system.ops().is_empty());
}

#[test]
fn many_parts_of_earlier_content_go_in_batches() {
    let ids: Vec<String> = (0..60).map(|i| format!("p-{i:02}")).collect();
    let parts: Vec<Value> = ids
        .iter()
        .map(|i| stored(i, &format!("{i}.pdf"), &hex('a'), Some("old"), false))
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (caller, system) = hosts(archive("application/zip", &refs), parts);
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out["partsMore"], json!(true));
    assert_eq!(out["partsDeleted"], json!(50));
    let ops = system.ops();
    assert_eq!(ops.len(), 50);
    assert!(ops.iter().all(|o| o["op"] == "delete"), "nothing else is written in such a call");
}

#[test]
fn a_circle_of_containers_is_refused() {
    let mut view = archive("application/zip", &[]);
    view["references"]["container"] = json!(["outer"]);
    let (caller, system) = hosts(view, vec![]);
    let system = system.with(
        "outer",
        json!({ "id": "outer", "types": [ { "type": DOC } ], "parts": [], "references": { "container": [ID] } }),
    );
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.container_chain");
}

#[test]
fn archive_paths_and_file_names() {
    assert!(is_archive(Some("Application/ZIP")) && is_archive(Some("application/x-compressed-tar; q=1")));
    assert!(is_archive(Some("application/x-7z-compressed")) && crate::records::unpackable(Some("Application/X-7z-Compressed")));
    assert!(!is_archive(Some("application/ms-tnef")) && !is_archive(Some("application/x-rar-compressed")) && !is_archive(None));
    assert!(is_archive_path("a/b c/d.pdf") && is_archive_path("x (2).pdf") && is_archive_path("..a/b.."));
    for bad in ["", "/a", "a/", "a//b", "./a", "a/./b", "a/..", "a\\b", "a\u{0}b"] {
        assert!(!is_archive_path(bad), "{bad:?}");
    }
    assert_eq!(file_name("dir/Report: 2026?.pdf"), "Report_ 2026_.pdf");
    assert_eq!(file_name("dir/.hidden"), "hidden");
    assert_eq!(file_name("..."), "part");
    assert!(file_name(&"x".repeat(300)).len() <= 200);
}

// --- the transaction hook ---------------------------------------------------------------------

fn changed(ids: &[&str]) -> Value {
    json!({ "phase": "transaction", "type": DOC,
            "changed": ids.iter().map(|i| json!({ "id": i, "kinds": ["content"], "deleted": false })).collect::<Vec<_>>() })
}

#[test]
fn an_archive_carries_its_unpacking_at_the_end_of_an_order() {
    // with the work type, or the log of the current content: through
    for view in [
        archive("application/zip", &[]),
        with_type(
            without(archive("application/zip", &[]), UNPACK_PENDING),
            UNPACK_LOG,
            json!({ "sha256": "abc" }),
        ),
        with_type(without(archive("application/zip", &[]), UNPACK_PENDING), UNPACK_FAILURE, json!({})),
    ] {
        let (_, system) = hosts(view, vec![]);
        assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    }
    // neither, or the log of earlier content: refused
    for view in [
        without(archive("application/zip", &[]), UNPACK_PENDING),
        with_type(
            without(archive("application/zip", &[]), UNPACK_PENDING),
            UNPACK_LOG,
            json!({ "sha256": "old" }),
        ),
    ] {
        let (_, system) = hosts(view, vec![]);
        let e = check_archives(&system, &changed(&[ID])).unwrap_err();
        assert_eq!(err_id(&e), "dms.archive_without_work", "{e}");
    }
    assert_eq!(status_of("dms.archive_without_work"), 409);
}

#[test]
fn the_hook_passes_documents_it_does_not_judge() {
    let mut frozen = without(archive("application/zip", &[]), UNPACK_PENDING);
    frozen["frozen"] = json!(true);
    let no_archive = without(archive("application/pdf", &[]), UNPACK_PENDING);
    let mut no_content = without(archive("application/zip", &[]), UNPACK_PENDING);
    no_content.as_object_mut().unwrap().remove("content");
    for view in [frozen, no_archive, no_content] {
        let (_, system) = hosts(view, vec![]);
        assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 0 }));
    }
    // deleted, or not readable
    let (_, system) = hosts(without(archive("application/zip", &[]), UNPACK_PENDING), vec![]);
    let mut p = changed(&[ID]);
    p["changed"][0]["deleted"] = json!(true);
    assert_eq!(check_archives(&system, &p).unwrap(), json!({ "checked": 0 }));
    assert_eq!(check_archives(&system, &changed(&["gone"])).unwrap(), json!({ "checked": 0 }));
}

#[test]
fn an_archive_of_an_earlier_version_passes_until_the_upgrade() {
    let (_, mut system) = hosts(without(archive("application/zip", &[]), UNPACK_PENDING), vec![]);
    let rec = json!({ "id": "urec", "types": [ { "type": "dms:UnpackRecord" } ],
                      "parts": [ { "type": "dms:UnpackRecord", "attributes": { "documentId": ID } } ] });
    system.query_items.push(rec);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

#[test]
fn an_archive_without_work_keeps_no_part_of_earlier_content() {
    let log = |parts: &[&str]| {
        with_type(
            without(archive("application/zip", parts), UNPACK_PENDING),
            UNPACK_LOG,
            json!({ "sha256": "abc" }),
        )
    };
    let parts = vec![stored("p-old", "a.pdf", &hex('a'), Some("old"), false)];
    let (_, system) = hosts(log(&["p-old"]), parts);
    let e = check_archives(&system, &changed(&[ID])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_earlier_parts", "{e}");
    assert!(e.contains("p-old"), "{e}");
    // parts of the current content, frozen ones and those of versions before 0.7.0 are not judged
    let parts = vec![
        stored("p-now", "a.pdf", &hex('a'), Some("abc"), false),
        stored("p-frozen", "b.pdf", &hex('b'), Some("old"), true),
        stored("p-none", "c.pdf", &hex('c'), None, false),
    ];
    let (_, system) = hosts(log(&["p-now", "p-frozen", "p-none"]), parts);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    // with the work type the parts wait for the unpacking
    let parts = vec![stored("p-old", "a.pdf", &hex('a'), Some("old"), false)];
    let (_, system) = hosts(archive("application/zip", &["p-old"]), parts);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

// --- new content ------------------------------------------------------------------------------

#[test]
fn new_content_of_an_archive_attaches_the_work() {
    // a new archive
    let view = without(archive("application/zip", &[]), UNPACK_PENDING);
    let (_, system) = hosts(view, vec![]);
    let out = crate::content::on_content(&system, &json!({ "id": ID })).unwrap();
    assert_eq!(out["records"], json!(["unpack"]), "{out}");
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "attach", "id": ID, "type": UNPACK_PENDING, "values": { "sha256": "abc" } }))
    );
    // the same bytes again, unpacked already: nothing
    let view = with_type(
        without(archive("application/zip", &[]), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc" }),
    );
    let (_, system) = hosts(view, vec![]);
    crate::content::on_content(&system, &json!({ "id": ID })).unwrap();
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
    // new bytes while the work is open: the work moves to them
    let view = with_type(archive("application/zip", &[]), UNPACK_PENDING, json!({ "sha256": "old" }));
    let (_, system) = hosts(view, vec![]);
    crate::content::on_content(&system, &json!({ "id": ID })).unwrap();
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "update", "id": ID, "types": { UNPACK_PENDING: { "sha256": "abc" } } }))
    );
}

#[test]
fn new_content_that_is_no_archive_ends_the_work() {
    let (_, system) = hosts(archive("application/pdf", &[]), vec![]);
    crate::content::on_content(&system, &json!({ "id": ID })).unwrap();
    assert!(
        system.ops().contains(&json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING })),
        "{:?}",
        system.ops()
    );
    // not while the kernel's failure stands, which requires it
    let (_, system) = hosts(with_type(archive("application/pdf", &[]), UNPACK_FAILURE, json!({})), vec![]);
    crate::content::on_content(&system, &json!({ "id": ID })).unwrap();
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
}

#[test]
fn a_frozen_archive_gets_no_work() {
    let mut view = without(archive("application/zip", &[]), UNPACK_PENDING);
    view["frozen"] = json!(true);
    let (_, system) = hosts(view, vec![]);
    crate::content::on_content(&system, &json!({ "id": ID })).unwrap();
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
}

// --- retry and dismiss ------------------------------------------------------------------------

fn clerk() -> Fake {
    let mut caller = Fake::new(json!({ "id": ID }));
    caller.may_on = vec![("room-a".into(), format!("create@{}", crate::BINDER))];
    caller.room_ids = vec!["room-a".into()];
    caller
}

#[test]
fn retry_attaches_the_work_again_and_ends_the_log() {
    let mut view = with_type(
        without(archive("application/zip", &["p-now"]), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc" }),
    );
    view["texts"] = json!([crate::TEXT_MD, crate::TEXT_MDPLAIN]);
    let parts = vec![stored("p-now", "a.pdf", &hex('a'), Some("abc"), false)];
    let (_, system) = hosts(view, parts);
    let out = crate::retry::retry(&clerk(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "kept": 0 }));
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "delete", "id": "p-now" }));
    assert!(
        ops.contains(&json!({ "op": "attach", "id": ID, "type": UNPACK_PENDING, "values": { "sha256": "abc" } })),
        "{ops:?}"
    );
    assert!(ops.contains(&json!({ "op": "detach", "id": ID, "type": UNPACK_LOG })), "{ops:?}");
    assert!(ops.iter().any(|o| o["op"] == "text" && o["textType"] == crate::TEXT_MD), "{ops:?}");
}

#[test]
fn retry_leaves_a_failure_and_a_frozen_archive_alone() {
    let (_, system) = hosts(with_type(archive("application/zip", &[]), UNPACK_FAILURE, json!({})), vec![]);
    let e = crate::retry::retry(&clerk(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert_eq!(err_id(&e), "dms.failure_open");
    let mut view = archive("application/zip", &[]);
    view["frozen"] = json!(true);
    let (_, system) = hosts(view, vec![]);
    let e = crate::retry::retry(&clerk(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_frozen");
    assert_eq!(status_of("dms.archive_frozen"), 409);
    assert!(system.ops().is_empty());
}

#[test]
fn an_unpacking_given_up_is_dismissed_in_the_kernels_failure_list() {
    for (view, route) in [
        (with_type(archive("application/zip", &[]), UNPACK_FAILURE, json!({})), true),
        (archive("application/zip", &[]), false),
    ] {
        let (_, system) = hosts(view, vec![]);
        let e = crate::retry::dismiss(&clerk(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
        assert_eq!(err_id(&e), "dms.not_given_up", "{e}");
        assert_eq!(e.contains("/discard"), route, "{e}");
        assert!(system.ops().is_empty());
    }
}

// --- restored: the chain, the path search, the query protocol, the guards ----------------------

/// A part of the archive `ID` with `sha` stored for content `archive_sha`, found by the search,
/// with the given size.
fn sized(id: &str, path: &str, sha: &str, archive_sha: &str, size: i64) -> Value {
    let mut v = stored(id, path, sha, Some(archive_sha), false);
    v["content"]["size"] = json!(size);
    v
}

/// The chain of archives follows `containerOf` as well: a loose part that is an archive runs into
/// a circle as a part does; without one the call goes through.
#[test]
fn the_chain_follows_loose_parts() {
    let mut view = archive("application/x-tar", &[]);
    view["references"]["containerOf"] = json!(["outer"]);
    let (caller, system) = hosts(view.clone(), vec![]);
    let system = system.with(
        "outer",
        json!({ "id": "outer", "types": [ { "type": DOC } ], "parts": [], "references": { "containerOf": [ID] } }),
    );
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.container_chain", "{e}");
    assert!(system.ops().is_empty());
    let (caller, system) = hosts(view, vec![]);
    let system = system.with(
        "outer",
        json!({ "id": "outer", "types": [ { "type": DOC } ], "parts": [], "references": {} }),
    );
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
}

/// The search for paths knows the loose parts the carrier made at the archive (from versions before
/// 0.7.0): a path among them refuses an upload; the same path at an object someone else linked by
/// `containerOf` is no part of the archive.
#[test]
fn paths_of_loose_parts_are_found() {
    let mut view = archive("application/zip", &[]);
    view["references"]["looseParts"] = json!(["x1"]);
    let mut loose = stored("x1", "a.pdf", &hex('a'), Some("abc"), false);
    loose["references"] = json!({ "containerOf": [ID] });
    loose["parts"][0]["attributes"]["looseOf"] = json!(ID);
    loose["created_by"] = json!(CARRIER_ACCOUNT);
    let (caller, system) = hosts(view.clone(), vec![loose.clone()]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.duplicate_part", "{e}");
    assert!(e.contains("x1"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    loose["created_by"] = json!("acct-user");
    let (caller, system) = hosts(view, vec![loose]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
}

/// The search for paths reads page after page and gives up loudly after 20 pages; it runs also when
/// the view cuts the end `parts` short.
#[test]
fn the_search_for_paths_pages_and_has_an_end() {
    let other = |i: usize| {
        let mut v = stored(&format!("o{i:05}"), "a.pdf", &hex('a'), Some("abc"), false);
        v["references"]["container"] = json!(["another-archive"]);
        v
    };
    let mine = stored("z-mine", "a.pdf", &hex('a'), Some("abc"), false);
    let (caller, system) = hosts(archive("application/zip", &["x"]), (0..600).map(other).chain([mine]).collect());
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert!(err_id(&e) == "dms.duplicate_part" && e.contains("z-mine"), "{e}");
    assert_eq!(system.queries.borrow().len(), 2, "two pages of 500");

    let (caller, system) = hosts(archive("application/zip", &["x"]), (0..20 * 500 + 1).map(other).collect());
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.too_many_duplicates", "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    assert_eq!(status_of("dms.too_many_duplicates"), 422);

    // no part listed, but the end cut short: the search runs, and names only own attributes
    let mut view = archive("application/zip", &[]);
    view["referencesTruncated"] = json!(["parts"]);
    let (caller, system) = hosts(view, vec![]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    let q = system.queries.borrow()[0]["where"].as_str().unwrap().to_string();
    assert_eq!(q, format!("archiveId = '{ID}' and archivePath in ('a.pdf')"));
}

/// Replacing a part that is an archive with more than 50 parts inside takes several calls: each
/// deletes 50 as the carrier and answers `partsMore`, writing nothing else.
#[test]
fn replacing_a_big_inner_archive_takes_several_calls() {
    let kids: Vec<String> = (0..60).map(|i| format!("c{i:02}")).collect();
    let mut big = stored("big", "big.zip", &hex('1'), Some("old"), false);
    big["references"]["parts"] = json!(kids);
    let mut all = vec![big];
    for k in &kids {
        let mut c = stored(k, &format!("{k}.pdf"), &hex('1'), Some("old"), false);
        c["references"]["container"] = json!(["big"]);
        c["parts"][0]["attributes"]["archiveId"] = json!("big");
        all.push(c);
    }
    let (caller, system) = hosts(archive("application/zip", &["big"]), all);
    let mut upload = part("big.zip", 1);
    upload["sha256"] = json!(hex('2'));
    let out = add_parts(&caller, &system, &params(vec![upload]), NOW).unwrap();
    assert_eq!(
        (out["partsDeleted"].clone(), out["partsMore"].clone()),
        (json!(50), json!(true)),
        "{out}"
    );
    assert!(caller.ops().is_empty());
    let ops = system.ops();
    assert_eq!(ops.len(), 50);
    assert!(ops.iter().all(|o| o["op"] == "delete"), "nothing else is written in such a call");
}

/// Only queries, none of them answered by a part: nothing is created, deleted or confirmed.
#[test]
fn a_call_of_queries_only_writes_nothing() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let out = add_parts(
        &caller,
        &system,
        &params(vec![query("a.pdf", &hex('a')), query("b.pdf", &hex('b'))]),
        NOW,
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "a.pdf", "needsUpload": true }, { "path": "b.pdf", "needsUpload": true } ] })
    );
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// One call may mix queries and uploads: the uploads are stored, the queries answered, a part of
/// earlier content with the queried bytes confirmed, in the same order.
#[test]
fn a_mixed_call_stores_the_uploads_and_answers_the_queries() {
    let parts = vec![stored("p-old", "k.pdf", &hex('1'), Some("old"), false)];
    let (caller, system) = hosts(archive("application/zip", &["p-old"]), parts);
    let out = add_parts(
        &caller,
        &system,
        &params(vec![part("new.pdf", 3), query("k.pdf", &hex('1')), query("q.pdf", &hex('2'))]),
        NOW,
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "new.pdf", "id": "part-0" }, { "path": "k.pdf", "id": "p-old", "kept": true },
                           { "path": "q.pdf", "needsUpload": true } ] })
    );
    let orders = system.orders.borrow();
    assert_eq!(orders.len(), 1, "one order");
    let ops = orders[0].as_array().unwrap();
    assert_eq!(
        ops[0],
        json!({ "op": "create", "ref": PART0, "room": "room-a", "types": { DOC: { "title": "new.pdf", "archivePath": "new.pdf", "archiveId": ID, "archiveSha256": "abc" } } })
    );
    assert!(ops.contains(&json!({ "op": "update", "id": "p-old", "types": { DOC: { "archiveSha256": "abc", "archiveRun": null } } })));
}

/// A query of a part confirmed already (its `archiveSha256` is the current content) writes nothing
/// again; at `finishUnpack` the confirmed part stays and counts with its stored size, not with the
/// size the query named.
#[test]
fn a_confirmed_part_stays_and_counts_with_its_stored_size() {
    let parts = vec![sized("p-conf", "k.pdf", &hex('1'), "abc", 777)];
    let (caller, system) = hosts(archive("application/zip", &["p-conf"]), parts);
    let mut q = query("k.pdf", &hex('1'));
    q["size"] = json!(5);
    for _ in 0..2 {
        let out = add_parts(&caller, &system, &params(vec![q.clone()]), NOW).unwrap();
        assert_eq!(out, json!({ "parts": [ { "path": "k.pdf", "id": "p-conf", "kept": true } ] }));
    }
    assert!(system.ops().is_empty(), "a repeated query writes nothing");
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "parts": 1, "bytes": 777 }));
    assert!(!system.ops().iter().any(|o| o["op"] == "delete"), "{:?}", system.ops());
}

/// A frozen part with the same bytes is `kept` for a query and an upload alike; with other bytes it
/// refuses both as a duplicate. Nothing is written.
#[test]
fn a_frozen_part_is_kept_with_the_same_bytes_and_a_duplicate_with_other_bytes() {
    let parts = vec![stored("p-frozen", "f.pdf", &hex('f'), Some("old"), true)];
    let (caller, system) = hosts(archive("application/zip", &["p-frozen"]), parts);
    let mut upload = part("f.pdf", 10);
    upload["sha256"] = json!(hex('f'));
    for p in [query("f.pdf", &hex('f')), upload.clone()] {
        let out = add_parts(&caller, &system, &params(vec![p]), NOW).unwrap();
        assert_eq!(out, json!({ "parts": [ { "path": "f.pdf", "id": "p-frozen", "kept": true } ] }));
    }
    upload["sha256"] = json!(hex('3'));
    for p in [query("f.pdf", &hex('3')), upload, part("f.pdf", 10)] {
        let e = add_parts(&caller, &system, &params(vec![p]), NOW).unwrap_err();
        assert_eq!(err_id(&e), "dms.duplicate_part", "{e}");
    }
    assert!(system.ops().is_empty());
}

/// The carrier creates only parts, each linked to the archive in the same order before its content;
/// fields the caller sends beyond the documented ones do not reach the order; a caller that cannot
/// read the archive writes nothing.
#[test]
fn the_carrier_creates_only_linked_parts_and_ignores_foreign_fields() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = part("a.pdf", 1);
    p["room"] = json!("elsewhere");
    p["archiveId"] = json!("another");
    p["types"] = json!({ "dms:Binder": {} });
    add_parts(&caller, &system, &params(vec![p]), NOW).unwrap();
    let ops = system.ops();
    assert_eq!(
        ops,
        vec![
            json!({ "op": "create", "ref": PART0, "room": "room-a", "types": { DOC: { "title": "a.pdf", "archivePath": "a.pdf", "archiveId": ID, "archiveSha256": "abc" } } }),
            json!({ "op": "link", "reference": "dms:Document.container", "from": PART0, "to": ID }),
            json!({ "op": "content", "id": PART0, "mediaType": "application/pdf", "filename": "a.pdf", "ticket": "tk_1" }),
        ]
    );
    let (_, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut blind = Fake::new(json!({ "id": ID }));
    blind.reads = Some(vec![]);
    blind.may_on = vec![(ID.into(), format!("write@{UNPACK_PENDING}")), (ID.into(), "derive".into())];
    let e = add_parts(&blind, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "object.not_found", "{e}");
    let e = finish_unpack(&blind, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "object.not_found", "{e}");
    assert!(system.ops().is_empty() && blind.ops().is_empty());
}

/// More parts than the count reads (20 pages of 500): the log says so with the note
/// `count.partial`.
#[test]
fn a_count_that_cannot_read_every_part_is_noted() {
    let parts: Vec<Value> = (0..20 * 500 + 1)
        .map(|i| stored(&format!("p{i:05}"), &format!("{i}.pdf"), &hex('a'), Some("abc"), false))
        .collect();
    let (caller, system) = hosts(archive("application/zip", &["p00000"]), parts);
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out["parts"], json!(10000), "{out}");
    let attach = system.ops().into_iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
    assert_eq!(attach["values"]["notes"], json!([{ "code": crate::unpack::NOTE_COUNT_PARTIAL }]));
}

/// The table of contents links the parts and embeds nothing.
#[test]
fn a_table_of_contents_with_a_data_uri_is_refused() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = finish("ok");
    p["md"] = json!("# a\n\n![x](data:image/png;base64,AAAA)\n");
    let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.md_inline_image", "{e}");
    assert!(system.ops().is_empty());
}

/// Parts nested deeper than the kernel allows (`partOf.too_deep`) are answered `dms.too_deep`, for
/// the unpacker to report as a final failure.
#[test]
fn parts_too_deep_for_the_kernel_are_a_final_failure() {
    let (caller, mut system) = hosts(archive("application/zip", &[]), vec![]);
    system.fail_on = vec![(
        PART0.into(),
        r#"{"error_id":"partOf.too_deep","description":"too deep","params":{"max":4},"status":409}"#.into(),
    )];
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.too_deep", "{e}");
    assert!(e.contains("final"), "{e}");
    assert_eq!(status_of("dms.too_deep"), 422);
    // any other refusal stays as it is
    system.fail_on = vec![(
        PART0.into(),
        r#"{"error_id":"lock.held","description":"locked","params":{},"status":409}"#.into(),
    )];
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "lock.held", "{e}");
}

// --- a failure discarded in the kernel's failure list -----------------------------------------

fn detached(type_name: &str) -> Value {
    json!({ "phase": "after", "on": "detach", "type": DOC, "id": ID, "typeName": type_name, "op": { "op": "detach", "id": ID, "type": type_name } })
}

/// The kernel's `discard` detaches the failure type and `dms:UnpackPending` in one order: the hook
/// after the detach of the work type writes the log of the current content with the note
/// `discarded` (the parts of the failed attempt counted), and `checkArchives` takes the end state,
/// also with parts of earlier content left, and every later order on the archive.
#[test]
fn a_discarded_failure_leaves_a_log_the_hook_takes() {
    let parts = vec![
        sized("p-now", "a.pdf", &hex('a'), "abc", 7),
        stored("p-old", "b.pdf", &hex('b'), Some("old"), false),
    ];
    let after_discard = without(archive("application/zip", &["p-now", "p-old"]), UNPACK_PENDING);
    let (_, system) = hosts(after_discard.clone(), parts.clone());
    assert_eq!(
        crate::on_unpack_detached(&system, &detached(UNPACK_PENDING), NOW).unwrap(),
        json!({ "logged": true })
    );
    let log =
        json!({ "sha256": "abc", "tool": "unknown", "at": NOW, "partCount": 1, "byteCount": 7, "notes": [ { "code": "discarded" } ] });
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "attach", "id": ID, "type": UNPACK_LOG, "values": log })]
    );
    // the end state of the order, with the log: taken, parts of earlier content and all
    let (_, system) = hosts(with_type(after_discard.clone(), UNPACK_LOG, log.clone()), parts.clone());
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    // without the log the order would be refused
    let (_, system) = hosts(after_discard, parts);
    assert_eq!(
        err_id(&check_archives(&system, &changed(&[ID])).unwrap_err()),
        "dms.archive_without_work"
    );
}

/// The hook writes nothing where the work type was not the type detached, where it still stands or
/// its failure does, where the log of the current content stands (`finishUnpack` writes it before
/// it detaches the work type), and at content that is no archive, none, or a frozen archive. An
/// earlier log is replaced.
#[test]
fn the_detach_hook_writes_only_for_a_discarded_unpacking() {
    let bare = without(archive("application/zip", &[]), UNPACK_PENDING);
    let mut frozen = bare.clone();
    frozen["frozen"] = json!(true);
    let mut pdf = bare.clone();
    pdf["content"]["mediaType"] = json!("application/pdf");
    let mut none = bare.clone();
    none.as_object_mut().unwrap().remove("content");
    for (view, type_name) in [
        (bare.clone(), UNPACK_FAILURE),
        (bare.clone(), "dms:Rendition"),
        (archive("application/zip", &[]), UNPACK_PENDING),
        (with_type(bare.clone(), UNPACK_FAILURE, json!({})), UNPACK_PENDING),
        (with_type(bare.clone(), UNPACK_LOG, json!({ "sha256": "abc" })), UNPACK_PENDING),
        (frozen, UNPACK_PENDING),
        (pdf, UNPACK_PENDING),
        (none, UNPACK_PENDING),
    ] {
        let (_, system) = hosts(view, vec![]);
        assert_eq!(
            crate::on_unpack_detached(&system, &detached(type_name), NOW).unwrap(),
            json!({ "logged": false })
        );
        assert!(system.ops().is_empty());
    }
    let (_, system) = hosts(with_type(bare, UNPACK_LOG, json!({ "sha256": "old", "tool": "x" })), vec![]);
    crate::on_unpack_detached(&system, &detached(UNPACK_PENDING), NOW).unwrap();
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": ID, "types": { UNPACK_LOG: {
            "sha256": "abc", "tool": "unknown", "at": NOW, "partCount": 0, "byteCount": 0, "notes": [ { "code": "discarded" } ],
            "toolVersion": null, "total": null } } })]
    );
}

// --- nesting below the fourth level, circles and archives that contain themselves --------------

/// An archive `id` above which the chain `above` runs (each the `container`, or with a leading `~`
/// the `containerOf`, of the one before; the last is the outermost and lies in `top_rooms`).
fn nested(system: Fake, above: &[&str], top_rooms: &[&str]) -> Fake {
    let mut system = system;
    for (k, a) in above.iter().enumerate() {
        let id = a.trim_start_matches('~');
        let mut refs = json!({});
        if let Some(next) = above.get(k + 1) {
            let end = if next.starts_with('~') { "containerOf" } else { "container" };
            refs[end] = json!([next.trim_start_matches('~')]);
        }
        let rooms = if k + 1 == above.len() {
            json!(top_rooms)
        } else {
            json!(["room-inner"])
        };
        system = system.with(
            id,
            json!({ "id": id, "rooms": rooms, "types": [ { "type": DOC } ], "parts": [],
                    "content": { "sha256": format!("sha-{id}"), "mediaType": "application/zip" }, "references": refs }),
        );
    }
    system
}

/// The archive `ID` with its first `container` (or, with a leading `~`, `containerOf`) at `first`.
fn inside(first: &str) -> Value {
    let mut view = archive("application/zip", &[]);
    let end = if first.starts_with('~') { "containerOf" } else { "container" };
    view["references"][end] = json!([first.trim_start_matches('~')]);
    view
}

/// The kernel nests parts at most four levels below the outermost whole: the files of an archive at
/// the third level are parts, those of an archive at the fourth level loose parts (`containerOf`,
/// `looseOf`); the level counts `container` links up to the first `containerOf`, and a loose part
/// that is an archive is a whole again, whose files are parts.
#[test]
fn parts_below_the_fourth_level_are_loose() {
    let link = |system: &Fake| {
        system
            .ops()
            .into_iter()
            .find(|o| o["op"] == "link")
            .map(|o| o["reference"].as_str().unwrap().to_string())
            .unwrap()
    };
    // the third level: parts, the kernel takes them
    let (caller, system) = hosts(inside("a2"), vec![]);
    let system = nested(system, &["a2", "a1", "top"], &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(link(&system), "dms:Document.container");
    // the fourth level: loose parts, marked with the archive they came from
    let (caller, system) = hosts(inside("a3"), vec![]);
    let system = nested(system, &["a3", "a2", "a1", "top"], &["room-t"]);
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(out, json!({ "parts": [ { "path": "a.pdf", "id": "part-0" } ] }));
    assert_eq!(link(&system), "dms:Document.containerOf");
    let create = system.ops().into_iter().find(|o| o["op"] == "create").unwrap();
    assert_eq!(create["types"][DOC]["looseOf"], json!(ID), "{create}");
    // deeper still: loose parts as well
    let (caller, system) = hosts(inside("a5"), vec![]);
    let system = nested(system, &["a5", "a4", "a3", "a2", "a1", "top"], &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(link(&system), "dms:Document.containerOf");
    // the level counts up to the first loose link: three `container` links, then `containerOf`
    let (caller, system) = hosts(inside("a3"), vec![]);
    let system = nested(system, &["a3", "a2", "a1", "~f", "top"], &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(link(&system), "dms:Document.container");
    // a loose part below the fourth level that is an archive: its files are parts of it
    let (caller, system) = hosts(inside("~a4"), vec![]);
    let system = nested(system, &["a4", "a3", "a2", "a1", "top"], &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert_eq!(link(&system), "dms:Document.container");
}

/// Loose parts below the fourth level are created in the first room of the outermost archive and
/// placed in its others, so that whoever reads the outermost archive reads them.
#[test]
fn loose_deep_parts_lie_in_the_rooms_of_the_top_archive() {
    let (caller, system) = hosts(inside("a3"), vec![]);
    let system = nested(system, &["a3", "a2", "a1", "top"], &["room-t1", "room-t2"]);
    add_parts(&caller, &system, &params(vec![part("a/b.pdf", 10)]), NOW).unwrap();
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": PART0, "room": "room-t1", "types": { DOC: { "title": "b.pdf", "archivePath": "a/b.pdf", "archiveId": ID, "archiveSha256": "abc", "looseOf": ID } } }),
            json!({ "op": "link", "reference": "dms:Document.containerOf", "from": PART0, "to": ID }),
            json!({ "op": "place", "id": PART0, "room": "room-t2" }),
            json!({ "op": "content", "id": PART0, "mediaType": "application/pdf", "filename": "b.pdf", "ticket": "tk_10" }),
        ]
    );
    // parts above the fourth level stay in the archive's first room: the kernel lists them in all
    let (caller, system) = hosts(inside("a1"), vec![]);
    let system = nested(system, &["a1", "top"], &["room-t1", "room-t2"]);
    add_parts(&caller, &system, &params(vec![part("a/b.pdf", 10)]), NOW).unwrap();
    let ops = system.ops();
    assert_eq!(ops[0]["room"], json!("room-a"), "{ops:?}");
    assert!(!ops.iter().any(|o| o["op"] == "place"), "{ops:?}");
}

/// A part whose content is that of its archive or of an archive above it gets no
/// `dms:UnpackPending` (it would be unpacked without end), passes `checkArchives` without work, and
/// `finishUnpack` notes it as `archive.recursive` with its path. Another archive among the parts is
/// unpacked as before.
#[test]
fn an_archive_containing_itself_gets_no_pending() {
    let part_view = |id: &str, sha: &str| {
        json!({ "id": id, "rooms": ["room-a"], "types": [ { "type": DOC } ],
                "parts": [ { "type": DOC, "attributes": { "title": "x.zip", "archivePath": format!("{id}.zip"), "archiveId": ID, "archiveSha256": "abc" } } ],
                "texts": [], "content": { "sha256": sha, "size": 3, "mediaType": "application/zip" },
                "references": { "container": [ID] } })
    };
    let (_, system) = hosts(inside("outer"), vec![]);
    let system = nested(system, &["outer"], &["room-a"])
        .with("self", part_view("self", "ABC"))
        .with("up", part_view("up", "sha-outer"))
        .with("other", part_view("other", "fff"));
    for id in ["self", "up"] {
        crate::content::on_content(&system, &json!({ "id": id })).unwrap();
        assert!(
            !system.ops().iter().any(|o| o["type"] == UNPACK_PENDING),
            "{id}: {:?}",
            system.ops()
        );
    }
    assert_eq!(check_archives(&system, &changed(&["self", "up"])).unwrap(), json!({ "checked": 2 }));
    crate::content::on_content(&system, &json!({ "id": "other" })).unwrap();
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "attach", "id": "other", "type": UNPACK_PENDING, "values": { "sha256": "fff" } })),
        "{:?}",
        system.ops()
    );
    // without its work, the other archive is refused as before
    let e = check_archives(&system, &changed(&["other"])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_without_work", "{e}");

    // the log of the outer archive names them
    let (caller, system) = hosts(
        inside("outer"),
        vec![part_view("self", "abc"), part_view("up", "sha-outer"), part_view("other", "fff")],
    );
    let system = nested(system, &["outer"], &["room-a"]);
    finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    let log = system.ops().into_iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
    assert_eq!(
        log["values"]["notes"],
        json!([ { "code": "archive.recursive", "path": "self.zip" }, { "code": "archive.recursive", "path": "up.zip" } ]),
        "{log}"
    );
}

/// The chain of archives has no length limit of dms (a chain of 20 goes through, loose below the
/// fourth level); only a circle, an archive met twice, is refused with `dms.container_chain`, and
/// nothing is written.
#[test]
fn a_circle_in_the_chain_is_refused() {
    let names: Vec<String> = (0..20).map(|i| format!("c{i:02}")).collect();
    let above: Vec<&str> = names.iter().map(String::as_str).collect();
    let (caller, system) = hosts(inside("c00"), vec![]);
    let system = nested(system, &above, &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert!(system.ops().iter().any(|o| o["reference"] == "dms:Document.containerOf"));
    // a circle below the top: c02 lies in c01 again
    let (caller, system) = hosts(inside("c00"), vec![]);
    let mut system = nested(system, &["c00", "c01", "c02"], &["room-t"]);
    system.views.get_mut("c02").unwrap()["references"]["container"] = json!(["c01"]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.container_chain", "{e}");
    assert!(e.contains("circle"), "{e}");
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.container_chain", "{e}");
    assert!(system.ops().is_empty());
    // a circle through a loose part
    let (caller, system) = hosts(inside("c00"), vec![]);
    let mut system = nested(system, &["c00", "~c01"], &["room-t"]);
    system.views.get_mut("c01").unwrap()["references"]["containerOf"] = json!(["c00"]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.container_chain", "{e}");
}

/// The outermost archive deleted, the kernel deletes its parts with it and runs `onGone` for each:
/// at the archive of the fourth level that deletes its loose parts, which `addParts` marked with
/// its id.
#[test]
fn deleting_the_top_archive_takes_deep_loose_parts() {
    let (caller, system) = hosts(inside("a3"), vec![]);
    let system = nested(system, &["a3", "a2", "a1", "top"], &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    let create = system.ops().into_iter().find(|o| o["op"] == "create").unwrap();
    let attrs = create["types"][DOC].clone();
    // the loose part as the kernel stores it, created by the carrier
    let loose = json!({ "id": "part-0", "rooms": ["room-t"], "created_by": CARRIER_ACCOUNT, "types": [ { "type": DOC } ],
                        "parts": [ { "type": DOC, "attributes": attrs } ], "references": { "containerOf": [ID] } });
    let mut system = Fake {
        me: CARRIER_ACCOUNT.into(),
        typed_queries: true,
        ..Default::default()
    };
    system.views.insert("part-0".into(), loose.clone());
    system.query_items.push(loose);
    let out = crate::on_gone(&system, &json!({ "id": ID, "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": "part-0" })]);
}
