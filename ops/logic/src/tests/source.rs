//! A scanner is a channel of kind `scanner`, made by `createChannel` (the former operation
//! `createScanSource` is gone); the rights of the identities that make it.

use serde_json::json;

use super::fake::Fake;
use crate::{Host, create_channel};

/// A scanner: the room as the carrier `rooms`, the channel in the caller's identity (only
/// `dms:Channel`, no scan source any more), then the link to the room as `system`; no readers.
#[test]
fn a_scanner_is_a_channel_made_by_create_channel() {
    let caller = Fake::default().creating(json!({ "dms-source": "src-1" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let system = Fake::default();
    let p = json!({ "name": "Scanner Office", "kind": "scanner", "parent": "room-dms", "location": "/srv/scans/office" });
    let out = create_channel(&caller, &rooms, &system, &p).unwrap();
    assert_eq!(out, json!({ "id": "src-1", "room": "room-1" }));
    assert_eq!(
        rooms.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-source-room", "room": "room-dms", "types": { "base:Room": { "name": "Scanner Office", "kind": "dms:channel" } } }),
            json!({ "op": "link", "reference": "base:Room.parent", "from": "dms-source-room", "to": "room-dms" }),
        ]
    );
    assert_eq!(
        caller.ops(),
        vec![json!({ "op": "create", "ref": "dms-source", "room": "room-1", "types": {
                "dms:Channel": { "name": "Scanner Office", "location": "/srv/scans/office", "kind": "scanner", "state": "active" } } }),]
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": "src-1", "to": "room-1" })]
    );
    super::fake::guard_links(&system, &[super::fake::CARRIER_ACCOUNT.to_string()], &system.views, &system.ops()).unwrap();
}

/// The former parameters of `createScanSource` are not taken: readers come later, from a channel
/// admin; credentials in the location and missing names are refused before anything is written.
#[test]
fn credentials_readers_and_missing_parameters_are_refused() {
    let caller = Fake::default();
    let rooms = Fake {
        rooms: json!({ "dms": "r" }),
        ..Fake::default()
    };
    for (p, param) in [
        (
            json!({ "name": "S", "kind": "scanner", "location": "smb://scan:secret@nas/scans" }),
            "location",
        ),
        (json!({ "name": "S", "kind": "scanner", "location": "scan@nas:/scans" }), "location"),
        (json!({ "kind": "scanner" }), "name"),
        (json!({ "name": "S" }), "kind"),
        (json!({ "name": "S", "kind": "scanner", "readers": ["g1"] }), "readers"),
        (json!({ "name": "S", "kind": "scanner", "description": 5 }), "description"),
    ] {
        let e = create_channel(&caller, &rooms, &Fake::default(), &p).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{e}");
    }
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
    let caller = Fake::default().creating(json!({ "dms-source": "x" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "y" }));
    rooms.rooms = json!({ "dms": "r" });
    assert!(
        create_channel(
            &caller,
            &rooms,
            &Fake::default(),
            &json!({ "name": "S", "kind": "scanner", "location": "https://nas.example/scans" })
        )
        .is_ok()
    );
}

/// The room of a scanner lies directly under the module room; any other `parent` is refused
/// before anything is written, and without one the module room is taken.
#[test]
fn the_room_lies_directly_under_the_module_room() {
    let caller = Fake::default().creating(json!({ "dms-source": "src-1" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    create_channel(&caller, &rooms, &Fake::default(), &json!({ "name": "S", "kind": "scanner" })).unwrap();
    assert_eq!(rooms.ops()[0]["room"], "room-dms");
    assert_eq!(caller.ops()[0]["room"], "room-1");

    let caller = Fake::default().creating(json!({ "dms-source": "src-1" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let e = create_channel(
        &caller,
        &rooms,
        &Fake::default(),
        &json!({ "name": "S", "kind": "scanner", "parent": "room-project" }),
    )
    .unwrap_err();
    assert!(
        e.contains("\"dms.bad_parent\"") && e.contains("\"status\":422") && e.contains("hint"),
        "{e}"
    );
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
}

/// The type rights of `dms:channelAdmin` that `createChannel` acts with, as the test host checks
/// them (rooms do not matter here: all of it lies in or under the module room). No right on
/// `dms:ScanSource` any more.
pub fn channel_admin() -> Vec<String> {
    ["read@dms:Channel", "write@dms:Channel", "create@dms:Channel", "read@base:Carrier"]
        .map(String::from)
        .to_vec()
}
pub fn room_maker() -> Vec<String> {
    ["create@base:Room", "read@base:Room"].map(String::from).to_vec()
}
/// The rights of the module's carrier `system` the operations on channels need.
pub fn keeper() -> Vec<String> {
    [
        "read@dms:ScanSource",
        "write@dms:ScanSource",
        "read@base:Room",
        "read@dms:Channel",
        "create@dms:Channel",
        "write@dms:Channel",
        "read@base:Carrier",
        // as module.ts grants them: per part, so the registration of a carrier needs its own
        "read@base:AgentAccount",
        "read@base:Registered",
    ]
    .map(String::from)
    .to_vec()
}

/// Everything the identities order in one call is one order, each step allowed for the identity
/// that orders it: a channel admin without any right on scan sources creates a scanner, and one
/// with only the rights of 0.5 on scan sources creates none.
#[test]
fn every_step_is_allowed_for_the_identity_that_orders_it() {
    let rooms = || {
        let mut rooms = Fake {
            rights: Some(room_maker()),
            ..Fake::default()
        }
        .creating(json!({ "dms-source-room": "room-1" }));
        rooms.rooms = json!({ "dms": "room-dms" });
        rooms
    };
    let old: Vec<String> = [
        "read@dms:ScanSource",
        "write@dms:ScanSource",
        "create@dms:ScanSource",
        "read@base:Carrier",
    ]
    .map(String::from)
    .to_vec();
    for (rights, ok) in [(channel_admin(), true), (old, false)] {
        let caller = Fake {
            rights: Some(rights),
            ..Fake::default()
        }
        .creating(json!({ "dms-source": "src-1" }));
        let rooms = rooms();
        let system = Fake {
            rights: Some(keeper()),
            ..Fake::default()
        };
        let out = super::fake::atomically(&[&caller, &rooms, &system], || {
            create_channel(&caller, &rooms, &system, &json!({ "name": "S", "kind": "scanner" }))
        });
        assert_eq!(out.is_ok(), ok, "{out:?}");
        match out {
            Ok(v) => {
                assert_eq!(v, json!({ "id": "src-1", "room": "room-1" }));
                assert_eq!(rooms.ops().len() + caller.ops().len() + system.ops().len(), 4);
            }
            Err(e) => assert!(e.contains("\"art\":\"create\"") && e.contains("\"type\":\"dms:Channel\""), "{e}"),
        }
    }
}

/// The carrier that makes rooms has no right on channels: it cannot move a new channel into its
/// room or link it there, and the caller, who may not read rooms, cannot link it either.
#[test]
fn the_room_maker_and_the_caller_cannot_link_the_room() {
    let caller = Fake {
        rights: Some(channel_admin()),
        ..Fake::default()
    }
    .creating(json!({ "s": "src-1" }));
    let rooms = Fake {
        rights: Some(room_maker()),
        ..Fake::default()
    }
    .creating(json!({ "r": "room-1" }));
    let e = super::fake::atomically(&[&caller, &rooms], || {
        caller.order(&json!([{ "op": "create", "ref": "s", "room": "room-dms", "types": { "dms:Channel": { "name": "S", "kind": "scanner", "state": "active" } } }]))?;
        rooms.order(&json!([
            { "op": "create", "ref": "r", "room": "room-dms", "types": { "base:Room": { "name": "S", "kind": "dms:channel" } } },
            { "op": "link", "reference": "base:Room.parent", "from": "r", "to": "room-dms" },
            { "op": "link", "reference": "dms:Channel.channelRoom", "from": "src-1", "to": "r" },
        ]))
    })
    .unwrap_err();
    assert!(
        e.contains("\"rights.denied\"") && e.contains("\"type\":\"dms:Channel\"") && e.contains("\"op_index\":2"),
        "{e}"
    );
    let caller = Fake {
        rights: Some(channel_admin()),
        ..Fake::default()
    };
    let e = super::fake::atomically(&[&caller], || {
        caller.order(&json!([{ "op": "link", "reference": "dms:Channel.channelRoom", "from": "src-1", "to": "room-1" }]))
    })
    .unwrap_err();
    assert!(e.contains("\"art\":\"read\"") && e.contains("\"type\":\"base:Room\""), "{e}");
}
