use serde_json::{Value, json};

use super::fake::{Fake, atomically};
use super::source::{keeper, room_maker};
use crate::channel::{MAX_LISTED, MAX_REJECTED_KEPT};
use crate::fault::TASK_AFTER;
use crate::{
    Host, create_channel, guard_channel, import, may_ingest, my_channels, report_channel, resolve_channel, set_channel_state,
    upgrade_channels,
};

const NOW: &str = "2026-12-19T10:00:00Z";

/// `adoptChannel` with the carrier `system` standing in for `facets` as well: the hosts of most
/// tests read the object as both do. The tests of the kernel's read-first rule give `facets` its
/// own host.
fn adopt_channel(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    crate::adopt_channel(caller, system, system, params)
}
const CH: &str = "c4a00000-0000-4000-8000-000000000001";
const ROOM: &str = "room-ch";

/// A channel as the carrier reads it.
fn channel(id: &str, name: &str, kind: &str, state: &str, room: Option<&str>) -> Value {
    let mut refs = json!({});
    if let Some(r) = room {
        refs["channelRoom"] = json!([r]);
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

/// A part of type `t` with `attrs` attached to a view.
fn with_part(mut v: Value, t: &str, attrs: Value) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": t }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": t, "attributes": attrs }));
    v
}

/// The channel with a fault of `run` errors in a row, the last `imap.auth` at `NOW`.
fn with_fault(v: Value, run: i64) -> Value {
    with_part(
        v,
        "dms:ChannelFault",
        json!({ "code": "imap.auth", "since": "2026-12-18T10:00:00Z", "lastAt": NOW, "run": run }),
    )
}

/// The values the carrier's operations give `t` (an attach or an update), the last of them.
fn written(system: &Fake, t: &str) -> Option<Value> {
    system.ops().into_iter().rev().find_map(|o| {
        if o["op"] == "attach" && o["type"] == t {
            Some(o["values"].clone())
        } else {
            o["types"].get(t).cloned()
        }
    })
}

/// The attributes of part `t` of the channel as the live carrier reads it now; `None` without it.
fn part_now(system: &Fake, t: &str) -> Option<Value> {
    let v = system.get(CH).unwrap();
    v["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["type"] == t)
        .map(|p| p["attributes"].clone())
}

fn system_with(views: Vec<Value>) -> Fake {
    // the read model: orders are applied, after-hooks run
    let mut f = Fake {
        live: true,
        ..Fake::default()
    };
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

// ---------------------------------------------------------------------------------------------
// createChannel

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
        vec![json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": CH, "to": ROOM }),]
    );
    super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &system.ops()).unwrap();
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
        (json!({ "name": "C", "kind": "mailbox" }), "kind"),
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

/// `channelAdmin` (rights on `dms:Channel`) creates a channel, a scanner too (conformance `channel-create-replayed`: the answer is `{id, room}`, which the kernel stores and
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

    // a scanner is made the same way
    let caller = Fake {
        rights: Some(channel_admin),
        ..Fake::default()
    }
    .creating(json!({ "dms-source": CH }));
    let out = atomically(&[&caller, &rooms, &system], || {
        create_channel(&caller, &rooms, &system, &json!({ "name": "S", "kind": "scanner" }))
    });
    assert_eq!(out.unwrap(), json!({ "id": CH, "room": ROOM }));
}

// ---------------------------------------------------------------------------------------------
// setChannelState

/// A caller who reads the channel and may write it.
fn admin_of(id: &str) -> Fake {
    Fake {
        may_on: vec![(id.into(), "write@dms:Channel".into())],
        ..Fake::default()
    }
    .with(id, json!({ "id": id }))
}

#[test]
fn set_channel_state_writes_in_the_callers_identity() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let caller = admin_of(CH);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "paused" }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "paused", "previous": "active" }));
    assert_eq!(
        caller.ops(),
        vec![json!({ "op": "update", "id": CH, "types": { "dms:Channel": { "state": "paused" } } })]
    );
    assert!(system.ops().is_empty());
    // a retired channel may be made active again; only the state is written, a fault stays (it is
    // resolved with resolveChannel)
    for from in ["retired", "paused"] {
        let system = system_with(vec![with_fault(channel(CH, "S", "scanner", from, Some(ROOM)), 5)]);
        let caller = admin_of(CH);
        let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "active" }), NOW).unwrap();
        assert_eq!(out["previous"], from);
        assert_eq!(
            caller.ops(),
            vec![json!({ "op": "update", "id": CH, "types": { "dms:Channel": { "state": "active" } } })]
        );
        assert!(system.ops().is_empty(), "{:?}", system.ops());
    }
    // a channel `failing` under an earlier version: the carrier brings its fields over first
    // (`active` with its fault), then the caller sets the state
    let system = system_with(vec![with_attrs(
        channel(CH, "S", "scanner", "failing", Some(ROOM)),
        json!({ "errorRun": 5, "lastError": "imap.auth", "lastErrorAt": NOW }),
    )]);
    let caller = admin_of(CH);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "paused" }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "paused", "previous": "failing" }));
    assert_eq!(
        system.ops()[..2],
        [
            json!({ "op": "update", "id": CH, "types": { "dms:Channel": { "state": "active", "errorRun": null, "lastError": null, "lastErrorAt": null } } }),
            json!({ "op": "attach", "id": CH, "type": "dms:ChannelFault", "values": { "code": "imap.auth", "text": null, "since": NOW, "lastAt": NOW, "reportedBy": null, "run": 5 } }),
        ]
    );
    assert_eq!(
        caller.ops(),
        vec![json!({ "op": "update", "id": CH, "types": { "dms:Channel": { "state": "paused" } } })]
    );
    // made active from `failing`: the carrier's write was enough
    let system = system_with(vec![channel(CH, "S", "scanner", "failing", Some(ROOM))]);
    let caller = admin_of(CH);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "active" }), NOW).unwrap();
    assert_eq!(out["previous"], "failing");
    assert!(caller.ops().is_empty());
}

#[test]
fn set_channel_state_is_idempotent() {
    let system = system_with(vec![channel(CH, "S", "scanner", "retired", Some(ROOM))]);
    let caller = admin_of(CH);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "retired" }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "retired", "previous": "retired" }));
    assert!(caller.ops().is_empty());
}

/// `failing` is no state any more (conformance `channel-state-failing`); unknown states, unknown
/// channels and callers without the right are refused before anything is written.
#[test]
fn set_channel_state_refusals() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let caller = admin_of(CH);
    for state in [json!("failing"), json!("closed"), json!(3)] {
        let e = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": state }), NOW).unwrap_err();
        assert!(
            e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"state\"") && e.contains("\"status\":400"),
            "{e}"
        );
    }
    let e = set_channel_state(&caller, &system, &json!({ "state": "paused" }), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"channel\""), "{e}");
    let e = set_channel_state(
        &caller,
        &system,
        &json!({ "channel": "c4a00000-0000-4000-8000-000000000099", "state": "paused" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
    // who cannot read the channel learns no more than for an unknown id; who reads it but may
    // not write it gets rights.denied
    let e = set_channel_state(&Fake::default(), &system, &json!({ "channel": CH, "state": "paused" }), NOW).unwrap_err();
    assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
    let reader = Fake::default().with(CH, json!({ "id": CH }));
    let e = set_channel_state(&reader, &system, &json!({ "channel": CH, "state": "paused" }), NOW).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && e.contains("\"status\":404"), "{e}");
    assert!(caller.ops().is_empty() && system.ops().is_empty() && reader.ops().is_empty());
}

// ---------------------------------------------------------------------------------------------
// reportChannel

fn report(system: &Fake, p: Value) -> Result<Value, String> {
    report_channel(&importer(&[ROOM]), system, &p, NOW)
}

/// A success on a channel without a fault writes nothing (conformance `report-ok`): the channel
/// carries no time of the last report.
#[test]
fn report_ok() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let out = report(&system, json!({ "channel": CH, "ok": true })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 0 }));
    assert!(system.orders.borrow().is_empty(), "{:?}", system.orders.borrow());
}

/// No report writes a time at the channel, also not with `imported` (still checked, no longer
/// kept); what a report writes is bound to the version read, so that two reports at once lose no
/// count.
#[test]
fn report_channel_writes_no_time() {
    for p in [
        json!({ "channel": CH, "ok": true, "imported": 12 }),
        json!({ "channel": CH, "ok": true, "imported": 0 }),
        json!({ "channel": CH, "error": { "code": "scanner.offline" }, "imported": 3 }),
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "a" }] }),
    ] {
        let system = system_with(vec![channel(CH, "S", "mailbox", "active", Some(ROOM))]);
        report(&system, p.clone()).unwrap();
        for o in system.orders.borrow().iter() {
            assert_eq!(o["expectVersions"], json!({ CH: 4 }), "{p}: {o}");
        }
        assert!(
            !system.ops().iter().any(|o| o["types"].get("dms:Channel").is_some()),
            "{p}: {:?}",
            system.ops()
        );
    }
    let system = system_with(vec![channel(CH, "S", "mailbox", "active", Some(ROOM))]);
    let e = report(&system, json!({ "channel": CH, "ok": true, "imported": -1 })).unwrap_err();
    assert!(e.contains("\"param\":\"imported\""), "{e}");
}

/// The first error report attaches the fault (`dms:ChannelFault`) in the report's order; the
/// channel's state stays `active`, and one error is no task.
#[test]
fn a_first_error_attaches_the_fault() {
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let p = json!({ "channel": CH, "error": { "code": "scanner.offline", "text": "no answer" }, "ingester": "desk-1" });
    let out = report(&system, p).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 1 }));
    assert_eq!(
        system.orders.borrow()[0],
        json!({ "ops": [
            { "op": "attach", "id": CH, "type": "dms:ChannelFault",
              "values": { "code": "scanner.offline", "text": "no answer", "since": NOW, "lastAt": NOW, "reportedBy": "desk-1", "run": 1 } },
        ], "expectVersions": { CH: 4 } })
    );
    assert_eq!(system.orders.borrow().len(), 1, "no task at the first error");
}

/// Error reports in a row count the fault on and keep its last error current (conformance
/// `report-failing-goes-on`; the import into a channel with a fault is in the tests of `import`);
/// the state never changes; a success from any ingester takes the fault off.
#[test]
fn errors_in_a_row_count_on_the_fault_and_a_success_takes_it_off() {
    const LATER: &str = "2026-12-19T11:00:00Z";
    let system = system_with(vec![channel(CH, "S", "scanner", "active", Some(ROOM))]);
    let caller = importer(&[ROOM]);
    for n in 1..=TASK_AFTER + 1 {
        let at = if n == 1 { NOW } else { LATER };
        let p = json!({ "channel": CH, "error": { "code": "scanner.offline", "text": "no answer" }, "ingester": "desk-1" });
        let out = report_channel(&caller, &system, &p, at).unwrap();
        assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": n }));
    }
    let f = part_now(&system, "dms:ChannelFault").unwrap();
    assert_eq!(
        (f["code"].clone(), f["since"].clone(), f["lastAt"].clone(), f["run"].clone()),
        (json!("scanner.offline"), json!(NOW), json!(LATER), json!(TASK_AFTER + 1))
    );
    // no ingester and no text named: both emptied
    let out = report_channel(&caller, &system, &json!({ "channel": CH, "error": { "code": "imap.auth" } }), LATER).unwrap();
    assert_eq!(out["errorRun"], TASK_AFTER + 2);
    let u = written(&system, "dms:ChannelFault").unwrap();
    assert_eq!(
        u,
        json!({ "code": "imap.auth", "text": null, "lastAt": LATER, "reportedBy": null, "run": TASK_AFTER + 2 })
    );
    assert_eq!(part_now(&system, "dms:Channel").unwrap()["state"], "active");
    // a success from any ingester ends it
    let out = report_channel(
        &caller,
        &system,
        &json!({ "channel": CH, "ok": true, "ingester": "service" }),
        LATER,
    )
    .unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 0 }));
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "detach", "id": CH, "type": "dms:ChannelFault" }))
    );
    assert_eq!(part_now(&system, "dms:ChannelFault"), None);
    // a fault attached again names every attribute (the kernel would bring back earlier values)
    report_channel(&caller, &system, &json!({ "channel": CH, "error": { "code": "x" } }), LATER).unwrap();
    assert_eq!(
        written(&system, "dms:ChannelFault").unwrap(),
        json!({ "code": "x", "text": null, "since": LATER, "lastAt": LATER, "reportedBy": null, "run": 1 })
    );
}

/// A paused or retired channel keeps its state; the report is recorded (its fault counted on or
/// taken off) and the answer's state tells the ingester to hold its items (conformance
/// `report-paused`).
#[test]
fn paused_and_retired_channels_keep_their_state() {
    for state in ["paused", "retired"] {
        let system = system_with(vec![with_fault(channel(CH, "S", "scanner", state, Some(ROOM)), 2)]);
        let out = report(&system, json!({ "channel": CH, "ok": true })).unwrap();
        assert_eq!(out, json!({ "channel": CH, "state": state, "errorRun": 0 }));
        assert_eq!(part_now(&system, "dms:ChannelFault"), None);
        let system = system_with(vec![with_fault(channel(CH, "S", "scanner", state, Some(ROOM)), 2)]);
        let out = report(&system, json!({ "channel": CH, "error": { "code": "imap.auth" } })).unwrap();
        assert_eq!(out, json!({ "channel": CH, "state": state, "errorRun": 3 }));
        assert!(written(&system, "dms:Channel").is_none_or(|w| w.get("state").is_none()));
    }
}

/// A report on a channel `failing` under an earlier version brings its fields over first (`active`
/// with its fault) and counts on from there.
#[test]
fn a_report_brings_the_fields_of_an_earlier_version_over() {
    let system = system_with(vec![with_attrs(
        channel(CH, "S", "scanner", "failing", Some(ROOM)),
        json!({ "errorRun": 4, "lastError": "imap.auth", "lastErrorAt": "2026-12-18T10:00:00Z", "failingSince": "2026-12-18T09:00:00Z",
                "rejectedCases": [{ "code": "x", "ref": "a" }], "rejectedOpen": 1 }),
    )]);
    let out = report(&system, json!({ "channel": CH, "error": { "code": "imap.auth" } })).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 5 }));
    let c = part_now(&system, "dms:Channel").unwrap();
    assert_eq!(c, json!({ "name": "S", "kind": "scanner", "state": "active" }));
    let f = part_now(&system, "dms:ChannelFault").unwrap();
    assert_eq!((f["since"].clone(), f["run"].clone()), (json!("2026-12-18T09:00:00Z"), json!(5)));
    assert_eq!(
        part_now(&system, "dms:RejectedCases").unwrap(),
        json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1 })
    );
}

/// Refused items are merged by code and ref into `cases` of `dms:RejectedCases` (attached at the
/// first) and counted in `open`; a report repeated after a lost answer adds nothing; they leave the
/// state and the fault alone.
#[test]
fn rejected_items_are_merged_and_counted() {
    let view = with_part(
        with_fault(channel(CH, "S", "mailbox", "active", Some(ROOM)), 1),
        "dms:RejectedCases",
        json!({ "cases": [{ "code": "dms.concern_not_readable", "ref": "<a@x>" }], "open": 1 }),
    );
    let system = system_with(vec![view]);
    let p = json!({ "channel": CH, "error": { "code": "imap.connect" }, "ingester": "addon", "rejected": [
        { "code": "dms.concern_not_readable", "ref": "<a@x>" },
        { "code": "dms.concern_not_readable", "ref": "<b@x>", "at": "2026-12-17T15:00:00Z" },
        { "code": "dms.concern_not_readable", "ref": "<b@x>" },
    ] });
    let out = report(&system, p).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 2 }));
    let u = written(&system, "dms:RejectedCases").unwrap();
    assert_eq!(
        u["cases"],
        json!([
            { "code": "dms.concern_not_readable", "ref": "<a@x>" },
            { "code": "dms.concern_not_readable", "ref": "<b@x>", "at": "2026-12-17T15:00:00Z", "ingester": "addon" },
        ])
    );
    assert_eq!((u["open"].clone(), u["reportedAt"].clone()), (json!(2), json!(NOW)));
    // the same report again adds nothing
    let view = with_part(
        channel(CH, "S", "mailbox", "active", Some(ROOM)),
        "dms:RejectedCases",
        json!({ "cases": u["cases"], "open": 2 }),
    );
    let system = system_with(vec![view]);
    report(
        &system,
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "dms.concern_not_readable", "ref": "<b@x>" }] }),
    )
    .unwrap();
    assert_eq!(written(&system, "dms:RejectedCases"), None);
    // beyond the cases kept, the count goes on
    let full: Vec<Value> = (0..MAX_REJECTED_KEPT)
        .map(|i| json!({ "code": "x", "ref": format!("r{i}") }))
        .collect();
    let view = with_part(
        channel(CH, "S", "mailbox", "active", Some(ROOM)),
        "dms:RejectedCases",
        json!({ "cases": full, "open": MAX_REJECTED_KEPT }),
    );
    let system = system_with(vec![view]);
    report(
        &system,
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "new" }] }),
    )
    .unwrap();
    let u = written(&system, "dms:RejectedCases").unwrap();
    assert_eq!(u["cases"].as_array().unwrap().len(), MAX_REJECTED_KEPT);
    assert_eq!(u["open"], MAX_REJECTED_KEPT as u64 + 1);
    // the first refused item attaches the type, with every attribute named
    let system = system_with(vec![channel(CH, "S", "mailbox", "active", Some(ROOM))]);
    report(
        &system,
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "a" }] }),
    )
    .unwrap();
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "attach", "id": CH, "type": "dms:RejectedCases",
        "values": { "cases": [{ "code": "x", "ref": "a" }], "open": 1, "reportedAt": NOW } }))
    );
}

/// Refused items stay when the stream works again (a person clears them); only the fault goes.
#[test]
fn refused_items_stay_when_the_stream_works_again() {
    let view = with_part(
        with_fault(channel(CH, "S", "mailbox", "active", Some(ROOM)), 2),
        "dms:RejectedCases",
        json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1 }),
    );
    let system = system_with(vec![view]);
    report(&system, json!({ "channel": CH, "ok": true })).unwrap();
    assert_eq!(part_now(&system, "dms:ChannelFault"), None);
    assert_eq!(
        part_now(&system, "dms:RejectedCases"),
        Some(json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1 }))
    );
    assert!(
        !system
            .ops()
            .iter()
            .any(|o| o["type"] == "dms:RejectedCases" || o["types"].get("dms:RejectedCases").is_some())
    );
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
/// `dms.bad_channel` (conformance `report-bad-channel`); so is a channel the caller may neither
/// deliver into nor read; a caller who reads it but may not deliver gets `rights.denied`. Nothing
/// is written.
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
    assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
    let reader = importer(&["room-other"]).with(CH, json!({ "id": CH }));
    let e = report_channel(&reader, &system, &json!({ "channel": CH, "ok": true }), NOW).unwrap_err();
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
    let out = report_channel(&caller, &system, &json!({ "channel": CH, "ok": true, "imported": 3 }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 0 }));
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
        fn get_view(&self, _id: &str) -> Result<Value, String> {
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
    fn get_view(&self, id: &str) -> Result<Value, String> {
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
        let local = ops[0]["ref"].as_str().unwrap_or("dms-import");
        let mut answer = serde_json::Map::new();
        answer.insert(local.into(), json!("doc-new"));
        Ok(Value::Object(answer))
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
            // a channel the caller neither delivers into nor reads: the answer for an unknown id
            Err(e) => assert!(
                !ok && (e.contains("\"rights.denied\"") || e.contains("\"dms.bad_channel\"")),
                "{id}: {e}"
            ),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// adoptChannel

const MB: &str = "4a110000-0000-4000-8000-000000000001";
const MAIL_CARRIER: &str = "acct-mail-system";

/// The account of a module carrier as the kernel makes it.
fn carrier_account(id: &str, key: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
            "parts": [{ "type": "base:Registered", "attributes": { "key": key } }], "references": {} })
}

fn room_view(id: &str, mut refs: Value) -> Value {
    if refs.get("parent").is_none() {
        refs["parent"] = json!(["room-mail"]);
    }
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

/// The tenant as the carrier of dms reads it: two rooms, the mail module's carrier, a person.
fn mail_tenant() -> Fake {
    let mut f = Fake::default();
    for r in ["room-mb", "room-mails", "room-other"] {
        f.views.insert(r.into(), room_view(r, json!({})));
    }
    f.views
        .insert("room-taken".into(), room_view("room-taken", json!({ "channel": ["c-other"] })));
    f.views.insert(
        "c-other".into(),
        channel("c-other", "Other", "folder", "active", Some("room-taken")),
    );
    f.views.insert(MAIL_CARRIER.into(), carrier_account(MAIL_CARRIER, "mail:system"));
    f.views.insert(
        "acct-person".into(),
        json!({ "id": "acct-person", "types": [{ "type": "base:Person" }, { "type": "base:PersonAccount" }], "references": {} }),
    );
    f.unknown_types = vec!["mail:Nope".into()];
    // the module room; the rooms above lie elsewhere
    f.rooms = json!({ "dms": "r-dms" });
    // the mailbox as the carrier of dms reads it (with every room it lies in)
    f.views.insert(
        MB.into(),
        json!({ "id": MB, "rooms": ["room-mb", "room-taken"], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
    );
    f
}

/// The mail module's carrier: may write its mailbox, which lies in `room-mb`.
fn mail_carrier() -> Fake {
    Fake {
        me: MAIL_CARRIER.into(),
        // its own type only: a plain `write` asks for every explicit type, `dms:Channel` included
        may_on: vec![(MB.into(), "write@mail:Mailbox".into())],
        ..Fake::default()
    }
    .with(
        MB,
        json!({ "id": MB, "rooms": ["room-mb"], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
    )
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
            crate::declared::attach(
                MB,
                "dms:Channel",
                json!({ "name": "info@", "kind": "mailbox", "state": "active",
                        "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails"] })
            ),
            json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": MB, "to": "room-mb" }),
        ]
    );
    super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &system.ops()).unwrap();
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
        // a room the object does not lie in, and a room of another channel
        ("room", json!({ "room": "room-other" })),
        ("room", json!({ "room": "room-taken" })),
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
    // a room of another channel, also when the object lies in it
    let in_taken = Fake {
        me: MAIL_CARRIER.into(),
        may_on: vec![(MB.into(), "write".into())],
        ..Fake::default()
    }
    .with(
        MB,
        json!({ "id": MB, "rooms": ["room-taken"], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
    );
    let mut p = adopt_params();
    p["room"] = json!("room-taken");
    let e = adopt_channel(&in_taken, &system, &p).unwrap_err();
    assert!(e.contains("another channel"), "{e}");
    assert!(system.ops().is_empty());
}

/// A room that is a folder as well (a room with a kind): the kernel leaves the end `parent` out of
/// its view as ambiguous (`base:Room.parent` and `base:Folder.parent`), and the room's `rooms`
/// names the parent. Such a room is no root room: the mailbox is adopted. The root room (no
/// parent, lying in no room) is still refused, and a room with a kind under the module room is
/// one dms made.
#[test]
fn a_room_with_a_kind_is_no_root_room() {
    let coincident = |id: &str, parent: Option<&str>| {
        json!({ "id": id, "rooms": parent.map_or(json!([]), |p| json!([p])),
                "types": [{ "type": "base:Room" }, { "type": "base:Folder" }],
                "references": {}, "referencesAmbiguous": ["parent"] })
    };
    let mut system = mail_tenant();
    system.views.insert("room-mb".into(), coincident("room-mb", Some("room-mail")));
    let out = adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap();
    assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": true }));

    // the root room as the kernel makes it: a plain room, no parent, lying in no room (also without
    // the key `rooms`)
    for root_view in [
        json!({ "id": "room-mb", "rooms": [], "types": [{ "type": "base:Room" }], "references": {} }),
        json!({ "id": "room-mb", "types": [{ "type": "base:Room" }], "references": {} }),
    ] {
        let mut root = mail_tenant();
        root.views.insert("room-mb".into(), root_view);
        let e = adopt_channel(&mail_carrier(), &root, &adopt_params()).unwrap_err();
        assert!(e.contains("root room"), "{e}");
    }

    let mut made = mail_tenant();
    made.views.insert("room-mb".into(), coincident("room-mb", Some("r-dms")));
    assert!(crate::channel::is_dms_room(&made, "room-mb"));
    assert!(!crate::channel::is_dms_room(&system, "room-mb"));
    // a listed parent wins over `rooms` (the form of kernels that resolve `parent` on such a room),
    // and `rooms` counts only when `parent` is ambiguous
    let listed = json!({ "id": "x", "rooms": ["r-dms"], "types": [{ "type": "base:Room" }, { "type": "base:Folder" }],
                         "references": { "parent": ["room-mail"] } });
    assert_eq!(crate::view::room_parent(&listed), vec!["room-mail".to_string()]);
    let unambiguous = json!({ "id": "x", "rooms": ["r-dms"], "types": [{ "type": "base:Room" }], "references": {} });
    assert!(crate::view::room_parent(&unambiguous).is_empty());
}

/// Who calls is checked before anything else: an account that is no module carrier, and a carrier
/// that may not write the object (or names none, or one that does not exist), get the one answer
/// `rights.denied`, whatever the parameters; nothing is read of the object or written.
#[test]
fn only_module_carriers_adopt_and_they_learn_nothing_first() {
    let system = mail_tenant();
    let person = Fake {
        me: "acct-person".into(),
        may: vec!["write".into()],
        ..Fake::default()
    }
    .with(
        MB,
        json!({ "id": MB, "rooms": ["room-mb"], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
    );
    let unknown = Fake {
        me: "acct-unknown".into(),
        may: vec!["write".into()],
        ..Fake::default()
    };
    let cannot_write = Fake {
        me: MAIL_CARRIER.into(),
        ..Fake::default()
    };
    for (who, caller) in [("person", &person), ("unreadable account", &unknown), ("no write", &cannot_write)] {
        for p in [
            adopt_params(),
            json!({}),
            json!({ "id": "4a110000-0000-4000-8000-00000000ffff", "kind": "Bad Kind" }),
        ] {
            let e = adopt_channel(caller, &system, &p).unwrap_err();
            assert!(e.contains("\"rights.denied\"") && !e.contains("bad_params"), "{who}: {e}");
        }
    }
    assert!(system.ops().is_empty());
}

/// An object of dms (a document, an image, a binder, a mail as a document's subtype) never becomes
/// a channel: it would no longer freeze, and its room would turn into a channel's room. An object
/// with no type outside `dms` is refused before anything else (no other module's carrier writes
/// it), a mail as a document's subtype with `dms.bad_params`.
#[test]
fn objects_of_dms_are_never_adopted() {
    let system = mail_tenant();
    for types in [
        json!({ "types": [{ "type": "dms:Document" }] }),
        json!({ "types": [{ "type": "mail:Mail" }], "parts": [{ "type": "dms:Document", "attributes": {} }] }),
        json!({ "types": [{ "type": "dms:Binder" }] }),
    ] {
        let mut v = json!({ "id": MB, "rooms": ["room-mb"], "references": {} });
        for (k, x) in types.as_object().unwrap() {
            v[k] = x.clone();
        }
        let caller = Fake {
            me: MAIL_CARRIER.into(),
            may_on: vec![(MB.into(), "write".into())],
            ..Fake::default()
        }
        .with(MB, v);
        let e = adopt_channel(&caller, &system, &adopt_params()).unwrap_err();
        let own = types.to_string().contains("mail:Mail");
        assert!(
            if own {
                e.contains("dms.bad_params") && e.contains("\"param\":\"id\"")
            } else {
                e.contains("\"rights.denied\"")
            },
            "{e}"
        );
    }
    assert!(system.ops().is_empty());
}

// ---------------------------------------------------------------------------------------------
// guardChannel, the hook that keeps room, kind and ingest lists to the module's carriers

fn guard(me: &str, p: Value) -> Result<Value, String> {
    // a writer who may write channels and scan sources: only such writes reach the guard's checks
    let writer = Fake {
        me: me.into(),
        may: vec!["write@dms:Channel".into(), "write@dms:ScanSource".into()],
        ..Fake::default()
    };
    // the channel as it is: a folder without ingest lists
    let system = system_with(vec![channel(CH, "C", "folder", "active", Some(ROOM))]);
    guard_channel(&writer, &system, &["acct-dms-system".to_string(), "acct-dms-rooms".to_string()], &p)
}

#[test]
fn only_the_carriers_set_room_kind_and_ingest_lists() {
    let update = |values: Value| json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": CH, "op": { "op": "update", "id": CH, "types": { "dms:Channel": values } } });
    for (k, other) in [
        ("kind", json!("upload")),
        ("ingestTypes", json!(["x:Y"])),
        ("ingestRooms", json!(["r"])),
    ] {
        let e = guard("acct-intake", update(json!({ k: other }))).unwrap_err();
        assert!(
            e.contains("\"dms.channel_managed\"") && e.contains(&format!("\"what\":\"{k}\"")) && e.contains("\"status\":409"),
            "{e}"
        );
        assert!(guard("acct-dms-system", update(json!({ k: ["x:Y"] }))).is_ok());
    }
    // what writers may change: name, description, location, state (setChannelState)
    assert!(
        guard(
            "acct-intake",
            update(json!({ "name": "N", "description": "d", "location": "l", "state": "paused", "errorRun": 0 }))
        )
        .is_ok()
    );
    // the room: no link or unlink but by the carriers
    for on in ["link", "unlink"] {
        let p = json!({ "phase": "before", "on": on, "type": "dms:Channel", "id": CH, "end": "channelRoom", "other": "room-x", "reference": "dms:Channel.channelRoom", "op": {} });
        let e = guard("acct-intake", p.clone()).unwrap_err();
        assert!(e.contains("\"what\":\"channelRoom\""), "{e}");
        // the carriers end the channel's room; a second room it does not take, not from them either
        if on == "unlink" {
            assert!(guard("acct-dms-rooms", p).is_ok());
        } else {
            assert!(guard("acct-dms-rooms", p).unwrap_err().contains("holds one already"));
        }
        // a link hook on another reference passes
        let other = json!({ "phase": "before", "on": on, "type": "dms:Channel", "id": CH, "end": "x", "other": "g1", "reference": "dms:Channel.x", "op": {} });
        assert!(guard("acct-intake", other).is_ok());
    }
    // create: a channel of createChannel, but no ingest lists and no attach to an existing object
    let create = |op: &str, values: Value| json!({ "phase": "before", "on": "create", "type": "dms:Channel", "op": { "op": op, "types": { "dms:Channel": values } } });
    assert!(
        guard(
            "acct-admin",
            create("create", json!({ "name": "C", "kind": "folder", "state": "active" }))
        )
        .is_ok()
    );
    assert!(
        guard(
            "acct-admin",
            create("create", json!({ "name": "C", "kind": "folder", "ingestRooms": ["r"] }))
        )
        .is_err()
    );
    assert!(
        guard("acct-admin", create("attach", json!({ "name": "C", "kind": "folder" })))
            .unwrap_err()
            .contains("\"what\":\"attach\"")
    );
    assert!(
        guard(
            "acct-dms-system",
            create("attach", json!({ "name": "C", "kind": "mailbox", "ingestRooms": ["r"] }))
        )
        .is_ok()
    );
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
            "parts": [{ "type": "dms:ScanSource", "attributes": { "name": format!("Scanner {id}"), "location": "/srv/scans" } }],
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
        &system,
        &system,
        &json!({ "on": "upgrade", "module": "dms", "from": "0.5.4", "to": "0.6.0-alpha.1" }),
    )
    .unwrap();
    assert_eq!(
        out["channels"],
        json!({ "attached": 2, "present": 1, "frozen": 1, "frozenIds": ["s3"], "withoutRoom": 1 })
    );
    assert_eq!(
        system.orders.borrow()[0],
        json!([
            crate::declared::attach(
                "s1",
                "dms:Channel",
                json!({ "name": "Scanner s1", "kind": "scanner", "state": "active", "location": "/srv/scans" })
            ),
            { "op": "link", "reference": "dms:Channel.channelRoom", "from": "s1", "to": "room-1" },
        ])
    );
    super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &system.ops()).unwrap();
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
        upgrade_channels(
            &system,
            &system,
            &system,
            &json!({ "on": "activate", "module": "dms", "version": "0.6.0-alpha.1" }),
        )
    })
    .unwrap();
    assert_eq!(first["more"], true);
    assert_eq!(first["state"]["after"], "s099");
    assert_eq!(first["state"]["channels"]["attached"], 100);
    let p = json!({ "on": "activate", "module": "dms", "state": first["state"], "section": 1 });
    let second = atomically(&[&system], || upgrade_channels(&system, &system, &system, &p)).unwrap();
    assert_eq!(second["channels"]["attached"], 150);
    // then the kinds, again in sections of the channels
    let mut out = second;
    while out["more"] == true {
        let p = json!({ "on": "activate", "module": "dms", "state": out["state"] });
        out = atomically(&[&system], || upgrade_channels(&system, &system, &system, &p)).unwrap();
    }
    assert_eq!(out["channels"]["attached"], 150);
    // the rooms lie outside the module room: the hook links and seats no readers there
    assert!(
        !system
            .ops()
            .iter()
            .any(|o| o["reference"] == "dms:Channel.channelReaders" || o["op"] == "seat")
    );
}

/// The kind phase of the hook: the rooms of the module's channels without a kind get
/// `dms:channel` as the carrier `rooms`, once; a room that has it is counted, a room with another
/// kind, the room of an adopted channel (not under the module room) and a channel without a room
/// are passed over. No one is seated and no assignment ends.
#[test]
fn the_hook_gives_the_rooms_of_the_channels_their_kind() {
    let room = |id: &str, parent: &str, kind: Option<&str>| {
        let attrs = kind.map_or(json!({}), |k| json!({ "kind": k }));
        json!({ "id": id, "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": attrs }],
                "references": { "parent": [parent] } })
    };
    let mut system = system_with(vec![
        channel("c1", "One", "folder", "active", Some("room-1")),
        channel("c2", "Two", "scanner", "active", Some("room-2")),
        channel("c3", "Three", "folder", "active", Some("room-3")),
        channel("c4", "Mail", "mailbox", "active", Some("room-mail")),
        channel("c5", "Roomless", "folder", "active", None),
    ]);
    system.rooms = json!({ "dms": "room-dms" });
    for v in [
        room("room-1", "room-dms", None),
        room("room-2", "room-dms", Some("dms:channel")),
        room("room-3", "room-dms", Some("other:kind")),
        room("room-mail", "room-mailboxes", None),
    ] {
        system.views.insert(v["id"].as_str().unwrap().into(), v);
    }
    let out = upgrade_channels(&system, &system, &system, &json!({ "on": "upgrade", "module": "dms" })).unwrap();
    assert_eq!(out["kinds"], json!({ "set": 1, "present": 1, "skipped": 2 }), "{out}");
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": "room-1", "types": { "base:Room": { "kind": "dms:channel" } } })]
    );
    // the kind stays: a second run sets nothing
    system
        .views
        .insert("room-1".into(), room("room-1", "room-dms", Some("dms:channel")));
    system.orders.borrow_mut().clear();
    let out = upgrade_channels(&system, &system, &system, &json!({ "on": "upgrade", "module": "dms" })).unwrap();
    assert_eq!(out["kinds"], json!({ "set": 0, "present": 2, "skipped": 2 }), "{out}");
    assert!(system.ops().is_empty());
}

/// A frozen scan source of an earlier version becomes no channel, so its room gets no kind; a
/// refusal of the kernel while setting the kind names the room.
#[test]
fn a_frozen_source_room_gets_no_kind_and_a_refusal_names_the_room() {
    let mut frozen = old_source("s1", Some("room-1"), &[]);
    frozen["frozen"] = json!(true);
    let mut system = system_with(vec![frozen]);
    system.rooms = json!({ "dms": "room-dms" });
    system.views.insert(
        "room-1".into(),
        json!({ "id": "room-1", "types": [{ "type": "base:Room" }], "references": { "parent": ["room-dms"] } }),
    );
    let out = upgrade_channels(&system, &system, &system, &json!({})).unwrap();
    assert_eq!(out["kinds"], json!({ "set": 0, "present": 0, "skipped": 0 }), "{out}");
    assert!(system.ops().is_empty());

    let mut failing = system_with(vec![channel("c1", "One", "folder", "active", Some("room-1"))]);
    failing.rooms = json!({ "dms": "room-dms" });
    failing.views.insert(
        "room-1".into(),
        json!({ "id": "room-1", "types": [{ "type": "base:Room" }], "references": { "parent": ["room-dms"] } }),
    );
    failing.fail_at = Some(("room-1".into(), crate::error("rights.denied", "denied", json!({ "id": "room-1" }))));
    let e = upgrade_channels(&failing, &failing, &failing, &json!({})).unwrap_err();
    assert!(
        e.contains("rights.denied") && e.contains("\"room\":\"room-1\"") && e.contains("kind"),
        "{e}"
    );
}

// ---------------------------------------------------------------------------------------------
// the catalog

/// The operations, the lifecycle hooks and the profiles of channels as `module.ts` declares them.
#[test]
fn module_declares_channels() {
    let flat = super::module_flat();
    for op in ["setChannelState", "reportChannel", "resolveChannel", "myChannels", "mayIngest"] {
        assert!(flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["system"] }}"#)), "{op}");
    }
    assert!(flat.contains(r#"{ name: "createChannel", impersonates: ["rooms", "system"] }"#));
    // called from another module's operations and upgrade hooks: no flag that would refuse that
    // `facets` attaches the channel type to the object, which `system` cannot read
    assert!(flat.contains(r#"{ name: "adoptChannel", impersonates: ["system", "facets"] },"#));
    assert!(flat.contains(r#"{ name: "facets", profiles: ["facetKeeper"] }"#));
    let facet_keeper = &flat[flat.find(r#"name: "facetKeeper""#).unwrap()..flat.find(r#"name: "readsChannel""#).unwrap()];
    assert!(
        facet_keeper.contains(r#"{ sign: "+", art: ["read"], types: ["*"], room: "root" }"#)
            && facet_keeper.contains(r#"{ sign: "+", art: ["create"], types: ["dms:Channel"], room: "root" }"#)
            && facet_keeper.matches("{ sign:").count() == 2,
        "facetKeeper reads every type and creates only channels: {facet_keeper}"
    );
    for flag in ["hookOnly", "directOnly", "humanOnly"] {
        let at = flat.find(r#"name: "adoptChannel""#).unwrap();
        let entry = &flat[at..at + flat[at..].find('}').unwrap()];
        assert!(!entry.contains(flag), "{flag}");
    }
    assert!(flat.contains(r#"{ name: "upgradeChannels", hookOnly: true, impersonates: ["rooms", "readers"] },"#));
    assert!(flat.contains(r#"{ type: "dms:Channel", on: "delete", phase: "before", op: "guardChannel" },"#));
    assert!(flat.contains(r#"{ name: "guardChannel", hookOnly: true, impersonates: ["system", "rooms", "facets"] },"#));
    for on in [r#"on: "create", phase: "before""#, r#"on: "update", phase: "before""#] {
        assert!(
            flat.contains(&format!(r#"{{ type: "dms:Channel", {on}, op: "guardChannel" }}"#)),
            "{on}"
        );
    }
    assert!(include_str!("../../../component/src/lib.rs").contains("\"guardChannel\" =>"));
    // link hooks only at `channelRoom` (the readers are derived from a seat since 0.8.0), ends no facet type of a channel may
    // reuse: the kernel names a link hook's end by its bare name and refuses one several
    // references share
    for on in ["link", "unlink"] {
        assert!(flat.contains(&format!(
            r#"{{ type: "dms:Channel", on: "{on}", end: "channelRoom", phase: "before", op: "guardChannel" }}"#
        )));
        assert!(!flat.contains(&format!(r#"on: "{on}", end: "channelReaders""#)));
        assert!(flat.contains(&format!(
            r#"{{ type: "dms:Document", on: "{on}", end: "channel", phase: "before", op: "guardChannel" }}"#
        )));
        assert!(flat.contains(&format!(
            r#"{{ type: "dms:Document", on: "{on}", end: "releasedFrom", phase: "before", op: "guardChannel" }}"#
        )));
        assert!(flat.contains(&format!(
            r#"{{ type: "dms:Channel", on: "{on}", end: "channelReleased", phase: "before", op: "guardChannel" }}"#
        )));
    }
    assert_eq!(flat.matches(r#"on: "link""#).count() + flat.matches(r#"on: "unlink""#).count(), 12);
    assert!(include_str!("../../../../i3cm/types/documents.ts").contains(r#"channelReleased!: Ref<Document, "releasedFrom", "0..1">[];"#));
    assert!(include_str!("../../../../i3cm/types/documents.ts").contains(r#"channelRoom?: Ref<Room, "channel", "0..1">;"#));
    assert!(flat.contains(r#"{ sign: "+", art: ["read"], types: ["base:Registered"], room: "root" }"#));
    assert!(flat.contains(r#"{ on: "activate", op: "upgradeChannels" },"#));
    assert!(flat.contains(r#"{ on: "upgrade", op: "upgradeChannels" },"#));
    let component = include_str!("../../../component/src/lib.rs");
    for op in [
        "createChannel",
        "setChannelState",
        "reportChannel",
        "resolveChannel",
        "myChannels",
        "mayIngest",
        "adoptChannel",
        "upgradeChannels",
        "setChannelReaders",
        "deleteChannel",
    ] {
        assert!(component.contains(&format!("\"{op}\" =>")), "{op} dispatched");
    }
    for op in ["createScanSource", "deleteScanSource", "keepReaders"] {
        assert!(!component.contains(&format!("\"{op}\" =>")), "{op} is gone");
    }
    // the carrier writes channels anywhere (adopted ones lie outside the module room)
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(keeper.contains(r#"{ sign: "+", art: ["read", "create", "write"], types: ["dms:Channel"], room: "root" }"#));
    assert!(keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" }"#));
    assert!(keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:AgentAccount"], room: "root" }"#));
    // the profiles of channels and the three roles
    let profile = |name: &str| -> String {
        let at = flat.find(&format!(r#"{{ name: "{name}""#)).unwrap_or_else(|| panic!("{name}"));
        let rest = &flat[at..];
        rest[..rest.find("] },").unwrap()].to_string()
    };
    // channels go only through deleteChannel; no administering profile creates or writes the
    // deprecated scan sources any more, and the former name has no rights
    assert!(profile("channelAdmin").contains(r#"art: ["read", "write", "create"], types: ["dms:Channel"], room: "dms" }"#));
    assert!(!profile("channelAdmin").contains("dms:ScanSource"));
    // channel admins read the rooms of the channels (the seats of a channel's room), there only
    assert!(profile("channelAdmin").contains(r#"{ sign: "+", art: ["read"], types: ["base:Room"], room: "dms" }"#));
    assert!(!profile("channelAdmin").contains(r#"types: ["base:Room"], room: "root""#));
    let rights = |name: &str| {
        let p = profile(name);
        p[p.find("rights: [").unwrap()..].to_string()
    };
    assert_eq!(rights("sourceAdmin"), "rights: [");
    assert!(flat.contains(r#"{ name: "sourceAdmin", rights: [] },"#));
    assert!(profile("intakeResponsible").contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:Channel"], room: "root" }"#));
    assert!(
        profile("preparationResponsible")
            .contains(r#"{ sign: "+", art: ["read", "history"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" }"#)
    );
    // the marker by which `upgradeStock` recognises the stock role: create on the marks, which no
    // other profile shipped holds (granting the profile grants the operation)
    assert!(
        profile("stockResponsible")
            .contains(r#"{ sign: "+", art: ["read", "create", "history"], types: ["dms:UpgradeFailure"], room: "dms-work" }"#)
    );
    assert!(
        profile("preparationResponsible").contains(r#"{ sign: "+", art: ["read"], types: ["dms:Document", "dms:Image"], room: "root" }"#)
    );
    // they write only the tasks the module attached for them, in the work room
    for role in ["preparationResponsible", "stockResponsible"] {
        let p = profile(role).replace(
            r#"{ sign: "+", art: ["read", "write"], types: ["tasks:Task"], room: "dms-work" }"#,
            "",
        );
        assert!(!p.contains(r#""write""#), "{role} writes nothing else directly");
    }
    // no other profile shipped carries the markers of the two roles
    for (role, marker) in [
        ("preparationResponsible", r#""history"], types: ["dms:RenderRecord""#),
        ("stockResponsible", r#""create", "history"], types: ["dms:UpgradeFailure""#),
    ] {
        let profiles = &flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()];
        assert_eq!(profiles.matches(marker).count(), 1, "{role}: the marker {marker} once");
    }
    assert!(profile("importer").contains(r#"{ sign: "+", art: ["create"], types: ["dms:Document"], room: "dms" }"#));
    // the types: a scan source is a facet of a channel; a channel never freezes and is never
    // cloned (its room, its released documents and its readers' rights are the module's)
    let types = super::flat_of(include_str!("../../../../i3cm/types/documents.ts"));
    assert!(types.contains(r#"@ns("dms") @requires(Channel) export class ScanSource {"#));
    assert!(types.contains(
        r#"@ns("dms") @noFreeze @notClonable @defaultView({ icon: "channel.svg", views: ["dms:channels"] }) export class Channel {"#
    ));
    assert!(types.contains(r#"channel?: Ref<Channel, "arrivals", "0..n">;"#));
    // `failing` stays declared while the stock may still carry it: the named filters of the upgrade
    // compare with it, and the kernel refuses a literal that is no value of the enumeration
    assert!(types.contains(r#"@indexed state!: Enum<"active" | "paused" | "failing" | "retired">;"#));
    // the fault and the refused items: facets of the channel, written by the module's carrier only
    assert!(types.contains(r#"@ns("dms") @requires(Channel) export class ChannelFault {"#));
    assert!(types.contains(r#"@ns("dms") @requires(Channel) export class RejectedCases {"#));
    assert!(keeper.contains(
        r#"{ sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:ChannelFault", "dms:RejectedCases"], room: "root" }"#
    ));
    let profiles = &flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()];
    assert_eq!(
        profiles
            .matches(r#""create", "write", "delete"], types: ["dms:ChannelFault""#)
            .count(),
        1,
        "only the carrier attaches a fault"
    );
    assert!(!profiles.contains(r#""create"], types: ["dms:RejectedCases""#));
    assert!(profile("intakeResponsible").contains(r#"{ sign: "+", art: ["read"], types: ["dms:ChannelFault"], room: "root" }"#));
    assert!(
        profile("intakeResponsible")
            .contains(r#"{ sign: "+", art: ["read", "write", "delete"], types: ["dms:RejectedCases"], room: "root" }"#)
    );
    assert!(flat.contains(r#"{ name: "sourceReader", assign: "data", rights: [] },"#));
    for reader in ["channelReader", "readerGrantor"] {
        assert!(profile(reader).contains(r#""dms:ChannelFault", "dms:RejectedCases"]"#), "{reader}");
    }
}

/// A report that changes nothing (repeated within the same second, no new refused case) writes
/// nothing; a time of a refused case is kept in UTC with seconds.
#[test]
fn a_report_without_news_writes_nothing_and_times_are_utc() {
    let view = with_part(
        channel(CH, "S", "mailbox", "active", Some(ROOM)),
        "dms:RejectedCases",
        json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1 }),
    );
    let system = system_with(vec![view]);
    let out = report(
        &system,
        json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "a" }] }),
    )
    .unwrap();
    assert_eq!(out, json!({ "channel": CH, "state": "active", "errorRun": 0 }));
    assert!(system.orders.borrow().is_empty(), "{:?}", system.orders.borrow());

    let system = system_with(vec![channel(CH, "S", "mailbox", "active", Some(ROOM))]);
    let p = json!({ "channel": CH, "ok": true, "rejected": [{ "code": "x", "ref": "b", "at": "2026-12-17T16:30:00.250+01:00" }] });
    report(&system, p).unwrap();
    assert_eq!(
        written(&system, "dms:RejectedCases").unwrap()["cases"][0]["at"],
        "2026-12-17T15:30:00Z"
    );
}

/// `truncated` when the cap cuts the list.
#[test]
fn my_channels_says_when_the_list_is_cut() {
    let views: Vec<Value> = (0..MAX_LISTED + 1)
        .map(|i| channel(&format!("c{i:05}"), &format!("n{i:05}"), "folder", "active", Some("r")))
        .collect();
    let caller = Fake {
        may: vec!["create@dms:Document".into()],
        ..Fake::default()
    };
    let out = my_channels(&caller, &system_with(views), &json!({})).unwrap();
    assert_eq!(out["truncated"], true);
    let out = my_channels(&caller, &tenant_channels(), &json!({})).unwrap();
    assert!(out.get("truncated").is_none());
}

/// The hook takes an empty name as missing and leaves a room whose end `channel` names another
/// channel unlinked; a refusal of the kernel names the scan source, and a run after the cause is
/// gone finishes the work (the hook is all-or-nothing per section, so the section starts again).
#[test]
fn the_hook_checks_before_it_writes_and_names_what_fails() {
    let mut nameless = old_source("s1", Some("room-1"), &[]);
    nameless["parts"][0]["attributes"]["name"] = json!("  ");
    let mut system = system_with(vec![nameless, old_source("s2", Some("room-2"), &[])]);
    system.views.insert(
        "room-2".into(),
        json!({ "id": "room-2", "types": [{ "type": "base:Room" }], "references": { "channel": ["other"] } }),
    );
    system
        .views
        .insert("other".into(), channel("other", "Other", "folder", "active", Some("room-2")));
    let out = upgrade_channels(&system, &system, &system, &json!({})).unwrap();
    assert_eq!(out["channels"]["attached"], 2);
    assert_eq!(out["channels"]["withoutRoom"], 1);
    let orders = system.orders.borrow();
    assert_eq!(orders[0][0]["values"]["name"], "s1");
    assert_eq!(orders[0][1]["to"], "room-1");
    assert_eq!(orders[1].as_array().unwrap().len(), 1, "s2: no room link");
    drop(orders);

    let failing = Fake {
        fail_at: Some(("s2".into(), crate::error("lock.held", "held", json!({ "id": "s2" })))),
        ..system_with(vec![old_source("s1", Some("room-1"), &[]), old_source("s2", Some("room-2"), &[])])
    };
    let e = upgrade_channels(&failing, &failing, &failing, &json!({})).unwrap_err();
    assert!(
        e.contains("\"lock.held\"") && e.contains("\"id\":\"s2\"") && e.contains("createChannel"),
        "{e}"
    );
    // the kernel took the section back; the run after it starts again and passes what is done
    let mut s1 = old_source("s1", Some("room-1"), &[]);
    s1["types"].as_array_mut().unwrap().push(json!({ "type": "dms:Channel" }));
    let again = system_with(vec![s1, old_source("s2", Some("room-2"), &[])]);
    let out = upgrade_channels(&again, &again, &again, &json!({})).unwrap();
    assert_eq!(
        (out["channels"]["attached"].clone(), out["channels"]["present"].clone()),
        (json!(1), json!(1))
    );
}

/// An update that repeats the current value of a managed attribute passes (a form that sends the
/// whole channel back); a different value is refused.
#[test]
fn the_guard_compares_with_the_current_value() {
    let update = |values: Value| json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": CH, "op": { "op": "update", "id": CH, "types": { "dms:Channel": values } } });
    assert!(
        guard(
            "acct-intake",
            update(json!({ "name": "N", "kind": "folder", "ingestTypes": null, "ingestRooms": null }))
        )
        .is_ok()
    );
    assert!(
        guard("acct-intake", update(json!({ "kind": "upload" })))
            .unwrap_err()
            .contains("\"what\":\"kind\"")
    );
    assert!(guard("acct-intake", update(json!({ "ingestRooms": [] }))).is_err());
}

/// A create by someone else than the carriers: only `dms:Channel`, as `createChannel` makes it (a
/// scanner too); no other types, also not the deprecated `dms:ScanSource`, and no kind of a facet
/// type of another module.
#[test]
fn the_guard_on_create_keeps_to_what_create_channel_does() {
    let create =
        |types: Value| json!({ "phase": "before", "on": "create", "type": "dms:Channel", "op": { "op": "create", "types": types } });
    // createChannel with kind scanner, in the caller's identity
    assert!(
        guard(
            "acct-admin",
            create(json!({ "dms:Channel": { "name": "S", "kind": "scanner", "state": "active" } }))
        )
        .is_ok()
    );
    for (types, what) in [
        (
            json!({ "dms:Channel": { "name": "S", "kind": "scanner", "state": "active" }, "dms:ScanSource": { "name": "S" } }),
            "dms:ScanSource",
        ),
        (json!({ "dms:Channel": { "name": "M", "kind": "mailbox" } }), "kind"),
        (
            json!({ "dms:Channel": { "name": "M", "kind": "mailbox" }, "dms:ScanSource": { "name": "M" } }),
            "dms:ScanSource",
        ),
        (
            json!({ "dms:Channel": { "name": "D", "kind": "folder" }, "dms:Document": { "title": "t" } }),
            "dms:Document",
        ),
        (
            json!({ "dms:Channel": { "name": "M", "kind": "folder" }, "mail:Mailbox": {} }),
            "mail:Mailbox",
        ),
    ] {
        let e = guard("acct-admin", create(types)).unwrap_err();
        assert!(e.contains(&format!("\"what\":\"{what}\"")), "{what}: {e}");
    }
    assert!(
        guard(
            "acct-dms-system",
            create(json!({ "dms:Channel": { "kind": "mailbox" }, "mail:Mailbox": {} }))
        )
        .is_ok()
    );
}

/// The check for types of dms reads the object as the carrier of dms too: a part of dms the
/// calling carrier cannot see still refuses the adoption.
#[test]
fn adopt_channel_sees_dms_types_the_caller_cannot() {
    let mut system = mail_tenant();
    system.views.insert(
        MB.into(),
        json!({ "id": MB, "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": {} }], "references": {} }),
    );
    let e = adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap_err();
    assert!(e.contains("dms.bad_params") && e.contains("\"param\":\"id\""), "{e}");
    assert!(system.ops().is_empty());
}

/// A caller who may neither read nor write the channel ("blind") is refused every update of a
/// managed attribute alike, a matching guess as a wrong one, without the guard reading the
/// channel, and every link of `channelRoom`; an update without a managed attribute passes on to
/// the kernel's rights check. Such a caller may still create a channel (`create@dms:Channel`
/// alone, a profile of another kind) and the kernel lets it write that channel in the same order:
/// the guard is what stops it there.
#[test]
fn the_guard_tells_nothing_to_writers_without_the_right() {
    let blind = Fake {
        me: "acct-stranger".into(),
        ..Fake::default()
    };
    let mut lying = channel(CH, "C", "folder", "active", Some(ROOM));
    lying["rooms"] = json!([ROOM]);
    let system = system_with(vec![lying]);
    let carriers = ["acct-dms-system".to_string()];
    let update = |values: Value| json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": CH, "op": { "op": "update", "id": CH, "types": { "dms:Channel": values } } });
    let link = |on: &str| json!({ "phase": "before", "on": on, "type": "dms:Channel", "id": CH, "end": "channelRoom", "other": "room-x", "reference": "dms:Channel.channelRoom", "op": {} });
    // nothing to do with the channel at all: left to the kernel, which answers as for an unknown
    // object (`object.not_found`), so the answer does not tell that the id is a channel
    for p in [
        update(json!({ "kind": "folder" })),
        update(json!({ "kind": "upload" })),
        update(json!({ "ingestRooms": null })),
        update(json!({ "name": "N" })),
        link("link"),
        link("unlink"),
    ] {
        assert_eq!(guard_channel(&blind, &system, &carriers, &p).unwrap(), json!({}), "{p}");
    }
    // blind but allowed to create channels where it lies (it may be this order's own new
    // channel): refused, a matching guess as a wrong one
    let creator = Fake {
        me: "acct-custom".into(),
        may_on: vec![(ROOM.into(), "create@dms:Channel".into())],
        ..Fake::default()
    };
    let matching = guard_channel(&creator, &system, &carriers, &update(json!({ "kind": "folder" }))).unwrap_err();
    let wrong = guard_channel(&creator, &system, &carriers, &update(json!({ "kind": "upload" }))).unwrap_err();
    assert_eq!(matching, wrong, "the same answer for a matching and a wrong guess");
    assert!(matching.contains("\"what\":\"kind\""), "{matching}");
    for on in ["link", "unlink"] {
        let e = guard_channel(&creator, &system, &carriers, &link(on)).unwrap_err();
        assert!(e.contains("\"what\":\"channelRoom\""), "{on}: {e}");
    }
    assert_eq!(
        guard_channel(&creator, &system, &carriers, &update(json!({ "name": "N" }))).unwrap(),
        json!({})
    );
    // an attach is refused for every writer but the carriers: it compares nothing
    let attach = json!({ "phase": "before", "on": "create", "type": "dms:Channel", "id": CH, "op": { "op": "attach", "id": CH, "types": { "dms:Channel": {} } } });
    assert!(
        guard_channel(&blind, &system, &carriers, &attach)
            .unwrap_err()
            .contains("\"what\":\"attach\"")
    );
    // lazy: no managed attribute, no read
    struct NoReads;
    impl Host for NoReads {
        fn get_view(&self, _id: &str) -> Result<Value, String> {
            panic!("the guard read the channel")
        }
        fn order(&self, _ops: &Value) -> Result<Value, String> {
            unreachable!()
        }
    }
    let writer = Fake {
        me: "acct-intake".into(),
        may: vec!["write@dms:Channel".into()],
        ..Fake::default()
    };
    assert!(guard_channel(&writer, &NoReads, &carriers, &update(json!({ "name": "N", "state": "paused" }))).is_ok());
}

/// A profile with `create@dms:Channel` alone (neither read nor write) creates a channel and, in
/// the same order, tries to give it a room and ingest lists: refused.
#[test]
fn a_creator_without_read_or_write_is_refused_too() {
    let carriers = ["acct-dms-system".to_string()];
    let creator = Fake {
        me: "acct-custom".into(),
        ..Fake::default()
    };
    let system = Fake::default();
    let link = json!({ "phase": "before", "on": "link", "type": "dms:Channel", "id": "new-ch", "end": "channelRoom",
        "other": "room-x", "reference": "dms:Channel.channelRoom", "op": {} });
    assert!(
        guard_channel(&creator, &system, &carriers, &link)
            .unwrap_err()
            .contains("\"dms.channel_managed\"")
    );
    let update = json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": "new-ch",
        "op": { "op": "update", "id": "new-ch", "types": { "dms:Channel": { "ingestRooms": ["room-x"] } } } });
    // the new channel visible to the carrier, in a room where the creator may create channels
    let mut new_ch = channel("new-ch", "N", "folder", "active", None);
    new_ch["rooms"] = json!(["room-dms"]);
    let seen = system_with(vec![new_ch]);
    let in_room = Fake {
        me: "acct-custom".into(),
        may_on: vec![("room-dms".into(), "create@dms:Channel".into())],
        ..Fake::default()
    };
    assert!(
        guard_channel(&in_room, &seen, &carriers, &link)
            .unwrap_err()
            .contains("\"what\":\"channelRoom\"")
    );
    assert!(
        guard_channel(&in_room, &seen, &carriers, &update)
            .unwrap_err()
            .contains("\"what\":\"ingestRooms\"")
    );
    assert!(
        guard_channel(&creator, &system, &carriers, &update)
            .unwrap_err()
            .contains("\"what\":\"ingestRooms\"")
    );
}

/// A writer who may write channels but not the object's other types (`intakeResponsible` at an
/// adopted mailbox or a scanner's channel: no write on `mail:Mailbox` or `dms:ScanSource`) is
/// checked by the guard: the right is asked for `dms:Channel` alone, as a plain `write` would ask
/// for every type and let such a writer through to the kernel, which would allow the change.
#[test]
fn a_writer_of_channels_only_is_still_guarded() {
    let carriers = ["acct-dms-system".to_string()];
    let mailbox = with_attrs(
        channel(CH, "info@", "mailbox", "active", Some("room-mb")),
        json!({ "ingestTypes": ["mail:Mail"], "ingestRooms": ["room-mails"] }),
    );
    let mut scanner = channel(CH, "Scanner", "scanner", "active", Some(ROOM));
    scanner["types"].as_array_mut().unwrap().push(json!({ "type": "dms:ScanSource" }));
    for (view, other) in [(mailbox, "mail:Mailbox"), (scanner, "dms:ScanSource")] {
        let mut v = view.clone();
        v["types"].as_array_mut().unwrap().push(json!({ "type": other }));
        let system = system_with(vec![v.clone()]);
        // may write the channel's type, not the object's other one
        let writer = Fake {
            me: "acct-intake".into(),
            may_on: vec![(CH.into(), "write@dms:Channel".into())],
            ..Fake::default()
        }
        .with(CH, v);
        assert!(!writer.may(CH, "write").unwrap(), "{other}: a plain write asks for every type");
        let update = json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": CH,
            "op": { "op": "update", "id": CH, "types": { "dms:Channel": { "ingestRooms": ["room-x"] } } } });
        let e = guard_channel(&writer, &system, &carriers, &update).unwrap_err();
        assert!(
            e.contains("\"dms.channel_managed\"") && e.contains("\"what\":\"ingestRooms\""),
            "{other}: {e}"
        );
        let unlink = json!({ "phase": "before", "on": "unlink", "type": "dms:Channel", "id": CH, "end": "channelRoom",
            "other": ROOM, "reference": "dms:Channel.channelRoom", "op": {} });
        let e = guard_channel(&writer, &system, &carriers, &unlink).unwrap_err();
        assert!(e.contains("\"what\":\"channelRoom\""), "{other}: {e}");
    }
}

/// A channel made directly by a writer of channels (`channelAdmin` creates `dms:Channel` in the
/// module room) gets no room: linking `channelRoom` in the same order is refused. The kernel lets
/// the creator of an object write it with `create` alone, so the guard asks for `read` as well and
/// does not let such a creator pass as one without rights.
#[test]
fn a_direct_create_gets_no_room() {
    let carriers = ["acct-dms-system".to_string(), "acct-dms-rooms".to_string()];
    let system = Fake::default();
    // the creator in the same order: may read the new channel, not (yet) write it
    let admin = Fake {
        me: "acct-admin".into(),
        may_on: vec![("new-ch".into(), "read@dms:Channel".into())],
        ..Fake::default()
    };
    let create = json!({ "phase": "before", "on": "create", "type": "dms:Channel",
        "op": { "op": "create", "types": { "dms:Channel": { "name": "C", "kind": "folder" } } } });
    assert!(guard_channel(&admin, &system, &carriers, &create).is_ok());
    for (end_room, what) in [("room-dms", "own room"), ("room-mb", "foreign room")] {
        let link = json!({ "phase": "before", "on": "link", "type": "dms:Channel", "id": "new-ch", "end": "channelRoom",
            "other": end_room, "reference": "dms:Channel.channelRoom", "op": {} });
        let e = guard_channel(&admin, &system, &carriers, &link).unwrap_err();
        assert!(
            e.contains("\"dms.channel_managed\"") && e.contains("\"what\":\"channelRoom\""),
            "{what}: {e}"
        );
    }
    // without a room it takes nothing and reserves nothing
    let roomless = system_with(vec![channel(CH, "C", "folder", "active", None)]);
    let importer_any = importer(&[ROOM]);
    assert_eq!(
        may_ingest(&importer_any, &roomless, &json!({ "channel": CH })).unwrap(),
        json!({ "ok": false })
    );
}

/// Only a `dms:Channel` that links the room at `channelRoom` makes it a channel's room: a scan
/// source's own `room` (kept one more version) and another module's object at an end `channel`
/// of the room neither reserve the room nor block adopting it (and nobody but the carriers can
/// link `channelRoom`).
#[test]
fn only_the_channel_end_makes_a_channel_room() {
    use crate::channel::channels_at;
    let mut system = system_with(vec![
        channel(CH, "C", "folder", "active", Some(ROOM)),
        old_source("s0", Some("room-old"), &[]),
        json!({ "id": "x-1", "types": [{ "type": "x:Thing" }], "references": { "channel": [ROOM] } }),
    ]);
    let room = |id: &str, refs: Value| json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs });
    assert_eq!(
        channels_at(&system, ROOM, &room(ROOM, json!({ "channel": [CH] }))),
        vec![CH.to_string()]
    );
    assert!(channels_at(&system, "room-old", &room("room-old", json!({ "scanSource": ["s0"] }))).is_empty());
    assert!(channels_at(&system, "room-z", &room("room-z", json!({ "channel": ["x-1"] }))).is_empty());
    // a channel listed at the room but linked elsewhere does not count either
    assert!(channels_at(&system, "room-z", &room("room-z", json!({ "channel": [CH] }))).is_empty());
    let old = room("room-old", json!({ "scanSource": ["s0"] }));
    assert!(!crate::is_channel_room(&system, "room-old", &old), "a scan source's room alone");
    // a frozen scan source the upgrade could not make a channel keeps its room reserved
    let mut frozen = old_source("s9", Some("room-frozen"), &[]);
    frozen["frozen"] = json!(true);
    system.views.insert("s9".into(), frozen.clone());
    let frozen_room = room("room-frozen", json!({ "scanSource": ["s9"] }));
    assert!(crate::is_channel_room(&system, "room-frozen", &frozen_room));
    // frozen but a channel already: its channelRoom decides
    frozen["types"].as_array_mut().unwrap().push(json!({ "type": "dms:Channel" }));
    system.views.insert("s9".into(), frozen);
    assert!(!crate::is_channel_room(&system, "room-frozen", &frozen_room));
    system.views.insert("room-z".into(), room("room-z", json!({ "channel": ["x-1"] })));
    assert!(!crate::is_channel_room(&system, "room-z", &system.get("room-z").unwrap()));
}

/// The carrier of dms reads a carrier account only with `read` on `base:Registered` as well: the
/// kernel's rights hold per part, so `base:AgentAccount` alone shows no `key`, and no carrier
/// could adopt a channel.
#[test]
fn the_carrier_reads_the_registration_of_carrier_accounts() {
    let blind = Fake {
        rights: Some(keeper().into_iter().filter(|r| r != "read@base:Registered").collect()),
        ..mail_tenant()
    };
    let e = adopt_channel(&mail_carrier(), &blind, &adopt_params()).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    let seeing = Fake {
        rights: Some(keeper()),
        ..mail_tenant()
    };
    assert!(crate::channel::is_module_carrier(&seeing, MAIL_CARRIER));
    assert!(!crate::channel::is_module_carrier(&blind, MAIL_CARRIER));
}

/// The mail module's carrier adopts its mailbox, then again with other `ingestRooms`: the second
/// call finds an object that carries `dms:Channel` too, which that carrier does not write. Its
/// right is asked for the object's own types only, so the repeat passes.
#[test]
fn the_same_carrier_adopts_twice() {
    let system = mail_tenant();
    assert_eq!(
        adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap()["adopted"],
        json!(true)
    );
    // the object after the first call
    let mut both = channel(MB, "info@", "mailbox", "active", Some("room-mb"));
    both["types"].as_array_mut().unwrap().insert(0, json!({ "type": "mail:Mailbox" }));
    both["rooms"] = json!(["room-mb"]);
    let mut system = mail_tenant();
    system.views.insert(MB.into(), both.clone());
    let carrier = mail_carrier().with(MB, both);
    assert!(!carrier.may(MB, "write").unwrap(), "a plain write asks for dms:Channel too");
    let mut p = adopt_params();
    p["ingestRooms"] = json!(["room-mails", "room-mb"]);
    let out = adopt_channel(&carrier, &system, &p).unwrap();
    assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": false }));
    assert_eq!(
        system.orders.borrow()[0]["ops"][0]["types"]["dms:Channel"]["ingestRooms"],
        json!(["room-mails", "room-mb"])
    );
}

// ---------------------------------------------------------------------------------------------
// new objects of another module's facet type: create with `dms:Channel`, then `adoptChannel`

fn facet_create(types: Value) -> Value {
    json!({ "phase": "before", "on": "create", "type": "dms:Channel", "id": MB, "op": { "op": "create", "ref": "mb", "types": types } })
}

fn guard_as(me: &str, p: &Value) -> Result<Value, String> {
    let writer = Fake {
        me: me.into(),
        ..Fake::default()
    };
    let mut system = mail_tenant();
    system
        .views
        .insert("acct-dms-system".into(), carrier_account("acct-dms-system", "dms:system"));
    system
        .views
        .insert("acct-tasks".into(), carrier_account("acct-tasks", "tasks:system"));
    guard_channel(&writer, &system, &["acct-dms-system".to_string()], p)
}

/// The mail module's carrier creates a mailbox with `dms:Channel` (name, kind, state only); then
/// `adoptChannel` in the same operation links its room and sets the lists.
#[test]
fn a_foreign_carrier_creates_its_facet_with_the_channel_then_adopts_it() {
    let create = facet_create(json!({ "mail:Mailbox": { "address": "info@" },
        "dms:Channel": { "name": "info@", "kind": "mailbox", "state": "active", "description": "Inbox" } }));
    assert_eq!(guard_as(MAIL_CARRIER, &create).unwrap(), json!({}));
    // the object now: a mailbox and a channel without a room
    let mut system = mail_tenant();
    let mut mb = channel(MB, "info@", "mailbox", "active", None);
    mb["rooms"] = json!(["room-mb"]);
    mb["types"].as_array_mut().unwrap().insert(0, json!({ "type": "mail:Mailbox" }));
    system.views.insert(MB.into(), mb);
    let out = adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap();
    assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": true }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "update", "id": MB, "types": { "dms:Channel": { "ingestTypes": ["mail:Mail", "mail:MailAttachment"], "ingestRooms": ["room-mails"] } } }),
            json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": MB, "to": "room-mb" }),
        ]
    );
    // a room the object does not lie in is refused as at a first adoption
    let mut p = adopt_params();
    p["room"] = json!("room-other");
    let system2 = Fake {
        views: system.views.clone(),
        ..mail_tenant()
    };
    assert!(
        adopt_channel(&mail_carrier(), &system2, &p)
            .unwrap_err()
            .contains("\"dms.bad_params\"")
    );
}

/// Refused: a person or a channel admin with the same create, a foreign carrier with a type of
/// dms, with another module's type only, without a type of its own, with ingest lists or other
/// attributes, of the kind `scanner`.
#[test]
fn only_a_foreign_carrier_with_its_own_type_and_plain_values_passes() {
    let good = || json!({ "mail:Mailbox": {}, "dms:Channel": { "name": "info@", "kind": "mailbox", "state": "active" } });
    for who in ["acct-person", "acct-admin"] {
        let e = guard_as(who, &facet_create(good())).unwrap_err();
        assert!(e.contains("\"dms.channel_managed\""), "{who}: {e}");
    }
    let bad = [
        json!({ "mail:Mailbox": {}, "dms:Document": {}, "dms:Channel": { "name": "n", "kind": "mailbox" } }),
        json!({ "mail:Mailbox": {}, "dms:ScanSource": {}, "dms:Channel": { "name": "n", "kind": "mailbox" } }),
        json!({ "tasks:Task": {}, "dms:Channel": { "name": "n", "kind": "mailbox" } }),
        json!({ "mail:Mailbox": {}, "dms:Channel": { "name": "n", "kind": "mailbox", "ingestTypes": ["mail:Mail"] } }),
        json!({ "mail:Mailbox": {}, "dms:Channel": { "name": "n", "kind": "mailbox", "ingestRooms": ["room-mails"] } }),
        json!({ "mail:Mailbox": {}, "dms:Channel": { "name": "n", "kind": "mailbox", "errorRun": 1 } }),
        json!({ "mail:Mailbox": {}, "dms:Channel": { "name": "n", "kind": "scanner" } }),
    ];
    for t in bad {
        let e = guard_as(MAIL_CARRIER, &facet_create(t.clone())).unwrap_err();
        assert!(e.contains("\"dms.channel_managed\""), "{t}: {e}");
    }
    // without a type of its own the ordinary rules hold: a mailbox channel alone is refused
    let e = guard_as(
        MAIL_CARRIER,
        &facet_create(json!({ "dms:Channel": { "name": "n", "kind": "mailbox" } })),
    )
    .unwrap_err();
    assert!(e.contains("\"dms.channel_managed\""), "{e}");
    // the room link stays the module's, also for the foreign carrier
    let link = json!({ "phase": "before", "on": "link", "type": "dms:Channel", "id": MB, "end": "channelRoom", "other": "room-mb",
        "reference": "dms:Channel.channelRoom", "op": { "op": "link", "reference": "dms:Channel.channelRoom", "from": MB, "to": "room-mb" } });
    let writer = Fake {
        me: MAIL_CARRIER.into(),
        may: vec!["write@dms:Channel".into()],
        ..Fake::default()
    };
    let e = guard_channel(&writer, &mail_tenant(), &["acct-dms-system".to_string()], &link).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\""), "{e}");
}

/// The root room and the rooms of dms are no channel's room for `adoptChannel`.
#[test]
fn adopt_channel_refuses_the_root_room_and_the_rooms_of_dms() {
    for (room, view) in [
        (
            "r-root",
            json!({ "id": "r-root", "types": [{ "type": "base:Room" }], "references": {} }),
        ),
        ("r-dms", room_view("r-dms", json!({ "parent": ["r-root"] }))),
        // a room dms made (directly under the module room), with or without a channel
        ("r-made", room_view("r-made", json!({ "parent": ["r-dms"] }))),
    ] {
        let mut system = mail_tenant();
        system.rooms = json!({ "dms": "r-dms", "dms-work": "r-work" });
        system.views.insert(room.into(), view);
        system.views.insert(
            MB.into(),
            json!({ "id": MB, "rooms": [room], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
        );
        let caller = Fake {
            me: MAIL_CARRIER.into(),
            may_on: vec![(MB.into(), "write@mail:Mailbox".into())],
            ..Fake::default()
        }
        .with(
            MB,
            json!({ "id": MB, "rooms": [room], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
        );
        let mut p = adopt_params();
        p["room"] = json!(room);
        let e = adopt_channel(&caller, &system, &p).unwrap_err();
        assert!(e.contains("\"dms.bad_params\"") && e.contains("root room"), "{room}: {e}");
        assert!(system.orders.borrow().is_empty());
    }
}

/// An adopted channel moves with its object: `adoptChannel` with another room relinks the room
/// after the same checks; a channel made by dms keeps its room; a document of another module's
/// type at the channel refuses the move.
#[test]
fn an_adopted_channel_moves_to_its_objects_new_room() {
    let moved = || {
        let mut system = mail_tenant();
        let mut mb = channel(MB, "info@", "mailbox", "active", Some("room-mb"));
        mb["rooms"] = json!(["room-mb", "room-new"]);
        mb["types"].as_array_mut().unwrap().insert(0, json!({ "type": "mail:Mailbox" }));
        system.views.insert(MB.into(), mb);
        system.views.insert("room-new".into(), room_view("room-new", json!({})));
        system
    };
    let mut p = adopt_params();
    p["room"] = json!("room-new");
    let system = moved();
    let out = adopt_channel(&mail_carrier(), &system, &p).unwrap();
    // the call that moves the channel only relinks it; the calls with `next` move the documents
    let mut next = p.clone();
    next["at"] = json!(0);
    next["clean"] = json!(false);
    next["left"] = json!(false);
    assert_eq!(
        out,
        json!({ "id": MB, "room": "room-new", "adopted": false, "rehomed": true, "moved": 0, "skipped": [], "skippedCount": 0, "more": true, "next": next })
    );
    assert_eq!(
        system.ops()[1]["types"]["dms:Channel"]["formerRooms"],
        json!(["room-mb"]),
        "{:?}",
        system.ops()
    );
    assert!(movements(&system).is_empty());
    let ops = system.ops();
    assert_eq!(
        &ops[ops.len() - 2..],
        &[
            json!({ "op": "unlink", "id": MB, "end": "channelRoom", "target": "room-mb" }),
            json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": MB, "to": "room-new" }),
        ]
    );
    // the old room is let go before the new one is linked
    super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &ops).unwrap();
    let mut swapped = ops.clone();
    let n = swapped.len();
    swapped.swap(n - 2, n - 1);
    assert!(super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &swapped).is_err());
    // a room the object does not lie in, a room of another channel it lies in; a room of another
    // channel it does not lie in gets the generic answer, which tells nothing about that room
    for (room, lies_in, why) in [
        ("room-other", false, "not a room the object lies in"),
        ("room-taken", true, "another channel"),
        ("room-taken", false, "not a room the object lies in"),
    ] {
        let mut system = moved();
        if lies_in {
            system.views.get_mut(MB).unwrap()["rooms"] = json!(["room-mb", "room-taken"]);
        }
        let mut p = adopt_params();
        p["room"] = json!(room);
        let e = adopt_channel(&mail_carrier(), &system, &p).unwrap_err();
        assert!(e.contains("\"dms.bad_params\"") && e.contains(why), "{room} {lies_in}: {e}");
        assert!(system.orders.borrow().is_empty());
    }
    // a document with a facet of a third module at the channel: neither the carrier `system` nor
    // the caller reads that type (as in the kernel); the carrier `facets` reads every type and
    // decides, before anything moves
    for (t, refused) in [("archive:Hold", true), ("tasks:Task", false)] {
        let m1 = json!({ "id": "m1", "types": [{ "type": "dms:Document" }, { "type": t }],
                         "parts": [{ "type": "dms:Document", "attributes": {} }],
                         "placements": [{ "room": "room-mb", "origin": "own" }], "rooms": ["room-mb"],
                         "references": { "channel": [MB] } });
        let mut system = moved();
        system.reads = Some(keeper_reads());
        system.views.get_mut(MB).unwrap()["references"]["arrivals"] = json!(["m1"]);
        system.views.insert("m1".into(), m1.clone());
        let mut facets = moved();
        facets.reads = Some(vec!["*".to_string()]);
        facets.views.insert("m1".into(), m1);
        // the caller has no view of m1: it cannot read the document at all
        let out = crate::adopt_channel(&mail_carrier(), &system, &facets, &p);
        if refused {
            let e = out.unwrap_err();
            assert!(
                e.contains("\"dms.channel_foreign_documents\"") && e.contains("\"document\":\"m1\""),
                "{e}"
            );
            assert_eq!(system.ops(), vec![json!({ "op": "hold", "id": MB })]);
            // the refusal names the document, never the type the caller cannot read
            assert!(!e.contains("archive:Hold"), "{e}");
        } else {
            // the task part and its marks do not block the move: the channel moves, and the
            // document follows in the call with `next`
            let out = out.unwrap();
            assert_eq!(out["rehomed"], true, "{out}");
            relinked(&mut system);
            let out = crate::adopt_channel(&mail_carrier(), &system, &facets, &out["next"]).unwrap();
            assert_eq!((out["moved"].clone(), out["skippedCount"].clone()), (json!(1), json!(0)), "{out}");
        }
    }
    // a channel made by dms keeps its room
    let mut system = moved();
    system.rooms = json!({ "dms": "r-dms" });
    system
        .views
        .insert("room-mb".into(), room_view("room-mb", json!({ "parent": ["r-dms"] })));
    let e = adopt_channel(&mail_carrier(), &system, &p).unwrap_err();
    assert!(e.contains("\"param\":\"id\"") && e.contains("not adopted"), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// The tenant of a mailbox channel in `room-mb` whose object lies in `room-new` too, with these
/// documents at its end `arrivals` (and `extra` objects besides).
fn moving(arrivals: Vec<Value>, extra: Vec<Value>) -> Fake {
    let mut system = mail_tenant();
    let mut mb = channel(MB, "info@", "mailbox", "active", Some("room-mb"));
    mb["rooms"] = json!(["room-mb", "room-new"]);
    mb["types"].as_array_mut().unwrap().insert(0, json!({ "type": "mail:Mailbox" }));
    mb["references"]["arrivals"] = json!(arrivals.iter().map(|d| d["id"].clone()).collect::<Vec<_>>());
    system.views.insert(MB.into(), mb);
    system.views.insert("room-new".into(), room_view("room-new", json!({})));
    for v in arrivals.into_iter().chain(extra) {
        system.views.insert(v["id"].as_str().unwrap().into(), v);
    }
    system
}

/// A document of the mailbox channel with these placements (`(room, origin)`).
fn placed_doc(id: &str, placements: &[(&str, &str)]) -> Value {
    let mut rooms: Vec<&str> = vec![];
    for (r, _) in placements {
        if !rooms.contains(r) {
            rooms.push(r);
        }
    }
    let p: Vec<Value> = placements.iter().map(|(r, o)| json!({ "room": r, "origin": o })).collect();
    json!({ "id": id, "rooms": rooms, "placements": p, "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": id } }], "references": { "channel": [MB] } })
}

/// Moving an adopted channel ends its documents' own placements in the old room (from `import`):
/// each is placed in the new room first where it has no own placement there, then taken out of the
/// old one, frozen documents too; placements elsewhere and of the filing rule stay; a part is
/// skipped, a document with loose images is moved (an object at its loose end that is gone is
/// passed over; no `align` since 0.7.0-alpha.19), a released document (no longer at `arrivals`) is
/// not touched.
#[test]
fn moving_a_channel_takes_its_documents_out_of_the_old_room() {
    let own_rule = [("room-mb", "own"), ("room-mb", "rule")];
    let mut d2 = placed_doc("d2", &[("room-mb", "own"), ("room-mb", "rule"), ("room-x", "own")]);
    d2["frozen"] = json!(true);
    let mut d3 = placed_doc("d3", &own_rule);
    d3["references"]["container"] = json!(["d1"]);
    let mut d5 = placed_doc("d5", &own_rule);
    d5["references"]["looseImages"] = json!(["l1"]);
    let mut released = placed_doc("r1", &[("room-mb", "own")]);
    released["references"] = json!({ "releasedFrom": [MB] });
    let mut system = moving(
        vec![
            placed_doc("d1", &own_rule),
            d2,
            d3,
            placed_doc("d4", &[("room-mb", "own"), ("room-mb", "rule"), ("room-new", "own")]),
            d5,
            placed_doc("d6", &[("room-mb", "rule")]),
        ],
        vec![released],
    );
    let mut p = adopt_params();
    p["room"] = json!("room-new");
    let out = move_and_go_on(&mut system, None, &p);
    assert_eq!(
        out,
        json!({ "id": MB, "room": "room-new", "adopted": false, "moved": 4, "skipped": ["d3"], "skippedCount": 1, "left": true })
    );
    // the channel is held before `arrivals` is read, as `import` holds it
    let trace = system.trace.borrow().clone();
    let hold = trace.iter().position(|t| *t == format!("order hold {MB}")).unwrap();
    let read = trace.iter().position(|t| *t == format!("ends {MB} arrivals")).unwrap();
    assert!(hold < read, "{trace:?}");
    let ops = system.ops();
    assert_eq!(ops[0], json!({ "op": "hold", "id": MB }));
    let place = |d: &str| json!({ "op": "place", "id": d, "room": "room-new" });
    let remove = |d: &str| json!({ "op": "remove", "id": d, "room": "room-mb" });
    assert_eq!(
        movements(&system),
        vec![
            place("d1"),
            remove("d1"),
            place("d2"),
            remove("d2"),
            remove("d4"),
            place("d5"),
            remove("d5")
        ]
    );
    // all in one page, but the part d3 keeps its own placement in the old room: the room stays in
    // `formerRooms` (written by the call that moved the channel), so the placement stays known
    assert!(!empties(&system), "{ops:?}");
    assert_eq!(system.views[MB]["parts"][0]["attributes"]["formerRooms"], json!(["room-mb"]));
    // without a document left, the first call with `next` empties the rooms
    let mut system = moving(vec![placed_doc("d1", &own_rule)], vec![]);
    move_and_go_on(&mut system, None, &p);
    assert!(empties(&system), "{:?}", system.ops());
}

/// A document left in a room of `formerRooms` (here a part with a placement of its own there)
/// keeps the rooms in `formerRooms` once the move is done: in one call, and in a pass over several
/// calls (`left` in `next`), where the page that ends the pass left nothing itself.
#[test]
fn a_document_left_keeps_the_former_rooms() {
    let mut part = placed_doc("d000", &[("room-mb", "own"), ("room-mb", "rule")]);
    part["references"]["container"] = json!(["x"]);
    let done = |i: usize| placed_doc(&format!("d{i:03}"), &[("room-new", "own"), ("room-new", "rule")]);
    // a repeat with the channel's room, one page
    let later = moved_channel(vec![part.clone(), done(1)]);
    let out = adopt_channel(&mail_carrier(), &later, &new_room_params()).unwrap();
    assert_eq!(
        out,
        json!({ "id": MB, "room": "room-new", "adopted": false, "moved": 0, "skipped": ["d000"], "skippedCount": 1, "left": true })
    );
    assert!(!empties(&later));
    // a pass of two pages: the first leaves the part, the second nothing
    let docs: Vec<Value> = std::iter::once(part).chain((1..101).map(done)).collect();
    let later = moved_channel(docs.clone());
    let out = adopt_channel(&mail_carrier(), &later, &new_room_params()).unwrap();
    assert_eq!(
        (out["next"]["at"].clone(), out["next"]["clean"].clone(), out["next"]["left"].clone()),
        (json!(100), json!(true), json!(true))
    );
    let later = moved_channel(docs.clone());
    let out = adopt_channel(&mail_carrier(), &later, &out["next"]).unwrap();
    assert_eq!((out["skippedCount"].clone(), out.get("more")), (json!(0), None));
    assert_eq!(out["left"], true);
    assert!(!empties(&later));
    // the same last page with `left: false` ends the move
    let mut p = new_room_params();
    p["at"] = json!(100);
    p["clean"] = json!(true);
    p["left"] = json!(false);
    let later = moved_channel(docs.clone());
    let out = adopt_channel(&mail_carrier(), &later, &p).unwrap();
    assert!(empties(&later));
    assert_eq!(out.get("left"), None);
    // without `left`, a call at another position than 0 counts as one of a pass that left one
    p.as_object_mut().unwrap().remove("left");
    let later = moved_channel(docs);
    let out = adopt_channel(&mail_carrier(), &later, &p).unwrap();
    assert!(!empties(&later));
    assert_eq!(out["left"], true);
    // a new pass from 0 starts with `left: false`: the last page of a pass that moved something
    let own = |i: usize| placed_doc(&format!("d{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
    let mut p = new_room_params();
    p["at"] = json!(100);
    p["clean"] = json!(false);
    p["left"] = json!(true);
    let out = adopt_channel(&mail_carrier(), &moved_channel((0..150).map(own).collect()), &p).unwrap();
    assert_eq!(out["moved"], 50);
    assert_eq!(
        (out["next"]["at"].clone(), out["next"]["clean"].clone(), out["next"]["left"].clone()),
        (json!(0), json!(true), json!(false))
    );
    let mut p = new_room_params();
    p["left"] = json!("no");
    let e = adopt_channel(&mail_carrier(), &moved_channel(vec![]), &p).unwrap_err();
    assert!(e.contains("\"param\":\"left\""), "{e}");
}

/// The channel after a move from `room-mb` to `room-new` that is not through, with these documents.
fn moved_channel(docs: Vec<Value>) -> Fake {
    let mut later = moving(docs, vec![]);
    let mb = later.views.get_mut(MB).unwrap();
    mb["references"]["channelRoom"] = json!(["room-new"]);
    mb["parts"][0]["attributes"]["formerRooms"] = json!(["room-mb"]);
    later
}

fn new_room_params() -> Value {
    let mut p = adopt_params();
    p["room"] = json!("room-new");
    p
}

/// The kernel's state after the call that moved the channel (its orders, then forgotten): the
/// channel's room and `formerRooms` as ordered, and the filing rule's placements of the documents
/// at `arrivals` in the new room.
fn relinked(system: &mut Fake) {
    let ops = system.ops();
    let mb = system.views.get_mut(MB).unwrap();
    for o in &ops {
        if o["op"] == "update"
            && o["id"] == MB
            && let Some(f) = o["types"]["dms:Channel"].get("formerRooms")
        {
            mb["parts"][0]["attributes"]["formerRooms"] = f.clone();
        }
        if o["op"] == "link" && o["from"] == MB {
            mb["references"]["channelRoom"] = json!([o["to"]]);
        }
    }
    let room = mb["references"]["channelRoom"][0].clone();
    let former = mb["parts"][0]["attributes"]["formerRooms"].as_array().cloned().unwrap_or_default();
    for d in crate::view::listed(mb, "arrivals") {
        let Some(v) = system.views.get_mut(&d) else {
            continue;
        };
        let Some(p) = v.get_mut("placements").and_then(Value::as_array_mut) else {
            continue;
        };
        for x in p.iter_mut() {
            if x["origin"] == "rule" && former.contains(&x["room"]) {
                x["room"] = room.clone();
            }
        }
        let mut rooms: Vec<Value> = vec![];
        for x in p.iter() {
            if !rooms.contains(&x["room"]) {
                rooms.push(x["room"].clone());
            }
        }
        v["rooms"] = json!(rooms);
    }
    system.orders.borrow_mut().clear();
    system.trace.borrow_mut().clear();
    system.moved.borrow_mut().clear();
}

/// Moves the mailbox channel to `params.room` as its module would: the call that relinks it, which
/// moves no document (since 0.7.0-alpha.19), then the first call with its `next`, whose answer and
/// orders are left (`facets`: the carrier that reads every type, `system` when none is given).
fn move_and_go_on(system: &mut Fake, facets: Option<&Fake>, params: &Value) -> Value {
    let first = {
        let f = facets.unwrap_or(&*system);
        crate::adopt_channel(&mail_carrier(), &*system, f, params).unwrap()
    };
    assert_eq!(first["rehomed"], true, "{first}");
    assert_eq!(first["more"], true, "{first}");
    assert!(movements(system).is_empty(), "{:?}", system.ops());
    let next = first["next"].clone();
    relinked(system);
    let f = facets.unwrap_or(&*system);
    crate::adopt_channel(&mail_carrier(), &*system, f, &next).unwrap()
}

/// Whether an order of the call empties `formerRooms`.
fn empties(system: &Fake) -> bool {
    system.ops().iter().any(|o| {
        o["types"]["dms:Channel"]
            .as_object()
            .is_some_and(|m| m.get("formerRooms") == Some(&Value::Null))
    })
}

/// More documents than a page: the first page in the move, `formerRooms` keeps the old room, and
/// `next` (a repeat with the new room, `at` and `clean`) goes on. A pass over several calls that
/// moved something is followed by a pass from 0; only a pass that finds nothing to move empties
/// `formerRooms`.
#[test]
fn a_move_goes_on_page_by_page() {
    let own = |i: usize| placed_doc(&format!("d{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
    let done = |i: usize| placed_doc(&format!("d{i:03}"), &[("room-new", "own"), ("room-new", "rule")]);
    let docs: Vec<Value> = (0..101).map(own).collect();
    let mut system = moving(docs.clone(), vec![]);
    let p = new_room_params();
    let out = move_and_go_on(&mut system, None, &p);
    assert_eq!(out["moved"], 100);
    assert_eq!(out["more"], true);
    let mut next = p.clone();
    next["at"] = json!(100);
    next["clean"] = json!(false);
    next["left"] = json!(false);
    assert_eq!(out["next"], next);
    assert!(!empties(&system));
    assert_eq!(system.views[MB]["parts"][0]["attributes"]["formerRooms"], json!(["room-mb"]));
    // the last page of the pass moved one: another pass from 0
    let later = moved_channel(docs);
    let out = adopt_channel(&mail_carrier(), &later, &next).unwrap();
    assert_eq!(out["moved"], 1);
    // a repeat holds the channel before it reads `arrivals` too
    let trace = later.trace.borrow().clone();
    let hold = trace.iter().position(|t| *t == format!("order hold {MB}")).unwrap();
    let read = trace.iter().position(|t| *t == format!("ends {MB} arrivals")).unwrap();
    assert!(hold < read, "{trace:?}");
    let mut again = p.clone();
    again["at"] = json!(0);
    again["clean"] = json!(true);
    again["left"] = json!(false);
    assert_eq!(out["next"], again);
    assert!(!empties(&later));
    assert_eq!(
        later
            .ops()
            .into_iter()
            .filter(|o| o["op"] != "update" && o["op"] != "hold")
            .collect::<Vec<_>>(),
        vec![
            json!({ "op": "place", "id": "d100", "room": "room-new" }),
            json!({ "op": "remove", "id": "d100", "room": "room-mb" })
        ]
    );
    // the pass that finds nothing to move: two calls, the second empties formerRooms
    let through: Vec<Value> = (0..101).map(done).collect();
    let later = moved_channel(through.clone());
    let out = adopt_channel(&mail_carrier(), &later, &again).unwrap();
    assert_eq!(
        (out["moved"].clone(), out["next"]["at"].clone(), out["next"]["clean"].clone()),
        (json!(0), json!(100), json!(true))
    );
    assert!(!empties(&later));
    let later = moved_channel(through);
    let out = adopt_channel(&mail_carrier(), &later, &out["next"]).unwrap();
    assert_eq!(
        out,
        json!({ "id": MB, "room": "room-new", "adopted": false, "moved": 0, "skipped": [], "skippedCount": 0 })
    );
    assert!(empties(&later));
}

/// Documents gone between two calls shift the positions: a page beyond the end ends the pass, and
/// as the pass moved something, the next one starts at 0; `formerRooms` stays. An `at` the module
/// never handed out is refused, and one beyond the end without `clean` starts a pass, it does not
/// end the move.
#[test]
fn a_shrinking_end_or_a_far_position_never_ends_the_move_early() {
    let own = |i: usize| placed_doc(&format!("d{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
    // the first call moved a page of 100 (`clean: false`), then all but 50 documents went
    let later = moved_channel((0..50).map(own).collect());
    let mut p = new_room_params();
    p["at"] = json!(100);
    p["clean"] = json!(false);
    let out = adopt_channel(&mail_carrier(), &later, &p).unwrap();
    assert_eq!((out["moved"].clone(), out["next"]["at"].clone()), (json!(0), json!(0)));
    assert!(!empties(&later));
    // a far position without `clean`
    let later = moved_channel((0..50).map(own).collect());
    let mut p = new_room_params();
    p["at"] = json!(10_000);
    let out = adopt_channel(&mail_carrier(), &later, &p).unwrap();
    assert_eq!(out["more"], true);
    assert_eq!(out["next"]["at"], 0);
    assert!(!empties(&later));
    assert!(
        later.ops().iter().all(|o| o["op"] == "update" || o["op"] == "hold"),
        "{:?}",
        later.ops()
    );
    // since 0.7.0-alpha.19 a call may stop within a page: any position below the largest end
    for bad in [json!(-1), json!(u32::MAX), json!("100")] {
        let mut p = new_room_params();
        p["at"] = bad.clone();
        let e = adopt_channel(&mail_carrier(), &moved_channel(vec![]), &p).unwrap_err();
        assert!(e.contains("\"param\":\"at\""), "{bad}: {e}");
    }
    let mut p = new_room_params();
    p["clean"] = json!("yes");
    let e = adopt_channel(&mail_carrier(), &moved_channel(vec![]), &p).unwrap_err();
    assert!(e.contains("\"param\":\"clean\""), "{e}");
    // a walk or a checked position the module does not hand out
    for bad in [
        json!("a1"),
        json!({ "id": "a1" }),
        json!({ "id": "a1", "frames": [] }),
        json!({ "id": "", "frames": [["a1", 0, 0]] }),
        json!({ "id": "a1", "frames": [["a1", 4, 0]] }),
        json!({ "id": "a1", "frames": [["a1", 0, -1]] }),
        json!({ "id": "a1", "frames": [["a1", 0]] }),
        json!({ "id": "a1", "frames": [["a1", 0, 0]], "more": 1 }),
    ] {
        let mut p = new_room_params();
        p["walk"] = bad.clone();
        let e = adopt_channel(&mail_carrier(), &moved_channel(vec![]), &p).unwrap_err();
        assert!(e.contains("dms.bad_params") && e.contains("\"param\":\"walk\""), "{bad}: {e}");
    }
    for bad in [json!(50), json!(-100), json!(u32::MAX), json!("100")] {
        let mut p = new_room_params();
        p["checked"] = bad.clone();
        let e = adopt_channel(&mail_carrier(), &moved_channel(vec![]), &p).unwrap_err();
        assert!(e.contains("dms.bad_params") && e.contains("\"param\":\"checked\""), "{bad}: {e}");
    }
}

/// No document of a page is named in `align` any more (since 0.7.0-alpha.19 its loose objects
/// follow in the same order); `skipped` names at most 50 and `skippedCount` counts them all.
#[test]
fn a_page_names_at_most_50_skipped() {
    let mut docs = vec![];
    for i in 0..60 {
        let mut d = placed_doc(&format!("l{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
        d["references"]["looseImages"] = json!([format!("img{i}")]);
        docs.push(d);
    }
    for i in 0..55 {
        let mut d = placed_doc(&format!("p{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
        d["references"]["container"] = json!(["l000"]);
        docs.push(d);
    }
    let mut system = moving(docs, vec![]);
    let out = move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!(out["moved"], 60);
    assert_eq!(out.get("align"), None);
    // the page of 100: 60 moved, 40 parts skipped
    assert_eq!(out["skippedCount"], 40);
    assert_eq!(out["skipped"].as_array().unwrap().len(), 40);
    let mut docs = vec![];
    for i in 0..70 {
        let mut d = placed_doc(&format!("p{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
        d["references"]["container"] = json!(["x"]);
        docs.push(d);
    }
    let out = move_and_go_on(&mut moving(docs, vec![]), None, &new_room_params());
    assert_eq!(out["skippedCount"], 70);
    assert_eq!(out["skipped"].as_array().unwrap().len(), 50);
}

/// The rooms of unfinished moves are never dropped: with ten of them, another move is refused
/// before anything is written.
#[test]
fn an_eleventh_unfinished_move_is_refused() {
    let mut system = moving(vec![], vec![]);
    let ten: Vec<String> = (0..10).map(|i| format!("room-old{i}")).collect();
    system.views.get_mut(MB).unwrap()["parts"][0]["attributes"]["formerRooms"] = json!(ten);
    let e = adopt_channel(&mail_carrier(), &system, &new_room_params()).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "dms.moves_pending", "{e}");
    assert_eq!(v["status"], 409);
    assert_eq!(v["params"]["id"], MB);
    assert!(system.orders.borrow().is_empty());
    // nine: the move goes through and keeps the old room with them
    let mut system = moving(vec![], vec![]);
    system.views.get_mut(MB).unwrap()["parts"][0]["attributes"]["formerRooms"] = json!(ten[..9].to_vec());
    let out = adopt_channel(&mail_carrier(), &system, &new_room_params()).unwrap();
    assert_eq!(out["rehomed"], true);
}

/// Only the module's carriers write `formerRooms`: it decides which placements the module ends.
#[test]
fn former_rooms_are_managed() {
    let update = json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": MB,
        "op": { "op": "update", "id": MB, "types": { "dms:Channel": { "formerRooms": ["room-x"] } } } });
    let writer = Fake {
        me: "acct-person".into(),
        may: vec!["write@dms:Channel".into(), "read@dms:Channel".into()],
        ..Fake::default()
    };
    let mut system = mail_tenant();
    system
        .views
        .insert(MB.into(), channel(MB, "info@", "mailbox", "active", Some("room-mb")));
    let e = guard_channel(&writer, &system, &["acct-dms-system".to_string()], &update).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\"") && e.contains("formerRooms"), "{e}");
    let create = json!({ "phase": "before", "on": "create", "type": "dms:Channel", "id": "c-new",
        "op": { "op": "create", "ref": "c", "types": { "dms:Channel": { "name": "n", "kind": "folder", "formerRooms": ["room-x"] } } } });
    let e = guard_channel(&writer, &system, &["acct-dms-system".to_string()], &create).unwrap_err();
    assert!(e.contains("formerRooms"), "{e}");
}

/// A channel made by dms (`createChannel`) to which another module's carrier attached a type of
/// its own is never adopted: neither a repeat with its current room (which would set the ingest
/// lists) nor one with another room. A room the carrier cannot read fails the call as well; nothing
/// is written.
#[test]
fn a_channel_made_by_dms_is_not_adopted_whatever_it_carries() {
    let made = || {
        let mut system = mail_tenant();
        system.views.insert(
            "room-mb".into(),
            room_view("room-mb", json!({ "parent": ["r-dms"], "channel": [MB] })),
        );
        let mut mb = channel(MB, "Scanner", "scanner", "active", Some("room-mb"));
        mb["rooms"] = json!(["room-mb", "room-new"]);
        mb["types"].as_array_mut().unwrap().insert(0, json!({ "type": "mail:Mailbox" }));
        system.views.insert(MB.into(), mb);
        system.views.insert("room-new".into(), room_view("room-new", json!({})));
        system
    };
    for (room, lists) in [("room-mb", true), ("room-mb", false), ("room-new", true), ("room-other", false)] {
        let system = made();
        let mut p = adopt_params();
        p["room"] = json!(room);
        if !lists {
            p.as_object_mut().unwrap().remove("ingestTypes");
            p.as_object_mut().unwrap().remove("ingestRooms");
        }
        let e = adopt_channel(&mail_carrier(), &system, &p).unwrap_err();
        assert!(
            e.contains("\"dms.bad_params\"") && e.contains("\"param\":\"id\"") && e.contains("not adopted"),
            "{room}: {e}"
        );
        assert!(system.orders.borrow().is_empty(), "{room}");
    }
    // the room cannot be read: no "no" by default
    let mut system = made();
    system.fail_get = vec!["room-mb".into()];
    let e = adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap_err();
    assert!(e.contains("kernel.unavailable"), "{e}");
    assert!(system.orders.borrow().is_empty());
    // the same object with a room of its own module is adopted as before
    let mut system = made();
    system
        .views
        .insert("room-mb".into(), room_view("room-mb", json!({ "channel": [MB] })));
    let out = adopt_channel(&mail_carrier(), &system, &adopt_params()).unwrap();
    assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": false }));
}

/// The room check reads the object's rooms as the carrier of dms: a module carrier that reads no
/// rooms (its view of the object lists none) still adopts its object.
#[test]
fn adopt_channel_reads_the_rooms_as_the_carrier() {
    let blind_to_rooms = Fake {
        me: MAIL_CARRIER.into(),
        may_on: vec![(MB.into(), "write@mail:Mailbox".into())],
        ..Fake::default()
    }
    .with(
        MB,
        json!({ "id": MB, "rooms": [], "types": [{ "type": "mail:Mailbox" }], "references": {} }),
    );
    let out = adopt_channel(&blind_to_rooms, &mail_tenant(), &adopt_params()).unwrap();
    assert_eq!(out["adopted"], true);
}

/// The types the carrier `system` reads, as `module.ts` grants them to `dms:keeper`: every type of
/// dms it touches and the base types of rooms and accounts; no type of another module.
fn keeper_reads() -> Vec<String> {
    [
        "dms:Document",
        "dms:Image",
        "dms:Channel",
        "dms:ChannelFault",
        "dms:RejectedCases",
        "dms:ScanSource",
        "dms:Binder",
        "dms:RenderRecord",
        "dms:UnpackRecord",
        "dms:UpgradeFailure",
        "base:Room",
        "base:Carrier",
        "base:AgentAccount",
        "base:Registered",
        "base:Assignment",
        "tasks:Task",
    ]
    .map(String::from)
    .to_vec()
}

/// The account of the carrier `facets` in these tests.
const FACETS_ACCOUNT: &str = "acct-dms-facets";

/// The accounts the guard hooks let through, as the component impersonates them
/// (`GUARD_CARRIERS`: `system`, `rooms`, `facets`).
fn guard_accounts() -> Vec<String> {
    ["acct-dms-system", "acct-dms-rooms", FACETS_ACCOUNT].map(String::from).to_vec()
}

/// The hook `guardChannel` refuses an attach of `dms:Channel` by anyone but the module's carriers,
/// and lets the carrier `facets` through: without it among the carriers, adopting an object would
/// fail with `dms.channel_managed`.
#[test]
fn the_guard_lets_the_carrier_facets_attach_a_channel() {
    let attach = json!({ "phase": "before", "on": "create", "type": "dms:Channel", "id": MB,
        "op": { "op": "attach", "id": MB, "type": "dms:Channel", "values": { "name": "n", "kind": "mailbox", "state": "active" } } });
    let facets = Fake {
        me: FACETS_ACCOUNT.into(),
        ..mail_tenant()
    };
    assert_eq!(guard_channel(&facets, &facets, &guard_accounts(), &attach).unwrap(), json!({}));
    let without: Vec<String> = guard_accounts().into_iter().filter(|a| a != FACETS_ACCOUNT).collect();
    let e = guard_channel(&facets, &facets, &without, &attach).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\""), "{e}");
    // the same through an order, with the hook run by the test kernel
    let refused = Fake {
        me: FACETS_ACCOUNT.into(),
        guard_carriers: Some(without),
        ..mail_tenant()
    };
    let e = refused.order(&json!([attach["op"].clone()])).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\""), "{e}");
    let let_through = Fake {
        me: FACETS_ACCOUNT.into(),
        guard_carriers: Some(guard_accounts()),
        ..mail_tenant()
    };
    let_through.order(&json!([attach["op"].clone()])).unwrap();
}

/// An existing object of another module that carries no type of dms yet is invisible to the
/// carrier of dms (the kernel shows an object only to a reader of one of its types), and its own
/// module's carrier may or may not read rooms (its view lists only the rooms it may read). Both
/// ways the object is adopted at a room it lies in, and refused at a room it does not lie in,
/// without anything written. Since the kernel lets only a reader of an object change its types
/// (0.13.0-alpha.2), the carrier `facets`, which reads every type, attaches `dms:Channel`; the
/// carrier `system` then reads the channel and links its room.
#[test]
fn adopt_channel_finds_the_room_of_an_object_only_its_module_reads() {
    // the carrier `facets`, with the module's guard hook running for its attach as in the kernel
    let facets = || Fake {
        me: FACETS_ACCOUNT.into(),
        reads: Some(vec!["*".to_string()]),
        read_first: true,
        guard_carriers: Some(guard_accounts()),
        ..mail_tenant()
    };
    for reads_rooms in [false, true] {
        let system = Fake {
            reads: Some(keeper_reads()),
            read_first: true,
            ..mail_tenant()
        };
        let attacher = facets();
        // as the kernel shows it: the carrier of dms cannot see the mailbox at all
        assert!(system.get(MB).unwrap_err().contains("object.not_found"));
        // reading rooms is decided per room: the right on `base:Room` there, or an assignment
        let caller = Fake {
            reads: Some(vec!["mail:Mailbox".to_string()]),
            room_reads: if reads_rooms { vec!["room-mb".into()] } else { vec![] },
            ..mail_carrier()
        };
        assert_eq!(
            caller.get(MB).unwrap()["rooms"],
            if reads_rooms { json!(["room-mb"]) } else { json!([]) }
        );
        let out = atomically(&[&caller, &system, &attacher], || {
            crate::adopt_channel(&caller, &system, &attacher, &adopt_params())
        })
        .unwrap_or_else(|e| panic!("reads rooms {reads_rooms}: {e}"));
        assert_eq!(out, json!({ "id": MB, "room": "room-mb", "adopted": true }));
        let ops = attacher.ops();
        assert_eq!(ops.len(), 1, "{ops:?}");
        assert_eq!(ops[0]["op"], "attach");
        assert_eq!(ops[0]["type"], "dms:Channel");
        assert_eq!(
            system.ops(),
            vec![json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": MB, "to": "room-mb" })]
        );

        // the carrier `system` cannot attach the type itself: the kernel does not show it the
        // object, so the call fails with `object.not_found` and nothing is written
        let system = Fake {
            reads: Some(keeper_reads()),
            read_first: true,
            ..mail_tenant()
        };
        let e = atomically(&[&caller, &system], || {
            crate::adopt_channel(&caller, &system, &system, &adopt_params())
        })
        .unwrap_err();
        assert!(e.contains("object.not_found"), "{e}");
        assert!(system.ops().is_empty(), "{:?}", system.ops());

        // a room the mailbox does not lie in: refused, and the attach goes with the call
        let system = Fake {
            reads: Some(keeper_reads()),
            read_first: true,
            ..mail_tenant()
        };
        let attacher = facets();
        let mut p = adopt_params();
        p["room"] = json!("room-other");
        let e = atomically(&[&caller, &system, &attacher], || {
            crate::adopt_channel(&caller, &system, &attacher, &p)
        })
        .unwrap_err();
        assert!(
            e.contains("not a room the object lies in") && e.contains("\"param\":\"room\""),
            "{e}"
        );
        assert!(system.ops().is_empty(), "{:?}", system.ops());
        assert!(attacher.ops().is_empty(), "{:?}", attacher.ops());
    }
}

// ---------------------------------------------------------------------------------------------
// the task of a failing channel

const DMS_ROOM: &str = "r-dms";
const ADOPTED_ROOM: &str = "r-mail-box";

/// The carrier with the channel `CH` in `room` (a room dms made under `r-dms`, or one of another
/// module), its state and attributes as given.
/// With the kernel's read rule for the carrier (it reads the module's types, rooms and tasks).
fn tenant_with(channel_view: Value, room: &str) -> Fake {
    let mut f = system_with(vec![channel_view]);
    f.reads = Some(keeper_reads());
    f.rooms = json!({ "dms": DMS_ROOM });
    let parent = if room == ADOPTED_ROOM { "r-mail" } else { DMS_ROOM };
    f.views.insert(
        room.into(),
        json!({ "id": room, "types": [{ "type": "base:Room" }], "references": { "parent": [parent] } }),
    );
    f
}

fn with_task(mut v: Value, role: &str, subject: &str) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
        "attributes": { "subject": subject, "status": "open", "role": role } }));
    v
}

/// The task operations of the last order of the carrier.
fn task_ops(system: &Fake) -> Vec<Value> {
    system
        .ops()
        .into_iter()
        .filter(|o| o["type"] == "tasks:Task" || o["types"].get("tasks:Task").is_some())
        .collect()
}

/// The subject of the task of channel "Scanner 2" with the fault of [`with_fault`] at `run`.
fn subject_at(run: i64) -> String {
    format!("Channel \"Scanner 2\" failing since 2026-12-18T10:00:00Z; {run} errors in a row, last imap.auth at {NOW}")
}

/// A channel dms made gets the task of `dms:intakeResponsible` at the third error report in a row,
/// in an order of the carrier's own after the report's, with a one-line subject naming the channel
/// and since when its errors run; later reports keep the subject current; a report that the stream
/// works again takes fault and task off.
#[test]
fn the_third_error_attaches_the_task() {
    let room = "r-ch-own";
    let report_error = |system: &Fake| {
        report_channel(
            &importer(&[room]),
            system,
            &json!({ "channel": CH, "error": { "code": "imap.auth", "text": "login refused" } }),
            NOW,
        )
        .unwrap()
    };
    let v = with_fault(channel(CH, "Scanner 2", "folder", "active", Some(room)), 2);
    let mut system = tenant_with(v.clone(), room);
    system.live = true;
    let out = report_error(&system);
    assert_eq!(
        (out["state"].clone(), out["errorRun"].clone(), out["task"].clone()),
        (json!("active"), json!(3), json!("attached"))
    );
    assert_eq!(
        task_ops(&system),
        vec![crate::task::attach_ops(CH, &subject_at(3), "dms:intakeResponsible")[0].clone()]
    );
    // the report's order, bound to the version read, then the task's own, planned from a fresh read
    assert_eq!(system.orders.borrow().len(), 2);
    assert_eq!(system.orders.borrow()[0]["expectVersions"][CH], json!(4));

    // the next error: the subject follows
    let faulty = with_fault(channel(CH, "Scanner 2", "folder", "active", Some(room)), 3);
    let mut system = tenant_with(with_task(faulty.clone(), "dms:intakeResponsible", &subject_at(3)), room);
    system.live = true;
    report_error(&system);
    assert_eq!(
        task_ops(&system),
        vec![json!({ "op": "update", "id": CH, "types": { "tasks:Task": { "subject": subject_at(4) } } })]
    );
    // the stream works again: fault and task come off
    let mut system = tenant_with(with_task(faulty.clone(), "dms:intakeResponsible", &subject_at(3)), room);
    system.live = true;
    report_channel(&importer(&[room]), &system, &json!({ "channel": CH, "ok": true }), NOW).unwrap();
    assert!(
        system
            .ops()
            .contains(&json!({ "op": "detach", "id": CH, "type": "dms:ChannelFault" }))
    );
    assert_eq!(task_ops(&system), vec![json!({ "op": "detach", "id": CH, "type": "tasks:Task" })]);

    // paused or retired: the task comes off, the fault stays
    for state in ["paused", "retired"] {
        let mut system = tenant_with(with_task(faulty.clone(), "dms:intakeResponsible", &subject_at(3)), room);
        let mut caller = Fake {
            may_on: vec![(CH.into(), "write@dms:Channel".into())],
            ..Fake::default()
        }
        .with(CH, json!({ "id": CH }));
        system.share_live(&mut caller);
        set_channel_state(&caller, &system, &json!({ "channel": CH, "state": state }), NOW).unwrap();
        assert_eq!(
            task_ops(&system),
            vec![json!({ "op": "detach", "id": CH, "type": "tasks:Task" })],
            "{state}"
        );
        assert!(part_now(&system, "dms:ChannelFault").is_some(), "{state}");
    }
    // active again with its fault: the task comes back
    let paused = with_fault(channel(CH, "Scanner 2", "folder", "paused", Some(room)), 3);
    let mut system = tenant_with(paused, room);
    let mut caller = Fake {
        may_on: vec![(CH.into(), "write@dms:Channel".into())],
        ..Fake::default()
    }
    .with(CH, json!({ "id": CH }));
    system.share_live(&mut caller);
    let out = set_channel_state(&caller, &system, &json!({ "channel": CH, "state": "active" }), NOW).unwrap();
    assert_eq!(out["task"], "attached");
}

/// `resolveChannel` takes fault and task off, for a caller who may write the channel; refused items
/// stay. A channel without a fault answers `resolved: false` and writes nothing. Unknown channels
/// and channels the caller cannot read are `dms.bad_channel`, a reader without the right to write
/// gets `rights.denied`, before anything is written.
#[test]
fn resolve_channel_takes_both_off() {
    let room = "r-ch-own";
    let v = with_part(
        with_task(
            with_fault(channel(CH, "Scanner 2", "folder", "active", Some(room)), 4),
            "dms:intakeResponsible",
            &subject_at(4),
        ),
        "dms:RejectedCases",
        json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1 }),
    );
    let mut system = tenant_with(v.clone(), room);
    system.live = true;
    let out = resolve_channel(&admin_of(CH), &system, &json!({ "channel": CH }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "resolved": true, "task": "detached" }));
    assert_eq!(
        system.orders.borrow()[0],
        json!({ "ops": [{ "op": "detach", "id": CH, "type": "dms:ChannelFault" }], "expectVersions": { CH: 4 } })
    );
    assert_eq!(task_ops(&system), vec![json!({ "op": "detach", "id": CH, "type": "tasks:Task" })]);
    assert!(part_now(&system, "dms:RejectedCases").is_some());
    // again: nothing to resolve
    let out = resolve_channel(&admin_of(CH), &system, &json!({ "channel": CH }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "resolved": false }));
    // a channel `failing` under an earlier version: its fields are emptied, no fault attached
    let legacy = with_attrs(
        channel(CH, "Scanner 2", "folder", "failing", Some(room)),
        json!({ "errorRun": 3, "lastError": "imap.auth", "lastErrorAt": NOW }),
    );
    let mut system = tenant_with(with_task(legacy, "dms:intakeResponsible", "old"), room);
    system.live = true;
    let out = resolve_channel(&admin_of(CH), &system, &json!({ "channel": CH }), NOW).unwrap();
    assert_eq!(out, json!({ "channel": CH, "resolved": true, "task": "detached" }));
    assert!(!system.ops().iter().any(|o| o["op"] == "attach"), "{:?}", system.ops());
    assert_eq!(part_now(&system, "dms:Channel").unwrap()["state"], "active");
    // refusals
    let system = system_with(vec![with_fault(channel(CH, "S", "scanner", "active", Some(ROOM)), 4)]);
    let e = resolve_channel(&admin_of(CH), &system, &json!({}), NOW).unwrap_err();
    assert!(e.contains("\"param\":\"channel\""), "{e}");
    let e = resolve_channel(
        &admin_of(CH),
        &system,
        &json!({ "channel": "c4a00000-0000-4000-8000-000000000099" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"dms.bad_channel\"") && e.contains("\"status\":404"), "{e}");
    let e = resolve_channel(&Fake::default(), &system, &json!({ "channel": CH }), NOW).unwrap_err();
    assert!(e.contains("\"dms.bad_channel\""), "{e}");
    let reader = Fake::default().with(CH, json!({ "id": CH }));
    let e = resolve_channel(&reader, &system, &json!({ "channel": CH }), NOW).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(system.ops().is_empty());
}

/// No task on an adopted channel (its module runs the process and may attach its own), and a task
/// part of another module on a channel dms made is neither changed nor taken off.
#[test]
fn the_task_of_a_failing_channel_leaves_others_alone() {
    let report_error = |system: &Fake, room: &str| {
        report_channel(
            &importer(&[room]),
            system,
            &json!({ "channel": CH, "error": { "code": "imap.auth" } }),
            NOW,
        )
        .unwrap()
    };
    let v = with_fault(channel(CH, "info@", "mailbox", "active", Some(ADOPTED_ROOM)), 2);
    let system = tenant_with(v, ADOPTED_ROOM);
    assert_eq!(report_error(&system, ADOPTED_ROOM)["errorRun"], 3);
    assert!(task_ops(&system).is_empty(), "{:?}", system.ops());

    let room = "r-ch-own";
    for v in [
        with_fault(channel(CH, "Scanner", "folder", "active", Some(room)), 2),
        with_attrs(channel(CH, "Scanner", "folder", "failing", Some(room)), json!({ "errorRun": 2 })),
    ] {
        let system = tenant_with(with_task(v.clone(), "mail:owner", "theirs"), room);
        report_error(&system, room);
        assert!(task_ops(&system).is_empty(), "{:?}", system.ops());
        let system = tenant_with(with_task(v, "mail:owner", "theirs"), room);
        report_channel(&importer(&[room]), &system, &json!({ "channel": CH, "ok": true }), NOW).unwrap();
        assert!(task_ops(&system).is_empty(), "{:?}", system.ops());
    }
}

/// A task write the carrier may not make (no right on `tasks:Task`, or no module `tasks`) never
/// stops the report: the fault counts on all the same, and the answer says `denied`.
#[test]
fn a_report_is_kept_when_the_task_cannot_be_written() {
    let room = "r-ch-own";
    let v = with_fault(channel(CH, "Scanner 2", "folder", "active", Some(room)), 2);
    let mut system = tenant_with(v, room);
    system.live = true;
    system.tasks_denied = true;
    let out = atomically(&[&system], || {
        report_channel(
            &importer(&[room]),
            &system,
            &json!({ "channel": CH, "error": { "code": "imap.auth" } }),
            NOW,
        )
    })
    .unwrap();
    assert_eq!((out["errorRun"].clone(), out["task"].clone()), (json!(3), json!("denied")));
    assert_eq!(part_now(&system, "dms:ChannelFault").unwrap()["run"], 3);
    assert!(task_ops(&system).is_empty());
}

/// A task closed under an earlier version of `tasks` while the channel still has its fault is
/// opened again (a task with a role ends only by its detach); it goes when the stream works again;
/// three errors after that get a fresh task.
/// A task whose role someone rewrote (the kernel's commit hooks do not stop that yet) is not the
/// module's any more: left and counted.
#[test]
fn a_closed_task_is_opened_again_and_a_new_failure_gets_a_fresh_one() {
    let room = "r-ch-own";
    let faulty = with_fault(channel(CH, "Scanner 2", "folder", "active", Some(room)), 3);
    let report = |system: &Fake, body: Value| {
        let mut b = body;
        b["channel"] = json!(CH);
        report_channel(&importer(&[room]), system, &b, NOW).unwrap()
    };
    for closed in ["done", "cancelled"] {
        let mut v = with_task(faulty.clone(), "dms:intakeResponsible", "old");
        let task = v["parts"].as_array().unwrap().len() - 1;
        v["parts"][task]["attributes"]["status"] = json!(closed);
        let mut system = tenant_with(v, room);
        system.live = true;
        let out = report(&system, json!({ "error": { "code": "imap.auth" } }));
        assert_eq!(out["task"], "updated", "{closed}");
        let ops = task_ops(&system);
        assert_eq!(ops.len(), 1, "{closed}: {:?}", system.ops());
        assert_eq!(ops[0]["op"], "update", "{closed}");
        assert_eq!(ops[0]["types"]["tasks:Task"]["status"], "open", "{closed}");
        assert!(ops[0]["types"]["tasks:Task"].get("role").is_none(), "{closed}");
        // working again: the task goes
        let out = report(&system, json!({ "ok": true }));
        assert_eq!(out["task"], "detached");
        // failing again three times: a fresh open task
        for _ in 0..3 {
            report(&system, json!({ "error": { "code": "imap.auth" } }));
        }
        let attach: Vec<Value> = task_ops(&system).into_iter().filter(|o| o["op"] == "attach").collect();
        assert_eq!(attach.len(), 1, "{:?}", system.ops());
        assert_eq!(attach[0]["values"]["status"], "open");
    }
    let mut system = tenant_with(with_task(faulty, "dms:preparationResponsible", "rewritten"), room);
    system.live = true;
    let out = report(&system, json!({ "error": { "code": "imap.auth" } }));
    assert_eq!(out["task"], "foreign");
    report(&system, json!({ "ok": true }));
    assert!(task_ops(&system).is_empty(), "{:?}", system.ops());
}

/// `dms:ChannelFault` and `dms:RejectedCases` require `dms:Channel`: the kernel refuses to detach
/// `dms:Channel` while either is attached (`integrity.violated`, `type.precondition`), and takes it
/// once both are off in the same order. The module orders a detach of `dms:Channel` only in
/// `releaseChannel`, after both parts in the same order (see `tests::release_channel`), and never
/// one of its facet `dms:ScanSource` (it deletes a scan source whole).
#[test]
fn the_channel_type_stays_while_its_parts_are_attached() {
    let ch = with_part(
        with_fault(channel(CH, "c", "folder", "active", Some("r-c")), 3),
        "dms:RejectedCases",
        json!({ "cases": [], "open": 1 }),
    );
    let mut system = Fake::default().with(CH, ch.clone());
    system.live = true;
    let e = system
        .order(&json!([{ "op": "detach", "id": CH, "type": "dms:Channel" }]))
        .unwrap_err();
    assert!(e.contains("integrity.violated") && e.contains("type.precondition"), "{e}");
    let mut system = Fake::default().with(CH, ch);
    system.live = true;
    system
        .order(&json!([
            { "op": "detach", "id": CH, "type": "dms:ChannelFault" },
            { "op": "detach", "id": CH, "type": "dms:RejectedCases" },
            { "op": "detach", "id": CH, "type": "dms:Channel" },
        ]))
        .unwrap();

    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let releases = path.file_name().is_some_and(|n| n == "release.rs");
        let mut channel_detaches = 0;
        for line in src.lines().filter(|l| l.contains("\"detach\"")) {
            if releases && line.contains("\"type\": CHANNEL }") {
                channel_detaches += 1;
                continue;
            }
            for t in [
                "\"type\": CHANNEL }",
                "\"type\": CHANNEL,",
                "\"type\": SCAN_SOURCE",
                "dms:Channel\"",
                "dms:ScanSource\"",
            ] {
                assert!(!line.contains(t), "{}: {line}", path.display());
            }
        }
        assert_eq!(channel_detaches, usize::from(releases), "{}", path.display());
    }
}

/// Moving a channel's documents (`end_former`, used by `adoptChannel` and `upgradeStock`): a
/// document with an attached task is moved; one with another module's facet is skipped, though
/// `system`'s view does not show the facet: the types are read in full.
#[test]
fn end_former_moves_a_document_with_a_task_and_skips_a_foreign_facet() {
    let with = |extra: &str| {
        let mut v = placed_doc("d1", &[("room-old", "own"), ("room-new", "rule")]);
        v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
        if !extra.is_empty() {
            v["types"].as_array_mut().unwrap().push(json!({ "type": extra }));
        }
        v
    };
    let former = vec!["room-old".to_string()];
    let f = Fake::default().with("d1", with("tasks:Open"));
    match crate::channel::end_former(&f, "d1", Some(&with("tasks:Open")), "room-new", &former, None)
        .unwrap()
        .0
    {
        crate::channel::Former::Moved { ops, .. } => {
            assert_eq!(
                ops,
                vec![
                    json!({ "op": "place", "id": "d1", "room": "room-new" }),
                    json!({ "op": "remove", "id": "d1", "room": "room-old" })
                ]
            );
        }
        other => panic!("{other:?}"),
    }
    let mut f = Fake::default().with("d1", with("acc:InvoiceData"));
    f.reads = Some(["dms:Document", "tasks:Task", "base:Room"].map(String::from).to_vec());
    let view = crate::Host::get(&f, "d1").unwrap();
    assert!(!crate::view::type_names(&view).iter().any(|t| t == "acc:InvoiceData"));
    assert!(matches!(
        crate::channel::end_former(&f, "d1", Some(&view), "room-new", &former, None)
            .unwrap()
            .0,
        crate::channel::Former::Skipped
    ));
}

/// The check for documents of other modules' types before a channel moves fails closed: a read
/// of the carrier `facets` that fails (other than "not found") fails the call before anything
/// moves; with `arrivals` truncated in the channel's view it reads page by page and finds a
/// document beyond the first page.
#[test]
fn the_foreign_check_fails_closed_and_reads_every_page() {
    let own = |i: usize| placed_doc(&format!("d{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]);
    let system = moving(vec![own(0)], vec![]);
    let mut facets = moving(vec![own(0)], vec![]);
    facets.fail_get = vec!["d000".into()];
    let e = crate::adopt_channel(&mail_carrier(), &system, &facets, &new_room_params()).unwrap_err();
    assert!(e.contains("\"kernel.unavailable\""), "{e}");
    assert_eq!(system.ops(), vec![json!({ "op": "hold", "id": MB })]);
    // 150 documents, the channel's view lists only part of them; d120 carries a facet only the
    // carrier `facets` reads
    let docs: Vec<Value> = (0..150).map(own).collect();
    let mut system = moving(docs.clone(), vec![]);
    let mb = system.views.get_mut(MB).unwrap();
    mb["references"]["arrivals"] = json!((0..100).map(|i| format!("d{i:03}")).collect::<Vec<_>>());
    mb["referencesTruncated"] = json!(["arrivals"]);
    system
        .ends_of
        .insert((MB.into(), "arrivals".into()), (0..150).map(|i| format!("d{i:03}")).collect());
    let mut facets = moving(docs, vec![]);
    facets.reads = Some(vec!["*".to_string()]);
    facets.views.get_mut("d120").unwrap()["types"] = json!([{ "type": "dms:Document" }, { "type": "archive:Hold" }]);
    let e = crate::adopt_channel(&mail_carrier(), &system, &facets, &new_room_params()).unwrap_err();
    assert!(
        e.contains("\"dms.channel_foreign_documents\"") && e.contains("\"document\":\"d120\""),
        "{e}"
    );
    assert_eq!(system.ops(), vec![json!({ "op": "hold", "id": MB })]);
}

/// `dms.moves_pending` names the documents that still lie in a room of `formerRooms` by a
/// placement of their own: those the caller may read (`documents`, `count`), the others only as
/// `moreHidden`; documents through (no own placement there) are not named.
#[test]
fn moves_pending_names_the_documents_left() {
    let ten: Vec<String> = (0..10).map(|i| format!("room-old{i}")).collect();
    let mut system = moving(
        vec![
            placed_doc("d1", &[("room-old3", "own"), ("room-mb", "rule")]),
            placed_doc("d2", &[("room-old0", "own"), ("room-mb", "rule")]),
            placed_doc("d3", &[("room-mb", "own"), ("room-mb", "rule")]),
        ],
        vec![],
    );
    system.views.get_mut(MB).unwrap()["parts"][0]["attributes"]["formerRooms"] = json!(ten);
    let caller = mail_carrier().with("d1", placed_doc("d1", &[]));
    let e = adopt_channel(&caller, &system, &new_room_params()).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "dms.moves_pending", "{e}");
    assert_eq!(
        (
            v["params"]["documents"].clone(),
            v["params"]["count"].clone(),
            v["params"]["moreHidden"].clone()
        ),
        (json!(["d1"]), json!(1), json!(true)),
        "{e}"
    );
    assert_eq!(v["params"].get("countTruncated"), None);
    assert!(v["params"]["hint"].as_str().unwrap().contains("releaseFromChannel"), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// A follower of a channel's document with these placements (`(room, origin)`), as the carrier
/// reads it: a part of an archive (`dms:Document`), an image (`dms:Image`) or, with `loose_of`, a
/// loose object the carrier created.
fn follower(id: &str, t: &str, placements: &[(&str, &str)], refs: Value, loose_of: Option<&str>) -> Value {
    let mut rooms: Vec<&str> = vec![];
    for (r, _) in placements {
        if !rooms.contains(r) {
            rooms.push(r);
        }
    }
    let p: Vec<Value> = placements.iter().map(|(r, o)| json!({ "room": r, "origin": o })).collect();
    let mut attrs = json!({});
    if let Some(w) = loose_of {
        attrs["looseOf"] = json!(w);
    }
    json!({ "id": id, "rooms": rooms, "placements": p, "types": [{ "type": t }], "created_by": super::fake::CARRIER_ACCOUNT,
            "parts": [{ "type": t, "attributes": attrs }], "references": refs })
}

/// A part of `whole` that lies in the old room by a placement of its own and through its whole.
fn old_part(id: &str, whole: &str) -> Value {
    follower(
        id,
        "dms:Document",
        &[("room-mb", "own"), ("room-mb", "whole")],
        json!({ "container": [whole] }),
        None,
    )
}

/// An archive of the mailbox channel in the old room with a tree of followers, as `addParts` and
/// `render` leave them: parts and an image with a placement of their own in the channel's room
/// beside the one through their whole, a part without one, a part of a part, a loose image, a loose
/// part below the fourth level (at a part of the archive), and an object at the loose end that the
/// module did not create.
fn archive_tree() -> Vec<Value> {
    let own_whole = [("room-mb", "own"), ("room-mb", "whole")];
    let mut a1 = placed_doc("a1", &[("room-mb", "own"), ("room-mb", "rule")]);
    a1["references"]["parts"] = json!(["p1", "p2"]);
    a1["references"]["images"] = json!(["i1"]);
    a1["references"]["looseImages"] = json!(["l1", "x1"]);
    let mut x1 = follower("x1", "dms:Image", &[("room-mb", "own")], json!({ "of": ["a1"] }), Some("a1"));
    x1["created_by"] = json!("acct-person");
    vec![
        a1,
        follower(
            "p1",
            "dms:Document",
            &own_whole,
            json!({ "container": ["a1"], "parts": ["p11"] }),
            None,
        ),
        follower("p2", "dms:Document", &[("room-mb", "whole")], json!({ "container": ["a1"] }), None),
        follower("i1", "dms:Image", &own_whole, json!({ "document": ["a1"] }), None),
        follower("l1", "dms:Image", &[("room-mb", "own")], json!({ "of": ["a1"] }), Some("a1")),
        x1,
        follower(
            "p11",
            "dms:Document",
            &own_whole,
            json!({ "container": ["p1"], "looseParts": ["q1"] }),
            None,
        ),
        follower(
            "q1",
            "dms:Document",
            &[("room-mb", "own")],
            json!({ "containerOf": ["p11"] }),
            Some("p11"),
        ),
    ]
}

/// The place and remove operations of a call.
fn movements(system: &Fake) -> Vec<Value> {
    system
        .ops()
        .into_iter()
        .filter(|o| o["op"] == "place" || o["op"] == "remove")
        .collect()
}

fn place_new(d: &str) -> Value {
    json!({ "op": "place", "id": d, "room": "room-new" })
}

fn remove_old(d: &str) -> Value {
    json!({ "op": "remove", "id": d, "room": "room-mb" })
}

/// Moving a channel takes the followers of its documents out of the old room in the same order
/// (since 0.7.0-alpha.19): a part or image with a placement of its own there gets one in the new
/// room and loses the old one (it keeps one of its own, as before the move), at every level; a
/// loose object, at the document or at one of its parts, is placed in the new room first, then
/// removed from the old one; what lies there only through its whole and what the module did not
/// create is not touched. Read as the kernel's read rule lets the carrier read; the host tracks the
/// rooms, so a second remove or a last room would fail the order.
#[test]
fn moving_a_channel_takes_parts_images_and_loose_objects_along() {
    let tree = archive_tree();
    let mut system = moving(vec![tree[0].clone()], tree[1..].to_vec());
    system.reads = Some(keeper_reads());
    system.track_rooms = true;
    let out = move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!(
        out,
        json!({ "id": MB, "room": "room-new", "adopted": false, "moved": 1, "skipped": [], "skippedCount": 0 })
    );
    let mut want = vec![];
    // depth first, in the order of the ends: parts, images, loose images, loose parts
    for d in ["a1", "p1", "p11", "q1", "i1", "l1"] {
        want.push(place_new(d));
        want.push(remove_old(d));
    }
    assert_eq!(movements(&system), want);
    // nothing left: the call empties `formerRooms`
    assert!(empties(&system), "{:?}", system.ops());
}

/// A document whose own placement left the old room in an earlier call but whose followers still
/// lie there (a move under way): a repeat with the channel's room takes them out, counts the
/// document as moved and, the pass done, empties `formerRooms`; once through, a repeat finds
/// nothing.
#[test]
fn a_repeat_takes_followers_left_in_the_old_room() {
    let mut tree = archive_tree();
    tree[0] = {
        let mut a1 = placed_doc("a1", &[("room-new", "own"), ("room-new", "rule")]);
        a1["references"] = tree[0]["references"].clone();
        a1
    };
    let mut later = moved_channel(vec![tree[0].clone()]);
    for v in &tree[1..] {
        later.views.insert(v["id"].as_str().unwrap().into(), v.clone());
    }
    later.reads = Some(keeper_reads());
    let out = adopt_channel(&mail_carrier(), &later, &new_room_params()).unwrap();
    assert_eq!((out["moved"].clone(), out["skippedCount"].clone()), (json!(1), json!(0)), "{out}");
    let ops = movements(&later);
    assert!(!ops.iter().any(|o| o["id"] == "a1"), "{ops:?}");
    assert_eq!(ops.len(), 10, "{ops:?}");
    assert!(empties(&later));
    let mut done = moved_channel(vec![tree[0].clone()]);
    for v in &tree[1..] {
        let mut v = v.clone();
        let id = v["id"].as_str().unwrap().to_string();
        v["placements"] = json!([{ "room": "room-new", "origin": "own" }]);
        v["rooms"] = json!(["room-new"]);
        done.views.insert(id, v);
    }
    let out = adopt_channel(&mail_carrier(), &done, &new_room_params()).unwrap();
    assert_eq!(out["moved"], 0, "{out}");
    assert!(empties(&done));
}

/// A follower the module cannot move leaves the document as it is: one with a type of another
/// module (read in full as the carrier `facets`), one whose types `facets` cannot read, and one
/// nested deeper than the module follows. The document counts as left: `formerRooms` keeps the
/// old room, the answer says `left: true`, nothing of the document moves.
#[test]
fn a_follower_the_module_cannot_move_leaves_the_document() {
    let tree = archive_tree();
    let stuck = |facets: &Fake, mut system: Fake| {
        let out = move_and_go_on(&mut system, Some(facets), &new_room_params());
        assert_eq!(
            (out["moved"].clone(), out["skipped"].clone(), out["left"].clone()),
            (json!(0), json!(["a1"]), json!(true)),
            "{out}"
        );
        assert!(movements(&system).is_empty(), "{:?}", system.ops());
        assert!(!empties(&system));
        assert_eq!(system.views[MB]["parts"][0]["attributes"]["formerRooms"], json!(["room-mb"]));
    };
    // another module's facet, which the carrier `system` does not see
    let mut system = moving(vec![tree[0].clone()], tree[1..].to_vec());
    system.reads = Some(keeper_reads());
    let mut facets = moving(vec![tree[0].clone()], tree[1..].to_vec());
    facets.views.get_mut("p11").unwrap()["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "archive:Hold" }));
    stuck(&facets, system);
    // `facets` cannot read a follower: it is not moved blindly
    let system = moving(vec![tree[0].clone()], tree[1..].to_vec());
    let mut facets = moving(vec![tree[0].clone()], tree[1..].to_vec());
    facets.views.remove("p11");
    stuck(&facets, system);
    // the carrier `system` does not read a listed follower that is there: not passed over
    let mut system = moving(vec![tree[0].clone()], tree[1..].to_vec());
    system.views.remove("p11");
    let facets = moving(vec![tree[0].clone()], tree[1..].to_vec());
    stuck(&facets, system);
    // a chain of parts deeper than the walk follows
    let n = crate::parts::MAX_DEPTH + 2;
    let mut a1 = placed_doc("a1", &[("room-mb", "own"), ("room-mb", "rule")]);
    a1["references"]["parts"] = json!(["c0"]);
    let mut chain = vec![];
    for k in 0..n {
        let mut c = follower(&format!("c{k}"), "dms:Document", &[("room-mb", "whole")], json!({}), None);
        if k + 1 < n {
            c["references"]["parts"] = json!([format!("c{}", k + 1)]);
        }
        chain.push(c);
    }
    let system = moving(vec![a1.clone()], chain.clone());
    stuck(&moving(vec![a1], chain), system);
}

/// More followers than one call's budget (here behind an end the view lists only in part, read
/// page by page): each call moves what fits and answers `next` with `walk`, where the walk stood;
/// the next call goes on from there without reading the followers done again. Once through, a
/// pass from 0 finds nothing and empties `formerRooms`: size alone never leaves a document.
#[test]
fn large_followers_go_on_across_calls() {
    let n = 600;
    let parts: Vec<String> = (0..n).map(|i| format!("p{i:03}")).collect();
    let mut a1 = placed_doc("a1", &[("room-mb", "own"), ("room-mb", "rule")]);
    a1["references"]["parts"] = json!(parts);
    let mut extra: Vec<Value> = parts.iter().map(|p| old_part(p, "a1")).collect();
    // a second document with a follower, after the first
    let mut a2 = placed_doc("a2", &[("room-mb", "own"), ("room-mb", "rule")]);
    a2["references"]["images"] = json!(["i2"]);
    extra.push(follower(
        "i2",
        "dms:Image",
        &[("room-mb", "own"), ("room-mb", "whole")],
        json!({ "document": ["a2"] }),
        None,
    ));
    let mut system = moving(vec![a1, a2], extra);
    let mut params = new_room_params();
    let mut removed: Vec<String> = vec![];
    let mut calls = 0;
    loop {
        calls += 1;
        assert!(calls < 16, "the move does not converge");
        let out = crate::adopt_channel(&mail_carrier(), &system, &system, &params).unwrap();
        let ops = movements(&system);
        assert!(system.ops().len() <= crate::follow::FOLLOW_MOVES + 10, "{}", system.ops().len());
        // the kernel's state after the order: what was removed lies in the new room now
        for o in &ops {
            if o["op"] == "remove" {
                let id = o["id"].as_str().unwrap().to_string();
                removed.push(id.clone());
                let v = system.views.get_mut(&id).unwrap();
                v["rooms"] = json!(["room-new"]);
                v["placements"] = json!([{ "room": "room-new", "origin": "own" }, { "room": "room-new", "origin": "whole" }]);
            }
        }
        if calls == 1 {
            // the call that moves the channel only relinks it
            assert!(ops.is_empty(), "{ops:?}");
            assert_eq!(out["rehomed"], true, "{out}");
            relinked(&mut system);
            params = out["next"].clone();
            continue;
        }
        if calls == 2 {
            assert_eq!(out["next"]["walk"]["id"], "a1", "{out}");
            assert_eq!(out["next"]["at"], 0);
        }
        system.orders.borrow_mut().clear();
        system.trace.borrow_mut().clear();
        if out.get("more").is_none() {
            assert_eq!(out.get("left"), None, "{out}");
            break;
        }
        params = out["next"].clone();
    }
    // every follower and both documents exactly once
    let mut want: Vec<String> = parts.clone();
    want.extend(["a1", "a2", "i2"].map(String::from));
    want.sort();
    removed.sort();
    assert_eq!(removed, want);
}

/// The budget of a call is also one of time (where the host has a clock), looked at before each
/// document and each follower: a slow call stops early and goes on from `next`.
#[test]
fn a_call_stops_when_its_time_is_up() {
    let mut docs = vec![];
    let mut extra = vec![];
    for d in 0..3 {
        let id = format!("a{d}");
        let mut v = placed_doc(&id, &[("room-mb", "own"), ("room-mb", "rule")]);
        let ps: Vec<String> = (0..5).map(|i| format!("{id}-p{i}")).collect();
        v["references"]["parts"] = json!(ps);
        for p in &ps {
            extra.push(old_part(p, &id));
        }
        docs.push(v);
    }
    let mut system = moving(docs, extra);
    system.clock.set(Some(0));
    system.tick_ms = 1000;
    let out = move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!(out["more"], true, "{out}");
    let removes = movements(&system).iter().filter(|o| o["op"] == "remove").count();
    assert!(removes < 3 + 15, "{removes}");
    assert!(removes >= 2, "a document and a follower at least: {removes}");
}

/// Several rooms of earlier moves, the movement cap of a call, a loose object that lies in the new
/// room already, a follower reachable twice, a part at `arrivals` that its whole takes along, and
/// a former room the document keeps by another placement.
#[test]
fn followers_in_several_rooms_and_the_movement_cap() {
    // two former rooms: a part with an own placement in each loses both, after one in the new room
    let two = || {
        let mut later = moved_channel(vec![]);
        later.views.get_mut(MB).unwrap()["parts"][0]["attributes"]["formerRooms"] = json!(["room-mb", "room-old"]);
        later
    };
    let n = 200;
    let parts: Vec<String> = (0..n).map(|i| format!("p{i:03}")).collect();
    let mut a1 = placed_doc("a1", &[("room-new", "own"), ("room-new", "rule")]);
    a1["references"]["parts"] = json!(parts);
    let mut later = two();
    later.views.get_mut(MB).unwrap()["references"]["arrivals"] = json!(["a1"]);
    later.views.insert("a1".into(), a1);
    for p in &parts {
        later.views.insert(
            p.clone(),
            follower(
                p,
                "dms:Document",
                &[("room-mb", "own"), ("room-old", "own"), ("room-new", "whole")],
                json!({ "container": ["a1"] }),
                None,
            ),
        );
    }
    let out = adopt_channel(&mail_carrier(), &later, &new_room_params()).unwrap();
    let ops = movements(&later);
    // three movements per part: the cap of movements stops the walk before the reads
    assert!(
        ops.len() <= crate::follow::FOLLOW_MOVES + 3 && ops.len() >= crate::follow::FOLLOW_MOVES,
        "{}",
        ops.len()
    );
    assert_eq!(ops.len() % 3, 0);
    assert_eq!(
        ops[..3].to_vec(),
        vec![
            place_new("p000"),
            json!({ "op": "remove", "id": "p000", "room": "room-mb" }),
            json!({ "op": "remove", "id": "p000", "room": "room-old" })
        ]
    );
    assert_eq!(out["next"]["walk"]["id"], "a1", "{out}");
    // a loose object in the new room already, an image reachable twice, a part at `arrivals`
    // taken along by its whole; the host tracks rooms: a second remove would fail the order
    let mut a1 = placed_doc("a1", &[("room-mb", "own"), ("room-mb", "rule")]);
    a1["references"]["looseImages"] = json!(["l1"]);
    a1["references"]["parts"] = json!(["s1", "p1"]);
    let mut p1 = old_part("p1", "a1");
    p1["references"]["images"] = json!(["i1"]);
    let mut s1 = placed_doc("s1", &[("room-mb", "own"), ("room-mb", "whole")]);
    s1["references"]["container"] = json!(["a1"]);
    s1["references"]["images"] = json!(["i1"]);
    let extra = vec![
        follower(
            "l1",
            "dms:Image",
            &[("room-mb", "own"), ("room-new", "own")],
            json!({ "of": ["a1"] }),
            Some("a1"),
        ),
        p1,
        follower(
            "i1",
            "dms:Image",
            &[("room-mb", "own"), ("room-mb", "whole")],
            json!({ "document": ["p1"] }),
            None,
        ),
    ];
    let mut system = moving(vec![s1, a1], extra);
    system.track_rooms = true;
    let out = move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!((out["skippedCount"].clone(), out.get("left")), (json!(0), None), "{out}");
    let ops = movements(&system);
    assert_eq!(ops.iter().filter(|o| o["id"] == "i1").count(), 2, "{ops:?}");
    assert_eq!(ops.iter().filter(|o| o["id"] == "l1").collect::<Vec<_>>(), vec![&remove_old("l1")]);
    assert_eq!(ops.iter().filter(|o| *o == &remove_old("s1")).count(), 1, "{ops:?}");
    // a former room the document keeps by another placement stays a room of its followers: one
    // through its whole, or, once the channel lies in the new room, a rule placement there (the
    // filing rule places in the new room, so it is another module's rule); while the move is
    // planned, a rule placement in the old room is the filing rule's, which moves
    let extra = || {
        vec![
            follower("l1", "dms:Image", &[("room-mb", "own")], json!({ "of": ["a1"] }), Some("a1")),
            old_part("p1", "a1"),
        ]
    };
    let with = |placements: &[(&str, &str)]| {
        let mut a1 = placed_doc("a1", placements);
        a1["references"]["looseImages"] = json!(["l1"]);
        a1["references"]["parts"] = json!(["p1"]);
        a1
    };
    let kept = vec![place_new("a1"), remove_old("a1"), place_new("l1")];
    let mut system = moving(
        vec![with(&[("room-mb", "own"), ("room-mb", "rule"), ("room-mb", "whole")])],
        extra(),
    );
    move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!(movements(&system), kept);
    let mut later = moved_channel(vec![with(&[("room-mb", "own"), ("room-new", "rule"), ("room-mb", "rule")])]);
    for v in extra() {
        later.views.insert(v["id"].as_str().unwrap().into(), v);
    }
    adopt_channel(&mail_carrier(), &later, &new_room_params()).unwrap();
    assert_eq!(movements(&later), kept);
    let mut system = moving(vec![with(&[("room-mb", "own"), ("room-mb", "rule")])], extra());
    move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!(
        movements(&system),
        vec![
            place_new("a1"),
            remove_old("a1"),
            place_new("p1"),
            remove_old("p1"),
            place_new("l1"),
            remove_old("l1")
        ]
    );
}

/// A walk resumed from `next.walk` goes on where it stood, also several levels down; a walk whose
/// frames no longer lead from the document (another object at a position, a position beyond its
/// end, another document) starts again from the document. Positions only say where to go on.
#[test]
fn a_resumed_walk_is_checked_against_the_document() {
    let mut tree = archive_tree();
    tree[0] = {
        let mut a1 = placed_doc("a1", &[("room-new", "own"), ("room-new", "rule")]);
        a1["references"] = tree[0]["references"].clone();
        a1
    };
    let call = |walk: Value| {
        let mut later = moved_channel(vec![tree[0].clone()]);
        for v in &tree[1..] {
            later.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        }
        later.reads = Some(keeper_reads());
        let mut p = new_room_params();
        p["at"] = json!(0);
        p["clean"] = json!(false);
        p["left"] = json!(false);
        p["walk"] = walk;
        adopt_channel(&mail_carrier(), &later, &p).unwrap();
        let mut ids: Vec<String> = vec![];
        for o in movements(&later) {
            let id = o["id"].as_str().unwrap().to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    };
    let all = ["p1", "p11", "q1", "i1", "l1"].map(String::from).to_vec();
    // from the start
    assert_eq!(call(Value::Null), all);
    // two levels down: after p1 (done), at the parts of p1 from the first; p1 is not read again
    assert_eq!(
        call(json!({ "id": "a1", "frames": [["a1", 0, 1], ["p1", 0, 0]] })),
        all[1..].to_vec()
    );
    // three levels down: at the loose parts of p11, from the first
    assert_eq!(
        call(json!({ "id": "a1", "frames": [["a1", 0, 1], ["p1", 0, 1], ["p11", 3, 0]] })),
        ["q1", "i1", "l1"].map(String::from).to_vec()
    );
    // one level: at the images, after the first
    assert_eq!(
        call(json!({ "id": "a1", "frames": [["a1", 1, 1]] })),
        ["l1"].map(String::from).to_vec()
    );
    // frames that do not lead from the document: the walk starts again
    for walk in [
        // p2 is not the object before position 0's next
        json!({ "id": "a1", "frames": [["a1", 0, 1], ["p2", 0, 0]] }),
        // a position 0 above a deeper frame
        json!({ "id": "a1", "frames": [["a1", 0, 0], ["p1", 0, 0]] }),
        // a top position beyond its end (a1 has two parts)
        json!({ "id": "a1", "frames": [["a1", 0, 99]] }),
        json!({ "id": "a1", "frames": [["a1", 1, 2]] }),
        // q1 is no loose object of p1
        json!({ "id": "a1", "frames": [["a1", 0, 1], ["p1", 3, 1], ["q1", 0, 0]] }),
        // another document's walk
        json!({ "id": "a1", "frames": [["a9", 0, 1]] }),
    ] {
        assert_eq!(call(walk.clone()), all, "{walk}");
    }
    // a walk named for another document than the one at `at` is not taken up
    assert_eq!(call(json!({ "id": "a9", "frames": [["a9", 0, 1]] })), all);
}

/// When the check for documents of other modules does not get through within a call (more
/// documents at `arrivals` than its budget reads), nothing moves yet: the answer has `more` and
/// `next` with `checked`, and the next call goes on checking from there and then moves the channel.
#[test]
fn a_long_check_for_foreign_documents_goes_on_in_the_next_call() {
    let docs: Vec<Value> = (0..700)
        .map(|i| placed_doc(&format!("d{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]))
        .collect();
    let system = moving(docs.clone(), vec![]);
    let out = adopt_channel(&mail_carrier(), &system, &new_room_params()).unwrap();
    let mut next = new_room_params();
    next["checked"] = json!(500);
    assert_eq!(
        out,
        json!({ "id": MB, "room": "room-new", "adopted": false, "rehomed": false, "more": true, "next": next })
    );
    assert!(system.ops().iter().all(|o| o["op"] == "hold"), "{:?}", system.ops());
    let system = moving(docs.clone(), vec![]);
    let out = adopt_channel(&mail_carrier(), &system, &next).unwrap();
    assert_eq!(out["rehomed"], true, "{out}");
    assert_eq!(out["next"].get("checked"), None, "{out}");
    assert!(system.ops().iter().any(|o| o["op"] == "link"), "{:?}", system.ops());
    // a document of another module after the position checked still refuses the move
    let mut docs = docs;
    docs[650]["types"].as_array_mut().unwrap().push(json!({ "type": "mail:Message" }));
    let system = moving(docs, vec![]);
    let e = adopt_channel(&mail_carrier(), &system, &next).unwrap_err();
    assert!(e.contains("dms.channel_foreign_documents") && e.contains("d650"), "{e}");
}

/// The call that moves the channel only relinks it (since 0.7.0-alpha.19): it orders no movement
/// of a document or a follower, writes the old room into `formerRooms` and answers `next` from 0;
/// the calls with `next` take the documents and their followers along. A check for documents of
/// other modules that got through only by spending the call's time leaves the relink to the next
/// call too.
#[test]
fn the_call_that_moves_a_channel_only_relinks_it() {
    let tree = archive_tree();
    let system = moving(vec![tree[0].clone()], tree[1..].to_vec());
    let out = adopt_channel(&mail_carrier(), &system, &new_room_params()).unwrap();
    assert_eq!((out["rehomed"].clone(), out["more"].clone()), (json!(true), json!(true)), "{out}");
    let kinds: Vec<Value> = system.ops().iter().map(|o| o["op"].clone()).collect();
    assert_eq!(kinds, vec![json!("hold"), json!("update"), json!("unlink"), json!("link")]);
    assert_eq!(system.ops()[1]["types"]["dms:Channel"]["formerRooms"], json!(["room-mb"]));
    assert_eq!(
        (out["next"]["at"].clone(), out["next"]["clean"].clone(), out["next"]["left"].clone()),
        (json!(0), json!(false), json!(false))
    );
    // the next call moves the document and its followers, and the move ends
    let mut system = moving(vec![tree[0].clone()], tree[1..].to_vec());
    let out = move_and_go_on(&mut system, None, &new_room_params());
    assert_eq!(out["moved"], 1, "{out}");
    let moved: Vec<Value> = movements(&system).iter().map(|o| o["id"].clone()).collect();
    for d in ["a1", "p1", "p11", "q1", "i1", "l1"] {
        assert!(moved.contains(&json!(d)), "{d}: {moved:?}");
    }
    assert!(empties(&system));
    // a check that spent the call's time: no relink yet, `checked` at the last page
    let docs: Vec<Value> = (0..150)
        .map(|i| placed_doc(&format!("d{i:03}"), &[("room-mb", "own"), ("room-mb", "rule")]))
        .collect();
    let mut system = moving(docs.clone(), vec![]);
    system.clock.set(Some(0));
    system.tick_ms = 2000;
    let out = adopt_channel(&mail_carrier(), &system, &new_room_params()).unwrap();
    assert_eq!(
        (out["rehomed"].clone(), out["next"]["checked"].clone()),
        (json!(false), json!(100)),
        "{out}"
    );
    assert!(system.ops().iter().all(|o| o["op"] == "hold"), "{:?}", system.ops());
    let mut system = moving(docs, vec![]);
    system.clock.set(Some(0));
    system.tick_ms = 2000;
    let next = out["next"].clone();
    let out = adopt_channel(&mail_carrier(), &system, &next).unwrap();
    assert_eq!(out["rehomed"], true, "{out}");
    assert!(movements(&system).is_empty());
}

// ---------------------------------------------------------------------------------------------
// guardChannel on the delete of a channel deleted with a whole (`deletedWith`)

/// The carrier `system` for the cascade tests: the module room, the room of a channel the module
/// made (`ROOM`, directly under it) and an adopted channel's room elsewhere (`room-mail`).
fn cascade_system(channels: Vec<Value>) -> Fake {
    let mut views = channels;
    views.push(json!({ "id": ROOM, "types": [{ "type": "base:Room" }], "references": { "parent": ["room-dms"] } }));
    views.push(json!({ "id": "room-mail", "types": [{ "type": "base:Room" }], "references": { "parent": ["room-mailboxes"] } }));
    let mut f = system_with(views);
    f.rooms = json!({ "dms": "room-dms" });
    f
}

fn deleter(me: &str, may: &[&str]) -> Fake {
    Fake {
        me: me.into(),
        may: may.iter().map(|a| a.to_string()).collect(),
        ..Fake::default()
    }
}

fn cascade_carriers() -> Vec<String> {
    vec!["acct-dms-system".to_string(), "acct-dms-rooms".to_string()]
}

fn deleted_with_whole() -> Value {
    json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "deletedWith": "w-folder",
            "op": { "op": "delete", "id": "w-folder" } })
}

/// A channel the module made, deleted with a whole (the kernel runs its delete hooks with
/// `deletedWith` and checks the rights on the whole only): refused for every caller but the
/// module's carriers, also for one who may delete it (it goes through `deleteChannel`, which
/// deletes its room with it). An adopted channel goes only with the kernel's right to delete it as
/// a whole object (`may(id, "delete")`), never with a right on one type of it; a hook without the
/// part's id refuses. Deleted by name, a stranger is left to the kernel at an adopted channel.
#[test]
fn a_channel_deleted_with_a_whole_is_refused() {
    let p = deleted_with_whole();
    let made = cascade_system(vec![channel(CH, "C", "folder", "active", Some(ROOM))]);
    let clerk = deleter("acct-clerk", &["delete@dms:Document"]);
    let admin = deleter("acct-root-admin", &["write@dms:Channel", "delete"]);
    for caller in [&clerk, &admin, &deleter("acct-stranger", &[])] {
        let e = guard_channel(caller, &made, &cascade_carriers(), &p).unwrap_err();
        assert!(
            e.contains("\"dms.channel_managed\"") && e.contains("deleteChannel"),
            "{}: {e}",
            caller.me
        );
    }
    assert!(guard_channel(&deleter("acct-dms-system", &[]), &made, &cascade_carriers(), &p).is_ok());
    // the room decides, not the readers: a room of the kind `dms:channel` counts as the module's,
    // wherever it lies; readers listed at a channel in another room do not
    let mut seated = channel(CH, "C", "folder", "active", Some("room-kind"));
    seated["references"]["channelReaders"] = json!(["g1"]);
    let mut system = cascade_system(vec![seated.clone()]);
    system.views.insert(
        "room-kind".into(),
        json!({ "id": "room-kind", "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": { "kind": "dms:channel" } }],
                "references": { "parent": ["room-elsewhere"] } }),
    );
    let e = guard_channel(&admin, &system, &cascade_carriers(), &p).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\""), "{e}");
    seated["references"]["channelRoom"] = json!(["room-mail"]);
    assert!(guard_channel(&admin, &cascade_system(vec![seated]), &cascade_carriers(), &p).is_ok());
    // adopted: only with the right to delete the channel as a whole object
    let adopted = cascade_system(vec![channel(CH, "C", "mailbox", "active", Some("room-mail"))]);
    let e = guard_channel(&clerk, &adopted, &cascade_carriers(), &p).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(guard_channel(&admin, &adopted, &cascade_carriers(), &p).is_ok());
    let facet = deleter("acct-mail", &["delete@mail:Mailbox", "delete@dms:Channel"]);
    assert!(guard_channel(&facet, &adopted, &cascade_carriers(), &p).is_err());
    let owner = deleter("acct-mail", &["delete@mail:Mailbox", "delete"]);
    assert!(crate::channel::guard_delete_with_whole(&owner, &adopted, &cascade_carriers(), &p).is_ok());
    // without the part's id: refused, the operation's id (the whole) does not stand in
    let mut no_id = p.clone();
    no_id.as_object_mut().unwrap().remove("id");
    assert!(guard_channel(&admin, &adopted, &cascade_carriers(), &no_id).is_err());
    // deleted by name (no `deletedWith`, or an empty one): unchanged
    let mut named = p.clone();
    named.as_object_mut().unwrap().remove("deletedWith");
    named["op"]["id"] = json!(CH);
    assert!(guard_channel(&clerk, &adopted, &cascade_carriers(), &named).is_ok());
    named["deletedWith"] = json!("");
    assert!(guard_channel(&clerk, &adopted, &cascade_carriers(), &named).is_ok());
    // a channel admin who reads the channel the module made is refused by name as before
    let reading = deleter("acct-root-admin", &["write@dms:Channel", "delete"]).with(CH, channel(CH, "C", "folder", "active", Some(ROOM)));
    let e = guard_channel(&reading, &made, &cascade_carriers(), &named).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\""), "{e}");
}

/// A hidden channel deleted with a whole: no carrier reads it (`object.not_found`), and the hook
/// runs all the same; it refuses, also for a caller who may delete it. Another failed read is
/// returned as it is. Deleted by name, a channel the carrier does not find is the kernel's.
#[test]
fn a_hidden_channel_deleted_with_a_whole_is_refused() {
    let p = deleted_with_whole();
    let admin = deleter("acct-root-admin", &["write@dms:Channel", "delete"]);
    let hidden = cascade_system(vec![]);
    let e = guard_channel(&admin, &hidden, &cascade_carriers(), &p).unwrap_err();
    assert_eq!(serde_json::from_str::<Value>(&e).unwrap()["error_id"], "rights.denied", "{e}");
    let mut failing = cascade_system(vec![channel(CH, "C", "mailbox", "active", Some("room-mail"))]);
    failing.fail_get = vec![CH.into()];
    let e = guard_channel(&admin, &failing, &cascade_carriers(), &p).unwrap_err();
    assert_eq!(serde_json::from_str::<Value>(&e).unwrap()["error_id"], "kernel.unavailable", "{e}");
    // by name
    let direct = json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "op": { "op": "delete", "id": CH } });
    assert!(guard_channel(&admin, &hidden, &cascade_carriers(), &direct).is_ok());
    let e = guard_channel(&admin, &failing, &cascade_carriers(), &direct).unwrap_err();
    assert!(e.contains("kernel.unavailable"), "{e}");
}
