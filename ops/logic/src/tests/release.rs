use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID, atomically};
use crate::{Host, release_from_channel, return_to_channel, status_of};

/// The carrier account of the module `demo`, which adopted the channel `c-demo`.
const DEMO: &str = "acct-demo";
/// The carrier account of the module `other`, whose type sits on `c-other`.
const OTHER: &str = "acct-other";
/// The carrier account of the module `tasks`, whose task part sits on `c-task`.
const TASKS: &str = "acct-tasks";
const PERSON: &str = "acct-person";

fn room(id: &str, refs: Value) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

fn account(id: &str, key: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
            "parts": [{ "type": "base:Registered", "attributes": { "key": key } }], "references": {} })
}

/// A document in `rooms` (a placement of its own in each), linked to `channel` when given.
fn doc(rooms: &[&str], channel: Option<&str>) -> Value {
    let mut refs = json!({});
    if let Some(c) = channel {
        refs["channel"] = json!([c]);
    }
    let placements: Vec<Value> = rooms.iter().map(|r| json!({ "room": r, "origin": "own" })).collect();
    json!({ "id": ID, "rooms": rooms, "placements": placements, "types": [{ "type": "dms:Document" }], "references": refs })
}

/// A document released from `channel`, lying in `rooms`.
fn released(rooms: &[&str], channel: &str) -> Value {
    let mut v = doc(rooms, None);
    v["references"]["releasedFrom"] = json!([channel]);
    v
}

fn channel(id: &str, room: &str, state: Option<&str>) -> Value {
    let mut v = json!({ "id": id, "types": [{ "type": "dms:Channel" }], "parts": [{ "type": "dms:Channel", "attributes": {} }],
                        "references": { "channelRoom": [room] } });
    if let Some(s) = state {
        v["parts"][0]["attributes"]["state"] = json!(s);
    }
    v
}

/// The carrier of dms: the document, adopted channels with their rooms (it reads only
/// `dms:Channel` of them, and the task part), plain rooms, the reserved rooms and the accounts.
fn carrier(view: Value) -> Fake {
    let mut task_channel = channel("c-task", "r-task", None);
    task_channel["types"] = json!([{ "type": "tasks:Task" }, { "type": "dms:Channel" }]);
    let mut f = Fake::new(view)
        .with("c-demo", channel("c-demo", "r-demo", None))
        .with("r-demo", room("r-demo", json!({ "channel": ["c-demo"] })))
        .with("c-other", channel("c-other", "r-other", None))
        .with("r-other", room("r-other", json!({ "channel": ["c-other"] })))
        .with("c-task", task_channel)
        .with("r-task", room("r-task", json!({ "channel": ["c-task"] })))
        .with("r-conf", room("r-conf", json!({})))
        .with("r-a", room("r-a", json!({})))
        .with("r-work", room("r-work", json!({})))
        .with("r-nobody", room("r-nobody", json!({})))
        .with(DEMO, account(DEMO, "demo:system"))
        .with(OTHER, account(OTHER, "other:system"))
        .with(TASKS, account(TASKS, "tasks:system"))
        .with(
            PERSON,
            json!({ "id": PERSON, "types": [{ "type": "base:PersonAccount" }], "references": {} }),
        );
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

/// A caller as `me` that reads the document and the channels with the types of their modules, with
/// the type rights `rights` (`art@type`, checked in its orders as the kernel does).
fn caller(me: &str, rights: &[&str]) -> Fake {
    let mut f = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }] }))
        .with(
            "c-demo",
            json!({ "id": "c-demo", "types": [{ "type": "demo:DemoChannel" }, { "type": "dms:Channel" }] }),
        )
        .with(
            "c-other",
            json!({ "id": "c-other", "types": [{ "type": "other:OtherChannel" }, { "type": "dms:Channel" }] }),
        )
        .with(
            "c-task",
            json!({ "id": "c-task", "types": [{ "type": "tasks:Task" }, { "type": "dms:Channel" }] }),
        );
    f.me = me.into();
    f.rights = Some(rights.iter().map(|r| r.to_string()).collect());
    f.room_ids = ["r-demo", "r-other", "r-task", "r-conf", "r-a", "r-work", "r-nobody", "r-dms"]
        .map(String::from)
        .to_vec();
    f
}

/// The carrier of the module `demo` with `place` and `remove` on documents, but no clerk.
fn demo() -> Fake {
    caller(DEMO, &["place@dms:Document", "remove@dms:Document"])
}

fn err(e: &str) -> Value {
    serde_json::from_str(e).unwrap()
}

fn release(c: &Fake, s: &Fake, p: Value) -> Result<Value, String> {
    atomically(&[c, s], || release_from_channel(c, s, &p))
}

fn ret(c: &Fake, s: &Fake, p: Value) -> Result<Value, String> {
    atomically(&[c, s], || return_to_channel(c, s, &p))
}

fn back(channel: &str, from: &str) -> Value {
    json!({ "id": ID, "channel": channel, "from": from })
}

/// A document released while its channel's move is under way: its own placements in the rooms of
/// the earlier moves (`formerRooms`) end with the release, as the carrier and in the same order;
/// not in the room the caller puts it in.
#[test]
fn a_release_during_a_move_leaves_the_old_rooms_too() {
    let mut s = carrier(doc(&["r-demo", "r-a", "r-old"], Some("c-demo")));
    s.views.insert("r-old".into(), room("r-old", json!({})));
    s.views.get_mut("c-demo").unwrap()["parts"][0]["attributes"]["formerRooms"] = json!(["r-a", "r-old", "r-gone"]);
    let c = demo();
    release(&c, &s, json!({ "id": ID, "room": "r-old" })).unwrap();
    assert!(c.ops().is_empty(), "the document lies in r-old already");
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "remove", "id": ID, "room": "r-demo" }),
            json!({ "op": "remove", "id": ID, "room": "r-a" }),
            json!({ "op": "unlink", "id": ID, "end": "channel", "target": "c-demo" }),
            json!({ "op": "link", "reference": "dms:Channel.channelReleased", "from": "c-demo", "to": ID }),
        ]
    );
}

/// The module's carrier places the document in the confidential room in its own identity (no
/// clerk there); the carrier of dms takes it out of the channel's room, ends `channel` and marks it
/// at the channel's `channelReleased`. Returning links it again, ends that link and takes it out of
/// the room.
#[test]
fn a_document_leaves_its_channel_and_comes_back() {
    let s = carrier(doc(&["r-demo"], Some("c-demo")));
    let c = demo();
    let out = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "channel": "c-demo", "room": "r-conf" }));
    assert_eq!(c.ops(), vec![json!({ "op": "place", "id": ID, "room": "r-conf" })]);
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "remove", "id": ID, "room": "r-demo" }),
            json!({ "op": "unlink", "id": ID, "end": "channel", "target": "c-demo" }),
            json!({ "op": "link", "reference": "dms:Channel.channelReleased", "from": "c-demo", "to": ID }),
        ]
    );
    // each end that takes one target is free when it is linked (the earlier link ends first)
    let carriers = [CARRIER_ACCOUNT.to_string()];
    super::fake::guard_links(&s, &carriers, &s.views, &s.ops()).unwrap();

    let s = carrier(released(&["r-conf"], "c-demo"));
    let c = demo();
    let out = ret(&c, &s, back("c-demo", "r-conf")).unwrap();
    assert_eq!(out, json!({ "id": ID, "channel": "c-demo" }));
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "place", "id": ID, "room": "r-demo" }),
            json!({ "op": "unlink", "id": "c-demo", "end": "channelReleased", "target": ID }),
            json!({ "op": "link", "reference": "dms:Document.channel", "from": ID, "to": "c-demo" }),
        ]
    );
    super::fake::guard_links(&s, &carriers, &s.views, &s.ops()).unwrap();
    assert_eq!(c.ops(), vec![json!({ "op": "remove", "id": ID, "room": "r-conf" })]);
}

/// With the rooms tracked as the kernel tracks them, the order of the writes holds: release places
/// before it removes, return places in the channel's room before the caller removes `from`, so
/// neither meets `object.last_room`. One host plays both identities, so that both see the rooms.
#[test]
fn the_rooms_change_in_an_order_that_never_empties_them() {
    let mut f = carrier(released(&["r-conf"], "c-demo"));
    f.views.insert(
        "c-demo".into(),
        json!({ "id": "c-demo", "types": [{ "type": "demo:DemoChannel" }, { "type": "dms:Channel" }],
                "references": { "channelRoom": ["r-demo"] } }),
    );
    f.me = DEMO.into();
    f.track_rooms = true;
    atomically(&[&f], || return_to_channel(&f, &f, &back("c-demo", "r-conf"))).unwrap();
    assert_eq!(f.get(ID).unwrap()["rooms"], json!(["r-demo"]));

    let mut f = carrier(doc(&["r-demo"], Some("c-demo")));
    f.views.insert(
        "c-demo".into(),
        json!({ "id": "c-demo", "types": [{ "type": "demo:DemoChannel" }, { "type": "dms:Channel" }],
                "references": { "channelRoom": ["r-demo"] } }),
    );
    f.me = DEMO.into();
    f.track_rooms = true;
    atomically(&[&f], || release_from_channel(&f, &f, &json!({ "id": ID, "room": "r-conf" }))).unwrap();
    assert_eq!(f.get(ID).unwrap()["rooms"], json!(["r-conf"]));
}

/// The placement in the channel's room is removed only when the document has one of its own there:
/// the filing rule's placement ends with the link. A document in `room` already is not placed. A
/// view without `placements` is refused before anything is written.
#[test]
fn release_removes_only_an_own_placement_and_places_only_where_needed() {
    let mut v = doc(&["r-demo", "r-conf"], Some("c-demo"));
    v["placements"] = json!([{ "room": "r-demo", "origin": "rule" }, { "room": "r-conf", "origin": "own" }]);
    let s = carrier(v);
    let c = demo();
    release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    assert!(c.ops().is_empty(), "nothing to place");
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "unlink", "id": ID, "end": "channel", "target": "c-demo" }),
            json!({ "op": "link", "reference": "dms:Channel.channelReleased", "from": "c-demo", "to": ID }),
        ]
    );

    let mut v = doc(&["r-demo"], Some("c-demo"));
    v.as_object_mut().unwrap().remove("placements");
    let s = carrier(v);
    let c = demo();
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.no_placements", "{e}");
    assert_eq!(status_of("dms.no_placements"), 409);
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// Loose parts come along both ways, aligned with the rooms the document will have. The document
/// here is not frozen and carries loose parts as the module makes them for an archive at the
/// fourth level below its outermost archive; the test host takes the links as given and does not
/// check that level. Loose images exist only at frozen documents, which are not released, so none
/// are tested here.
#[test]
fn loose_parts_come_along() {
    let loose = |id: &str, rooms: &[&str]| {
        json!({ "id": id, "rooms": rooms, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Document" }],
                "parts": [{ "type": "dms:Document", "attributes": { "looseOf": ID } }], "references": { "containerOf": [ID] } })
    };
    let mut v = doc(&["r-demo"], Some("c-demo"));
    v["references"]["looseParts"] = json!(["lp", "lq"]);
    let s = carrier(v.clone())
        .with("lp", loose("lp", &["r-demo"]))
        .with("lq", loose("lq", &["r-demo"]));
    let mut c = demo();
    c.may_on = vec![("lp".into(), "write".into()), ("lq".into(), "write".into())];
    let out = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "channel": "c-demo", "room": "r-conf", "placed": 2, "removed": 2 })
    );
    let ops = s.ops();
    for o in ["lp", "lq"] {
        assert!(ops.contains(&json!({ "op": "place", "id": o, "room": "r-conf" })), "{ops:?}");
        assert!(ops.contains(&json!({ "op": "remove", "id": o, "room": "r-demo" })), "{ops:?}");
    }
    assert_eq!(s.orders.borrow().len(), 1, "one order of the carrier");
    // without the right to write a loose part: refused, nothing written
    let c = demo();
    let s = carrier(v).with("lp", loose("lp", &["r-demo"])).with("lq", loose("lq", &["r-demo"]));
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());

    // back: from the confidential room into the channel's room
    let mut v = released(&["r-conf"], "c-demo");
    v["references"]["looseParts"] = json!(["lp"]);
    let s = carrier(v).with("lp", loose("lp", &["r-conf"]));
    let mut c = demo();
    c.may_on = vec![("lp".into(), "write".into())];
    let out = ret(&c, &s, back("c-demo", "r-conf")).unwrap();
    assert_eq!(out, json!({ "id": ID, "channel": "c-demo", "placed": 1, "removed": 1 }));
    assert!(s.ops().contains(&json!({ "op": "place", "id": "lp", "room": "r-demo" })));
    assert!(s.ops().contains(&json!({ "op": "remove", "id": "lp", "room": "r-conf" })));
}

/// A frozen document takes no link or unlink of `channel`: neither released nor returned, before
/// anything is written. The test host refuses such a link as the kernel does.
#[test]
fn frozen_documents_stay_where_they_are() {
    let mut v = doc(&["r-demo"], Some("c-demo"));
    v["frozen"] = json!(true);
    let s = carrier(v);
    let c = demo();
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.frozen_in_channel", "{e}");
    assert_eq!(err(&e)["params"]["id"], ID);
    assert!(err(&e)["hint"].as_str().unwrap().contains("before it is frozen"));
    assert_eq!(status_of("dms.frozen_in_channel"), 409);
    assert!(s.ops().is_empty() && c.ops().is_empty());
    let e = atomically(&[&s], || {
        s.order(&json!([{ "op": "unlink", "id": ID, "end": "channel", "target": "c-demo" }]))
    })
    .unwrap_err();
    assert_eq!(err(&e)["error_id"], "object.frozen", "{e}");

    let mut v = released(&["r-conf"], "c-demo");
    v["frozen"] = json!(true);
    let s = carrier(v);
    let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.frozen_in_channel", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// Only the carrier of the module whose type sits on the channel: a person, the carrier of dms
/// itself, the carrier of a module whose type is not on the channel, and the carrier of `tasks`
/// at a channel that carries only a task part are refused before anything is written.
#[test]
fn only_the_carrier_of_the_channels_module_calls() {
    let all = ["place@dms:Document", "remove@dms:Document"];
    for me in [PERSON, CARRIER_ACCOUNT, OTHER, TASKS, "acct-unknown"] {
        let s = carrier(doc(&["r-demo"], Some("c-demo")));
        let c = caller(me, &all);
        let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
        assert_eq!(err(&e)["error_id"], "rights.denied", "{me}: {e}");
        assert_eq!(status_of("rights.denied"), 404);
        assert!(s.ops().is_empty() && c.ops().is_empty(), "{me}");
        let s = carrier(released(&["r-conf"], "c-demo"));
        let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
        assert_eq!(err(&e)["error_id"], "rights.denied", "{me}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty(), "{me}");
    }
    // the carrier of dms counts as no other module, even with its account read as a carrier
    let mut s = carrier(doc(&["r-demo"], Some("c-demo")));
    s.views.insert(CARRIER_ACCOUNT.into(), account(CARRIER_ACCOUNT, "dms:system"));
    let c = caller(CARRIER_ACCOUNT, &all);
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    // a task part names no owner: the carrier of tasks does not own a channel by it
    let c = caller(TASKS, &all);
    let s = carrier(doc(&["r-task"], Some("c-task")));
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(err(&e)["params"]["channel"] == "c-task", "{e}");
    let s = carrier(released(&["r-conf"], "c-task"));
    let e = ret(&c, &s, back("c-task", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// The rooms: a channel's room and the reserved rooms are refused as `room` and `from`; without
/// `place` in `room` (or `remove` in `from`) the kernel refuses the caller's own operation and the
/// whole call is taken back.
#[test]
fn rooms_are_checked() {
    for (room, id) in [
        ("r-other", "dms.reserved_room"),
        ("r-demo", "dms.reserved_room"),
        ("r-work", "dms.reserved_room"),
        ("r-nobody", "dms.reserved_room"),
        ("c-other", "dms.bad_params"),
    ] {
        let s = carrier(doc(&["r-demo"], Some("c-demo")));
        let c = demo();
        let e = release(&c, &s, json!({ "id": ID, "room": room })).unwrap_err();
        assert_eq!(err(&e)["error_id"], id, "{room}: {e}");
        assert_eq!(err(&e)["params"]["param"], "room", "{room}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty());
    }
    // no place in the room
    let s = carrier(doc(&["r-demo"], Some("c-demo")));
    let c = caller(DEMO, &["remove@dms:Document"]);
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert_eq!(err(&e)["params"]["art"], "place", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty(), "nothing stays");

    // back: from a channel's room, a reserved room, a room the document does not lie in
    for (from, id) in [
        ("r-other", "dms.reserved_room"),
        ("r-work", "dms.reserved_room"),
        ("r-a", "dms.bad_params"),
    ] {
        let s = carrier(released(&["r-conf", "r-other", "r-work"], "c-demo"));
        let c = demo();
        let e = ret(&c, &s, back("c-demo", from)).unwrap_err();
        assert_eq!(err(&e)["error_id"], id, "{from}: {e}");
        assert_eq!(err(&e)["params"]["param"], "from", "{from}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty());
    }
    // no remove in `from`: the carrier's link and placement are taken back with it
    let s = carrier(released(&["r-conf"], "c-demo"));
    let c = caller(DEMO, &["place@dms:Document"]);
    let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert_eq!(err(&e)["params"]["art"], "remove", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty(), "nothing stays");
}

/// `dms.not_in_channel` for a document without a channel, also for a second release;
/// `dms.in_channel` for a return of a document still in a channel; `dms.not_released` for a return
/// without `releasedFrom` or to another channel than it names; a return to the channel of another
/// module is refused; a retired channel takes nothing back, a paused one does; a channel without a
/// room is refused on release.
#[test]
fn the_state_of_the_document_and_the_channel() {
    let s = carrier(doc(&["r-conf"], None));
    let c = demo();
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_in_channel", "{e}");
    assert_eq!(err(&e)["params"]["id"], ID);
    assert_eq!(status_of("dms.not_in_channel"), 409);

    // a second release after the first answers not_in_channel
    let mut s = carrier(doc(&["r-demo"], Some("c-demo")));
    let mut c2 = demo();
    s.share_live(&mut c2);
    // the caller reads its own type at the channel in the shared state as well
    let mut seen = c2.views["c-demo"].clone();
    seen["references"] = json!({ "channelRoom": ["r-demo"] });
    s.state.borrow_mut().insert("c-demo".into(), seen);
    release(&c2, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    let e = release(&c2, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_in_channel", "{e}");

    let s = carrier(doc(&["r-demo"], Some("c-demo")));
    let e = ret(&c, &s, back("c-demo", "r-demo")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.in_channel", "{e}");
    assert_eq!(err(&e)["params"]["channel"], "c-demo");
    assert_eq!(status_of("dms.in_channel"), 409);

    // never released, or released from another channel (named when the caller reads it)
    let s = carrier(doc(&["r-conf"], None));
    let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_released", "{e}");
    assert_eq!(err(&e)["params"]["id"], ID);
    assert!(err(&e)["params"].get("channel").is_none(), "{e}");
    assert_eq!(status_of("dms.not_released"), 409);
    let s = carrier(released(&["r-conf"], "c-other"));
    let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_released", "{e}");
    assert_eq!(err(&e)["params"]["channel"], "c-other");
    let s = carrier(released(&["r-conf"], "c-hidden"));
    let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
    assert!(err(&e)["params"].get("channel").is_none(), "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());

    // the channel of the module other, as the carrier of demo
    let s = carrier(released(&["r-conf"], "c-other"));
    let e = ret(&c, &s, back("c-other", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
    // a document of the module other's channel is not released by demo
    let s = carrier(doc(&["r-other"], Some("c-other")));
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());

    // a retired channel takes nothing back; a paused one does
    let mut s = carrier(released(&["r-conf"], "c-demo"));
    s.views.insert("c-demo".into(), channel("c-demo", "r-demo", Some("retired")));
    let e = ret(&c, &s, back("c-demo", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.channel_retired", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
    let mut s = carrier(released(&["r-conf"], "c-demo"));
    s.views.insert("c-demo".into(), channel("c-demo", "r-demo", Some("paused")));
    ret(&c, &s, back("c-demo", "r-conf")).unwrap();

    // a channel whose room cannot be read: refused before anything is written
    let mut s = carrier(doc(&["r-demo"], Some("c-demo")));
    s.views.insert(
        "c-demo".into(),
        json!({ "id": "c-demo", "types": [{ "type": "dms:Channel" }], "references": {} }),
    );
    let c = demo();
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.bad_channel", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// An id the caller cannot read answers as in `file` (the kernel's error); an object that is no
/// document is refused; a part follows its whole.
#[test]
fn the_document_is_checked_as_file_does() {
    let s = carrier(doc(&["r-demo"], Some("c-demo")));
    let mut c = demo();
    c.views.remove(ID);
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "object.not_found", "{e}");
    let s = carrier(json!({ "id": ID, "rooms": ["r-demo"], "types": [{ "type": "dms:Image" }], "references": { "channel": ["c-demo"] } }));
    let e = release(&demo(), &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_a_document", "{e}");
    let mut v = doc(&["r-demo"], Some("c-demo"));
    v["references"]["container"] = json!(["arch"]);
    let s = carrier(v);
    let e = release(&demo(), &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.part_follows_whole", "{e}");
    let e = release(&demo(), &carrier(doc(&["r-demo"], Some("c-demo"))), json!({ "id": ID })).unwrap_err();
    assert_eq!(err(&e)["params"]["param"], "room", "{e}");
}

/// The carriers of dms pass the guard on `dms:Document.channel` and on
/// `dms:Channel.channelReleased` (at the channel's end and at the document's), which the two
/// operations write as the carrier `system`; anyone else who can see the object is refused.
#[test]
fn the_guard_keeps_both_links_to_the_carriers() {
    let s = carrier(doc(&["r-demo"], None));
    let carriers = [CARRIER_ACCOUNT.to_string()];
    let mut other = demo();
    other.may_on = vec![
        (ID.into(), "read@dms:Document".into()),
        ("c-demo".into(), "read@dms:Channel".into()),
    ];
    for (reference, type_, id, at) in [
        ("dms:Document.channel", "dms:Document", ID, "c-demo"),
        ("dms:Channel.channelReleased", "dms:Document", ID, "c-demo"),
        ("dms:Channel.channelReleased", "dms:Channel", "c-demo", ID),
    ] {
        for on in ["link", "unlink"] {
            let p = json!({ "on": on, "type": type_, "id": id, "other": at, "reference": reference, "op": {} });
            assert_eq!(crate::guard_channel(&s, &s, &carriers, &p).unwrap(), json!({}));
            let e = crate::guard_channel(&other, &s, &carriers, &p).unwrap_err();
            assert_eq!(err(&e)["error_id"], "dms.channel_managed", "{reference}: {e}");
        }
    }
    let e = crate::guard_channel(
        &other,
        &s,
        &carriers,
        &json!({ "on": "link", "type": "dms:Channel", "id": "c-demo", "reference": "dms:Channel.channelReleased", "op": {} }),
    )
    .unwrap_err();
    assert_eq!(err(&e)["params"]["what"], "channelReleased", "{e}");
}

/// One channel holds any number of released documents: the link is held by the channel, and its
/// opposite end (the document's `releasedFrom`) is the one bounded to one channel. A second
/// release from the same channel links the channel to the second document.
#[test]
fn a_channel_releases_two_documents() {
    const ID2: &str = "00000000-0000-0000-0000-000000000002";
    let mut second = doc(&["r-demo"], Some("c-demo"));
    second["id"] = json!(ID2);
    let s = carrier(doc(&["r-demo"], Some("c-demo"))).with(ID2, second);
    let mut c = demo();
    c.views
        .insert(ID2.into(), json!({ "id": ID2, "types": [{ "type": "dms:Document" }] }));
    release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    release(&c, &s, json!({ "id": ID2, "room": "r-conf" })).unwrap();
    let links: Vec<Value> = s.ops().into_iter().filter(|o| o["op"] == "link").collect();
    assert_eq!(
        links,
        vec![
            json!({ "op": "link", "reference": "dms:Channel.channelReleased", "from": "c-demo", "to": ID }),
            json!({ "op": "link", "reference": "dms:Channel.channelReleased", "from": "c-demo", "to": ID2 }),
        ]
    );
    // the declaration: held by the channel, at most one channel at the document's end
    let types = include_str!("../../../../i3cm/types/documents.ts");
    assert!(types.contains(r#"channelReleased!: Ref<Document, "releasedFrom", "0..1">[];"#));
    assert!(!types.contains("releasedFrom?: Ref<"));
}

/// A type of the caller's module that the channel carries only as implied (brought by another of
/// its types) names no owner.
#[test]
fn an_implied_type_names_no_owner() {
    let s = carrier(doc(&["r-demo"], Some("c-demo")));
    let mut c = demo();
    c.views.insert(
        "c-demo".into(),
        json!({ "id": "c-demo", "types": [{ "type": "demo:DemoChannel", "implied": true }, { "type": "dms:Channel" }] }),
    );
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

#[test]
fn a_type_attached_to_a_channel_of_dms_names_no_owner() {
    // a channel made by createChannel: its room lies below the module room; a module that
    // attached its own type to it does not own it
    let mut s = carrier(doc(&["r-made"], Some("c-made")))
        .with("c-made", channel("c-made", "r-made", None))
        .with("r-made", room("r-made", json!({ "channel": ["c-made"], "parent": ["r-dms"] })));
    s.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    let mut c = demo();
    c.views.insert(
        "c-made".into(),
        json!({ "id": "c-made", "types": [{ "type": "demo:DemoChannel" }, { "type": "dms:Channel" }] }),
    );
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
    let s = carrier(doc(&["r-conf"], None))
        .with("c-made", channel("c-made", "r-made", None))
        .with("r-made", room("r-made", json!({ "channel": ["c-made"], "parent": ["r-dms"] })));
    let e = ret(&c, &s, back("c-made", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// A document linked again to a channel by other means while a release link of an earlier release
/// is left: the release ends that link before it links the new one, so the document's end
/// `releasedFrom` is free when it is linked.
#[test]
fn a_release_ends_an_earlier_release_link_first() {
    let mut v = doc(&["r-demo"], Some("c-demo"));
    v["references"]["releasedFrom"] = json!(["c-other"]);
    let s = carrier(v);
    release(&demo(), &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    let ops = s.ops();
    let unlink = ops
        .iter()
        .position(|o| *o == json!({ "op": "unlink", "id": "c-other", "end": "channelReleased", "target": ID }))
        .expect("the earlier link ends");
    let link = ops.iter().position(|o| o["reference"] == "dms:Channel.channelReleased").unwrap();
    assert!(unlink < link, "{ops:?}");
    let carriers = [CARRIER_ACCOUNT.to_string()];
    super::fake::guard_links(&s, &carriers, &s.views, &ops).unwrap();
}

/// A document that lists two channels, or two channels it was released from (a second link
/// standing inside an order), is neither released nor returned: nothing is written.
#[test]
fn two_targets_are_neither_released_nor_returned() {
    let mut v = doc(&["r-demo"], Some("c-demo"));
    v["references"]["channel"] = json!(["c-demo", "c-other"]);
    let s = carrier(v);
    let e = release(&demo(), &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.channel_managed", "{e}");
    assert!(s.orders.borrow().is_empty());
    let mut v = released(&["r-conf"], "c-demo");
    v["references"]["releasedFrom"] = json!(["c-demo", "c-other"]);
    let s = carrier(v);
    let e = ret(&demo(), &s, back("c-demo", "r-conf")).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_released", "{e}");
    assert!(s.orders.borrow().is_empty());
}
