//! The ends that take one target: the kernel counts their targets only at the end of an order, so
//! `guardChannel` refuses a link at such an end that holds a target already, for every caller.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, guard_links};
use crate::guard_channel;

const D: &str = "d-linked";
const FREE: &str = "d-free";
const C1: &str = "c-one";
const C2: &str = "c-two";
const C3: &str = "c-roomless";
const R1: &str = "r-one";
const R2: &str = "r-two";
const R3: &str = "r-free";
const S1: &str = "s-one";
const S2: &str = "s-two";

fn err(e: &str) -> Value {
    serde_json::from_str(e).unwrap()
}

fn carriers() -> Vec<String> {
    vec![CARRIER_ACCOUNT.to_string()]
}

fn document(id: &str, refs: Value) -> Value {
    json!({ "id": id, "rooms": [R1], "types": [{ "type": "dms:Document" }], "references": refs })
}

fn channel(id: &str, room: Option<&str>) -> Value {
    let refs = room.map_or(json!({}), |r| json!({ "channelRoom": [r] }));
    json!({ "id": id, "types": [{ "type": "dms:Channel" }], "parts": [{ "type": "dms:Channel", "attributes": {} }], "references": refs })
}

fn room(id: &str, channel: Option<&str>) -> Value {
    let refs = channel.map_or(json!({}), |c| json!({ "channel": [c] }));
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

/// A document linked at every end that takes one target, one without links, two channels with
/// their rooms, a channel without a room, a free room and two scan sources.
fn views() -> HashMap<String, Value> {
    let mut v = HashMap::new();
    v.insert(
        D.into(),
        document(D, json!({ "channel": [C1], "source": [S1], "releasedFrom": [C2] })),
    );
    v.insert(FREE.into(), document(FREE, json!({})));
    v.insert(C1.into(), channel(C1, Some(R1)));
    v.insert(C2.into(), channel(C2, Some(R2)));
    v.insert(C3.into(), channel(C3, None));
    v.insert(R1.into(), room(R1, Some(C1)));
    v.insert(R2.into(), room(R2, Some(C2)));
    v.insert(R3.into(), room(R3, None));
    for s in [S1, S2] {
        v.insert(
            s.into(),
            json!({ "id": s, "types": [{ "type": "dms:ScanSource" }, { "type": "dms:Channel" }], "references": {} }),
        );
    }
    v
}

fn system() -> Fake {
    Fake {
        views: views(),
        ..Fake::default()
    }
}

/// A clerk: reads and writes documents and channels (not a carrier).
fn clerk() -> Fake {
    Fake {
        me: "acct-clerk".into(),
        may: vec![
            "read@dms:Document".into(),
            "write@dms:Document".into(),
            "read@dms:Channel".into(),
            "write@dms:Channel".into(),
        ],
        ..Fake::default()
    }
}

fn link(reference: &str, type_: &str, id: &str, other: &str) -> Value {
    let end = match (reference, type_) {
        ("dms:Channel.channelReleased", "dms:Document") => "releasedFrom".to_string(),
        _ => reference.rsplit_once('.').unwrap().1.to_string(),
    };
    json!({ "phase": "before", "on": "link", "type": type_, "id": id, "end": end, "other": other, "reference": reference, "op": {} })
}

/// A second channel, source, released-from channel or room, and a room that is another channel's
/// already: refused for the module's carriers, naming the end that is taken. Anyone else gets the
/// same answer whether the end is taken or free, so the answer tells nothing about the object.
#[test]
fn a_second_target_is_refused_for_every_caller() {
    let s = system();
    let managed = |p: &Value| guard_channel(&clerk(), &s, &carriers(), p).unwrap_err();
    for (p, what) in [
        (link("dms:Document.channel", "dms:Document", D, C2), "channel"),
        (link("dms:Document.source", "dms:Document", D, S2), "source"),
        (link("dms:Channel.channelReleased", "dms:Channel", C1, D), "releasedFrom"),
        (link("dms:Channel.channelReleased", "dms:Document", D, C1), "releasedFrom"),
        (link("dms:Channel.channelRoom", "dms:Channel", C2, R3), "channelRoom"),
        (link("dms:Channel.channelRoom", "dms:Channel", C3, R2), "channel"),
    ] {
        let e = err(&guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap_err());
        assert_eq!(e["error_id"], "dms.channel_managed", "{p}");
        assert_eq!(e["params"]["what"], what, "{p}");
        assert!(e["description"].as_str().unwrap().contains("holds one already"), "{p}: {e}");
        // the clerk: the general refusal, the same as at a free end of the same link
        let e = err(&managed(&p));
        assert!(e["description"].as_str().unwrap().contains("set by the module only"), "{p}: {e}");
        let mut free = p.clone();
        let (id, other) = (p["id"].as_str().unwrap(), p["other"].as_str().unwrap());
        let swap = |x: &str| -> String {
            match x {
                D => FREE,
                C2 if p["reference"] == "dms:Channel.channelRoom" => C3,
                R2 => R3,
                x => x,
            }
            .to_string()
        };
        free["id"] = json!(swap(id));
        free["other"] = json!(swap(other));
        assert_eq!(managed(&p), managed(&free), "{p}");
    }
    // the same links where the end is free: the carriers pass, anyone else is refused as before
    for p in [
        link("dms:Document.channel", "dms:Document", FREE, C2),
        link("dms:Document.source", "dms:Document", FREE, S2),
        link("dms:Channel.channelReleased", "dms:Channel", C1, FREE),
        link("dms:Channel.channelReleased", "dms:Document", FREE, C1),
        link("dms:Channel.channelRoom", "dms:Channel", C3, R3),
    ] {
        assert_eq!(guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap(), json!({}), "{p}");
        let e = err(&guard_channel(&clerk(), &s, &carriers(), &p).unwrap_err());
        assert_eq!(e["error_id"], "dms.channel_managed", "{p}");
        assert!(e["description"].as_str().unwrap().contains("set by the module only"), "{p}: {e}");
    }
    // an unlink is never a second target
    let mut p = link("dms:Document.channel", "dms:Document", D, C1);
    p["on"] = json!("unlink");
    assert_eq!(guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap(), json!({}));
    // an object the carrier does not see holds nothing; a read that fails otherwise refuses
    let p = link("dms:Document.channel", "dms:Document", "d-unknown", C2);
    assert_eq!(guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap(), json!({}));
    let failing = Fake {
        fail_get: vec![FREE.into()],
        ..system()
    };
    let p = link("dms:Document.channel", "dms:Document", FREE, C2);
    assert_eq!(
        err(&guard_channel(&Fake::default(), &failing, &carriers(), &p).unwrap_err())["error_id"],
        "kernel.unavailable"
    );
}

/// Linking a second target and ending the first one later in the same order (when the kernel
/// would count one target at the end): refused at the link, for a carrier as for a clerk.
#[test]
fn a_link_before_the_unlink_of_the_first_is_refused_at_the_link() {
    let swaps = [
        vec![
            json!({ "op": "link", "reference": "dms:Document.channel", "from": D, "to": C2 }),
            json!({ "op": "unlink", "id": D, "end": "channel", "target": C1 }),
        ],
        vec![
            json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": C1, "to": R3 }),
            json!({ "op": "unlink", "id": C1, "end": "channelRoom", "target": R1 }),
        ],
        vec![
            json!({ "op": "link", "reference": "dms:Channel.channelReleased", "from": C1, "to": D }),
            json!({ "op": "unlink", "id": C2, "end": "channelReleased", "target": D }),
        ],
        vec![
            json!({ "op": "link", "reference": "dms:Document.source", "from": D, "to": S2 }),
            json!({ "op": "unlink", "id": D, "end": "source", "target": S1 }),
        ],
    ];
    for ops in &swaps {
        for caller in [Fake::default(), clerk()] {
            let (at, e) = guard_links(&caller, &carriers(), &views(), ops).unwrap_err();
            assert_eq!(at, 0, "{ops:?}");
            assert_eq!(err(&e)["error_id"], "dms.channel_managed", "{ops:?}");
        }
    }
    // the other way round, the earlier link ended first: the carriers pass
    for ops in &swaps {
        let reversed: Vec<Value> = ops.iter().rev().cloned().collect();
        guard_links(&Fake::default(), &carriers(), &views(), &reversed).unwrap();
    }
    // a second room for a channel, then a third: refused at the second already
    let ops = [
        json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": C3, "to": R3 }),
        json!({ "op": "link", "reference": "dms:Channel.channelRoom", "from": C3, "to": R2 }),
    ];
    let (at, _) = guard_links(&Fake::default(), &carriers(), &views(), &ops).unwrap_err();
    assert_eq!(at, 1);
}

/// The deprecated `source` of a document, from which `upgradeStock` links `channel` (and with it
/// the room of the document): only the module's carriers link or unlink it; a clerk who writes
/// every document gets `dms.channel_managed`, a caller who sees neither the document nor where it
/// could create one the kernel's own answer.
#[test]
fn only_the_carriers_link_the_source() {
    let s = system();
    for on in ["link", "unlink"] {
        let mut p = link("dms:Document.source", "dms:Document", FREE, S2);
        p["on"] = json!(on);
        let e = err(&guard_channel(&clerk(), &s, &carriers(), &p).unwrap_err());
        assert_eq!(e["error_id"], "dms.channel_managed", "{on}");
        assert_eq!(e["params"]["what"], "source", "{on}");
        assert_eq!(guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap(), json!({}), "{on}");
        let stranger = Fake {
            me: "acct-stranger".into(),
            ..Fake::default()
        };
        assert_eq!(guard_channel(&stranger, &s, &carriers(), &p).unwrap(), json!({}), "{on}");
    }
    // the hooks are declared at both operations
    let module = include_str!("../../../../i3cm/module.ts");
    for on in ["link", "unlink"] {
        assert!(
            module.contains(&format!(
                r#"{{ type: "dms:Document", on: "{on}", end: "source", phase: "before", op: "guardChannel" }}"#
            )),
            "{on}"
        );
    }
}

/// A view that lists two targets at an end that takes one (a second link standing inside an
/// order) decides nothing for either: a channel with two rooms has none for the readers, the
/// filing and deliveries.
#[test]
fn two_targets_decide_nothing() {
    let mut v = channel(C1, Some(R1));
    v["references"]["channelRoom"] = json!([R1, R2]);
    assert_eq!(crate::channel::Channel::of(&v).unwrap().room, None);
    assert_eq!(crate::view::sole(&v, "channelRoom"), None);
    assert_eq!(crate::view::sole(&channel(C1, Some(R1)), "channelRoom"), Some(R1.to_string()));
    assert_eq!(crate::view::sole(&channel(C3, None), "channelRoom"), None);
}

/// The reader hook grants nothing at a channel whose view lists two rooms.
#[test]
fn readers_get_no_grant_at_a_channel_with_two_rooms() {
    let mut v = channel(C1, Some(R1));
    v["references"]["channelRoom"] = json!([R1, R2]);
    let grantor = Fake::default().with(C1, v);
    let p = json!({ "phase": "after", "on": "link", "type": "dms:Channel", "id": C1, "end": "channelReaders", "other": "g-readers",
                    "reference": "dms:Channel.channelReaders", "op": {} });
    let out = crate::readers::keep_readers(&grantor, &grantor, &p).unwrap();
    assert_eq!(out, json!({ "granted": 0, "revoked": 0 }));
    assert!(grantor.orders.borrow().is_empty());
}

/// An end the kernel leaves out of the view as ambiguous counts as taken, at the object and at
/// the room; a channel listed at the room that cannot be read refuses the link.
#[test]
fn an_ambiguous_end_or_an_unreadable_channel_counts_as_taken() {
    let mut s = system();
    s.views.get_mut(FREE).unwrap()["referencesAmbiguous"] = json!(["channel"]);
    s.views.get_mut(R3).unwrap()["referencesAmbiguous"] = json!(["channel"]);
    for (p, what) in [
        (link("dms:Document.channel", "dms:Document", FREE, C2), "channel"),
        (link("dms:Channel.channelRoom", "dms:Channel", C3, R3), "channel"),
    ] {
        let e = err(&guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap_err());
        assert_eq!(e["params"]["what"], what, "{p}");
    }
    let mut s = system();
    s.views.get_mut(R3).unwrap()["references"]["channel"] = json!(["c-unreadable"]);
    s.fail_get = vec!["c-unreadable".into()];
    let p = link("dms:Channel.channelRoom", "dms:Channel", C3, R3);
    assert_eq!(
        err(&guard_channel(&Fake::default(), &s, &carriers(), &p).unwrap_err())["error_id"],
        "kernel.unavailable"
    );
}
