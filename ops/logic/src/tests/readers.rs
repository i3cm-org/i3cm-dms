//! The readers of a channel as assignments (`keepReaders`, the readers phase of the lifecycle
//! hook, the steps `readers` and `rooms` of `upgradeStock`) and `deleteScanSource`.

use serde_json::{Value, json};

use super::fake::Fake;
use crate::readers::{CHANNEL_READER, SOURCE_READER, keep_readers, missing, sync_channel};
use crate::{delete_scan_source, upgrade_channels};

const CH: &str = "c4a00000-0000-4000-8000-000000000001";
const ROOM: &str = "room-ch";

fn channel(readers: &[&str], room: Option<&str>, scan: bool) -> Value {
    let mut types = vec![json!({ "type": "dms:Channel" })];
    if scan {
        types.push(json!({ "type": "dms:ScanSource" }));
    }
    let mut refs = json!({ "channelReaders": readers });
    if let Some(r) = room {
        refs["channelRoom"] = json!([r]);
    }
    json!({ "id": CH, "types": types,
            "parts": [{ "type": "dms:Channel", "attributes": { "name": "Post", "kind": "scanner", "state": "active" } }],
            "references": refs })
}

fn holder(id: &str, assignments: &[&str]) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Group" }], "references": { "assignments": assignments } })
}

fn assignment(id: &str, profile: &str, room: &str, origin: Option<&str>) -> Value {
    let mut attrs = json!({ "profile": profile });
    if let Some(o) = origin {
        attrs["origin"] = json!(o);
    }
    json!({ "id": id, "types": [{ "type": "base:Assignment" }], "rooms": [room],
            "parts": [{ "type": "base:Assignment", "attributes": attrs }], "references": {} })
}

fn grantor(views: Vec<Value>) -> Fake {
    let mut f = Fake::default();
    for v in views {
        f.views.insert(v["id"].as_str().unwrap().into(), v);
    }
    f
}

fn hook(on: &str, end: &str, other: &str) -> Value {
    json!({ "phase": "after", "on": on, "type": "dms:Channel", "id": CH, "end": end, "other": other, "reference": format!("dms:Channel.{end}") })
}

fn created(f: &Fake) -> Vec<(String, String, String)> {
    let mut out = vec![];
    for o in f.orders.borrow().iter() {
        let a = o.as_array().unwrap();
        if a[0]["op"] == "create" {
            assert_eq!(a.len(), 2, "an assignment alone, with its holder link: {o}");
            assert_eq!(a[1]["reference"], "base:Assignment.holder");
            out.push((
                a[0]["room"].as_str().unwrap().into(),
                a[0]["types"]["base:Assignment"]["profile"].as_str().unwrap().into(),
                a[1]["to"].as_str().unwrap().into(),
            ));
        }
    }
    out
}

/// A reader linked gets the profile of its channel at the channel's room: `channelReader`, or
/// `sourceReader` at a scan source; nothing while the channel has no room.
#[test]
fn a_reader_linked_gets_its_assignment_at_the_room() {
    for (scan, profile) in [(false, CHANNEL_READER), (true, SOURCE_READER)] {
        let f = grantor(vec![channel(&["g1"], Some(ROOM), scan), holder("g1", &[])]);
        let out = keep_readers(&f, &hook("link", "channelReaders", "g1")).unwrap();
        assert_eq!(out, json!({ "granted": 1, "revoked": 0 }));
        assert_eq!(created(&f), vec![(ROOM.into(), profile.into(), "g1".into())]);
    }
    let f = grantor(vec![channel(&["g1"], None, false), holder("g1", &[])]);
    assert_eq!(
        keep_readers(&f, &hook("link", "channelReaders", "g1")).unwrap(),
        json!({ "granted": 0, "revoked": 0 })
    );
    assert!(f.orders.borrow().is_empty());
}

/// An assignment that exists (also one an administrator made) is not made twice; one at another
/// room, of another profile or with the profile's own rooms does not count.
#[test]
fn an_existing_assignment_is_not_made_twice() {
    let f = grantor(vec![
        channel(&["g1"], Some(ROOM), false),
        holder("g1", &["a1"]),
        assignment("a1", CHANNEL_READER, ROOM, None),
    ]);
    keep_readers(&f, &hook("link", "channelReaders", "g1")).unwrap();
    assert!(f.orders.borrow().is_empty());
    let mut fixed = assignment("a4", CHANNEL_READER, ROOM, None);
    fixed["parts"][0]["attributes"]["profileRooms"] = json!(true);
    let f = grantor(vec![
        channel(&["g1"], Some(ROOM), false),
        holder("g1", &["a2", "a3", "a4"]),
        assignment("a2", CHANNEL_READER, "room-other", Some("module:dms")),
        assignment("a3", SOURCE_READER, ROOM, Some("module:dms")),
        fixed,
    ]);
    keep_readers(&f, &hook("link", "channelReaders", "g1")).unwrap();
    assert_eq!(created(&f).len(), 1);
}

/// A reader unlinked loses the assignment the module made; one an administrator made stays.
#[test]
fn a_reader_unlinked_loses_only_what_the_module_gave() {
    let f = grantor(vec![
        channel(&[], Some(ROOM), false),
        holder("g1", &["a1", "a2"]),
        assignment("a1", CHANNEL_READER, ROOM, Some("module:dms")),
        assignment("a2", CHANNEL_READER, ROOM, None),
    ]);
    let out = keep_readers(&f, &hook("unlink", "channelReaders", "g1")).unwrap();
    assert_eq!(out, json!({ "granted": 0, "revoked": 1 }));
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "a1" })]);
}

/// A room linked gives every reader theirs; a room unlinked ends the module's at that room.
#[test]
fn the_room_linked_or_unlinked_brings_all_readers_along() {
    let f = grantor(vec![
        channel(&["g1", "a9"], Some(ROOM), false),
        holder("g1", &[]),
        holder("a9", &[]),
    ]);
    let out = keep_readers(&f, &hook("link", "channelRoom", ROOM)).unwrap();
    assert_eq!(out["granted"], 2);
    let f = grantor(vec![
        channel(&["g1"], None, false),
        holder("g1", &["a1"]),
        assignment("a1", CHANNEL_READER, ROOM, Some("module:dms")),
    ]);
    let out = keep_readers(&f, &hook("unlink", "channelRoom", ROOM)).unwrap();
    assert_eq!(out["revoked"], 1);
}

/// A channel deleted in the order, an object that is no channel: nothing to keep.
#[test]
fn nothing_for_a_gone_channel_or_another_type() {
    let f = grantor(vec![]);
    assert_eq!(keep_readers(&f, &hook("unlink", "channelReaders", "g1")).unwrap(), json!({}));
    let mut other = channel(&["g1"], Some(ROOM), false);
    other["types"] = json!([{ "type": "mail:Mailbox" }]);
    let f = grantor(vec![other]);
    assert_eq!(keep_readers(&f, &hook("link", "channelReaders", "g1")).unwrap(), json!({}));
    assert!(f.orders.borrow().is_empty());
}

/// `missing` and `sync_channel` agree: what is missing is what is made.
#[test]
fn missing_and_sync_agree() {
    let views = vec![
        channel(&["g1", "g2"], Some(ROOM), true),
        holder("g1", &["a1"]),
        holder("g2", &[]),
        assignment("a1", SOURCE_READER, ROOM, Some("module:dms")),
    ];
    let f = grantor(views.clone());
    assert_eq!(missing(&f, CH, &views[0]).unwrap(), vec!["g2".to_string()]);
    assert_eq!(sync_channel(&f, CH, &views[0]).unwrap().granted, 1);
    assert_eq!(created(&f), vec![(ROOM.into(), SOURCE_READER.into(), "g2".into())]);
}

/// The lifecycle hook's second phase: every channel's readers, as the carrier `readers`, in
/// sections; the counts carried.
#[test]
fn the_lifecycle_hook_gives_the_readers_of_every_channel_theirs() {
    let mut system = grantor(vec![channel(&["g1"], Some(ROOM), false), holder("g1", &[])]);
    system.query_items.push(json!({ "id": CH, "types": [{ "type": "dms:Channel" }] }));
    let readers = grantor(vec![channel(&["g1"], Some(ROOM), false), holder("g1", &[])]);
    let state = json!({ "phase": "readers", "channels": { "attached": 3 } });
    let out = upgrade_channels(&system, &readers, &json!({ "on": "upgrade", "state": state })).unwrap();
    assert_eq!(out["readers"], json!({ "channels": 1, "granted": 1 }));
    assert_eq!(out["channels"]["attached"], 3);
    assert!(out.get("more").is_none());
    assert!(system.orders.borrow().is_empty(), "the carrier system grants nothing");
    assert_eq!(created(&readers).len(), 1);
}

// ---------------------------------------------------------------------------------------------
// deleteScanSource

fn admin() -> Fake {
    let mut f = grantor(vec![channel(&["g1"], Some(ROOM), true)]);
    f.may_on = vec![(CH.into(), "write@dms:ScanSource".into()), (CH.into(), "delete@dms:Channel".into())];
    f
}

/// The readers' links end first (the hook ends their assignments), then the source and its room
/// go, in one order of the carrier.
#[test]
fn delete_scan_source_ends_readers_then_source_and_room() {
    let system = grantor(vec![channel(&["g1"], Some(ROOM), true)]);
    let out = delete_scan_source(&admin(), &system, &json!({ "id": CH })).unwrap();
    assert_eq!(out, json!({ "id": CH, "room": ROOM, "readers": 1 }));
    assert_eq!(
        system.orders.borrow()[0],
        json!([
            { "op": "unlink", "id": CH, "end": "channelReaders", "target": "g1" },
            { "op": "delete", "id": CH },
            { "op": "delete", "id": ROOM },
        ])
    );
}

/// Refused, nothing written: documents still linked, frozen, no scan source, no right, unknown or
/// unreadable (the same answer as for an unknown id).
#[test]
fn delete_scan_source_refuses_and_writes_nothing() {
    let mut used = channel(&[], Some(ROOM), true);
    used["references"]["arrivals"] = json!(["d1"]);
    used["references"]["imports"] = json!(["d2"]);
    let system = grantor(vec![used]);
    let e = delete_scan_source(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.source_in_use\"") && e.contains("\"documents\":2"), "{e}");

    let mut frozen = channel(&[], Some(ROOM), true);
    frozen["frozen"] = json!(true);
    let e = delete_scan_source(&admin(), &grantor(vec![frozen]), &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"object.frozen\""), "{e}");

    let e = delete_scan_source(&admin(), &grantor(vec![channel(&[], Some(ROOM), false)]), &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.bad_params\""), "{e}");

    let mut reader = admin();
    reader.may_on.truncate(1);
    let system = grantor(vec![channel(&[], Some(ROOM), true)]);
    let e = delete_scan_source(&reader, &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");

    let stranger = Fake::default();
    let e = delete_scan_source(&stranger, &system, &json!({ "id": CH })).unwrap_err();
    let unknown = delete_scan_source(&stranger, &system, &json!({ "id": "nothing" })).unwrap_err();
    assert!(e.contains("\"object.not_found\""), "{e}");
    assert_eq!(
        e.replace(CH, "X"),
        unknown.replace("nothing", "X"),
        "an unreadable source is told as an unknown id"
    );
    assert!(system.orders.borrow().is_empty());
}
