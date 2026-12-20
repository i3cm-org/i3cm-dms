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
fn record(type_: &str, id: &str, document: &str, attrs: Value) -> Value {
    let mut a = attrs;
    a["documentId"] = json!(document);
    json!({ "id": id, "_version": 3, "types": [ { "type": type_ } ], "parts": [ { "type": type_, "attributes": a } ], "references": { "document": [document] } })
}

/// The carrier with these records (found by `documentId`).
fn with_records(mut f: Fake, records: Vec<Value>) -> Fake {
    for r in records {
        f.views.insert(r["id"].as_str().unwrap().into(), r.clone());
        f.query_items.push(r);
    }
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

fn reset_rr(media: &str) -> Value {
    json!({ "op": "update", "id": RREC, "types": { RR: crate::records::reset_render_values(media) } })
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
            json!({ "op": "create", "ref": "dms-rr-00000000-0000-0000-0000-000000000001", "room": "dms-work", "types": { RR: { "documentId": ID, "mediaType": "application/pdf", "hasMd": false, "mdTries": 0 } } }),
            json!({ "op": "link", "reference": "dms:RenderRecord.document", "from": "dms-rr-00000000-0000-0000-0000-000000000001", "to": ID }),
        ]
    );
}

/// Content of a document without earlier work (no record, images, parts, `duplicateOf`; `md`
/// alone does not count, a module may write it before the content) is its first content: only
/// its record, nothing ended; where nothing is to do nothing is written (the hook chain ends).
/// The module keeps no copy of an earlier hash (no `contentHash` since 0.6.0-alpha.3): content
/// written again on a document with earlier work starts the work again, also with the same bytes.
#[test]
fn first_content_is_told_from_new_content_by_earlier_work() {
    let f = Fake::new(view(None, "application/x-unknown", &["dms:md"], &[], false));
    let out = run(&f);
    assert_eq!(out["changed"], false);
    assert!(f.orders.borrow().is_empty(), "the hook chain must end");

    let f = Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &[], false));
    let out = run(&f);
    assert_eq!(out["replaced"], false);
    assert!(f.ops().iter().all(|o| o["op"] != "text"), "md kept: {:?}", f.ops());

    // the old key equal to the new hash says nothing any more: a record is there, so the work
    // starts again
    let f = with_records(
        Fake::new(view(
            Some("sha256:bbbb"),
            "application/pdf",
            &["dms:md", "dms:mdplain"],
            &["i1"],
            true,
        )),
        vec![rrec()],
    );
    let out = run(&f);
    assert_eq!(out["replaced"], true);
    assert!(f.ops().contains(&reset_rr("application/pdf")));
    // no hash is written on any way
    assert!(!f.ops().iter().any(|o| o["types"]["dms:Document"].get("contentHash").is_some()));
    for evidence in ["images", "parts", "duplicateOf"] {
        let mut v = view(None, "application/x-unknown", &[], &[], false);
        v["references"][evidence] = json!(["x1"]);
        let f = Fake::new(v).with(
            "x1",
            json!({ "id": "x1", "types": [{ "type": "dms:Document" }], "references": { "container": [ID] } }),
        );
        assert_eq!(run(&f)["replaced"], true, "{evidence}");
    }
}

/// The records come first, before any early exit: a document of a type a tool family handles
/// has exactly one rendering record, an archive one unpacking record; a second one goes.
#[test]
fn a_missing_record_is_created_and_a_second_one_deleted_whatever_the_hash() {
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
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "rrec-2" })]);

    // a mail gets no record; a type no family handles neither
    for media in ["message/rfc822", "application/x-unknown"] {
        let f = Fake::new(view(None, media, &[], &[], false));
        run(&f);
        assert!(f.ops().iter().all(|o| o["op"] != "create"), "{media}");
    }
}

#[test]
fn replaced_content_discards_texts_images_and_rendition_and_resets_the_record() {
    let f = with_records(
        Fake::new(view(
            Some("sha256:aaaa"),
            "application/pdf",
            &["dms:md", "dms:mdplain"],
            &["i1", "i2"],
            true,
        )),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }),
        )],
    );
    let out = run(&f);
    assert_eq!(out["replaced"], true);
    assert_eq!(out["imagesDeleted"], 2);
    assert_eq!(
        f.ops(),
        vec![
            reset_rr("application/pdf"),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "delete", "id": "i2" }),
            json!({ "op": "detach", "id": ID, "type": "dms:Rendition" }),
        ]
    );
    assert_eq!(f.orders.borrow().len(), 1, "one order call");
}

#[test]
fn replaced_content_ends_only_present_texts_and_keeps_mail_texts() {
    let f = with_records(
        Fake::new(view(Some("sha256:aaaa"), "text/plain", &["dms:txt", "dms:mdplain"], &[], false)),
        vec![record(RR, RREC, ID, json!({ "mediaType": "text/plain", "hasMd": false }))],
    );
    run(&f);
    let ops = f.ops();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0], reset_rr("text/plain"));
    assert_eq!(
        ops[1],
        json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null })
    );
}

/// New content of another kind: the record of the kind the document no longer has goes, the one
/// it now has is created.
#[test]
fn replaced_content_of_another_kind_swaps_the_records() {
    let f = with_records(
        Fake::new(view(Some("sha256:aaaa"), "application/zip", &[], &[], false)),
        vec![rrec()],
    );
    let out = run(&f);
    assert_eq!(out["records"], json!(["unpack"]));
    let ops = f.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": RREC })));
    assert!(ops.contains(
        &json!({ "op": "create", "ref": "dms-ur-00000000-0000-0000-0000-000000000001", "room": "dms-work", "types": { UR: { "documentId": ID, "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 } } })
    ));
    assert!(ops.contains(
        &json!({ "op": "link", "reference": "dms:UnpackRecord.document", "from": "dms-ur-00000000-0000-0000-0000-000000000001", "to": ID })
    ));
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
fn many_images_are_read_page_by_page() {
    let mut v = view(Some("sha256:aaaa"), "application/pdf", &[], &["i0"], false);
    v["referencesTruncated"] = json!(["images"]);
    let mut f = with_records(Fake::new(v), vec![rrec()]);
    f.images = (0..1203).map(|i| format!("i{i}")).collect();
    let out = run(&f);
    assert_eq!(out["imagesDeleted"], 1203);
    let deletes = f.ops().iter().filter(|o| o["op"] == "delete").count();
    assert_eq!(deletes, 1203);
}

#[test]
fn missing_id_is_an_error() {
    let f = Fake::new(view(None, "application/pdf", &[], &[], false));
    let e = on_content(&f, &json!({})).unwrap_err();
    assert!(e.contains("dms.bad_params"));
}

#[test]
fn replaced_content_ends_the_link_to_the_original() {
    let mut v = view(Some("sha256:aaaa"), "application/pdf", &[], &[], false);
    v["references"]["duplicateOf"] = json!(["orig"]);
    let f = with_records(Fake::new(v), vec![rrec()]);
    run(&f);
    assert!(f.ops().contains(&json!({ "op": "unlink", "id": ID, "end": "duplicateOf" })));
}

/// New content of an archive: its parts (with theirs, by the kernel) go and its unpacking record
/// is reset, so that the new archive is unpacked again; what earlier versions attached goes too.
#[test]
fn replaced_archive_discards_its_parts_and_resets_its_record() {
    let mut v = view(Some("sha256:aaaa"), "application/zip", &["dms:md", "dms:mdplain"], &[], false);
    v["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "dms:UnpackAttempt", "implied": false }));
    v["references"]["parts"] = json!(["p1", "p2"]);
    v["parts"][0]["attributes"]["unpackState"] = json!("started");
    v["referencesTruncated"] = json!(["parts"]);
    let mut f = with_records(
        Fake::new(v),
        vec![record(
            UR,
            UREC,
            ID,
            json!({ "unpackOutcome": "ok", "unpackParts": 3, "unpackTries": 1 }),
        )],
    );
    f.ends_by.insert("parts".into(), (1..=3).map(|i| format!("p{i}")).collect());
    for i in 1..=3 {
        f = f.with(&format!("p{i}"), part_view(&format!("p{i}"), ID));
    }
    let out = run(&f);
    assert_eq!(out["partsDeleted"], 3);
    assert_eq!(out["partsMore"], false);
    let ops = f.ops();
    for p in ["p1", "p2", "p3"] {
        assert!(ops.contains(&json!({ "op": "delete", "id": p })), "{p}");
    }
    assert!(ops.contains(&json!({ "op": "detach", "id": ID, "type": "dms:UnpackAttempt" })));
    assert!(ops.contains(&json!({ "op": "update", "id": ID, "types": { "dms:Document": { "unpackState": null } } })));
    assert_eq!(
        ops.last().unwrap(),
        &json!({ "op": "update", "id": UREC, "types": { UR: crate::records::reset_unpack_values(None) } })
    );
    assert_eq!(f.orders.borrow().len(), 1, "one order");
}

/// An archive inside another that is not finished waits: first content and new content alike.
#[test]
fn an_archive_inside_an_unfinished_archive_waits() {
    for (outer, waits) in [(None, true), (Some("partial"), true), (Some("ok"), false), (Some("failed"), false)] {
        let mut attrs = json!({});
        if let Some(o) = outer {
            attrs["unpackOutcome"] = json!(o);
        }
        let mut v = view(None, "application/zip", &[], &[], false);
        v["references"]["container"] = json!([TOP]);
        let f = with_records(Fake::new(v), vec![record(UR, "urec-top", TOP, attrs.clone())]);
        run(&f);
        let created = f.ops().into_iter().find(|o| o["op"] == "create").unwrap();
        assert_eq!(created["types"][UR].get("unpackState").is_some(), waits, "{outer:?}");

        let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
        v["references"]["container"] = json!([TOP]);
        let f = with_records(
            Fake::new(v),
            vec![
                record(UR, "urec-top", TOP, attrs),
                record(UR, UREC, ID, json!({ "unpackState": "waiting" })),
            ],
        );
        run(&f);
        let reset = f.ops().into_iter().find(|o| o["id"] == UREC).unwrap();
        assert_eq!(
            reset["types"][UR]["unpackState"],
            if waits { json!("waiting") } else { Value::Null },
            "{outer:?}"
        );
    }
    // in a container without a record (not an archive the module unpacks): no waiting
    let mut v = view(None, "application/zip", &[], &[], false);
    v["references"]["container"] = json!([TOP]);
    let f = Fake::new(v);
    run(&f);
    assert!(f.ops().iter().all(|o| !o.to_string().contains("waiting")));
}

/// Parts the carrier may not delete (another module's type, a lock, an online office) refuse the
/// new content as a whole: nothing is left half done.
#[test]
fn a_part_that_cannot_be_deleted_refuses_the_new_content() {
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["p1"]);
    let mut f = Fake::new(v).with("p1", part_view("p1", ID));
    f.ends_by.insert("parts".into(), vec!["p1".into()]);
    f.fail_orders = Some(r#"{"error_id":"rights.denied","description":"not allowed or not found"}"#.into());
    let e = on_content(
        &f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
    )
    .unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert_eq!(f.orders.borrow().len(), 1, "one order, which the kernel discards whole");
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "p1" })));
}

/// A part of `container` without parts of its own.
fn part_view(id: &str, container: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": { "container": [container], "parts": [] } })
}

/// New content of an archive with 60 parts: the hook deletes 50 through `delete_parts` (leaves
/// first, only parts bound to the archive), reports the rest and ends without an error.
#[test]
fn replaced_archive_deletes_its_parts_within_the_budget() {
    let ids: Vec<String> = (1..=60).map(|i| format!("p{i}")).collect();
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(ids);
    let mut f = Fake::new(v);
    f.ends_by.insert("parts".into(), ids.clone());
    for p in &ids {
        f = f.with(p, part_view(p, ID));
    }
    let out = run(&f);
    assert_eq!((out["partsDeleted"].clone(), out["partsMore"].clone()), (json!(50), json!(true)));
    let deletes = f.ops().iter().filter(|o| o["op"] == "delete").count();
    assert_eq!(deletes, 50, "at most 50 deletions in one order");
    assert_eq!(f.orders.borrow().len(), 1, "one order");

    // an inner archive with 200 files: leaves first, the inner archive stays until it is empty
    let inner: Vec<String> = (1..=200).map(|i| format!("q{i}")).collect();
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["inner"]);
    let mut f = Fake::new(v).with(
        "inner",
        json!({ "id": "inner", "types": [{ "type": "dms:Document" }], "references": { "container": [ID], "parts": inner } }),
    );
    for q in &inner {
        f = f.with(q, part_view(q, "inner"));
    }
    let out = run(&f);
    assert_eq!((out["partsDeleted"].clone(), out["partsMore"].clone()), (json!(50), json!(true)));
    assert!(
        !f.ops().contains(&json!({ "op": "delete", "id": "inner" })),
        "the inner archive waits"
    );

    // a target not bound to the archive is never deleted
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["x"]);
    let f = Fake::new(v).with("x", part_view("x", "other"));
    let e = on_content(
        &f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
    )
    .unwrap_err();
    assert!(e.contains("dms.not_a_part"), "{e}");
    assert!(f.ops().is_empty());
}

/// Parts left over keep a replaced archive off the unpackers' list: its record gets
/// `unpackState = stale` while `partsMore` is set or frozen parts are kept, even inside an
/// unfinished archive; without leftovers the record is reset to not tried.
#[test]
fn leftover_parts_make_the_record_stale() {
    // more parts than one order deletes, the record is there
    let ids: Vec<String> = (1..=60).map(|i| format!("p{i}")).collect();
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(ids);
    let mut f = with_records(Fake::new(v), vec![record(UR, UREC, ID, json!({ "unpackOutcome": "ok" }))]);
    for p in &ids {
        f = f.with(p, part_view(p, ID));
    }
    let out = run(&f);
    assert_eq!(out["partsMore"], true);
    assert_eq!(
        f.ops().last().unwrap(),
        &json!({ "op": "update", "id": UREC, "types": { UR: crate::records::reset_unpack_values(Some("stale")) } })
    );
    // a frozen part is kept; without a record one is created with stale
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["p1", "p2"]);
    let mut frozen = part_view("p2", ID);
    frozen["frozen"] = json!(true);
    let f = Fake::new(v).with("p1", part_view("p1", ID)).with("p2", frozen);
    let out = run(&f);
    assert_eq!((out["partsKept"].clone(), out["partsMore"].clone()), (json!(1), json!(false)));
    let created = f.ops().into_iter().find(|o| o["op"] == "create").unwrap();
    assert_eq!(created["types"][UR]["unpackState"], "stale");
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "p1" })));
    // inside an unfinished archive, leftovers still make it stale
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["p2"]);
    v["references"]["container"] = json!([TOP]);
    let mut frozen = part_view("p2", ID);
    frozen["frozen"] = json!(true);
    let f = with_records(
        Fake::new(v).with("p2", frozen),
        vec![
            record(UR, "urec-top", TOP, json!({ "unpackOutcome": "partial" })),
            record(UR, UREC, ID, json!({ "unpackState": "waiting" })),
        ],
    );
    run(&f);
    let reset = f.ops().into_iter().find(|o| o["id"] == UREC).unwrap();
    assert_eq!(reset["types"][UR]["unpackState"], "stale");
}

/// A renderer holding the lock on the record: the kernel refuses the order with `lock.held`; the
/// new content is refused as a whole, and the module adds a hint.
#[test]
fn a_held_lock_on_the_record_refuses_the_new_content_with_a_hint() {
    let mut f = with_records(
        Fake::new(view(Some("sha256:aaaa"), "application/pdf", &["dms:md"], &[], false)),
        vec![rrec()],
    );
    f.fail_orders = Some(crate::error("lock.held", "locked", json!({ "id": RREC })));
    let e = on_content(
        &f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
    )
    .unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "lock.held");
    assert_eq!(v["hint"], crate::gone::HINT_LOCKED, "{e}");
}

/// New content at a record after docling: the docling fields and the backlog mark are emptied with
/// the rest of the attempt.
#[test]
fn replaced_content_empties_the_docling_fields() {
    let f = with_records(
        Fake::new(view(Some("sha256:aaaa"), "application/pdf", &["dms:md"], &[], false)),
        vec![record(
            RR,
            RREC,
            ID,
            json!({ "mediaType": "application/pdf", "hasMd": true, "mdStage": "ocr", "mdOutcome": "ok",
                    "doclingOutcome": "failed", "doclingTries": 2, "doclingBacklog": true, "doclingNote": "docling 2.1: timeout" }),
        )],
    );
    run(&f);
    let ops = f.ops();
    let reset = ops
        .iter()
        .find(|o| o["op"] == "update" && o["id"] == RREC)
        .expect("the record is reset");
    for field in ["doclingOutcome", "doclingTries", "doclingBacklog", "doclingNote"] {
        assert!(reset["types"][RR].get(field).is_some_and(Value::is_null), "{field}: {reset}");
    }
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
    let f = with_records(
        Fake::new(view(Some("sha256:aaaa"), "application/pdf", &["dms:md", "dms:mdplain"], &[], false)),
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
        Fake::new(view(Some("sha256:aaaa"), "text/plain", &["dms:mdplain"], &[], false)),
        vec![record(RR, RREC, ID, json!({ "mediaType": "text/plain", "hasMd": false }))],
    );
    super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    assert!(
        f.ops()
            .contains(&json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null }))
    );
}

/// New content of a renderable document that has `md` and images but no rendering record (records
/// were swept): ending `md` runs the hook on `md` within the order, which creates a missing record
/// itself. The record is created before `md` is ended, so the hook finds it and the call does not
/// create it twice.
#[test]
fn replaced_content_without_a_record_creates_it_before_md_is_ended() {
    let f = Fake::new(view(None, "application/pdf", &["dms:md", "dms:mdplain"], &["i1"], false));
    super::fake::atomically(&[&f], || run_on(&f, ID)).unwrap();
    let ops = f.ops();
    let create = ops.iter().position(|o| o["op"] == "create").expect("a new record");
    let end = ops.iter().position(|o| o["op"] == "text").expect("md ended");
    assert!(create < end, "{ops:?}");
    assert_eq!(ops[create]["ref"], json!(format!("dms-rr-{ID}")));
}
