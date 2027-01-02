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
    // the caller reads the archive with its types: the kernel answers a right on one type only
    // for an object that carries it
    let mut caller = Fake::new(view.clone());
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
    // a gone archive leaves nothing to tell it by: the answer for an unknown id, also with parts
    let (mut caller, mut system) = hosts(archive("application/zip", &[]), vec![]);
    system.views.clear();
    caller.views.clear();
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(e, crate::not_found(ID));
    caller.query_items.push(stored("p-1", "a.pdf", "sha-a", Some("abc"), false));
    caller.typed_queries = true;
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(e, crate::not_found(ID));
    assert!(system.ops().is_empty() && caller.ops().is_empty());
    let mut view = archive("application/zip", &[]);
    view.as_object_mut().unwrap().remove("content");
    let (caller, system) = hosts(view, vec![]);
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "no_content" }));
    assert_eq!(system.ops(), vec![json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING })]);
}

/// A closed archive (no `dms:UnpackPending` any more, for example the repeat of a `finishUnpack`
/// whose answer was lost) is `dms.unpack_closed` for the full unpacker profile: the kernel answers
/// `write@dms:UnpackPending` `false` there, so the module does not ask it.
#[test]
fn a_closed_archive_is_closed_for_the_unpacker() {
    let closed = without(archive("application/zip", &[]), UNPACK_PENDING);
    let (mut caller, system) = hosts(closed.clone(), vec![]);
    caller.views.insert(ID.into(), closed);
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.unpack_closed", "{e}");
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.unpack_closed", "{e}");
    assert!(system.ops().is_empty());
    // a document that is no archive
    let pdf = without(archive("application/pdf", &[]), UNPACK_PENDING);
    let (mut caller, system) = hosts(pdf.clone(), vec![]);
    caller.views.insert(ID.into(), pdf);
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.not_an_archive", "{e}");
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

/// The clone of an archive is unpacked anew (the hook `onCloned` attaches the work), while the
/// parts that came along with it hang at it already, with the clone's id in `archiveId` and the
/// hash of the content they share in `archiveSha256`: they are parts of the current content. The
/// unpacking keeps them and makes no second part of a path: a query of the same bytes is `kept`,
/// an upload is `dms.duplicate_part` (the drone leaves it out), a path not there yet is stored,
/// and `finishUnpack` deletes none of them and counts them.
#[test]
fn the_unpacking_of_a_clone_keeps_the_parts_that_came_along() {
    let parts = vec![
        stored("p-a", "a.pdf", &hex('a'), Some("abc"), false),
        stored("p-b", "b.pdf", &hex('b'), Some("abc"), false),
    ];
    let (caller, system) = hosts(archive("application/zip", &["p-a", "p-b"]), parts);
    let out = add_parts(
        &caller,
        &system,
        &params(vec![query("a.pdf", &hex('a')), query("c.pdf", &hex('c'))]),
        NOW,
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "a.pdf", "id": "p-a", "kept": true }, { "path": "c.pdf", "needsUpload": true } ] })
    );
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    let e = add_parts(&caller, &system, &params(vec![part("b.pdf", 10)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.duplicate_part", "{e}");
    assert!(e.contains("p-b"), "{e}");
    assert!(system.ops().is_empty(), "no second part: {:?}", system.ops());
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "parts": 2, "bytes": 20 }), "{out}");
    assert!(system.ops().iter().all(|o| o["op"] != "delete"), "{:?}", system.ops());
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
                "notes": [ { "code": "link.skipped", "path": "x/l" }, { "code": "legacy.note" } ],
                "unpackKept": null, "unpackKeptMore": null } }),
            json!({ "op": "text", "id": ID, "textType": crate::TEXT_MD, "content": "# a.zip\n\n- a.pdf\n" }),
            json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING }),
        ]
    );
}

/// A part with an open task under `tasks` 0.8 (`tasks:Task` with `role`, and its mark `tasks:Open`).
fn with_open_task(v: Value, role: Option<&str>) -> Value {
    let mut a = json!({ "subject": "check this", "status": "open" });
    if let Some(r) = role {
        a["role"] = json!(r);
    }
    let mut v = with_type(v, crate::task::TASK, a);
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    v
}

/// The detach of the task part of `id`, then its delete.
fn detached_and_deleted(id: &str) -> Vec<Value> {
    let mut ops = vec![json!({ "op": "detach", "id": id, "type": "tasks:Task" })];
    ops.push(json!({ "op": "delete", "id": id }));
    ops
}

/// A part of earlier content with an open task someone attached stays (since 0.7.0-alpha.21), as a
/// frozen one: `finishUnpack` and `addParts` do not delete it and name it with the referenced
/// parts; the same for a task with the role of another module. A task of the module's own role is
/// the module's: detached right before the part's delete, in the same order (its mark goes with
/// it; the kernel refuses the delete of an object that still carries it).
#[test]
fn a_part_with_an_open_task_stays() {
    // a link of its own at `concerns`: an unlink by a task end of that name would be ambiguous
    let old = |role: Option<&str>| {
        let mut p = with_open_task(stored("p-old", "b.pdf", &hex('b'), Some("old"), false), role);
        p["references"]["concerns"] = json!(["b1"]);
        p
    };
    for role in [None, Some("mail:owner")] {
        let (caller, system) = hosts(archive("application/zip", &["p-old"]), vec![old(role)]);
        let e = crate::Host::order(&system, &json!([{ "op": "delete", "id": "p-old" }])).unwrap_err();
        assert!(e.contains("tasks:Open"), "{e}");
        system.poisoned.set(false);
        system.orders.borrow_mut().clear();
        let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
        assert_eq!(out.get("partsDeleted"), None, "{out}");
        assert_eq!(out["referenced"], json!({ "count": 0, "items": [], "moreHidden": true }), "{out}");
        assert!(!system.ops().iter().any(|o| o["id"] == "p-old"), "{:?}", system.ops());

        // addParts does not replace it
        let (caller, system) = hosts(archive("application/zip", &["p-old"]), vec![old(role)]);
        let out = add_parts(&caller, &system, &params(vec![part("b.pdf", 10)]), NOW).unwrap();
        assert_eq!(out.get("replaced"), None, "{out}");
        assert_eq!(out["referenced"]["moreHidden"], true, "{out}");
        assert!(!system.ops().iter().any(|o| o["id"] == "p-old"), "{:?}", system.ops());
    }

    // a task of the module's own role on a part is detached and the part goes
    let (caller, system) = hosts(
        archive("application/zip", &["p-old"]),
        vec![old(Some("dms:preparationResponsible"))],
    );
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out["partsDeleted"], 1, "{out}");
    let ops = system.ops();
    assert_eq!(ops[..ops.len() - 2].to_vec(), detached_and_deleted("p-old"), "{ops:?}");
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
            "sha256": "abc", "tool": "unknown", "toolVersion": "1", "at": NOW, "partCount": 0, "byteCount": 0, "total": null, "notes": null,
            "unpackKept": null, "unpackKeptMore": null } } })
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
    // deleted earlier in the order, read as kernel 0.13.0-beta.2 answers it (`deleted: true`):
    // passed over as before, not judged on its state before the order
    let mut gone = without(archive("application/zip", &[]), UNPACK_PENDING);
    gone["deleted"] = json!(true);
    let (_, system) = hosts(gone, vec![]);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 0 }));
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

/// Parts of earlier content that the unpacking keeps on purpose do not stop an archive at
/// `checkArchives`: one with an open task (on it or its image) always passes; one held by a live
/// reference passes when the log of the current content records it (`unpackKept`, since
/// 0.7.0-alpha.25), or when the log says `unpackKeptMore`. A part beside them that the unpacking
/// did not keep is still named, whatever it holds.
#[test]
fn an_archive_passes_with_parts_kept_on_purpose() {
    let log = |parts: &[&str], kept: Value| {
        let mut values = json!({ "sha256": "abc" });
        if !kept.is_null() {
            values["unpackKept"] = kept;
        }
        with_type(without(archive("application/zip", parts), UNPACK_PENDING), UNPACK_LOG, values)
    };
    // an open task on a part of earlier content, or on its image: no record needed
    let tasked = with_open_task(stored("p-task", "t1.txt", &hex('a'), Some("old"), false), None);
    let (_, system) = hosts(log(&["p-task"], Value::Null), vec![tasked.clone()]);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    let mut imaged = stored("p-img", "i.pdf", &hex('a'), Some("old"), false);
    imaged["references"]["images"] = json!(["img-1"]);
    let image = with_open_task(
        json!({ "id": "img-1", "types": [ { "type": "dms:Image" } ], "parts": [ { "type": "dms:Image", "attributes": {} } ] }),
        None,
    );
    let (_, mut system) = hosts(log(&["p-img"], Value::Null), vec![imaged]);
    system.views.insert("img-1".into(), image);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));

    // a live reference on a part of earlier content: recorded in the log, it passes
    let (_, system) = hosts(
        log(&["p-ref"], json!(["p-ref"])),
        vec![stored("p-ref", "a.pdf", &hex('b'), Some("old"), false)],
    );
    refer(&system, "binder-x", "p-ref");
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    // `unpackKeptMore`: every part of earlier content passes
    let mut more = log(&["p-x"], Value::Null);
    more["parts"].as_array_mut().unwrap().last_mut().unwrap()["attributes"]["unpackKeptMore"] = json!(true);
    let (_, system) = hosts(more, vec![stored("p-x", "x.pdf", &hex('b'), Some("old"), false)]);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));

    // a deletable part beside kept ones is still named
    let (_, system) = hosts(
        log(&["p-task", "p-ref", "p-old"], json!(["p-ref"])),
        vec![
            tasked,
            stored("p-ref", "a.pdf", &hex('b'), Some("old"), false),
            stored("p-old", "c.pdf", &hex('c'), Some("old"), false),
        ],
    );
    refer(&system, "binder-x", "p-ref");
    let e = check_archives(&system, &changed(&[ID])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_earlier_parts", "{e}");
    assert!(e.contains("p-old") && !e.contains("p-task") && !e.contains("p-ref"), "{e}");

    // a part of earlier content with many own parts is named itself
    let inner: Vec<String> = (0..12).map(|i| format!("p-in-{i}")).collect();
    let mut nested = stored("p-nest", "inner.zip", &hex('d'), Some("old"), false);
    nested["content"]["mediaType"] = json!("application/zip");
    nested["references"]["parts"] = json!(inner);
    let mut views = vec![nested];
    for (i, id) in inner.iter().enumerate() {
        let mut v = stored(id, &format!("inner/{i}.txt"), &hex('e'), None, false);
        v["parts"][0]["attributes"]["archiveId"] = json!("p-nest");
        v["references"]["container"] = json!(["p-nest"]);
        views.push(v);
    }
    let (_, system) = hosts(log(&["p-nest"], Value::Null), views);
    let e = check_archives(&system, &changed(&[ID])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_earlier_parts", "{e}");
    assert!(e.contains("p-nest"), "{e}");

    // a part no longer bound to the archive is not judged, as the unpacking passes it over
    let mut unbound = stored("p-gone", "g.pdf", &hex('f'), Some("old"), false);
    unbound["references"]["container"] = json!(["elsewhere"]);
    let (_, system) = hosts(log(&[], Value::Null), vec![unbound]);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

/// A log written before 0.7.0-alpha.25 records nothing: a part held only by a reference is named
/// (until a `retry` unpacks the archive again and the log records it); a part with an open task
/// passes.
#[test]
fn a_log_without_a_record_lets_only_open_tasks_pass() {
    let old_log = with_type(
        without(archive("application/zip", &["p-ref"]), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc", "tool": "unzip", "at": NOW, "partCount": 0, "byteCount": 0 }),
    );
    let (_, system) = hosts(old_log.clone(), vec![stored("p-ref", "a.pdf", &hex('b'), Some("old"), false)]);
    refer(&system, "binder-x", "p-ref");
    let e = check_archives(&system, &changed(&[ID])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_earlier_parts", "{e}");
    assert!(e.contains("p-ref"), "{e}");
    let tasked = with_open_task(stored("p-ref", "a.pdf", &hex('b'), Some("old"), false), None);
    let (_, system) = hosts(old_log, vec![tasked]);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

/// `finishUnpack` records the parts of earlier content it leaves in place in its log
/// (`unpackKept`), and `checkArchives` at the end of the same order, reading the state after it,
/// lets them pass without asking the kernel: a refused `blockers` in the hook changes nothing.
/// A part `addParts` kept beside its replacement is recorded the same way at `finishUnpack`.
#[test]
fn finishing_records_the_kept_parts_and_the_hook_reads_them() {
    for refuse in [false, true] {
        let parts = vec![
            stored("p-now", "a.pdf", &hex('a'), Some("abc"), false),
            stored("p-ref", "b.pdf", &hex('b'), Some("old"), false),
            stored("p-task", "t.pdf", &hex('t'), Some("old"), false),
            stored("p-old", "c.pdf", &hex('c'), Some("old"), false),
        ];
        let mut parts = parts;
        parts[2] = with_open_task(parts[2].clone(), None);
        let (caller, mut system) = hosts(archive("application/zip", &["p-now", "p-ref", "p-task", "p-old"]), parts);
        system.live = true;
        refer(&system, "binder-x", "p-ref");
        let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
        assert_eq!(out["partsDeleted"], 1, "{out}");
        let log = system.ops().into_iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
        assert_eq!(log["values"]["unpackKept"], json!(["p-ref", "p-task"]), "{log}");
        assert_eq!(log["values"]["unpackKeptMore"], Value::Null, "{log}");
        let v = crate::Host::get(&system, ID).unwrap();
        assert!(!crate::view::has_type(&v, UNPACK_PENDING), "{v}");

        // the hook on the state after the order: the kept parts pass, no question to the kernel
        if refuse {
            system.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
        }
        system.blockers_asked.borrow_mut().clear();
        assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
        assert!(system.blockers_asked.borrow().is_empty(), "{:?}", system.blockers_asked.borrow());
    }

    // `addParts` keeps a referenced part beside its replacement; `finishUnpack` records it
    let parts = vec![stored("p-old", "a.pdf", &hex('a'), Some("old"), false)];
    let (caller, mut system) = hosts(archive("application/zip", &["p-old"]), parts);
    system.live = true;
    refer(&system, "binder-x", "p-old");
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 10)]), NOW).unwrap();
    assert_eq!(out["referenced"]["moreHidden"], true, "{out}");
    finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    let v = crate::Host::get(&system, ID).unwrap();
    assert_eq!(crate::view::attribute(&v, UNPACK_LOG, "unpackKept"), Some(&json!(["p-old"])), "{v}");
    system.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

/// The record is capped: at most 200 ids, `unpackKeptMore` beyond them or when not all parts of
/// earlier content were read; a log written again clears the values of the one before.
#[test]
fn the_record_of_kept_parts_is_capped() {
    use crate::archives::{MAX_KEPT, kept_values};
    let ids: Vec<String> = (0..MAX_KEPT + 1).map(|i| format!("p-{i}")).collect();
    let (kept, more) = kept_values(&ids, false);
    assert_eq!(kept.as_array().unwrap().len(), MAX_KEPT);
    assert_eq!(more, json!(true));
    assert_eq!(kept_values(&ids[..2], false), (json!(["p-0", "p-1"]), Value::Null));
    assert_eq!(kept_values(&ids[..2], true), (json!(["p-0", "p-1"]), json!(true)));
    assert_eq!(kept_values(&[], false), (Value::Null, Value::Null));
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

/// `n` stored parts of the current content, ids in order.
fn many(n: usize) -> Vec<Value> {
    (0..n)
        .map(|i| stored(&format!("p{i:06}"), &format!("{i}.pdf"), &hex('a'), Some("abc"), false))
        .collect()
}

/// Calls `finishUnpack` with `p`, and again with the `next` of each answer with `more` (the same
/// call for `partsMore`), until an answer without either: the answers in order.
fn finish_through(caller: &Fake, system: &Fake, p: &Value) -> Vec<Value> {
    let mut p = p.clone();
    let mut out = vec![];
    for _ in 0..100 {
        let a = finish_unpack(caller, system, &p, NOW).unwrap();
        out.push(a.clone());
        if a["more"] == true {
            p["next"] = a["next"].clone();
        } else if a["partsMore"] != true {
            return out;
        }
    }
    panic!("finishUnpack does not end: {out:?}");
}

/// More parts than one call counts (2 pages of 500): the answers carry `more` and `next` and
/// write nothing until the count is through; a repeat with the same `next` (a lost answer) gives
/// the same answer. A large archive (more than 500 parts) gets its log in the call after the one
/// that ends the count (since 0.7.0-alpha.28) and its work type detached in a call of its own
/// (since 0.7.0-alpha.26).
#[test]
fn a_large_archive_is_counted_over_several_calls() {
    let n = 6 * 1000 + 1;
    let (caller, mut system) = hosts(archive("application/zip", &["p000000"]), many(n));
    system.live = true;
    let first = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(first["more"], true, "{first}");
    assert_eq!(first["counted"], 1000, "{first}");
    assert_eq!(first["next"]["parts"], 1000, "{first}");
    assert!(system.ops().is_empty(), "nothing written while counting");
    let mut p = finish("ok");
    p["next"] = first["next"].clone();
    let second = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(second["counted"], 2000, "{second}");
    // the same call again, as after a lost answer
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap(), second);
    assert!(system.ops().is_empty());
    p["next"] = second["next"].clone();
    let rest = finish_through(&caller, &system, &p);
    assert_eq!(rest.len(), 7, "five more counts, the log, the detach: {rest:?}");
    assert_eq!(
        rest[4]["next"],
        json!({ "sha256": "abc", "counted": true, "parts": n, "bytes": n * 10 }),
        "the call that ends the count: {}",
        rest[4]
    );
    let logged = &rest[5];
    assert_eq!(logged["more"], true, "{logged}");
    assert_eq!(
        logged["next"],
        json!({ "sha256": "abc", "close": true, "parts": n, "bytes": n * 10, "at": NOW })
    );
    let last = rest.last().unwrap();
    assert_eq!(last, &json!({ "id": ID, "parts": n, "bytes": n * 10 }), "{last}");
    let ops = system.ops();
    let attach = ops.iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
    assert_eq!(attach["values"]["partCount"], json!(n));
    assert!(attach["values"]["notes"].is_null(), "no count.partial any more: {attach}");
    // the last order is the detach alone
    assert_eq!(
        system.orders.borrow().last().unwrap(),
        &json!([{ "op": "detach", "id": ID, "type": UNPACK_PENDING }])
    );
}

/// A `next` of other content, or not of the module's form, is refused before anything is read.
#[test]
fn a_bad_next_is_refused() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    for next in [
        json!("abc"),
        json!({ "sha256": "other", "after": "p1", "parts": 1, "bytes": 1 }),
        json!({ "sha256": "abc", "after": "p1", "parts": -1, "bytes": 1 }),
        json!({ "sha256": "abc", "parts": 1, "bytes": 1 }),
        json!({ "sha256": "abc", "after": "p1", "parts": 1, "bytes": 1, "recursive": ["../x"] }),
        json!({ "sha256": "abc", "after": "p1", "parts": 1, "bytes": 1, "deleted": -2 }),
        // exactly one of `after`, `counted`, `close`; `counted` is true or absent
        json!({ "sha256": "abc", "after": "p1", "counted": true, "parts": 600, "bytes": 1 }),
        json!({ "sha256": "abc", "counted": true, "close": true, "parts": 600, "bytes": 1, "at": NOW }),
        json!({ "sha256": "abc", "after": "p1", "close": true, "parts": 600, "bytes": 1, "at": NOW }),
        json!({ "sha256": "abc", "counted": "yes", "parts": 600, "bytes": 1 }),
        json!({ "sha256": "abc", "counted": false, "parts": 600, "bytes": 1 }),
        json!({ "sha256": "abc", "counted": 1, "parts": 600, "bytes": 1 }),
        json!({ "sha256": "abc", "counted": true, "bytes": 1 }),
        // an honest `counted` always has more than CLOSE_APART parts
        json!({ "sha256": "abc", "counted": true, "parts": 0, "bytes": 0 }),
        json!({ "sha256": "abc", "counted": true, "parts": 500, "bytes": 1 }),
    ] {
        let mut p = finish("ok");
        p["next"] = next.clone();
        let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains("\"dms.bad_params\"") && e.contains("\"next\""), "{next}: {e}");
    }
    assert!(system.ops().is_empty());
}

/// The cost of `finishUnpack` does not grow with the parts of the current content beyond the count's
/// queries: no part is read one by one (before 0.7.0-alpha.11 every part was read to find those of
/// earlier content).
#[test]
fn finishing_reads_no_part_one_by_one() {
    let n = 3000;
    let parts = many(n);
    let ids: Vec<&str> = parts.iter().map(|p| p["id"].as_str().unwrap()).collect();
    let mut view = archive("application/zip", &ids);
    view["referencesTruncated"] = json!(["parts"]);
    let (caller, mut system) = hosts(view, parts);
    system.live = true;
    let mut queries = 0;
    let mut p = finish("ok");
    loop {
        let out = finish_unpack(&caller, &system, &p, NOW).unwrap();
        let now = system.queries.borrow().len();
        assert!(now - queries <= 8, "{} queries in one call", now - queries);
        queries = now;
        if out["more"] != true {
            assert_eq!(out["parts"], n, "{out}");
            break;
        }
        p["next"] = out["next"].clone();
    }
    let gets = system.trace.borrow().iter().filter(|t| t.starts_with("get p")).count();
    assert_eq!(gets, 0, "parts read one by one");
}

/// A `next` handed in at the start (stale, or not from the module) skips neither the deletion of
/// the parts of earlier content nor the check of `empty`; the last answer names every part deleted
/// by the calls with `next`.
#[test]
fn a_next_at_the_start_skips_nothing() {
    let parts = vec![
        stored("p-now", "a.pdf", &hex('a'), Some("abc"), false),
        stored("p-old", "b.pdf", &hex('b'), Some("old"), false),
    ];
    let (caller, system) = hosts(archive("application/zip", &["p-now", "p-old"]), parts);
    let mut p = finish("ok");
    p["next"] = json!({ "sha256": "abc", "after": "p-now", "parts": 7, "bytes": 70, "deleted": 3 });
    let out = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert!(
        system.ops().contains(&json!({ "op": "delete", "id": "p-old" })),
        "{:?}",
        system.ops()
    );
    assert_eq!(out["partsDeleted"], 4, "the sum with the calls before: {out}");
    // `empty` asks the kernel whether parts of the current content are there, whatever next says
    let (caller, system) = hosts(
        archive("application/zip", &["p-now"]),
        vec![stored("p-now", "a.pdf", &hex('a'), Some("abc"), false)],
    );
    let mut p = finish("empty");
    p["next"] = json!({ "sha256": "abc", "after": "p-now", "parts": 0, "bytes": 0 });
    let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.unpack_outcome", "{e}");
    assert!(system.ops().is_empty());
}

/// Hits of the query for earlier parts that give no deletion (parts not bound to the archive) are
/// paged past: the earlier parts behind them are deleted.
#[test]
fn earlier_parts_behind_unbound_hits_are_found() {
    let mut parts: Vec<Value> = (0..120)
        .map(|i| {
            let mut v = stored(&format!("a-loose{i:03}"), &format!("{i}.pdf"), &hex('b'), Some("old"), false);
            v["references"] = json!({});
            v
        })
        .collect();
    parts.push(stored("z-old", "z.pdf", &hex('c'), Some("old"), false));
    let (caller, system) = hosts(archive("application/zip", &["z-old"]), parts);
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert!(system.ops().contains(&json!({ "op": "delete", "id": "z-old" })), "{out}");
    assert!(
        !system
            .ops()
            .iter()
            .any(|o| o["op"] == "delete" && o["id"].as_str().unwrap().starts_with("a-loose"))
    );
}

/// `addParts` that replaces a part of earlier content reads that part only, not every part of the
/// archive.
#[test]
fn replacing_a_part_reads_no_other_part() {
    let mut parts = many(3000);
    parts.push(stored("old-a", "a-new.pdf", &hex('b'), Some("old"), false));
    let mut ids: Vec<String> = parts.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect();
    ids.sort();
    let mut view = archive("application/zip", &ids.iter().map(String::as_str).collect::<Vec<_>>());
    view["referencesTruncated"] = json!(["parts"]);
    let (caller, system) = hosts(view, parts);
    let out = add_parts(&caller, &system, &params(vec![part("a-new.pdf", 7)]), NOW).unwrap();
    assert_eq!(out["replaced"], 1, "{out}");
    assert!(system.ops().contains(&json!({ "op": "delete", "id": "old-a" })));
    let gets = system.trace.borrow().iter().filter(|t| t.starts_with("get p")).count();
    assert_eq!(gets, 0, "parts read one by one");
}

/// Inside one order (a kernel transaction: every call joins it) the calls see each other's
/// writes; the deletion of earlier parts and the count go on across them, and the last call
/// writes the log.
#[test]
fn a_large_archive_is_finished_inside_one_order() {
    let n = 5000 + 10;
    let mut parts = many(n);
    // two parts of earlier content: deleted by the first call
    parts.push(stored("old-1", "x.pdf", &hex('b'), Some("old"), false));
    parts.push(stored("old-2", "y.pdf", &hex('c'), None, false));
    let mut view = archive("application/zip", &["old-1", "old-2"]);
    view["referencesTruncated"] = json!(["parts"]);
    let (mut caller, mut system) = hosts(view, parts);
    system.share_live(&mut caller);
    let out = super::fake::atomically(&[&caller, &system], || {
        let first = finish_unpack(&caller, &system, &finish("ok"), NOW)?;
        assert_eq!(first["more"], true, "{first}");
        assert_eq!(first["partsDeleted"], 2, "{first}");
        let mut p = finish("ok");
        p["next"] = first["next"].clone();
        Ok(finish_through(&caller, &system, &p))
    })
    .unwrap();
    let last = out.last().unwrap();
    assert_eq!(last["parts"], n, "{last}");
    assert_eq!(last["partsDeleted"], 2, "{last}");
    let ops = system.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": "old-1" })) && ops.contains(&json!({ "op": "delete", "id": "old-2" })));
    assert!(ops.iter().any(|o| o["type"] == UNPACK_LOG));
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
    assert_eq!(system.ops(), vec![crate::declared::attach(ID, UNPACK_LOG, log.clone())]);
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

/// The hook counts in its one call at most 1,000 parts and notes `count.partial` beyond.
#[test]
fn the_detach_hook_notes_a_partial_count() {
    let after_discard = without(archive("application/zip", &["p000000"]), UNPACK_PENDING);
    let (_, system) = hosts(after_discard, many(1001));
    crate::on_unpack_detached(&system, &detached(UNPACK_PENDING), NOW).unwrap();
    let attach = system.ops().into_iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
    assert_eq!(attach["values"]["partCount"], 1000);
    assert_eq!(
        attach["values"]["notes"],
        json!([{ "code": "discarded" }, { "code": crate::unpack::NOTE_COUNT_PARTIAL }])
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
            "toolVersion": null, "total": null, "unpackKept": null, "unpackKeptMore": null } } })]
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

/// A part `id` of the archive `ID` with content `sha`, an archive itself.
fn zip_part(id: &str, sha: &str) -> Value {
    json!({ "id": id, "rooms": ["room-a"], "created_at": "2026-12-01T10:00:00Z", "types": [ { "type": DOC } ],
            "parts": [ { "type": DOC, "attributes": { "title": "x.zip", "archivePath": format!("{id}.zip"), "archiveId": ID, "archiveSha256": "abc" } } ],
            "texts": [], "content": { "sha256": sha, "size": 3, "mediaType": "application/zip" },
            "references": { "container": [ID] } })
}

/// The log the content hook writes at an archive that contains itself.
fn recursive_log_of(system: &Fake, id: &str) -> Value {
    system
        .ops()
        .into_iter()
        .find(|o| o["id"] == id && o["type"] == UNPACK_LOG)
        .unwrap_or_else(|| panic!("no log at {id}: {:?}", system.ops()))
}

/// A part whose content is that of its archive or of an archive above it gets no
/// `dms:UnpackPending` (it would be unpacked without end) but a log of its content with no parts
/// and the note `archive.recursive`, at the time given, else at its creation; with that log it
/// passes `checkArchives`. `finishUnpack` notes it in the log of the outer archive with its path.
/// Another archive among the parts is unpacked as before.
#[test]
fn an_archive_containing_itself_gets_no_pending() {
    let (_, system) = hosts(inside("outer"), vec![]);
    let system = nested(system, &["outer"], &["room-a"])
        .with("self", zip_part("self", "ABC"))
        .with("up", zip_part("up", "sha-outer"))
        .with("other", zip_part("other", "fff"));
    let out = crate::content::on_content_at(&system, &json!({ "id": "self" }), Some(NOW)).unwrap();
    assert_eq!(out["recursive"], json!(true), "{out}");
    crate::content::on_content(&system, &json!({ "id": "up" })).unwrap();
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
    let log = recursive_log_of(&system, "self");
    assert_eq!(
        log,
        json!({ "op": "attach", "id": "self", "type": UNPACK_LOG, "values": {
            "sha256": "ABC", "tool": "unknown", "at": NOW, "partCount": 0, "byteCount": 0,
            "notes": [ { "code": "archive.recursive" } ], "toolVersion": null, "total": null,
            "unpackKept": null, "unpackKeptMore": null } })
    );
    assert_eq!(recursive_log_of(&system, "up")["values"]["at"], json!("2026-12-01T10:00:00Z"));
    // with the log, both pass the transaction hook; the same bytes again write nothing
    let (_, logged) = hosts(inside("outer"), vec![]);
    let logged = nested(logged, &["outer"], &["room-a"])
        .with("self", with_type(zip_part("self", "ABC"), UNPACK_LOG, log["values"].clone()))
        .with(
            "up",
            with_type(
                zip_part("up", "sha-outer"),
                UNPACK_LOG,
                recursive_log_of(&system, "up")["values"].clone(),
            ),
        );
    assert_eq!(check_archives(&logged, &changed(&["self", "up"])).unwrap(), json!({ "checked": 2 }));
    crate::content::on_content(&logged, &json!({ "id": "self" })).unwrap();
    assert!(logged.ops().is_empty(), "{:?}", logged.ops());
    // without a log a part that contains itself is refused like any archive without work
    let e = check_archives(&system, &changed(&["self"])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_without_work", "{e}");
    // another archive among the parts is unpacked
    crate::content::on_content(&system, &json!({ "id": "other" })).unwrap();
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "attach", "id": "other", "type": UNPACK_PENDING, "values": { "sha256": "fff" } })),
        "{:?}",
        system.ops()
    );
    // a part with work on earlier content that becomes recursive: the log, then the work ends
    let (_, system) = hosts(inside("outer"), vec![]);
    let system = nested(system, &["outer"], &["room-a"]).with(
        "self",
        with_type(zip_part("self", "abc"), UNPACK_PENDING, json!({ "sha256": "old" })),
    );
    crate::content::on_content_at(&system, &json!({ "id": "self" }), Some(NOW)).unwrap();
    let ops = system.ops();
    assert_eq!(
        ops.iter().filter(|o| o["id"] == "self" && o["type"] == UNPACK_LOG).count(),
        1,
        "{ops:?}"
    );
    assert_eq!(
        ops.last().unwrap(),
        &json!({ "op": "detach", "id": "self", "type": UNPACK_PENDING }),
        "{ops:?}"
    );

    // the log of the outer archive names them
    let (caller, system) = hosts(
        inside("outer"),
        vec![zip_part("self", "abc"), zip_part("up", "sha-outer"), zip_part("other", "fff")],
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

/// The search for an archive that contains itself follows `containerOf` as well: a part of a loose
/// part whose content is that of the archive above the loose hop gets the log, not the work.
#[test]
fn an_archive_containing_itself_is_found_across_a_loose_hop() {
    let mut part = zip_part("p", "sha-b");
    part["references"] = json!({ "container": ["a"] });
    let (_, system) = hosts(archive("application/zip", &[]), vec![]);
    let system = nested(system, &["a", "~b", "top"], &["room-t"]).with("p", part);
    crate::content::on_content_at(&system, &json!({ "id": "p" }), Some(NOW)).unwrap();
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
    recursive_log_of(&system, "p");
}

/// The log a part carries instead of the work, of content `sha`, with the note `note`.
fn skip_log_values(sha: &str, note: &str) -> Value {
    json!({ "sha256": sha, "tool": "unknown", "at": "2026-12-01T10:00:00Z", "partCount": 0, "byteCount": 0,
            "notes": [ { "code": note } ] })
}

/// A part that contained itself and is kept when its archive gets new content: `addParts`
/// confirms it for the new content and judges its log again. The circle is gone (the archive's
/// content is another now): the stale log is detached and `dms:UnpackPending` attached as for a
/// fresh archive. Where the circle still holds (the content is that of an archive further up), the
/// log stays and only the confirmation is written.
#[test]
fn a_kept_part_has_its_recursive_log_judged_again() {
    let recursive = |sha: &str| {
        let mut p = with_type(zip_part("self", sha), UNPACK_LOG, skip_log_values(sha, "archive.recursive"));
        p["parts"][0]["attributes"]["archiveSha256"] = json!("old");
        p
    };
    let confirm = json!({ "op": "update", "id": "self", "types": { DOC: { "archiveSha256": "abc", "archiveRun": null } } });
    // the archive had the content the part has; now it has `abc`: no circle any more
    let earlier = hex('d');
    let (caller, system) = hosts(archive("application/zip", &["self"]), vec![recursive(&earlier)]);
    let out = add_parts(&caller, &system, &params(vec![query("self.zip", &earlier)]), NOW).unwrap();
    assert_eq!(out, json!({ "parts": [ { "path": "self.zip", "id": "self", "kept": true } ] }));
    assert_eq!(
        system.ops(),
        vec![
            confirm.clone(),
            json!({ "op": "attach", "id": "self", "type": UNPACK_PENDING, "values": { "sha256": earlier } }),
            json!({ "op": "detach", "id": "self", "type": UNPACK_LOG }),
        ]
    );
    // the part's content is that of the archive above the archive: the circle holds, the log stays
    let outer = hex('e');
    let mut view = inside("outer");
    view["references"]["parts"] = json!(["self"]);
    let (caller, system) = hosts(view, vec![recursive(&outer)]);
    let mut system = nested(system, &["outer"], &["room-a"]);
    system.views.get_mut("outer").unwrap()["content"]["sha256"] = json!(outer);
    add_parts(&caller, &system, &params(vec![query("self.zip", &outer)]), NOW).unwrap();
    assert_eq!(system.ops(), vec![confirm.clone()]);
    // only an archive that shows a log is read again: an archive part without one, and a part of
    // another media type, are confirmed without a read
    let mut plain = zip_part("self", &earlier);
    plain["parts"][0]["attributes"]["archiveSha256"] = json!("old");
    let mut pdf = recursive(&earlier);
    pdf["content"]["mediaType"] = json!("application/pdf");
    for p in [plain, pdf] {
        let (caller, system) = hosts(archive("application/zip", &["self"]), vec![p]);
        add_parts(&caller, &system, &params(vec![query("self.zip", &earlier)]), NOW).unwrap();
        assert_eq!(system.ops(), vec![confirm.clone()]);
        assert!(
            !system.trace.borrow().iter().any(|t| t == "get self"),
            "{:?}",
            system.trace.borrow()
        );
    }
}

/// When another note holds than the one of the log a part carries instead of the work, the log is
/// rewritten with it at the time given, and work armed meanwhile ends, as in the content hook.
#[test]
fn a_rejudged_log_with_another_note_ends_the_work() {
    let names: Vec<String> = (0..32).map(|i| format!("c{i:02}")).collect();
    let above: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut p = with_type(zip_part("self", "x1"), UNPACK_LOG, skip_log_values("x1", "archive.recursive"));
    p = with_type(p, UNPACK_PENDING, json!({ "sha256": "x1" }));
    p["references"] = json!({ "container": ["c00"] });
    let (_, system) = hosts(archive("application/zip", &[]), vec![]);
    let system = nested(system, &above, &["room-t"]);
    let ops = crate::archives::rejudge(&system, "self", &p, Some(NOW)).unwrap();
    assert_eq!(
        ops,
        vec![
            json!({ "op": "update", "id": "self", "types": { UNPACK_LOG: {
                "sha256": "x1", "tool": "unknown", "at": NOW, "partCount": 0, "byteCount": 0,
                "notes": [ { "code": "archive.nesting_limit" } ], "toolVersion": null, "total": null,
                "unpackKept": null, "unpackKeptMore": null } } }),
            json!({ "op": "detach", "id": "self", "type": UNPACK_PENDING }),
        ]
    );
    // the same note: nothing
    let mut same = with_type(zip_part("self", "x1"), UNPACK_LOG, skip_log_values("x1", "archive.nesting_limit"));
    same["references"] = json!({ "container": ["c00"] });
    assert!(crate::archives::rejudge(&system, "self", &same, Some(NOW)).unwrap().is_empty());
}

/// A part that was rejudged (its log `archive.recursive` detached, the work attached) and is then
/// unpacked: `finishUnpack` attaches a fresh log without notes, and the notes of the detached log
/// do not come back, also on a kernel that keeps a detached type's values.
#[test]
fn a_fresh_log_after_a_rejudge_has_no_old_notes() {
    let (caller, mut system) = hosts(archive("application/zip", &[]), vec![]);
    system.live = true;
    system.detached.borrow_mut().insert(
        (ID.to_string(), UNPACK_LOG.to_string()),
        skip_log_values("abc", "archive.recursive").as_object().unwrap().clone(),
    );
    finish_unpack(&caller, &system, &finish("empty"), NOW).unwrap();
    let v = crate::Host::get(&system, ID).unwrap();
    assert_eq!(crate::view::attribute(&v, UNPACK_LOG, "tool"), Some(&json!("unzip")), "{v}");
    assert_eq!(crate::view::attribute(&v, UNPACK_LOG, "notes"), None, "{v}");
}

/// `finishUnpack` notes, besides the parts whose content is that of an archive above, the parts
/// that carry a log instead of the work: `archive.recursive` (a circle of archives) and
/// `archive.nesting_limit`, each with its path.
#[test]
fn finish_unpack_notes_the_parts_with_a_log_instead_of_the_work() {
    let (caller, system) = hosts(
        archive("application/zip", &[]),
        vec![
            with_type(zip_part("circle", "f1"), UNPACK_LOG, skip_log_values("f1", "archive.recursive")),
            with_type(zip_part("deep", "f2"), UNPACK_LOG, skip_log_values("f2", "archive.nesting_limit")),
            zip_part("other", "f3"),
        ],
    );
    finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    let log = system.ops().into_iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
    assert_eq!(
        log["values"]["notes"],
        json!([ { "code": "archive.recursive", "path": "circle.zip" }, { "code": "archive.nesting_limit", "path": "deep.zip" } ]),
        "{log}"
    );
}

/// The content hook judges a log written instead of the work again when the same content is
/// written again: one that no longer holds is detached and the work attached; one that holds
/// writes nothing.
#[test]
fn the_content_hook_judges_a_stale_recursive_log_again() {
    let (_, system) = hosts(inside("outer"), vec![]);
    let system = nested(system, &["outer"], &["room-a"]).with(
        "self",
        with_type(zip_part("self", "x1"), UNPACK_LOG, skip_log_values("x1", "archive.recursive")),
    );
    let out = crate::content::on_content_at(&system, &json!({ "id": "self" }), Some(NOW)).unwrap();
    assert_eq!(out["records"], json!(["unpack"]), "{out}");
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "attach", "id": "self", "type": UNPACK_PENDING, "values": { "sha256": "x1" } }),
            json!({ "op": "detach", "id": "self", "type": UNPACK_LOG }),
        ]
    );
    // a log of an unpacking that came through is no log instead of the work: left alone
    let mut done = skip_log_values("x1", "archive.recursive");
    done["partCount"] = json!(2);
    let (_, system) = hosts(inside("outer"), vec![]);
    let system = nested(system, &["outer"], &["room-a"]).with("self", with_type(zip_part("self", "x1"), UNPACK_LOG, done));
    crate::content::on_content_at(&system, &json!({ "id": "self" }), Some(NOW)).unwrap();
    assert!(system.ops().is_empty(), "{:?}", system.ops());
}

/// An archive with 32 archives above it gets no `dms:UnpackPending` (its unpacking would be refused
/// with `dms.nesting_limit`) but at once a log of its content with no parts and the note
/// `archive.nesting_limit`; with that log it passes `checkArchives`. With 31 above it gets the
/// work.
#[test]
fn an_archive_at_the_nesting_limit_gets_a_log_not_the_work() {
    let names: Vec<String> = (0..32).map(|i| format!("c{i:02}")).collect();
    let above: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_, system) = hosts(without(inside("c00"), UNPACK_PENDING), vec![]);
    let system = nested(system, &above, &["room-t"]);
    let out = crate::content::on_content_at(&system, &json!({ "id": ID }), Some(NOW)).unwrap();
    assert_eq!(out["nestingLimit"], json!(true), "{out}");
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
    let log = system.ops().into_iter().find(|o| o["type"] == UNPACK_LOG).unwrap();
    assert_eq!(
        log,
        json!({ "op": "attach", "id": ID, "type": UNPACK_LOG, "values": {
            "sha256": "abc", "tool": "unknown", "at": NOW, "partCount": 0, "byteCount": 0,
            "notes": [ { "code": "archive.nesting_limit" } ], "toolVersion": null, "total": null,
            "unpackKept": null, "unpackKeptMore": null } })
    );
    let (_, logged) = hosts(
        with_type(without(inside("c00"), UNPACK_PENDING), UNPACK_LOG, log["values"].clone()),
        vec![],
    );
    let logged = nested(logged, &above, &["room-t"]);
    assert_eq!(check_archives(&logged, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    // the same bytes again: the log stands, nothing is written
    crate::content::on_content_at(&logged, &json!({ "id": ID }), Some(NOW)).unwrap();
    assert!(logged.ops().is_empty(), "{:?}", logged.ops());
    // an archive with work armed before: the log, then the work ends
    let (_, system) = hosts(inside("c00"), vec![]);
    let system = nested(system, &above, &["room-t"]);
    crate::content::on_content_at(&system, &json!({ "id": ID }), Some(NOW)).unwrap();
    assert_eq!(
        system.ops().last().unwrap(),
        &json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING }),
        "{:?}",
        system.ops()
    );
    // 31 above: the work
    let (_, system) = hosts(without(inside("c00"), UNPACK_PENDING), vec![]);
    let system = nested(system, &above[..31], &["room-t"]);
    crate::content::on_content_at(&system, &json!({ "id": ID }), Some(NOW)).unwrap();
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "attach", "id": ID, "type": UNPACK_PENDING, "values": { "sha256": "abc" } })),
        "{:?}",
        system.ops()
    );
}

/// An archive in a circle of archives (the chain above it meets an archive twice) contains itself:
/// the content hook gives it the log with `archive.recursive`, not the work, and `addParts` answers
/// work armed otherwise with `dms.container_chain` and the same note.
#[test]
fn an_archive_in_a_circle_contains_itself() {
    let (_, system) = hosts(without(inside("c00"), UNPACK_PENDING), vec![]);
    let mut system = nested(system, &["c00", "c01"], &["room-t"]);
    system.views.get_mut("c01").unwrap()["references"]["container"] = json!(["c00"]);
    let out = crate::content::on_content_at(&system, &json!({ "id": ID }), Some(NOW)).unwrap();
    assert_eq!(out["recursive"], json!(true), "{out}");
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_PENDING), "{:?}", system.ops());
    assert_eq!(
        recursive_log_of(&system, ID)["values"]["notes"],
        json!([ { "code": "archive.recursive" } ])
    );
    let (caller, system) = hosts(inside("c00"), vec![]);
    let mut system = nested(system, &["c00", "c01"], &["room-t"]);
    system.views.get_mut("c01").unwrap()["references"]["container"] = json!(["c00"]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.container_chain", "{e}");
    assert!(e.contains("contains itself") && e.contains("\"note\":\"archive.recursive\""), "{e}");
}

/// `upgradeStock` gives an archive without any unpacking state its work, but not a part that
/// contains itself and carries its log: the log of its content stands.
#[test]
fn upgrade_stock_leaves_an_archive_containing_itself_alone() {
    let mut f = Fake {
        typed_queries: true,
        rooms: json!({ "dms": "r-dms", "dms-work": "dms-work" }),
        ..Fake::default()
    };
    let log = json!({ "sha256": "abc", "tool": "unknown", "at": NOW, "partCount": 0, "byteCount": 0,
                      "notes": [ { "code": "archive.recursive" } ] });
    let objects = [
        with_type(zip_part("self", "abc"), UNPACK_LOG, log),
        zip_part("other", "fff"),
        without(archive("application/zip", &[]), UNPACK_PENDING),
    ];
    let mut objects: Vec<Value> = objects.into_iter().collect();
    // the archive `ID` carries the log of its own content
    objects[2] = with_type(
        objects[2].clone(),
        UNPACK_LOG,
        json!({ "sha256": "abc", "tool": "unzip", "at": NOW, "partCount": 2, "byteCount": 6 }),
    );
    for v in objects {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    let clerk = Fake {
        rooms: json!({ "dms": "r-dms" }),
        room_ids: vec!["r-dms".into()],
        may_on: vec![("r-dms".into(), "create@dms:Binder".into())],
        ..Fake::default()
    };
    let mut params = json!({});
    for _ in 0..200 {
        let out = crate::upgrade::upgrade_stock(&clerk, &f, &params).unwrap();
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => break,
        }
    }
    let ops = f.ops();
    assert!(!ops.iter().any(|o| o["id"] == "self" && o["type"] == UNPACK_PENDING), "{ops:?}");
    assert!(
        ops.contains(&json!({ "op": "attach", "id": "other", "type": UNPACK_PENDING, "values": { "sha256": "fff" } })),
        "{ops:?}"
    );
}

/// The checks of the chain in `addParts` and `finishUnpack`: 31 archives above go through (the
/// files loose below the fourth level); 32 archives above are refused with `dms.nesting_limit`, a
/// technical limit of replacing and deleting parts, not one of the business; a circle (an archive
/// met twice, also through a loose part) is refused with `dms.container_chain`. A refusal writes
/// nothing.
#[test]
fn a_circle_in_the_chain_is_refused() {
    let chain_of = |n: usize| -> Vec<String> { (0..n).map(|i| format!("c{i:02}")).collect() };
    let names = chain_of(31);
    let above: Vec<&str> = names.iter().map(String::as_str).collect();
    let (caller, system) = hosts(inside("c00"), vec![]);
    let system = nested(system, &above, &["room-t"]);
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    assert!(system.ops().iter().any(|o| o["reference"] == "dms:Document.containerOf"));
    // one more: the technical limit
    let names = chain_of(32);
    let above: Vec<&str> = names.iter().map(String::as_str).collect();
    let (caller, system) = hosts(inside("c00"), vec![]);
    let system = nested(system, &above, &["room-t"]);
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.nesting_limit", "{e}");
    assert!(
        e.contains("\"max\":32") && e.contains("\"length\":32") && !e.contains("circle"),
        "{e}"
    );
    assert_eq!(status_of("dms.nesting_limit"), 422);
    let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.nesting_limit", "{e}");
    assert!(system.ops().is_empty());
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

/// A tree of archives as `addParts` builds it: `t00` the outermost archive, each `t<i>` inside
/// `t<i-1>` down to `t<depth>`, as a part or, below the fourth level, as a loose part (created by
/// the carrier, `looseOf` its archive). Answers the carrier and the ids of the loose parts.
fn tree(depth: usize) -> (Fake, Vec<String>) {
    let mut f = Fake {
        me: CARRIER_ACCOUNT.into(),
        typed_queries: true,
        ..Default::default()
    };
    let id = |i: usize| format!("t{i:02}");
    let mut level = 0;
    let mut views: Vec<Value> = vec![json!({ "id": id(0), "rooms": ["room-t"], "types": [ { "type": DOC } ],
        "parts": [ { "type": DOC, "attributes": { "title": "t" } } ], "references": {} })];
    let mut loose = vec![];
    for i in 1..=depth {
        let form = crate::loose::part_form(false, level);
        let mut attrs = json!({ "title": id(i), "archivePath": "x.zip", "archiveId": id(i - 1) });
        let (up, down) = if form.loose {
            attrs["looseOf"] = json!(id(i - 1));
            loose.push(id(i));
            level = 0;
            ("containerOf", "looseParts")
        } else {
            level += 1;
            ("container", "parts")
        };
        views[i - 1]["references"][down] = json!([id(i)]);
        views.push(
            json!({ "id": id(i), "rooms": ["room-t"], "created_by": CARRIER_ACCOUNT, "types": [ { "type": DOC } ],
            "parts": [ { "type": DOC, "attributes": attrs } ], "references": { up: [id(i - 1)] } }),
        );
    }
    for v in views {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    (f, loose)
}

/// The deepest tree `addParts` builds (the archive with 31 archives above it is the last one
/// unpacked; its parts, here one archive with 32 above, lie at the 32nd level, the limit of the
/// walk that deletes parts) can still be cleared: `plan_delete_parts` deletes it leaves first,
/// across the loose hops. Its loose hops stay well within the kernel's 16 rounds of hooks when the
/// outermost archive is deleted (one round per loose hop); a level more is refused by the walk
/// with `dms.nesting_limit`.
#[test]
fn the_deepest_tree_can_still_be_cleared() {
    let max = crate::parts::MAX_DEPTH;
    let (system, loose) = tree(max);
    let plan = crate::parts::plan_delete_parts(&system, "t00", 100).unwrap();
    assert_eq!(plan.deleted, max, "{:?}", plan.ops);
    assert!(!plan.more);
    assert_eq!(plan.ops[0], json!({ "op": "delete", "id": format!("t{max:02}") }));
    assert_eq!(plan.ops.last().unwrap(), &json!({ "op": "delete", "id": "t01" }));
    assert!(
        loose.len() < 16,
        "one round per loose hop and one for the outermost archive: {loose:?}"
    );
    // a level more than the walk follows
    let (system, _) = tree(max + 1);
    let e = crate::parts::plan_delete_parts(&system, "t00", 100).unwrap_err();
    assert_eq!(err_id(&e), "dms.nesting_limit", "{e}");
}

/// Deleting the outermost archive: the kernel deletes it with its parts (`@partOf`) and runs
/// `onGone` for each; at an archive of the fourth level that deletes its loose parts, which
/// `addParts` marked with its id, and the kernel deletes those with their parts in the next round,
/// down to the next loose hop. Two loose hops take three rounds, and everything goes.
#[test]
fn deleting_the_top_archive_takes_deep_loose_parts() {
    let (system, loose) = tree(10);
    assert_eq!(loose, vec!["t05".to_string(), "t10".to_string()], "two loose hops");
    // the kernel: a deleted object takes its parts along (not its loose parts)
    let with_parts = |id: &str| {
        let mut out = vec![id.to_string()];
        let mut at = id.to_string();
        while let Some(p) = crate::view::listed(&system.views[&at], crate::END_PARTS).into_iter().next() {
            out.push(p.clone());
            at = p;
        }
        out
    };
    let mut deleted: Vec<String> = vec![];
    let mut round = with_parts("t00");
    let mut rounds = 0;
    while !round.is_empty() {
        rounds += 1;
        assert!(rounds <= 16, "the kernel settles hooks in at most 16 rounds");
        let mut next = vec![];
        for id in &round {
            let before = system.ops().len();
            crate::on_gone(&system, &json!({ "id": id, "deleted": true })).unwrap();
            for op in &system.ops()[before..] {
                next.extend(with_parts(op["id"].as_str().unwrap()));
            }
        }
        deleted.extend(round);
        round = next;
    }
    assert_eq!(rounds, 3);
    deleted.sort();
    let all: Vec<String> = (0..=10).map(|i| format!("t{i:02}")).collect();
    assert_eq!(deleted, all);
}

fn refer(f: &Fake, holder: &str, target: &str) {
    f.referrers
        .borrow_mut()
        .push((holder.into(), "tasks:Task".into(), "concerns".into(), target.into()));
}

/// A part of earlier content that a live reference points at stays beside its replacement and is
/// named in `referenced`; the call goes through.
#[test]
fn an_upload_leaves_a_referenced_part_of_earlier_content() {
    let parts = vec![stored("p-old", "a.pdf", &hex('a'), Some("old"), false)];
    let (caller, system) = hosts(archive("application/zip", &["p-old"]), parts);
    refer(&system, "task-x", "p-old");
    let out = add_parts(&caller, &system, &params(vec![part("a.pdf", 10)]), NOW).unwrap();
    assert_eq!(
        out,
        json!({ "parts": [ { "path": "a.pdf", "id": "part-0" } ], "referenced": { "count": 0, "items": [], "moreHidden": true } })
    );
    let ops = system.ops();
    assert!(!ops.iter().any(|o| o["op"] == "delete"), "{ops:?}");
    assert_eq!(ops[0]["op"], "create");
    assert!(!system.poisoned.get());
}

/// `finishUnpack`: a leftover part a live reference points at stays and is named; the other
/// leftovers go and the log is written.
#[test]
fn finishing_leaves_a_referenced_leftover() {
    let parts = vec![
        stored("p-now", "a.pdf", &hex('a'), Some("abc"), false),
        stored("p-old", "b.pdf", &hex('b'), Some("old"), false),
        stored("p-none", "c.pdf", &hex('c'), None, false),
    ];
    let (caller, system) = hosts(archive("application/zip", &["p-now", "p-old", "p-none"]), parts);
    refer(&system, "task-x", "p-none");
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out["partsDeleted"], 1, "{out}");
    assert_eq!(out["referenced"], json!({ "count": 0, "items": [], "moreHidden": true }), "{out}");
    let ops = system.ops();
    assert_eq!(crate::blocked::deleted_ids(&ops), vec!["p-old"]);
    assert!(ops.iter().any(|o| o["op"] == "attach" && o["type"] == "dms:UnpackLog"), "{ops:?}");
    assert!(!system.poisoned.get());
}

/// The values of the log of `ID` as the live state holds them.
fn live_log(system: &Fake) -> Value {
    let v = crate::Host::get(system, ID).unwrap();
    assert!(!crate::view::has_type(&v, UNPACK_PENDING), "{v}");
    v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["type"] == UNPACK_LOG)
        .map(|p| p["attributes"].clone())
        .unwrap_or_else(|| panic!("no log: {v}"))
}

/// Clears the record of kept parts in the live log of `ID`.
fn clear_record(system: &Fake) {
    let mut v = crate::Host::get(system, ID).unwrap();
    for p in v["parts"].as_array_mut().unwrap() {
        if p["type"] == UNPACK_LOG {
            p["attributes"][crate::archives::KEPT] = Value::Null;
            p["attributes"][crate::archives::KEPT_MORE] = Value::Null;
        }
    }
    system.state.borrow_mut().insert(ID.into(), v);
}

/// More parts of earlier content that stay (live references) than one call of `leftovers` reads
/// (20 pages of 50): the call pages through them, deletes nothing and says `unread`; the log
/// records the first 200 and `unpackKeptMore: true`, and the hook lets the archive pass on that
/// record alone. A batch that deletes something while hits are left says `unread` as well, but
/// always with `more`: `finishUnpack` answers `partsMore` and writes no log, and the call that
/// writes it has read every hit.
#[test]
fn more_kept_parts_than_one_call_reads_mark_the_record_open() {
    use std::collections::HashSet;
    // the fallback after the last page
    let read = 20 * crate::parts::PARTS_PER_CALL;
    let ids: Vec<String> = (0..read + 10).map(|i| format!("p-ref{i:05}")).collect();
    let parts: Vec<Value> = ids
        .iter()
        .map(|i| stored(i, &format!("{i}.pdf"), &hex('b'), Some("old"), false))
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (caller, mut system) = hosts(archive("application/zip", &refs), parts);
    for i in &ids {
        refer(&system, "binder-x", i);
    }
    let p = crate::unpack::leftovers(&system, ID, Some("abc"), &HashSet::new()).unwrap();
    assert!(p.ops.is_empty() && !p.more && p.unread, "more {} unread {}", p.more, p.unread);
    assert_eq!(p.remaining.len(), read);
    assert_eq!(p.remaining[0], ids[0]);

    system.live = true;
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out.get("partsMore"), None, "{out}");
    assert_eq!(out.get("partsDeleted"), None, "{out}");
    assert!(!system.ops().iter().any(|o| o["op"] == "delete"), "nothing deleted");
    let log = live_log(&system);
    assert_eq!(log["unpackKeptMore"], json!(true), "{log}");
    let kept = log["unpackKept"].as_array().unwrap();
    assert_eq!(kept.len(), crate::archives::MAX_KEPT, "{log}");
    assert_eq!(kept[0], json!(ids[0]), "{log}");
    system.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    // the record carries the pass: without it the hook names a part
    clear_record(&system);
    let e = check_archives(&system, &changed(&[ID])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_earlier_parts", "{e}");

    // the batch inside the pages: something deleted with hits left, `unread` with `more`
    let mut ids: Vec<String> = vec!["a-old".into()];
    ids.extend((0..60).map(|i| format!("p-ref{i:05}")));
    let parts: Vec<Value> = ids
        .iter()
        .map(|i| stored(i, &format!("{i}.pdf"), &hex('b'), Some("old"), false))
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (caller, mut system) = hosts(archive("application/zip", &refs), parts);
    for i in &ids[1..] {
        refer(&system, "binder-x", i);
    }
    let p = crate::unpack::leftovers(&system, ID, Some("abc"), &HashSet::new()).unwrap();
    assert_eq!(crate::blocked::deleted_ids(&p.ops), vec!["a-old"]);
    assert!(p.more && p.unread, "more {} unread {}", p.more, p.unread);
    system.live = true;
    let first = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(first["partsMore"], true, "{first}");
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_LOG), "no log with partsMore");
    let last = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(last.get("partsMore"), None, "{last}");
    let log = live_log(&system);
    assert_eq!(log["unpackKept"].as_array().unwrap().len(), 60, "{log}");
    assert_eq!(log["unpackKeptMore"], Value::Null, "every hit read: {log}");
    system.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

/// `finishUnpack` over several calls: a batch of parts of earlier content (`partsMore`), the rest
/// of them with the first count (`more`, `next`), then the last count, then the log. Only that call
/// writes the log, and its record names the referenced part of earlier content that every call left in
/// place; the hook passes the final state.
#[test]
fn finishing_over_several_calls_records_the_kept_part_in_the_last() {
    let mut parts: Vec<Value> = (0..60)
        .map(|i| stored(&format!("a-old{i:02}"), &format!("old{i}.pdf"), &hex('c'), Some("old"), false))
        .collect();
    parts.push(stored("b-ref", "ref.pdf", &hex('b'), Some("old"), false));
    let current = 1000 + 1;
    parts.extend(many(current));
    let ids: Vec<String> = parts.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (caller, mut system) = hosts(archive("application/zip", &refs), parts);
    system.live = true;
    refer(&system, "binder-x", "b-ref");
    let no_log = |system: &Fake| {
        let ops = system.ops();
        assert!(!ops.iter().any(|o| o["type"] == UNPACK_LOG), "{ops:?}");
        assert!(!ops.iter().any(|o| o["type"] == UNPACK_PENDING), "{ops:?}");
    };

    // a batch of the parts of earlier content
    let first = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(first["partsMore"], true, "{first}");
    assert_eq!(first["partsDeleted"], 50, "{first}");
    no_log(&system);
    // the rest of them and the first count
    let second = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(second["more"], true, "{second}");
    assert_eq!(second["partsDeleted"], 10, "{second}");
    assert_eq!(second["counted"], 1000, "{second}");
    no_log(&system);
    // the last count writes no log, the call after it writes the log, the one after that detaches
    let mut p = finish("ok");
    p["next"] = second["next"].clone();
    let through = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(through["next"]["counted"], true, "{through}");
    assert_eq!(through["partsDeleted"], 10, "the calls with next: {through}");
    no_log(&system);
    p["next"] = through["next"].clone();
    let logged = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(logged["next"]["close"], true, "{logged}");
    assert_eq!(logged["partsDeleted"], 10, "the calls with next: {logged}");
    p["next"] = logged["next"].clone();
    let last = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(last["parts"], current, "{last}");
    assert_eq!(last["partsDeleted"], 10, "{last}");
    assert_eq!(last.get("more"), None, "{last}");
    let mut deleted = crate::blocked::deleted_ids(&system.ops());
    deleted.sort();
    assert_eq!(
        deleted,
        ids[..60].to_vec(),
        "every deletable part of earlier content, the referenced one not"
    );
    let logs: Vec<Value> = system.ops().into_iter().filter(|o| o["type"] == UNPACK_LOG).collect();
    assert_eq!(logs.len(), 1, "{logs:?}");
    let log = live_log(&system);
    assert_eq!(log["unpackKept"], json!(["b-ref"]), "{log}");
    assert_eq!(log["unpackKeptMore"], Value::Null, "{log}");
    assert_eq!(log["partCount"], current, "{log}");

    system.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    system.blockers_asked.borrow_mut().clear();
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    assert!(system.blockers_asked.borrow().is_empty(), "{:?}", system.blockers_asked.borrow());
}

// --- cost per call for 10,000 parts (since 0.7.0-alpha.26) -------------------------------------

/// Whether a query filter is a page of the count of the current content's parts (not the check of
/// `empty`, the search for earlier parts or for frozen ones).
fn is_count_query(f: &Value) -> bool {
    let w = f["where"].as_str().unwrap_or("");
    w.contains(&format!("{} = ", crate::archives::ARCHIVE_SHA)) && !w.contains("not(") && f["limit"] == 500
}

/// The reads of single objects so far.
fn gets(system: &Fake) -> usize {
    system.trace.borrow().iter().filter(|t| t.starts_with("get ")).count()
}

/// `finishUnpack` of an archive of 10,000 parts goes over several calls, each with a bounded
/// number of host calls whatever the size of the archive: no part read one by one, at most 2
/// query pages of the count plus the search for earlier parts and the frozen ones. The call that
/// ends the count writes nothing (no earlier parts here); the call after it writes the log and
/// counts nothing; the last call writes the detach alone and asks nothing. The end of each order
/// (`checkArchives`) reads the archive and a page of earlier parts, no part.
#[test]
fn ten_thousand_parts_finish_in_bounded_calls() {
    let n = 10_000;
    let mut view = archive("application/zip", &["p000000"]);
    view["referencesTruncated"] = json!(["parts"]);
    let (caller, mut system) = hosts(view, many(n));
    system.live = true;
    let mut p = finish("ok");
    let mut answers = vec![];
    for _ in 0..20 {
        let (q0, g0, o0) = (system.queries.borrow().len(), gets(&system), system.orders.borrow().len());
        let out = finish_unpack(&caller, &system, &p, NOW).unwrap();
        let (q, g, o) = (
            system.queries.borrow().len() - q0,
            gets(&system) - g0,
            system.orders.borrow().len() - o0,
        );
        assert!(
            q <= crate::unpack::COUNT_PAGES_PER_CALL + 3,
            "{q} queries in call {}",
            answers.len()
        );
        assert!(g <= 2, "{g} reads in call {}", answers.len());
        assert!(o <= 1, "{o} orders in call {}", answers.len());
        let counts = system.queries.borrow()[q0..].iter().filter(|f| is_count_query(f)).count();
        assert!(
            counts <= crate::unpack::COUNT_PAGES_PER_CALL,
            "{counts} count pages in call {}",
            answers.len()
        );
        if p["next"]["close"] == true {
            assert_eq!(q, 0, "the closing call asks nothing");
        }
        if p["next"]["counted"] == true {
            assert_eq!(counts, 0, "the log call counts nothing");
            assert_eq!(o, 1, "the log call writes the log");
        } else if out["more"] == true {
            assert_eq!(o, 0, "a counting call writes nothing here");
        }
        // the end of the order, as the kernel runs it after a call that wrote
        if o == 1 {
            let (q0, g0) = (system.queries.borrow().len(), gets(&system));
            let hook = json!({ "phase": "transaction", "type": DOC,
                               "changed": [{ "id": ID, "kinds": ["attach", "detach", "part"], "deleted": false, "by": CARRIER_ACCOUNT }] });
            assert_eq!(check_archives(&system, &hook).unwrap(), json!({ "checked": 1 }));
            let (q, g) = (system.queries.borrow().len() - q0, gets(&system) - g0);
            assert!(q <= crate::archives::EARLIER_PAGES && g <= 1, "hook: {q} queries, {g} reads");
        }
        answers.push(out.clone());
        if out["more"] != true {
            break;
        }
        p["next"] = out["next"].clone();
    }
    assert_eq!(answers.len(), 12, "ten counts, the log and the detach: {answers:?}");
    assert_eq!(answers[9]["next"]["counted"], true, "{}", answers[9]);
    assert_eq!(answers[10]["next"]["close"], true, "{}", answers[10]);
    assert_eq!(answers[11], json!({ "id": ID, "parts": n, "bytes": n * 10 }));
    assert_eq!(system.orders.borrow().len(), 2, "the log, then the detach");
    assert_eq!(
        system.orders.borrow()[1],
        json!([{ "op": "detach", "id": ID, "type": UNPACK_PENDING }])
    );
    let none = system.trace.borrow().iter().filter(|t| t.starts_with("get p")).count();
    assert_eq!(none, 0, "parts read one by one");
}

/// A small archive is still finished in one call: the log and the detach in one order.
#[test]
fn a_small_archive_finishes_in_one_call() {
    let (caller, system) = hosts(archive("application/zip", &["p000000"]), many(500));
    let out = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(out, json!({ "id": ID, "parts": 500, "bytes": 5000 }));
    let orders = system.orders.borrow();
    assert_eq!(orders.len(), 1);
    assert!(
        orders[0]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["op"] == "detach" && o["type"] == UNPACK_PENDING)
    );
}

/// A `next` with `close` is taken only when the archive carries the log of its current content.
#[test]
fn a_close_without_the_log_is_refused() {
    let (caller, system) = hosts(archive("application/zip", &[]), vec![]);
    let mut p = finish("ok");
    p["next"] = json!({ "sha256": "abc", "close": true, "parts": 600, "bytes": 6000 });
    let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
    assert!(e.contains("\"dms.bad_params\"") && e.contains("\"next\""), "{e}");
    for close in [json!(false), json!("yes")] {
        p["next"] = json!({ "sha256": "abc", "close": close, "parts": 600, "bytes": 6000 });
        let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
        assert!(e.contains("\"dms.bad_params\""), "{close}: {e}");
    }
    assert!(system.ops().is_empty());
    // with the log of this run, the close only detaches and answers what next carries
    let logged = with_type(
        archive("application/zip", &[]),
        UNPACK_LOG,
        json!({ "sha256": "abc", "partCount": 600, "byteCount": 6000, "at": NOW }),
    );
    let (caller, system) = hosts(logged, vec![]);
    p["next"] = json!({ "sha256": "abc", "close": true, "parts": 600, "bytes": 6000, "at": NOW, "deleted": 3, "kept": 2 });
    let out = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "parts": 600, "bytes": 6000, "partsDeleted": 3, "partsKept": 2 })
    );
    assert_eq!(system.ops(), vec![json!({ "op": "detach", "id": ID, "type": UNPACK_PENDING })]);
    assert!(system.queries.borrow().is_empty(), "{:?}", system.queries.borrow());
}

/// The end of a transaction that stored 10,000 parts (the kernel pages `changed` by 100): the parts
/// the module's carrier created alone are not read, only the archive is; each call stays bounded.
/// A document written by someone else in the order, a clone (the cloner and the carrier), or an
/// entry without `by` is still read.
#[test]
fn the_hook_reads_no_part_the_module_created() {
    let n = 10_000;
    let logged = with_type(
        without(archive("application/zip", &["p000000"]), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc" }),
    );
    let (_, system) = hosts(logged, many(n));
    let mut entries = vec![json!({ "id": ID, "kinds": ["attach", "detach", "part"], "deleted": false,
                                    "by": ["acct-drone", CARRIER_ACCOUNT] })];
    entries.extend(
        (0..n)
            .map(|i| json!({ "id": format!("p{i:06}"), "kinds": ["create", "content", "link"], "deleted": false, "by": CARRIER_ACCOUNT })),
    );
    let mut checked = 0;
    for (page, chunk) in entries.chunks(100).enumerate() {
        let (q0, g0) = (system.queries.borrow().len(), gets(&system));
        let hook = json!({ "phase": "transaction", "type": DOC, "changed": chunk, "page": page, "pages": n / 100 + 1 });
        checked += check_archives(&system, &hook).unwrap()["checked"].as_i64().unwrap();
        let (q, g) = (system.queries.borrow().len() - q0, gets(&system) - g0);
        assert!(g <= 1 && q <= crate::archives::EARLIER_PAGES, "page {page}: {g} reads, {q} queries");
    }
    assert_eq!(checked, 1);
    assert_eq!(gets(&system), 1, "the archive only");

    // written by others: read
    for by in [json!("acct-clerk"), json!(["acct-clerk", CARRIER_ACCOUNT]), Value::Null] {
        let g0 = gets(&system);
        let mut e = json!({ "id": "p000001", "kinds": ["create", "content"], "deleted": false });
        if !by.is_null() {
            e["by"] = by.clone();
        }
        let hook = json!({ "phase": "transaction", "type": DOC, "changed": [e] });
        assert_eq!(check_archives(&system, &hook).unwrap(), json!({ "checked": 0 }));
        assert_eq!(gets(&system) - g0, 1, "{by}");
    }
    // the archive itself created by the carrier alone is trusted: its content hook armed it
    let g0 = gets(&system);
    let hook = json!({ "phase": "transaction", "type": DOC,
                       "changed": [{ "id": ID, "kinds": ["create", "content"], "deleted": false, "by": [CARRIER_ACCOUNT] }] });
    assert_eq!(check_archives(&system, &hook).unwrap(), json!({ "checked": 0 }));
    assert_eq!(gets(&system), g0);
}

/// Rule 2 reads at most 50 parts of earlier content and 50 of their images one by one; what lies
/// beyond passes. Here every part is kept by an open task on its last image (30 images each): the
/// first part takes 30 image reads, the second reaches the limit of images, and the archive passes.
#[test]
fn the_earlier_parts_check_reads_a_bounded_number() {
    let mut parts = vec![];
    let mut images = vec![];
    for i in 0..20 {
        let pid = format!("old-{i:02}");
        let imgs: Vec<String> = (0..30).map(|k| format!("img-{i:02}-{k:02}")).collect();
        let mut v = stored(&pid, &format!("o{i}.pdf"), &hex('a'), Some("old"), false);
        v["references"]["images"] = json!(imgs);
        parts.push(v);
        for (k, img) in imgs.iter().enumerate() {
            let iv = json!({ "id": img, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": {} }] });
            images.push(if k == 29 { with_open_task(iv, None) } else { iv });
        }
    }
    let ids: Vec<String> = parts.iter().map(|p| p["id"].as_str().unwrap().to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let logged = with_type(
        without(archive("application/zip", &refs), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc" }),
    );
    let (_, mut system) = hosts(logged, parts);
    for iv in images {
        system.views.insert(iv["id"].as_str().unwrap().into(), iv);
    }
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
    assert!(gets(&system) <= 1 + 2 + 50, "two parts and 50 images: {} reads", gets(&system));
    // a part whose images carry no task is named within the limit
    let mut plain = stored("old-x", "x.pdf", &hex('a'), Some("old"), false);
    plain["references"]["images"] = json!(["img-x"]);
    let logged = with_type(
        without(archive("application/zip", &["old-x"]), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc" }),
    );
    let (_, system) = hosts(logged, vec![plain]);
    let e = check_archives(&system, &changed(&[ID])).unwrap_err();
    assert_eq!(err_id(&e), "dms.archive_earlier_parts", "{e}");
}

/// The call that writes the log, repeated with the same `next` (a lost answer), gives the same
/// answer; the close after it ends the work, and a close repeated after that meets the closed
/// archive.
#[test]
fn the_log_call_repeats_and_the_close_comes_once() {
    let n = 1001;
    let (caller, mut system) = hosts(archive("application/zip", &["p000000"]), many(n));
    system.live = true;
    let first = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    let mut p = finish("ok");
    p["next"] = first["next"].clone();
    let through = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(through["next"]["counted"], true, "{through}");
    p["next"] = through["next"].clone();
    let logged = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(logged["next"]["close"], true, "{logged}");
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap(), logged, "the same answer again");
    p["next"] = logged["next"].clone();
    let last = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(last, json!({ "id": ID, "parts": n, "bytes": n * 10 }));
    let e = finish_unpack(&caller, &system, &p, NOW).unwrap_err();
    assert_eq!(err_id(&e), "dms.unpack_closed", "{e}");
}

/// The call that ends the count of a large archive (more than 500 parts) writes no log: only the
/// deletion of the parts of earlier content it found, and it answers a `next` with `counted`. The
/// call with that `next` counts nothing and writes the log and the table of contents in one order
/// (the text hook derives the plain text in it) and answers the close; repeated with the same
/// `next` (a lost answer) it answers the same (since 0.7.0-alpha.28).
#[test]
fn the_call_that_ends_the_count_writes_no_log() {
    let n = 600;
    let mut parts = many(n);
    parts.push(stored("old-1", "x.pdf", &hex('b'), Some("old"), false));
    parts.push(stored("old-2", "y.pdf", &hex('c'), Some("old"), false));
    let (caller, mut system) = hosts(archive("application/zip", &["old-1", "old-2"]), parts);
    system.live = true;
    let mut p = finish("ok");
    p["md"] = json!("# Contents\n\n- [0.pdf](0.pdf)\n");
    let through = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(through["more"], true, "{through}");
    assert_eq!(through["counted"], n, "{through}");
    assert_eq!(through["partsDeleted"], 2, "{through}");
    assert_eq!(
        through["next"],
        json!({ "sha256": "abc", "counted": true, "parts": n, "bytes": n * 10, "deleted": 2 })
    );
    {
        let orders = system.orders.borrow();
        assert_eq!(orders.len(), 1, "the deletions only: {orders:?}");
        assert!(orders[0].as_array().unwrap().iter().all(|o| o["op"] == "delete"), "{orders:?}");
    }
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_LOG || o["op"] == "text"));

    p["next"] = through["next"].clone();
    let q0 = system.queries.borrow().len();
    let logged = finish_unpack(&caller, &system, &p, NOW).unwrap();
    let counts = system.queries.borrow()[q0..].iter().filter(|f| is_count_query(f)).count();
    assert_eq!(counts, 0, "no count query: {:?}", &system.queries.borrow()[q0..]);
    assert_eq!(
        logged,
        json!({ "id": ID, "more": true, "counted": n, "partsDeleted": 2,
                "next": { "sha256": "abc", "close": true, "parts": n, "bytes": n * 10, "at": NOW, "deleted": 2 },
                "hint": logged["hint"].clone() })
    );
    {
        let orders = system.orders.borrow();
        // the Fake records the text hook's write (`mdplain`, inside the same order at the kernel)
        // as an order of its own
        assert!(
            orders[2..]
                .iter()
                .flat_map(|o| o.as_array().unwrap())
                .all(|o| o["op"] == "text" && o["textType"] == "dms:mdplain"),
            "{orders:?}"
        );
        let ops = orders[1].as_array().unwrap();
        assert!(ops.iter().any(|o| o["type"] == UNPACK_LOG), "{ops:?}");
        assert!(
            ops.iter().any(|o| o["op"] == "text"),
            "the table of contents in the same order: {ops:?}"
        );
        assert!(!ops.iter().any(|o| o["op"] == "detach"), "{ops:?}");
    }
    assert_eq!(live_log_of(&system)["partCount"], n);
    // a lost answer: the same call again gives the same answer
    let q0 = system.queries.borrow().len();
    assert_eq!(finish_unpack(&caller, &system, &p, NOW).unwrap(), logged);
    assert_eq!(system.queries.borrow()[q0..].iter().filter(|f| is_count_query(f)).count(), 0);
    p["next"] = logged["next"].clone();
    let last = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(last, json!({ "id": ID, "parts": n, "bytes": n * 10, "partsDeleted": 2 }));
}

/// A frozen part of earlier content in a large archive stays: the call that ends the count finds
/// it, `kept` travels in `next` to the close, and the last answer names it.
#[test]
fn a_frozen_part_of_a_large_archive_is_kept_to_the_end() {
    let n = 600;
    let mut parts = many(n);
    parts.push(stored("old-f", "f.pdf", &hex('b'), Some("old"), true));
    let (caller, mut system) = hosts(archive("application/zip", &["old-f"]), parts);
    system.live = true;
    let answers = finish_through(&caller, &system, &finish("ok"));
    assert_eq!(answers.len(), 3, "count, log, close: {answers:?}");
    assert_eq!(answers[0]["next"]["counted"], true, "{}", answers[0]);
    assert_eq!(answers[0]["next"]["kept"], 1, "{}", answers[0]);
    assert_eq!(answers[1]["next"]["close"], true, "{}", answers[1]);
    assert_eq!(answers[1]["next"]["kept"], 1, "{}", answers[1]);
    assert_eq!(answers[2], json!({ "id": ID, "parts": n, "bytes": n * 10, "partsKept": 1 }));
}

/// A part of a large archive whose content is the archive's own: the call that ends the count
/// carries its path in `next` (`recursive`), and the call with that `next` notes it in the log.
#[test]
fn a_recursive_part_of_a_large_archive_lands_in_the_log() {
    let n = 600;
    let mut parts = many(n);
    parts.push(stored("self", "self.zip", "abc", Some("abc"), false));
    let (caller, mut system) = hosts(archive("application/zip", &["p000000"]), parts);
    system.live = true;
    let answers = finish_through(&caller, &system, &finish("ok"));
    assert_eq!(answers.len(), 3, "count, log, close: {answers:?}");
    assert_eq!(answers[0]["next"]["counted"], true, "{}", answers[0]);
    assert_eq!(answers[0]["next"]["recursive"], json!(["self.zip"]), "{}", answers[0]);
    assert_eq!(
        live_log_of(&system)["notes"],
        json!([{ "code": "archive.recursive", "path": "self.zip" }])
    );
}

/// The call that ends the count, repeated with the same `next` after it deleted parts of earlier
/// content (a lost answer): no error, again a `next` with `counted`, still no log; the repeat
/// deleted nothing and says so. The unpacking then ends as usual.
#[test]
fn the_call_that_ends_the_count_repeats_after_its_deletions() {
    let n = 1100;
    let (caller, mut system) = hosts(archive("application/zip", &["p000000"]), many(n));
    system.live = true;
    let first = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap();
    assert_eq!(first["next"]["parts"], 1000, "{first}");
    // a part of earlier content turns up before the call that ends the count
    let old = stored("old-1", "x.pdf", &hex('b'), Some("old"), false);
    system.views.insert("old-1".into(), old.clone());
    system.query_items.push(old);
    let mut p = finish("ok");
    p["next"] = first["next"].clone();
    let through = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(through["next"]["counted"], true, "{through}");
    assert_eq!(through["partsDeleted"], 1, "{through}");
    assert!(crate::blocked::deleted_ids(&system.ops()).contains(&"old-1".to_string()));
    let again = finish_unpack(&caller, &system, &p, NOW).unwrap();
    assert_eq!(again["next"]["counted"], true, "{again}");
    assert_eq!(again["next"]["parts"], n, "{again}");
    assert_eq!(again.get("partsDeleted"), None, "only what the repeat deleted: {again}");
    assert!(!system.ops().iter().any(|o| o["type"] == UNPACK_LOG), "no log yet");
    p["next"] = again["next"].clone();
    let rest = finish_through(&caller, &system, &p);
    assert_eq!(rest.last().unwrap(), &json!({ "id": ID, "parts": n, "bytes": n * 10 }));
}

/// The values of the log of `ID` as the live state holds them, the work type still attached or not.
fn live_log_of(system: &Fake) -> Value {
    let v = crate::Host::get(system, ID).unwrap();
    v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["type"] == UNPACK_LOG)
        .map(|p| p["attributes"].clone())
        .unwrap_or_else(|| panic!("no log: {v}"))
}

/// A kernel that answers `next` for a full last page: the call after it finds no new part. That
/// call writes the log itself, so no two answers in a row carry the same `counted` without a
/// close, and the unpacking ends (1,000 and 2,000 parts: a multiple of a counting call).
#[test]
fn an_empty_last_page_still_ends_with_a_close() {
    for (n, calls) in [(1000, 3), (2000, 4), (1500, 4)] {
        let (caller, mut system) = hosts(archive("application/zip", &["p000000"]), many(n));
        system.live = true;
        system.next_on_full_page = true;
        let answers = finish_through(&caller, &system, &finish("ok"));
        assert_eq!(answers.len(), calls, "{n}: {answers:?}");
        assert_eq!(answers.last().unwrap(), &json!({ "id": ID, "parts": n, "bytes": n * 10 }), "{n}");
        assert!(answers.iter().any(|a| a["next"]["close"] == true), "{n}: {answers:?}");
        for w in answers.windows(2) {
            if w[1]["more"] == true && w[1]["counted"] == w[0]["counted"] {
                assert_eq!(w[1]["next"]["close"], true, "{n}: a stall without close: {answers:?}");
            }
        }
        let logs = system.ops().into_iter().filter(|o| o["type"] == UNPACK_LOG).count();
        assert_eq!(logs, 1, "{n}");
    }
}

/// A close is bound to the log of its run: a log of other content, a log whose count or time
/// differs from `next`, or a `next` without `at` is refused; new content of the archive is refused
/// as for every call.
#[test]
fn a_close_needs_the_log_of_its_run() {
    let log = json!({ "sha256": "abc", "partCount": 600, "byteCount": 6000, "at": NOW });
    let next = json!({ "sha256": "abc", "close": true, "parts": 600, "bytes": 6000, "at": NOW });
    let close = |view: Value, next: &Value| {
        let (caller, system) = hosts(view, vec![]);
        let mut p = finish("ok");
        p["next"] = next.clone();
        let out = finish_unpack(&caller, &system, &p, NOW);
        (out, system.ops())
    };
    // the log of this run: through
    let (out, ops) = close(with_type(archive("application/zip", &[]), UNPACK_LOG, log.clone()), &next);
    assert_eq!(out.unwrap()["parts"], 600);
    assert_eq!(ops.len(), 1);
    // the kernel gives the stored time back in its own spelling: still the log of this run
    let z = NOW.strip_suffix('Z').expect("NOW is a UTC time with Z");
    for spelled in [format!("{z}+00:00"), format!("{z}.000+00:00"), format!("{z}.000Z")] {
        let mut kernel_log = log.clone();
        kernel_log["at"] = json!(spelled);
        let (out, ops) = close(with_type(archive("application/zip", &[]), UNPACK_LOG, kernel_log), &next);
        assert_eq!(out.unwrap()["parts"], 600, "{spelled}");
        assert_eq!(ops.len(), 1);
    }
    // another instant in the kernel's spelling, and fractions that differ: refused
    for (logged, at) in [
        (format!("{z}+00:00"), "2026-12-02T22:00:00Z".to_string()),
        (format!("{z}.5+00:00"), format!("{z}.25Z")),
        (format!("{z}+01:00"), NOW.to_string()),
    ] {
        let mut kernel_log = log.clone();
        kernel_log["at"] = json!(logged);
        let mut n = next.clone();
        n["at"] = json!(at);
        let (out, ops) = close(with_type(archive("application/zip", &[]), UNPACK_LOG, kernel_log), &n);
        assert_eq!(err_id(&out.unwrap_err()), "dms.bad_params", "{logged} {at}");
        assert!(ops.is_empty());
    }
    // equal fractions in other spellings: through
    let mut kernel_log = log.clone();
    kernel_log["at"] = json!(format!("{z}.500+00:00"));
    let mut n = next.clone();
    n["at"] = json!(format!("{z}.5Z"));
    let (out, _) = close(with_type(archive("application/zip", &[]), UNPACK_LOG, kernel_log), &n);
    assert_eq!(out.unwrap()["parts"], 600);
    // a log of other content
    let mut other = log.clone();
    other["sha256"] = json!("old");
    let (out, ops) = close(with_type(archive("application/zip", &[]), UNPACK_LOG, other), &next);
    assert_eq!(err_id(&out.unwrap_err()), "dms.bad_params");
    assert!(ops.is_empty());
    // parts, bytes or time that differ, or no time
    for (k, v) in [
        ("parts", json!(601)),
        ("bytes", json!(1)),
        ("at", json!("2026-12-02T22:00:00Z")),
        ("at", Value::Null),
    ] {
        let mut n = next.clone();
        n[k] = v.clone();
        let (out, ops) = close(with_type(archive("application/zip", &[]), UNPACK_LOG, log.clone()), &n);
        assert_eq!(err_id(&out.unwrap_err()), "dms.bad_params", "{k} {v}");
        assert!(ops.is_empty());
    }
    // the archive's content changed since: refused before the close
    let mut changed_content = with_type(archive("application/zip", &[]), UNPACK_LOG, log.clone());
    changed_content["content"]["sha256"] = json!("xyz");
    changed_content = with_type(changed_content, UNPACK_PENDING, json!({ "sha256": "xyz" }));
    let (out, ops) = close(changed_content, &next);
    assert_eq!(err_id(&out.unwrap_err()), "dms.content_changed");
    assert!(ops.is_empty());
}

/// A part of earlier content whose view cuts its images short (`referencesTruncated: ["images"]`)
/// is not paged further: it passes.
#[test]
fn a_part_with_images_cut_short_passes() {
    let mut part = stored("old-x", "x.pdf", &hex('a'), Some("old"), false);
    part["references"]["images"] = json!(["img-x"]);
    part["referencesTruncated"] = json!(["images"]);
    let logged = with_type(
        without(archive("application/zip", &["old-x"]), UNPACK_PENDING),
        UNPACK_LOG,
        json!({ "sha256": "abc" }),
    );
    let (_, system) = hosts(logged, vec![part]);
    assert_eq!(check_archives(&system, &changed(&[ID])).unwrap(), json!({ "checked": 1 }));
}

/// An archive in a protected room: the unpacker's questions answer no under the protection, and
/// `addParts` and `finishUnpack` answer the kernel's `room.protected` (the protecting room) instead
/// of `rights.denied`, so that the unpacker lays the archive aside; nothing is written. Without the
/// protection the refusal stays `rights.denied`.
#[test]
fn unpacking_in_a_protected_room_answers_room_protected() {
    for keep in [0, 1] {
        let (mut caller, mut system) = hosts(archive("application/zip", &[]), vec![]);
        caller.may_on.remove(keep);
        system.protected = vec![("room-a".into(), "room-top".into())];
        caller.protected = system.protected.clone();
        let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
        if keep == 1 {
            // without `derive`: it stays granted in a protected room, so the refusal is real
            assert_eq!(err_id(&e), "rights.denied", "{e}");
            continue;
        }
        assert_eq!(err_id(&e), "room.protected", "{e}");
        let v: Value = serde_json::from_str(&e).unwrap();
        assert_eq!(v["params"]["room"], "room-top", "{e}");
        assert_eq!(v["params"]["art"], "write", "{e}");
        let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
        assert_eq!(err_id(&e), "room.protected", "{e}");
        assert!(system.ops().is_empty() && caller.ops().is_empty());
        system.protected.clear();
        caller.protected.clear();
        let e = finish_unpack(&caller, &system, &finish("ok"), NOW).unwrap_err();
        assert_eq!(err_id(&e), "rights.denied", "{e}");
    }
}

/// A write-protected archive (kernel 0.13.0-beta.7, `protectedBy` on its view), such as one deep in
/// a tree whose own placement lies only in the protected room while its whole also lies in a free
/// one: `addParts` answers `room.protected` naming `protectedBy`, not `rights.denied`, and writes
/// nothing. Without `protectedBy` the free room keeps the refusal a real one.
#[test]
fn unpacking_a_write_protected_archive_answers_room_protected() {
    for marked in [true, false] {
        let mut view = archive("application/zip", &[]);
        view["rooms"] = json!(["room-a", "room-b"]);
        if marked {
            view["protectedBy"] = json!("room-a");
        }
        let (mut caller, mut system) = hosts(view, vec![]);
        caller.may_on.remove(0);
        system.protected = vec![("room-a".into(), "room-a".into())];
        caller.protected = system.protected.clone();
        let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
        assert!(system.ops().is_empty());
        if !marked {
            assert_eq!(err_id(&e), "rights.denied", "{e}");
            continue;
        }
        let v: Value = serde_json::from_str(&e).unwrap();
        assert_eq!(
            (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
            (Some("room.protected"), Some("room-a"), Some("write")),
            "{e}"
        );
    }
}

/// An archive in a protected and a free room: the parts are created in the free room (the kernel
/// lists them in every room of the archive), whichever comes first in the kernel's order of its
/// rooms (which follows the rooms' ids). Up to 0.8.0-alpha.5 they were created in the first room,
/// and the kernel refused the create there with `room.protected`. Every room protected: the first
/// check answers (`room.protected`, art `write`). Loose parts below the fourth level lie in every
/// room of the outermost archive: one protected room refuses an upload (`room.protected`, art
/// `place`) before anything is written, while a query only still answers `needsUpload`.
#[test]
fn parts_go_into_the_free_room_of_an_archive_in_a_protected_and_a_free_room() {
    let mut view = archive("application/zip", &[]);
    view["rooms"] = json!(["room-a", "room-b"]);
    let (caller, mut system) = hosts(view, vec![]);
    system.protected = vec![("room-a".into(), "room-top".into())];
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    let creates: Vec<Value> = system.ops().into_iter().filter(|o| o["op"] == "create").collect();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert_eq!(creates[0]["room"], "room-b", "{creates:?}");
    // every room protected: the kernel answers no to the work type's write, the first check
    let mut view = archive("application/zip", &[]);
    view["rooms"] = json!(["room-a", "room-b"]);
    let (mut caller, mut system) = hosts(view, vec![]);
    caller.may_on.remove(0);
    system.protected = vec![("room-a".into(), "room-top".into()), ("room-b".into(), "room-b".into())];
    caller.protected = system.protected.clone();
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["art"].as_str()),
        (Some("room.protected"), Some("write")),
        "{e}"
    );
    assert!(system.ops().is_empty());
    // loose parts below the fourth level: one protected room of the outermost archive
    let (caller, system) = hosts(inside("a3"), vec![]);
    let mut system = nested(system, &["a3", "a2", "a1", "top"], &["room-t1", "room-t2"]);
    system.protected = vec![("room-t2".into(), "room-t2".into())];
    let e = add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap_err();
    assert_eq!(e, crate::protection::protected_error("room-t2", "place"));
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    // a query creates nothing and asks nothing: answered as before
    let out = add_parts(&caller, &system, &params(vec![query("a.pdf", &hex('1'))]), NOW).unwrap();
    assert_eq!(out, json!({ "parts": [ { "path": "a.pdf", "needsUpload": true } ] }));
    // both rooms free again: created in the first, placed in the other
    system.protected.clear();
    add_parts(&caller, &system, &params(vec![part("a.pdf", 1)]), NOW).unwrap();
    let create = system.ops().into_iter().find(|o| o["op"] == "create").unwrap();
    assert_eq!(create["room"], "room-t1");
}
