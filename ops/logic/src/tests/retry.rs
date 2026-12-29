use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::records::{reset_render_record, reset_unpack_values};
use crate::{dismiss, error, retry, status_of, sweep_records};

const RR: &str = "dms:RenderRecord";
const UR: &str = "dms:UnpackRecord";
const RREC: &str = "rrec-1";
const UREC: &str = "urec-1";
const CLERK: &str = "create@dms:Binder";

/// A document in room `r-a` as the carrier sees it.
fn doc(media: &str, texts: &[&str], refs: Value) -> Value {
    json!({ "id": ID, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }], "texts": texts,
            "content": { "sha256": "abc", "mediaType": media }, "references": refs })
}

fn record(type_: &str, id: &str, document: &str, attrs: Value) -> Value {
    let mut a = attrs;
    a["documentId"] = json!(document);
    json!({ "id": id, "_version": 3, "types": [{ "type": type_ }], "parts": [{ "type": type_, "attributes": a }], "references": { "document": [document] } })
}

/// The carrier with the document and these records; the module room is `r-dms`.
fn carrier(view: Value, records: Vec<Value>) -> Fake {
    let mut f = Fake::new(view);
    for r in records {
        f.views.insert(r["id"].as_str().unwrap().into(), r.clone());
        f.query_items.push(r);
    }
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

/// A clerk in `room` who reads the document.
fn clerk(room: &str) -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = vec![(room.into(), CLERK.into())];
    f.room_ids = ["r-a", "r-dms"].map(String::from).to_vec();
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

/// A part of `container` without parts of its own.
fn part(id: &str, container: &str, frozen: bool) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "frozen": frozen, "references": { "container": [container], "parts": [] } })
}

fn run(caller: &Fake, system: &Fake, what: &str) -> Result<Value, String> {
    retry(caller, system, &json!({ "id": ID, "what": what }))
}

/// Rendering again: the record is reset first (the text hook then finds it reset), the texts are
/// ended, the images deleted; frozen images are kept and counted.
#[test]
fn retry_render_resets_the_record_and_clears_the_attempt() {
    let mut view = doc("application/pdf", &["dms:md", "dms:mdplain"], json!({ "images": ["i1", "i2"] }));
    view["types"].as_array_mut().unwrap().push(json!({ "type": "dms:Rendition" }));
    let rec = record(
        RR,
        RREC,
        ID,
        json!({ "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 2 }),
    );
    let system = carrier(view, vec![rec])
        .with("i1", json!({ "id": "i1", "types": [{ "type": "dms:Image" }] }))
        .with("i2", json!({ "id": "i2", "types": [{ "type": "dms:Image" }], "frozen": true }));
    let caller = clerk("r-a");
    assert_eq!(run(&caller, &system, "render").unwrap(), json!({ "id": ID, "kept": 1 }));
    assert_eq!(
        system.ops(),
        vec![
            reset_render_record(RREC, "application/pdf", Some("abc")),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "detach", "id": ID, "type": "dms:Rendition" }),
        ]
    );
    assert!(caller.ops().is_empty(), "the clerk writes nothing in its own identity");
    // a frozen document keeps what earlier versions attached
    let mut view = doc("application/pdf", &[], json!({}));
    view["types"].as_array_mut().unwrap().push(json!({ "type": "dms:Rendition" }));
    view["frozen"] = json!(true);
    let system = carrier(view, vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf" }))]);
    run(&caller, &system, "render").unwrap();
    assert_eq!(system.ops(), vec![reset_render_record(RREC, "application/pdf", Some("abc"))]);
}

/// Records of the former tool family OCR stay readable; `retry` resets them like any other, and the
/// document then runs through docling: an image at once, a PDF after its text layer.
#[test]
fn retry_sends_records_of_the_former_ocr_through_docling() {
    for (media, texts, attrs, list) in [
        (
            "image/jpeg",
            vec![],
            json!({ "hasMd": false, "mdStage": "ocr", "mdOutcome": "failed", "mdTries": 3 }),
            "needsMdDocling",
        ),
        (
            "image/png",
            vec!["dms:md"],
            json!({ "hasMd": true, "mdStage": "ocr", "mdOutcome": "poor", "mdTries": 1, "doclingOutcome": "failed", "doclingTries": 3 }),
            "needsMdDocling",
        ),
        (
            "application/pdf",
            vec!["dms:md"],
            json!({ "hasMd": true, "mdStage": "ocr", "mdOutcome": "ok", "mdTries": 1, "doclingOutcome": "skipped", "doclingTries": 1 }),
            "needsMdTextLayer",
        ),
    ] {
        let mut a = attrs.clone();
        a["mediaType"] = json!(media);
        let system = carrier(doc(media, &texts, json!({})), vec![record(RR, RREC, ID, a.clone())]);
        run(&clerk("r-a"), &system, "render").unwrap_or_else(|e| panic!("{media}: {e}"));
        let reset = reset_render_record(RREC, media, Some("abc"));
        assert_eq!(system.ops()[0], reset, "{media}");
        // the record as it is after the reset: in the list of its first stage, out of every other
        let mut after = a.as_object().unwrap().clone();
        for (k, v) in reset["types"][RR].as_object().unwrap() {
            if v.is_null() {
                after.remove(k);
            } else {
                after.insert(k.clone(), v.clone());
            }
        }
        let after = Value::Object(after);
        assert!(super::filters::record_in(list, &after), "{media}: {after}");
        assert!(super::filters::record_in("needsMd", &after), "{media}: {after}");
        assert!(!super::filters::record_in("needsMdDoclingAfter", &after), "{media}: {after}");
    }
}

#[test]
fn retry_render_creates_a_missing_record_or_refuses() {
    let caller = clerk("r-a");
    let system = carrier(doc("Application/PDF", &[], json!({})), vec![]);
    run(&caller, &system, "render").unwrap();
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-rr-00000000-0000-0000-0000-000000000001", "room": "dms-work", "types": { RR: { "inputSha256": "abc", "documentId": ID, "mediaType": "application/pdf", "hasMd": false, "mdTries": 0 } } }),
            json!({ "op": "link", "reference": "dms:RenderRecord.document", "from": "dms-rr-00000000-0000-0000-0000-000000000001", "to": ID }),
        ]
    );
    for media in ["application/x-unknown", "message/rfc822"] {
        let system = carrier(doc(media, &["dms:md"], json!({})), vec![]);
        let e = run(&caller, &system, "render").unwrap_err();
        assert!(e.contains("\"dms.not_renderable\""), "{media}: {e}");
        assert!(system.ops().is_empty());
    }
    assert_eq!(status_of("dms.not_renderable"), 409);
}

/// Unpacking again, many parts: a batch within the budget and the answer `more`; nothing else is
/// written while parts remain.
#[test]
fn retry_unpack_clears_the_parts_batch_by_batch() {
    let ids: Vec<String> = (1..=60).map(|i| format!("p{i}")).collect();
    let mut system = carrier(
        doc("application/zip", &["dms:md"], json!({ "parts": ids })),
        vec![record(UR, UREC, ID, json!({ "unpackOutcome": "ok", "unpackTries": 1 }))],
    );
    for p in &ids {
        system = system.with(p, part(p, ID, false));
    }
    let out = run(&clerk("r-a"), &system, "unpack").unwrap();
    assert_eq!(out, json!({ "id": ID, "kept": 0, "more": true }));
    let ops = system.ops();
    assert_eq!(ops.len(), 50);
    assert!(ops.iter().all(|o| o["op"] == "delete"), "md stays while parts remain: {ops:?}");
}

/// The last batch: the work type for the current content, the texts end, the record and what
/// earlier versions attached go.
#[test]
fn retry_unpack_attaches_the_work_once_the_parts_are_gone() {
    let mut view = doc("application/zip", &["dms:md", "dms:mdplain"], json!({ "parts": ["p1"] }));
    view["types"].as_array_mut().unwrap().push(json!({ "type": "dms:UnpackAttempt" }));
    view["parts"][0]["attributes"]["unpackState"] = json!("started");
    let system = carrier(
        view,
        vec![record(UR, UREC, ID, json!({ "unpackOutcome": "ok", "unpackState": "stale" }))],
    )
    .with("p1", part("p1", ID, false));
    assert_eq!(run(&clerk("r-a"), &system, "unpack").unwrap(), json!({ "id": ID, "kept": 0 }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "delete", "id": "p1" }),
            json!({ "op": "delete", "id": UREC }),
            json!({ "op": "detach", "id": ID, "type": "dms:UnpackAttempt" }),
            json!({ "op": "update", "id": ID, "types": { "dms:Document": { "unpackState": null } } }),
            json!({ "op": "attach", "id": ID, "type": "dms:UnpackPending", "values": { "sha256": "abc" } }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
        ]
    );
}

/// Frozen parts are kept and counted; the work is attached all the same (a new unpacking keeps a
/// frozen part of the same bytes).
#[test]
fn retry_unpack_keeps_frozen_parts() {
    let system = carrier(doc("application/zip", &["dms:md"], json!({ "parts": ["p1", "p2"] })), vec![])
        .with("p1", part("p1", ID, false))
        .with("p2", part("p2", ID, true));
    assert_eq!(run(&clerk("r-a"), &system, "unpack").unwrap(), json!({ "id": ID, "kept": 1 }));
    let ops = system.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": "p1" })));
    assert!(!ops.contains(&json!({ "op": "delete", "id": "p2" })));
    assert!(
        ops.iter().any(|o| o["op"] == "attach" && o["type"] == "dms:UnpackPending"),
        "{ops:?}"
    );
}

#[test]
fn retry_unpack_attaches_missing_work_and_refuses_documents_that_are_no_archives() {
    let caller = clerk("r-a");
    let system = carrier(doc("application/zip", &[], json!({})), vec![]);
    run(&caller, &system, "unpack").unwrap();
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "attach", "id": ID, "type": "dms:UnpackPending", "values": { "sha256": "abc" } })]
    );
    let system = carrier(doc("application/pdf", &["dms:md"], json!({})), vec![]);
    let e = run(&caller, &system, "unpack").unwrap_err();
    assert!(e.contains("\"dms.not_an_archive\""), "{e}");
    assert!(system.ops().is_empty());
}

/// Content replaced by a document that is no archive left parts behind (`stale`): once they are
/// cleared the record goes; the document's own texts (its rendering) stay.
#[test]
fn retry_unpack_on_a_former_archive_deletes_its_record_and_keeps_the_texts() {
    let system = carrier(
        doc("application/pdf", &["dms:md", "dms:mdplain"], json!({ "parts": ["p1"] })),
        vec![record(UR, UREC, ID, json!({ "unpackState": "stale" }))],
    )
    .with("p1", part("p1", ID, false));
    assert_eq!(run(&clerk("r-a"), &system, "unpack").unwrap(), json!({ "id": ID, "kept": 0 }));
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "p1" }), json!({ "op": "delete", "id": UREC })]
    );
}

/// Renderers, unpackers and clerks of other rooms do not start work again; nothing is written.
#[test]
fn retry_is_for_clerks_of_the_document() {
    let system = carrier(
        doc("application/pdf", &["dms:md"], json!({})),
        vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    let mut renderer = Fake::new(json!({ "id": ID }));
    renderer.may_on = vec![(ID.into(), "derive".into()), (RREC.into(), "write".into())];
    for caller in [renderer, clerk("r-other")] {
        let e = run(&caller, &system, "render").unwrap_err();
        assert!(e.contains("\"rights.denied\""), "{e}");
    }
    assert!(system.ops().is_empty());
}

/// The role responsible for the preparation starts the work again: it may read the history of
/// the document's record of that kind. It is not a clerk anywhere.
#[test]
fn retry_is_for_the_preparation_responsible_too() {
    let system = carrier(
        doc("application/pdf", &["dms:md"], json!({})),
        vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    let mut responsible = Fake::new(json!({ "id": ID }));
    responsible.may_on = vec![(RREC.into(), "history@dms:RenderRecord".into())];
    assert!(run(&responsible, &system, "render").is_ok());
    // the history of a record of the other kind does not count
    let system = carrier(
        doc("application/pdf", &["dms:md"], json!({})),
        vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf", "hasMd": true }))],
    );
    let mut other = Fake::new(json!({ "id": ID }));
    other.may_on = vec![(RREC.into(), "history@dms:UnpackRecord".into())];
    assert!(run(&other, &system, "render").unwrap_err().contains("\"rights.denied\""));
}

/// A sweeper with a gone document per record of each kind, and one with its document.
fn sweep_carrier() -> Fake {
    let gone = |t: &str, id: &str, doc: &str| json!({ "id": id, "types": [{ "type": t }], "parts": [{ "type": t, "attributes": { "documentId": doc } }], "references": {} });
    let mut f = carrier(
        doc("application/pdf", &[], json!({})),
        vec![
            gone(RR, "rr-1", "gone-1"),
            record(RR, "rr-2", ID, json!({})),
            gone(UR, "ur-1", "gone-2"),
        ],
    );
    f.rooms = json!({ "dms": "r-dms" });
    f
}

/// One kind per call: first the rendering records, then (`next: "unpack:"`) the unpacking
/// records, then (`next: "image:"`) the loose objects.
#[test]
fn sweep_records_deletes_records_without_a_document_kind_by_kind() {
    let caller = clerk("r-dms");
    let system = sweep_carrier();
    let out = sweep_records(&caller, &system, &json!({})).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "next": "unpack:" }));
    assert_eq!(
        system.queries.borrow()[0],
        json!({ "where": "document.empty()", "limit": 50, "references": true })
    );
    let out = sweep_records(&caller, &system, &json!({ "after": "unpack:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "next": "image:" }));
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "rr-1" }), json!({ "op": "delete", "id": "ur-1" })]
    );
}

/// Records whose weak link the kernel ended when their document was deleted (the end
/// `document` empty, `documentId` kept): the query for an empty end finds them, and they go.
#[test]
fn sweep_records_takes_records_whose_link_the_kernel_ended() {
    let ended = |t: &str, id: &str, doc: &str| {
        let mut r = record(t, id, doc, json!({}));
        r["references"] = json!({ "document": [] });
        r
    };
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![
            ended(RR, "rr-1", "gone-1"),
            record(RR, "rr-2", ID, json!({})),
            ended(UR, "ur-1", "gone-2"),
        ],
    );
    system.rooms = json!({ "dms": "r-dms" });
    let caller = clerk("r-dms");
    assert_eq!(
        sweep_records(&caller, &system, &json!({})).unwrap(),
        json!({ "deleted": 1, "next": "unpack:" })
    );
    assert_eq!(
        sweep_records(&caller, &system, &json!({ "after": "unpack:" })).unwrap(),
        json!({ "deleted": 1, "next": "image:" })
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "rr-1" }), json!({ "op": "delete", "id": "ur-1" })]
    );
}

/// A kernel that does not take the query for an empty end: every record is looked at, and only
/// those whose document the carrier cannot find are deleted.
#[test]
fn sweep_records_falls_back_to_all_records_and_checks_the_document() {
    let caller = clerk("r-dms");
    for id in ["path.bad_filter", "query.path_not_allowed", "filter.bad"] {
        let mut system = sweep_carrier();
        system.refuse_where = Some(("document.empty()".into(), error(id, "not this filter", json!({}))));
        let out = sweep_records(&caller, &system, &json!({})).unwrap();
        assert_eq!(out, json!({ "deleted": 1, "fullScan": true, "next": "unpack:" }), "{id}");
        assert_eq!(
            system.ops(),
            vec![json!({ "op": "delete", "id": "rr-1" })],
            "rr-2 keeps its document"
        );
        assert_eq!(system.queries.borrow()[1]["where"], "documentId.exists()");
    }
    // another error of the kernel is passed on
    let mut system = sweep_carrier();
    system.refuse_where = Some(("document.empty()".into(), error("store.unavailable", "down", json!({}))));
    assert!(
        sweep_records(&caller, &system, &json!({}))
            .unwrap_err()
            .contains("store.unavailable")
    );
}

#[test]
fn sweep_records_pages_with_a_cursor() {
    let caller = clerk("r-dms");
    let mut system = sweep_carrier();
    system.query_items = (0..51)
        .map(|i| {
            json!({ "id": format!("rr-{i:03}"), "types": [{ "type": RR }],
                    "parts": [{ "type": RR, "attributes": { "documentId": format!("gone-{i}") } }], "references": {} })
        })
        .collect();
    let out = sweep_records(&caller, &system, &json!({})).unwrap();
    assert_eq!(out, json!({ "deleted": 50, "next": "render:rr-049" }));
    let out = sweep_records(&caller, &system, &json!({ "after": "render:rr-049" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "next": "unpack:" }));
    assert_eq!(system.queries.borrow()[1]["after"], "rr-049");
    for bad in ["rr-049", "images:x"] {
        let e = sweep_records(&caller, &system, &json!({ "after": bad })).unwrap_err();
        assert!(e.contains("\"param\":\"after\""), "{bad}: {e}");
    }
}

/// A record a drone holds the lock on: the kernel refuses the delete; the module adds a hint.
#[test]
fn sweep_records_explains_a_held_lock() {
    let caller = clerk("r-dms");
    let mut system = sweep_carrier();
    system.fail_orders = Some(error("lock.held", "locked", json!({ "id": "rr-1" })));
    let e = sweep_records(&caller, &system, &json!({})).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "lock.held");
    assert!(v["params"]["hint"].as_str().unwrap().contains("try again"), "{e}");
}

#[test]
fn sweep_records_is_for_clerks_of_the_module_room() {
    let system = sweep_carrier();
    let e = sweep_records(&clerk("r-a"), &system, &json!({})).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(system.ops().is_empty() && system.queries.borrow().is_empty());
}

/// A renderer or unpacker holding the lock on the record: `retry` fails with `lock.held` and the
/// module's hint, for both kinds of work.
#[test]
fn retry_explains_a_held_lock() {
    for what in ["render", "unpack"] {
        let mut system = carrier(
            doc("application/zip", &["dms:md"], json!({})),
            vec![
                record(UR, UREC, ID, json!({ "unpackOutcome": "ok" })),
                record(RR, RREC, ID, json!({})),
            ],
        );
        system.fail_orders = Some(error("lock.held", "locked", json!({ "id": UREC })));
        let e = run(&clerk("r-a"), &system, what).unwrap_err();
        let v: Value = serde_json::from_str(&e).unwrap();
        assert_eq!(v["error_id"], "lock.held", "{what}");
        assert!(v["hint"].as_str().unwrap().contains("try again"), "{what}: {e}");
    }
}

/// A document whose content was removed: `retry` with `render` deletes its record (else it would
/// stay in the work list without anything to render) and keeps its texts.
#[test]
fn retry_render_without_content_deletes_the_record() {
    let mut view = doc("application/pdf", &["dms:md"], json!({}));
    view["content"] = Value::Null;
    let system = carrier(view, vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf" }))]);
    let out = run(&clerk("r-a"), &system, "render").unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "no_content" }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": RREC })]);
}

/// `retry render` at a record of the backlog: the mark and the docling fields are emptied, so the
/// document runs like a new one.
#[test]
fn retry_render_empties_the_backlog_mark() {
    let rec = record(
        RR,
        RREC,
        ID,
        json!({ "mediaType": "image/png", "hasMd": true, "mdNote": "stage unknown", "mdTries": 0,
                "doclingOutcome": "failed", "doclingTries": 1, "doclingBacklog": true, "doclingNote": "docling 2.1: timeout" }),
    );
    let system = carrier(doc("image/png", &["dms:md"], json!({})), vec![rec]);
    run(&clerk("r-a"), &system, "render").unwrap();
    let ops = system.ops();
    let reset = &ops[0]["types"][RR];
    for field in ["doclingOutcome", "doclingTries", "doclingBacklog", "doclingNote", "mdNote"] {
        assert!(reset.get(field).is_some_and(Value::is_null), "{field}: {reset}");
    }
}

/// Rendering again in one call: ending `md` runs the hook on `md`, which ends `mdplain`; the
/// operation ends only `md`, so the call goes through.
#[test]
fn retry_render_goes_through_in_one_call_with_md_and_mdplain() {
    let view = doc("application/pdf", &["dms:md", "dms:mdplain"], json!({}));
    let rec = record(
        RR,
        RREC,
        ID,
        json!({ "mediaType": "application/pdf", "hasMd": true, "mdOutcome": "ok", "mdTries": 1 }),
    );
    let system = carrier(view, vec![rec]);
    let caller = clerk("r-a");
    super::fake::atomically(&[&caller, &system], || run(&caller, &system, "render")).unwrap();
    assert!(!system.ops().iter().any(|o| o["textType"] == "dms:mdplain"));
}

/// An archive whose content was removed: `retry` with `unpack` clears its leftover parts and then
/// deletes its unpacking record (it is no archive any more), so that it leaves the work list; its
/// texts stay and no rendering record is touched.
#[test]
fn retry_unpack_without_content_deletes_the_record_and_keeps_the_texts() {
    let mut view = doc("application/zip", &["dms:md", "dms:mdplain"], json!({ "parts": ["p1"] }));
    view["content"] = Value::Null;
    let system = carrier(
        view,
        vec![
            record(UR, UREC, ID, json!({ "unpackOutcome": "partial", "unpackParts": 1 })),
            record(RR, RREC, ID, json!({ "mediaType": "application/zip" })),
        ],
    )
    .with("p1", part("p1", ID, false));
    assert_eq!(run(&clerk("r-a"), &system, "unpack").unwrap(), json!({ "id": ID, "kept": 0 }));
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "p1" }), json!({ "op": "delete", "id": UREC })]
    );
}

/// A record with a task part of `role`.
fn with_task(mut v: Value, role: &str) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
        "attributes": { "subject": "s", "status": "open", "role": role } }));
    v
}

/// Starting the work again takes the task of a rendering or unpacking given up off its record, in
/// the same order as the reset; another module's task part stays; a record that `retry` deletes
/// takes its task part with it, detached first in the same order (the mark `tasks:Open` of
/// `tasks` 0.8 goes with it; the kernel refuses the delete of an object that still carries it).
#[test]
fn retry_takes_the_task_off_a_record_given_up() {
    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 });
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![with_task(record(RR, RREC, ID, given_up.clone()), "dms:preparationResponsible")],
    );
    system.live = true;
    run(&clerk("r-a"), &system, "render").unwrap();
    let ops = system.ops();
    assert_eq!(ops[0]["op"], "update");
    assert!(
        ops.contains(&json!({ "op": "detach", "id": RREC, "type": "tasks:Task" })),
        "{ops:?}"
    );
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![with_task(record(RR, RREC, ID, given_up), "audit:reviewer")],
    );
    system.live = true;
    run(&clerk("r-a"), &system, "render").unwrap();
    assert!(!system.ops().iter().any(|o| o["type"] == "tasks:Task"), "{:?}", system.ops());

    // an unpacking record of an earlier version given up goes, its task part with it
    let mut system = carrier(
        doc("application/zip", &[], json!({})),
        vec![with_task(
            record(
                UR,
                UREC,
                ID,
                json!({ "unpackOutcome": "failed", "unpackTries": 3, "unpackParts": 0, "unpackBytes": 0 }),
            ),
            "dms:preparationResponsible",
        )],
    );
    system.live = true;
    run(&clerk("r-a"), &system, "unpack").unwrap();
    let ops = system.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": UREC })), "{ops:?}");
}

/// A record with an open task of `tasks` 0.8: the task part and its mark `tasks:Open`.
fn with_open_task(v: Value, role: &str) -> Value {
    let mut v = with_task(v, role);
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    v
}

/// The detach of the task part of `id`, then its delete.
fn detached_and_deleted(id: &str) -> Vec<Value> {
    let mut ops = vec![json!({ "op": "detach", "id": id, "type": "tasks:Task" })];
    ops.push(json!({ "op": "delete", "id": id }));
    ops
}

/// `retry` deletes a record given up whose task is open under `tasks` 0.8: the task part is
/// detached right before the delete, in the same order, for a rendering record of a document
/// without content and for an unpacking record of an earlier version. A part with a closed task
/// someone attached goes the same way (one with an open task refuses the call since
/// 0.7.0-alpha.21: see the tests of `dms.open_tasks`).
#[test]
fn retry_detaches_an_open_task_before_deleting_a_record() {
    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 });
    let mut view = doc("application/pdf", &[], json!({}));
    view["content"] = Value::Null;
    let mut system = carrier(
        view,
        vec![with_open_task(record(RR, RREC, ID, given_up), "dms:preparationResponsible")],
    );
    // without the detach the fake kernel refuses the delete
    let e = crate::Host::order(&system, &json!([{ "op": "delete", "id": RREC }])).unwrap_err();
    assert!(e.contains("tasks:Open"), "{e}");
    system.poisoned.set(false);
    system.orders.borrow_mut().clear();
    system.live = true;
    let out = run(&clerk("r-a"), &system, "render").unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "no_content" }));
    assert_eq!(system.ops(), detached_and_deleted(RREC));

    let mut system = carrier(
        doc("application/zip", &[], json!({ "parts": ["p1"] })),
        vec![with_open_task(
            record(
                UR,
                UREC,
                ID,
                json!({ "unpackOutcome": "failed", "unpackTries": 3, "unpackParts": 0, "unpackBytes": 0 }),
            ),
            "dms:preparationResponsible",
        )],
    )
    .with("p1", {
        // a task of an earlier version of `tasks`, without a role, done
        let mut p = part("p1", ID, false);
        p["parts"] = json!([]);
        // a link of its own at `concerns`, which a task end of that name would make ambiguous
        p["references"]["concerns"] = json!(["b1"]);
        let mut p = with_task(p, "");
        p["parts"][0]["attributes"]["status"] = json!("done");
        p
    });
    system.live = true;
    run(&clerk("r-a"), &system, "unpack").unwrap();
    let ops = system.ops();
    let mut want = detached_and_deleted("p1");
    want.extend(detached_and_deleted(UREC));
    assert_eq!(ops[..want.len()].to_vec(), want, "{ops:?}");
    assert_eq!(crate::task::deletions(&ops), 2);
}

/// `dismiss` accepts a rendering or unpacking given up without trying again: the record is closed
/// as `skipped` (its tries stay), its note says `dismissed` with the caller's note and the earlier
/// note, and its task comes off from a fresh read; the document, its texts and parts stay. Another
/// module's task part is left.
#[test]
fn dismiss_closes_a_record_given_up_and_takes_its_task_off() {
    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed",
                           "mdTries": 3, "mdNote": "docling: timeout" });
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![with_task(record(RR, RREC, ID, given_up.clone()), "dms:preparationResponsible")],
    );
    system.live = true;
    let person = clerk("r-a");
    let out = dismiss(
        &person,
        &system,
        &json!({ "id": ID, "what": "render", "note": "scan\n  unreadable" }),
    )
    .unwrap();
    assert_eq!(out, json!({ "id": ID, "dismissed": true, "task": "detached" }));
    // bound to the version read
    assert_eq!(system.orders.borrow()[0]["expectVersions"], json!({ RREC: 3 }));
    let ops = system.ops();
    assert_eq!(
        ops[0],
        json!({ "op": "update", "id": RREC, "types": { RR: { "mdOutcome": "skipped",
                "mdNote": "dismissed: scan unreadable; earlier: docling: timeout",
                "dismissed": true } } })
    );
    assert!(
        ops.contains(&json!({ "op": "detach", "id": RREC, "type": "tasks:Task" })),
        "{ops:?}"
    );
    assert!(!ops.iter().any(|o| o["id"] == ID || o["op"] == "delete"), "{ops:?}");
    // no longer given up: out of the step `tasks` and of every work list
    let rv = system.state.borrow()[RREC].clone();
    assert!(!crate::task::given_up(RR, |n| crate::view::attribute(&rv, RR, n)));
    for list in ["needsMd", "needsMdDocling", "needsMdTextLayer"] {
        assert!(!super::filters::record_in(list, &rv["parts"][0]["attributes"]), "{list}");
    }

    // unpacking: since 0.7.0 resolved in the kernel's failure list, the record stays as it is
    let system = carrier(
        doc("application/zip", &[], json!({})),
        vec![record(
            UR,
            UREC,
            ID,
            json!({ "unpackOutcome": "failed", "unpackTries": 3, "unpackParts": 0, "unpackBytes": 0 }),
        )],
    );
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert!(e.contains("\"dms.not_given_up\""), "{e}");
    assert!(system.ops().is_empty());

    // another module's task part: the record is dismissed, the part stays
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![with_task(record(RR, RREC, ID, given_up), "audit:reviewer")],
    );
    system.live = true;
    let out = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap();
    assert!(out.get("task").is_none(), "{out}");
    assert!(!system.ops().iter().any(|o| o["type"] == "tasks:Task"), "{:?}", system.ops());
}

/// `dismiss` refuses work that is not given up (also a document without a record) and callers
/// who may not start the work again.
#[test]
fn dismiss_refusals() {
    let running = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 2 });
    let system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, running)]);
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("\"dms.not_given_up\""), "{e}");
    assert_eq!(status_of("dms.not_given_up"), 409);
    assert!(system.ops().is_empty());
    let system = carrier(doc("application/pdf", &[], json!({})), vec![]);
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("\"dms.no_record\""), "{e}");

    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 });
    let system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, given_up)]);
    let e = dismiss(&clerk("r-elsewhere"), &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "both" })).unwrap_err();
    assert!(e.contains("\"dms.bad_params\""), "{e}");
    assert!(system.ops().is_empty());
}

/// `dismiss` binds its update to the record's version: a record written meanwhile fails the call
/// with `version.changed` and the module's hint to read it again; nothing else is written.
#[test]
fn dismiss_is_bound_to_the_record_version() {
    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 });
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![with_task(record(RR, RREC, ID, given_up), "dms:preparationResponsible")],
    );
    system.fail_at = Some((
        RREC.into(),
        r#"{"error_id":"version.changed","description":"changed","params":{},"status":409}"#.into(),
    ));
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("\"version.changed\""), "{e}");
    assert!(e.contains(crate::retry::HINT_DISMISS_CHANGED), "{e}");
    let orders = system.orders.borrow().clone();
    assert_eq!(orders.len(), 1, "{orders:?}");
    assert_eq!(orders[0]["expectVersions"], json!({ RREC: 3 }));
}

/// A record dismissed already (`dismissed`, still `skipped`) is answered with success again and
/// nothing is written; a tool's `skipped` without `dismissed` is not given up and is refused.
#[test]
fn dismiss_again_answers_the_same() {
    let dismissed = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "skipped",
                            "mdTries": 3, "mdNote": "dismissed", "dismissed": true });
    let mut system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, dismissed)]);
    system.live = true;
    let out = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "dismissed": true }));
    assert!(system.ops().is_empty(), "{:?}", system.ops());

    let tool_skipped =
        json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "skipped", "mdTries": 1 });
    let system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, tool_skipped)]);
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("\"dms.not_given_up\""), "{e}");
}

/// The caller's note goes on one line and is cut at 500 characters; the earlier note follows it.
#[test]
fn dismiss_note_is_one_line_and_capped() {
    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed",
                           "mdTries": 3, "mdNote": "old" });
    let system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, given_up)]);
    let long = format!("a\nb {}", "x".repeat(900));
    dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render", "note": long })).unwrap();
    let note = system.ops()[0]["types"][RR]["mdNote"].as_str().unwrap().to_string();
    let caller = note.strip_prefix("dismissed: ").unwrap().strip_suffix("; earlier: old").unwrap();
    assert!(caller.starts_with("a b x"), "{caller}");
    assert_eq!(caller.chars().count(), crate::retry::MAX_DISMISS_CALLER_NOTE);
    assert!(caller.ends_with('…') && !caller.contains('\n'));
}

/// Every reset of a record empties the dismissal.
#[test]
fn a_reset_empties_the_dismissal() {
    let r = reset_render_record(RREC, "application/pdf", None);
    assert!(r["types"][RR].get("dismissed").is_some_and(Value::is_null));
    assert!(reset_unpack_values(None, None).get("dismissed").is_some_and(Value::is_null));
}

/// A document without a record of the stage, for a caller who reads it but is no clerk in its
/// rooms (the role responsible for the preparation is recognised on the record): `retry` and
/// `dismiss` answer `dms.no_record` (404), not `rights.denied`; nothing is written. `dismiss` of a
/// clerk answers the same. With a record the role is recognised as before (tested above).
#[test]
fn retry_and_dismiss_without_a_record_answer_no_record() {
    let responsible = || {
        let mut f = clerk("r-elsewhere");
        f.may = vec!["history@dms:RenderRecord".into(), "history@dms:UnpackRecord".into()];
        f
    };
    let system = carrier(doc("text/plain", &["dms:md"], json!({})), vec![]);
    let e = run(&responsible(), &system, "unpack").unwrap_err();
    assert!(e.contains("\"dms.no_record\""), "{e}");
    let e = dismiss(&responsible(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert!(e.contains("\"dms.no_record\""), "{e}");
    let e = dismiss(&clerk("r-a"), &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("\"dms.no_record\""), "{e}");
    assert_eq!(status_of("dms.no_record"), 404);
    assert!(system.ops().is_empty(), "{:?}", system.ops());
}

/// A later result of a drone empties `dismissed` (no flag beside `ok` or `failed`); a record never
/// dismissed gets no `dismissed` in its update.
#[test]
fn a_new_result_empties_the_dismissal() {
    let dismissed = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "skipped",
                            "mdTries": 3, "dismissed": true });
    let system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, dismissed)]);
    let state = crate::records::read_record_state(&system, RR, ID).unwrap();
    let attempt: serde_json::Map<String, Value> = [("mdOutcome".to_string(), json!("ok"))].into_iter().collect();
    let order = state.first_update(attempt.clone()).unwrap();
    let values = &order["ops"][0]["types"][RR];
    assert_eq!(values["mdOutcome"], "ok");
    assert!(values.get("dismissed").is_some_and(Value::is_null), "{order}");

    let plain = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 1 });
    let system = carrier(doc("application/pdf", &[], json!({})), vec![record(RR, RREC, ID, plain)]);
    let state = crate::records::read_record_state(&system, RR, ID).unwrap();
    let order = state.first_update(attempt).unwrap();
    assert!(order["ops"][0]["types"][RR].get("dismissed").is_none(), "{order}");
    let unpack = json!({ "unpackOutcome": "skipped", "unpackTries": 3, "unpackParts": 0, "unpackBytes": 0, "dismissed": true });
    let system = carrier(doc("application/zip", &[], json!({})), vec![record(UR, UREC, ID, unpack)]);
    let state = crate::records::read_record_state(&system, UR, ID).unwrap();
    let attempt: serde_json::Map<String, Value> = [("unpackOutcome".to_string(), json!("failed"))].into_iter().collect();
    let order = state.first_update(attempt).unwrap();
    assert!(order["ops"][0]["types"][UR].get("dismissed").is_some_and(Value::is_null), "{order}");
}

/// Last, `sweepRecords` settles documents with the mark of new content: a record of a kind the new
/// media type no longer has goes (a rendering record of what is a ZIP now, given up, with its task
/// part), and the mark is emptied when no record is left on earlier content; a record that waits
/// for a drone keeps the mark and is not written.
#[test]
fn sweep_records_settles_marked_documents() {
    let caller = clerk("r-dms");
    let mut zip = doc("application/zip", &[], json!({}));
    zip["parts"][0]["attributes"]["contentPending"] = json!("application/zip");
    let given_up = json!({ "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3, "inputSha256": "old" });
    let marked = |v: Value, given_up: Value| {
        let mut f = carrier(v.clone(), vec![record(RR, RREC, ID, given_up)]);
        f.query_items.push(v);
        f
    };
    let system = marked(zip, given_up.clone());
    let out = sweep_records(&caller, &system, &json!({ "after": "pending:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "marksCleared": 1, "next": format!("pending:{ID}") }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "delete", "id": RREC }),
            json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": null } } }),
        ]
    );
    // the part sweep goes on to the marked documents
    let system = sweep_carrier();
    let out = sweep_records(&caller, &system, &json!({ "after": "part:" })).unwrap();
    assert_eq!(out["next"], "pending:");
    // a PDF whose record is still on earlier content: nothing written, the mark stays
    let mut pdf = doc("application/pdf", &[], json!({}));
    pdf["parts"][0]["attributes"]["contentPending"] = json!("application/pdf");
    let system = marked(pdf, given_up);
    let out = sweep_records(&caller, &system, &json!({ "after": "pending:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 0 }));
    assert!(system.ops().is_empty());
}

/// `caughtUp` counts only for the content it was caught up to: a record that says `caughtUp` but
/// is on earlier content keeps the mark; one on the current content lets the sweep empty it (and
/// `caughtUp` with it). A record under a drone's lock leaves its document for the next sweep and
/// is counted in `locked`; the others of the page are settled.
#[test]
fn caught_up_counts_only_for_the_current_content() {
    let caller = clerk("r-dms");
    let marked = |input: &str| {
        let mut pdf = doc("application/pdf", &[], json!({}));
        pdf["parts"][0]["attributes"]["contentPending"] = json!("application/pdf");
        let mut f = carrier(
            pdf.clone(),
            vec![record(
                RR,
                RREC,
                ID,
                json!({ "mediaType": "application/pdf", "hasMd": false, "inputSha256": input, "caughtUp": true }),
            )],
        );
        f.query_items.push(pdf);
        f
    };
    let system = marked("old");
    let out = sweep_records(&caller, &system, &json!({ "after": "pending:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 0 }));
    assert!(system.ops().is_empty(), "{:?}", system.ops());
    let system = marked("abc");
    let out = sweep_records(&caller, &system, &json!({ "after": "pending:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 0, "marksCleared": 1, "next": format!("pending:{ID}") }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "update", "id": RREC, "types": { RR: { "caughtUp": null } } }),
            json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentPending": null } } }),
        ]
    );
    // the record under a drone's lock: as in the kernel, a refused order fails the whole call
    // (also if the code went on), so the call fails with the hint and writes nothing; the next
    // call from the same cursor tries the document again
    let mut system = marked("abc");
    system.fail_at = Some((RREC.into(), error("lock.held", "locked", json!({ "id": RREC }))));
    let e = super::fake::atomically(&[&caller, &system], || {
        sweep_records(&caller, &system, &json!({ "after": "pending:" }))
    })
    .unwrap_err();
    // the module's own error, so that the kernel keeps its params: the cursor past the document
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "dms.sweep_locked", "{e}");
    assert_eq!(status_of("dms.sweep_locked"), 409);
    assert_eq!(
        (
            v["params"]["skipped"].clone(),
            v["params"]["next"].clone(),
            v["params"]["lock"]["id"].clone()
        ),
        (json!(ID), json!(format!("pending:{ID}")), json!(RREC))
    );
    assert!(system.orders.borrow().is_empty());
    // a caller that tried often enough goes on with next: past the document, here to the end
    let out = super::fake::atomically(&[&caller, &system], || {
        sweep_records(&caller, &system, &json!({ "after": v["params"]["next"] }))
    })
    .unwrap();
    assert_eq!(out, json!({ "deleted": 0 }));
    assert!(system.orders.borrow().is_empty());
    system.fail_at = None;
    let out = super::fake::atomically(&[&caller, &system], || {
        sweep_records(&caller, &system, &json!({ "after": "pending:" }))
    })
    .unwrap();
    assert_eq!(out, json!({ "deleted": 0, "marksCleared": 1, "next": format!("pending:{ID}") }));
}

/// At most one marked document is written per call: the cursor goes on past it, and documents
/// before it that needed nothing are passed over.
#[test]
fn sweep_records_settles_one_document_per_call() {
    let caller = clerk("r-dms");
    let marked = |id: &str| {
        let mut d = doc("application/zip", &[], json!({}));
        d["id"] = json!(id);
        d["parts"][0]["attributes"]["contentPending"] = json!("application/zip");
        d
    };
    let mut system = carrier(
        doc("application/zip", &[], json!({})),
        vec![
            record(RR, "rr-a", "d-a", json!({ "mediaType": "application/pdf", "inputSha256": "old" })),
            record(RR, "rr-b", "d-b", json!({ "mediaType": "application/pdf", "inputSha256": "old" })),
        ],
    );
    for id in ["d-a", "d-b"] {
        system.views.insert(id.into(), marked(id));
        system.query_items.push(marked(id));
    }
    let out = sweep_records(&caller, &system, &json!({ "after": "pending:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "marksCleared": 1, "next": "pending:d-a" }));
    let out = sweep_records(&caller, &system, &json!({ "after": "pending:d-a" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "marksCleared": 1, "next": "pending:d-b" }));
}

/// `skip: true` passes over the first marked document that needs a write (a caller met a lock on
/// it often enough, and the error's `next` did not reach it) and settles the next one; the answer
/// names the document passed over, which writes nothing.
#[test]
fn sweep_records_skips_a_document_on_request() {
    let caller = clerk("r-dms");
    let marked = |id: &str| {
        let mut d = doc("application/zip", &[], json!({}));
        d["id"] = json!(id);
        d["parts"][0]["attributes"]["contentPending"] = json!("application/zip");
        d
    };
    let mut system = carrier(
        doc("application/zip", &[], json!({})),
        vec![
            record(RR, "rr-a", "d-a", json!({ "mediaType": "application/pdf", "inputSha256": "old" })),
            record(RR, "rr-b", "d-b", json!({ "mediaType": "application/pdf", "inputSha256": "old" })),
        ],
    );
    for id in ["d-a", "d-b"] {
        system.views.insert(id.into(), marked(id));
        system.query_items.push(marked(id));
    }
    // the lock on d-a's record: only a skip gets past it
    system.fail_at = Some(("rr-a".into(), error("lock.held", "locked", json!({ "id": "rr-a" }))));
    let out = super::fake::atomically(&[&caller, &system], || {
        sweep_records(&caller, &system, &json!({ "after": "pending:", "skip": true }))
    })
    .unwrap();
    assert_eq!(
        out,
        json!({ "deleted": 1, "marksCleared": 1, "skipped": "d-a", "next": "pending:d-b" })
    );
    assert!(
        system.ops().iter().all(|o| o["id"] != "rr-a" && o["id"] != "d-a"),
        "{:?}",
        system.ops()
    );
    let e = sweep_records(&caller, &system, &json!({ "after": "pending:", "skip": "yes" })).unwrap_err();
    assert!(e.contains("\"dms.bad_params\""), "{e}");
}

fn refer(f: &Fake, holder: &str, target: &str) {
    f.referrers
        .borrow_mut()
        .push((holder.into(), "tasks:Task".into(), "concerns".into(), target.into()));
}

/// An image or record a live reference points at stays when `retry` clears the rendering: the
/// other images go in the same order, which the kernel takes; the answer names the object for a
/// caller who reads it (the counts are the carrier's) and its task part stays with it.
#[test]
fn retry_render_leaves_a_referenced_image_and_names_it() {
    let view = doc("application/pdf", &["dms:md"], json!({ "images": ["i1", "i2", "i3"] }));
    let image = |id: &str| json!({ "id": id, "types": [{ "type": "dms:Image" }], "parts": [] });
    let system = carrier(view, vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf" }))])
        .with("i1", image("i1"))
        .with("i2", image("i2"))
        .with("i3", image("i3"));
    refer(&system, "task-x", "i2");
    // the clerk reads i2
    let caller = clerk("r-a").with("i2", image("i2"));
    let out = run(&caller, &system, "render").unwrap();
    assert_eq!(out["referenced"], json!({ "count": 1, "items": [{ "id": "i2" }] }));
    let ops = system.ops();
    assert_eq!(crate::blocked::deleted_ids(&ops), vec!["i1", "i3"]);
    assert!(
        !ops.iter().any(|o| o["id"] == "i2"),
        "nothing at i2, its task part neither: {ops:?}"
    );
    assert!(!system.poisoned.get());
    // a clerk who cannot read it gets the count only
    let system = carrier(
        doc("application/pdf", &["dms:md"], json!({ "images": ["i2"] })),
        vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf" }))],
    )
    .with("i2", image("i2"));
    refer(&system, "task-x", "i2");
    let out = run(&clerk("r-a"), &system, "render").unwrap();
    assert_eq!(out["referenced"], json!({ "count": 0, "items": [], "moreHidden": true }));

    // a record of a document without content
    let mut view = doc("application/pdf", &[], json!({}));
    view["content"] = Value::Null;
    let system = carrier(view, vec![record(RR, RREC, ID, json!({ "mediaType": "application/pdf" }))]);
    refer(&system, "task-x", RREC);
    let out = run(&clerk("r-a"), &system, "render").unwrap();
    assert_eq!(out["done"], "no_content");
    assert_eq!(out["referenced"], json!({ "count": 0, "items": [], "moreHidden": true }));
    assert!(system.orders.borrow().is_empty(), "nothing else to write");
}

/// `retry unpack`: a referenced part stays (named), the others and the record go, and the work is
/// attached with the last batch.
#[test]
fn retry_unpack_leaves_a_referenced_part() {
    let system = carrier(
        doc("application/zip", &["dms:md"], json!({ "parts": ["p1", "p2"] })),
        vec![record(UR, UREC, ID, json!({ "unpackOutcome": "ok" }))],
    )
    .with("p1", part("p1", ID, false))
    .with("p2", part("p2", ID, false));
    refer(&system, "task-x", "p1");
    let out = run(&clerk("r-a"), &system, "unpack").unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "kept": 0, "referenced": { "count": 0, "items": [], "moreHidden": true } })
    );
    let ops = system.ops();
    assert_eq!(crate::blocked::deleted_ids(&ops), vec!["p2", UREC]);
    assert!(ops.iter().any(|o| o["op"] == "attach" && o["type"] == "dms:UnpackPending"));
    assert!(!system.poisoned.get());
}

/// `sweepRecords`: a record without document that a live reference points at stays and is named;
/// the others of the page go.
#[test]
fn sweep_records_leaves_a_referenced_record() {
    let caller = clerk("r-dms");
    let gone = |id: &str, doc: &str| json!({ "id": id, "types": [{ "type": RR }], "parts": [{ "type": RR, "attributes": { "documentId": doc } }], "references": {} });
    let mut system = carrier(
        doc("application/pdf", &[], json!({})),
        vec![gone("rr-1", "gone-1"), gone("rr-3", "gone-3")],
    );
    system.rooms = json!({ "dms": "r-dms" });
    refer(&system, "task-x", "rr-3");
    let out = sweep_records(&caller, &system, &json!({})).unwrap();
    assert_eq!(
        out,
        json!({ "deleted": 1, "referenced": { "count": 0, "items": [], "moreHidden": true }, "next": "unpack:" })
    );
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": "rr-1" })]);
}
