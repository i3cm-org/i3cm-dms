use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::on_content;

pub fn view(hash: Option<&str>, media: &str, texts: &[&str], images: &[&str], rendition: bool) -> Value {
    let mut types = vec![json!({ "type": "dms:Document", "implied": false })];
    if rendition {
        types.push(json!({ "type": "dms:Rendition", "implied": false }));
    }
    let mut refs = json!({});
    if !images.is_empty() {
        refs["images"] = json!(images);
    }
    json!({
        "id": ID,
        "types": types,
        "parts": [ { "type": "dms:Document", "attributes": { "title": "Invoice", "contentHash": hash } } ],
        "content": { "sha256": "bbbb", "mediaType": media, "size": 10, "filename": "a.pdf" },
        "texts": texts,
        "references": refs,
    })
}

const RR: &str = "dms:RenderRecord";
const UR: &str = "dms:UnpackRecord";
const RREC: &str = "rrec-1";
const UREC: &str = "urec-1";
const TOP: &str = "00000000-0000-0000-0000-0000000000aa";

/// A record of `type_` for document `document`.
/// The record's work is on earlier content (`inputSha256` `aaaa`; the document's is `bbbb`) unless
/// `attrs` names it.
fn record(type_: &str, id: &str, document: &str, attrs: Value) -> Value {
    let mut a = attrs;
    a["documentId"] = json!(document);
    if a.get("inputSha256").is_none() {
        a["inputSha256"] = json!("aaaa");
    }
    json!({ "id": id, "_version": 3, "types": [ { "type": type_ } ], "parts": [ { "type": type_, "attributes": a } ], "references": { "document": [document] } })
}

/// The carrier with these records (found by `documentId`).
fn with_records(mut f: Fake, records: Vec<Value>) -> Fake {
    for r in records {
        f.views.insert(r["id"].as_str().unwrap().into(), r.clone());
        f.query_items.push(r);
    }
    // the read model: orders are applied, after-hooks run
    f.live = super::fake::read_model();
    f
}

/// The rendering record of `ID`, in step with a PDF without `md`.
fn rrec() -> Value {
    record(
        RR,
        RREC,
        ID,
        json!({ "mediaType": "application/pdf", "hasMd": false, "mdTries": 0 }),
    )
}

/// The mark of new content its records have not caught up with, set on the document.
fn mark(media: &str) -> Value {
    json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": media } } })
}

/// No operation of the hook writes or deletes a record that was there before.
fn no_record_written(ops: &[Value]) {
    for o in ops {
        assert!(o["id"] != RREC && o["id"] != UREC && o["id"] != "rrec-2", "a record written: {o}");
    }
}

fn run(f: &Fake) -> Value {
    on_content(
        f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
    )
    .unwrap()
}

#[test]
fn first_content_creates_the_record_and_writes_no_hash() {
    let f = Fake::new(view(None, "Application/PDF; v=1", &[], &[], false));
    let out = run(&f);
    assert_eq!(out["changed"], true);
    assert_eq!(out["replaced"], false);
    assert_eq!(out["records"], json!(["render"]));
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-rr-00000000-0000-0000-0000-000000000001", "room": "dms-work", "types": { RR: { "inputSha256": "bbbb", "documentId": ID, "mediaType": "application/pdf", "hasMd": false, "mdTries": 0 } } }),
            json!({ "op": "link", "reference": "dms:RenderRecord.document", "from": "dms-rr-00000000-0000-0000-0000-000000000001", "to": ID }),
        ]
    );
}

/// The kernel runs the hook on every content write, also of the same bytes: a record whose
/// `inputSha256` is the content's hash starts nothing again, and nothing is written (the hook chain
/// ends). Only another media type for the same bytes starts the rendering again: `md` ends and the
/// document is marked (the record catches up later).
#[test]
fn the_same_bytes_written_again_start_nothing() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let same = |media: &str, attrs: Value| {
        let mut a = attrs;
        a["inputSha256"] = json!("bbbb");
        with_records(
            Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &["i1"], true)),
            vec![record(RR, RREC, ID, {
                a["mediaType"] = json!(media);
                a
            })],
        )
    };
    let f = same("application/pdf", json!({ "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }));
    let out = run(&f);
    assert_eq!((out["changed"].clone(), out["reason"].clone()), (json!(false), json!("in step")));
    assert!(f.orders.borrow().is_empty(), "the hook chain must end");
    // the same bytes as another media type: the rendering starts again, md goes
    let f = same("image/png", json!({ "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }));
    let out = run(&f);
    assert_eq!(
        (out["replaced"].clone(), out["mediaTypeChanged"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(
        f.ops(),
        vec![
            mark("application/pdf"),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
        ]
    );
    // an unpacking record with the same hash: nothing
    let f = with_records(
        Fake::new(view(None, "application/zip", &[], &[], false)),
        vec![record(UR, UREC, ID, json!({ "inputSha256": "bbbb", "unpackOutcome": "ok" }))],
    );
    assert_eq!(run(&f)["changed"], false);
}

/// What the module cannot tell: a record without `inputSha256` (made before the content, or of an
/// earlier version before the upgrade filled it) is left as it is (the next result fills it); a
/// document without any record keeps its `md` (the kernel does not pass the earlier hash to the
/// hook).
#[test]
fn unknown_earlier_content_keeps_the_work() {
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md"], &[], false)),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "inputSha256": null, "mediaType": "application/pdf", "hasMd": true }),
        )],
    );
    let out = run(&f);
    assert_eq!(out["changed"], false, "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    let f = with_records(
        Fake::new(view(None, "application/zip", &[], &[], false)),
        vec![record(UR, UREC, ID, json!({ "inputSha256": null }))],
    );
    run(&f);
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // no record: md kept, the record created with md
    let f = Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &["i1"], false));
    super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    assert!(f.ops().iter().all(|o| o["op"] != "text" && o["op"] != "delete"), "{:?}", f.ops());
    assert_eq!(f.ops()[0]["types"][RR]["hasMd"], true);
    // no hash is written on any way
    assert!(!f.ops().iter().any(|o| o["types"]["dms:Document"].get("contentHash").is_some()));
}

/// The records come first, before any early exit: a document of a type a tool family handles
/// gets a rendering record when it has none, an archive an unpacking record. A second one is left
/// to the operations (a drone may hold its lock), which delete it.
#[test]
fn a_missing_record_is_created_whatever_the_hash_and_a_second_one_left_alone() {
    let f = Fake::new(view(Some("sha256:bbbb"), "application/pdf", &["dms:md"], &[], false));
    let out = run(&f);
    assert_eq!(out["records"], json!(["render"]));
    let ops = f.ops();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0]["types"][RR]["hasMd"], true, "md is there");

    let second = record(RR, "rrec-2", ID, json!({ "mediaType": "application/pdf", "hasMd": false }));
    let f = with_records(
        Fake::new(view(Some("mailv2:x"), "application/pdf", &[], &[], false)),
        vec![rrec(), second],
    );
    run(&f);
    assert!(f.ops().is_empty(), "{:?}", f.ops());

    // a mail gets no record; a type no family handles neither
    for media in ["message/rfc822", "application/x-unknown"] {
        let f = Fake::new(view(None, media, &[], &[], false));
        run(&f);
        assert!(f.ops().iter().all(|o| o["op"] != "create"), "{media}");
    }
}

/// New content (another hash than the record's): `md` ends, the document is marked with the new
/// media type (`contentPending`) and the record left as it is (the next operation on it resets it),
/// what earlier versions attached goes. The images of the earlier `md` go with it (derived from the
/// earlier content).
#[test]
fn replaced_content_ends_texts_and_rendition_and_marks_the_document() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &["i1", "i2"], true))
            .with("i1", image("i1", false))
            .with("i2", image("i2", false)),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }),
        )],
    );
    let out = run(&f);
    assert_eq!(out["replaced"], true);
    assert_eq!(
        f.ops(),
        vec![
            mark("application/pdf"),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "delete", "id": "i2" }),
            json!({ "op": "detach", "id": ID, "type": "dms:Rendition" }),
        ]
    );
    assert_eq!(
        (out["imagesDeleted"].clone(), out["pending"].clone()),
        (json!(2), json!("application/pdf"))
    );
    assert_eq!(f.orders.borrow().len(), 1, "one order call");
}

#[test]
fn replaced_content_ends_only_present_texts_and_keeps_mail_texts() {
    let f = with_records(
        Fake::new(view(None, "text/plain", &["dms:txt", "dms:mdplain"], &[], false)),
        vec![record(RR, RREC, ID, json!({ "mediaType": "text/plain", "hasMd": false }))],
    );
    run(&f);
    let ops = f.ops();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0], mark("text/plain"));
    assert_eq!(
        ops[1],
        json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null })
    );
}

/// A 7z archive is an archive like ZIP or tar (dms knows archives by their media type only): new
/// content of that type gets an unpacking record.
#[test]
fn a_7z_archive_gets_its_unpacking_work() {
    let f = with_records(Fake::new(view(None, "application/x-7z-compressed", &[], &[], false)), vec![rrec()]);
    let out = run(&f);
    assert_eq!(out["records"], json!(["unpack"]));
    let ops = f.ops();
    assert!(ops.contains(&mark("application/x-7z-compressed")));
    assert!(ops.contains(&pending("bbbb")), "{ops:?}");
    assert!(
        !ops.iter().any(|o| o["op"] == "create" && o["types"].get(UR).is_some()),
        "no unpacking record: {ops:?}"
    );
}

/// The work type for the content `sha` of `ID`.
fn pending(sha: &str) -> Value {
    json!({ "op": "attach", "id": ID, "type": "dms:UnpackPending", "values": { "sha256": sha } })
}

/// New content of another kind: an archive now, it gets its unpacking work; the rendering record
/// of the kind the document no longer has stays until it catches up, which deletes it.
#[test]
fn replaced_content_of_another_kind_attaches_the_work() {
    let f = with_records(Fake::new(view(None, "application/zip", &[], &[], false)), vec![rrec()]);
    let out = run(&f);
    assert_eq!(out["records"], json!(["unpack"]));
    let ops = f.ops();
    no_record_written(&ops);
    assert!(ops.contains(&mark("application/zip")));
    assert!(ops.contains(&pending("bbbb")), "{ops:?}");
}

#[test]
fn mails_are_left_alone() {
    let f = Fake::new(view(None, "message/rfc822", &["dms:md"], &[], false));
    assert_eq!(run(&f)["changed"], false);
    let f = Fake::new(view(Some("sha256:aaaa"), "Message/RFC822", &["dms:md"], &[], false));
    assert_eq!(run(&f)["changed"], false);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn hash_of_another_method_is_kept() {
    let f = with_records(
        Fake::new(view(Some("mailv2:cccc"), "application/pdf", &["dms:md"], &["i1"], true)),
        vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    assert_eq!(run(&f)["reason"], "hash of another method");
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn without_content_nothing_happens() {
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["content"] = Value::Null;
    let f = Fake::new(v);
    assert_eq!(run(&f)["changed"], false);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn missing_id_is_an_error() {
    let f = Fake::new(view(None, "application/pdf", &[], &[], false));
    let e = on_content(&f, &json!({})).unwrap_err();
    assert!(e.contains("dms.bad_params"));
}

/// The link to the original ends only when the hash really differs.
#[test]
fn replaced_content_ends_the_link_to_the_original() {
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["references"]["duplicateOf"] = json!(["orig"]);
    let f = with_records(Fake::new(v.clone()), vec![rrec()]);
    run(&f);
    assert!(f.ops().contains(&json!({ "op": "unlink", "id": ID, "end": "duplicateOf" })));
    let mut same = rrec();
    same["parts"][0]["attributes"]["inputSha256"] = json!("bbbb");
    let f = with_records(Fake::new(v), vec![same]);
    run(&f);
    assert!(f.ops().is_empty());
}

/// New content of an archive: its parts stay (the next unpacking keeps the unchanged ones and
/// deletes the others), its record is left to catch up (reset with the new hash and the next run by
/// the next unpacking), the document is marked; what earlier versions attached goes.
#[test]
fn replaced_archive_keeps_its_parts_for_the_next_unpacking() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let mut v = view(None, "application/zip", &["dms:md", "dms:mdplain"], &[], false);
    v["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "dms:UnpackAttempt", "implied": false }));
    v["references"]["parts"] = json!(["p1", "p2"]);
    v["parts"][0]["attributes"]["unpackState"] = json!("started");
    let f = with_records(
        Fake::new(v).with("p1", part_view("p1", ID)).with("p2", part_view("p2", ID)),
        vec![record(
            UR,
            UREC,
            ID,
            json!({ "unpackOutcome": "ok", "unpackParts": 2, "unpackTries": 1, "unpackRun": 1 }),
        )],
    );
    let out = run(&f);
    assert_eq!(out["parts"], "reconciledByUnpacking");
    let ops = f.ops();
    assert!(ops.iter().all(|o| o["op"] != "delete"), "no part deleted in the hook: {ops:?}");
    assert!(ops.contains(&json!({ "op": "detach", "id": ID, "type": "dms:UnpackAttempt" })));
    assert!(ops.contains(&json!({ "op": "update", "id": ID, "types": { "dms:Document": { "unpackState": null } } })));
    no_record_written(&ops);
    assert_eq!(ops[0], mark("application/zip"));
    assert_eq!(f.orders.borrow().len(), 1, "one order");
}

/// An archive with parts whose new content is no archive: no unpacking will reconcile the parts.
/// The hook leaves the record alone and marks the document; the record catches up when the
/// rendering does ([`crate::records::catch_up`]: `stale` with parts, deleted without).
#[test]
fn parts_of_an_archive_that_is_none_any_more_wait_for_a_clerk() {
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["references"]["parts"] = json!(["p1"]);
    let f = with_records(
        Fake::new(v).with("p1", part_view("p1", ID)),
        vec![record(UR, UREC, ID, json!({ "unpackOutcome": "ok" }))],
    );
    let out = run(&f);
    assert_eq!(out["parts"], "stale");
    no_record_written(&f.ops());
    assert!(f.ops().contains(&mark("application/pdf")));
}

/// An archive inside another gets its own work at once, whatever the state of the outer one.
#[test]
fn an_archive_inside_another_gets_its_work_at_once() {
    for outer in [None, Some("partial"), Some("ok"), Some("failed")] {
        let mut attrs = json!({});
        if let Some(o) = outer {
            attrs["unpackOutcome"] = json!(o);
        }
        let mut v = view(None, "application/zip", &[], &[], false);
        v["references"]["container"] = json!([TOP]);
        let f = with_records(Fake::new(v), vec![record(UR, "urec-top", TOP, attrs.clone())]);
        run(&f);
        assert!(f.ops().contains(&pending("bbbb")), "{outer:?}: {:?}", f.ops());
        assert!(f.ops().iter().all(|o| !o.to_string().contains("waiting")));
    }
}

/// A part of `container` without parts of its own.
fn part_view(id: &str, container: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": { "container": [container], "parts": [] } })
}

/// A renderer or unpacker holding the lock on the record (any write of the record fails with
/// `lock.held`): the new content goes through, as the hook and the hooks it runs (ending `md` runs
/// the text hook) write no record that was there before.
#[test]
fn an_upload_while_a_lock_is_held_succeeds() {
    let locked = || crate::error("lock.held", "locked", json!({ "id": RREC }));
    let mut f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md"], &[], true)),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 }),
        )],
    );
    f.fail_at = Some((RREC.into(), locked()));
    let out = super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    assert_eq!(
        (out["replaced"].clone(), out["pending"].clone()),
        (json!(true), json!("application/pdf"))
    );
    no_record_written(&f.ops());
    // the archive alike, with its parts
    let mut v = view(None, "application/zip", &["dms:md"], &[], false);
    v["references"]["parts"] = json!(["p1"]);
    let mut f = with_records(
        Fake::new(v).with("p1", part_view("p1", ID)),
        vec![record(UR, UREC, ID, json!({ "unpackOutcome": "partial", "unpackRun": 1 }))],
    );
    f.fail_at = Some((UREC.into(), crate::error("lock.held", "locked", json!({ "id": UREC }))));
    let out = super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    assert_eq!(out["parts"], "reconciledByUnpacking");
    no_record_written(&f.ops());
}

/// New content at a record after docling: the record, read by the next operation, is reset with the
/// docling fields and the backlog mark emptied with the rest of the attempt.
#[test]
fn replaced_content_empties_the_docling_fields() {
    let rec = record(
        RR,
        RREC,
        ID,
        json!({ "mediaType": "application/pdf", "hasMd": true, "mdStage": "ocr", "mdOutcome": "ok",
                "doclingOutcome": "failed", "doclingTries": 2, "doclingBacklog": true, "doclingNote": "docling 2.1: timeout" }),
    );
    let reset = crate::records::catch_up_values(&rec, RR, &view(None, "application/pdf", &[], &[], false), false);
    for field in ["doclingOutcome", "doclingTries", "doclingBacklog", "doclingNote"] {
        assert!(reset.get(field).is_some_and(Value::is_null), "{field}: {reset:?}");
    }
    assert_eq!(reset["inputSha256"], "bbbb");
}

fn run_on(f: &Fake, id: &str) -> Result<Value, String> {
    on_content(
        f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": id, "op": "onContent" }),
    )
}

/// All orders and hooks of one call share one namespace of local names: an order that writes the
/// content of two documents runs this hook twice in the same call, and each new record has a name
/// of its own.
#[test]
fn two_contents_in_one_call_create_their_records_under_their_own_names() {
    let other = "00000000-0000-0000-0000-000000000002";
    let mut second = view(None, "application/pdf", &[], &[], false);
    second["id"] = json!(other);
    let f = Fake::new(view(None, "application/pdf", &[], &[], false)).with(other, second);
    super::fake::atomically(&[&f], || {
        run_on(&f, ID)?;
        run_on(&f, other)
    })
    .unwrap();
    let refs: Vec<Value> = f.ops().iter().filter(|o| o["op"] == "create").map(|o| o["ref"].clone()).collect();
    assert_eq!(refs, vec![json!(format!("dms-rr-{ID}")), json!(format!("dms-rr-{other}"))]);
}

/// Ending `md` runs the hook on `md` within the same order, which ends `mdplain`: the content hook
/// ends only `md`, and the call goes through.
#[test]
fn replaced_content_of_a_document_with_md_ends_only_md_in_the_call() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &[], false)),
        vec![rrec()],
    );
    super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    let texts: Vec<Value> = f.ops().into_iter().filter(|o| o["op"] == "text").collect();
    assert_eq!(
        texts,
        vec![json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null })]
    );
    // a document with mdplain only (a plain text) ends that
    let f = with_records(
        Fake::new(view(None, "text/plain", &["dms:mdplain"], &[], false)),
        vec![record(RR, RREC, ID, json!({ "mediaType": "text/plain", "hasMd": false }))],
    );
    super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    assert!(
        f.ops()
            .contains(&json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null }))
    );
}

/// A rendered document (`hasMd`) gets new content that can be rendered: its `md` ends, and the
/// mark puts its record onto the work list for the new bytes, as for a document never rendered.
#[test]
fn a_rendered_document_with_new_renderable_content_is_rendered_again() {
    // expectations of the operation's own ops, before the hooks they run
    let _off = super::fake::without_read_model();
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &[], false)),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1 }),
        )],
    );
    let out = super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    assert_eq!(out["replaced"], true, "{out}");
    let ops = f.ops();
    assert!(ops.contains(&mark("application/pdf")), "{ops:?}");
    no_record_written(&ops);
    assert!(ops.contains(&json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null })));
    let mut marked = record(
        RR,
        RREC,
        ID,
        json!({ "mediaType": "application/pdf", "hasMd": true, "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1 }),
    );
    marked["parts"][0]["attributes"]["document.contentPending"] = json!("application/pdf");
    assert!(super::filters::record_in("needsMdTextLayer", &marked["parts"][0]["attributes"]));
}

/// A record of an earlier version (no `inputSha256`) and new content before `upgradeStock` ran:
/// the document's deprecated `contentHash` names the content that version worked on, so other
/// bytes are new content; the same bytes, or no `contentHash`, leave the record to be filled by the
/// next result.
#[test]
fn a_record_of_an_earlier_version_tells_new_content_by_the_old_content_hash() {
    let old = || {
        record(
            RR,
            RREC,
            ID,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 1, "inputSha256": null }),
        )
    };
    let f = with_records(
        Fake::new(view(Some("sha256:aaaa"), "application/pdf", &["dms:md"], &["i1"], false)).with("i1", image("i1", false)),
        vec![old()],
    );
    let out = run(&f);
    assert_eq!(out["replaced"], true, "{out}");
    let ops = f.ops();
    assert!(ops.contains(&mark("application/pdf")), "{ops:?}");
    no_record_written(&ops);
    assert!(ops.contains(&json!({ "op": "delete", "id": "i1" })));
    assert!(ops.contains(&json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null })));
    for hash in [Some("sha256:BBBB"), None] {
        let f = with_records(Fake::new(view(hash, "application/pdf", &["dms:md"], &["i1"], false)), vec![old()]);
        let out = run(&f);
        assert!(out["replaced"] != true, "{hash:?}: {out}");
        assert!(f.ops().is_empty(), "{hash:?}: {:?}", f.ops());
    }
}

/// An archive with parts whose new content is no archive, without an unpacking record: the parts
/// stay for a clerk's `retry`; no record is created since 0.7.0.
#[test]
fn parts_of_content_that_is_no_archive_wait_for_a_clerk_without_a_record() {
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["references"]["parts"] = json!(["p1"]);
    let f = with_records(Fake::new(v.clone()).with("p1", part_view("p1", ID)), vec![rrec()]);
    let out = run(&f);
    assert_eq!(
        (out["parts"].clone(), out["replaced"].clone()),
        (json!("stale"), json!(true)),
        "{out}"
    );
    assert!(
        f.ops().iter().all(|o| o["op"] != "create" || o["types"].get(UR).is_none()),
        "{:?}",
        f.ops()
    );
    assert!(f.ops().iter().all(|o| o["op"] != "delete"), "{:?}", f.ops());
}

fn image(id: &str, frozen: bool) -> Value {
    json!({ "id": id, "frozen": frozen, "types": [{ "type": "dms:Image" }], "references": { "of": [ID] } })
}

/// A frozen image of the earlier `md` cannot be deleted: kept and counted (`imagesKept`), and the
/// new content goes through.
#[test]
fn a_frozen_image_is_kept_when_the_content_is_replaced() {
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md"], &["i1", "i2"], false))
            .with("i1", image("i1", true))
            .with("i2", image("i2", false)),
        vec![rrec()],
    );
    let out = run(&f);
    assert_eq!(
        (out["imagesDeleted"].clone(), out["imagesKept"].clone()),
        (json!(1), json!(1)),
        "{out}"
    );
    let ops = f.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": "i2" })) && !ops.contains(&json!({ "op": "delete", "id": "i1" })));
}

/// `guardDocument`: the mark of new content is the module's. Anyone else who gives it, set or
/// emptied, on `update` or `create`, is refused; other attributes pass; the carriers pass; a
/// caller who may neither read nor write the document is left to the kernel.
#[test]
fn only_the_carriers_set_or_empty_the_mark() {
    use crate::guard_document;
    let carriers = ["acct-dms-system".to_string(), "acct-dms-rooms".to_string()];
    let writer = Fake {
        me: "acct-clerk".into(),
        may: vec!["read@dms:Document".into(), "write@dms:Document".into()],
        ..Fake::default()
    };
    let system = Fake::new(view(None, "application/pdf", &[], &[], false));
    let update = |values: Value| json!({ "phase": "before", "on": "update", "type": "dms:Document", "id": ID, "op": { "op": "update", "id": ID, "types": { "dms:Document": values } } });
    for v in [json!("application/pdf"), Value::Null] {
        let e = guard_document(&writer, &system, &carriers, &update(json!({ "contentPending": v }))).unwrap_err();
        assert!(
            e.contains("\"dms.document_managed\"") && e.contains("\"what\":\"contentPending\"") && e.contains("\"status\":409"),
            "{e}"
        );
    }
    assert!(guard_document(&writer, &system, &carriers, &update(json!({ "title": "T" }))).is_ok());
    let create = json!({ "phase": "before", "on": "create", "type": "dms:Document",
        "op": { "op": "create", "ref": "d", "room": "r", "types": { "dms:Document": { "title": "T", "contentPending": "x" } } } });
    assert!(guard_document(&writer, &system, &carriers, &create).is_err());
    for me in carriers.iter() {
        let carrier = Fake {
            me: me.clone(),
            ..Fake::default()
        };
        assert!(guard_document(&carrier, &system, &carriers, &update(json!({ "contentPending": null }))).is_ok());
        assert!(guard_document(&carrier, &system, &carriers, &create).is_ok());
    }
    let blind = Fake {
        me: "acct-x".into(),
        ..Fake::default()
    };
    assert!(guard_document(&blind, &system, &carriers, &update(json!({ "contentPending": null }))).is_ok());
    // declared as a before hook on create and update, dispatched by the component
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "guardDocument", hookOnly: true, impersonates: ["system", "rooms", "facets"] },"#));
    for on in ["create", "update"] {
        assert!(flat.contains(&format!(
            r#"{{ type: "dms:Document", on: "{on}", phase: "before", op: "guardDocument" }}"#
        )));
    }
    assert!(include_str!("../../../component/src/lib.rs").contains("\"guardDocument\" =>"));
}

/// A mark that stands follows the current media type, also when the content is that of the records
/// again (earlier content back before they caught up: what was derived from them is ended, so they
/// are reset all the same); a mark without records is emptied.
#[test]
fn a_standing_mark_follows_the_current_content() {
    let _off = super::fake::without_read_model();
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["parts"][0]["attributes"]["contentPending"] = json!("image/png");
    let f = with_records(
        Fake::new(v.clone()),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "inputSha256": "bbbb", "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }),
        )],
    );
    let out = run(&f);
    assert_eq!(out["pending"], "application/pdf", "{out}");
    assert_eq!(f.ops(), vec![mark("application/pdf")]);
    no_record_written(&f.ops());
    // the mark of the current media type already: nothing written
    v["parts"][0]["attributes"]["contentPending"] = json!("application/pdf");
    let f = with_records(
        Fake::new(v.clone()),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "inputSha256": "bbbb", "mediaType": "application/pdf" }),
        )],
    );
    assert_eq!(run(&f)["changed"], false);
    // a mark without records (content no tool family handles): emptied
    let mut v = view(None, "application/x-unknown", &[], &[], false);
    v["parts"][0]["attributes"]["contentPending"] = json!("application/pdf");
    let f = Fake::new(v);
    run(&f);
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": null } } })]
    );
}

/// An image of the earlier `md` that a live reference points at stays, as a frozen one, and is
/// named; the new content goes through and the other images go.
#[test]
fn a_referenced_image_is_kept_when_the_content_is_replaced() {
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md"], &["i1", "i2"], false))
            .with("i1", image("i1", false))
            .with("i2", image("i2", false)),
        vec![rrec()],
    );
    f.referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "i1".into()));
    let out = run(&f);
    assert_eq!(out["imagesDeleted"], json!(1), "{out}");
    assert_eq!(out["referenced"], json!({ "count": 0, "items": [], "moreHidden": true }));
    let ops = f.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": "i2" })) && !ops.iter().any(|o| o["id"] == "i1"));
    assert!(!f.poisoned.get());
}

/// An image of the earlier `md` that carries an open task stays when the content is replaced
/// (since 0.7.0-alpha.21), named with the referenced ones; the content write goes through.
#[test]
fn an_image_with_an_open_task_is_kept_when_the_content_is_replaced() {
    let mut i1 = image("i1", false);
    i1["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    i1["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    i1["parts"] = json!([{ "type": "tasks:Task", "attributes": { "subject": "check", "status": "open" } }]);
    let f = with_records(
        Fake::new(view(None, "application/pdf", &["dms:md"], &["i1", "i2"], false))
            .with("i1", i1)
            .with("i2", image("i2", false)),
        vec![rrec()],
    );
    let out = run(&f);
    assert_eq!(out["imagesDeleted"], json!(1), "{out}");
    assert_eq!(out["referenced"], json!({ "count": 0, "items": [], "moreHidden": true }));
    let ops = f.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": "i2" })) && !ops.iter().any(|o| o["id"] == "i1"));
    assert!(!f.poisoned.get());
}
