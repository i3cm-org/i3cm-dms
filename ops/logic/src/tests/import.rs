use serde_json::{Value, json};

use super::fake::Fake;
use crate::{Host, import};

const NOW: &str = "2026-11-28T21:30:00Z";
const SRC: &str = "5c0e0000-0000-4000-8000-000000000001";
const ROOM: &str = "room-src";
const DOC: &str = "doc-new";

/// A scan source of 0.5, a channel of kind `scanner` since 0.6.0, in `state`.
pub fn channel_view(state: &str) -> Value {
    json!({ "id": SRC, "types": [{ "type": "dms:ScanSource" }, { "type": "dms:Channel" }],
            "parts": [{ "type": "dms:Channel", "attributes": { "name": "Scanner", "kind": "scanner", "state": state } }],
            "references": { "room": [ROOM], "channelRoom": [ROOM] } })
}

fn source_view() -> Value {
    channel_view("active")
}

fn doc_view() -> Value {
    json!({
        "id": DOC,
        "parts": [ { "type": "dms:Document", "attributes": { "title": "x" } } ],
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
    json!({ "id": id, "created_at": created, "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": refs })
}

fn hosts(others: Vec<Value>) -> (Fake, Fake) {
    // an importer: may create documents (in the channel's room among others), reads no channel
    let mut caller = Fake::default()
        .creating(json!({ "dms-import": DOC }))
        .with("c1", json!({ "id": "c1" }))
        .with("c2", json!({ "id": "c2" }));
    caller.may = vec!["create@dms:Document".into()];
    let mut system = Fake::default().with(SRC, source_view()).with(DOC, doc_view());
    // the plain rooms the tests import into: the carrier reads them after the caller's create
    for r in ["r", "r1", "r2", "room-project", "room-dms", "room-nobody", "room-work"] {
        system
            .views
            .insert(r.into(), json!({ "id": r, "types": [{ "type": "base:Room" }], "references": {} }));
    }
    system.query_items = std::iter::once(
        json!({ "id": DOC, "created_at": NOW, "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": {} }),
    )
    .chain(others)
    .collect();
    (caller, system)
}

/// `import` in one order: an error takes back what the call ordered, as the kernel does.
fn in_order(caller: &Fake, system: &Fake, p: &Value) -> Result<Value, String> {
    super::fake::atomically(&[caller, system], || import(caller, system, p, NOW))
}

fn params() -> Value {
    json!({ "ticket": "tk_1", "mediaType": "Application/PDF; x=y", "filename": "scan.pdf", "channel": SRC, "concerns": ["c1", "c1", "c2"] })
}

#[test]
fn the_callers_order_comes_before_any_write_of_the_carrier() {
    let (caller, system) = hosts(vec![]);
    let out = import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": DOC }));
    assert_eq!(
        caller.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-import", "room": ROOM, "types": { "dms:Document": { "title": "scan.pdf" } } }),
            json!({ "op": "content", "id": "dms-import", "mediaType": "application/pdf", "ticket": "tk_1", "filename": "scan.pdf" }),
            json!({ "op": "link", "reference": "dms:Document.concerns", "from": "dms-import", "to": "c1" }),
            json!({ "op": "link", "reference": "dms:Document.concerns", "from": "dms-import", "to": "c2" }),
        ]
    );
    let orders = system.orders.borrow();
    assert_eq!(
        orders[0],
        json!([{ "op": "hold", "id": SRC }]),
        "serialize per channel before anything is written"
    );
    assert_eq!(
        orders[1],
        json!([{ "op": "link", "reference": "dms:Document.channel", "from": DOC, "to": SRC }])
    );
    // the new document holds no channel yet when it is linked
    super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &system.ops()).unwrap();
    // no `contentHash` and no time at the channel any more
    assert_eq!(orders.len(), 2);
    assert_eq!(
        system.queries.borrow()[0]["where"],
        "_content.sha256 = 'abc' and not(_content.mediaType = 'message/rfc822')"
    );
}

#[test]
fn a_caller_without_rights_never_reaches_the_carriers_writes() {
    struct Denied;
    impl crate::Host for Denied {
        fn get_view(&self, _id: &str) -> Result<Value, String> {
            Err("object.not_found".into())
        }
        fn order(&self, _ops: &Value) -> Result<Value, String> {
            Err("rights.denied".into())
        }
        fn may(&self, _id: &str, art: &str) -> Result<bool, String> {
            Ok(art == "create@dms:Document")
        }
    }
    let (_, system) = hosts(vec![]);
    let mut p = params();
    p.as_object_mut().unwrap().remove("concerns");
    assert_eq!(import(&Denied, &system, &p, NOW).unwrap_err(), "rights.denied");
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "hold", "id": SRC })],
        "the channel held, no write of the carrier"
    );
}

#[test]
fn unknown_sources_and_sources_without_room_get_one_answer() {
    let (caller, mut system) = hosts(vec![]);
    let mut p = params();
    p["channel"] = json!("5c0e0000-0000-4000-8000-000000000099");
    let e1 = in_order(&caller, &system, &p).unwrap_err();
    system.views.insert(SRC.into(), json!({ "id": SRC, "references": {} }));
    let e2 = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(e1.contains("dms.bad_channel") && e2.contains("dms.bad_channel"), "{e1} {e2}");
    assert!(e1.contains("\"status\":404"), "{e1}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// Duplicates are found by the kernel's content hash (`_content.sha256`), which a redaction
/// rewrites, never by the deprecated `contentHash`: a document whose content was replaced (or
/// redacted) but still carries the old key is no duplicate, a mail with the same bytes neither;
/// the module writes no `contentHash`.
#[test]
fn duplicates_are_found_by_the_kernels_content_hash() {
    let mut redacted = other("redacted", "2025-01-01T00:00:00Z", None, None);
    redacted["content"]["sha256"] = json!("0ther");
    redacted["parts"] = json!([{ "type": "dms:Document", "attributes": { "contentHash": "sha256:abc" } }]);
    let mut mail = other("mail", "2025-01-02T00:00:00Z", None, None);
    mail["content"]["mediaType"] = json!("message/rfc822");
    let (caller, system) = hosts(vec![redacted, mail, other("same", "2026-01-01T00:00:00Z", None, None)]);
    let out = import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": DOC }), "the original is not readable for the importer");
    let ops = system.ops();
    assert!(
        ops.contains(&json!({ "op": "link", "reference": "dms:Document.duplicateOf", "from": DOC, "to": "same" })),
        "{ops:?}"
    );
    assert!(
        !ops.iter().any(|o| o["types"]["dms:Document"].get("contentHash").is_some()),
        "{ops:?}"
    );
    // a document of the same hash only in the old key: no duplicate
    let mut stale = other("stale", "2025-01-01T00:00:00Z", None, None);
    stale["content"]["sha256"] = json!("0ther");
    stale["parts"] = json!([{ "type": "dms:Document", "attributes": { "contentHash": "sha256:abc" } }]);
    let (caller, system) = hosts(vec![stale]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert!(
        !system.ops().iter().any(|o| o["reference"] == "dms:Document.duplicateOf"),
        "{:?}",
        system.ops()
    );
}

/// A file already imported from the same scan source is stored again and points to the original,
/// reported only if readable: nothing refuses a duplicate any more.
#[test]
fn a_duplicate_from_the_same_source_is_stored_with_the_original_only_if_readable() {
    let (caller, system) = hosts(vec![other("old", "2026-01-01T00:00:00Z", Some(SRC), None)]);
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
    assert_eq!(
        system.ops().last().unwrap(),
        &json!({ "op": "link", "reference": "dms:Document.duplicateOf", "from": DOC, "to": "old" })
    );

    let (caller, system) = hosts(vec![other("old", "2026-01-01T00:00:00Z", Some(SRC), None)]);
    let caller = caller.with("old", json!({ "id": "old" }));
    assert_eq!(
        import(&caller, &system, &params(), NOW).unwrap(),
        json!({ "id": DOC, "duplicateOf": "old" })
    );
}

#[test]
fn duplicates_beyond_the_first_page_are_found() {
    let mut others: Vec<Value> = (0..250)
        .map(|i| other(&format!("o{i:03}"), "2026-01-02T00:00:00Z", Some("s2"), Some("o000")))
        .collect();
    others.push(other("same", "2026-01-03T00:00:00Z", Some(SRC), Some("o000")));
    let (caller, system) = hosts(others);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "o000");
    assert!(system.queries.borrow().len() >= 3, "paged");
}

#[test]
fn the_original_is_the_oldest_by_time_not_by_string() {
    // "…00Z" sorts after "…00.500Z" as a string, but is earlier
    let (caller, system) = hosts(vec![
        other("b-later", "2026-01-01T10:00:00.500Z", Some("s2"), None),
        other("z-earlier", "2026-01-01T10:00:00Z", Some("s3"), None),
        other("a-offset", "2026-01-01T11:00:00.100+01:00", Some("s4"), None),
    ]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "z-earlier");
}

#[test]
fn duplicate_from_another_source_points_to_the_original_reported_only_if_readable() {
    let (caller, system) = hosts(vec![
        other("b", "2026-01-02T00:00:00Z", Some("src-2"), None),
        other("a", "2026-01-01T00:00:00Z", None, None),
        other("c", "2026-01-03T00:00:00Z", Some("src-3"), Some("a")),
    ]);
    let out = import(&caller, &system, &params(), NOW).unwrap();
    assert!(out.get("duplicateOf").is_none(), "the caller cannot read the original");
    assert_eq!(
        system.ops().last().unwrap(),
        &json!({ "op": "link", "reference": "dms:Document.duplicateOf", "from": DOC, "to": "a" })
    );

    let (caller, system) = hosts(vec![other("a", "2026-01-01T00:00:00Z", None, None)]);
    let caller = caller.with("a", json!({ "id": "a" }));
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap()["duplicateOf"], "a");
}

#[test]
fn equal_creation_times_choose_the_smallest_id() {
    let (caller, system) = hosts(vec![
        other("y", "2026-01-01T00:00:00Z", Some("s2"), None),
        other("x", "2026-01-01T00:00:00Z", Some("s3"), None),
    ]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "x");
}

#[test]
fn when_all_duplicates_point_to_an_original_that_one_is_taken() {
    let (caller, system) = hosts(vec![other("c", "2026-01-01T00:00:00Z", Some("s2"), Some("root"))]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "root");
}

#[test]
fn without_a_source_nothing_is_refused_and_the_room_defaults_to_the_module_room() {
    let (caller, system) = hosts(vec![other("old", "2026-01-01T00:00:00Z", None, None)]);
    let p = json!({ "ticket": "u", "mediaType": "image/png", "room": "r1" });
    let out = in_order(&caller, &system, &p).unwrap();
    assert_eq!(out["id"], DOC);
    assert_eq!(caller.ops()[0]["room"], "r1");
    assert_eq!(caller.ops()[0]["types"]["dms:Document"]["title"], "Document 2026-11-28");
    assert!(!system.ops().iter().any(|o| o["reference"] == "dms:Document.source"));

    let (mut caller, system) = hosts(vec![]);
    caller.rooms = json!({ "dms": "room-dms" });
    import(&caller, &system, &json!({ "ticket": "u", "mediaType": "image/png" }), NOW).unwrap();
    assert_eq!(caller.ops()[0]["room"], "room-dms");

    let (caller, system) = hosts(vec![]);
    let e = import(&caller, &system, &json!({ "ticket": "u", "mediaType": "image/png" }), NOW).unwrap_err();
    assert!(e.contains("dms.no_module_room"), "{e}");
    assert!(caller.ops().is_empty());
}

#[test]
fn parameters_are_checked_before_anything_is_read_or_written() {
    let (caller, system) = hosts(vec![]);
    let many: Vec<String> = (0..=crate::import::MAX_CONCERNS).map(|i| format!("c{i}")).collect();
    for (p, param) in [
        (json!({ "mediaType": "a/b", "room": "r" }), "ticket"),
        (json!({ "ticket": "u", "room": "r" }), "mediaType"),
        (json!({ "ticket": "u", "mediaType": "; charset=utf-8", "room": "r" }), "mediaType"),
        (json!({ "ticket": "u", "mediaType": "pdf", "room": "r" }), "mediaType"),
        (
            json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "documentDate": "28.11.2026" }),
            "documentDate",
        ),
        (
            json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "documentDate": "2026-02-30" }),
            "documentDate",
        ),
        (
            json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "concerns": "c1" }),
            "concerns",
        ),
        (
            json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "concerns": [123, "c1"] }),
            "concerns",
        ),
        (
            json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "concerns": many }),
            "concerns",
        ),
        (json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "title": 7 }), "title"),
        (json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "sender": ["x"] }), "sender"),
        (json!({ "ticket": "u", "mediaType": "a/b", "channel": SRC, "room": "r" }), "room"),
        (json!({ "ticket": "u", "mediaType": "a/b", "source": SRC, "room": "r" }), "source"),
        (json!({ "ticket": "u", "mediaType": "a/b", "source": "not-an-id" }), "source"),
    ] {
        let e = in_order(&caller, &system, &p).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{param}: {e}");
    }
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

#[test]
fn title_and_date_are_taken_over() {
    let (caller, system) = hosts(vec![]);
    let p = json!({ "ticket": "u", "mediaType": "a/b", "room": "r", "title": " Invoice ", "documentDate": "2024-02-29", "sender": "ACME" });
    in_order(&caller, &system, &p).unwrap();
    assert_eq!(
        caller.ops()[0]["types"]["dms:Document"],
        json!({ "title": "Invoice", "documentDate": "2024-02-29", "sender": "ACME" })
    );
}

#[test]
fn media_types_are_normalized() {
    assert_eq!(crate::normalize_media_type("Text/Plain; charset=UTF-8"), "text/plain");
    assert_eq!(crate::normalize_media_type("application/pdf"), "application/pdf");
}

#[test]
fn concerns_the_caller_cannot_read_are_refused_before_anything_is_written() {
    let (mut caller, system) = hosts(vec![]);
    caller.views.remove("c2");
    let e = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(
        e.contains("dms.concern_not_readable") && e.contains("\"status\":422") && e.contains("\"hint\""),
        "{e}"
    );
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

#[test]
fn errors_carry_hint_and_status() {
    let (caller, mut system) = hosts(vec![]);
    system.views.insert(SRC.into(), channel_view("paused"));
    let e: Value = serde_json::from_str(&import(&caller, &system, &params(), NOW).unwrap_err()).unwrap();
    assert_eq!(e["status"], 409);
    assert!(e["hint"].is_string() && e["params"]["hint"].is_string());
}

/// The module's reserved rooms are refused as `room`, as `file` refuses them: the placeholder room
/// `dms-nobody` stays empty, and the work room (once the tenant has it) holds records only.
#[test]
fn import_refuses_the_reserved_rooms() {
    for (rooms, room) in [
        (json!({ "dms": "room-dms", "dms-nobody": "room-nobody" }), "room-nobody"),
        (
            json!({ "dms": "room-dms", "dms-nobody": "room-nobody", "dms-work": "room-work" }),
            "room-work",
        ),
    ] {
        let (mut caller, mut system) = hosts(vec![]);
        caller.rooms = rooms.clone();
        system.rooms = rooms;
        let p = json!({ "ticket": "tk_1", "mediaType": "application/pdf", "room": room });
        let e = in_order(&caller, &system, &p).unwrap_err();
        assert!(
            e.contains("\"dms.reserved_room\"") && e.contains("\"status\":409") && e.contains("hint"),
            "{room}: {e}"
        );
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{room}: nothing written");
    }
    // another room of the tenant is taken
    let (mut caller, mut system) = hosts(vec![]);
    caller.rooms = json!({ "dms": "room-dms", "dms-nobody": "room-nobody" });
    system.rooms = caller.rooms.clone();
    let p = json!({ "ticket": "tk_1", "mediaType": "application/pdf", "room": "room-project" });
    in_order(&caller, &system, &p).unwrap();
    assert_eq!(caller.ops()[0]["room"], "room-project");
}

/// The former parameter `upload` is refused with a hint, not ignored; the ticket is passed on to
/// the kernel's `content` operation.
#[test]
fn import_refuses_upload_and_passes_the_ticket_on() {
    let (caller, system) = hosts(vec![]);
    let mut p = params();
    p["upload"] = json!("tk_1");
    let e = in_order(&caller, &system, &p).unwrap_err();
    assert!(
        e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"upload\"") && e.contains("ticket"),
        "{e}"
    );
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    // upload alone, without ticket: refused as upload as well
    let e = import(&caller, &system, &json!({ "upload": "tk_1", "mediaType": "a/b", "room": "r" }), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"upload\""), "{e}");
    let (caller, system) = hosts(vec![]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert!(
        caller
            .ops()
            .iter()
            .any(|o| o["op"] == "content" && o["ticket"] == "tk_1" && o.get("upload").is_none())
    );
}

/// No error of `import` names a content hash: the duplicate key is read only with the document.
#[test]
fn no_error_of_import_names_a_hash() {
    let mut errors = vec![];
    let (caller, mut system) = hosts(vec![other("old", "2026-01-01T00:00:00Z", Some(SRC), None)]);
    system.views.insert(SRC.into(), channel_view("retired"));
    errors.push(import(&caller, &system, &params(), NOW).unwrap_err());
    let (caller, mut system) = hosts(vec![]);
    system.views.insert(SRC.into(), json!({ "id": SRC, "references": {} }));
    errors.push(import(&caller, &system, &params(), NOW).unwrap_err());
    let (caller, system) = hosts(vec![]);
    let mut p = params();
    p["concerns"] = json!(["c9"]);
    errors.push(in_order(&caller, &system, &p).unwrap_err());
    let mut p = params();
    p["upload"] = json!("x");
    errors.push(in_order(&caller, &system, &p).unwrap_err());
    let (mut caller, mut system) = hosts(vec![]);
    caller.rooms = json!({ "dms-nobody": "room-nobody" });
    system.rooms = caller.rooms.clone();
    errors.push(
        import(
            &caller,
            &system,
            &json!({ "ticket": "t", "mediaType": "a/b", "room": "room-nobody" }),
            NOW,
        )
        .unwrap_err(),
    );
    assert_eq!(errors.len(), 5);
    for e in errors {
        assert!(!e.contains("sha256") && !e.contains("abc"), "{e}");
    }
}

/// The room of a scan source is refused as `room`: its documents come with `channel`.
#[test]
fn import_refuses_the_room_of_a_scan_source() {
    let (mut caller, mut system) = hosts(vec![]);
    caller.rooms = json!({ "dms": "room-dms", "dms-nobody": "room-nobody" });
    system.rooms = caller.rooms.clone();
    system.views.insert(
        ROOM.into(),
        json!({ "id": ROOM, "types": [{ "type": "base:Room" }], "references": { "scanSource": [SRC], "channel": [SRC] } }),
    );
    let p = json!({ "ticket": "tk_1", "mediaType": "application/pdf", "room": ROOM });
    // a caller the kernel does not let create there gets the kernel's refusal of the create, as
    // for a room that does not exist: nothing tells it what the room is
    caller.rights = Some(vec![]);
    let e = in_order(&caller, &system, &p).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && !e.contains("reserved"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    // with the right to create documents there, the module's refusal, after the create, which
    // the refusal takes back
    caller.rights = None;
    caller.may_on.push((ROOM.into(), "create@dms:Document".into()));
    let e = in_order(&caller, &system, &p).unwrap_err();
    assert!(e.contains("\"dms.reserved_room\"") && e.contains("\"status\":409"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    // with channel, the same room is where the document goes
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(caller.ops()[0]["room"], ROOM);
}

/// `channel` with a document id of a channel: the document goes to the channel's room, the
/// carrier holds the channel, writes no time at it and links `channel` (conformance
/// `import-channel-ok`).
#[test]
fn import_into_a_channel() {
    let (caller, system) = hosts(vec![]);
    let mut p = params();
    p["channel"] = json!(SRC);
    assert_eq!(in_order(&caller, &system, &p).unwrap(), json!({ "id": DOC }));
    assert_eq!(caller.ops()[0]["room"], ROOM);
    assert_eq!(system.orders.borrow()[0], json!([{ "op": "hold", "id": SRC }]));
    assert_eq!(
        system.orders.borrow()[1],
        json!([{ "op": "link", "reference": "dms:Document.channel", "from": DOC, "to": SRC }])
    );
    assert!(!system.ops().iter().any(|o| o["reference"] == "dms:Document.source"));
}

/// A paused channel answers `dms.channel_paused` (409, `wait`), a retired one
/// `dms.channel_retired` (409, `stop`), before anything is written; a channel with a fault takes
/// documents, and so does one `failing` under an earlier version (conformance
/// `import-channel-paused`, `import-channel-retired`, `report-failing-goes-on`).
#[test]
fn paused_and_retired_channels_take_nothing_faulty_ones_do() {
    for (state, id) in [("paused", "dms.channel_paused"), ("retired", "dms.channel_retired")] {
        let (caller, mut system) = hosts(vec![]);
        system.views.insert(SRC.into(), channel_view(state));
        let e = import(&caller, &system, &params(), NOW).unwrap_err();
        assert!(
            e.contains(&format!("\"{id}\"")) && e.contains("\"status\":409") && e.contains("hint"),
            "{e}"
        );
        assert!(caller.ops().is_empty() && system.ops().is_empty(), "{state}: nothing written");
        assert_eq!(crate::status_of(id), 409);
    }
    let (caller, mut system) = hosts(vec![]);
    system.views.insert(SRC.into(), channel_view("failing"));
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
    let (caller, mut system) = hosts(vec![]);
    system.views.insert(SRC.into(), with_fault(channel_view("active"), 5));
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
}

/// A part of type `t` attached to a view.
fn with_part(mut v: Value, t: &str, attrs: Value) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": t }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": t, "attributes": attrs }));
    v
}

fn with_fault(v: Value, run: i64) -> Value {
    with_part(
        v,
        "dms:ChannelFault",
        json!({ "code": "scanner.offline", "since": NOW, "lastAt": NOW, "run": run }),
    )
}

/// A live carrier with the module room `r-dms` above the channel's room, so that the channel has a
/// task of the module.
fn live_hosts(channel: Value) -> (Fake, Fake) {
    let (caller, mut system) = hosts(vec![]);
    let mut channel = channel;
    channel["_version"] = json!(7);
    system.views.insert(SRC.into(), channel);
    system.views.insert(
        ROOM.into(),
        json!({ "id": ROOM, "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
    );
    system.rooms = json!({ "dms": "r-dms" });
    system.live = true;
    (caller, system)
}

fn open_task() -> Value {
    json!({ "subject": "s", "status": "open", "role": "dms:intakeResponsible" })
}

/// An import into a channel that stores its document takes the channel's fault off: the carrier's
/// orders before stay as they were (the channel held, the link `channel`), then an order of its
/// own from a fresh read, bound to the channel's version, and the task after it; refused items stay. A channel
/// `failing` under an earlier version gets its fields emptied, without a fault, and keeps its
/// refused items in `dms:RejectedCases`. A channel without a fault gets no further write.
#[test]
fn an_import_takes_the_fault_and_the_task_off() {
    let faulty = with_part(
        with_part(with_fault(channel_view("active"), 3), "tasks:Task", open_task()),
        "dms:RejectedCases",
        json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1 }),
    );
    let (caller, system) = live_hosts(faulty);
    import(&caller, &system, &params(), NOW).unwrap();
    let orders = system.orders.borrow().clone();
    assert_eq!(orders[0], json!([{ "op": "hold", "id": SRC }]));
    assert_eq!(
        orders[1],
        json!([{ "op": "link", "reference": "dms:Document.channel", "from": DOC, "to": SRC }])
    );
    assert_eq!(
        orders[2],
        json!({ "ops": [{ "op": "detach", "id": SRC, "type": "dms:ChannelFault" }], "expectVersions": { SRC: 7 } })
    );
    assert!(system.ops().contains(&json!({ "op": "detach", "id": SRC, "type": "tasks:Task" })));
    let now = system.get(SRC).unwrap();
    assert!(crate::view::has_type(&now, "dms:RejectedCases"));
    assert!(!crate::view::has_type(&now, "dms:ChannelFault") && !crate::view::has_type(&now, "tasks:Task"));

    // the fields of an earlier version: emptied, no fault attached first
    let mut legacy = with_part(channel_view("failing"), "tasks:Task", open_task());
    legacy["parts"][0]["attributes"]["errorRun"] = json!(3);
    legacy["parts"][0]["attributes"]["rejectedCases"] = json!([{ "code": "x", "ref": "a" }]);
    legacy["parts"][0]["attributes"]["rejectedOpen"] = json!(1);
    let (caller, system) = live_hosts(legacy);
    import(&caller, &system, &params(), NOW).unwrap();
    let second = system.orders.borrow()[2].clone();
    assert_eq!(
        second["ops"][0],
        json!({ "op": "update", "id": SRC, "types": { "dms:Channel": { "state": "active", "errorRun": null, "rejectedCases": null, "rejectedOpen": null } } })
    );
    assert_eq!(
        second["ops"][1],
        json!({ "op": "attach", "id": SRC, "type": "dms:RejectedCases", "values": { "cases": [{ "code": "x", "ref": "a" }], "open": 1, "reportedAt": null } })
    );
    assert!(!system.ops().iter().any(|o| o["type"] == "dms:ChannelFault"));
    assert!(system.ops().contains(&json!({ "op": "detach", "id": SRC, "type": "tasks:Task" })));

    // no fault: the carrier's orders as before, nothing else
    let (caller, system) = hosts(vec![]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.orders.borrow().len(), 2);
}

/// Two imports into a channel with a fault: the second finds the fault gone (the first took it off,
/// or a report `ok` or `resolveChannel` did) and plans nothing from what it read before; it links
/// its document and comes through.
#[test]
fn a_second_import_after_the_fault_is_gone_still_links_its_document() {
    let (caller, system) = live_hosts(with_part(with_fault(channel_view("active"), 4), "tasks:Task", open_task()));
    import(&caller, &system, &params(), NOW).unwrap();
    let before = system.orders.borrow().len();
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
    let orders = system.orders.borrow();
    assert_eq!(orders.len(), before + 2, "only the hold and the link: {:?}", &orders[before..]);
    assert_eq!(orders[before], json!([{ "op": "hold", "id": SRC }]));
    assert_eq!(
        orders[before + 1],
        json!([{ "op": "link", "reference": "dms:Document.channel", "from": DOC, "to": SRC }])
    );
}

/// A duplicate in its own channel is stored like any document, so it takes the channel's fault and
/// its task off as well.
#[test]
fn a_duplicate_import_takes_the_fault_and_the_task_off() {
    let dup = other("d-old", "2026-01-01T00:00:00Z", Some(SRC), None);
    let (caller, mut system) = live_hosts(with_part(with_fault(channel_view("active"), 4), "tasks:Task", open_task()));
    system.query_items.push(dup);
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
    let ops = system.ops();
    assert!(
        ops.contains(&json!({ "op": "link", "reference": "dms:Document.duplicateOf", "from": DOC, "to": "d-old" })),
        "{ops:?}"
    );
    let now = system.get(SRC).unwrap();
    assert!(!crate::view::has_type(&now, "dms:ChannelFault") && !crate::view::has_type(&now, "tasks:Task"));
}

/// An id that is no channel (an unconverted, frozen scan source; any other object), a channel
/// without a room and an unknown id get one answer, `dms.bad_channel` (conformance
/// `import-bad-channel`).
#[test]
fn objects_that_are_no_channel_are_bad_channels() {
    let frozen_source = json!({ "id": SRC, "frozen": true, "types": [{ "type": "dms:ScanSource" }], "references": { "room": [ROOM] } });
    let mut roomless = channel_view("active");
    roomless["references"] = json!({});
    for view in [frozen_source, roomless] {
        let (caller, mut system) = hosts(vec![]);
        system.views.insert(SRC.into(), view.clone());
        let e = import(&caller, &system, &params(), NOW).unwrap_err();
        assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

#[test]
fn channel_parameters_are_checked() {
    let (caller, system) = hosts(vec![]);
    for (p, param) in [
        (
            json!({ "ticket": "u", "mediaType": "a/b", "channel": SRC, "source": "5c0e0000-0000-4000-8000-000000000002" }),
            "source",
        ),
        (json!({ "ticket": "u", "mediaType": "a/b", "channel": SRC, "room": "r" }), "room"),
        (json!({ "ticket": "u", "mediaType": "a/b", "channel": "not-an-id" }), "channel"),
        (json!({ "ticket": "u", "mediaType": "a/b", "channel": 5 }), "channel"),
    ] {
        let e = in_order(&caller, &system, &p).unwrap_err();
        assert!(
            e.contains(&format!("\"param\":\"{param}\"")) && e.contains("dms.bad_params"),
            "{param}: {e}"
        );
    }
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// The same content in the same channel is stored and points to the original, found by `channel`
/// and, for documents stored before 0.6.0, by `source` (conformance `import-duplicate-same-channel`).
#[test]
fn duplicates_in_the_same_channel_by_channel_or_source() {
    let by_channel = json!({ "id": "old", "created_at": "2026-01-01T00:00:00Z", "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": { "channel": [SRC] } });
    let by_source = other("old", "2026-01-01T00:00:00Z", Some(SRC), None);
    for o in [by_channel, by_source] {
        let (caller, system) = hosts(vec![o.clone()]);
        let caller = caller.with("old", json!({ "id": "old" }));
        let mut p = params();
        p["channel"] = json!(SRC);
        assert_eq!(in_order(&caller, &system, &p).unwrap(), json!({ "id": DOC, "duplicateOf": "old" }));
        assert_eq!(system.ops().last().unwrap()["to"], "old");
    }
    // another channel: stored, pointing to the original
    let (caller, system) = hosts(vec![
        json!({ "id": "old", "created_at": "2026-01-01T00:00:00Z", "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": { "channel": ["other"] } }),
    ]);
    import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(system.ops().last().unwrap()["to"], "old");
}

/// The room of a channel is refused as `room`, like that of a scan source.
#[test]
fn import_refuses_the_room_of_a_channel() {
    let (mut caller, mut system) = hosts(vec![]);
    caller.rooms = json!({ "dms": "room-dms" });
    system.rooms = caller.rooms.clone();
    system.views.insert(
        "room-ch".into(),
        json!({ "id": "room-ch", "types": [{ "type": "base:Room" }], "references": { "channel": ["ch"] } }),
    );
    system.views.insert(
        "ch".into(),
        json!({ "id": "ch", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": ["room-ch"] } }),
    );
    let p = json!({ "ticket": "tk_1", "mediaType": "application/pdf", "room": "room-ch" });
    let e = in_order(&caller, &system, &p).unwrap_err();
    assert!(e.contains("\"dms.reserved_room\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// More than 10,000 documents with the same content no longer refuse the import: the document is
/// stored without `duplicateOf`, also with a document of the same channel among those read.
#[test]
fn beyond_the_duplicate_limit_the_document_is_stored_without_duplicate_of() {
    let n = crate::import::DUPLICATE_PAGES * 100 + 5;
    let many = |same: bool| -> Vec<Value> {
        (0..n)
            .map(|i| {
                let src = if same && i == 3 { SRC } else { "s2" };
                other(&format!("o{i:05}"), "2026-01-02T00:00:00Z", Some(src), None)
            })
            .collect()
    };
    let (caller, system) = hosts(many(false));
    let caller = caller.with("o00000", json!({ "id": "o00000" }));
    let out = import(&caller, &system, &params(), NOW).unwrap();
    assert_eq!(out, json!({ "id": DOC }), "stored, without duplicateOf");
    assert!(!system.ops().iter().any(|o| o["reference"] == "dms:Document.duplicateOf"));
    assert_eq!(
        system.queries.borrow().len(),
        crate::import::DUPLICATE_PAGES,
        "the search stops at the limit"
    );
    let (caller, system) = hosts(many(true));
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
    assert!(!system.ops().iter().any(|o| o["reference"] == "dms:Document.duplicateOf"));
}

/// A channel of another module whose import creates other types takes no documents of
/// `dms:import`: `dms.bad_channel` with a hint, as `mayIngest` and `myChannels` would not offer it.
#[test]
fn a_channel_for_other_types_takes_no_documents() {
    let (caller, mut system) = hosts(vec![]);
    let mut v = channel_view("active");
    v["parts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["type"] == "dms:Channel")
        .unwrap()["attributes"]["ingestTypes"] = json!(["mail:Mail", "mail:MailAttachment"]);
    system.views.insert(SRC.into(), v.clone());
    let e = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(e.contains("\"dms.bad_channel\"") && e.contains("another module"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    // with dms:Document among the types, it takes them
    v["parts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["type"] == "dms:Channel")
        .unwrap()["attributes"]["ingestTypes"] = json!(["mail:Mail", "dms:Document"]);
    let (mut caller, mut system) = hosts(vec![]);
    caller.may.push("create@mail:Mail".into());
    system.views.insert(SRC.into(), v);
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
}

/// A caller who may not deliver into the channel learns `rights.denied` when it reads the channel,
/// else the answer for an unknown id; never the channel's state.
#[test]
fn the_rights_come_before_the_state() {
    let (_, mut unknown) = hosts(vec![]);
    unknown.views.remove(SRC);
    let unknown_answer = import(&Fake::default(), &unknown, &params(), NOW).unwrap_err();
    for state in ["active", "paused", "retired"] {
        let (mut caller, mut system) = hosts(vec![]);
        caller.may = vec![];
        system.views.insert(SRC.into(), channel_view(state));
        let e = import(&caller, &system, &params(), NOW).unwrap_err();
        assert_eq!(e, unknown_answer, "{state}: an unreadable channel is an unknown id");
        caller.views.insert(SRC.into(), channel_view(state));
        let e = import(&caller, &system, &params(), NOW).unwrap_err();
        assert!(e.contains("\"rights.denied\"") && !e.contains("channel_"), "{state}: {e}");
        assert!(caller.ops().is_empty() && system.ops().is_empty());
    }
}

/// The former parameter `source` is refused with the module's error for a bad parameter, naming
/// it, before anything is read or written: alone, together with `channel` (also naming the same
/// id) and with `room`. A scanner station that still sends it fails loudly instead of having its
/// documents land in the module room; `null` counts as not given.
#[test]
fn import_refuses_the_parameter_source() {
    for extra in [json!({}), json!({ "channel": SRC }), json!({ "room": ROOM })] {
        let (caller, system) = hosts(vec![]);
        let mut p = json!({ "ticket": "tk_1", "mediaType": "application/pdf", "source": SRC });
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        let e = in_order(&caller, &system, &p).unwrap_err();
        assert!(
            e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"source\"") && e.contains("\"status\":400") && e.contains("channel"),
            "{extra}: {e}"
        );
        assert!(
            caller.ops().is_empty() && system.ops().is_empty() && system.queries.borrow().is_empty(),
            "{extra}"
        );
    }
    let (caller, system) = hosts(vec![]);
    let mut p = params();
    p["source"] = Value::Null;
    assert_eq!(in_order(&caller, &system, &p).unwrap(), json!({ "id": DOC }));
    assert_eq!(caller.ops()[0]["room"], ROOM);
}

/// Documents of other modules' types never come through a channel: `types` is refused before
/// anything is written.
#[test]
fn import_refuses_types_of_other_modules() {
    let (caller, system) = hosts(vec![]);
    let mut p = params();
    p["types"] = json!(["mail:Mail"]);
    let e = in_order(&caller, &system, &p).unwrap_err();
    assert!(e.contains("\"dms.bad_params\"") && e.contains("\"types\""), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

/// Another module may import twice in one order: each document has a local name of its own.
#[test]
fn two_imports_in_one_order_use_names_of_their_own() {
    let (caller, system) = hosts(vec![]);
    let mut second = params();
    second["ticket"] = json!("tk_2");
    let out = super::fake::atomically(&[&caller, &system], || {
        import(&caller, &system, &params(), NOW)?;
        import(&caller, &system, &second, NOW)
    });
    assert!(out.as_ref().err().is_none_or(|e| !e.contains("order.duplicate_ref")), "{out:?}");
    let refs: Vec<String> = caller
        .orders
        .borrow()
        .iter()
        .flat_map(|o| o.as_array().cloned().unwrap_or_default())
        .filter(|o| o["op"] == "create")
        .map(|o| o["ref"].to_string())
        .collect();
    assert_eq!(refs.len(), 2);
    let real = crate::local_ref(&caller, "dms-import", &["tk_1"]);
    assert!(real.starts_with("dms-import-") && real != crate::local_ref(&caller, "dms-import", &["tk_1"]));
}

/// No code of the module writes `contentHash` any more (deprecated since 0.6.0-alpha.3): the only
/// write left is the step `contentHash` of `upgradeStock`, which removes it.
#[test]
fn nothing_writes_content_hash() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut writes = vec![];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        for (n, line) in src.lines().enumerate() {
            if line.contains("DOCUMENT: {") && line.contains("\"contentHash\"") {
                writes.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    assert_eq!(writes.len(), 1, "{writes:#?}");
    assert!(
        writes[0].contains("upgrade.rs") && writes[0].contains("\"contentHash\": null"),
        "{writes:#?}"
    );
}

/// The channel's room is read again after the hold: the kernel holds the channel until the order
/// ends, so a move in between gives the room the import uses.
#[test]
fn an_import_reads_the_room_after_the_hold() {
    let (caller, system) = hosts(vec![]);
    import(&caller, &system, &params(), NOW).unwrap();
    let trace = system.trace.borrow();
    let hold = trace.iter().position(|t| *t == format!("order hold {SRC}")).unwrap();
    assert!(
        trace[hold + 1..].iter().any(|t| *t == format!("get {SRC}")),
        "the channel read after the hold: {trace:?}"
    );
}

/// An import into a channel holds the channel as the carrier before anything is written: the hold
/// is the carrier's first order, it writes nothing at the channel (no time), and it needs `write` on
/// one of the channel's types. A lock someone else holds on the channel refuses the import before
/// the caller wrote anything. Without a channel nothing is held.
#[test]
fn an_import_holds_its_channel() {
    let (caller, mut system) = hosts(vec![]);
    system.rights = Some(vec![
        "write@dms:Channel".into(),
        "write@dms:Document".into(),
        "read@dms:Channel".into(),
        "read@dms:ScanSource".into(),
        "read@dms:Document".into(),
    ]);
    import(&caller, &system, &params(), NOW).unwrap();
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "hold", "id": SRC }));
    assert!(
        !ops.iter().any(|o| o["id"] == SRC && o["op"] != "hold"),
        "nothing written at the channel: {ops:?}"
    );

    // without a write right on the channel's types the kernel refuses the hold
    let (caller, mut system) = hosts(vec![]);
    system.rights = Some(vec!["write@dms:Document".into(), "read@dms:Channel".into()]);
    let e = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && e.contains("\"art\":\"write\""), "{e}");
    assert!(caller.ops().is_empty());

    // a lock of someone else on the channel: refused before the caller writes
    let (caller, mut system) = hosts(vec![]);
    system.fail_at = Some((SRC.into(), crate::error("lock.held", "the object is locked", json!({ "id": SRC }))));
    let e = import(&caller, &system, &params(), NOW).unwrap_err();
    assert!(e.contains("lock.held"), "{e}");
    assert!(caller.ops().is_empty());

    // no channel, nothing held
    let (caller, system) = hosts(vec![]);
    import(
        &caller,
        &system,
        &json!({ "ticket": "u", "mediaType": "image/png", "room": "r1" }),
        NOW,
    )
    .unwrap();
    assert!(!system.ops().iter().any(|o| o["op"] == "hold"), "{:?}", system.ops());
}

/// Two imports of the same file into one channel, one after the other as the hold makes them run:
/// the second sees the first (committed with its link `channel`) and points to it; both are stored.
#[test]
fn two_imports_into_one_channel_see_each_other() {
    // the first import: no other document with the content yet
    let (caller, system) = hosts(vec![]);
    assert_eq!(import(&caller, &system, &params(), NOW).unwrap(), json!({ "id": DOC }));
    assert_eq!(system.ops()[0], json!({ "op": "hold", "id": SRC }));
    assert!(!system.ops().iter().any(|o| o["reference"] == "dms:Document.duplicateOf"));

    // the second waited for the first: its search finds the first document in the same channel
    const SECOND: &str = "doc-second";
    let mut caller = Fake::default()
        .creating(json!({ "dms-import": SECOND }))
        .with("c1", json!({ "id": "c1" }))
        .with("c2", json!({ "id": "c2" }))
        .with(DOC, json!({ "id": DOC }));
    caller.may = vec!["create@dms:Document".into()];
    let mut second_view = doc_view();
    second_view["id"] = json!(SECOND);
    let mut system = Fake::default().with(SRC, source_view()).with(SECOND, second_view);
    system.query_items = vec![
        json!({ "id": DOC, "created_at": NOW, "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": { "channel": [SRC] } }),
        json!({ "id": SECOND, "created_at": "2026-11-28T21:30:01Z", "content": { "sha256": "abc", "mediaType": "application/pdf" }, "references": { "channel": [SRC] } }),
    ];
    assert_eq!(
        import(&caller, &system, &params(), "2026-11-28T21:30:01Z").unwrap(),
        json!({ "id": SECOND, "duplicateOf": DOC })
    );
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "hold", "id": SRC }));
    assert_eq!(
        ops.last().unwrap(),
        &json!({ "op": "link", "reference": "dms:Document.duplicateOf", "from": SECOND, "to": DOC })
    );
}

/// An import into a channel whose room is protected: the importer's `create` question answers no
/// under the protection. The answer is the kernel's `room.protected` (art `create`, the protecting
/// room) instead of `dms.bad_channel` for an importer that reads no channel, and instead of
/// `rights.denied` for one that reads it, so that a scanner keeps its file and tries again later.
/// Nothing is written. Without the protection the answers stay.
#[test]
fn an_import_into_a_protected_channel_room_answers_room_protected() {
    let (mut caller, mut system) = hosts(vec![]);
    system.rooms = json!({ "dms": "room-dms" });
    // an importer at the module room: the protection of the channel's room takes its right there
    caller.may.clear();
    caller.may_on = vec![("room-dms".into(), "create@dms:Document".into())];
    // the importer does not know the channel's room: the carrier answers
    caller.protection_unknown = true;
    system.protected = vec![(ROOM.into(), ROOM.into())];
    let mut p = params();
    p.as_object_mut().unwrap().remove("concerns");
    let e = in_order(&caller, &system, &p).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
        (Some("room.protected"), Some(ROOM), Some("create")),
        "{e}"
    );
    // a caller without the right to deliver there learns nothing from the id
    let (mut stranger, _) = hosts(vec![]);
    stranger.may.clear();
    stranger.protection_unknown = true;
    let e = in_order(&stranger, &system, &p).unwrap_err();
    assert!(e.contains("dms.bad_channel"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
    // a caller that reads the channel
    let reader = caller.with(SRC, json!({ "id": SRC }));
    let e = in_order(&reader, &system, &p).unwrap_err();
    assert!(e.contains("room.protected"), "{e}");
    // no protection: the answers of old
    system.protected.clear();
    let e = in_order(&reader, &system, &p).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    let (mut caller, system) = hosts(vec![]);
    caller.may.clear();
    let e = in_order(&caller, &system, &p).unwrap_err();
    assert!(e.contains("dms.bad_channel"), "{e}");
}
