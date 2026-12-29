//! The readers of a channel as assignments (`keepReaders`, the guards of
//! `channelReaders`), the guard of `dms:Document.channel` and `deleteChannel`.

use serde_json::{Value, json};

use super::fake::Fake;
use crate::readers::{CHANNEL_READER, SOURCE_READER, keep_readers, missing};
use crate::{delete_channel, guard_channel};

const CH: &str = "c4a00000-0000-4000-8000-000000000001";
const ROOM: &str = "room-ch";
const MODULE: &str = "r-dms";
const ADOPTED: &str = "room-mailbox";

fn channel(readers: &[&str], room: Option<&str>, scan: bool) -> Value {
    let mut types = vec![json!({ "type": "dms:Channel" })];
    if scan {
        types.push(json!({ "type": "dms:ScanSource" }));
    }
    let mut refs = json!({ "channelReaders": readers });
    if let Some(r) = room {
        refs["channelRoom"] = json!([r]);
    }
    json!({ "id": CH, "rooms": [room.unwrap_or(MODULE)], "types": types,
            "parts": [{ "type": "dms:Channel", "attributes": { "name": "Post", "kind": if scan { "scanner" } else { "folder" }, "state": "active" } }],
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

/// A carrier that reads the module room, a room the module made (`ROOM`) and an adopted room.
fn host(views: Vec<Value>) -> Fake {
    let mut f = Fake {
        rooms: json!({ "dms": MODULE, "dms-work": "r-work", "dms-nobody": "r-nobody" }),
        ..Fake::default()
    };
    f.views.insert(
        MODULE.into(),
        json!({ "id": MODULE, "types": [{ "type": "base:Room" }], "references": { "parent": ["r-root"] } }),
    );
    f.views.insert(
        ROOM.into(),
        json!({ "id": ROOM, "types": [{ "type": "base:Room" }], "references": { "parent": [MODULE], "channel": [CH] } }),
    );
    f.views.insert(
        ADOPTED.into(),
        json!({ "id": ADOPTED, "types": [{ "type": "base:Room" }], "references": { "parent": ["room-mail"], "channel": ["c-mail"] } }),
    );
    f.views.insert(
        "c-mail".into(),
        json!({ "id": "c-mail", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": [ADOPTED] } }),
    );
    for v in views {
        f.views.insert(v["id"].as_str().unwrap().into(), v);
    }
    f
}

fn hook(on: &str, other: &str) -> Value {
    json!({ "phase": "after", "on": on, "type": "dms:Channel", "id": CH, "end": "channelReaders", "other": other, "reference": "dms:Channel.channelReaders" })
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

/// A reader linked gets `channelReader` at the channel's room, at a scan source of an earlier
/// version too (no more `sourceReader`); nothing while the channel has no room, nothing at a room
/// the module did not make (an adopted channel).
#[test]
fn a_reader_linked_gets_its_assignment_at_a_room_of_dms() {
    for scan in [false, true] {
        let f = host(vec![channel(&["g1"], Some(ROOM), scan), holder("g1", &[])]);
        let out = keep_readers(&f, &f, &hook("link", "g1")).unwrap();
        assert_eq!(out, json!({ "granted": 1, "revoked": 0 }));
        assert_eq!(created(&f), vec![(ROOM.into(), CHANNEL_READER.into(), "g1".into())]);
    }
    for room in [None, Some(ADOPTED)] {
        let f = host(vec![channel(&["g1"], room, false), holder("g1", &[])]);
        assert_eq!(keep_readers(&f, &f, &hook("link", "g1")).unwrap()["granted"], 0, "{room:?}");
        assert!(f.orders.borrow().is_empty());
    }
}

/// An assignment that exists (also one an administrator made) is not made twice; one at another
/// room, of another profile or with the profile's own rooms does not count.
#[test]
fn an_existing_assignment_is_not_made_twice() {
    let f = host(vec![
        channel(&["g1"], Some(ROOM), false),
        holder("g1", &["a1"]),
        assignment("a1", CHANNEL_READER, ROOM, None),
    ]);
    keep_readers(&f, &f, &hook("link", "g1")).unwrap();
    assert!(f.orders.borrow().is_empty());
    let mut fixed = assignment("a4", CHANNEL_READER, ROOM, None);
    fixed["parts"][0]["attributes"]["profileRooms"] = json!(true);
    let f = host(vec![
        channel(&["g1"], Some(ROOM), false),
        holder("g1", &["a2", "a3", "a4"]),
        assignment("a2", CHANNEL_READER, "room-other", Some("module:dms")),
        assignment("a3", SOURCE_READER, ROOM, Some("module:dms")),
        fixed,
    ]);
    keep_readers(&f, &f, &hook("link", "g1")).unwrap();
    assert_eq!(created(&f).len(), 1);
}

/// A reader unlinked loses the assignment the module made; one an administrator made stays.
#[test]
fn a_reader_unlinked_loses_only_what_the_module_gave() {
    let f = host(vec![
        channel(&[], Some(ROOM), false),
        holder("g1", &["a1", "a2"]),
        assignment("a1", CHANNEL_READER, ROOM, Some("module:dms")),
        assignment("a2", CHANNEL_READER, ROOM, None),
    ]);
    let out = keep_readers(&f, &f, &hook("unlink", "g1")).unwrap();
    assert_eq!(out, json!({ "granted": 0, "revoked": 1 }));
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "a1" })]);
}

/// A channel whose view lists two rooms (a second link standing inside an order): a reader linked
/// gets nothing at either, a reader unlinked loses what the module gave at both.
#[test]
fn two_rooms_grant_nothing_and_revoke_at_both() {
    let mut two = channel(&["g1"], Some(ROOM), false);
    two["references"]["channelRoom"] = json!([ROOM, "room-two"]);
    let f = host(vec![two.clone(), holder("g1", &[])]);
    assert_eq!(
        keep_readers(&f, &f, &hook("link", "g1")).unwrap(),
        json!({ "granted": 0, "revoked": 0 })
    );
    assert!(f.orders.borrow().is_empty());
    // after the unlink the channel no longer lists the reader
    two["references"]["channelReaders"] = json!([]);
    let f = host(vec![
        two,
        holder("g1", &["a1", "a2", "a3"]),
        assignment("a1", CHANNEL_READER, ROOM, Some("module:dms")),
        assignment("a2", CHANNEL_READER, "room-two", Some("module:dms")),
        assignment("a3", CHANNEL_READER, "room-two", None),
    ]);
    let out = keep_readers(&f, &f, &hook("unlink", "g1")).unwrap();
    assert_eq!(out, json!({ "granted": 0, "revoked": 2 }));
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "delete", "id": "a1" }), json!({ "op": "delete", "id": "a2" })]
    );
}

/// A channel deleted in the order, an object that is no channel: nothing to keep.
#[test]
fn nothing_for_a_gone_channel_or_another_type() {
    let f = host(vec![]);
    assert_eq!(keep_readers(&f, &f, &hook("unlink", "g1")).unwrap(), json!({}));
    let mut other = channel(&["g1"], Some(ROOM), false);
    other["types"] = json!([{ "type": "mail:Mailbox" }]);
    let f = host(vec![other]);
    assert_eq!(keep_readers(&f, &f, &hook("link", "g1")).unwrap(), json!({}));
    assert!(f.orders.borrow().is_empty());
}

/// Two grants in one order (and a grant, revoke and grant of the same reader) use local names of
/// their own: the kernel keeps one namespace of them for the whole order, hooks included.
#[test]
fn grants_in_one_order_use_names_of_their_own() {
    let f = host(vec![
        channel(&["g1", "g2"], Some(ROOM), false),
        holder("g1", &[]),
        holder("g2", &[]),
    ]);
    super::fake::atomically(&[&f], || {
        keep_readers(&f, &f, &hook("link", "g1"))?;
        keep_readers(&f, &f, &hook("link", "g2"))?;
        crate::readers::grant(&f, ROOM, "g1", CHANNEL_READER)?;
        Ok::<_, String>(())
    })
    .unwrap();
    let refs: Vec<String> = f
        .ops()
        .iter()
        .filter(|o| o["op"] == "create")
        .map(|o| o["ref"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(refs.len(), 3);
    let mut unique = refs.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 3, "{refs:?}");
}

/// `missing` names the readers without their assignment of `channelReader`: one that holds only
/// the deprecated `sourceReader` is missing it, at a scan source too.
#[test]
fn missing_names_the_readers_without_assignment() {
    let views = vec![
        channel(&["g1", "g2", "g3"], Some(ROOM), true),
        holder("g1", &["a1"]),
        holder("g2", &[]),
        holder("g3", &["a3"]),
        assignment("a1", SOURCE_READER, ROOM, Some("module:dms")),
        assignment("a3", CHANNEL_READER, ROOM, Some("module:dms")),
    ];
    let f = host(views.clone());
    assert_eq!(missing(&f, CH, &views[0]).unwrap(), vec!["g1".to_string(), "g2".to_string()]);
}

/// A reader linked at a channel whose room it reads through the deprecated `sourceReader` gets
/// `channelReader` there, and then every assignment of it to `sourceReader` at that room ends,
/// also one an administrator made; one at another room stays. A reader unlinked loses only the
/// ones the module made, of both profiles.
#[test]
fn a_link_replaces_the_source_reader_and_an_unlink_ends_only_the_modules() {
    let f = host(vec![
        channel(&["g1"], Some(ROOM), true),
        holder("g1", &["a1", "a2", "a3"]),
        assignment("a1", SOURCE_READER, ROOM, Some("module:dms")),
        assignment("a2", SOURCE_READER, ROOM, None),
        assignment("a3", SOURCE_READER, "room-other", Some("module:dms")),
    ]);
    let out = keep_readers(&f, &f, &hook("link", "g1")).unwrap();
    assert_eq!(out, json!({ "granted": 1, "revoked": 2 }));
    assert_eq!(created(&f), vec![(ROOM.into(), CHANNEL_READER.into(), "g1".into())]);
    let orders = f.orders.borrow().clone();
    assert_eq!(orders.len(), 2, "the grant first, then the end: {orders:?}");
    assert_eq!(orders[1], json!([{ "op": "delete", "id": "a1" }, { "op": "delete", "id": "a2" }]));

    // a hand-made channelReader counts: nothing granted, the old profile ends all the same
    let f = host(vec![
        channel(&["g1"], Some(ROOM), false),
        holder("g1", &["a1", "a4"]),
        assignment("a1", SOURCE_READER, ROOM, None),
        assignment("a4", CHANNEL_READER, ROOM, None),
    ]);
    assert_eq!(
        keep_readers(&f, &f, &hook("link", "g1")).unwrap(),
        json!({ "granted": 0, "revoked": 1 })
    );
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "a1" })]);

    let f = host(vec![
        channel(&[], Some(ROOM), true),
        holder("g1", &["a1", "a2", "a5"]),
        assignment("a1", SOURCE_READER, ROOM, Some("module:dms")),
        assignment("a2", SOURCE_READER, ROOM, None),
        assignment("a5", CHANNEL_READER, ROOM, Some("module:dms")),
    ]);
    assert_eq!(
        keep_readers(&f, &f, &hook("unlink", "g1")).unwrap(),
        json!({ "granted": 0, "revoked": 2 })
    );
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "delete", "id": "a5" }), json!({ "op": "delete", "id": "a1" })]
    );
}

/// An assignment of `sourceReader` of another origin (the copy of an invited agent, a rule) is
/// never ended by the hook: the kernel lets only its person, a tenant administrator or the kernel
/// end it, and the refusal would abort the whole order.
#[test]
fn the_hook_leaves_source_readers_of_another_origin() {
    for on in ["link", "unlink"] {
        let f = host(vec![
            channel(&["g1"], Some(ROOM), false),
            holder("g1", &["a1", "a2", "a4"]),
            assignment("a1", SOURCE_READER, ROOM, Some("agentCopy:acc-1")),
            assignment("a2", SOURCE_READER, ROOM, Some("rule:r-1")),
            assignment("a4", CHANNEL_READER, ROOM, None),
        ]);
        let out = keep_readers(&f, &f, &hook(on, "g1")).unwrap();
        assert_eq!(out, json!({ "granted": 0, "revoked": 0 }), "{on}");
        assert!(f.ops().is_empty(), "{on}: {:?}", f.ops());
    }
}

// ---------------------------------------------------------------------------------------------
// the guard of `channelReaders` and of `dms:Document.channel`

fn link_readers(on: &str) -> Value {
    json!({ "phase": "before", "on": on, "type": "dms:Channel", "id": CH, "end": "channelReaders", "other": "g1",
            "reference": "dms:Channel.channelReaders", "op": { "op": on, "reference": "dms:Channel.channelReaders", "from": CH, "to": "g1" } })
}

fn writer(me: &str, may: &[&str], may_on: &[(&str, &str)]) -> Fake {
    Fake {
        me: me.into(),
        may: may.iter().map(|x| x.to_string()).collect(),
        may_on: may_on.iter().map(|(i, a)| (i.to_string(), a.to_string())).collect(),
        ..Fake::default()
    }
}

const CARRIERS: [&str; 1] = ["acct-dms-system"];

fn carriers() -> Vec<String> {
    CARRIERS.iter().map(|c| c.to_string()).collect()
}

/// A channel admin (`create@dms:Channel` at the module room) names readers at a channel whose
/// room the module made; the intake role (read and write, no create there) does not; nobody
/// names readers at an adopted channel, a channel admin and another module's carrier neither.
#[test]
fn only_channel_admins_name_readers_and_only_at_rooms_of_dms() {
    let system = host(vec![channel(&[], Some(ROOM), false)]);
    let admin = writer("acct-admin", &["write@dms:Channel"], &[(MODULE, "create@dms:Channel")]);
    for on in ["link", "unlink"] {
        assert_eq!(
            guard_channel(&admin, &system, &carriers(), &link_readers(on)).unwrap(),
            json!({}),
            "{on}"
        );
    }
    let intake = writer("acct-intake", &["write@dms:Channel"], &[(CH, "read@dms:Channel")]);
    for on in ["link", "unlink"] {
        let e = guard_channel(&intake, &system, &carriers(), &link_readers(on)).unwrap_err();
        assert!(e.contains("\"dms.channel_managed\"") && e.contains("channelReaders"), "{on}: {e}");
    }
    // an adopted channel: its readers are its module's business
    let adopted = host(vec![channel(&[], Some(ADOPTED), false)]);
    let e = guard_channel(&admin, &adopted, &carriers(), &link_readers("link")).unwrap_err();
    assert!(e.contains("\"dms.channel_managed\"") && e.contains("adopted"), "{e}");
    let mail = host(vec![
        channel(&[], Some(ADOPTED), false),
        json!({ "id": "acct-mail", "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
            "parts": [{ "type": "base:Registered", "attributes": { "key": "mail:system" } }], "references": {} }),
    ]);
    let mail_carrier = writer("acct-mail", &["write@dms:Channel"], &[(MODULE, "create@dms:Channel")]);
    assert!(guard_channel(&mail_carrier, &mail, &carriers(), &link_readers("link")).is_err());
    // a channel without a room takes no readers either
    let roomless = host(vec![channel(&[], None, false)]);
    assert!(guard_channel(&admin, &roomless, &carriers(), &link_readers("link")).is_err());
    // the module's own carrier passes (createScanSource, upgradeStock)
    let own = writer("acct-dms-system", &[], &[]);
    assert!(guard_channel(&own, &adopted, &carriers(), &link_readers("link")).is_ok());
}

/// A caller who can neither read nor write the channel nor create channels where it lies is left
/// to the kernel, which answers as for an unknown object: the guard tells nothing.
#[test]
fn the_readers_guard_tells_strangers_nothing() {
    let system = host(vec![channel(&[], Some(ROOM), false)]);
    let stranger = writer("acct-stranger", &[], &[]);
    assert_eq!(
        guard_channel(&stranger, &system, &carriers(), &link_readers("link")).unwrap(),
        json!({})
    );
}

/// The link of a document to its channel is the module's: a clerk who writes documents is
/// refused, the module's carrier passes, a stranger is left to the kernel.
#[test]
fn only_the_module_links_a_document_to_its_channel() {
    let doc = json!({ "id": "d1", "rooms": [MODULE], "types": [{ "type": "dms:Document" }], "references": {} });
    let system = host(vec![doc, channel(&[], Some(ROOM), false)]);
    for on in ["link", "unlink"] {
        let p = json!({ "phase": "before", "on": on, "type": "dms:Document", "id": "d1", "end": "channel", "other": CH,
            "reference": "dms:Document.channel", "op": { "op": on, "reference": "dms:Document.channel", "from": "d1", "to": CH } });
        let clerk = writer("acct-clerk", &["write@dms:Document"], &[("d1", "read@dms:Document")]);
        let e = guard_channel(&clerk, &system, &carriers(), &p).unwrap_err();
        assert!(
            e.contains("\"dms.channel_managed\"") && e.contains("\"what\":\"channel\""),
            "{on}: {e}"
        );
        // an importer may create documents there but not read them: refused as well
        let importer = writer("acct-importer", &[], &[(MODULE, "create@dms:Document")]);
        assert!(guard_channel(&importer, &system, &carriers(), &p).is_err(), "{on}");
        let stranger = writer("acct-stranger", &[], &[]);
        assert_eq!(guard_channel(&stranger, &system, &carriers(), &p).unwrap(), json!({}), "{on}");
        let own = writer("acct-dms-system", &[], &[]);
        assert!(guard_channel(&own, &system, &carriers(), &p).is_ok(), "{on}");
    }
}

// ---------------------------------------------------------------------------------------------
// deleteChannel

fn admin() -> Fake {
    let mut f = host(vec![channel(&["g1"], Some(ROOM), true)]);
    f.may_on = vec![
        (CH.into(), "write@dms:Channel".into()),
        (MODULE.into(), "create@dms:Channel".into()),
    ];
    f.room_ids = vec![MODULE.into()];
    f
}

/// A scan source of an earlier version is deleted as the channel it is: the readers' links end
/// first (the hook ends their assignments), then the object and its room go, in one order of the
/// carrier. The caller needs no right on the deprecated `dms:ScanSource`.
#[test]
fn delete_channel_ends_readers_then_a_scan_source_and_its_room() {
    let system = host(vec![channel(&["g1"], Some(ROOM), true)]);
    let out = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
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

/// Refused, nothing written: documents still linked (by `channel` or the former `source`), frozen,
/// no right, unknown or unreadable (the same answer as for an unknown id).
#[test]
fn delete_channel_refuses_and_writes_nothing() {
    let mut used = channel(&[], Some(ROOM), true);
    used["references"]["arrivals"] = json!(["d1"]);
    used["references"]["imports"] = json!(["d2"]);
    let system = host(vec![used]);
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.source_in_use\"") && e.contains("\"documents\":2"), "{e}");

    let mut frozen = channel(&[], Some(ROOM), true);
    frozen["frozen"] = json!(true);
    let e = delete_channel(&admin(), &host(vec![frozen]), &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"object.frozen\""), "{e}");

    // the intake role writes channels but is no channel admin
    let mut intake = admin();
    intake.may_on.retain(|(i, _)| i != MODULE);
    let system = host(vec![channel(&[], Some(ROOM), true)]);
    let e = delete_channel(&intake, &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");

    let stranger = Fake::default();
    let e = delete_channel(&stranger, &system, &json!({ "id": CH })).unwrap_err();
    let unknown = delete_channel(&stranger, &system, &json!({ "id": "nothing" })).unwrap_err();
    assert!(e.contains("\"object.not_found\""), "{e}");
    assert_eq!(
        e.replace(CH, "X"),
        unknown.replace("nothing", "X"),
        "an unreadable channel is told as an unknown id"
    );
    assert!(system.orders.borrow().is_empty());
}

/// A scan source without `channelRoom`: its own `room` is deleted only when that room names this
/// source and no channel links it.
#[test]
fn delete_channel_takes_the_old_room_of_a_scan_source_only_when_it_is_its_own() {
    let mut old = channel(&[], None, true);
    old["references"]["room"] = json!(["room-old"]);
    for (refs, deleted) in [
        (json!({ "scanSource": [CH] }), true),
        (json!({ "scanSource": ["other"] }), false),
        (json!({ "scanSource": [CH], "channel": ["c-other"] }), false),
    ] {
        let other = json!({ "id": "c-other", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": ["room-old"] } });
        let mut system = host(vec![old.clone(), other]);
        system.views.insert(
            "room-old".into(),
            json!({ "id": "room-old", "types": [{ "type": "base:Room" }], "references": with_parent(refs.clone()) }),
        );
        let out = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
        assert_eq!(out["room"] == "room-old", deleted, "{refs}");
    }
}

/// `deleteChannel` deletes a channel the module made with its room; adopted channels are refused.
#[test]
fn delete_channel_only_for_channels_of_dms() {
    let system = host(vec![channel(&["g1"], Some(ROOM), false)]);
    let out = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
    assert_eq!(out, json!({ "id": CH, "room": ROOM, "readers": 1 }));
    assert_eq!(system.ops().last().unwrap(), &json!({ "op": "delete", "id": ROOM }));
    let source = host(vec![channel(&[], Some(ROOM), true)]);
    assert!(delete_channel(&admin(), &source, &json!({ "id": CH })).is_ok());
    let adopted = host(vec![channel(&[], Some(ADOPTED), false)]);
    let e = delete_channel(&admin(), &adopted, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.bad_params\"") && e.contains("adopted"), "{e}");
    let mut used = channel(&[], Some(ROOM), false);
    used["references"]["arrivals"] = json!(["d1"]);
    let e = delete_channel(&admin(), &host(vec![used]), &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.source_in_use\""), "{e}");
    assert!(adopted.orders.borrow().is_empty());
}

/// A channel made by dms to which another module attached a type of its own: neither the carrier's
/// delete nor a detach would pass the kernel (`delete` on every explicit type), so the call names
/// the type for the tenant administrator (`dms.channel_foreign_type`, 409), whether the caller or
/// the carrier reads it, or only the kernel's refusal of the order names it. Other refusals of the
/// order pass unchanged.
#[test]
fn delete_channel_names_a_type_of_another_module() {
    let with_mailbox = || {
        let mut v = channel(&[], Some(ROOM), false);
        v["types"].as_array_mut().unwrap().push(json!({ "type": "mail:Mailbox" }));
        v
    };
    // the caller reads the type
    let mut caller = admin();
    caller.views.insert(CH.into(), with_mailbox());
    let system = host(vec![channel(&[], Some(ROOM), false)]);
    let e = delete_channel(&caller, &system, &json!({ "id": CH })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["error_id"], "dms.channel_foreign_type", "{e}");
    assert_eq!(v["status"], 409);
    assert_eq!(v["params"]["type"], "mail:Mailbox");
    assert!(v["hint"].as_str().unwrap().contains("tenant administrator"), "{e}");
    assert!(system.orders.borrow().is_empty());
    // the carrier reads it
    let system = host(vec![with_mailbox()]);
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.channel_foreign_type\""), "{e}");
    assert!(system.orders.borrow().is_empty());
    // neither reads it: the kernel's refusal names it
    // (the channel's delete comes after the unlink of its one reader: `op_index` 1)
    let denied = |t: &str, at: Option<u64>| {
        let mut p = json!({ "art": "delete", "type": t });
        if let Some(i) = at {
            p["op_index"] = json!(i);
        }
        crate::error("rights.denied", "not allowed or not found", p)
    };
    let mut system = host(vec![channel(&["g1"], Some(ROOM), false)]);
    system.fail_orders = Some(denied("mail:Mailbox", Some(1)));
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.channel_foreign_type\"") && e.contains("mail:Mailbox"), "{e}");
    // another type, another operation (the room's delete, the unlink), or no `op_index`: unchanged
    for (t, at) in [
        ("dms:Channel", Some(1)),
        ("base:Room", Some(1)),
        ("mail:Mailbox", Some(2)),
        ("mail:Mailbox", Some(0)),
        ("mail:Mailbox", None),
    ] {
        let mut system = host(vec![channel(&["g1"], Some(ROOM), false)]);
        let refusal = denied(t, at);
        system.fail_orders = Some(refusal.clone());
        let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
        assert_eq!(e, refusal, "{t} {at:?}");
    }
    // the module's own intake task is no type of another module
    let mut v = channel(&[], Some(ROOM), false);
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    let e = delete_channel(&admin(), &host(vec![v]), &json!({ "id": CH }));
    assert!(e.as_ref().map_or_else(|e| !e.contains("channel_foreign_type"), |_| true), "{e:?}");
}

/// A channel with readers is not deleted directly (a hook cannot end their assignments then): the
/// guard points to deleteChannel; without readers, or for the module's carrier, it passes; a
/// stranger is left to the kernel.
#[test]
fn a_channel_with_readers_is_deleted_only_by_the_module() {
    let p = json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "op": { "op": "delete", "id": CH } });
    let admin = writer("acct-root-admin", &["write@dms:Channel"], &[(CH, "read@dms:Channel")]);
    let system = host(vec![channel(&["g1"], Some(ROOM), false)]);
    let e = guard_channel(&admin, &system, &carriers(), &p).unwrap_err();
    assert!(e.contains("deleteChannel"), "{e}");
    let empty = host(vec![channel(&[], Some(ROOM), false)]);
    assert!(guard_channel(&admin, &empty, &carriers(), &p).is_ok());
    assert!(guard_channel(&writer("acct-dms-system", &[], &[]), &system, &carriers(), &p).is_ok());
    assert!(guard_channel(&writer("acct-stranger", &[], &[]), &system, &carriers(), &p).is_ok());
}

/// A channel deleted with a whole (the kernel runs its delete hooks with `deletedWith`, the part
/// hanging at the whole over a reference that is not the module's): the kernel checks the rights on
/// the whole only, so nobody is left to it. A channel with readers is refused for a caller who
/// cannot see it as for one who can; the module's carrier passes. Without readers it goes only with
/// `delete@dms:Channel` on it. Deleted by name, a stranger is still left to the kernel.
#[test]
fn a_channel_deleted_with_a_whole_is_refused() {
    let whole = "w-folder";
    let p = json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "deletedWith": whole,
                    "op": { "op": "delete", "id": whole } });
    let system = host(vec![channel(&["g1"], Some(ROOM), false)]);
    let clerk = writer("acct-clerk", &["delete@dms:Document"], &[]);
    let admin = writer(
        "acct-root-admin",
        &["write@dms:Channel", "delete@dms:Channel"],
        &[(CH, "read@dms:Channel")],
    );
    for caller in [&clerk, &admin, &writer("acct-stranger", &[], &[])] {
        let e = guard_channel(caller, &system, &carriers(), &p).unwrap_err();
        assert!(
            e.contains("\"dms.channel_managed\"") && e.contains("deleteChannel"),
            "{}: {e}",
            caller.me
        );
    }
    assert!(guard_channel(&writer("acct-dms-system", &[], &[]), &system, &carriers(), &p).is_ok());
    // without readers: only with the right to delete the channel
    let empty = host(vec![channel(&[], Some(ROOM), false)]);
    let e = guard_channel(&clerk, &empty, &carriers(), &p).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(guard_channel(&admin, &empty, &carriers(), &p).is_ok());
    // deleted by name (no `deletedWith`, or an empty one): unchanged
    let mut named = p.clone();
    named.as_object_mut().unwrap().remove("deletedWith");
    named["op"]["id"] = json!(CH);
    assert!(guard_channel(&clerk, &system, &carriers(), &named).is_ok());
    named["deletedWith"] = json!("");
    assert!(guard_channel(&clerk, &system, &carriers(), &named).is_ok());
}

/// A hidden channel deleted with a whole: no carrier reads it, and the hook runs all the same; a
/// read that fails refuses, also for a caller who may delete channels. Deleted by name, a channel
/// the carrier does not find is the kernel's, a read that fails otherwise refuses.
#[test]
fn a_hidden_channel_deleted_with_a_whole_is_refused() {
    let p = json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "deletedWith": "w-folder",
                    "op": { "op": "delete", "id": "w-folder" } });
    let admin = writer(
        "acct-root-admin",
        &["write@dms:Channel", "delete@dms:Channel"],
        &[(CH, "read@dms:Channel")],
    );
    let hidden = host(vec![]);
    let e = guard_channel(&admin, &hidden, &carriers(), &p).unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    let mut failing = host(vec![channel(&[], Some(ROOM), false)]);
    failing.fail_get = vec![CH.into()];
    assert!(guard_channel(&admin, &failing, &carriers(), &p).is_err());
    // by name
    let direct = json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "op": { "op": "delete", "id": CH } });
    assert!(guard_channel(&admin, &hidden, &carriers(), &direct).is_ok());
    let e = guard_channel(&admin, &failing, &carriers(), &direct).unwrap_err();
    assert!(e.contains("kernel.unavailable"), "{e}");
}

/// An adopted channel deleted with a whole of its module: the caller needs `delete` on every type
/// of the owning module the channel carries (read as `facets`); a folder type attached to it does
/// not count, and `delete@base:Folder` alone deletes nothing.
#[test]
fn an_adopted_channel_deleted_with_a_whole_needs_its_modules_right() {
    let p = json!({ "phase": "before", "on": "delete", "type": "dms:Channel", "id": CH, "deletedWith": "w-mail",
                    "op": { "op": "delete", "id": "w-mail" } });
    let system = host(vec![channel(&[], Some(ADOPTED), false)]);
    let mut full = channel(&[], Some(ADOPTED), false);
    full["types"] = json!([{ "type": "mail:Mailbox" }, { "type": "dms:Channel" }, { "type": "base:Folder" }, { "type": "tasks:Task" }]);
    let facets = host(vec![full]);
    let read = |id: &str| crate::Host::get(&facets, id);
    let run = |caller: &Fake| crate::channel::guard_delete_with_whole(caller, &system, &read, &carriers(), &p);
    assert!(run(&writer("acct-mail", &["delete@mail:Mailbox"], &[])).is_ok());
    assert!(run(&writer("acct-folders", &["delete@base:Folder"], &[])).is_err());
    assert!(run(&writer("acct-stranger", &[], &[])).is_err());
    // a channel of base types only
    let mut folder = channel(&[], Some(ADOPTED), false);
    folder["types"] = json!([{ "type": "dms:Channel" }, { "type": "base:Folder" }]);
    let facets = host(vec![folder]);
    let read = |id: &str| crate::Host::get(&facets, id);
    let e = crate::channel::guard_delete_with_whole(
        &writer("acct-folders", &["delete@base:Folder"], &[]),
        &system,
        &read,
        &carriers(),
        &p,
    )
    .unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
}

/// A reader is named once: a second link of the same account or group is refused, also the second
/// of two links in one order (the hook sees the first); another reader passes. The module's
/// carrier is not asked (its own steps read the readers first).
#[test]
fn a_reader_is_not_linked_twice() {
    let admin = writer("acct-admin", &["write@dms:Channel"], &[(MODULE, "create@dms:Channel")]);
    let listed = host(vec![channel(&["g1"], Some(ROOM), false)]);
    let e = guard_channel(&admin, &listed, &carriers(), &link_readers("link")).unwrap_err();
    assert!(
        e.contains("\"dms.channel_managed\"") && e.contains("a reader of the channel already") && e.contains("channelReaders"),
        "{e}"
    );
    // one order with two links of g1: the first passes on the state before, the second sees it
    let before = host(vec![channel(&[], Some(ROOM), false)]);
    assert!(guard_channel(&admin, &before, &carriers(), &link_readers("link")).is_ok());
    assert!(guard_channel(&admin, &listed, &carriers(), &link_readers("link")).is_err());
    // another reader, an unlink, the module's carrier
    let other = host(vec![channel(&["g2"], Some(ROOM), false)]);
    assert!(guard_channel(&admin, &other, &carriers(), &link_readers("link")).is_ok());
    assert!(guard_channel(&admin, &listed, &carriers(), &link_readers("unlink")).is_ok());
    assert!(guard_channel(&writer("acct-dms-system", &[], &[]), &listed, &carriers(), &link_readers("link")).is_ok());
    // readers beyond the page the view lists are read through the end
    let mut many = channel(&["g2"], Some(ROOM), false);
    many["referencesTruncated"] = json!(["channelReaders"]);
    let mut truncated = host(vec![many]);
    truncated
        .ends_of
        .insert((CH.into(), "channelReaders".into()), vec!["g2".into(), "g1".into()]);
    assert!(guard_channel(&admin, &truncated, &carriers(), &link_readers("link")).is_err());
}

/// A reader linked twice (an earlier version let the second link through) keeps the module's
/// assignment while one link stays; it goes with the last one, and the scan source's former list
/// keeps it until then.
#[test]
fn a_reader_listed_twice_keeps_its_assignment_until_the_last_link_ends() {
    let mut still = channel(&["g1"], Some(ROOM), true);
    still["references"]["readers"] = json!(["g1"]);
    let f = host(vec![
        still,
        holder("g1", &["a1"]),
        assignment("a1", CHANNEL_READER, ROOM, Some("module:dms")),
    ]);
    assert_eq!(
        keep_readers(&f, &f, &hook("unlink", "g1")).unwrap(),
        json!({ "granted": 0, "revoked": 0 })
    );
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    let f = host(vec![
        channel(&[], Some(ROOM), false),
        holder("g1", &["a1"]),
        assignment("a1", CHANNEL_READER, ROOM, Some("module:dms")),
    ]);
    assert_eq!(keep_readers(&f, &f, &hook("unlink", "g1")).unwrap()["revoked"], 1);
}

/// `deleteChannel` unlinks a reader linked twice once (the unlink by target ends every link to
/// it), and `missing` names it once.
#[test]
fn a_reader_listed_twice_is_unlinked_and_named_once() {
    let system = host(vec![channel(&["g1", "g1"], Some(ROOM), false)]);
    let out = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
    assert_eq!(out["readers"], 1);
    let unlinks = system.orders.borrow()[0]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["op"] == "unlink")
        .count();
    assert_eq!(unlinks, 1);
    let v = channel(&["g1", "g1"], Some(ROOM), false);
    let f = host(vec![v.clone(), holder("g1", &[])]);
    assert_eq!(missing(&f, CH, &v).unwrap(), vec!["g1".to_string()]);
}

fn with_parent(mut refs: Value) -> Value {
    refs["parent"] = json!([MODULE]);
    refs
}

/// A reader removed from a scan source's channel leaves its former list as well (as `system`), so
/// that the upgrade does not name it again.
#[test]
fn a_removed_reader_leaves_the_former_list_of_the_scan_source() {
    let mut ch = channel(&[], Some(ROOM), true);
    ch["references"]["readers"] = json!(["g1", "g2"]);
    let f = host(vec![ch, holder("g1", &[]), holder("g2", &[])]);
    keep_readers(&f, &f, &hook("unlink", "g1")).unwrap();
    assert!(
        f.ops()
            .contains(&json!({ "op": "unlink", "id": CH, "end": "readers", "target": "g1" }))
    );
    // a reader not in the former list, and a link: nothing there
    let f = host(vec![channel(&[], Some(ROOM), true), holder("g1", &[])]);
    keep_readers(&f, &f, &hook("unlink", "g1")).unwrap();
    keep_readers(&f, &f, &hook("link", "g1")).unwrap();
    assert!(!f.ops().iter().any(|o| o["end"] == "readers"));
}

/// `deleteChannel` refuses a channel that carries a task part of another role (the kernel would
/// delete it with the channel); the module's own task goes with the channel.
#[test]
fn delete_channel_refuses_a_task_that_is_not_the_modules() {
    let with_task = |role: &str| {
        let mut v = channel(&[], Some(ROOM), false);
        v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
        v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
            "attributes": { "subject": "s", "status": "open", "role": role } }));
        v
    };
    let system = host(vec![with_task("mail:owner")]);
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.foreign_task\""), "{e}");
    assert!(system.orders.borrow().is_empty());
    let system = host(vec![with_task("dms:intakeResponsible")]);
    delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
}

/// The module's own task of a channel with a fault, open under `tasks` 0.8 (`tasks:Open`): the
/// kernel refuses the delete of an object with the mark, which the carrier may not delete, unless
/// the same order detached `tasks:Task` before. `deleteChannel` detaches it (its links first)
/// right before the channel's delete; a refusal of the channel's delete still names a type of
/// another module by the operation it fails at.
#[test]
fn delete_channel_detaches_the_modules_open_task_first() {
    let with_open_task = |readers: &[&str]| {
        let mut v = channel(readers, Some(ROOM), false);
        let types = v["types"].as_array_mut().unwrap();
        types.push(json!({ "type": "tasks:Task" }));
        types.push(json!({ "type": "tasks:Open" }));
        v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
            "attributes": { "subject": "s", "status": "open", "role": "dms:intakeResponsible" } }));
        v
    };
    // without the detach the fake kernel refuses the delete
    let bare = host(vec![with_open_task(&[])]);
    let e = crate::Host::order(&bare, &json!([{ "op": "delete", "id": CH }])).unwrap_err();
    assert!(e.contains("\"rights.denied\"") && e.contains("tasks:Open"), "{e}");

    let mut system = host(vec![with_open_task(&["g1"])]);
    system.live = true;
    let out = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
    assert_eq!(out, json!({ "id": CH, "room": ROOM, "readers": 1 }));
    let mut want = vec![json!({ "op": "unlink", "id": CH, "end": "channelReaders", "target": "g1" })];
    want.push(json!({ "op": "detach", "id": CH, "type": "tasks:Task" }));
    want.push(json!({ "op": "delete", "id": CH }));
    want.push(json!({ "op": "delete", "id": ROOM }));
    assert_eq!(system.orders.borrow().len(), 1);
    assert_eq!(system.orders.borrow()[0], Value::Array(want));

    // the kernel's refusal of the channel's delete (after the unlink and the detach) names the type
    let at = 2;
    let mut system = host(vec![with_open_task(&["g1"])]);
    system.fail_orders = Some(crate::error(
        "rights.denied",
        "not allowed or not found",
        json!({ "art": "delete", "type": "mail:Mailbox", "op_index": at }),
    ));
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.channel_foreign_type\""), "{e}");

    // a foreign task, also a plain one, is still refused: whoever attached it takes it off
    let mut v = with_open_task(&[]);
    v["parts"][1]["attributes"]["role"] = Value::Null;
    let system = host(vec![v]);
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.foreign_task\""), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// The channel's room is read before its delete as well: a task part someone attached to the room
/// is detached right before the room's delete, after the channel's; a refusal of the room's delete
/// is no type of the channel.
#[test]
fn delete_channel_detaches_a_task_on_its_room_first() {
    let mut system = host(vec![channel(&["g1"], Some(ROOM), false)]);
    {
        let room = system.views.get_mut(ROOM).unwrap();
        room["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
        room["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
        room["parts"] = json!([{ "type": "tasks:Task", "attributes": { "subject": "s", "status": "open" } }]);
    }
    let out = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
    assert_eq!(out, json!({ "id": CH, "room": ROOM, "readers": 1 }));
    let mut want = vec![
        json!({ "op": "unlink", "id": CH, "end": "channelReaders", "target": "g1" }),
        json!({ "op": "delete", "id": CH }),
    ];
    // the room's own end `parent` is no parent of the task
    let detach = vec![json!({ "op": "detach", "id": ROOM, "type": "tasks:Task" })];
    want.extend(detach.clone());
    want.push(json!({ "op": "delete", "id": ROOM }));
    assert_eq!(system.orders.borrow()[0], Value::Array(want));

    // a refusal at the room's delete (after its detach) passes unchanged: the channel's delete is at 1
    let at = 2 + detach.len() as u64;
    let refusal = crate::error(
        "rights.denied",
        "no",
        json!({ "art": "delete", "type": "mail:Mailbox", "op_index": at }),
    );
    let mut refused = host(vec![channel(&["g1"], Some(ROOM), false)]);
    refused.views.insert(ROOM.into(), system.views[ROOM].clone());
    refused.fail_orders = Some(refusal.clone());
    assert_eq!(delete_channel(&admin(), &refused, &json!({ "id": CH })).unwrap_err(), refusal);
}

/// `deleteChannel` refuses a channel without a room with a module error: it was not made by
/// `createChannel`, and there is no room to take.
#[test]
fn delete_channel_refuses_a_channel_without_a_room() {
    let system = host(vec![channel(&[], None, false)]);
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("\"dms.bad_params\"") && e.contains("without a room"), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// A live reference to the channel or its room (a task that concerns the channel) would make the
/// kernel refuse the whole order: asked first, refused with `dms.referenced` and the number of
/// referencing objects the caller may read (`moreHidden` for the others), without naming them;
/// nothing written. A question the kernel
/// refuses for another reason leaves the delete as it was.
#[test]
fn delete_channel_refuses_a_referenced_channel() {
    let system = host(vec![channel(&["g1"], Some(ROOM), true)]);
    system
        .referrers
        .borrow_mut()
        .push(("task-1".into(), "tasks:Task".into(), "concerns".into(), CH.into()));
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!((v["error_id"].as_str(), v["status"].as_u64()), (Some("dms.referenced"), Some(409)));
    // the admin may not read the task: no count of it, only that there is more
    assert_eq!(
        (
            v["params"]["id"].as_str(),
            v["params"]["count"].as_u64(),
            v["params"]["moreHidden"].as_bool()
        ),
        (Some(CH), Some(0), Some(true))
    );
    assert!(!e.contains("task-1"), "the holder is not named: {e}");
    assert!(system.orders.borrow().is_empty(), "nothing written");
    assert_eq!(system.blockers_asked.borrow()[0], vec![CH.to_string(), ROOM.to_string()]);

    // the room alone, referenced by someone else's object
    let system = host(vec![channel(&["g1"], Some(ROOM), true)]);
    system
        .referrers
        .borrow_mut()
        .push(("x-1".into(), "other:Thing".into(), "place".into(), ROOM.into()));
    let e = delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap_err();
    assert!(e.contains("dms.referenced"), "{e}");

    // refused for another reason: the delete goes as before
    let mut system = host(vec![channel(&["g1"], Some(ROOM), true)]);
    system.refuse_blockers = Some(crate::error("room.not_empty", "not empty", json!({})));
    delete_channel(&admin(), &system, &json!({ "id": CH })).unwrap();
    assert_eq!(system.orders.borrow().len(), 1);
}
