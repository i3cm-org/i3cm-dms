use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, ID};
use crate::file::file;
use crate::loose::{image_form, part_form, relink_images};
use crate::{Host, align_rooms, error, on_gone, retry, status_of, sweep_records};

const CLERK: &str = "create@dms:Binder";
const RR: &str = "dms:RenderRecord";

fn room(id: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": {} })
}

/// A frozen document in `rooms` with these loose images.
fn whole(rooms: &[&str], loose: &[String]) -> Value {
    json!({ "id": ID, "frozen": true, "rooms": rooms, "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }],
            "content": { "sha256": "abc", "mediaType": "application/pdf" },
            "references": { "looseImages": loose } })
}

/// A loose image of `ID` in `rooms`.
fn loose_image(id: &str, rooms: &[&str]) -> Value {
    json!({ "id": id, "rooms": rooms, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }],
            "parts": [{ "type": "dms:Image", "attributes": { "name": id, "looseOf": ID } }], "references": { "of": [ID] } })
}

/// The carrier with the rooms `r-a` to `r-c`, the document and `n` loose images in `rooms`; it
/// keeps track of placements.
fn carrier(whole_rooms: &[&str], n: usize, rooms: &[&str]) -> Fake {
    let ids: Vec<String> = (0..n).map(|i| format!("l{i:03}")).collect();
    let mut f = Fake::new(whole(whole_rooms, &ids));
    for r in ["r-a", "r-b", "r-c", "r-work", "r-nobody"] {
        f.views.insert(r.into(), room(r));
    }
    for i in &ids {
        f.views.insert(i.clone(), loose_image(i, rooms));
    }
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f.track_rooms = true;
    f
}

/// A caller who reads the document and may do `(id, art)`.
fn caller(may: &[(&str, &str)]) -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = may.iter().map(|(i, a)| (i.to_string(), a.to_string())).collect();
    f.room_ids = ["r-a", "r-b", "r-c", "r-dms"].map(String::from).to_vec();
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

fn error_of(e: &str) -> Value {
    serde_json::from_str(e).unwrap()
}

/// The form follows `frozen` of the whole; an object bound in both forms is refused.
#[test]
fn the_form_follows_the_frozen_whole() {
    assert_eq!((image_form(true).link, image_form(true).loose), ("dms:Image.of", true));
    assert_eq!((image_form(false).link, image_form(false).loose), ("dms:Image.document", false));
    assert_eq!(
        (part_form(true, 0).link, part_form(true, 0).loose),
        ("dms:Document.containerOf", true)
    );
    assert_eq!(
        (part_form(false, 0).link, part_form(false, 0).loose),
        ("dms:Document.container", false)
    );
    // below the fourth level a part is loose, frozen whole or not
    assert_eq!(
        (part_form(false, 3).link, part_form(false, 3).loose),
        ("dms:Document.container", false)
    );
    assert_eq!(
        (part_form(false, 4).link, part_form(false, 4).loose),
        ("dms:Document.containerOf", true)
    );
    assert_eq!(
        (part_form(false, 9).link, part_form(false, 9).loose),
        ("dms:Document.containerOf", true)
    );
    let image = |refs: Value| json!({ "id": "i", "types": [{ "type": "dms:Image" }], "references": refs });
    let document = |refs: Value| json!({ "id": "d", "types": [{ "type": "dms:Document" }], "references": refs });
    for ok in [
        image(json!({ "document": ["w"] })),
        image(json!({ "of": ["w"] })),
        image(json!({})),
        document(json!({ "container": ["w"] })),
        document(json!({ "containerOf": ["w"] })),
    ] {
        crate::loose::check_binding(&ok, "x").unwrap();
    }
    for bad in [
        image(json!({ "document": ["w"], "of": ["w"] })),
        document(json!({ "container": ["w"], "containerOf": ["v"] })),
    ] {
        let e = crate::loose::check_binding(&bad, "x").unwrap_err();
        assert_eq!(error_of(&e)["error_id"], "dms.bad_binding");
        assert_eq!(error_of(&e)["status"], 409);
    }
    assert_eq!(status_of("dms.bad_binding"), 409);
    assert_eq!(status_of("dms.too_many_loose"), 409);
}

/// Only image links with names of the list change; plain links, other names and text stay.
#[test]
fn relink_images_changes_only_image_links_of_the_listed_names() {
    let md = "# T\n\n![a](images/x.png/x.png)\n[a link](images/x.png/x.png)\n![b](images/y.png/y.png)\n\
              ![c](<images/x.png/x.png> \"t\")\n![d [e]](images/x.png/x.png \"title\")\n\
              images/x.png/x.png\n![f](images/x.png/other)\n![g](./images/x.png/x.png)\n![h](images/X.png/X.png)";
    let out = relink_images(md, &["x.png"]);
    assert_eq!(
        out,
        "# T\n\n![a](loose-images/x.png/x.png)\n[a link](images/x.png/x.png)\n![b](images/y.png/y.png)\n\
         ![c](<loose-images/x.png/x.png> \"t\")\n![d [e]](loose-images/x.png/x.png \"title\")\n\
         images/x.png/x.png\n![f](images/x.png/other)\n![g](./images/x.png/x.png)\n![h](images/X.png/X.png)"
    );
    assert_eq!(relink_images(md, &[]), md);
    // unfinished links and other bytes stay
    for s in [
        "![",
        "![a](images/x.png/x.png",
        "![a]",
        "äö ![ü](images/x.png/x.png) ß",
        "![a]\n\n(images/x.png/x.png)",
    ] {
        let o = relink_images(s, &["x.png"]);
        if s.contains("ü") {
            assert_eq!(o, "äö ![ü](loose-images/x.png/x.png) ß");
        } else {
            assert_eq!(o, s, "{s}");
        }
    }
    assert_eq!(
        relink_images("![](images/a.png/a.png)![](images/b.png/b.png)", &["a.png", "b.png"]),
        "![](loose-images/a.png/a.png)![](loose-images/b.png/b.png)"
    );
}

/// `alignRooms {id}`: places where a loose object is missing, removes where the whole is no more
/// (places first), a second call changes nothing; read right on the document suffices.
#[test]
fn align_rooms_mirrors_the_rooms_of_the_whole() {
    let mut system = carrier(&["r-b"], 0, &[]);
    system.views.get_mut(ID).unwrap()["references"]["looseImages"] = json!(["l1", "l2"]);
    system.views.insert("l1".into(), loose_image("l1", &["r-a"]));
    system.views.insert("l2".into(), loose_image("l2", &["r-a", "r-b"]));
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 1, "removed": 2 }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "place", "id": "l1", "room": "r-b" }),
            json!({ "op": "remove", "id": "l1", "room": "r-a" }),
            json!({ "op": "remove", "id": "l2", "room": "r-a" }),
        ]
    );
    assert!(reader.ops().is_empty(), "the carrier moves");
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }));
    assert_eq!(system.ops().len(), 3, "nothing out of step, nothing written");
    // without read right: not found, nothing moved
    let system = carrier(&["r-b"], 2, &["r-a"]);
    let e = align_rooms(&Fake::default(), &system, &json!({ "id": ID })).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "object.not_found");
    assert!(system.ops().is_empty());
}

/// Later in the order of `releaseFromChannel` the document still lies in the channel's room by the
/// filing rule, though its link `channel` has ended: `alignRooms` takes the loose objects out of
/// that room all the same. While the link holds, where the document has a placement of its own,
/// and for a view without `placements`, the room counts.
#[test]
fn align_rooms_leaves_out_the_room_of_a_channel_the_document_left() {
    let setup = |linked: bool, origin: &str| {
        let mut system = carrier(&["r-ch", "r-b"], 0, &[]);
        system.views.insert(
            "r-ch".into(),
            json!({ "id": "r-ch", "types": [{ "type": "base:Room" }], "references": { "channel": ["c1"] } }),
        );
        system.views.insert(
            "c1".into(),
            json!({ "id": "c1", "types": [{ "type": "dms:Channel" }],
                    "parts": [{ "type": "dms:Channel", "attributes": { "name": "c", "kind": "mailbox", "state": "active" } }],
                    "references": { "channelRoom": ["r-ch"] } }),
        );
        let d = system.views.get_mut(ID).unwrap();
        d["placements"] = json!([{ "room": "r-ch", "origin": origin }, { "room": "r-b", "origin": "own" }]);
        d["references"]["looseImages"] = json!(["l1"]);
        if linked {
            d["references"]["channel"] = json!(["c1"]);
        }
        system.views.insert("l1".into(), loose_image("l1", &["r-ch", "r-b"]));
        system
    };
    let reader = Fake::new(json!({ "id": ID }));
    let system = setup(false, "rule");
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 1 }));
    assert_eq!(system.ops(), vec![json!({ "op": "remove", "id": "l1", "room": "r-ch" })]);
    for (linked, origin) in [(true, "rule"), (false, "own")] {
        let system = setup(linked, origin);
        let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
        assert_eq!(out, json!({ "placed": 0, "removed": 0 }), "{linked} {origin}");
        assert!(system.ops().is_empty());
    }
    let mut system = setup(false, "rule");
    system.views.get_mut(ID).unwrap().as_object_mut().unwrap().remove("placements");
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }));
    // linked to a channel the carrier cannot read: every room counts
    let mut system = setup(false, "rule");
    system.views.get_mut(ID).unwrap()["references"]["channel"] = json!(["c-unreadable"]);
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }));
    assert!(system.ops().is_empty());
}

/// `{id}` aligns the loose objects directly at the document, not those of its parts.
#[test]
fn align_rooms_does_not_go_through_parts() {
    let mut system = carrier(&["r-b"], 0, &[]);
    system.views.get_mut(ID).unwrap()["references"]["parts"] = json!(["p1"]);
    system.views.insert(
        "p1".into(),
        json!({ "id": "p1", "frozen": true, "rooms": ["r-b"], "types": [{ "type": "dms:Document" }], "references": { "container": [ID], "looseImages": ["pl"] } }),
    );
    let mut pl = loose_image("pl", &["r-a"]);
    pl["parts"][0]["attributes"]["looseOf"] = json!("p1");
    system.views.insert("pl".into(), pl);
    let out = align_rooms(&Fake::new(json!({ "id": ID })), &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }));
    assert!(system.ops().is_empty());
    // its own id aligns it
    let mut reader = Fake::new(json!({ "id": ID }));
    reader.views.insert("p1".into(), json!({ "id": "p1" }));
    let out = align_rooms(&reader, &system, &json!({ "id": "p1" })).unwrap();
    assert_eq!(out, json!({ "placed": 1, "removed": 1 }));
}

/// `{ids}` aligns per id; more than 50 ids, `id` with `ids`, or none are `dms.bad_params`; an id the
/// caller cannot read is not found, and nothing moves.
#[test]
fn align_rooms_takes_up_to_fifty_ids() {
    const OTHER: &str = "00000000-0000-0000-0000-000000000002";
    let mut system = carrier(&["r-b"], 1, &["r-a"]);
    let mut other = whole(&["r-c"], &["m1".to_string()]);
    other["id"] = json!(OTHER);
    system.views.insert(OTHER.into(), other);
    let mut m1 = loose_image("m1", &["r-a"]);
    m1["references"]["of"] = json!([OTHER]);
    m1["parts"][0]["attributes"]["looseOf"] = json!(OTHER);
    system.views.insert("m1".into(), m1);
    let reader = Fake::new(json!({ "id": ID })).with(OTHER, json!({ "id": OTHER }));
    let out = align_rooms(&reader, &system, &json!({ "ids": [ID, OTHER] })).unwrap();
    assert_eq!(out, json!({ "placed": 2, "removed": 2 }));
    assert!(system.ops().contains(&json!({ "op": "place", "id": "m1", "room": "r-c" })));
    let many: Vec<String> = (0..51).map(|i| format!("d{i}")).collect();
    for (p, param) in [
        (json!({ "ids": many }), "ids"),
        (json!({ "id": ID, "ids": [ID] }), "ids"),
        (json!({ "ids": [] }), "ids"),
        (json!({}), "id"),
        (json!({ "ids": "x" }), "ids"),
    ] {
        let e = align_rooms(&reader, &system, &p).unwrap_err();
        let v = error_of(&e);
        assert_eq!(
            (v["error_id"].as_str(), v["params"]["param"].as_str()),
            (Some("dms.bad_params"), Some(param)),
            "{p}"
        );
    }
    // an id the caller cannot read: nothing moves, also for the readable ones before it
    let system = carrier(&["r-b"], 1, &["r-a"]);
    let reader = Fake::new(json!({ "id": ID }));
    let e = align_rooms(&reader, &system, &json!({ "ids": [ID, OTHER] })).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "object.not_found");
    assert!(system.ops().is_empty());
}

/// At most 50 movements per call, then `more`; the next call goes on.
#[test]
fn align_rooms_moves_fifty_per_call() {
    let system = carrier(&["r-a", "r-b"], 60, &["r-a"]);
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(
        out,
        json!({ "placed": 50, "removed": 0, "more": true, "next": { "id": ID, "at": 50 } })
    );
    let out = align_rooms(&reader, &system, &out["next"]).unwrap();
    assert_eq!(out, json!({ "placed": 10, "removed": 0 }));
    assert_eq!(system.ops().len(), 60);
}

/// `file` at a frozen document with loose images aligns them in the same call; a clerk in a room
/// of the document needs no write right per loose object.
#[test]
fn file_aligns_loose_objects() {
    let system = carrier(&["r-a"], 2, &["r-a"]);
    let clerk = caller(&[("r-a", CLERK), ("r-c", CLERK)]);
    let out = file(&clerk, &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-c"], "placed": 2, "removed": 0 }));
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "place", "id": ID, "room": "r-c" }),
            json!({ "op": "place", "id": "l000", "room": "r-c" }),
            json!({ "op": "place", "id": "l001", "room": "r-c" }),
        ]
    );
    // a document without loose objects answers as before
    let mut plain = carrier(&["r-a"], 0, &[]);
    plain.views.get_mut(ID).unwrap()["references"] = json!({});
    let out = file(&clerk, &plain, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-c"] }));
}

/// A reader of the frozen document who is a clerk in the target room only, without write on a
/// loose image: `rights.denied`, nothing moves. With the write right on each, it goes.
#[test]
fn file_needs_write_on_loose_objects_of_a_clerk_elsewhere() {
    let system = carrier(&["r-a"], 2, &["r-a"]);
    let reader = caller(&[("r-c", CLERK), ("l000", "write")]);
    let e = file(&reader, &system, &json!({ "id": ID, "room": "r-c" })).unwrap_err();
    let v = error_of(&e);
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["at"].as_str()),
        (Some("rights.denied"), Some("l001"))
    );
    assert!(v["hint"].is_string());
    assert!(system.ops().is_empty() && reader.ops().is_empty());
    let writer = caller(&[("r-c", CLERK), ("l000", "write"), ("l001", "write")]);
    assert!(file(&writer, &system, &json!({ "id": ID, "room": "r-c" })).is_ok());
}

/// A task attached to a loose image and to a loose part (a foreign part the caller may not write)
/// does not refuse `file`: it asks for the module's own type of each, `write@dms:Image` at an image
/// and `write@dms:Document` at a part, not for the whole object. The right on the other type does
/// not do.
#[test]
fn file_asks_for_the_own_type_of_a_loose_object_with_a_task() {
    let task = json!({ "type": "tasks:Task" });
    let task_part = json!({ "type": "tasks:Task", "attributes": { "subject": "check", "status": "closed" } });
    let mut system = carrier(&["r-a"], 1, &["r-a"]);
    let mut image = system.views["l000"].clone();
    image["types"].as_array_mut().unwrap().push(task.clone());
    image["parts"].as_array_mut().unwrap().push(task_part.clone());
    let part = json!({ "id": "p000", "rooms": ["r-a"], "created_by": CARRIER_ACCOUNT,
            "types": [{ "type": "dms:Document" }, task],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "p", "looseOf": ID } }, task_part],
            "references": { "containerOf": [ID] } });
    system.views.insert("l000".into(), image.clone());
    system.views.insert("p000".into(), part.clone());
    system.views.get_mut(ID).unwrap()["references"]["looseParts"] = json!(["p000"]);
    let writer = |image_art: &str, part_art: &str| {
        let mut f = caller(&[("r-c", CLERK), ("l000", image_art), ("p000", part_art)]);
        f.tasks_denied = true;
        f.with("l000", image.clone()).with("p000", part.clone())
    };
    let w = writer("write@dms:Image", "write@dms:Document");
    assert!(
        !w.may("l000", "write").unwrap() && !w.may("p000", "write").unwrap(),
        "the whole object asks for the task too"
    );
    let out = file(&w, &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-c"], "placed": 2, "removed": 0 }));
    // the right on the other type is no right on the loose object
    system.moved.borrow_mut().clear();
    system.orders.borrow_mut().clear();
    let e = file(
        &writer("write@dms:Document", "write@dms:Document"),
        &system,
        &json!({ "id": ID, "room": "r-c" }),
    )
    .unwrap_err();
    let v = error_of(&e);
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["at"].as_str()),
        (Some("rights.denied"), Some("l000"))
    );
    assert!(system.ops().is_empty());
}

/// 60 loose objects: `file` moves 50 and says `more`; a second `file` with the same `from` fails
/// (the document is no longer there), `alignRooms` aligns the rest; `file` without `from` into a
/// room the document lies in moves nothing and aligns all the same.
#[test]
fn file_moves_fifty_and_align_rooms_the_rest() {
    let system = carrier(&["r-a"], 60, &["r-a"]);
    let clerk = caller(&[("r-a", CLERK), ("r-c", CLERK)]);
    let out = file(&clerk, &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "rooms": ["r-c"], "placed": 25, "removed": 25, "more": true,
                "next": { "id": ID, "at": 25, "from": ["r-a"], "room": "r-c" } })
    );
    let e = file(&clerk, &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap_err();
    assert_eq!(error_of(&e)["params"]["param"], "from");
    // the `next` of `file` with `from` goes on for a clerk in the rooms left
    let reader = caller(&[("r-a", CLERK)]);
    let out = align_rooms(&reader, &system, &out["next"]).unwrap();
    assert_eq!(
        out,
        json!({ "placed": 25, "removed": 25, "more": true, "next": { "id": ID, "at": 50, "from": ["r-a"], "room": "r-c" } })
    );
    // from the start again: the first 50 are in step, the last 10 move
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 10, "removed": 10 }));
    // without a move: aligned all the same
    let system = carrier(&["r-a", "r-b"], 3, &["r-a"]);
    let out = file(&clerk, &system, &json!({ "id": ID, "room": "r-a" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-b"], "placed": 3, "removed": 0 }));
    assert!(system.ops().iter().all(|o| o["id"] != ID), "the document did not move");
}

/// 501 loose objects: a clerk in a room of the document files it (no check per object); one who
/// is a clerk nowhere there gets `dms.too_many_loose`, and nothing moves.
#[test]
fn file_checks_at_most_500_loose_objects_one_by_one() {
    let system = carrier(&["r-a"], 501, &["r-a"]);
    let clerk = caller(&[("r-a", CLERK), ("r-c", CLERK)]);
    let out = file(&clerk, &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out["more"], true);
    let system = carrier(&["r-a"], 501, &["r-a"]);
    let mut may: Vec<(String, String)> = (0..501).map(|i| (format!("l{i:03}"), "write".to_string())).collect();
    may.push(("r-c".into(), CLERK.into()));
    let mut elsewhere = caller(&[]);
    elsewhere.may_on = may;
    let e = file(&elsewhere, &system, &json!({ "id": ID, "room": "r-c" })).unwrap_err();
    let v = error_of(&e);
    assert_eq!(
        (v["error_id"].as_str(), v["status"].as_i64()),
        (Some("dms.too_many_loose"), Some(409))
    );
    assert!(system.ops().is_empty());
    // 500 are checked one by one
    let system = carrier(&["r-a"], 500, &["r-a"]);
    assert!(file(&elsewhere, &system, &json!({ "id": ID, "room": "r-c" })).is_ok());
}

/// Only the module's own loose objects count towards the limit of 500: 501 objects that others
/// linked by `of` do not stop a caller who is a clerk nowhere the document lies, and the answer
/// names no movements (the document has no loose objects of its own).
#[test]
fn objects_linked_by_others_do_not_count_towards_the_limit() {
    let mut system = carrier(&["r-a"], 501, &["r-a"]);
    for v in system.views.values_mut().filter(|v| v["created_by"] == CARRIER_ACCOUNT) {
        v["created_by"] = json!("acct-user");
    }
    let elsewhere = caller(&[("r-c", CLERK)]);
    let out = file(&elsewhere, &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-c"] }));
    assert_eq!(system.ops(), vec![json!({ "op": "place", "id": ID, "room": "r-c" })]);
    // one of them the module's own: counted, moved, and its write right asked
    system.views.get_mut("l000").unwrap()["created_by"] = json!(CARRIER_ACCOUNT);
    system.moved.borrow_mut().clear();
    system.orders.borrow_mut().clear();
    let e = file(&elsewhere, &system, &json!({ "id": ID, "room": "r-c" })).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "rights.denied");
}

/// The sweeper for loose objects: images and parts, read as the carrier.
fn sweeper() -> Fake {
    let image = |id: &str, loose_of: Option<&str>, refs: Value, frozen: bool| {
        let mut attrs = json!({ "name": id });
        if let Some(w) = loose_of {
            attrs["looseOf"] = json!(w);
        }
        json!({ "id": id, "frozen": frozen, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": attrs }], "references": refs })
    };
    let doc = |id: &str, loose_of: Option<&str>, refs: Value| {
        let mut attrs = json!({ "title": id, "archiveId": "gone-a" });
        if let Some(w) = loose_of {
            attrs["looseOf"] = json!(w);
        }
        json!({ "id": id, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": attrs }], "references": refs })
    };
    let objects = vec![
        image("li", Some("gone-w"), json!({}), false),
        image("lf", Some("gone-w"), json!({}), true),
        image("lx", Some(ID), json!({}), false),
        image("lo", Some("gone-w"), json!({ "of": ["elsewhere"] }), false),
        image("pi", None, json!({}), false),
        doc("lp", Some("gone-a"), json!({})),
        doc("pd", None, json!({})),
    ];
    let mut f = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }] }));
    for o in objects {
        f.views.insert(o["id"].as_str().unwrap().into(), o.clone());
        f.query_items.push(o);
    }
    f.rooms = json!({ "dms": "r-dms" });
    f
}

/// `sweepRecords` deletes loose images and parts whose whole is gone, by `looseOf` only: a frozen
/// one stays and counts in `kept`; one whose whole is there, one still bound, and objects without
/// `looseOf` stay, however unbound.
#[test]
fn sweep_records_deletes_loose_orphans_by_their_mark() {
    let clerk = caller(&[("r-dms", CLERK)]);
    let system = sweeper();
    let out = sweep_records(&clerk, &system, &json!({ "after": "image:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "kept": 1, "next": "part:" }));
    let out = sweep_records(&clerk, &system, &json!({ "after": "part:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "next": "pending:" }));
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "li" }), json!({ "op": "delete", "id": "lp" })]
    );
    let queries = system.queries.borrow();
    assert_eq!(queries[0]["where"], "looseOf.exists() and of.empty()");
    assert_eq!(queries[1]["where"], "looseOf.exists() and containerOf.empty()");
    drop(queries);
    // a kernel that does not take the test of the end: every object with looseOf, the end checked
    let mut system = sweeper();
    system.refuse_where = Some((".empty()".into(), error("filter.bad", "not this filter", json!({}))));
    let out = sweep_records(&clerk, &system, &json!({ "after": "image:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "kept": 1, "next": "part:" }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": "li" })]);
}

/// `onGone` deletes the loose images and parts of the deleted document (`looseOf` equal to its id),
/// at most 50, frozen ones left out, nothing else.
#[test]
fn on_gone_deletes_the_loose_objects_of_the_whole() {
    let image = |id: &str, w: &str, frozen: bool| {
        json!({ "id": id, "frozen": frozen, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Image" }],
                "parts": [{ "type": "dms:Image", "attributes": { "name": id, "looseOf": w } }], "references": {} })
    };
    let mut system = Fake::default();
    let mut objects: Vec<Value> = (0..60).map(|i| image(&format!("l{i:02}"), ID, false)).collect();
    objects.insert(0, image("frozen", ID, true));
    objects.push(image("other", "someone-else", false));
    objects.push(
        json!({ "id": "lp", "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Document" }],
                         "parts": [{ "type": "dms:Document", "attributes": { "title": "p", "looseOf": ID } }], "references": {} }),
    );
    for o in objects {
        system.views.insert(o["id"].as_str().unwrap().into(), o.clone());
        system.query_items.push(o);
    }
    let out = on_gone(&system, &json!({ "id": ID, "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 50 }));
    let ops = system.ops();
    assert!(!ops.iter().any(|o| o["id"] == "frozen" || o["id"] == "other"), "{ops:?}");
    assert_eq!(ops[0], json!({ "op": "delete", "id": "l00" }));
    // a few: images and parts alike
    let mut system = Fake::default();
    for o in [
        image("a", ID, false),
        json!({ "id": "lp", "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Document" }],
                         "parts": [{ "type": "dms:Document", "attributes": { "title": "p", "looseOf": ID } }], "references": {} }),
    ] {
        system.views.insert(o["id"].as_str().unwrap().into(), o.clone());
        system.query_items.push(o);
    }
    on_gone(&system, &json!({ "id": ID, "deleted": true })).unwrap();
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "delete", "id": "a" }), json!({ "op": "delete", "id": "lp" })]
    );
    // not deleted: nothing
    let out = on_gone(&system, &json!({ "id": ID, "deleted": false })).unwrap();
    assert_eq!(out, json!({ "deleted": 0 }));
}

/// A loose part with a link of its own at `concerns` (`dms:Document`) and an open task under
/// `tasks` 0.8: `onGone` and `sweepRecords` detach the task alone right before the delete (the
/// kernel ends the task's links with it); an unlink of `concerns` would be ambiguous there.
#[test]
fn a_loose_part_with_concerns_and_an_open_task_goes_with_a_bare_detach() {
    let part = |w: &str| {
        json!({ "id": "lp", "created_by": CARRIER_ACCOUNT,
                "types": [{ "type": "dms:Document" }, { "type": "tasks:Task" }, { "type": "tasks:Open" }],
                "parts": [{ "type": "dms:Document", "attributes": { "title": "p", "looseOf": w, "archiveId": w } },
                          { "type": "tasks:Task", "attributes": { "subject": "s", "status": "open" } }],
                "references": { "concerns": ["b1"], "assignees": ["acc-1"] } })
    };
    let want = vec![
        json!({ "op": "detach", "id": "lp", "type": "tasks:Task" }),
        json!({ "op": "delete", "id": "lp" }),
    ];
    let mut system = Fake::default().with("lp", part(ID));
    system.query_items.push(part(ID));
    system.live = true;
    let out = on_gone(&system, &json!({ "id": ID, "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(system.ops(), want);

    let clerk = caller(&[("r-dms", CLERK)]);
    let mut system = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }] })).with("lp", part("gone-a"));
    system.query_items.push(part("gone-a"));
    system.rooms = json!({ "dms": "r-dms" });
    system.live = true;
    let out = sweep_records(&clerk, &system, &json!({ "after": "part:" })).unwrap();
    assert_eq!(out["deleted"], 1, "{out}");
    assert_eq!(system.ops(), want);
}

/// `retry render` at a frozen document deletes its loose images too (frozen ones kept), and its
/// record is reset, which empties `imagesPending`.
#[test]
fn retry_render_deletes_loose_images() {
    let mut view = whole(&["r-a"], &["l1".to_string(), "l2".to_string()]);
    view["references"]["images"] = json!(["i1"]);
    view["texts"] = json!(["dms:md"]);
    let rec = json!({ "id": "rrec", "_version": 2, "types": [{ "type": RR }],
                      "parts": [{ "type": RR, "attributes": { "documentId": ID, "mediaType": "application/pdf", "hasMd": true, "imagesPending": true } }],
                      "references": { "document": [ID] } });
    let mut system = Fake::new(view).with("rrec", rec.clone());
    system.query_items.push(rec);
    system.views.insert(
        "i1".into(),
        json!({ "id": "i1", "frozen": true, "types": [{ "type": "dms:Image" }], "references": { "document": [ID] } }),
    );
    system.views.insert("l1".into(), loose_image("l1", &["r-a"]));
    let mut l2 = loose_image("l2", &["r-a"]);
    l2["frozen"] = json!(true);
    system.views.insert("l2".into(), l2);
    let clerk = caller(&[("r-a", CLERK)]);
    let out = retry(&clerk, &system, &json!({ "id": ID, "what": "render" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "kept": 2 }));
    let ops = system.ops();
    assert_eq!(ops[0]["types"][RR]["imagesPending"], Value::Null);
    assert!(ops.contains(&json!({ "op": "delete", "id": "l1" })));
    assert!(!ops.iter().any(|o| o["op"] == "delete" && (o["id"] == "i1" || o["id"] == "l2")));
}

/// Clearing the parts of a frozen archive (the walk of `onGone`, `finishUnpack` and `retry`) deletes
/// its loose parts and keeps the frozen parts; a loose part bound to another archive is not deleted
/// (`dms.not_a_part`). `retry unpack` refuses a frozen archive since 0.7.0.
#[test]
fn retry_unpack_deletes_loose_parts() {
    let view = json!({ "id": ID, "frozen": true, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
                       "content": { "sha256": "abc", "mediaType": "application/zip" },
                       "references": { "parts": ["fp"], "looseParts": ["lp"] } });
    let rec = json!({ "id": "urec", "_version": 2, "types": [{ "type": "dms:UnpackRecord" }],
                      "parts": [{ "type": "dms:UnpackRecord", "attributes": { "documentId": ID, "unpackOutcome": "skipped", "unpackNote": "frozen" } }],
                      "references": { "document": [ID] } });
    let base = |lp_refs: Value| {
        let mut s = Fake::new(view.clone()).with("urec", rec.clone());
        s.query_items.push(rec.clone());
        s.views.insert(
            "fp".into(),
            json!({ "id": "fp", "frozen": true, "types": [{ "type": "dms:Document" }], "references": { "container": [ID] } }),
        );
        s.views.insert(
            "lp".into(),
            json!({ "id": "lp", "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Document" }],
                    "parts": [{ "type": "dms:Document", "attributes": { "title": "p", "looseOf": ID } }], "references": lp_refs }),
        );
        s
    };
    let clerk = caller(&[("r-a", CLERK)]);
    let system = base(json!({ "containerOf": [ID] }));
    let e = retry(&clerk, &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "dms.archive_frozen");
    let out = crate::parts::delete_parts(&system, ID, 50).unwrap();
    assert_eq!(out.kept, 1);
    assert!(system.ops().contains(&json!({ "op": "delete", "id": "lp" })));
    let system = base(json!({ "containerOf": ["another"] }));
    let e = crate::parts::delete_parts(&system, ID, 50).unwrap_err();
    assert!(e.contains("\"dms.not_a_part\""), "{e}");
}

/// A loose part of `ID` in `rooms`.
fn loose_part(id: &str, rooms: &[&str]) -> Value {
    json!({ "id": id, "rooms": rooms, "created_by": CARRIER_ACCOUNT, "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": id, "looseOf": ID } }], "references": { "containerOf": [ID] } })
}

/// Images linked to `ID` by `of` that are no loose objects of it: without `looseOf` (`fx`), with
/// `looseOf` but created by someone else (`fy`), created by the carrier for another whole (`fz`),
/// and one of someone else bound in both forms (`fb`).
fn foreign(system: &mut Fake, rooms: &[&str]) -> Vec<String> {
    let mut out = vec![];
    for (id, loose_of, by) in [
        ("fx", None, CARRIER_ACCOUNT),
        ("fy", Some(ID), "acct-user"),
        ("fz", Some("another"), CARRIER_ACCOUNT),
        ("fb", Some(ID), "acct-user"),
    ] {
        let mut v = loose_image(id, rooms);
        v["created_by"] = json!(by);
        match loose_of {
            Some(w) => v["parts"][0]["attributes"]["looseOf"] = json!(w),
            None => {
                v["parts"][0]["attributes"].as_object_mut().unwrap().remove("looseOf");
            }
        }
        if id == "fb" {
            v["references"]["document"] = json!([ID]);
        }
        system.views.insert(id.into(), v);
        out.push(id.to_string());
    }
    out
}

/// Only loose objects of the document move: what someone else linked by `of` (without `looseOf`,
/// with a `looseOf` of their own, or the carrier's for another whole) stays where it is and is
/// named in `skipped`, in `alignRooms` and in `file`; `file` asks no write right for it.
#[test]
fn objects_linked_by_others_are_never_moved() {
    let mut system = carrier(&["r-b"], 1, &["r-a"]);
    let fs = foreign(&mut system, &["r-a"]);
    let mut list = vec!["l000".to_string()];
    list.extend(fs.clone());
    system.views.get_mut(ID).unwrap()["references"]["looseImages"] = json!(list);
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 1, "removed": 1, "skipped": ["fx", "fy", "fz", "fb"] }));
    assert!(system.ops().iter().all(|o| o["id"] == "l000"), "{:?}", system.ops());
    // file: the document and its own loose image move, the others stay; no write right needed on them
    let mut system = carrier(&["r-a"], 1, &["r-a"]);
    foreign(&mut system, &["r-a"]);
    system.views.get_mut(ID).unwrap()["references"]["looseImages"] = json!(list);
    let writer = caller(&[("r-c", CLERK), ("l000", "write")]);
    let out = file(&writer, &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "rooms": ["r-a", "r-c"], "placed": 1, "removed": 0, "skipped": ["fx", "fy", "fz", "fb"] })
    );
    assert!(system.ops().iter().all(|o| o["id"] == ID || o["id"] == "l000"));
}

/// Neither `retry`, nor `onGone`, nor `sweepRecords` deletes what someone else linked or marked:
/// only loose objects the carrier created with `looseOf` naming the whole.
#[test]
fn objects_linked_by_others_are_never_deleted() {
    // retry render
    let mut system = Fake::new(whole(&["r-a"], &[]));
    let fs = foreign(&mut system, &["r-a"]);
    system.views.insert("l1".into(), loose_image("l1", &["r-a"]));
    let mut list = vec!["l1".to_string()];
    list.extend(fs);
    system.views.get_mut(ID).unwrap()["references"]["looseImages"] = json!(list);
    let rec = json!({ "id": "rrec", "_version": 2, "types": [{ "type": RR }],
                      "parts": [{ "type": RR, "attributes": { "documentId": ID, "mediaType": "application/pdf", "hasMd": true } }],
                      "references": { "document": [ID] } });
    system.views.insert("rrec".into(), rec.clone());
    system.query_items.push(rec);
    let clerk = caller(&[("r-a", CLERK)]);
    retry(&clerk, &system, &json!({ "id": ID, "what": "render" })).unwrap();
    let deleted: Vec<Value> = system
        .ops()
        .into_iter()
        .filter(|o| o["op"] == "delete")
        .map(|o| o["id"].clone())
        .collect();
    assert_eq!(deleted, vec![json!("l1")]);
    // the parts of a frozen archive: a part linked by containerOf without the mark stays, and is
    // no error
    let view = json!({ "id": ID, "frozen": true, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
                       "content": { "sha256": "abc", "mediaType": "application/zip" },
                       "references": { "looseParts": ["lp", "xp"] } });
    let rec = json!({ "id": "urec", "_version": 2, "types": [{ "type": "dms:UnpackRecord" }],
                      "parts": [{ "type": "dms:UnpackRecord", "attributes": { "documentId": ID } }],
                      "references": { "document": [ID] } });
    let mut system = Fake::new(view).with("urec", rec.clone());
    system.query_items.push(rec);
    system.views.insert("lp".into(), loose_part("lp", &["r-a"]));
    // someone else's with the mark; the carrier's without it; the carrier's for another archive;
    // someone else's bound in both forms (no dms.bad_binding: it is not the archive's own)
    let mut xp = loose_part("xp", &["r-a"]);
    xp["created_by"] = json!("acct-user");
    let mut xn = loose_part("xn", &["r-a"]);
    xn["parts"][0]["attributes"].as_object_mut().unwrap().remove("looseOf");
    let mut xf = loose_part("xf", &["r-a"]);
    xf["parts"][0]["attributes"]["looseOf"] = json!("another");
    let mut xb = loose_part("xb", &["r-a"]);
    xb["created_by"] = json!("acct-user");
    xb["references"]["container"] = json!([ID]);
    for (i, v) in [("xp", xp), ("xn", xn), ("xf", xf), ("xb", xb)] {
        system.views.insert(i.into(), v);
    }
    system.views.get_mut(ID).unwrap()["references"]["looseParts"] = json!(["lp", "xp", "xn", "xf", "xb"]);
    system.me = CARRIER_ACCOUNT.into();
    crate::parts::delete_parts(&system, ID, 50).unwrap();
    let ops = system.ops();
    assert!(ops.contains(&json!({ "op": "delete", "id": "lp" })));
    assert!(
        !ops.iter()
            .any(|o| ["xp", "xn", "xf", "xb"].contains(&o["id"].as_str().unwrap_or(""))),
        "{ops:?}"
    );
    // the archive's own loose part bound in both forms stays an error
    system.views.get_mut("lp").unwrap()["references"]["container"] = json!([ID]);
    let e = crate::parts::delete_parts(&system, ID, 50).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "dms.bad_binding");
    // onGone: looseOf set by a user on their own object
    let mut system = Fake::default();
    let mut forged = loose_image("forged", &["r-a"]);
    forged["created_by"] = json!("acct-user");
    for o in [loose_image("l1", &["r-a"]), forged] {
        system.views.insert(o["id"].as_str().unwrap().into(), o.clone());
        system.query_items.push(o);
    }
    let out = on_gone(&system, &json!({ "id": ID, "deleted": true })).unwrap();
    assert_eq!(out, json!({ "deleted": 1 }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": "l1" })]);
    // sweepRecords: the same mark on a user's object, its whole gone
    let mut system = sweeper();
    let mut forged = system.views["li"].clone();
    forged["id"] = json!("lu");
    forged["created_by"] = json!("acct-user");
    system.views.insert("lu".into(), forged.clone());
    system.query_items.push(forged);
    let out = sweep_records(&caller(&[("r-dms", CLERK)]), &system, &json!({ "after": "image:" })).unwrap();
    assert_eq!(out, json!({ "deleted": 1, "kept": 1, "next": "part:" }));
    assert_eq!(system.ops(), vec![json!({ "op": "delete", "id": "li" })]);
}

/// `file` moves the document and its loose objects in one order; a loose object bound in both
/// forms, or gone meanwhile, is passed over and named, and the rest moves with the document.
#[test]
fn file_moves_the_document_and_its_loose_objects_in_one_order() {
    let mut system = carrier(&["r-a"], 2, &["r-a"]);
    system.views.get_mut("l001").unwrap()["references"]["document"] = json!([ID]);
    system.views.get_mut(ID).unwrap()["references"]["looseImages"] = json!(["l000", "l001", "gone"]);
    let clerk = caller(&[("r-a", CLERK), ("r-c", CLERK)]);
    let out = file(&clerk, &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap();
    assert_eq!(
        out,
        json!({ "id": ID, "rooms": ["r-c"], "placed": 1, "removed": 1, "skipped": ["l001", "gone"] })
    );
    assert_eq!(system.orders.borrow().len(), 1, "one order");
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "move", "id": ID, "room": "r-c", "from": "r-a" }),
            json!({ "op": "place", "id": "l000", "room": "r-c" }),
            json!({ "op": "remove", "id": "l000", "room": "r-a" }),
        ]
    );
    // a failing order takes all of it back: the document does not move alone
    let mut system = carrier(&["r-a"], 2, &["r-a"]);
    system.fail_orders = Some(error("lock.held", "locked", json!({ "id": "l000" })));
    let e = super::fake::atomically(&[&system], || file(&clerk, &system, &json!({ "id": ID, "room": "r-c" }))).unwrap_err();
    assert!(e.contains("lock.held"), "{e}");
    assert!(system.ops().is_empty());
}

/// `file` with loose parts (`containerOf`) moves them as it does loose images.
#[test]
fn file_takes_loose_parts_along() {
    let mut system = carrier(&["r-a"], 1, &["r-a"]);
    system.views.insert("p1".into(), loose_part("p1", &["r-a"]));
    system.views.get_mut(ID).unwrap()["references"]["looseParts"] = json!(["p1"]);
    let clerk = caller(&[("r-a", CLERK), ("r-c", CLERK)]);
    let out = file(&clerk, &system, &json!({ "id": ID, "room": "r-c" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "rooms": ["r-a", "r-c"], "placed": 2, "removed": 0 }));
    assert!(system.ops().contains(&json!({ "op": "place", "id": "p1", "room": "r-c" })));
}

/// `alignRooms`: images and parts alike; a bad object does not stop the others; ids named twice
/// count once; an object that is not a document is refused before anything moves; `at` must be a
/// position; at most 50 ids are named in `skipped`.
#[test]
fn align_rooms_passes_over_bad_objects_and_refuses_non_documents() {
    let mut system = carrier(&["r-b"], 2, &["r-a"]);
    system.views.get_mut("l000").unwrap()["references"]["document"] = json!([ID]);
    system.views.insert("p1".into(), loose_part("p1", &["r-a"]));
    let refs = &mut system.views.get_mut(ID).unwrap()["references"];
    refs["looseImages"] = json!(["l000", "gone", "l001"]);
    refs["looseParts"] = json!(["p1"]);
    let reader = Fake::new(json!({ "id": ID })).with("l001", json!({ "id": "l001" }));
    let out = align_rooms(&reader, &system, &json!({ "ids": [ID, ID] })).unwrap();
    assert_eq!(out, json!({ "placed": 2, "removed": 2, "skipped": ["l000", "gone"] }));
    assert!(system.ops().contains(&json!({ "op": "place", "id": "p1", "room": "r-b" })));
    // a loose image named as the whole: not a document, nothing moves
    let system = carrier(&["r-b"], 2, &["r-a"]);
    let e = align_rooms(&reader, &system, &json!({ "ids": [ID, "l001"] })).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "dms.not_a_document");
    assert!(system.ops().is_empty());
    for at in [json!(-1), json!("x"), json!(1.5)] {
        let e = align_rooms(&reader, &system, &json!({ "id": ID, "at": at })).unwrap_err();
        assert_eq!(error_of(&e)["params"]["param"], "at", "{at}");
    }
    // 60 objects linked by others: 50 named
    let mut system = carrier(&["r-b"], 0, &[]);
    let ids: Vec<String> = (0..60).map(|i| format!("x{i:02}")).collect();
    for i in &ids {
        let mut v = loose_image(i, &["r-a"]);
        v["created_by"] = json!("acct-user");
        system.views.insert(i.clone(), v);
    }
    system.views.get_mut(ID).unwrap()["references"]["looseImages"] = json!(ids);
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out["skipped"].as_array().unwrap().len(), 50);
    assert_eq!((out["placed"].clone(), out.get("more")), (json!(0), None));
}

/// At most 500 objects read per call: past them `more` and `next` with the position, and the
/// next call goes on from there instead of reading the first ones again.
#[test]
fn align_rooms_reads_500_per_call_and_goes_on_from_next() {
    let mut system = carrier(&["r-a"], 510, &["r-a"]);
    for i in 500..510 {
        system.views.insert(format!("l{i:03}"), loose_image(&format!("l{i:03}"), &["r-b"]));
    }
    // the ids are listed in full by `ends` (the view cuts them at 100)
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(
        out,
        json!({ "placed": 0, "removed": 0, "more": true, "next": { "id": ID, "at": 500 } })
    );
    assert!(system.ops().is_empty());
    let out = align_rooms(&reader, &system, &out["next"]).unwrap();
    assert_eq!(out, json!({ "placed": 10, "removed": 10 }));
    // with ids: next names the documents not done yet
    const OTHER: &str = "00000000-0000-0000-0000-000000000002";
    let mut system = carrier(&["r-a"], 510, &["r-b"]);
    let mut other = whole(&["r-c"], &[]);
    other["id"] = json!(OTHER);
    system.views.insert(OTHER.into(), other);
    let reader = Fake::new(json!({ "id": ID })).with(OTHER, json!({ "id": OTHER }));
    let out = align_rooms(&reader, &system, &json!({ "ids": [ID, OTHER] })).unwrap();
    assert_eq!(out["next"], json!({ "ids": [ID, OTHER], "at": 25 }));
}

/// Image links inside code blocks are rewritten as well; reference links and `<img>` stay.
#[test]
fn relink_images_works_on_inline_links_only() {
    let md = "```\n![a](images/x.png/x.png)\n```\n![r][x]\n\n[x]: images/x.png/x.png\n<img src=\"images/x.png/x.png\">";
    assert_eq!(
        relink_images(md, &["x.png"]),
        "```\n![a](loose-images/x.png/x.png)\n```\n![r][x]\n\n[x]: images/x.png/x.png\n<img src=\"images/x.png/x.png\">"
    );
}

/// `at` past the end of the list aligns nothing; a cursor can stop in the second document of
/// `ids`, and `next` then names only the documents not done yet.
#[test]
fn align_rooms_cursor_past_the_end_and_in_the_second_document() {
    let system = carrier(&["r-b"], 2, &["r-a"]);
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID, "at": 99 })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }));
    assert!(system.ops().is_empty());
    // ID: 10 loose images (20 movements), OTHER: 30 (60 movements)
    const OTHER: &str = "00000000-0000-0000-0000-000000000002";
    let mut system = carrier(&["r-b"], 10, &["r-a"]);
    let ids: Vec<String> = (0..30).map(|i| format!("m{i:02}")).collect();
    let mut other = whole(&["r-c"], &ids);
    other["id"] = json!(OTHER);
    system.views.insert(OTHER.into(), other);
    for i in &ids {
        let mut m = loose_image(i, &["r-a"]);
        m["references"]["of"] = json!([OTHER]);
        m["parts"][0]["attributes"]["looseOf"] = json!(OTHER);
        system.views.insert(i.clone(), m);
    }
    let reader = Fake::new(json!({ "id": ID })).with(OTHER, json!({ "id": OTHER }));
    let out = align_rooms(&reader, &system, &json!({ "ids": [ID, OTHER] })).unwrap();
    assert_eq!(
        out,
        json!({ "placed": 25, "removed": 25, "more": true, "next": { "ids": [OTHER], "at": 15 } })
    );
    let out = align_rooms(&reader, &system, &out["next"]).unwrap();
    assert_eq!(out, json!({ "placed": 15, "removed": 15 }));
    let out = align_rooms(&reader, &system, &json!({ "ids": [ID, OTHER] })).unwrap();
    assert_eq!(out, json!({ "placed": 0, "removed": 0 }), "all in step");
}

/// A mail attachment as the kernel shows it: its type is a subtype of `dms:Document` declared by
/// another module, `types` lists the attached subtype, and `parts` the part of `dms:Document`
/// (the supertype's attributes) next to its own. It counts as a document; so does a view that
/// lists both types.
#[test]
fn align_rooms_takes_an_object_of_a_subtype_of_document() {
    for types in [
        json!([{ "type": "mail:MailAttachment", "implied": false }]),
        json!([{ "type": "dms:Document", "implied": false }, { "type": "mail:MailAttachment", "implied": false }]),
    ] {
        let mut system = carrier(&["r-b"], 0, &[]);
        let v = system.views.get_mut(ID).unwrap();
        v["types"] = types.clone();
        v["parts"] = json!([
            { "type": "dms:Document", "attributes": { "title": "invoice.pdf" } },
            { "type": "mail:MailAttachment", "attributes": {} },
        ]);
        let reader = Fake::new(json!({ "id": ID }));
        let out = align_rooms(&reader, &system, &json!({ "ids": [ID] }));
        assert!(out.is_ok(), "{types}: {out:?}");
    }
    // an object without a part of dms:Document is still refused
    let mut system = carrier(&["r-b"], 0, &[]);
    let v = system.views.get_mut(ID).unwrap();
    v["types"] = json!([{ "type": "dms:Image" }]);
    v["parts"] = json!([{ "type": "dms:Image", "attributes": {} }]);
    let e = align_rooms(&Fake::new(json!({ "id": ID })), &system, &json!({ "ids": [ID] })).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "dms.not_a_document");
}
