use serde_json::{Value, json};

use super::fake::{Fake, atomically};
use super::source::{keeper, room_maker, source_admin};
use crate::channel::{FAILING_AFTER, MAX_LISTED, MAX_REJECTED_KEPT};
use crate::{
    Host, adopt_channel, create_channel, create_scan_source, import, may_ingest, my_channels, report_channel, set_channel_state,
    upgrade_channels,
};

const NOW: &str = "2026-12-19T10:00:00Z";
const CH: &str = "c4a00000-0000-4000-8000-000000000001";
const ROOM: &str = "room-ch";

/// A channel as the carrier reads it.
fn channel(id: &str, name: &str, kind: &str, state: &str, room: Option<&str>) -> Value {
    let mut refs = json!({});
    if let Some(r) = room {
        refs["room"] = json!([r]);
    }
    json!({ "id": id, "_version": 4, "types": [{ "type": "dms:Channel" }],
            "parts": [{ "type": "dms:Channel", "attributes": { "name": name, "kind": kind, "state": state } }],
            "references": refs })
}

fn with_attrs(mut v: Value, attrs: Value) -> Value {
    for (k, x) in attrs.as_object().unwrap() {
        v["parts"][0]["attributes"][k] = x.clone();
    }
    v
}

fn system_with(views: Vec<Value>) -> Fake {
    let mut f = Fake::default();
    for v in views {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    f
}

/// A caller that may create documents in `rooms` (an importer there) and reads nothing.
fn importer(rooms: &[&str]) -> Fake {
    Fake {
        may_on: rooms.iter().map(|r| (r.to_string(), "create@dms:Document".to_string())).collect(),
        ..Fake::default()
    }
}

/// The values of the carrier's update at the channel.
fn update_of(system: &Fake) -> Value {
    let orders = system.orders.borrow();
    let o = orders.last().expect("an order");
    let ops = o.get("ops").unwrap_or(o);
    ops[0]["types"]["dms:Channel"].clone()
}

// ---------------------------------------------------------------------------------------------
// createChannel, createScanSource

#[test]
fn create_channel_makes_room_then_channel_then_link() {
    let caller = Fake::default().creating(json!({ "dms-source": CH }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": ROOM }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let system = Fake::default();
    let p = json!({ "name": "Upload gateway", "kind": "upload", "location": "https://gw.example/in", "description": "front desk" });
    let out = create_channel(&caller, &rooms, &system, &p).unwrap();
    assert_eq!(out, json!({ "id": CH, "room": ROOM }));
    assert_eq!(rooms.ops()[0]["room"], "room-dms");
    assert_eq!(
        caller.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-source", "room": ROOM, "types": { "dms:Channel": {
            "name": "Upload gateway", "kind": "upload", "state": "active", "location": "https://gw.example/in", "description": "front desk" } } })
        ]
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "link", "reference": "dms:Channel.room", "from": CH, "to": ROOM })]
    );
}

#[test]
fn create_channel_checks_its_parameters_before_writing() {
    let rooms = Fake {
        rooms: json!({ "dms": "room-dms" }),
        ..Fake::default()
    };
    let caller = Fake::default();
    let long = "k".repeat(crate::channel::MAX_KIND + 1);
    for (p, param) in [
        (json!({ "name": "C" }), "kind"),
        (json!({ "name": "C", "kind": "Scanner" }), "kind"),
        (json!({ "name": "C", "kind": "a b" }), "kind"),
        (json!({ "name": "C", "kind": long }), "kind"),
        (json!({ "kind": "folder" }), "name"),
        (json!({ "name": "C", "kind": "folder", "readers": ["g1"] }), "readers"),
        (
            json!({ "name": "C", "kind": "folder", "location": "smb://u:pw@nas/in" }),
            "location",
        ),
    ] {
        let e = create_channel(&caller, &rooms, &Fake::default(), &p).unwrap_err();
        assert!(
            e.contains(&format!("\"param\":\"{param}\"")) && e.contains("dms.bad_params"),
            "{param}: {e}"
        );
    }
    let e = create_channel(
        &caller,
        &rooms,
        &Fake::default(),
        &json!({ "name": "C", "kind": "folder", "parent": "room-x" }),
    )
    .unwrap_err();
    assert!(e.contains("\"dms.bad_parent\"") && e.contains("\"status\":422"), "{e}");
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
    assert!(crate::channel::valid_kind("scanner") && crate::channel::valid_kind("phone-2") && crate::channel::valid_kind(&"k".repeat(32)));
}

/// `channelAdmin` (rights on `dms:Channel`) creates a channel; the rights of 0.5's `sourceAdmin`
/// (scan sources only) no longer suffice for `createScanSource`, which creates both types at once
/// (conformance `channel-create-replayed`: the answer is `{id, room}`, which the kernel stores and
/// replays for the same Idempotency-Key).
#[test]
fn every_step_of_create_channel_is_allowed_for_its_identity() {
    let channel_admin: Vec<String> = [
        "read@dms:Channel",
        "write@dms:Channel",
        "create@dms:Channel",
        "delete@dms:Channel",
        "read@base:Carrier",
    ]
    .map(String::from)
    .to_vec();
    let caller = Fake {
        rights: Some(channel_admin.clone()),
        ..Fake::default()
    }
    .creating(json!({ "dms-source": CH }));
    let mut rooms = Fake {
        rights: Some(room_maker()),
        ..Fake::default()
    }
    .creating(json!({ "dms-source-room": ROOM }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let system = Fake {
        rights: Some(keeper()),
        ..Fake::default()
    };
    let out = atomically(&[&caller, &rooms, &system], || {
        create_channel(&caller, &rooms, &system, &json!({ "name": "C", "kind": "folder" }))
    });
    assert_eq!(out.unwrap(), json!({ "id": CH, "room": ROOM }));

    // the scan source needs the rights on both types: those of 0.5 fail at the channel
    let old: Vec<String> = [
        "read@dms:ScanSource",
        "write@dms:ScanSource",
        "create@dms:ScanSource",
        "delete@dms:ScanSource",
        "read@base:Carrier",
    ]
    .map(String::from)
    .to_vec();
    for (rights, ok) in [(old, false), (source_admin(), true)] {
        let caller = Fake {
            rights: Some(rights),
            ..Fake::default()
        }
        .creating(json!({ "dms-source": CH }));
        let out = atomically(&[&caller, &rooms, &system], || {
            create_scan_source(&caller, &rooms, &system, &json!({ "name": "S", "readers": ["g1"] }))
        });
        assert_eq!(out.is_ok(), ok, "{out:?}");
        if let Err(e) = out {
            assert!(e.contains("\"art\":\"create\"") && e.contains("\"type\":\"dms:Channel\""), "{e}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// setChannelState

fn admin_of(id: &str) -> Fake {
    Fake {
        may_on: vec![(id.into(), "write@dms:Channel".into())],
        ..Fake::default()
    }
}

#[test]
fn set_channel_state_writes_in_the_callers_identity() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let caller = admin_of(CH);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "paused" })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "paused", "previous": "active" }));
    assert_eq!(
        caller.ops(),
        vec![json!({ "op": "update", "id": CH, "types": { "dms:Channel": { "state": "paused" } } })]
    );
    assert!(system.ops().is_empty());
    // active again also ends the run of errors; a retired channel may be made active again
    for from in ["failing", "retired", "paused"] {
        let system = system_with(vec![with_attrs(
            channel(CH, "S", "scanner", from, Some(ROOM)),
            json!({ "errorRun": 5 }),
        )]);
        let caller = admin_of(CH);
        let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "active" })).unwrap();
        assert_eq!(out["previous"], from);
        assert_eq!(caller.ops()[0]["types"]["dms:Channel"], json!({ "state": "active", "errorRun": 0 }));
    }
}

#[test]
fn set_channel_state_is_idempotent() {
    let system = system_with(vec![channel(CH, "S", "scanner", "retired", Some(ROOM))]);
    let caller = admin_of(CH);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "retired" })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "retired", "previous": "retired" }));
    assert!(caller.ops().is_empty());
}

/// `failing` is set only by reports (conformance `channel-state-failing`); unknown states, unknown
/// channels and callers without the right are refused before anything is written.
#[test]
fn set_channel_state_refusals() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let caller = admin_of(CH);
    for state in [json!("failing"), json!("closed"), json!(3)] {
        let e = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": state })).unwrap_err();
        assert!(
            e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"state\"") && e.contains("\"status\":400"),
            "{e}"
        );
    }
    let e = set_channel_state(&caller, &system, &json!({ "state": "paused" })).unwrap_err();
    assert!(e.contains("\"param\":\"channel\""), "{e}");
    let e = set_channel_state(
        &caller,
        &system,
        &json!({ "channel": "c4a00000-0000-4000-8000-000000000099", "state": "paused" }),
    )
    .unwrap_err();
    assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
    let e = set_channel_state(&Fake::default(), &system, &json!({ "channel": CH, "state": "paused" })).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && e.contains("\"status\":404"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty());
}

// ---------------------------------------------------------------------------------------------
// reportChannel

fn report(system: &Fake, p: Value) -> Result<Value, String> {
    report_channel(&importer(&[ROOM]), system, &p, NOW)
}

/// A success: `lastSeenAt`, the run of errors ended (conformance `report-ok`), with the version
/// read, so that two reports at once lose no count.
#[test]
fn report_ok() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let out = report(&system, json!({ "channel": CH, "ok": true })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 0 }));
    assert_eq!(
        system.orders.borrow()[0],
        json!({ "ops": [{ "op": "update", "id": CH, "types": { "dms:Channel": { "lastSeenAt": NOW, "errorRun": 0 } } }],
                "expectVersions": { CH: 4 } })
    );
}

/// Three error reports in a row turn an active channel failing (conformance
/// `report-failing-goes-on`; the import into the failing channel is in the tests of `import`); a
/// success turns it back.
#[test]
fn errors_in_a_row_turn_a_channel_failing_and_a_success_back() {
    let mut view = channel(CH, "S", "scanner", "active", Some(ROOM));
    for n in 1..=FAILING_AFTER {
        let system = system_with(vec![view.clone()]);
        let p = json!({ "channel": CH, "error": { "code": "scanner.offline", "text": "no answer" }, "ingester": "desk-1" });
        let out = report(&system, p).unwrap();
        let expected = if n < FAILING_AFTER { "active" } else { "failing" };
        assert_eq!(out, json!({ "channel": CH, "state": expected, "errorRun": n }));
        let u = update_of(&system);
        assert_eq!(
            (
                u["lastErrorAt"].clone(),
                u["lastError"].clone(),
                u["lastErrorText"].clone(),
                u["lastErrorBy"].clone()
            ),
            (json!(NOW), json!("scanner.offline"), json!("no answer"), json!("desk-1"))
        );
        view = with_attrs(view, json!({ "errorRun": n, "state": expected }));
    }
    // one more error keeps it failing and counts on
    let system = system_with(vec![view.clone()]);
    let out = report(&system, json!({ "channel": CH, "error": { "code": "scanner.offline" } })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "failing", "errorRun": FAILING_AFTER + 1 }));
    assert_eq!(update_of(&system)["lastErrorBy"], Value::Null, "no ingester named: cleared");
    // a success from any ingester ends it
    let system = system_with(vec![view]);
    let out = report(&system, json!({ "channel": CH, "ok": true, "ingester": "service" })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 0 }));
    assert_eq!(update_of(&system)["state"], "active");
}

/// A paused or retired channel keeps its state; the report is recorded and the answer's state
/// tells the ingester to hold its items (conformance `report-paused`).
#[test]
fn paused_and_retired_channels_keep_their_state() {
    for state in ["paused", "retired"] {
        let system = system_with(vec![with_attrs(
            channel(CH, "S", "scanner", state, Some(ROOM)),
            json!({ "errorRun": 2 }),
        )]);
        let out = report(&system, json!({ "channel": CH, "ok": true })).unwrap();
        assert_eq!(out, json!({ "channel": CH, "state": state, "errorRun": 0 }));
        let system = system_with(vec![with_attrs(
            channel(CH, "S", "scanner", state, Some(ROOM)),
            json!({ "errorRun": 2 }),
        )]);
        let out = report(&system, json!({ "channel": CH, "error": { "code": "imap.auth" } })).unwrap();
        assert_eq!(out, json!({ "channel": CH, "state": state, "errorRun": 3 }));
        assert!(update_of(&system).get("state").is_none());
    }
}

#[test]
fn imported_sets_the_last_import() {
    let system = system_with(vec![channel(CH, "S", "mailbox", "active", Some(ROOM))]);
    report(&system, json!({ "channel": CH, "ok": true, "imported": 12 })).unwrap();
    assert_eq!(update_of(&system)["lastImportAt"], NOW);
    let system = system_with(vec![channel(CH, "S", "mailbox", "active", Some(ROOM))]);
    report(&system, json!({ "channel": CH, "ok": true, "imported": 0 })).unwrap();
    assert!(update_of(&system).get("lastImportAt").is_none());
}

/// Refused items are merged by code and ref into the channel's cases and counted in
/// `rejectedOpen`; a report repeated after a lost answer adds nothing; they leave the state and the
/// run of errors alone.
#[test]
fn rejected_items_are_merged_and_counted() {
    let view = with_attrs(
        channel(CH, "S", "mailbox", "active", Some(ROOM)),
        json!({ "errorRun": 1, "rejectedCases": [{ "code": "dms.concern_not_readable", "ref": "<a@x>" }], "rejectedOpen": 1 }),
    );
    let system = system_with(vec![view]);
    let p = json!({ "channel": CH, "error": { "code": "imap.connect" }, "ingester": "addon", "rejected": [
        { "code": "dms.concern_not_readable", "ref": "<a@x>" },
        { "code": "dms.concern_not_readable", "ref": "<b@x>", "at": "2026-12-17T15:00:00Z" },
        { "code": "dms.concern_not_readable", "ref": "<b@x>" },
    ] });
    let out = report(&system, p).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 2 }));
    let u = update_of(&system);
    assert_eq!(
        u["rejectedCases"],
        json!([
            { "code": "dms.concern_not_readable", "ref": "<a@x>" },
            { "code": "dms.concern_not_readable", "ref": "<b@x>", "at": "2026-12-17T15:00:00Z", "ingester": "addon" },
        ])
    );
    assert_eq!((u["rejectedOpen"].clone(), u["lastRejectedAt"].clone()), (json!(2), json!(NOW)));
    // the same report again adds nothing
    let view = with_attrs(
        channel(CH, "S", "mailbox", "active", Some(ROOM)),
        json!({ "rejectedCases": u["rejectedCases"], "rejectedOpen": 2 }),
    );
    let system = system_with(vec![view]);
    report(
        &system,
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "dms.concern_not_readable", "ref": "<b@x>" }] }),
    )
    .unwrap();
    assert_eq!(update_of(&system)["rejectedOpen"], 2);
    // beyond the cases kept, the count goes on
    let full: Vec<Value> = (0..MAX_REJECTED_KEPT)
        .map(|i| json!({ "code": "x", "ref": format!("r{i}") }))
        .collect();
    let view = with_attrs(
        channel(CH, "S", "mailbox", "active", Some(ROOM)),
        json!({ "rejectedCases": full, "rejectedOpen": MAX_REJECTED_KEPT }),
    );
    let system = system_with(vec![view]);
    report(
        &system,
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "new" }] }),
    )
    .unwrap();
    let u = update_of(&system);
    assert_eq!(u["rejectedCases"].as_array().unwrap().len(), MAX_REJECTED_KEPT);
    assert_eq!(u["rejectedOpen"], MAX_REJECTED_KEPT as u64 + 1);
}

#[test]
fn report_parameters_are_checked_before_anything_is_read_or_written() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let many: Vec<Value> = (0..=100).map(|i| json!({ "code": "x", "ref": format!("r{i}") })).collect();
    for (p, param) in [
        (json!({ "ok": true }), "channel"),
        (json!({ "channel": CH }), "ok"),
        (json!({ "channel": CH, "ok": true, "error": { "code": "x" } }), "ok"),
        (json!({ "channel": CH, "ok": false }), "ok"),
        (json!({ "channel": CH, "error": { "code": "IMAP.Auth" } }), "error"),
        (json!({ "channel": CH, "error": { "code": "a b" } }), "error"),
        (json!({ "channel": CH, "error": { "code": "x".repeat(65) } }), "error"),
        (json!({ "channel": CH, "error": {} }), "error"),
        (
            json!({ "channel": CH, "error": { "code": "x", "text": "t".repeat(1001) } }),
            "error",
        ),
        (json!({ "channel": CH, "ok": true, "imported": -1 }), "imported"),
        (json!({ "channel": CH, "ok": true, "imported": "3" }), "imported"),
        (json!({ "channel": CH, "ok": true, "ingester": "i".repeat(65) }), "ingester"),
        (json!({ "channel": CH, "ok": true, "rejected": many }), "rejected"),
        (json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x" }] }), "rejected"),
        (
            json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "r".repeat(501) }] }),
            "rejected",
        ),
        (
            json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "r", "at": "yesterday" }] }),
            "rejected",
        ),
        (
            json!({ "channel": CH, "ok": true, "rejected": { "code": "x", "ref": "r" } }),
            "rejected",
        ),
    ] {
        let e = report(&system, p).unwrap_err();
        assert!(
            e.contains(&format!("\"param\":\"{param}\"")) && e.contains("\"status\":400"),
            "{param}: {e}"
        );
    }
    assert!(system.ops().is_empty());
    // the limits themselves are taken
    let p = json!({ "channel": CH, "error": { "code": "x".repeat(64), "text": "t".repeat(1000) }, "ingester": "i".repeat(64) });
    report(&system, p).unwrap();
}

/// An unknown channel, an object that is no channel and a channel without a room are
/// `dms.bad_channel` (conformance `report-bad-channel`); a caller who may not deliver into the
/// channel gets `rights.denied`, and nothing is written.
#[test]
fn report_refusals() {
    let not_a_channel = json!({ "id": "doc-1", "types": [{ "type": "dms:Document" }], "references": {} });
    let system = system_with(vec![channel(CH, "S", "scanner", "active", None), not_a_channel]);
    for id in [CH, "doc-1", "c4a00000-0000-4000-8000-000000000099"] {
        let e = report(&system, json!({ "channel": id, "ok": true })).unwrap_err();
        assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
    }
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let e = report_channel(&importer(&["room-other"]), &system, &json!({ "channel": CH, "ok": true }), NOW).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && e.contains("\"status\":404"), "{e}");
    assert!(system.ops().is_empty());
}

/// The importer of another module reports on its channel through the channel's ingest rights,
/// also when it may not create plain documents at the channel's room.
#[test]
fn a_mailbox_importer_reports_through_the_ingest_rights() {
    let mailbox = with_attrs(
        channel(CH, "Mailbox", "mailbox", "active", Some("room-mb")),
        json!({ "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails"] }),
    );
    let system = system_with(vec![mailbox]);
    let caller = Fake {
        may_on: vec![
            ("room-mails".into(), "create@mail:Mail".into()),
            ("room-mails".into(), "create@mail:MailAttachment".into()),
        ],
        ..Fake::default()
    };
    report_channel(&caller, &system, &json!({ "channel": CH, "ok": true, "imported": 3 }), NOW).unwrap();
    assert_eq!(update_of(&system)["lastImportAt"], NOW);
}

// ---------------------------------------------------------------------------------------------
// mayIngest, myChannels

#[test]
fn may_ingest_asks_create_at_every_room_for_every_type() {
    let plain = channel(CH, "S", "folder", "active", Some(ROOM));
    let system = system_with(vec![plain]);
    let p = json!({ "channel": CH });
    assert_eq!(may_ingest(&importer(&[ROOM]), &system, &p).unwrap(), json!({ "ok": true }));
    assert_eq!(may_ingest(&importer(&["room-other"]), &system, &p).unwrap(), json!({ "ok": false }));
    // no read right is needed: the importer reads neither the channel nor its room
    assert!(importer(&[ROOM]).get(CH).is_err());

    let mailbox = with_attrs(
        channel(CH, "Mailbox", "mailbox", "active", Some("room-mb")),
        json!({ "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-a", "room-b"] }),
    );
    let system = system_with(vec![mailbox]);
    let all: Vec<(String, String)> = ["room-a", "room-b"]
        .iter()
        .flat_map(|r| ["create@mail:Mail", "create@mail:MailAttachment"].map(|t| (r.to_string(), t.to_string())))
        .collect();
    for missing in 0..=all.len() {
        let caller = Fake {
            may_on: all
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != missing)
                .map(|(_, x)| x.clone())
                .collect(),
            ..Fake::default()
        };
        let ok = may_ingest(&caller, &system, &p).unwrap()["ok"].as_bool().unwrap();
        assert_eq!(ok, missing == all.len(), "missing {missing}");
    }
    // create at the channel's own room does not count for a channel with ingest rooms
    assert_eq!(may_ingest(&importer(&["room-mb"]), &system, &p).unwrap(), json!({ "ok": false }));
}

/// Unknown ids, objects that are no channel and channels without a room give `ok: false`, and so
/// does a question the kernel answers with an error.
#[test]
fn may_ingest_is_false_for_what_is_no_channel() {
    let not_a_channel = json!({ "id": "doc-1", "types": [{ "type": "dms:Document" }], "references": {} });
    let system = system_with(vec![channel(CH, "S", "scanner", "active", None), not_a_channel]);
    let caller = Fake {
        may: vec!["create@dms:Document".into()],
        ..Fake::default()
    };
    for id in [CH, "doc-1", "c4a00000-0000-4000-8000-000000000099"] {
        assert_eq!(
            may_ingest(&caller, &system, &json!({ "channel": id })).unwrap(),
            json!({ "ok": false }),
            "{id}"
        );
    }
    struct Failing;
    impl Host for Failing {
        fn get(&self, _id: &str) -> Result<Value, String> {
            Err("object.not_found".into())
        }
        fn order(&self, _ops: &Value) -> Result<Value, String> {
            unreachable!()
        }
        fn may(&self, _id: &str, _art: &str) -> Result<bool, String> {
            Err(crate::error("room.unknown", "no such room", json!({})))
        }
    }
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    assert_eq!(
        may_ingest(&Failing, &system, &json!({ "channel": CH })).unwrap(),
        json!({ "ok": false })
    );
    let e = may_ingest(&caller, &system, &json!({})).unwrap_err();
    assert!(e.contains("\"param\":\"channel\""), "{e}");
}

fn tenant_channels() -> Fake {
    system_with(vec![
        channel("c1", "Scanner office", "scanner", "active", Some("room-1")),
        channel("c2", "Archive drop", "folder", "paused", Some("room-2")),
        channel("c3", "Old scanner", "scanner", "retired", Some("room-3")),
        channel("c4", "Lab scanner", "scanner", "active", Some("room-4")),
        channel("c5", "Roomless", "upload", "active", None),
        with_attrs(
            channel("c6", "Mailbox", "mailbox", "active", Some("room-mb")),
            json!({ "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails"] }),
        ),
    ])
}

/// Conformance `my-channels-none`.
#[test]
fn my_channels_none() {
    assert_eq!(
        my_channels(&importer(&[]), &tenant_channels(), &json!({})).unwrap(),
        json!({ "items": [] })
    );
}

/// Conformance `my-channels-one` and `my-channels-foreign-hidden`: only the channel at whose room
/// the caller may create is listed, with id, kind, name and state only.
#[test]
fn my_channels_one_and_foreign_ones_hidden() {
    let out = my_channels(&importer(&["room-1"]), &tenant_channels(), &json!({})).unwrap();
    assert_eq!(
        out,
        json!({ "items": [{ "channel": "c1", "kind": "scanner", "name": "Scanner office", "state": "active" }] })
    );
}

/// Conformance `my-channels-paused-retired`: listed with their state; ordered by name.
#[test]
fn my_channels_lists_paused_and_retired_by_name() {
    let out = my_channels(&importer(&["room-1", "room-2", "room-3", "room-4"]), &tenant_channels(), &json!({})).unwrap();
    let names: Vec<(&str, &str)> = out["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["name"].as_str().unwrap(), i["state"].as_str().unwrap()))
        .collect();
    assert_eq!(
        names,
        vec![
            ("Archive drop", "paused"),
            ("Lab scanner", "active"),
            ("Old scanner", "retired"),
            ("Scanner office", "active")
        ]
    );
}

/// Conformance `my-channels-kind`; a kind of the wrong form is `dms.bad_params`. Channels without
/// a room are never listed.
#[test]
fn my_channels_by_kind() {
    let caller = Fake {
        may: vec!["create@dms:Document".into()],
        ..Fake::default()
    };
    let system = tenant_channels();
    let out = my_channels(&caller, &system, &json!({ "kind": "scanner" })).unwrap();
    let ids: Vec<&str> = out["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["channel"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["c4", "c3", "c1"]);
    assert!(system.queries.borrow().iter().all(|q| q["where"] == "kind = 'scanner'"));
    let all = my_channels(&caller, &system, &json!({})).unwrap();
    assert!(!all.to_string().contains("c5") && !all.to_string().contains("c6"));
    for kind in [json!("Scanner"), json!("x y"), json!(4)] {
        let e = my_channels(&caller, &system, &json!({ "kind": kind })).unwrap_err();
        assert!(e.contains("\"param\":\"kind\"") && e.contains("\"status\":400"), "{e}");
    }
}

/// Conformance `my-channels-mailbox-rights`: a mailbox channel with the mail module's types and the
/// rooms its import creates in is listed for a caller who may create both there, without reading
/// the mailbox.
#[test]
fn my_channels_mailbox_rights() {
    let caller = Fake {
        may_on: vec![
            ("room-mails".into(), "create@mail:Mail".into()),
            ("room-mails".into(), "create@mail:MailAttachment".into()),
        ],
        ..Fake::default()
    };
    let out = my_channels(&caller, &tenant_channels(), &json!({ "kind": "mailbox" })).unwrap();
    assert_eq!(
        out["items"],
        json!([{ "channel": "c6", "kind": "mailbox", "name": "Mailbox", "state": "active" }])
    );
    let only_mails = Fake {
        may_on: vec![("room-mails".into(), "create@mail:Mail".into())],
        ..Fake::default()
    };
    assert_eq!(
        my_channels(&only_mails, &tenant_channels(), &json!({})).unwrap(),
        json!({ "items": [] })
    );
}

#[test]
fn my_channels_lists_at_most_a_thousand() {
    let views: Vec<Value> = (0..MAX_LISTED + 5)
        .map(|i| channel(&format!("c{i:05}"), &format!("n{i:05}"), "folder", "active", Some("r")))
        .collect();
    let caller = Fake {
        may: vec!["create@dms:Document".into()],
        ..Fake::default()
    };
    let out = my_channels(&caller, &system_with(views), &json!({})).unwrap();
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), MAX_LISTED);
    assert_eq!(items[0]["channel"], "c00000");
}

/// A caller whose rights are those of rooms, as the kernel checks an import: `create` in the room
/// an object is created in. Reads nothing.
struct RoomRights {
    rooms: Vec<String>,
}

impl Host for RoomRights {
    fn get(&self, id: &str) -> Result<Value, String> {
        Err(crate::error("object.not_found", "no object", json!({ "id": id })))
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        Ok(art == "create@dms:Document" && self.rooms.iter().any(|r| r == id))
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        for op in ops.as_array().unwrap() {
            if op["op"] == "create" && !self.rooms.iter().any(|r| op["room"] == *r) {
                return Err(crate::error(
                    "rights.denied",
                    "no create in the room",
                    json!({ "room": op["room"] }),
                ));
            }
        }
        Ok(json!({ "dms-import": "doc-new" }))
    }
}

/// Conformance `my-channels-matches-import`: in the same identity, an import into each listed
/// channel passes the rights check, an import into an unlisted one gets `rights.denied`.
#[test]
fn my_channels_matches_import() {
    let mut system = system_with(vec![
        channel("c4a00000-0000-4000-8000-00000000000a", "A", "folder", "active", Some("room-a")),
        channel("c4a00000-0000-4000-8000-00000000000b", "B", "folder", "active", Some("room-b")),
    ]);
    // queries by type and filter, so that the duplicate search finds only documents
    system.typed_queries = true;
    system.views.insert(
        "doc-new".into(),
        json!({ "id": "doc-new", "content": { "sha256": "abc" }, "parts": [{ "type": "dms:Document", "attributes": { "contentHash": "sha256:abc" } }] }),
    );
    let caller = RoomRights {
        rooms: vec!["room-a".into()],
    };
    let listed: Vec<String> = my_channels(&caller, &system, &json!({})).unwrap()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["channel"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(listed, vec!["c4a00000-0000-4000-8000-00000000000a"]);
    for (id, ok) in [
        ("c4a00000-0000-4000-8000-00000000000a", true),
        ("c4a00000-0000-4000-8000-00000000000b", false),
    ] {
        assert_eq!(listed.contains(&id.to_string()), ok);
        let r = import(
            &caller,
            &system,
            &json!({ "ticket": "tk_1", "mediaType": "application/pdf", "channel": id }),
            NOW,
        );
        match r {
            Ok(_) => assert!(ok, "{id} imported but not listed"),
            Err(e) => assert!(!ok && e.contains("\"rights.denied\""), "{id}: {e}"),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// adoptChannel

const MB: &str = "4a110000-0000-4000-8000-000000000001";

fn mail_tenant() -> Fake {
    let mut f = Fake::default();
    for r in ["room-mb", "room-mails"] {
        f.views
            .insert(r.into(), json!({ "id": r, "types": [{ "type": "base:Room" }], "references": {} }));
    }
    f.unknown_types = vec!["mail:Nope".into()];
    f
}

fn mail_carrier() -> Fake {
    Fake {
        may_on: vec![(MB.into(), "write".into())],
        ..Fake::default()
    }
}

fn adopt_params() -> Value {
    json!({ "id": MB, "kind": "mailbox", "name": "info@", "room": "room-mb",
            "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails"] })
}

/// The carrier attaches `dms:Channel` with the same id and links the object's room, which stays
/// where it lies; no right of `channelAdmin` is needed.
#[test]
fn adopt_channel_attaches_the_channel() {
    let system = mail_tenant();
    let out = adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap();
    assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": true }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "attach", "id": MB, "type": "dms:Channel", "values": { "name": "info@", "kind": "mailbox", "state": "active",
                "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails"] } }),
            json!({ "op": "link", "reference": "dms:Channel.room", "from": MB, "to": "room-mb" }),
        ]
    );
    // the carrier's rights suffice, inside the other module's order
    let system = Fake {
        rights: Some(keeper()),
        ..mail_tenant()
    };
    let caller = mail_carrier();
    atomically(&[&caller, &system], || adopt_channel(&caller, &system, &adopt_params())).unwrap();
    let no_create = Fake {
        rights: Some(keeper().into_iter().filter(|r| r != "create@dms:Channel").collect()),
        ..mail_tenant()
    };
    let e = atomically(&[&caller, &no_create], || adopt_channel(&caller, &no_create, &adopt_params())).unwrap_err();
    assert!(e.contains("\"art\":\"create\"") && e.contains("dms:Channel"), "{e}");
}

/// A repeat for an object that is a channel already changes only `ingestTypes` and `ingestRooms`,
/// and only when given.
#[test]
fn adopt_channel_again_changes_only_the_ingest_lists() {
    let mut system = mail_tenant();
    system
        .views
        .insert(MB.into(), channel(MB, "info@", "mailbox", "paused", Some("room-mb")));
    let mut p = adopt_params();
    p["name"] = json!("renamed");
    p["ingestRooms"] = json!(["room-mails", "room-mb"]);
    let out = adopt_channel(&mail_carrier(), &system, &p).unwrap();
    assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": false }));
    assert_eq!(
        system.orders.borrow()[0],
        json!({ "ops": [{ "op": "update", "id": MB, "types": { "dms:Channel": {
            "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails", "room-mb"] } } }],
                "expectVersions": { MB: 4 } })
    );
    let system2 = Fake {
        views: system.views.clone(),
        ..mail_tenant()
    };
    let p = json!({ "id": MB, "kind": "mailbox", "name": "info@", "room": "room-mb" });
    adopt_channel(&mail_carrier(), &system2, &p).unwrap();
    assert!(system2.ops().is_empty(), "nothing given, nothing written");
}

#[test]
fn adopt_channel_refusals() {
    let system = mail_tenant();
    let caller = mail_carrier();
    let eleven: Vec<String> = (0..11).map(|i| format!("mail:T{i}")).collect();
    let cases = [
        ("id", json!({ "id": null })),
        ("kind", json!({ "kind": "Mail Box" })),
        ("name", json!({ "name": "" })),
        ("room", json!({ "room": null })),
        ("ingestTypes", json!({ "ingestTypes": eleven })),
        ("ingestTypes", json!({ "ingestTypes": ["mail.Mail"] })),
        ("ingestTypes", json!({ "ingestTypes": ["mail:mail"] })),
        ("ingestTypes", json!({ "ingestTypes": ["mail:Nope"] })),
        ("ingestTypes", json!({ "ingestTypes": "mail:Mail" })),
        ("ingestRooms", json!({ "ingestRooms": ["room-gone"] })),
        ("room", json!({ "room": "room-gone" })),
    ];
    for (param, change) in cases {
        let mut p = adopt_params();
        for (k, v) in change.as_object().unwrap() {
            p[k] = v.clone();
        }
        let e = adopt_channel(&caller, &system, &p).unwrap_err();
        assert!(
            e.contains(&format!("\"param\":\"{param}\"")) && e.contains("dms.bad_params"),
            "{param}: {e}"
        );
    }
    // a caller who may not write the object: an HTTP client cannot make anything a channel
    let e = adopt_channel(&Fake::default(), &system, &adopt_params()).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && e.contains("\"status\":404"), "{e}");
    assert!(system.ops().is_empty());
}

// ---------------------------------------------------------------------------------------------
// upgradeChannels, the lifecycle hook

fn old_source(id: &str, room: Option<&str>, readers: &[&str]) -> Value {
    let mut refs = json!({});
    if let Some(r) = room {
        refs["room"] = json!([r]);
    }
    if !readers.is_empty() {
        refs["readers"] = json!(readers);
    }
    json!({ "id": id, "types": [{ "type": "dms:ScanSource" }],
            "parts": [{ "type": "dms:ScanSource", "attributes": { "name": format!("Scanner {id}"), "location": "/srv/scans", "lastImportAt": "2026-12-01T08:00:00Z" } }],
            "references": refs })
}

#[test]
fn every_scan_source_becomes_a_channel_frozen_ones_are_reported() {
    let mut already = old_source("s2", Some("room-2"), &[]);
    already["types"].as_array_mut().unwrap().push(json!({ "type": "dms:Channel" }));
    let mut frozen = old_source("s3", Some("room-3"), &[]);
    frozen["frozen"] = json!(true);
    let system = system_with(vec![
        old_source("s1", Some("room-1"), &["g1", "a2"]),
        already,
        frozen,
        old_source("s4", None, &[]),
    ]);
    let out = upgrade_channels(
        &system,
        &json!({ "on": "upgrade", "module": "dms", "from": "0.5.4", "to": "0.6.0-alpha.1" }),
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "channels": { "attached": 2, "present": 1, "frozen": 1, "frozenIds": ["s3"], "withoutRoom": 1 } })
    );
    assert_eq!(
        system.orders.borrow()[0],
        json!([
            { "op": "attach", "id": "s1", "type": "dms:Channel", "values": { "name": "Scanner s1", "kind": "scanner", "state": "active",
                "location": "/srv/scans", "lastImportAt": "2026-12-01T08:00:00Z" } },
            { "op": "link", "reference": "dms:Channel.room", "from": "s1", "to": "room-1" },
            { "op": "link", "reference": "dms:Channel.readers", "from": "s1", "to": "g1" },
            { "op": "link", "reference": "dms:Channel.readers", "from": "s1", "to": "a2" },
        ])
    );
    assert_eq!(system.orders.borrow()[1].as_array().unwrap().len(), 1, "s4: attach only");
    assert!(
        !system.ops().iter().any(|o| o["id"] == "s3" || o["from"] == "s3"),
        "frozen: nothing"
    );
    assert!(
        !system.ops().iter().any(|o| o["id"] == "s2" || o["from"] == "s2"),
        "present: nothing"
    );
}

/// The hook works in sections: `more` with `state`, the counts carried; and the carrier's rights
/// suffice for every step (attach, room, readers).
#[test]
fn the_hook_goes_on_in_sections_with_the_carriers_rights() {
    let views: Vec<Value> = (0..150).map(|i| old_source(&format!("s{i:03}"), Some("r"), &["g1"])).collect();
    let system = Fake {
        rights: Some(keeper()),
        ..system_with(views)
    };
    let first = atomically(&[&system], || {
        upgrade_channels(&system, &json!({ "on": "activate", "module": "dms", "version": "0.6.0-alpha.1" }))
    })
    .unwrap();
    assert_eq!(first["more"], true);
    assert_eq!(first["state"]["after"], "s099");
    assert_eq!(first["state"]["channels"]["attached"], 100);
    let p = json!({ "on": "activate", "module": "dms", "state": first["state"], "section": 1 });
    let second = atomically(&[&system], || upgrade_channels(&system, &p)).unwrap();
    assert!(second.get("more").is_none());
    assert_eq!(second["channels"]["attached"], 150);
    // without read on carriers, the readers cannot be linked
    let blind = Fake {
        rights: Some(keeper().into_iter().filter(|r| r != "read@base:Carrier").collect()),
        ..system_with(vec![old_source("s1", Some("r"), &["g1"])])
    };
    let e = atomically(&[&blind], || upgrade_channels(&blind, &json!({}))).unwrap_err();
    assert!(e.contains("base:Carrier"), "{e}");
}

// ---------------------------------------------------------------------------------------------
// the catalog

/// The operations, the lifecycle hooks and the profiles of channels as `module.ts` declares them.
#[test]
fn module_declares_channels() {
    let flat = super::module_flat();
    for op in ["setChannelState", "reportChannel", "myChannels", "mayIngest"] {
        assert!(flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["system"] }}"#)), "{op}");
    }
    assert!(flat.contains(r#"{ name: "createChannel", impersonates: ["rooms", "system"] }"#));
    // called from another module's operations and upgrade hooks: no flag that would refuse that
    assert!(flat.contains(r#"{ name: "adoptChannel", impersonates: ["system"] },"#));
    for flag in ["hookOnly", "directOnly", "humanOnly"] {
        let at = flat.find(r#"name: "adoptChannel""#).unwrap();
        let entry = &flat[at..at + flat[at..].find('}').unwrap()];
        assert!(!entry.contains(flag), "{flag}");
    }
    assert!(flat.contains(r#"{ name: "upgradeChannels", hookOnly: true },"#));
    assert!(flat.contains(r#"{ on: "activate", op: "upgradeChannels" },"#));
    assert!(flat.contains(r#"{ on: "upgrade", op: "upgradeChannels" },"#));
    let component = include_str!("../../../component/src/lib.rs");
    for op in [
        "createChannel",
        "setChannelState",
        "reportChannel",
        "myChannels",
        "mayIngest",
        "adoptChannel",
        "upgradeChannels",
    ] {
        assert!(component.contains(&format!("\"{op}\" =>")), "{op} dispatched");
    }
    // the carrier writes channels anywhere (adopted ones lie outside the module room)
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(keeper.contains(r#"{ sign: "+", art: ["read", "create", "write"], types: ["dms:Channel"], room: "root" }"#));
    assert!(keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" }"#));
    // the profiles of channels and the three roles
    let profile = |name: &str| -> String {
        let at = flat.find(&format!(r#"{{ name: "{name}""#)).unwrap_or_else(|| panic!("{name}"));
        let rest = &flat[at..];
        rest[..rest.find("] },").unwrap()].to_string()
    };
    assert!(
        profile("channelAdmin")
            .contains(r#"art: ["read", "write", "create", "delete"], types: ["dms:Channel", "dms:ScanSource"], room: "dms" }"#)
    );
    assert!(
        profile("sourceAdmin")
            .contains(r#"art: ["read", "write", "create", "delete"], types: ["dms:Channel", "dms:ScanSource"], room: "dms" }"#)
    );
    assert!(profile("intakeResponsible").contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:Channel"], room: "root" }"#));
    assert!(
        profile("preparationResponsible")
            .contains(r#"{ sign: "+", art: ["read"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" }"#)
    );
    assert!(
        profile("preparationResponsible").contains(r#"{ sign: "+", art: ["read"], types: ["dms:Document", "dms:Image"], room: "root" }"#)
    );
    assert!(profile("stockResponsible").contains(r#"{ sign: "+", art: ["read"], types: ["dms:UpgradeFailure"], room: "dms-work" }"#));
    for role in ["preparationResponsible", "stockResponsible"] {
        assert!(
            !profile(role).contains(r#""write""#) && !profile(role).contains(r#""create""#),
            "{role} reads only"
        );
    }
    assert!(profile("importer").contains(r#"{ sign: "+", art: ["create"], types: ["dms:Document"], room: "dms" }"#));
    // the types: a scan source is a facet of a channel; a channel never freezes
    let types = super::flat_of(include_str!("../../../../i3cm/types/documents.ts"));
    assert!(types.contains(
        r#"@ns("dms") @requires(Channel) @defaultView({ icon: "scan-source.svg", views: ["dms:sources"] }) export class ScanSource {"#
    ));
    assert!(
        types.contains(r#"@ns("dms") @noFreeze @defaultView({ icon: "channel.svg", views: ["dms:channels"] }) export class Channel {"#)
    );
    assert!(types.contains(r#"channel?: Ref<Channel, "arrivals", "0..n">;"#));
    assert!(types.contains(r#"@indexed state!: Enum<"active" | "paused" | "failing" | "retired">;"#));
}
