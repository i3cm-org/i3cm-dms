//! `guardPlacement`, the hook before `place` and `remove` of a document: the rules of `file` for
//! moves past it.

use serde_json::{Value, json};

use super::fake::Fake;
use crate::guard_placement;

const CARRIER: &str = "acct-dms-system";

fn system() -> Fake {
    let room = |id: &str, parent: &str, channel: Option<&str>| {
        let mut v = json!({ "id": id, "types": [{ "type": "base:Room" }], "references": { "parent": [parent] } });
        if let Some(c) = channel {
            v["references"]["channel"] = json!([c]);
        }
        v
    };
    let channel = |id: &str, room: &str| json!({ "id": id, "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": [room] } });
    let mut s = Fake::default()
        .with("room-ch", room("room-ch", "room-dms", Some("ch-1")))
        .with("ch-1", channel("ch-1", "room-ch"))
        .with("room-mail", room("room-mail", "room-mailboxes", Some("ch-m")))
        .with("ch-m", channel("ch-m", "room-mail"))
        .with("room-p", room("room-p", "room-projects", None))
        .with("doc-1", json!({ "id": "doc-1", "types": [{ "type": "dms:Document" }] }))
        .with(
            "doc-f",
            json!({ "id": "doc-f", "types": [{ "type": "dms:Document" }], "frozen": true }),
        );
    s.rooms = json!({ "dms": "room-dms", "dms-work": "room-work", "dms-nobody": "room-nobody" });
    s
}

/// A person who may write `doc-1`, or not.
fn person(writes: bool) -> Fake {
    let mut c = Fake {
        me: PERSON.into(),
        ..Fake::default()
    };
    if writes {
        c.may_on = vec![("doc-1".into(), "write@dms:Document".into())];
    }
    c
}

/// The hook's input as the kernel gives it; `by`, the acting account, is always set.
fn hook(on: &str, object: &str, room: &str, by: &str) -> Value {
    json!({ "phase": "before", "on": on, "type": "dms:Document", "object": object, "room": room, "by": by })
}

const PERSON: &str = "acct-person";

fn carriers() -> Vec<String> {
    vec![CARRIER.to_string(), "acct-dms-rooms".to_string(), "acct-dms-facets".to_string()]
}

/// A writer of the document moves it between ordinary rooms, also into the room of a channel
/// another module adopted (a mailbox): that room is its module's business.
#[test]
fn a_writer_moves_between_ordinary_rooms() {
    let s = system();
    for (on, room) in [
        ("place", "room-p"),
        ("remove", "room-p"),
        ("place", "room-mail"),
        ("remove", "room-mail"),
    ] {
        assert_eq!(
            guard_placement(&person(true), &s, &carriers(), &hook(on, "doc-1", room, PERSON)).unwrap(),
            json!({}),
            "{on} {room}"
        );
    }
}

/// The module's reserved rooms and the rooms of its channels take no placement and give none up.
#[test]
fn reserved_rooms_and_channel_rooms_are_refused() {
    let s = system();
    for on in ["place", "remove"] {
        for room in ["room-ch", "room-work", "room-nobody"] {
            let e = guard_placement(&person(true), &s, &carriers(), &hook(on, "doc-1", room, PERSON)).unwrap_err();
            assert!(e.contains("dms.reserved_room") && e.contains(room), "{on} {room}: {e}");
        }
    }
}

/// A document that is not frozen moves only for whoever may write it; a frozen one for anyone
/// the kernel lets move it.
#[test]
fn a_document_not_frozen_needs_the_write_right() {
    let s = system();
    let e = guard_placement(&person(false), &s, &carriers(), &hook("place", "doc-1", "room-p", PERSON)).unwrap_err();
    assert!(
        e.contains("rights.denied") && e.contains("write") && e.contains("dms:Document"),
        "{e}"
    );
    assert!(guard_placement(&person(false), &s, &carriers(), &hook("remove", "doc-f", "room-p", PERSON)).is_ok());
}

/// The module's carriers pass, also into the rooms of channels: the acting account `by` decides,
/// not the hook's identity.
#[test]
fn the_module_carriers_pass() {
    let s = system();
    assert!(guard_placement(&person(false), &s, &carriers(), &hook("place", "doc-1", "room-ch", CARRIER)).is_ok());
    assert!(guard_placement(&person(false), &s, &carriers(), &hook("remove", "doc-1", "room-work", CARRIER)).is_ok());
    // the hook's identity being a carrier does not let a person's move pass
    let carrier = Fake {
        me: CARRIER.into(),
        ..Fake::default()
    };
    let e = guard_placement(&carrier, &s, &carriers(), &hook("remove", "doc-1", "room-work", PERSON)).unwrap_err();
    assert!(e.contains("dms.reserved_room"), "{e}");
    assert!(s.ops().is_empty(), "the hook writes nothing");
}

/// Without `by` the hook refuses: the kernel always names the acting account.
#[test]
fn by_is_required() {
    let s = system();
    let e = guard_placement(
        &person(true),
        &s,
        &carriers(),
        &json!({ "phase": "before", "on": "place", "type": "dms:Document", "object": "doc-1", "room": "room-p" }),
    )
    .unwrap_err();
    assert!(e.contains("\"param\":\"by\""), "{e}");
}
