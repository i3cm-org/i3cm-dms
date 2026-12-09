use serde_json::json;

use super::fake::Fake;
use crate::create_scan_source;

#[test]
fn source_in_the_callers_identity_and_room_as_the_carrier() {
    let caller = Fake::default().creating(json!({ "s": "src-1" }));
    let mut rooms = Fake::default().creating(json!({ "r": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let p = json!({ "name": "Scanner Office", "parent": "room-dms", "location": "/srv/scans/office", "readers": ["g1", "g1", "a2"] });
    let out = create_scan_source(&caller, &rooms, &p).unwrap();
    assert_eq!(out, json!({ "id": "src-1", "room": "room-1" }));
    assert_eq!(
        caller.ops(),
        vec![
            json!({ "op": "create", "ref": "s", "room": "room-dms", "types": { "dms:ScanSource": { "name": "Scanner Office", "location": "/srv/scans/office" } } }),
            json!({ "op": "link", "reference": "dms:ScanSource.readers", "from": "s", "to": "g1" }),
            json!({ "op": "link", "reference": "dms:ScanSource.readers", "from": "s", "to": "a2" }),
        ]
    );
    assert_eq!(
        rooms.ops(),
        vec![
            json!({ "op": "create", "ref": "r", "room": "room-dms", "types": { "base:Room": { "name": "Scanner Office" } } }),
            json!({ "op": "link", "reference": "base:Room.parent", "from": "r", "to": "room-dms" }),
            json!({ "op": "move", "id": "src-1", "room": "r" }),
            json!({ "op": "link", "reference": "dms:ScanSource.room", "from": "src-1", "to": "r" }),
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
        let e = create_scan_source(&caller, &rooms, &p).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{e}");
    }
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
    let caller = Fake::default().creating(json!({ "s": "x" }));
    let mut rooms = Fake::default().creating(json!({ "r": "y" }));
    rooms.rooms = json!({ "dms": "r" });
    assert!(
        create_scan_source(
            &caller,
            &rooms,
            &json!({ "name": "S", "parent": "r", "location": "https://nas.example/scans" })
        )
        .is_ok()
    );
}

#[test]
fn the_parent_defaults_to_the_module_room() {
    let caller = Fake::default().creating(json!({ "s": "src-1" }));
    let mut rooms = Fake::default().creating(json!({ "r": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    create_scan_source(&caller, &rooms, &json!({ "name": "S" })).unwrap();
    assert_eq!(caller.ops()[0]["room"], "room-dms");
    assert_eq!(
        rooms.ops()[1],
        json!({ "op": "link", "reference": "base:Room.parent", "from": "r", "to": "room-dms" })
    );
}

/// The room of a scan source lies directly under the module room; any other `parent` is
/// refused before anything is written.
#[test]
fn a_parent_other_than_the_module_room_is_refused() {
    let caller = Fake::default().creating(json!({ "s": "src-1" }));
    let mut rooms = Fake::default().creating(json!({ "r": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let e = create_scan_source(&caller, &rooms, &json!({ "name": "S", "parent": "room-project" })).unwrap_err();
    assert!(
        e.contains("\"dms.bad_parent\"") && e.contains("\"status\":422") && e.contains("hint"),
        "{e}"
    );
    assert!(caller.ops().is_empty() && rooms.ops().is_empty());
    assert_eq!(crate::status_of("dms.bad_parent"), 422);
}

/// The type rights of the module's profiles that `createScanSource` acts with, as the test host
/// checks them (rooms do not matter here: all of it lies in or under the module room).
fn source_admin() -> Vec<String> {
    [
        "read@dms:ScanSource",
        "write@dms:ScanSource",
        "create@dms:ScanSource",
        "delete@dms:ScanSource",
        "read@base:Carrier",
    ]
    .map(String::from)
    .to_vec()
}
fn room_maker() -> Vec<String> {
    ["create@base:Room", "read@base:Room"].map(String::from).to_vec()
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
    .creating(json!({ "s": "src-1" }));
    let mut rooms = Fake {
        rights: Some(room_maker()),
        ..Fake::default()
    }
    .creating(json!({ "r": "room-1" }));
    rooms.rooms = json!({ "dms": "room-dms" });
    let out = super::fake::atomically(&[&caller, &rooms], || {
        create_scan_source(&caller, &rooms, &json!({ "name": "S", "readers": ["g1"] }))
    });
    assert_eq!(out.unwrap(), json!({ "id": "src-1", "room": "room-1" }));
}
