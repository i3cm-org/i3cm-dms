//! `setChannelReaders`: the readers of a channel are the holders of the seat `readers` of its
//! room, seated and unseated by the module's carrier after the checks.

use serde_json::{Value, json};

use super::fake::Fake;
use crate::{Host, set_channel_readers};

const ROOM: &str = "room-ch";
const CH: &str = "ch-1";

fn room_view(id: &str, parent: &str, channel: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": { "parent": [parent], "channel": [channel] } })
}

fn channel_view(id: &str, room: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Channel" }], "references": { "channelRoom": [room] } })
}

/// The carrier `system`: reads the module room, a channel room the module made (`room-ch` with
/// `ch-1`) and an adopted channel's room elsewhere (`room-mail` with `ch-m`).
fn system() -> Fake {
    let mut s = Fake::default()
        .with(ROOM, room_view(ROOM, "room-dms", CH))
        .with(CH, channel_view(CH, ROOM))
        .with("room-mail", room_view("room-mail", "room-mailboxes", "ch-m"))
        .with("ch-m", channel_view("ch-m", "room-mail"))
        .with(
            "room-plain",
            json!({ "id": "room-plain", "types": [{ "type": "base:Room" }], "references": { "parent": ["room-dms"] } }),
        );
    s.rooms = json!({ "dms": "room-dms", "dms-work": "room-work", "dms-nobody": "room-nobody" });
    s
}

/// A channel admin (`create@dms:Channel` at the module room) who reads both channels and the
/// holders `g-1` and `g-2`.
fn admin() -> Fake {
    let mut c = Fake::default()
        .with(CH, channel_view(CH, ROOM))
        .with("ch-m", channel_view("ch-m", "room-mail"));
    c.may_on = vec![("room-dms".into(), "create@dms:Channel".into())];
    c.may_caller_on = vec![("g-1".into(), "read".into()), ("g-2".into(), "read".into())];
    c
}

fn p(holder: &str, change: &str) -> Value {
    json!({ "room": ROOM, "seat": "readers", "holder": holder, "change": change })
}

#[test]
fn a_channel_admin_seats_a_reader_as_the_carrier() {
    let s = system();
    let out = set_channel_readers(&admin(), &s, &p("g-1", "seat")).unwrap();
    assert_eq!(out, json!({ "channel": CH, "readers": ["g-1"] }));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "seat", "room": ROOM, "seat": "readers", "holder": "g-1" })]
    );
    // a second reader comes beside the first (`add` is the same as `seat`)
    let out = set_channel_readers(&admin(), &s, &p("g-2", "add")).unwrap();
    assert_eq!(out, json!({ "channel": CH, "readers": ["g-1", "g-2"] }));
}

/// Seating a holder already seated writes nothing, nor does unseating one not seated.
#[test]
fn seating_twice_writes_nothing() {
    let s = system();
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-1".into()]);
    let out = set_channel_readers(&admin(), &s, &p("g-1", "seat")).unwrap();
    assert_eq!(out, json!({ "channel": CH, "readers": ["g-1"] }));
    assert!(s.ops().is_empty());
    let out = set_channel_readers(&admin(), &s, &p("g-2", "remove")).unwrap();
    assert_eq!(out, json!({ "channel": CH, "readers": ["g-1"] }));
    assert!(s.ops().is_empty());
}

#[test]
fn a_channel_admin_unseats_a_reader() {
    let s = system();
    s.seats
        .borrow_mut()
        .insert((ROOM.into(), "readers".into()), vec!["g-1".into(), "g-2".into()]);
    let out = set_channel_readers(&admin(), &s, &p("g-1", "unseat")).unwrap();
    assert_eq!(out, json!({ "channel": CH, "readers": ["g-2"] }));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unseat", "room": ROOM, "seat": "readers", "holder": "g-1" })]
    );
}

/// Only a channel admin seats readers.
#[test]
fn only_a_channel_admin_seats_readers() {
    let s = system();
    let mut other = admin();
    other.may_on.clear();
    let e = set_channel_readers(&other, &s, &p("g-1", "add")).unwrap_err();
    assert!(e.contains("dms.channel_managed") && e.contains("channelAdmin"), "{e}");
    assert!(s.ops().is_empty());
}

/// Only at a channel the module made: an adopted channel's readers are its module's business; a
/// room that is no channel's is refused as a parameter.
#[test]
fn only_at_a_channel_the_module_made() {
    let s = system();
    let e = set_channel_readers(
        &admin(),
        &s,
        &json!({ "room": "room-mail", "seat": "readers", "holder": "g-1", "change": "add" }),
    )
    .unwrap_err();
    assert!(e.contains("dms.channel_managed") && e.contains("adopted"), "{e}");
    let e = set_channel_readers(
        &admin(),
        &s,
        &json!({ "room": "room-plain", "seat": "readers", "holder": "g-1", "change": "add" }),
    )
    .unwrap_err();
    assert!(e.contains("dms.bad_params") && e.contains("\"param\":\"room\""), "{e}");
    let e = set_channel_readers(
        &admin(),
        &s,
        &json!({ "room": "room-none", "seat": "readers", "holder": "g-1", "change": "add" }),
    )
    .unwrap_err();
    assert!(e.contains("object.not_found"), "{e}");
    assert!(s.ops().is_empty());
}

/// A room that lists two channels (a second link standing inside an order) is the room of
/// neither: nothing is seated, the answer names the end.
#[test]
fn a_room_with_two_channels_seats_no_one() {
    let mut s = system();
    s.views.get_mut(ROOM).unwrap()["references"]["channel"] = json!([CH, "ch-2"]);
    s.views.insert("ch-2".into(), channel_view("ch-2", ROOM));
    let e = set_channel_readers(&admin(), &s, &p("g-1", "seat")).unwrap_err();
    assert!(e.contains("dms.channel_managed") && e.contains("\"what\":\"channel\""), "{e}");
    assert!(s.ops().is_empty());
}

/// The caller must read the holder (asked of the kernel for the caller): an unreadable holder is
/// answered as an unknown id, and nothing is written.
#[test]
fn the_caller_reads_the_holder() {
    let s = system();
    let e = set_channel_readers(&admin(), &s, &p("g-9", "add")).unwrap_err();
    assert!(e.contains("object.not_found") && e.contains("g-9"), "{e}");
    assert!(s.ops().is_empty());
}

/// An agent a person invited seats no one: the kernel's `may-caller` is false for such a caller,
/// so the module answers `object.not_found` for the holder and sends no order. Should an order
/// still reach the kernel's own refusal (`grant.reserved`, reason `delegated`), that refusal is
/// the answer and nothing changes.
#[test]
fn an_invited_agent_seats_no_one() {
    let mut agent = admin();
    agent.may_caller_on.clear();
    let s = system();
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-2".into()]);
    for (holder, change) in [("g-1", "add"), ("g-2", "remove")] {
        let e = set_channel_readers(&agent, &s, &p(holder, change)).unwrap_err();
        assert!(e.contains("object.not_found") && e.contains(holder), "{change}: {e}");
    }
    assert!(s.ops().is_empty());
    let mut s = system();
    s.delegated = true;
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-2".into()]);
    let e = set_channel_readers(&admin(), &s, &p("g-1", "add")).unwrap_err();
    assert!(e.contains("grant.reserved") && e.contains("\"reason\":\"delegated\""), "{e}");
    // nothing changed at the seat
    assert_eq!(
        s.seat_holders(ROOM, Some("readers")).unwrap(),
        json!({ "seats": [{ "name": "readers", "holders": [{ "id": "g-2", "type": "group" }] }] })
    );
}

/// The holders are read as the kernel answers them, accounts beside groups.
#[test]
fn accounts_and_groups_are_holders() {
    let s = system();
    s.seats
        .borrow_mut()
        .insert((ROOM.into(), "readers".into()), vec!["acct-7".into(), "g-1".into()]);
    s.seats.borrow_mut().insert((ROOM.into(), "einvoice".into()), vec!["acct-9".into()]);
    let out = set_channel_readers(&admin(), &s, &p("g-2", "add")).unwrap();
    assert_eq!(out, json!({ "channel": CH, "readers": ["acct-7", "g-1", "g-2"] }));
}

/// The operation seats only `readers`, with `change` seat or unseat (add or remove the same).
#[test]
fn only_the_seat_readers_with_add_or_remove() {
    let s = system();
    for (params, param) in [
        (
            json!({ "room": ROOM, "seat": "einvoice", "holder": "g-1", "change": "add" }),
            "seat",
        ),
        (
            json!({ "room": ROOM, "seat": "readers", "holder": "g-1", "change": "replace" }),
            "change",
        ),
        (json!({ "room": ROOM, "seat": "readers", "change": "add" }), "holder"),
        (json!({ "seat": "readers", "holder": "g-1", "change": "add" }), "room"),
    ] {
        let e = set_channel_readers(&admin(), &s, &params).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{e}");
    }
    assert!(s.ops().is_empty());
}
