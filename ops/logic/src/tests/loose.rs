use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::file::file;
use crate::loose::{image_form, part_form, relink_images};
use crate::{align_rooms, error, on_gone, retry, status_of, sweep_records};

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
    json!({ "id": id, "rooms": rooms, "types": [{ "type": "dms:Image" }],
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
    assert_eq!((part_form(true).link, part_form(true).loose), ("dms:Document.containerOf", true));
    assert_eq!((part_form(false).link, part_form(false).loose), ("dms:Document.container", false));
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

/// `{id}` aligns the loose objects directly at the document, not those of its parts.
#[test]
fn align_rooms_does_not_go_through_parts() {
    let mut system = carrier(&["r-b"], 0, &[]);
    system.views.get_mut(ID).unwrap()["references"]["parts"] = json!(["p1"]);
    system.views.insert(
        "p1".into(),
        json!({ "id": "p1", "frozen": true, "rooms": ["r-b"], "types": [{ "type": "dms:Document" }], "references": { "container": [ID], "looseImages": ["pl"] } }),
    );
    system.views.insert("pl".into(), loose_image("pl", &["r-a"]));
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
    assert_eq!(out, json!({ "placed": 50, "removed": 0, "more": true }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 10, "removed": 0 }));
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
        json!({ "id": ID, "rooms": ["r-c"], "placed": 25, "removed": 25, "more": true })
    );
    let e = file(&clerk, &system, &json!({ "id": ID, "room": "r-c", "from": "r-a" })).unwrap_err();
    assert_eq!(error_of(&e)["params"]["param"], "from");
    let reader = Fake::new(json!({ "id": ID }));
    let out = align_rooms(&reader, &system, &json!({ "id": ID })).unwrap();
    assert_eq!(out, json!({ "placed": 25, "removed": 25, "more": true }));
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

/// The sweeper for loose objects: images and parts, read as the carrier.
fn sweeper() -> Fake {
    let image = |id: &str, loose_of: Option<&str>, refs: Value, frozen: bool| {
        let mut attrs = json!({ "name": id });
        if let Some(w) = loose_of {
            attrs["looseOf"] = json!(w);
        }
        json!({ "id": id, "frozen": frozen, "types": [{ "type": "dms:Image" }], "parts": [{ "type": "dms:Image", "attributes": attrs }], "references": refs })
    };
    let doc = |id: &str, loose_of: Option<&str>, refs: Value| {
        let mut attrs = json!({ "title": id, "archiveId": "gone-a" });
        if let Some(w) = loose_of {
            attrs["looseOf"] = json!(w);
        }
        json!({ "id": id, "types": [{ "type": "dms:Document" }], "parts": [{ "type": "dms:Document", "attributes": attrs }], "references": refs })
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
    assert_eq!(out, json!({ "deleted": 1 }));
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
        json!({ "id": id, "frozen": frozen, "types": [{ "type": "dms:Image" }],
                "parts": [{ "type": "dms:Image", "attributes": { "name": id, "looseOf": w } }], "references": {} })
    };
    let mut system = Fake::default();
    let mut objects: Vec<Value> = (0..60).map(|i| image(&format!("l{i:02}"), ID, false)).collect();
    objects.insert(0, image("frozen", ID, true));
    objects.push(image("other", "someone-else", false));
    objects.push(json!({ "id": "lp", "types": [{ "type": "dms:Document" }],
                         "parts": [{ "type": "dms:Document", "attributes": { "title": "p", "looseOf": ID } }], "references": {} }));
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
        json!({ "id": "lp", "types": [{ "type": "dms:Document" }],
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

/// `retry unpack` at a frozen archive deletes its loose parts and keeps the frozen parts; a loose
/// part bound to another archive is not deleted (`dms.not_a_part`).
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
            json!({ "id": "lp", "types": [{ "type": "dms:Document" }], "references": lp_refs }),
        );
        s
    };
    let clerk = caller(&[("r-a", CLERK)]);
    let system = base(json!({ "containerOf": [ID] }));
    let out = retry(&clerk, &system, &json!({ "id": ID, "what": "unpack" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "kept": 1 }));
    assert!(system.ops().contains(&json!({ "op": "delete", "id": "lp" })));
    let system = base(json!({ "containerOf": ["another"] }));
    let e = retry(&clerk, &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert!(e.contains("\"dms.not_a_part\""), "{e}");
    // a frozen archive closed by an earlier version, without parts: back in the work list
    let mut view = view.clone();
    view["references"] = json!({});
    let mut system = Fake::new(view).with("urec", rec.clone());
    system.query_items.push(rec.clone());
    let out = retry(&clerk, &system, &json!({ "id": ID, "what": "unpack" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "kept": 0 }));
    let update = &system.ops()[0];
    assert_eq!(
        (update["id"].as_str(), &update["types"]["dms:UnpackRecord"]["unpackNote"]),
        (Some("urec"), &Value::Null)
    );
    assert_eq!(update["types"]["dms:UnpackRecord"]["unpackOutcome"], Value::Null);
}
