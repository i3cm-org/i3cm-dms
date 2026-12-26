//! The parts and images of a document leave the rooms it leaves with `file` with `from`,
//! `releaseFromChannel` and `returnToChannel` (since 0.7.0-alpha.21), and `alignRooms` goes on
//! with them.

use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID, atomically};
use crate::file::file;
use crate::{Host, align_rooms, release_from_channel, return_to_channel};

const CLERK: &str = "create@dms:Binder";
const DEMO: &str = "acct-demo";

fn room(id: &str, refs: Value) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

/// A follower with these placements (`(room, origin)`): a part (`dms:Document`), an image
/// (`dms:Image`) or, with `loose_of`, a loose object the carrier created.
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
    json!({ "id": id, "rooms": rooms, "placements": p, "types": [{ "type": t }], "created_by": CARRIER_ACCOUNT,
            "parts": [{ "type": t, "attributes": attrs }], "references": refs })
}

/// The document in `room` (a placement of its own), with the tree `addParts` and `render` leave
/// there: a part with a placement of its own beside the one through the document, with a part of
/// its own and a loose part of that one; a part only through the document; an image with a
/// placement of its own.
fn tree(room_: &str, doc_refs: Value) -> Vec<Value> {
    let own = [(room_, "own"), (room_, "whole")];
    let mut refs = doc_refs;
    refs["parts"] = json!(["p1", "p2"]);
    refs["images"] = json!(["i1"]);
    vec![
        json!({ "id": ID, "rooms": [room_], "placements": [{ "room": room_, "origin": "own" }],
                "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": {} }],
                "references": refs }),
        follower("p1", "dms:Document", &own, json!({ "container": [ID], "parts": ["p11"] }), None),
        follower("p2", "dms:Document", &[(room_, "whole")], json!({ "container": [ID] }), None),
        follower("i1", "dms:Image", &own, json!({ "document": [ID] }), None),
        follower(
            "p11",
            "dms:Document",
            &own,
            json!({ "container": ["p1"], "looseParts": ["q1"] }),
            None,
        ),
        follower(
            "q1",
            "dms:Document",
            &[(room_, "own")],
            json!({ "containerOf": ["p11"] }),
            Some("p11"),
        ),
    ]
}

/// The carrier with the tree, the rooms and the reserved rooms; it tracks rooms as the kernel does.
fn carrier(views: Vec<Value>) -> Fake {
    let mut f = Fake::default();
    for v in views {
        f.views.insert(v["id"].as_str().unwrap().into(), v);
    }
    for r in ["r-a", "r-c", "r-work", "r-nobody"] {
        f.views.insert(r.into(), room(r, json!({})));
    }
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f.track_rooms = true;
    f
}

/// A clerk in both rooms who may write the document.
fn clerk() -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = vec![
        ("r-a".into(), CLERK.into()),
        ("r-c".into(), CLERK.into()),
        (ID.into(), "write@dms:Document".into()),
    ];
    f.room_ids = ["r-a", "r-c", "r-dms"].map(String::from).to_vec();
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

fn movements(system: &Fake) -> Vec<Value> {
    system
        .ops()
        .into_iter()
        .filter(|o| o["op"] == "place" || o["op"] == "remove")
        .collect()
}

fn moved(id: &str, to: &str, from: &str) -> Vec<Value> {
    vec![
        json!({ "op": "place", "id": id, "room": to }),
        json!({ "op": "remove", "id": id, "room": from }),
    ]
}

/// `file` with `from` takes the parts and images with a placement of their own in `from` along,
/// at every level, in the same order as the move: each gets one in `room` first, then loses the
/// one in `from`; a loose part of a part is placed in the rooms the document will lie in and leaves
/// `from`; what lies there only through its whole is not touched. Without `from` nothing follows.
#[test]
fn file_with_from_takes_parts_and_images_along() {
    let system = carrier(tree("r-a", json!({})));
    let out = file(&clerk(), &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "rooms": ["r-c"], "followers": { "placed": 4, "removed": 4 } })
    );
    assert_eq!(system.orders.borrow().len(), 1, "one order");
    let mut want = vec![json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" })];
    for d in ["p1", "p11", "q1", "i1"] {
        want.extend(moved(d, "r-c", "r-a"));
    }
    assert_eq!(system.ops(), want);
    // every follower kept a room: the host refused no remove
    for d in ["p1", "p11", "q1", "i1"] {
        assert_eq!(system.get(d).unwrap()["rooms"], json!(["r-c"]), "{d}");
    }

    // placing in another room leaves nothing: no followers move
    let system = carrier(tree("r-a", json!({})));
    let out = file(&clerk(), &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-c"] }));
    assert_eq!(system.ops(), vec![json!({ "op": "place", "id": ID, "room": "r-c" })]);
}

/// A follower the module cannot move (another module's type, read in full through `all_types`)
/// stops the walk: none of the followers moves in that call, the answer says `left`, and the
/// document moves all the same.
#[test]
fn file_leaves_followers_it_cannot_move() {
    let mut views = tree("r-a", json!({}));
    views[4]["types"].as_array_mut().unwrap().push(json!({ "type": "archive:Hold" }));
    let system = carrier(views);
    let out = file(&clerk(), &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "rooms": ["r-c"], "followers": { "placed": 0, "removed": 0, "left": true } })
    );
    assert_eq!(system.ops(), vec![json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" })]);
}

/// More followers than one call's budget of 250 movements: `file` moves what fits and answers
/// `more` with `next` (`from`, `room`, `walk`); `alignRooms` with that `next`, for any reader of
/// the document, goes on from there without reading the followers done again, until through.
#[test]
fn file_goes_on_with_align_rooms() {
    let n = 200;
    let parts: Vec<String> = (0..n).map(|i| format!("p{i:03}")).collect();
    let mut views = vec![
        json!({ "id": ID, "rooms": ["r-a"], "placements": [{ "room": "r-a", "origin": "own" }],
                "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": {} }],
                "references": { "parts": parts } }),
    ];
    for p in &parts {
        views.push(follower(
            p,
            "dms:Document",
            &[("r-a", "own"), ("r-a", "whole")],
            json!({ "container": [ID] }),
            None,
        ));
    }
    let system = carrier(views);
    let out = file(&clerk(), &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(out["more"], true, "{out}");
    let next = out["next"].clone();
    assert_eq!(
        (next["id"].clone(), next["from"].clone(), next["room"].clone()),
        (json!(ID), json!(["r-a"]), json!("r-c")),
        "{out}"
    );
    assert_eq!(next["walk"], json!([[ID, 0, 125]]), "{out}");
    assert_eq!(out["followers"], json!({ "placed": 125, "removed": 125 }));
    system.orders.borrow_mut().clear();
    system.trace.borrow_mut().clear();
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &next).unwrap();
    assert_eq!(
        out,
        json!({ "placed": 0, "removed": 0, "followers": { "placed": 75, "removed": 75 } })
    );
    // the followers done before were not read again
    assert!(
        !system.trace.borrow().iter().any(|t| t == "get p000"),
        "{:?}",
        system.trace.borrow()
    );
    for p in &parts {
        assert_eq!(system.get(p).unwrap()["rooms"], json!(["r-c"]), "{p}");
    }
    // `from` and `walk` go with `id` only, `walk` with `from`
    let e = align_rooms(&reader, &system, &json!({ "ids": [ID], "from": ["r-a"] })).unwrap_err();
    assert!(e.contains("\"param\":\"id\""), "{e}");
    let e = align_rooms(&reader, &system, &json!({ "id": ID, "walk": [[ID, 0, 1]] })).unwrap_err();
    assert!(e.contains("\"param\":\"from\""), "{e}");
    let e = align_rooms(&reader, &system, &json!({ "id": ID, "from": ["r-a"], "walk": "x" })).unwrap_err();
    assert!(e.contains("\"param\":\"walk\""), "{e}");
}

/// `alignRooms` with `from` (an earlier call that did not get through): a room the document no
/// longer lies in is replaced by its first room; a room it still lies in is never left.
#[test]
fn align_rooms_with_from_leaves_only_rooms_the_document_left() {
    let mut views = tree("r-a", json!({}));
    // the document lies in r-c only now; its followers still in r-a
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    let system = carrier(views.clone());
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-gone" })).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 4, "removed": 4 }), "{out}");
    let mut want = vec![];
    for d in ["p1", "p11", "q1", "i1"] {
        want.extend(moved(d, "r-c", "r-a"));
    }
    assert_eq!(movements(&system), want);
    // a room the document lies in is not left
    views[0]["rooms"] = json!(["r-a", "r-c"]);
    let system = carrier(views);
    let out = align_rooms(&reader, &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }));
    assert!(system.ops().is_empty());
}

fn account(id: &str, key: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
            "parts": [{ "type": "base:Registered", "attributes": { "key": key } }], "references": {} })
}

/// The carrier with an adopted channel `c-demo` (room `r-demo`) and the tree in `room_`.
fn channel_carrier(room_: &str, doc_refs: Value) -> Fake {
    let mut f = carrier(tree(room_, doc_refs));
    f.views.insert(
        "c-demo".into(),
        json!({ "id": "c-demo", "types": [{ "type": "dms:Channel" }], "parts": [{ "type": "dms:Channel", "attributes": {} }],
                "references": { "channelRoom": ["r-demo"] } }),
    );
    f.views.insert("r-demo".into(), room("r-demo", json!({ "channel": ["c-demo"] })));
    f.views.insert("r-conf".into(), room("r-conf", json!({})));
    f.views.insert(DEMO.into(), account(DEMO, "demo:system"));
    // the caller's own operations go to its host: rooms are not tracked across the two
    f.track_rooms = false;
    f
}

/// The carrier of the module `demo` with `place` and `remove` on documents.
fn demo() -> Fake {
    let mut f = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }] })).with(
        "c-demo",
        json!({ "id": "c-demo", "types": [{ "type": "demo:DemoChannel" }, { "type": "dms:Channel" }] }),
    );
    f.me = DEMO.into();
    f.rights = Some(vec!["place@dms:Document".into(), "remove@dms:Document".into()]);
    f.room_ids = ["r-demo", "r-conf", "r-a", "r-c", "r-work", "r-nobody", "r-dms"]
        .map(String::from)
        .to_vec();
    f
}

/// `releaseFromChannel` takes the followers out of the channel's room into `room`, and
/// `returnToChannel` out of `from` into the channel's room, as the carrier `system`, in the same
/// order as the document's own operations of the carrier; the caller's own operation (place,
/// remove) stays the caller's alone.
#[test]
fn release_and_return_take_parts_and_images_along() {
    let s = channel_carrier("r-demo", json!({ "channel": ["c-demo"] }));
    let c = demo();
    let out = atomically(&[&c, &s], || release_from_channel(&c, &s, &json!({ "id": ID, "room": "r-conf" }))).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "channel": "c-demo", "room": "r-conf", "followers": { "placed": 4, "removed": 4 } })
    );
    assert_eq!(c.ops(), vec![json!({ "op": "place", "id": ID, "room": "r-conf" })]);
    let mut want = vec![];
    for d in ["p1", "p11", "q1", "i1"] {
        want.extend(moved(d, "r-conf", "r-demo"));
    }
    let followers: Vec<Value> = movements(&s).into_iter().filter(|o| o["id"] != ID).collect();
    assert_eq!(followers, want);

    let s = channel_carrier("r-conf", json!({ "releasedFrom": ["c-demo"] }));
    let c = demo();
    let out = atomically(&[&c, &s], || {
        return_to_channel(&c, &s, &json!({ "id": ID, "channel": "c-demo", "from": "r-conf" }))
    })
    .unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "channel": "c-demo", "followers": { "placed": 4, "removed": 4 } })
    );
    assert_eq!(c.ops(), vec![json!({ "op": "remove", "id": ID, "room": "r-conf" })]);
    let mut want = vec![];
    for d in ["p1", "p11", "q1", "i1"] {
        want.extend(moved(d, "r-demo", "r-conf"));
    }
    let followers: Vec<Value> = movements(&s).into_iter().filter(|o| o["id"] != ID).collect();
    assert_eq!(followers, want);
}
