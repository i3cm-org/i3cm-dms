use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::file::{Filing, check_file};
use crate::retry::{Retry, What, check_retry, check_sweep};

const WRITE_DOCS: &str = "write@dms:Document";

fn doc(extra: Value) -> Value {
    let mut d = json!({ "id": ID, "rooms": ["r-a", "r-b"], "types": [{ "type": "dms:Document" }], "references": {} });
    for (k, v) in extra.as_object().unwrap() {
        d[k] = v.clone();
    }
    d
}

/// The carrier reads the document and the rooms; `r-src` is the room of a scan source.
fn carrier(view: Value) -> Fake {
    let mut f = Fake::new(view)
        .with("r-a", json!({ "id": "r-a", "references": {} }))
        .with("r-b", json!({ "id": "r-b", "references": {} }))
        .with("r-c", json!({ "id": "r-c", "references": {} }))
        .with("r-src", json!({ "id": "r-src", "references": { "scanSource": ["s1"] } }))
        .with("r-work", json!({ "id": "r-work", "references": {} }));
    f.rooms = json!({ "dms": "r-dms", "dms/work": "r-work" });
    f
}

/// A caller who reads the document and may do `(id, art)`.
fn caller(may: &[(&str, &str)]) -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = may.iter().map(|(i, a)| (i.to_string(), a.to_string())).collect();
    f.rooms = json!({ "dms": "r-dms", "dms/work": "r-work" });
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
            from: None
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
    let all = caller(&[("r-c", WRITE_DOCS), ("r-src", WRITE_DOCS), ("r-work", WRITE_DOCS), (ID, "write")]);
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
    let s = carrier(doc(json!({})));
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
            .contains("not_found")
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
    // a renderer: read and derive on the document, write on the record, no room right
    for frozen in [false, true] {
        let s = carrier(doc(json!({ "frozen": frozen })));
        let renderer = caller(&[(ID, "read"), (ID, "derive"), ("rec-1", "write"), (ID, "write@dms:RenderRecord")]);
        let e = check_retry(&renderer, &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
        assert!(e.contains("rights.denied"), "frozen {frozen}: {e}");
    }
    // the right in a room the document does not lie in counts for nothing
    let e = check_retry(&caller(&[("r-c", WRITE_DOCS)]), &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("rights.denied"));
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

#[test]
fn retry_on_a_gone_document_needs_the_right_of_sweeping() {
    let mut s = carrier(doc(json!({})));
    s.views.remove(ID);
    let clerk = caller(&[("r-dms", WRITE_DOCS)]);
    assert_eq!(
        check_retry(&clerk, &s, &json!({ "id": ID, "what": "render" })).unwrap(),
        Retry::Gone {
            id: ID.into(),
            what: What::Render
        }
    );
    let e = check_retry(&caller(&[("r-a", WRITE_DOCS)]), &s, &json!({ "id": ID, "what": "render" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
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
