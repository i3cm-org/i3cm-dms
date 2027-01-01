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
/// is passed over with everything below it; the rest moves with the document. The answer says
/// `left` and names the followers passed over that the caller may read; those the caller cannot
/// read are only counted as hidden. Once the foreign type is gone, `alignRooms {id, from, room}`
/// takes them along.
#[test]
fn file_leaves_followers_it_cannot_move() {
    let mut views = tree("r-a", json!({}));
    views[4]["types"].as_array_mut().unwrap().push(json!({ "type": "archive:Hold" }));
    let system = carrier(views.clone());
    let caller = clerk().with("p11", json!({ "id": "p11" }));
    let out = file(&caller, &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "rooms": ["r-c"], "followers": { "placed": 2, "removed": 2, "left": true,
                "skipped": ["p11"], "skippedCount": 1, "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } } })
    );
    let mut want = vec![json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" })];
    for d in ["p1", "i1"] {
        want.extend(moved(d, "r-c", "r-a"));
    }
    assert_eq!(system.ops(), want);
    for d in ["p11", "q1"] {
        assert_eq!(system.get(d).unwrap()["rooms"], json!(["r-a"]), "{d}");
    }

    // a caller who cannot read the follower learns only that some were passed over
    let system = carrier(views);
    let out = file(&clerk(), &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(
        out["followers"],
        json!({ "placed": 2, "removed": 2, "left": true, "skipped": [], "skippedCount": 0, "moreHidden": true, "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } })
    );

    // the foreign type gone: alignRooms with the same from and room takes the rest along (the
    // document and the followers moved before lie in r-c now)
    let mut views = tree("r-a", json!({}));
    let in_c = [("r-c", "own"), ("r-c", "whole")];
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    views[1] = follower("p1", "dms:Document", &in_c, json!({ "container": [ID], "parts": ["p11"] }), None);
    views[2] = follower("p2", "dms:Document", &[("r-c", "whole")], json!({ "container": [ID] }), None);
    views[3] = follower("i1", "dms:Image", &in_c, json!({ "document": [ID] }), None);
    let system = carrier(views);
    let out = align_rooms(&clerk(), &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 2, "removed": 2 }), "{out}");
    let mut want = vec![];
    for d in ["p11", "q1"] {
        want.extend(moved(d, "r-c", "r-a"));
    }
    assert_eq!(movements(&system), want);
}

/// A follower the module cannot move met in a continuation (`alignRooms` with the `walk` of
/// `file`) is passed over as in the first call; the rest of the walk moves.
#[test]
fn a_continuation_passes_over_followers_it_cannot_move() {
    let (system, parts) = many_parts(200);
    let mut stuck = system.get("p150").unwrap();
    stuck["types"].as_array_mut().unwrap().push(json!({ "type": "archive:Hold" }));
    let mut system = system;
    system.views.insert("p150".into(), stuck);
    let out = file(&clerk(), &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 125, "removed": 125 }), "{out}");
    let next = out["next"].clone();
    system.orders.borrow_mut().clear();
    let caller = clerk().with("p150", json!({ "id": "p150" }));
    let out = align_rooms(&caller, &system, &next).unwrap();
    assert_eq!(
        out,
        json!({ "placed": 0, "removed": 0, "followers": { "placed": 74, "removed": 74, "left": true,
                "skipped": ["p150"], "skippedCount": 1, "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } } })
    );
    for p in &parts {
        let want = if p == "p150" { json!(["r-a"]) } else { json!(["r-c"]) };
        assert_eq!(system.get(p).unwrap()["rooms"], want, "{p}");
    }
}

/// A `walk` that does not lead from the document along its ends (forged, or the objects changed)
/// starts again from the document; one that is no walk is refused before anything moves.
#[test]
fn a_forged_walk_starts_again_from_the_document() {
    let mut views = tree("r-a", json!({}));
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    for walk in [json!([["p2", 0, 0]]), json!([[ID, 0, 1], ["p2", 0, 0]]), json!([[ID, 0, 99]])] {
        let system = carrier(views.clone());
        let out = align_rooms(
            &clerk(),
            &system,
            &json!({ "id": ID, "from": ["r-a"], "room": "r-c", "walk": walk }),
        )
        .unwrap();
        assert_eq!(out["followers"], json!({ "placed": 4, "removed": 4 }), "{walk}: {out}");
    }
    for walk in [
        json!([]),
        json!([[ID, "0", 1]]),
        json!([[ID, 0]]),
        json!([["", 0, 0]]),
        json!([[ID, 99, 0]]),
    ] {
        let system = carrier(views.clone());
        let e = align_rooms(
            &clerk(),
            &system,
            &json!({ "id": ID, "from": ["r-a"], "room": "r-c", "walk": walk }),
        )
        .unwrap_err();
        assert!(e.contains("\"param\":\"walk\""), "{walk}: {e}");
        assert!(system.ops().is_empty());
    }
}

/// The carrier with a document in r-a and `n` parts with a placement of their own there.
fn many_parts(n: usize) -> (Fake, Vec<String>) {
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
    (carrier(views), parts)
}

/// More followers than one call's budget of 250 movements: `file` moves what fits and answers
/// `more` with `next` (`from`, `room`, `walk`); `alignRooms` with that `next`, for a clerk in the
/// rooms of `from`, goes on from there without reading the followers done again, until through. A
/// reader who is no clerk there is refused before anything moves.
#[test]
fn file_goes_on_with_align_rooms() {
    let (system, parts) = many_parts(200);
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
    // a reader of the document who is no clerk in r-a may not take the parts out of it
    let reader = Fake::new(json!({ "id": ID }));
    let e = align_rooms(&reader, &system, &next).unwrap_err();
    assert!(e.contains("rights.denied") && e.contains("\"at\":\"r-a\""), "{e}");
    assert!(system.orders.borrow().is_empty());
    // nor may a clerk in another room only
    let mut other = clerk();
    other.may_on.retain(|(r, _)| r != "r-a");
    let e = align_rooms(&other, &system, &next).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(system.orders.borrow().is_empty());
    // a room the carrier cannot read counts as no right
    let e = align_rooms(&clerk(), &system, &json!({ "id": ID, "from": ["r-gone"] })).unwrap_err();
    assert!(e.contains("rights.denied") && e.contains("r-gone"), "{e}");
    // a part as the document: its whole is what leaves rooms
    let e = align_rooms(
        &clerk().with("p000", json!({ "id": "p000" })),
        &system,
        &json!({ "id": "p000", "from": ["r-a"] }),
    )
    .unwrap_err();
    assert!(e.contains("dms.part_follows_whole"), "{e}");
    assert!(system.orders.borrow().is_empty());
    system.trace.borrow_mut().clear();
    let reader = clerk();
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
    let reader = clerk();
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

/// The `next` of `releaseFromChannel` goes on with `alignRooms` called by the carrier of the module
/// that owns the document's channel, which is no clerk in the rooms left: only in the channel's
/// room and its former rooms. Out of another room (the `from` of `returnToChannel` included) it
/// needs a clerk there; the carrier of a module that does not own the channel is refused.
#[test]
fn the_channel_module_goes_on_with_align_rooms() {
    // released: the document lies in r-conf and was released from the channel, its followers
    // still in the channel's room
    let mut s = channel_carrier("r-demo", json!({ "releasedFrom": ["c-demo"] }));
    let doc = s.views.get_mut(ID).unwrap();
    doc["rooms"] = json!(["r-conf"]);
    doc["placements"] = json!([{ "room": "r-conf", "origin": "own" }]);
    let next = json!({ "id": ID, "from": ["r-demo"], "room": "r-conf" });
    let e = align_rooms(&Fake::new(json!({ "id": ID })), &s, &next).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // the carrier of a module that does not own the channel
    s.views.insert("acct-other".into(), account("acct-other", "other:system"));
    let mut other = demo();
    other.me = "acct-other".into();
    let e = align_rooms(&other, &s, &next).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    // the owner, out of a room that is not the channel's
    let e = align_rooms(&demo(), &s, &json!({ "id": ID, "from": ["r-demo", "r-a"], "room": "r-conf" })).unwrap_err();
    assert!(e.contains("rights.denied") && e.contains("\"at\":\"r-a\""), "{e}");
    assert!(s.orders.borrow().is_empty());
    let out = align_rooms(&demo(), &s, &next).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 4, "removed": 4 }), "{out}");
    let mut want = vec![];
    for d in ["p1", "p11", "q1", "i1"] {
        want.extend(moved(d, "r-conf", "r-demo"));
    }
    assert_eq!(movements(&s), want);

    // a former room of the channel (a move under way) is the owner's as well
    let mut s = channel_carrier("r-a", json!({ "releasedFrom": ["c-demo"] }));
    s.views.get_mut("c-demo").unwrap()["parts"][0]["attributes"]["formerRooms"] = json!(["r-a"]);
    let doc = s.views.get_mut(ID).unwrap();
    doc["rooms"] = json!(["r-conf"]);
    doc["placements"] = json!([{ "room": "r-conf", "origin": "own" }]);
    let out = align_rooms(&demo(), &s, &json!({ "id": ID, "from": ["r-a"], "room": "r-conf" })).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 4, "removed": 4 }), "{out}");

    // returned: the document lies in the channel's room, its followers still in r-conf; the room
    // left is no room of the channel, so a clerk there goes on
    let mut s = channel_carrier("r-conf", json!({ "channel": ["c-demo"] }));
    let doc = s.views.get_mut(ID).unwrap();
    doc["rooms"] = json!(["r-demo"]);
    doc["placements"] = json!([{ "room": "r-demo", "origin": "own" }]);
    let next = json!({ "id": ID, "from": ["r-conf"], "room": "r-demo" });
    let e = align_rooms(&demo(), &s, &next).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(s.orders.borrow().is_empty());
    let mut clerk_conf = clerk();
    clerk_conf.may_on.push(("r-conf".into(), CLERK.into()));
    clerk_conf.room_ids.push("r-conf".into());
    let out = align_rooms(&clerk_conf, &s, &next).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 4, "removed": 4 }), "{out}");
}

/// Without rights in the rooms of `from` the caller learns nothing of the document's types: the
/// rights are asked before the document is checked.
#[test]
fn align_rooms_asks_rights_before_types() {
    let mut views = tree("r-a", json!({}));
    views[0]["types"].as_array_mut().unwrap().push(json!({ "type": "archive:Hold" }));
    let system = carrier(views);
    let e = align_rooms(&Fake::new(json!({ "id": ID })), &system, &json!({ "id": ID, "from": ["r-a"] })).unwrap_err();
    assert!(e.contains("rights.denied") && !e.contains("archive:Hold"), "{e}");
    let e = align_rooms(&clerk(), &system, &json!({ "id": ID, "from": ["r-a"] })).unwrap_err();
    assert!(e.contains("dms.foreign_type"), "{e}");
}

/// The time budget of the followers counts from the start of the call: the clock is read before
/// anything else, and not again when the walk starts.
#[test]
fn the_followers_clock_starts_with_the_call() {
    let readings_before = |system: &Fake, first: &str| {
        let at = system.trace.borrow().iter().position(|t| t == first).expect("walked");
        let reads = system.clock_reads.borrow();
        assert_eq!(reads.first(), Some(&0), "read first");
        reads.iter().filter(|r| **r <= at).count()
    };
    let system = carrier(tree("r-a", json!({})));
    system.clock.set(Some(0));
    file(&clerk(), &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(readings_before(&system, "get p1"), 1);

    let mut views = tree("r-a", json!({}));
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    let system = carrier(views);
    system.clock.set(Some(0));
    align_rooms(&clerk(), &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap();
    assert_eq!(readings_before(&system, "get p1"), 1);

    let s = channel_carrier("r-demo", json!({ "channel": ["c-demo"] }));
    s.clock.set(Some(0));
    let c = demo();
    atomically(&[&c, &s], || release_from_channel(&c, &s, &json!({ "id": ID, "room": "r-conf" }))).unwrap();
    assert_eq!(readings_before(&s, "get p1"), 1);

    let s = channel_carrier("r-conf", json!({ "releasedFrom": ["c-demo"] }));
    s.clock.set(Some(0));
    let c = demo();
    atomically(&[&c, &s], || {
        return_to_channel(&c, &s, &json!({ "id": ID, "channel": "c-demo", "from": "r-conf" }))
    })
    .unwrap();
    assert_eq!(readings_before(&s, "get p1"), 1);
}

/// A chain of parts deeper than the module walks: the follower below the last level is passed over
/// with nothing planned for it, the levels above move, and the answer gives the parameters to take
/// it along later.
#[test]
fn a_chain_too_deep_is_passed_over_below_the_last_level() {
    let n = crate::parts::MAX_DEPTH + 3;
    let ids: Vec<String> = (0..n).map(|i| format!("d{i:02}")).collect();
    let mut views = vec![
        json!({ "id": ID, "rooms": ["r-a"], "placements": [{ "room": "r-a", "origin": "own" }],
                "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": {} }],
                "references": { "parts": [ids[0]] } }),
    ];
    for (i, d) in ids.iter().enumerate() {
        let up = if i == 0 { ID.to_string() } else { ids[i - 1].clone() };
        let mut refs = json!({ "container": [up] });
        if let Some(down) = ids.get(i + 1) {
            refs["parts"] = json!([down]);
        }
        views.push(follower(d, "dms:Document", &[("r-a", "own"), ("r-a", "whole")], refs, None));
    }
    let system = carrier(views);
    let deep = &ids[crate::parts::MAX_DEPTH];
    let caller = clerk().with(deep, json!({ "id": deep }));
    let out = file(&caller, &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    let m = crate::parts::MAX_DEPTH;
    assert_eq!(
        out["followers"],
        json!({ "placed": m, "removed": m, "left": true, "skipped": [deep], "skippedCount": 1,
                "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } })
    );
    assert!(system.ops().iter().all(|o| o["id"] != json!(deep)), "nothing planned for {deep}");
    assert_eq!(system.get(deep).unwrap()["rooms"], json!(["r-a"]));
    assert_eq!(system.get(&ids[m - 1]).unwrap()["rooms"], json!(["r-c"]));
}

/// In `returnToChannel` the followers move only after the caller's own remove went through: a
/// refused remove leaves no follower order behind.
#[test]
fn return_moves_followers_after_the_callers_remove() {
    let s = channel_carrier("r-conf", json!({ "releasedFrom": ["c-demo"] }));
    let mut c = demo();
    c.rights = Some(vec!["place@dms:Document".into()]);
    let e = return_to_channel(&c, &s, &json!({ "id": ID, "channel": "c-demo", "from": "r-conf" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    let followers: Vec<Value> = movements(&s).into_iter().filter(|o| o["id"] != ID).collect();
    assert!(followers.is_empty(), "{followers:?}");
}

const MAIL: &str = "acct-mail";

/// The document as a mail (`mail:Mail`, a subtype of `dms:Document`, which it does not carry
/// itself) that the mail module moved to `r-c` itself; its followers still lie in `r-a`. The
/// carrier knows the accounts of the carriers of `mail`, `arch` and `other`.
fn moved_mail(views: &mut [Value]) {
    views[0]["types"] = json!([{ "type": "mail:Mail" }]);
    views[0]["parts"] = json!([{ "type": "dms:Document", "attributes": {} }, { "type": "mail:Mail", "attributes": {} }]);
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
}

fn with_accounts(mut f: Fake) -> Fake {
    for (id, key) in [
        (MAIL, "mail:system"),
        ("acct-arch", "arch:system"),
        ("acct-other", "other:system"),
        ("acct-tag", "tag:system"),
        ("acct-dms", "dms:system"),
    ] {
        f.views.insert(id.into(), account(id, key));
    }
    f.views.insert("r-x".into(), room("r-x", json!({})));
    f
}

/// The carrier of a module, reading the document with the types it reads.
fn module_carrier(me: &str, doc_types: Value) -> Fake {
    let mut f = Fake::new(json!({ "id": ID, "types": doc_types }));
    f.me = me.into();
    f
}

fn mail_carrier() -> Fake {
    module_carrier(MAIL, json!([{ "type": "mail:Mail" }]))
}

/// A module whose subtype of `dms:Document` the document is moved it itself; `alignRooms` with
/// `from` (any rooms: it is no clerk and there is no channel) takes the followers along, with
/// `room` checked against the document's rooms. The document's own type is not refused to it.
#[test]
fn the_owning_module_goes_on_with_align_rooms() {
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    let system = with_accounts(carrier(views.clone()));
    let out = align_rooms(
        &mail_carrier(),
        &system,
        &json!({ "id": ID, "from": ["r-a", "r-x"], "room": "r-gone" }),
    )
    .unwrap();
    assert_eq!(
        out,
        json!({ "placed": 0, "removed": 0, "followers": { "placed": 4, "removed": 4 } })
    );
    let mut want = vec![];
    for d in ["p1", "p11", "q1", "i1"] {
        want.extend(moved(d, "r-c", "r-a"));
    }
    assert_eq!(movements(&system), want);

    // every room of `from` must still be a room the carrier reads
    let system = with_accounts(carrier(views.clone()));
    let e = align_rooms(&mail_carrier(), &system, &json!({ "id": ID, "from": ["r-a", "r-elsewhere"] })).unwrap_err();
    assert!(
        e.contains("rights.denied") && e.contains("\"at\":\"r-elsewhere\"") && !e.contains("mail:"),
        "{e}"
    );
    assert!(system.orders.borrow().is_empty());

    // a follower of yet another module's type is passed over and named, the rest moves
    views[4]["types"].as_array_mut().unwrap().push(json!({ "type": "archive:Hold" }));
    let system = with_accounts(carrier(views));
    let caller = mail_carrier().with("p11", json!({ "id": "p11" }));
    let out = align_rooms(&caller, &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap();
    assert_eq!(
        out["followers"],
        json!({ "placed": 2, "removed": 2, "left": true, "skipped": ["p11"], "skippedCount": 1,
                "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } }),
        "{out}"
    );
    // a part as the document is still refused: one of a plain type is not the module's at all,
    // one of its own subtype is a part
    let caller = mail_carrier().with("p1", json!({ "id": "p1" }));
    let e = align_rooms(&caller, &system, &json!({ "id": "p1", "from": ["r-a"] })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[1]["types"] = json!([{ "type": "mail:MailAttachment" }]);
    let system = with_accounts(carrier(views));
    let caller = mail_carrier().with("p1", json!({ "id": "p1", "types": [{ "type": "mail:MailAttachment" }] }));
    let e = align_rooms(&caller, &system, &json!({ "id": "p1", "from": ["r-a"] })).unwrap_err();
    assert!(e.contains("dms.part_follows_whole"), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// Everyone else is refused before the document's types are looked at: a reader, the carrier of an
/// unrelated module, the carrier of a module that owns only a follower's type, and the carrier of a
/// module that only attached a type of its own to a plain `dms:Document`. A clerk still gets
/// `dms.foreign_type` for the mail.
#[test]
fn only_the_owning_module_goes_on_without_rights() {
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[1]["types"].as_array_mut().unwrap().push(json!({ "type": "arch:Hold" }));
    let system = with_accounts(carrier(views));
    let params = json!({ "id": ID, "from": ["r-a"], "room": "r-c" });
    let refused = |caller: &Fake| {
        let e = align_rooms(caller, &system, &params).unwrap_err();
        assert!(e.contains("rights.denied") && !e.contains("mail:") && !e.contains("arch:"), "{e}");
        assert!(system.orders.borrow().is_empty());
    };
    refused(&Fake::new(json!({ "id": ID })));
    refused(&module_carrier("acct-other", json!([])));
    refused(&module_carrier("acct-arch", json!([])).with("p1", json!({ "id": "p1", "types": [{ "type": "arch:Hold" }] })));
    let e = align_rooms(&clerk(), &system, &params).unwrap_err();
    assert!(e.contains("dms.foreign_type") && e.contains("mail:Mail"), "{e}");

    // a type of the module attached to a plain document makes it no owner
    let mut views = tree("r-a", json!({}));
    views[0]["types"] = json!([{ "type": "dms:Document" }, { "type": "mail:Tag" }]);
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    let system = with_accounts(carrier(views));
    let caller = module_carrier(MAIL, json!([{ "type": "dms:Document" }, { "type": "mail:Tag" }]));
    let e = align_rooms(&caller, &system, &params).unwrap_err();
    assert!(e.contains("rights.denied") && !e.contains("mail:Tag"), "{e}");
    // an implied type of the module makes it no owner either
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[0]["types"] = json!([{ "type": "other:Letter" }, { "type": "mail:Mail", "implied": true }]);
    let system = with_accounts(carrier(views));
    let caller = module_carrier(MAIL, json!([{ "type": "mail:Mail", "implied": true }]));
    let e = align_rooms(&caller, &system, &params).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
}

/// More followers than one call takes: the owning module follows `next` until through.
#[test]
fn the_owning_module_follows_next() {
    let (mut system, parts) = many_parts(200);
    let doc = system.views.get_mut(ID).unwrap();
    doc["types"] = json!([{ "type": "mail:Mail" }]);
    doc["parts"] = json!([{ "type": "dms:Document", "attributes": {} }]);
    doc["rooms"] = json!(["r-c"]);
    doc["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    let system = with_accounts(system);
    let out = align_rooms(&mail_carrier(), &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap();
    assert_eq!(out["more"], true, "{out}");
    let next = out["next"].clone();
    assert_eq!(
        (next["from"].clone(), next["room"].clone()),
        (json!(["r-a"]), json!("r-c")),
        "{out}"
    );
    let mut placed = out["followers"]["placed"].as_u64().unwrap();
    let mut next = Some(next);
    while let Some(n) = next.take() {
        let out = align_rooms(&mail_carrier(), &system, &n).unwrap();
        placed += out["followers"]["placed"].as_u64().unwrap_or(0);
        if out["more"] == true {
            next = Some(out["next"].clone());
        }
    }
    assert_eq!(placed, 200);
    for p in &parts {
        assert_eq!(system.get(p).unwrap()["rooms"], json!(["r-c"]), "{p}");
    }
}

/// Followers of the owning module's own types (an attachment of a mail) are passed through: they
/// get no movement (the module moves them itself) and are named in `skipped` (`left`, `recover`)
/// while they keep a placement of their own in `from`, and the followers of `dms` below them move.
/// A follower of a third module's type below one of them is passed over with everything below it.
#[test]
fn the_owning_modules_followers_are_passed_through() {
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[1]["types"] = json!([{ "type": "mail:MailAttachment" }]);
    let system = with_accounts(carrier(views.clone()));
    let caller = mail_carrier().with("p1", json!({ "id": "p1" }));
    let params = json!({ "id": ID, "from": ["r-a"], "room": "r-c" });
    let out = align_rooms(&caller, &system, &params).unwrap();
    assert_eq!(
        out["followers"],
        json!({ "placed": 3, "removed": 3, "left": true, "skipped": ["p1"], "skippedCount": 1,
                "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } }),
        "{out}"
    );
    let mut want = vec![];
    for d in ["p11", "q1", "i1"] {
        want.extend(moved(d, "r-c", "r-a"));
    }
    assert_eq!(movements(&system), want);
    assert_eq!(system.get("p1").unwrap()["rooms"], json!(["r-a"]));

    // the state after that call (the test host does not change placements across calls): the
    // attachment still in r-a, the rest in r-c. A later call names it again and orders nothing
    let mut views2 = views.clone();
    let in_c = [("r-c", "own"), ("r-c", "whole")];
    views2[3] = follower("i1", "dms:Image", &in_c, json!({ "document": [ID] }), None);
    views2[4] = follower(
        "p11",
        "dms:Document",
        &in_c,
        json!({ "container": ["p1"], "looseParts": ["q1"] }),
        None,
    );
    views2[5] = follower(
        "q1",
        "dms:Document",
        &[("r-c", "own")],
        json!({ "containerOf": ["p11"] }),
        Some("p11"),
    );
    let system = with_accounts(carrier(views2));
    let out = align_rooms(&caller, &system, &params).unwrap();
    assert_eq!(
        out["followers"],
        json!({ "placed": 0, "removed": 0, "left": true, "skipped": ["p1"], "skippedCount": 1,
                "recover": { "id": ID, "from": ["r-a"], "room": "r-c" } }),
        "{out}"
    );
    assert!(system.orders.borrow().is_empty());
    // the module moved its attachment itself: the recovery call names nothing more
    let mut views2 = views.clone();
    let in_c = [("r-c", "own"), ("r-c", "whole")];
    views2[1] = follower(
        "p1",
        "mail:MailAttachment",
        &in_c,
        json!({ "container": [ID], "parts": ["p11"] }),
        None,
    );
    let system = with_accounts(carrier(views2));
    let out = align_rooms(&caller, &system, &params).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 3, "removed": 3 }), "{out}");

    // a third module's follower below the attachment: passed over with everything below it
    views[4]["types"].as_array_mut().unwrap().push(json!({ "type": "archive:Hold" }));
    let system = with_accounts(carrier(views));
    let caller = caller.with("p11", json!({ "id": "p11" }));
    let out = align_rooms(&caller, &system, &params).unwrap();
    assert_eq!(out["followers"]["skipped"], json!(["p1", "p11"]), "{out}");
    assert_eq!(out["followers"]["placed"], 1, "{out}");
    assert_eq!(movements(&system), moved("i1", "r-c", "r-a"));
}

/// A walk over many parts below an attachment of the owning module goes on across the attachment
/// with `next`, the attachment named and left to the module.
#[test]
fn a_continuation_goes_through_the_owning_modules_follower() {
    let parts: Vec<String> = (0..200).map(|i| format!("p{i:03}")).collect();
    let mut views = vec![
        json!({ "id": ID, "rooms": ["r-c"], "placements": [{ "room": "r-c", "origin": "own" }],
                "types": [{ "type": "mail:Mail" }], "parts": [{ "type": "dms:Document", "attributes": {} }],
                "references": { "parts": ["att"] } }),
        follower(
            "att",
            "mail:MailAttachment",
            &[("r-a", "own"), ("r-a", "whole")],
            json!({ "container": [ID], "parts": parts }),
            None,
        ),
    ];
    for p in &parts {
        views.push(follower(
            p,
            "dms:Document",
            &[("r-a", "own"), ("r-a", "whole")],
            json!({ "container": ["att"] }),
            None,
        ));
    }
    let system = with_accounts(carrier(views));
    let caller = mail_carrier().with("att", json!({ "id": "att" }));
    let out = align_rooms(&caller, &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap();
    assert_eq!(out["more"], true, "{out}");
    assert_eq!(out["followers"]["skipped"], json!(["att"]), "{out}");
    assert_eq!(out["next"]["walk"][1][0], json!("att"), "{out}");
    let mut placed = out["followers"]["placed"].as_u64().unwrap();
    let mut next = Some(out["next"].clone());
    let mut calls = 1;
    while let Some(n) = next.take() {
        let out = align_rooms(&caller, &system, &n).unwrap();
        calls += 1;
        placed += out["followers"]["placed"].as_u64().unwrap_or(0);
        if out["more"] == true {
            next = Some(out["next"].clone());
        }
    }
    assert!(calls >= 2);
    assert_eq!(placed, 200);
    for p in &parts {
        assert_eq!(system.get(p).unwrap()["rooms"], json!(["r-c"]), "{p}");
    }
    assert_eq!(system.get("att").unwrap()["rooms"], json!(["r-a"]));
}

/// Who else counts: a module with a type of its own beside another module's subtype counts (the
/// kernel's view does not tell the two apart); the carrier of `dms` itself does not; and types that
/// cannot be read make no owner (`rights.denied`, no error about types).
#[test]
fn owners_beside_a_subtype_and_who_is_none() {
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[0]["types"] = json!([{ "type": "mail:Mail" }, { "type": "tag:Label" }]);
    let system = with_accounts(carrier(views.clone()));
    let params = json!({ "id": ID, "from": ["r-a"], "room": "r-c" });
    let tag = module_carrier("acct-tag", json!([{ "type": "tag:Label" }]));
    let out = align_rooms(&tag, &system, &params).unwrap();
    assert_eq!(out["followers"], json!({ "placed": 4, "removed": 4 }), "{out}");

    let system = with_accounts(carrier(views.clone()));
    let e = align_rooms(&module_carrier("acct-dms", json!([{ "type": "dms:Document" }])), &system, &params).unwrap_err();
    assert!(e.contains("rights.denied") && !e.contains("mail:"), "{e}");

    let mut system = with_accounts(carrier(views));
    system.types_fail = true;
    let e = align_rooms(&mail_carrier(), &system, &params).unwrap_err();
    assert!(e.contains("rights.denied") && !e.contains("types_unknown"), "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// Only the owning module walks through a follower of its type, and only one with no third
/// module's type: a follower with the owner's type and another module's type, and a mail's
/// attachment met by a clerk or by a module with a type of its own beside the mail's, are passed
/// over with everything below them.
#[test]
fn a_follower_of_the_owners_type_is_passed_over_for_others() {
    let params = json!({ "id": ID, "from": ["r-a"], "room": "r-c" });
    let below_skipped = |out: &Value| {
        assert_eq!(out["followers"]["skipped"], json!(["p1"]), "{out}");
        assert_eq!(out["followers"]["placed"], 1, "{out}");
    };
    // the owner's type and a third module's type
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[1]["types"] = json!([{ "type": "mail:MailAttachment" }, { "type": "archive:Hold" }]);
    let system = with_accounts(carrier(views));
    let out = align_rooms(&mail_carrier().with("p1", json!({ "id": "p1" })), &system, &params).unwrap();
    below_skipped(&out);
    assert_eq!(movements(&system), moved("i1", "r-c", "r-a"));

    // a clerk on a plain document with a mail's attachment as a part
    let mut views = tree("r-a", json!({}));
    views[0]["rooms"] = json!(["r-c"]);
    views[0]["placements"] = json!([{ "room": "r-c", "origin": "own" }]);
    views[1]["types"] = json!([{ "type": "mail:MailAttachment" }]);
    let system = with_accounts(carrier(views));
    let out = align_rooms(&clerk().with("p1", json!({ "id": "p1" })), &system, &params).unwrap();
    below_skipped(&out);
    assert_eq!(movements(&system), moved("i1", "r-c", "r-a"));

    // a module with a type of its own beside the mail's: the mail's attachment is not its own
    let mut views = tree("r-a", json!({}));
    moved_mail(&mut views);
    views[0]["types"] = json!([{ "type": "mail:Mail" }, { "type": "tag:Label" }]);
    views[1]["types"] = json!([{ "type": "mail:MailAttachment" }]);
    let system = with_accounts(carrier(views));
    let tag = module_carrier("acct-tag", json!([{ "type": "tag:Label" }])).with("p1", json!({ "id": "p1" }));
    let out = align_rooms(&tag, &system, &params).unwrap();
    below_skipped(&out);
    assert_eq!(movements(&system), moved("i1", "r-c", "r-a"));
}

/// `alignRooms` out of a protected room of `from`: the clerk's question answers no under the
/// protection, and the answer is the kernel's `room.protected` (art `remove`) instead of
/// `rights.denied`; nothing moves. Without the protection the refusal stays `rights.denied`.
#[test]
fn align_rooms_out_of_a_protected_room_answers_room_protected() {
    let mut system = carrier(tree("r-c", json!({})));
    let mut under = clerk();
    under.may_on.retain(|(r, _)| r != "r-a");
    system.protected = vec![("r-a".into(), "r-a".into())];
    under.protected = system.protected.clone();
    under
        .views
        .insert("r-a".into(), json!({ "id": "r-a", "types": [{ "type": "base:Room" }] }));
    let e = align_rooms(&under, &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
        (Some("room.protected"), Some("r-a"), Some("remove")),
        "{e}"
    );
    assert!(system.orders.borrow().is_empty());
    system.protected.clear();
    under.protected.clear();
    let e = align_rooms(&under, &system, &json!({ "id": ID, "from": ["r-a"], "room": "r-c" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
}
