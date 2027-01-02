use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::file::{Filing, check_file, file as run_file};
use crate::retry::{Retry, What, check_retry, check_sweep, start_retry};

/// The question that says "clerk in this room": only `dms:clerk` may create binders.
const WRITE_DOCS: &str = "create@dms:Binder";

fn doc(extra: Value) -> Value {
    let mut d = json!({ "id": ID, "rooms": ["r-a", "r-b"], "types": [{ "type": "dms:Document" }], "references": {} });
    for (k, v) in extra.as_object().unwrap() {
        d[k] = v.clone();
    }
    d
}

/// The carrier reads the document and the rooms; `r-src` is the room of a scan source.
fn carrier(view: Value) -> Fake {
    let room = |id: &str, refs: Value| json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs });
    let mut f = Fake::new(view)
        .with("r-a", room("r-a", json!({})))
        .with("r-b", room("r-b", json!({})))
        .with("r-c", room("r-c", json!({})))
        .with("r-src", room("r-src", json!({ "scanSource": ["s1"], "channel": ["s1"] })))
        .with(
            "s1",
            json!({ "id": "s1", "types": [{ "type": "dms:ScanSource" }, { "type": "dms:Channel" }], "references": { "room": ["r-src"], "channelRoom": ["r-src"] } }),
        )

        .with("r-ch", room("r-ch", json!({ "channel": ["c1"] })))
        .with(
            "c1",
            json!({ "id": "c1", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": ["r-ch"] } }),
        )
        .with("r-work", room("r-work", json!({})))
        .with("r-nobody", room("r-nobody", json!({})))
        .with("img", json!({ "id": "img", "types": [{ "type": "dms:Image" }] }));
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

/// A caller who reads the document and may do `(id, art)`.
fn caller(may: &[(&str, &str)]) -> Fake {
    let mut f = Fake::new(json!({ "id": ID })).with("img", json!({ "id": "img" }));
    f.may_on = may.iter().map(|(i, a)| (i.to_string(), a.to_string())).collect();
    f.room_ids = ["r-a", "r-b", "r-c", "r-src", "r-ch", "r-work", "r-nobody", "r-dms", "r-x"]
        .map(String::from)
        .to_vec();
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

fn file(c: &Fake, s: &Fake, p: Value) -> Result<Filing, String> {
    check_file(c, s, &p)
}

#[test]
fn file_needs_the_room_rights_and_writes_nothing() {
    let s = carrier(doc(json!({})));
    let ok = caller(&[("r-c", WRITE_DOCS), (ID, "write")]);
    assert_eq!(
        file(&ok, &s, json!({ "id": ID, "room": "r-c" })).unwrap(),
        Filing {
            id: ID.into(),
            room: "r-c".into(),
            from: None,
            unchanged: false,
            loose: 0,
            alignment: Default::default()
        }
    );
    // without the right in the target room
    let e = file(&caller(&[(ID, "write")]), &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // with from, the right there too
    let e = file(&ok, &s, json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap_err();
    assert!(e.contains("rights.denied") && e.contains("r-a"), "{e}");
    let both = caller(&[("r-c", WRITE_DOCS), ("r-a", WRITE_DOCS), (ID, "write")]);
    assert_eq!(
        file(&both, &s, json!({ "id": ID, "room": "r-c", "from": "r-a" }))
            .unwrap()
            .from
            .as_deref(),
        Some("r-a")
    );
    assert!(s.ops().is_empty() && both.ops().is_empty());
}

/// A reader who may not write the document gains nothing by placing it in a room where they write.
#[test]
fn file_refuses_a_reader_who_may_not_write_the_document() {
    let s = carrier(doc(json!({})));
    let e = file(&caller(&[("r-c", WRITE_DOCS)]), &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied") && e.contains("not frozen"), "{e}");
    // a frozen document: the room rights suffice
    let s = carrier(doc(json!({ "frozen": true })));
    assert!(file(&caller(&[("r-c", WRITE_DOCS)]), &s, json!({ "id": ID, "room": "r-c" })).is_ok());
}

#[test]
fn file_refuses_parts_foreign_types_and_reserved_rooms() {
    let all = caller(&[
        ("r-c", WRITE_DOCS),
        ("r-src", WRITE_DOCS),
        ("r-work", WRITE_DOCS),
        ("r-a", WRITE_DOCS),
        (ID, "write"),
    ]);
    let part = carrier(doc(json!({ "references": { "container": ["zip"] } })));
    assert!(
        file(&all, &part, json!({ "id": ID, "room": "r-c" }))
            .unwrap_err()
            .contains("dms.part_follows_whole")
    );
    let loose = carrier(doc(json!({ "references": { "containerOf": ["mail"] } })));
    assert!(
        file(&all, &loose, json!({ "id": ID, "room": "r-c" }))
            .unwrap_err()
            .contains("dms.part_follows_whole")
    );
    let mail = carrier(doc(json!({ "types": [{ "type": "dms:Document" }, { "type": "mail:Mail" }] })));
    let e = file(&all, &mail, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("dms.foreign_type") && e.contains("its own module"), "{e}");
    let s = carrier(doc(json!({ "rooms": ["r-a", "r-src", "r-work"] })));
    for (room, from) in [("r-work", None), ("r-src", None), ("r-c", Some("r-src")), ("r-c", Some("r-work"))] {
        let mut p = json!({ "id": ID, "room": room });
        if let Some(f) = from {
            p["from"] = json!(f);
        }
        let e = file(&all, &s, p).unwrap_err();
        assert!(
            e.contains("dms.reserved_room") && e.contains("\"status\":409"),
            "{room} {from:?}: {e}"
        );
    }
    // the rights come first: without them a reserved room is just denied
    let e = file(&caller(&[(ID, "write")]), &s, json!({ "id": ID, "room": "r-work" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // no work room in the tenant yet: filing works, the placeholder room stays reserved
    let mut s = carrier(doc(json!({})));
    s.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody" });
    assert!(file(&all, &s, json!({ "id": ID, "room": "r-c" })).is_ok());
    let all = caller(&[("r-c", WRITE_DOCS), ("r-nobody", WRITE_DOCS), (ID, "write")]);
    let e = file(&all, &s, json!({ "id": ID, "room": "r-nobody" })).unwrap_err();
    assert!(e.contains("dms.reserved_room") && e.contains("\"status\":409"), "{e}");
}

/// The question at a room is `create@dms:Binder`: a type right asked at a room is always false,
/// and `create@dms:Document` is held by importers as well.
#[test]
fn file_asks_for_the_clerk_in_the_room() {
    let s = carrier(doc(json!({})));
    // a type right at a room: the kernel answers false, so it cannot be the question
    let writer = caller(&[("r-c", "write@dms:Document"), (ID, "write")]);
    let e = file(&writer, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // an account with importer and reader: may create documents in the room and reads the
    // document, but is no clerk there
    let importer = caller(&[("r-c", "create@dms:Document"), (ID, "read")]);
    let e = file(&importer, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // even with the write right on the document
    let importer = caller(&[("r-c", "create@dms:Document"), (ID, "read"), (ID, "write")]);
    assert!(file(&importer, &s, json!({ "id": ID, "room": "r-c" })).is_err());
    // a channel administrator reads the room but creates no binders in it
    let admin = caller(&[("r-c", "read@base:Room"), ("r-c", "create@dms:Channel"), (ID, "write")]);
    let e = file(&admin, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(s.ops().is_empty());
    // the right to create binders alone makes the clerk (kernels from 0.13.0-beta.5 answer it as
    // an order decides it, also for a folder type)
    let binders = caller(&[("r-c", "create@dms:Binder"), (ID, "write")]);
    assert!(file(&binders, &s, json!({ "id": ID, "room": "r-c" })).is_ok());
}

/// The types `keeper` may place and remove, as `module.ts` declares them.
fn keeper_moves() -> Vec<String> {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    let line = &keeper[keeper
        .find(r#"art: ["place", "remove"], types: ["#)
        .expect("keeper places and removes")..];
    let from = line.find("types: [").unwrap() + 8;
    let types = &line[from..from + line[from..].find(']').unwrap()];
    types.split(',').map(|t| t.trim().trim_matches('"').to_string()).collect()
}

/// The types the carrier held `place` and `remove` on up to 0.7.0-alpha.16.
const MOVES_ALPHA16: [&str; 6] = [
    "dms:Document",
    "dms:Image",
    "dms:Rendition",
    "dms:UnpackAttempt",
    "dms:UnpackPendingFailure",
    "dms:EInvoicePendingFailure",
];

/// After the checks, the carrier places (without `from`) or moves (with `from`) and answers the
/// rooms it reads afterwards. The kernel checks `place` and `remove` per explicit type of the
/// object, also types of other modules attached to a document (a task, a facet), so the carrier
/// holds them on every type since 0.7.0-alpha.17.
#[test]
fn file_moves_as_the_carrier() {
    let moves = keeper_moves();
    assert_eq!(moves, ["*"], "place and remove on every type");
    let rendered = doc(json!({ "types": [{ "type": "dms:Document" }, { "type": "dms:Rendition" }] }));
    let mut s = carrier(rendered.clone());
    s.moves = Some(moves.clone());
    let clerk = caller(&[("r-c", WRITE_DOCS), ("r-a", WRITE_DOCS), (ID, "write")]);
    let out = run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-b"] }));
    assert_eq!(s.ops(), vec![json!({ "op": "place", "id": ID, "room": "r-c" })]);
    assert!(clerk.ops().is_empty(), "the caller moves nothing");
    let mut s = carrier(rendered.clone());
    s.moves = Some(moves.clone());
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(s.ops(), vec![json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" })]);
    // there already: nothing written
    let mut s = carrier(rendered.clone());
    s.moves = Some(moves.clone());
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-a" })).unwrap();
    assert!(s.ops().is_empty());
    // the parts move with the document without a right of their own (kernel 0.13.0-beta.3)
    let mut with_image = doc(json!({ "references": { "images": ["img"] } }));
    with_image["types"] = json!([{ "type": "dms:Document" }]);
    let mut s = carrier(with_image.clone());
    s.moves = Some(moves.clone());
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c" })).unwrap();
    let mut s = carrier(with_image);
    s.moves = Some(MOVES_ALPHA16.iter().filter(|t| **t != "dms:Image").map(|t| t.to_string()).collect());
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c" })).unwrap();
    // the attached record type of an earlier version needs no right of its own either: one
    // original type of the object suffices
    let rendered_later = doc(json!({ "types": [{ "type": "dms:Document" }, { "type": "dms:Rendition", "later": true }] }));
    let mut s = carrier(rendered_later.clone());
    s.moves = Some(vec!["dms:Document".to_string()]);
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c" })).unwrap();
    // a right only on the attached type moves nothing
    let mut s = carrier(rendered_later);
    s.moves = Some(vec!["dms:Rendition".to_string()]);
    let e = run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    let _ = rendered;
}

/// What `system` reads under the kernel's read rule: the module's types, the task part and its
/// marks and rooms; never another module's facet.
fn system_reads() -> Vec<String> {
    [
        "dms:Document",
        "dms:Image",
        "dms:Rendition",
        "tasks:Task",
        "tasks:Open",
        "tasks:Escalation",
        "base:Room",
    ]
    .map(String::from)
    .to_vec()
}

/// A document with an attached task (`tasks:Task` and its mark `tasks:Open`) is filed: the task's
/// types do not make it another module's object, and the carrier places every type. With the
/// rights of 0.7.0-alpha.16 the kernel refused the move. A facet of another module, which the
/// carrier `system` does not even see in its view, still refuses: the types are read as `facets`.
#[test]
fn file_moves_a_document_with_a_task() {
    let tasked = doc(json!({ "types": [{ "type": "dms:Document" }, { "type": "tasks:Task" }, { "type": "tasks:Open" }] }));
    let clerk = caller(&[("r-c", WRITE_DOCS), ("r-a", WRITE_DOCS), (ID, "write")]);
    let mut s = carrier(tasked.clone());
    s.moves = Some(keeper_moves());
    s.reads = Some(system_reads());
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(s.ops(), vec![json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" })]);
    assert!(
        s.trace.borrow().iter().any(|t| t == &format!("types {ID}")),
        "the types are read in full"
    );
    // since kernel 0.13.0-beta.3 one original type suffices: the rights of 0.7.0-alpha.16 move it
    let mut s = carrier(tasked);
    s.moves = Some(MOVES_ALPHA16.iter().map(|t| t.to_string()).collect());
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    // a facet of another module: `system`'s view does not show it, the reader of every type does
    let faceted = doc(json!({ "types": [{ "type": "dms:Document" }, { "type": "tasks:Task" }, { "type": "acc:InvoiceData" }] }));
    let mut s = carrier(faceted);
    s.moves = Some(keeper_moves());
    s.reads = Some(system_reads());
    let seen = crate::view::type_names(&crate::Host::get(&s, ID).unwrap());
    assert!(!seen.iter().any(|t| t == "acc:InvoiceData"), "{seen:?}");
    s.trace.borrow_mut().clear();
    let e = run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("dms.foreign_type") && e.contains("acc:InvoiceData"), "{e}");
    assert!(s.ops().is_empty());
    // the same for linking to and moving with a channel
    let types = |ts: &[&str]| json!({ "types": ts.iter().map(|t| json!({ "type": t })).collect::<Vec<_>>() });
    assert!(!crate::channel::has_foreign_type(&types(&[
        "dms:Document",
        "tasks:Task",
        "tasks:Escalation"
    ])));
    assert!(crate::channel::has_foreign_type(&types(&[
        "dms:Document",
        "tasks:Task",
        "acc:InvoiceData"
    ])));
}

/// Without a reader of every type (`Host::all_types` not given) the module moves nothing.
#[test]
fn without_a_reader_of_every_type_nothing_moves() {
    struct Blind<'a>(&'a super::fake::Fake);
    impl crate::Host for Blind<'_> {
        fn get_view(&self, id: &str) -> Result<Value, String> {
            self.0.get_view(id)
        }
        fn order(&self, ops: &Value) -> Result<Value, String> {
            self.0.order(ops)
        }
        fn rooms(&self) -> Result<Value, String> {
            self.0.rooms()
        }
        fn me(&self) -> Result<String, String> {
            self.0.me()
        }
    }
    let s = carrier(doc(json!({})));
    let e = crate::file::check_movable(&Blind(&s), &crate::Host::get(&s, ID).unwrap(), ID).unwrap_err();
    assert!(e.contains("dms.types_unknown"), "{e}");
}

/// The right as `module.ts` states it, exactly: `place` and `remove` on every type at the root.
#[test]
fn keeper_places_and_removes_every_type() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert_eq!(keeper.matches(r#""place""#).count(), 1, "one right with place");
    assert!(keeper.contains(r#"{ sign: "+", art: ["place", "remove"], types: ["*"], room: "root" },"#));
    // no other profile places or removes
    let profiles = &flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()];
    assert_eq!(profiles.matches(r#""place""#).count(), 1, "only keeper");
}

/// Only documents are filed; the target is a room the carrier can read; `from` is a room of the
/// document; a document in `room` already needs nothing.
#[test]
fn file_takes_documents_into_rooms_only() {
    let s = carrier(doc(json!({})));
    let all = caller(&[
        ("r-c", WRITE_DOCS),
        ("img", WRITE_DOCS),
        ("r-a", WRITE_DOCS),
        ("r-x", WRITE_DOCS),
        (ID, "write"),
        ("img", "write"),
    ]);
    let e = file(&all, &s, json!({ "id": "img", "room": "r-c" })).unwrap_err();
    assert!(e.contains("dms.not_a_document") && e.contains("\"status\":409"), "{e}");
    // a room the carrier cannot read: denied; an object that is no room: a parameter error
    assert!(
        file(&all, &s, json!({ "id": ID, "room": "r-x" }))
            .unwrap_err()
            .contains("rights.denied")
    );
    let e = file(&all, &s, json!({ "id": ID, "room": "img" })).unwrap_err();
    assert!(e.contains("dms.bad_params") && e.contains("not a room"), "{e}");
    // from not among the document's rooms
    let e = file(&all, &s, json!({ "id": ID, "room": "r-a", "from": "r-c" })).unwrap_err();
    assert!(e.contains("dms.bad_params") && e.contains("one of the document's rooms"), "{e}");
    // there already: unchanged
    assert!(file(&all, &s, json!({ "id": ID, "room": "r-a" })).unwrap().unchanged);
}

#[test]
fn file_checks_its_parameters_and_the_callers_read_right() {
    let s = carrier(doc(json!({})));
    let ok = caller(&[("r-c", WRITE_DOCS), (ID, "write")]);
    assert!(file(&ok, &s, json!({ "id": ID })).unwrap_err().contains("dms.bad_params"));
    assert!(
        file(&ok, &s, json!({ "id": ID, "room": "r-c", "from": "r-c" }))
            .unwrap_err()
            .contains("dms.bad_params")
    );
    let blind = Fake {
        may: vec![WRITE_DOCS.into(), "write".into()],
        ..Fake::default()
    };
    assert!(
        file(&blind, &s, json!({ "id": ID, "room": "r-c" }))
            .unwrap_err()
            .contains("object.not_found")
    );
}

/// `retry` needs the write right on documents in at least one room of the document; the rooms come
/// from the carrier, the question goes to the caller per room.
#[test]
fn retry_needs_write_on_documents_in_a_room_of_the_document() {
    let s = carrier(doc(json!({})));
    let clerk = caller(&[("r-b", WRITE_DOCS)]);
    assert_eq!(
        check_retry(&clerk, &s, &json!({ "id": ID, "what": "unpack" })).unwrap(),
        Retry::Proceed {
            id: ID.into(),
            what: What::Unpack,
            rooms: vec!["r-a".into(), "r-b".into()]
        }
    );
    // a renderer: read and derive on the document, write on the record, no room right (with a
    // record, so that the role check runs: without one the answer is `dms.no_record`)
    let with_record = |s: Fake| {
        let rec = json!({ "id": "rec-1", "types": [{ "type": "dms:RenderRecord" }],
                          "parts": [{ "type": "dms:RenderRecord", "attributes": { "documentId": ID } }] });
        let mut s = s.with("rec-1", rec.clone());
        s.query_items.push(rec);
        s
    };
    for frozen in [false, true] {
        let s = with_record(carrier(doc(json!({ "frozen": frozen }))));
        let renderer = caller(&[(ID, "read"), (ID, "derive"), ("rec-1", "write"), (ID, "write@dms:RenderRecord")]);
        let e = check_retry(&renderer, &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
        assert!(e.contains("rights.denied"), "frozen {frozen}: {e}");
    }
    // the right in a room the document does not lie in counts for nothing
    let e = check_retry(
        &caller(&[("r-c", WRITE_DOCS)]),
        &with_record(carrier(doc(json!({})))),
        &json!({ "id": ID, "what": "render" }),
    )
    .unwrap_err();
    assert!(e.contains("rights.denied"));
    let e = check_retry(&caller(&[("r-c", WRITE_DOCS)]), &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("dms.no_record"), "{e}");
    assert!(
        check_retry(&clerk, &s, &json!({ "id": ID, "what": "both" }))
            .unwrap_err()
            .contains("dms.bad_params")
    );
    assert!(
        check_retry(&clerk, &s, &json!({ "id": ID }))
            .unwrap_err()
            .contains("dms.bad_params")
    );
}

/// A document the caller cannot read (here: deleted) is `done` only for a caller who reads a record
/// of it and is a clerk in the module room or responsible for the record; any other caller gets the
/// answer for an unknown id.
#[test]
fn retry_on_a_gone_document_needs_the_right_of_sweeping() {
    let rec =
        |id: &str, t: &str| json!({ "id": id, "types": [{ "type": t }], "parts": [{ "type": t, "attributes": { "documentId": ID } }] });
    let mut s = carrier(doc(json!({})));
    s.views.remove(ID);
    s.query_items = vec![rec("rr", "dms:RenderRecord"), rec("ur", "dms:UnpackRecord")];
    let mut clerk = caller(&[("r-dms", WRITE_DOCS)]);
    clerk.views.remove(ID);
    // no record it reads: nothing tells the id from an unknown one
    let e = check_retry(&clerk, &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert_eq!(e, crate::not_found(ID));
    clerk.query_items = s.query_items.clone();
    assert_eq!(
        check_retry(&clerk, &s, &json!({ "id": ID, "what": "render" })).unwrap(),
        Retry::Gone {
            id: ID.into(),
            what: What::Render,
            heal: true
        }
    );
    let mut other = caller(&[("r-a", WRITE_DOCS)]);
    other.views.remove(ID);
    other.query_items = s.query_items.clone();
    let e = check_retry(&other, &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert_eq!(e, crate::not_found(ID));
    assert!(s.ops().is_empty());
    // the start deletes the records of both kinds, answered with done
    let (_, answer) = start_retry(&clerk, &s, &json!({ "id": ID, "what": "render" })).unwrap();
    assert_eq!(answer, Some(json!({ "id": ID, "done": "document_gone" })));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "delete", "id": "rr" }), json!({ "op": "delete", "id": "ur" })]
    );
}

#[test]
fn sweeping_records_needs_write_on_documents_in_the_module_room() {
    let clerk = caller(&[("r-dms", WRITE_DOCS)]);
    assert_eq!(check_sweep(&clerk, &json!({})).unwrap(), None);
    assert_eq!(check_sweep(&clerk, &json!({ "after": "rec-9" })).unwrap().as_deref(), Some("rec-9"));
    let renderer = caller(&[(ID, "read"), (ID, "derive"), ("rec-1", "write")]);
    assert!(check_sweep(&renderer, &json!({})).unwrap_err().contains("rights.denied"));
    assert!(check_sweep(&clerk, &json!({ "after": 5 })).unwrap_err().contains("dms.bad_params"));
}

/// `from` while the document lies in `room` already: refused before the kernel is asked.
#[test]
fn file_with_from_takes_a_document_out_of_from_when_it_lies_in_room_already() {
    // in r-a and r-b; filing into r-a from r-b is the way out of r-b: the kernel's move places
    // (nothing to do, the placement exists) and removes from r-b, so only r-a is left
    let s = carrier(doc(json!({})));
    let clerk = caller(&[("r-a", WRITE_DOCS), ("r-b", WRITE_DOCS), (ID, "write")]);
    let f = file(&clerk, &s, json!({ "id": ID, "room": "r-a", "from": "r-b" })).unwrap();
    assert!(!f.unchanged);
    assert_eq!(f.from.as_deref(), Some("r-b"));
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-a", "from": "r-b" })).unwrap();
    assert_eq!(s.ops(), vec![json!({ "op": "move", "id": ID, "room": "r-a", "from": "r-b" })]);
}

/// A document of an earlier version still carries an attached rendition until `upgradeStock`
/// detaches it; a clerk who may write documents files it, as the clerk may change it. The check
/// asks for `write` on the document type only, not on every explicit type of the object.
#[test]
fn a_document_with_an_attached_record_of_an_earlier_version_is_filed() {
    let types = json!([{ "type": "dms:Document" }, { "type": "dms:Rendition" }]);
    let s = carrier(doc(json!({ "types": types })));
    let mut clerk = caller(&[("r-c", WRITE_DOCS), (ID, "write@dms:Document")]);
    clerk.views.insert(ID.into(), json!({ "id": ID, "types": types }));
    assert!(file(&clerk, &s, json!({ "id": ID, "room": "r-c" })).is_ok());
    // write on the document type is still needed
    let mut reader = caller(&[("r-c", WRITE_DOCS)]);
    reader.views.insert(ID.into(), json!({ "id": ID, "types": types }));
    let e = file(&reader, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
}

/// An object of a subtype of `dms:Document` (here a mail attachment, as the kernel shows it): the
/// write check asks for `write@dms:Document`, which a right on documents gives for the subtype as
/// well; the object is then refused only because another module moves it.
#[test]
fn filing_an_object_of_a_subtype_asks_write_on_the_document_type() {
    let types = json!([{ "type": "mail:MailAttachment" }]);
    let parts = json!([{ "type": "dms:Document", "attributes": {} }, { "type": "mail:MailAttachment", "attributes": {} }]);
    let s = carrier(doc(json!({ "types": types, "parts": parts })));
    let mut clerk = caller(&[("r-c", WRITE_DOCS), (ID, "write")]);
    clerk.views.insert(ID.into(), json!({ "id": ID, "types": types }));
    let e = file(&clerk, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("\"dms.foreign_type\""), "{e}");
    // without write on documents: refused at the write check
    let mut reader = caller(&[("r-c", WRITE_DOCS)]);
    reader.views.insert(ID.into(), json!({ "id": ID, "types": types }));
    let e = file(&reader, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
}

/// The room of a channel (end `channel`, also an adopted channel of another module) is refused as
/// target and as `from`, with the hint that a channel's documents come through `channel`.
#[test]
fn file_refuses_the_rooms_of_channels() {
    let c = caller(&[("r-ch", WRITE_DOCS), ("r-c", WRITE_DOCS), ("r-a", WRITE_DOCS), (ID, "write")]);
    let s = carrier(doc(json!({ "rooms": ["r-a", "r-ch"] })));
    for (room, from, param) in [("r-ch", None, "room"), ("r-c", Some("r-ch"), "from")] {
        let mut p = json!({ "id": ID, "room": room });
        if let Some(f) = from {
            p["from"] = json!(f);
        }
        let e = file(&c, &s, p).unwrap_err();
        assert!(
            e.contains("dms.reserved_room") && e.contains(&format!("\"param\":\"{param}\"")) && e.contains("come through channel"),
            "{room}: {e}"
        );
    }
    assert!(file(&c, &s, json!({ "id": ID, "room": "r-c", "from": "r-a" })).is_ok());
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// The kernel's rule for moving since 0.13.0-beta.3, as the test host holds it: `place` and
/// `remove` on `*` or on one type the object has carried since its creation; a type attached later
/// (a task) never counts. A document with an attached task is moved by a carrier whose right names
/// only `dms:Document`; a right only on the attached task type moves nothing.
#[test]
fn a_document_with_an_attached_task_moves_by_its_own_type_only() {
    let tasked = doc(json!({ "types": [
        { "type": "dms:Document" },
        { "type": "tasks:Task", "later": true },
        { "type": "tasks:Open", "later": true },
    ] }));
    let clerk = caller(&[("r-c", WRITE_DOCS), ("r-a", WRITE_DOCS), (ID, "write")]);
    let mut s = carrier(tasked.clone());
    s.moves = Some(vec!["dms:Document".to_string()]);
    run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(s.ops(), vec![json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" })]);
    for only in ["tasks:Task", "tasks:Open"] {
        let mut s = carrier(tasked.clone());
        s.moves = Some(vec![only.to_string()]);
        let e = run_file(&clerk, &s, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap_err();
        assert!(e.contains("rights.denied"), "{e}");
        // the refused order is the kernel's whole refusal: nothing of it stands
        assert!(s.poisoned.get(), "{:?}", s.ops());
    }
}

/// A write-protected document (kernel 0.13.0-beta.7, `protectedBy` on its view): none of its own
/// placements lies outside a protection, though it also lies in a free room (through its whole or
/// a placement rule). `file` without `from` answers `room.protected` naming `protectedBy`, not
/// `rights.denied`; without `protectedBy` and with one free room the refusal stays.
#[test]
fn file_of_a_write_protected_document_answers_room_protected() {
    let mut s = carrier(doc(json!({ "protectedBy": "r-top" })));
    s.protected = vec![("r-a".into(), "r-top".into())];
    let c = caller(&[("r-c", WRITE_DOCS)]);
    let e = file(&c, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["art"].as_str(), v["params"]["room"].as_str()),
        (Some("room.protected"), Some("write"), Some("r-top")),
        "{e}"
    );
    assert!(s.ops().is_empty());
    let mut s = carrier(doc(json!({})));
    s.protected = vec![("r-a".into(), "r-top".into())];
    let e = file(&c, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
}

/// A protected room: the caller's clerk question answers no there, and `file` answers the kernel's
/// `room.protected` (naming the protecting room and the art) instead of `rights.denied`, for the
/// target room (`place`), for `from` (`remove`) and for a document whose rooms are protected
/// (`write`). The question is asked as the caller, then as the carrier; a refusal with no protected
/// room behind it stays `rights.denied`, and nothing is written.
#[test]
fn file_answers_room_protected_for_a_protected_room() {
    let mut s = carrier(doc(json!({})));
    s.protected = vec![("r-c".into(), "r-c".into()), ("r-a".into(), "r-top".into())];
    // the caller does not know the rooms: the carrier answers
    let mut c = caller(&[(ID, "write")]);
    c.protection_unknown = true;
    // it reads the room it names (else it learns nothing of it, below)
    c.views
        .insert("r-c".into(), json!({ "id": "r-c", "types": [{ "type": "base:Room" }] }));
    let e = file(&c, &s, json!({ "id": ID, "room": "r-c" })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "room.protected", "{e}");
    assert_eq!(v["params"]["room"], "r-c");
    assert_eq!(v["params"]["art"], "place");
    assert_eq!(v["status"], 403);
    assert_eq!(*c.protection_asked.borrow(), vec!["r-c".to_string()]);
    assert_eq!(*s.protection_asked.borrow(), vec!["r-c".to_string()]);
    // `from` protected through a room above it
    let c = caller(&[("r-d", WRITE_DOCS), (ID, "write")]);
    let mut s2 = carrier(doc(json!({})));
    s2.views
        .insert("r-d".into(), json!({ "id": "r-d", "types": [{ "type": "base:Room" }] }));
    let mut c2 = c;
    c2.protected = vec![("r-a".into(), "r-top".into())];
    c2.views
        .insert("r-a".into(), json!({ "id": "r-a", "types": [{ "type": "base:Room" }] }));
    let e = file(&c2, &s2, json!({ "id": ID, "room": "r-d", "from": "r-a" })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
        (Some("room.protected"), Some("r-top"), Some("remove")),
        "{e}"
    );
    // one of the document's rooms protected, the other not: the kernel would write it through
    // the other one, so the caller lacks the right itself
    let mut c3 = caller(&[("r-c", WRITE_DOCS)]);
    c3.protected = vec![("r-b".into(), "r-b".into())];
    let e = file(&c3, &carrier(doc(json!({}))), json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // every room of the document protected: its write is refused for the protection
    c3.protected = vec![("r-b".into(), "r-b".into()), ("r-a".into(), "r-top".into())];
    let e = file(&c3, &carrier(doc(json!({}))), json!({ "id": ID, "room": "r-c" })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["art"].as_str(), v["params"]["room"].as_str()),
        (Some("room.protected"), Some("write"), Some("r-top")),
        "{e}"
    );
    // a room the caller does not read: the old answer, nothing asked as the carrier
    let mut s4 = carrier(doc(json!({})));
    s4.protected = vec![("r-hidden".into(), "r-hidden".into())];
    let c4 = caller(&[(ID, "write")]);
    let e = file(&c4, &s4, json!({ "id": ID, "room": "r-hidden" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(s4.protection_asked.borrow().is_empty());
    // nothing protected: the refusal stays
    let e = file(
        &caller(&[(ID, "write")]),
        &carrier(doc(json!({}))),
        json!({ "id": ID, "room": "r-c" }),
    )
    .unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(s.ops().is_empty() && s2.ops().is_empty());
}
