use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID, atomically};
use crate::{release_from_channel, return_to_channel, status_of};

/// The carrier account of the module that adopted the channel `c-post`.
const POST: &str = "acct-post";
/// The carrier account of another module, whose type sits on `c-mail`.
const MAIL: &str = "acct-mail";
const PERSON: &str = "acct-person";

fn room(id: &str, refs: Value) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

fn account(id: &str, key: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
            "parts": [{ "type": "base:Registered", "attributes": { "key": key } }], "references": {} })
}

/// A document in `rooms`, linked to `channel` when given.
fn doc(rooms: &[&str], channel: Option<&str>) -> Value {
    let mut refs = json!({});
    if let Some(c) = channel {
        refs["channel"] = json!([c]);
    }
    json!({ "id": ID, "rooms": rooms, "types": [{ "type": "dms:Document" }], "references": refs })
}

/// The carrier of dms: the document, two adopted channels with their rooms (it reads only
/// `dms:Channel` of them), plain rooms, the reserved rooms and the accounts.
fn carrier(view: Value) -> Fake {
    let mut f = Fake::new(view)
        .with(
            "c-post",
            json!({ "id": "c-post", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": ["r-post"] } }),
        )
        .with("r-post", room("r-post", json!({ "channel": ["c-post"] })))
        .with(
            "c-mail",
            json!({ "id": "c-mail", "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": ["r-mail"] } }),
        )
        .with("r-mail", room("r-mail", json!({ "channel": ["c-mail"] })))
        .with("r-conf", room("r-conf", json!({})))
        .with("r-a", room("r-a", json!({})))
        .with("r-work", room("r-work", json!({})))
        .with("r-nobody", room("r-nobody", json!({})))
        .with(POST, account(POST, "post:system"))
        .with(MAIL, account(MAIL, "mail:system"))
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
            "c-post",
            json!({ "id": "c-post", "types": [{ "type": "post:PostChannel" }, { "type": "dms:Channel" }] }),
        )
        .with(
            "c-mail",
            json!({ "id": "c-mail", "types": [{ "type": "mail:Mailbox" }, { "type": "dms:Channel" }] }),
        );
    f.me = me.into();
    f.rights = Some(rights.iter().map(|r| r.to_string()).collect());
    f.room_ids = ["r-post", "r-mail", "r-conf", "r-a", "r-work", "r-nobody", "r-dms"]
        .map(String::from)
        .to_vec();
    f
}

/// The carrier of the module `post` with `place` and `remove` on documents, but no clerk.
fn post() -> Fake {
    caller(POST, &["place@dms:Document", "remove@dms:Document"])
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

/// The module's carrier places the document in the confidential room in its own identity (no
/// clerk there, `create@dms:Binder` is never asked); the carrier of dms takes it out of the
/// channel's room and ends `channel`. Returning links it again and takes it out of the room.
#[test]
fn a_document_leaves_its_channel_and_comes_back() {
    let s = carrier(doc(&["r-post"], Some("c-post")));
    let c = post();
    let out = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "channel": "c-post", "room": "r-conf" }));
    assert_eq!(c.ops(), vec![json!({ "op": "place", "id": ID, "room": "r-conf" })]);
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "remove", "id": ID, "room": "r-post" }),
            json!({ "op": "unlink", "id": ID, "end": "channel", "target": "c-post" }),
        ]
    );

    let s = carrier(doc(&["r-conf"], None));
    let c = post();
    let out = ret(&c, &s, json!({ "id": ID, "channel": "c-post", "from": "r-conf" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "channel": "c-post" }));
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "place", "id": ID, "room": "r-post" }),
            json!({ "op": "link", "reference": "dms:Document.channel", "from": ID, "to": "c-post" }),
        ]
    );
    assert_eq!(c.ops(), vec![json!({ "op": "remove", "id": ID, "room": "r-conf" })]);
}

/// The placement in the channel's room is removed only when the document has one of its own there:
/// the filing rule's placement ends with the link. A document in `room` already is not placed.
#[test]
fn release_removes_only_an_own_placement_and_places_only_where_needed() {
    let mut v = doc(&["r-post", "r-conf"], Some("c-post"));
    v["placements"] = json!([{ "room": "r-post", "origin": "rule" }, { "room": "r-conf", "origin": "own" }]);
    let s = carrier(v);
    let c = post();
    release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    assert!(c.ops().is_empty(), "nothing to place");
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unlink", "id": ID, "end": "channel", "target": "c-post" })]
    );
}

/// Loose images and parts come along both ways, aligned with the rooms the document will have.
#[test]
fn loose_images_and_parts_come_along() {
    let loose = |id: &str, kind: &str, rooms: &[&str]| {
        let (t, end) = if kind == "image" {
            ("dms:Image", "of")
        } else {
            ("dms:Document", "containerOf")
        };
        json!({ "id": id, "rooms": rooms, "created_by": CARRIER_ACCOUNT, "types": [{ "type": t }],
                "parts": [{ "type": t, "attributes": { "looseOf": ID } }], "references": { end: [ID] } })
    };
    let mut v = doc(&["r-post"], Some("c-post"));
    v["frozen"] = json!(true);
    v["references"]["looseImages"] = json!(["li"]);
    v["references"]["looseParts"] = json!(["lp"]);
    let s = carrier(v)
        .with("li", loose("li", "image", &["r-post"]))
        .with("lp", loose("lp", "part", &["r-post"]));
    let mut c = post();
    c.may_on = vec![("li".into(), "write".into()), ("lp".into(), "write".into())];
    let out = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "channel": "c-post", "room": "r-conf", "placed": 2, "removed": 2 })
    );
    let ops = s.ops();
    for o in ["li", "lp"] {
        assert!(ops.contains(&json!({ "op": "place", "id": o, "room": "r-conf" })), "{ops:?}");
        assert!(ops.contains(&json!({ "op": "remove", "id": o, "room": "r-post" })), "{ops:?}");
    }
    assert_eq!(s.orders.borrow().len(), 1, "one order of the carrier");
    // without the right to write a loose object: refused, nothing written
    let c = post();
    let s2 = carrier(s.views[ID].clone())
        .with("li", loose("li", "image", &["r-post"]))
        .with("lp", loose("lp", "part", &["r-post"]));
    let e = release(&c, &s2, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s2.ops().is_empty() && c.ops().is_empty());

    // back: from the confidential room into the channel's room
    let mut v = doc(&["r-conf"], None);
    v["frozen"] = json!(true);
    v["references"]["looseParts"] = json!(["lp"]);
    let s = carrier(v).with("lp", loose("lp", "part", &["r-conf"]));
    let mut c = post();
    c.may_on = vec![("lp".into(), "write".into())];
    let out = ret(&c, &s, json!({ "id": ID, "channel": "c-post", "from": "r-conf" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "channel": "c-post", "placed": 1, "removed": 1 }));
    assert!(s.ops().contains(&json!({ "op": "place", "id": "lp", "room": "r-post" })));
    assert!(s.ops().contains(&json!({ "op": "remove", "id": "lp", "room": "r-conf" })));
}

/// Only the carrier of the module whose type sits on the channel: a person, the carrier of dms
/// itself and the carrier of a module whose type is not on the channel are refused before anything
/// is written.
#[test]
fn only_the_carrier_of_the_channels_module_calls() {
    let all = ["place@dms:Document", "remove@dms:Document"];
    for me in [PERSON, CARRIER_ACCOUNT, MAIL, "acct-unknown"] {
        let s = carrier(doc(&["r-post"], Some("c-post")));
        let c = caller(me, &all);
        let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
        assert_eq!(err(&e)["error_id"], "rights.denied", "{me}: {e}");
        assert_eq!(status_of("rights.denied"), 404);
        assert!(s.ops().is_empty() && c.ops().is_empty(), "{me}");
        let s = carrier(doc(&["r-conf"], None));
        let e = ret(&c, &s, json!({ "id": ID, "channel": "c-post", "from": "r-conf" })).unwrap_err();
        assert_eq!(err(&e)["error_id"], "rights.denied", "{me}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty(), "{me}");
    }
    // the carrier of dms counts as no other module, even with its account read as a carrier
    let mut s = carrier(doc(&["r-post"], Some("c-post")));
    s.views.insert(CARRIER_ACCOUNT.into(), account(CARRIER_ACCOUNT, "dms:system"));
    let c = caller(CARRIER_ACCOUNT, &all);
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
}

/// The rooms: a channel's room and the reserved rooms are refused as `room` and `from`; without
/// `place` in `room` (or `remove` in `from`) the kernel refuses the caller's own operation and the
/// whole call is taken back.
#[test]
fn rooms_are_checked() {
    for (room, id) in [
        ("r-mail", "dms.reserved_room"),
        ("r-post", "dms.reserved_room"),
        ("r-work", "dms.reserved_room"),
        ("r-nobody", "dms.reserved_room"),
        ("c-mail", "dms.bad_params"),
    ] {
        let s = carrier(doc(&["r-post"], Some("c-post")));
        let c = post();
        let e = release(&c, &s, json!({ "id": ID, "room": room })).unwrap_err();
        assert_eq!(err(&e)["error_id"], id, "{room}: {e}");
        assert_eq!(err(&e)["params"]["param"], "room", "{room}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty());
    }
    // no place in the room
    let s = carrier(doc(&["r-post"], Some("c-post")));
    let c = caller(POST, &["remove@dms:Document"]);
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert_eq!(err(&e)["params"]["art"], "place", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty(), "nothing stays");

    // back: from a channel's room, a reserved room, a room the document does not lie in
    for (from, id) in [
        ("r-mail", "dms.reserved_room"),
        ("r-work", "dms.reserved_room"),
        ("r-a", "dms.bad_params"),
    ] {
        let s = carrier(doc(&["r-conf", "r-mail", "r-work"], None));
        let c = post();
        let e = ret(&c, &s, json!({ "id": ID, "channel": "c-post", "from": from })).unwrap_err();
        assert_eq!(err(&e)["error_id"], id, "{from}: {e}");
        assert_eq!(err(&e)["params"]["param"], "from", "{from}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty());
    }
    // no remove in `from`: the carrier's link and placement are taken back with it
    let s = carrier(doc(&["r-conf"], None));
    let c = caller(POST, &["place@dms:Document"]);
    let e = ret(&c, &s, json!({ "id": ID, "channel": "c-post", "from": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert_eq!(err(&e)["params"]["art"], "remove", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty(), "nothing stays");
}

/// `dms.not_in_channel` for a document without a channel, also for a second release;
/// `dms.in_channel` for a return of a document still in a channel; a return to the channel of
/// another module is refused, as one to an object that is no channel.
#[test]
fn the_state_of_the_document_and_the_channel() {
    let s = carrier(doc(&["r-conf"], None));
    let c = post();
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_in_channel", "{e}");
    assert_eq!(err(&e)["params"]["id"], ID);
    assert_eq!(status_of("dms.not_in_channel"), 409);

    // a second release after the first answers not_in_channel
    let mut s = carrier(doc(&["r-post"], Some("c-post")));
    let mut c2 = post();
    s.share_live(&mut c2);
    // the caller reads its own type at the channel in the shared state as well
    let mut seen = c2.views["c-post"].clone();
    seen["references"] = json!({ "channelRoom": ["r-post"] });
    s.state.borrow_mut().insert("c-post".into(), seen);
    release(&c2, &s, json!({ "id": ID, "room": "r-conf" })).unwrap();
    let e = release(&c2, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_in_channel", "{e}");

    let s = carrier(doc(&["r-post"], Some("c-post")));
    let e = ret(&c, &s, json!({ "id": ID, "channel": "c-post", "from": "r-post" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.in_channel", "{e}");
    assert_eq!(err(&e)["params"]["channel"], "c-post");
    assert_eq!(status_of("dms.in_channel"), 409);

    // the channel of the mail module, as the carrier of post
    let s = carrier(doc(&["r-conf"], None));
    let e = ret(&c, &s, json!({ "id": ID, "channel": "c-mail", "from": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
    // a document of the mail module's channel is not released by post
    let s = carrier(doc(&["r-mail"], Some("c-mail")));
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// An id the caller cannot read answers as in `file` (the kernel's error); an object that is no
/// document is refused; a part follows its whole.
#[test]
fn the_document_is_checked_as_file_does() {
    let s = carrier(doc(&["r-post"], Some("c-post")));
    let mut c = post();
    c.views.remove(ID);
    let e = release(&c, &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "object.not_found", "{e}");
    let s = carrier(json!({ "id": ID, "rooms": ["r-post"], "types": [{ "type": "dms:Image" }], "references": { "channel": ["c-post"] } }));
    let e = release(&post(), &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.not_a_document", "{e}");
    let mut v = doc(&["r-post"], Some("c-post"));
    v["references"]["container"] = json!(["arch"]);
    let s = carrier(v);
    let e = release(&post(), &s, json!({ "id": ID, "room": "r-conf" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.part_follows_whole", "{e}");
    let e = release(&post(), &carrier(doc(&["r-post"], Some("c-post"))), json!({ "id": ID })).unwrap_err();
    assert_eq!(err(&e)["params"]["param"], "room", "{e}");
}

/// The carriers of dms pass the guard on `dms:Document.channel`, which the two operations write as
/// the carrier `system`.
#[test]
fn the_guard_lets_the_carrier_through() {
    let s = carrier(doc(&["r-post"], Some("c-post")));
    let carriers = [CARRIER_ACCOUNT.to_string()];
    for on in ["link", "unlink"] {
        let p = json!({ "on": on, "id": ID, "reference": "dms:Document.channel", "op": {} });
        assert_eq!(crate::guard_channel(&s, &s, &carriers, &p).unwrap(), json!({}));
    }
}
