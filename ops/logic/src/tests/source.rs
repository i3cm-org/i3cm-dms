use serde_json::json;

use super::fake::Fake;
use crate::{Host, create_scan_source};

#[test]
fn room_as_the_carrier_then_source_in_the_callers_identity_then_the_link() {
    let caller = Fake::default()
        .creating(json!({ "dms-source": "src-1" }))
        .with("g1", json!({ "id": "g1" }))
        .with("a2", json!({ "id": "a2" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let system = Fake::default();
    let p = json!({ "name": "Scanner Office", "parent": "room-dms", "location": "/srv/scans/office", "readers": ["g1", "g1", "a2"] });
    let out = create_scan_source(&caller, &rooms, &system, &p).unwrap();
    assert_eq!(out, json!({ "id": "src-1", "room": "room-1" }));
    assert_eq!(
        rooms.ops(),
        vec![
            json!({ "op": "create", "ref": "dms-source-room", "room": "room-dms", "types": { "base:Room": { "name": "Scanner Office" } } }),
            json!({ "op": "link", "reference": "base:Room.parent", "from": "dms-source-room", "to": "room-dms" }),
        ]
    );
    assert_eq!(
        caller.ops(),
        vec![json!({ "op": "create", "ref": "dms-source", "room": "room-1", "types": {
                "dms:Channel": { "name": "Scanner Office", "location": "/srv/scans/office", "kind": "scanner", "state": "active" },
                "dms:ScanSource": { "name": "Scanner Office", "location": "/srv/scans/office" } } }),]
    );
    // the channel's readers grant: linked by the carrier after the room, so that the module's
    // hook finds the room when it makes their assignments
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": "src-1", "to": "room-1" }),
            json!({ "op": "link", "reference": "dms:ScanSource.room", "from": "src-1", "to": "room-1" }),
            json!({ "op": "link", "reference": "dms:Channel.channelReaders", "from": "src-1", "to": "g1" }),
            json!({ "op": "link", "reference": "dms:Channel.channelReaders", "from": "src-1", "to": "a2" }),
        ]
    );
}

#[test]
fn credentials_in_the_location_and_missing_parameters_are_refused() {
    let caller = Fake::default();
    let rooms = Fake {
        rooms: json!({ "dms": "r" }),
        ..Fake::default()
    };
    for (p, param) in [
        (
            json!({ "name": "S", "parent": "r", "location": "smb://scan:secret@nas/scans" }),
            "location",
        ),
        (json!({ "name": "S", "parent": "r", "location": "scan@nas:/scans" }), "location"),
        (json!({ "parent": "r" }), "name"),
        (json!({ "name": "S", "parent": "r", "readers": "g1" }), "readers"),
        (json!({ "name": "S", "parent": "r", "readers": [1, "g1"] }), "readers"),
        (
            json!({ "name": "S", "parent": "r", "readers": (0..=crate::source::MAX_READERS).map(|i| format!("g{i}")).collect::<Vec<_>>() }),
            "readers",
        ),
        (json!({ "name": "S", "parent": "r", "description": 5 }), "description"),
    ] {
        let e = create_scan_source(&caller, &rooms, &Fake::default(), &p).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{e}");
    }
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
    let caller = Fake::default().creating(json!({ "dms-source": "x" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "y" }));
    rooms.rooms = json!({ "dms": "r" });
    assert!(
        create_scan_source(
            &caller,
            &rooms,
            &Fake::default(),
            &json!({ "name": "S", "parent": "r", "location": "https://nas.example/scans" })
        )
        .is_ok()
    );
}

#[test]
fn the_parent_defaults_to_the_module_room() {
    let caller = Fake::default()
        .creating(json!({ "dms-source": "src-1" }))
        .with("g1", json!({ "id": "g1" }))
        .with("a2", json!({ "id": "a2" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    create_scan_source(&caller, &rooms, &Fake::default(), &json!({ "name": "S" })).unwrap();
    assert_eq!(rooms.ops()[0]["room"], "room-dms");
    assert_eq!(caller.ops()[0]["room"], "room-1");
    assert_eq!(
        rooms.ops()[1],
        json!({ "op": "link", "reference": "base:Room.parent", "from": "dms-source-room", "to": "room-dms" })
    );
}

/// The room of a scan source lies directly under the module room; any other `parent` is
/// refused before anything is written.
#[test]
fn a_parent_other_than_the_module_room_is_refused() {
    let caller = Fake::default()
        .creating(json!({ "dms-source": "src-1" }))
        .with("g1", json!({ "id": "g1" }))
        .with("a2", json!({ "id": "a2" }));
    let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let e = create_scan_source(&caller, &rooms, &Fake::default(), &json!({ "name": "S", "parent": "room-project" })).unwrap_err();
    assert!(
        e.contains("\"dms.bad_parent\"") && e.contains("\"status\":422") && e.contains("hint"),
        "{e}"
    );
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
    assert_eq!(crate::status_of("dms.bad_parent"), 422);
}

/// The type rights of the module's profiles that `createScanSource` acts with, as the test host
/// checks them (rooms do not matter here: all of it lies in or under the module room).
pub fn source_admin() -> Vec<String> {
    [
        "read@dms:ScanSource",
        "write@dms:ScanSource",
        "create@dms:ScanSource",
        "delete@dms:ScanSource",
        "read@dms:Channel",
        "write@dms:Channel",
        "create@dms:Channel",
        "delete@dms:Channel",
        "read@base:Carrier",
    ]
    .map(String::from)
    .to_vec()
}
pub fn room_maker() -> Vec<String> {
    ["create@base:Room", "read@base:Room"].map(String::from).to_vec()
}
/// The rights of the module's carrier `system` this operation needs.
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

/// Everything the identities order in one call is one order: the kernel checks the link from a new
/// source to its room as a write of the source (`create` suffices for an object of the call), and
/// the carrier that makes rooms has no right on scan sources.
#[test]
fn every_step_is_allowed_for_the_identity_that_orders_it() {
    let caller = Fake {
        rights: Some(source_admin()),
        ..Fake::default()
    }
    .creating(json!({ "dms-source": "src-1" }))
    .with("g1", json!({ "id": "g1", "types": [{ "type": "base:Group" }] }));
    let mut rooms = Fake {
        rights: Some(room_maker()),
        ..Fake::default()
    }
    .creating(json!({ "dms-source-room": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let system = Fake {
        rights: Some(keeper()),
        ..Fake::default()
    };
    let out = super::fake::atomically(&[&caller, &rooms, &system], || {
        create_scan_source(&caller, &rooms, &system, &json!({ "name": "S", "readers": ["g1"] }))
    });
    assert_eq!(out.unwrap(), json!({ "id": "src-1", "room": "room-1" }));
    assert_eq!(rooms.ops().len() + caller.ops().len() + system.ops().len(), 6);
}

/// The former order of the steps fails at the kernel, and the test host refuses it the same way:
/// the carrier that makes rooms moved the new source into its room and linked it, and the link is
/// a write of the source.
#[test]
fn the_former_order_of_the_steps_is_refused() {
    let caller = Fake {
        rights: Some(source_admin()),
        ..Fake::default()
    }
    .creating(json!({ "s": "src-1" }));
    // the carrier's former rights: also read, place and remove on scan sources
    let mut former = room_maker();
    former.extend(["read@dms:ScanSource", "place@dms:ScanSource", "remove@dms:ScanSource"].map(String::from));
    let rooms = Fake {
        rights: Some(former),
        ..Fake::default()
    }
    .creating(json!({ "r": "room-1" }));
    let e = super::fake::atomically(&[&caller, &rooms], || {
        caller.order(&json!([{ "op": "create", "ref": "s", "room": "room-dms", "types": { "dms:ScanSource": { "name": "S" } } }]))?;
        rooms.order(&json!([
            { "op": "create", "ref": "r", "room": "room-dms", "types": { "base:Room": { "name": "S" } } },
            { "op": "link", "reference": "base:Room.parent", "from": "r", "to": "room-dms" },
            { "op": "move", "id": "src-1", "room": "r" },
            { "op": "link", "reference": "dms:ScanSource.room", "from": "src-1", "to": "r" },
        ]))
    })
    .unwrap_err();
    assert!(
        e.contains("\"rights.denied\"")
            && e.contains("\"art\":\"create\"")
            && e.contains("\"type\":\"dms:ScanSource\"")
            && e.contains("\"op_index\":3"),
        "{e}"
    );
    // the caller may not read the room, so the link cannot be the caller's either
    let caller = Fake {
        rights: Some(source_admin()),
        ..Fake::default()
    };
    let e = super::fake::atomically(&[&caller], || {
        caller.order(&json!([{ "op": "link", "reference": "dms:ScanSource.room", "from": "src-1", "to": "room-1" }]))
    })
    .unwrap_err();
    assert!(e.contains("\"art\":\"read\"") && e.contains("\"type\":\"base:Room\""), "{e}");
}
