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

/// A channel admin (`create@dms:Channel` at the module room) who reads the rooms, reads and may
/// write both channels, and reads the holders `g-1` and `g-2`.
fn admin() -> Fake {
    let mut c = Fake::default()
        .with(CH, channel_view(CH, ROOM))
        .with("ch-m", channel_view("ch-m", "room-mail"))
        .with(ROOM, room_view(ROOM, "room-dms", CH))
        .with("room-mail", room_view("room-mail", "room-mailboxes", "ch-m"))
        .with(
            "room-plain",
            json!({ "id": "room-plain", "types": [{ "type": "base:Room" }], "references": { "parent": ["room-dms"] } }),
        );
    c.may_on = vec![
        ("room-dms".into(), "create@dms:Channel".into()),
        (CH.into(), "write@dms:Channel".into()),
        ("ch-m".into(), "write@dms:Channel".into()),
    ];
    c.may_caller_on = vec![("g-1".into(), "read".into()), ("g-2".into(), "read".into())];
    c
}

fn p(holder: &str, change: &str) -> Value {
    json!({ "room": ROOM, "seat": "recipients", "holder": holder, "change": change })
}

/// The answer of `setChannelReaders`: the holders shown and their number, under the new names
/// and, for one version, the former ones.
fn answer(shown: Value, count: u64) -> Value {
    json!({ "channel": CH, "seat": "recipients", "recipients": shown, "recipientCount": count, "readers": shown, "readerCount": count })
}

/// A holder still on the former seat whom the kernel would not seat at the new one, as the
/// carrier `system` sees it (here a seat group): seating it writes nothing, as seating a holder
/// seated already did up to 0.8.0-alpha.4, and the answer shows it; it reads on through the
/// former seat. Unseating it still takes it off.
#[test]
fn a_holder_on_the_former_seat_the_kernel_would_not_seat_is_left_as_it_is() {
    let (mut c, mut s) = (admin(), system());
    s.views.insert(
        "g-seat".into(),
        json!({ "id": "g-seat", "types": [{ "type": "base:Group" }],
                "parts": [{ "type": "base:Group", "attributes": { "seat": "seat:room-x:readers" } }], "references": {} }),
    );
    c.may_caller_on.push(("g-seat".into(), "read".into()));
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-seat".into()]);
    let out = set_channel_readers(&c, &s, &p("g-seat", "seat")).unwrap();
    assert_eq!(out, answer(json!(["g-seat"]), 1));
    assert!(s.ops().is_empty(), "{:?}", s.ops());
    let out = set_channel_readers(&c, &s, &p("g-seat", "unseat")).unwrap();
    assert_eq!(out, answer(json!([]), 0));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unseat", "room": ROOM, "seat": "readers", "holder": "g-seat" })]
    );
}

/// A holder whose kind the carrier cannot establish is never seated: a group whose part
/// `base:Group` it does not read (a right on `base:Carrier` shows the group, not that part, where
/// the kernel marks a seat group), and an agent account whose part `base:AgentAccount` it does not
/// read. Both stay on the former seat (`kept.unknownKind`); the hook succeeds. A seat group whose
/// part is read (`seat` set) is kept as `seatGroup`. Neither is given an assignment either
/// ([`crate::seats::assignable`]).
#[test]
fn a_holder_of_unknown_kind_stays_on_the_former_seat() {
    let f = tenant(vec![
        channel_room("room-1", "c1", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
        json!({ "id": "g-blind", "types": [{ "type": "base:Group" }], "parts": [{ "type": "base:Carrier", "attributes": {} }], "references": {} }),
        json!({ "id": "a-blind", "types": [{ "type": "base:AgentAccount" }], "parts": [{ "type": "base:Carrier", "attributes": {} }], "references": {} }),
        json!({ "id": "g-seat", "types": [{ "type": "base:Group" }],
                "parts": [{ "type": "base:Group", "attributes": { "name": "seat:room-9:readers", "seat": "dms:channel/readers" } }], "references": {} }),
        carrier("g-1", "base:Group"),
    ]);
    f.seats.borrow_mut().insert(
        ("room-1".into(), "readers".into()),
        vec!["g-blind".into(), "a-blind".into(), "g-seat".into(), "g-1".into()],
    );
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.5" }));
    assert_eq!(
        out["seats"],
        json!({ "moved": 1, "kept": { "unknownKind": 2, "seatGroup": 1 }, "protected": 0 }),
        "{out}"
    );
    assert_eq!(holders_at(&f, "room-1", "recipients"), vec!["g-1"]);
    assert_eq!(holders_at(&f, "room-1", "readers"), vec!["g-blind", "a-blind", "g-seat"]);
    assert!(!f.ops().iter().any(|o| o["op"] == "seat" && o["holder"] != "g-1"), "{:?}", f.ops());
    use crate::seats::{Unfit, assignable};
    assert_eq!(assignable(&f, "g-blind").unwrap(), Err(Unfit::UnknownKind));
    assert_eq!(assignable(&f, "a-blind").unwrap(), Err(Unfit::UnknownKind));
    assert_eq!(assignable(&f, "g-seat").unwrap(), Err(Unfit::SeatGroup));
    assert_eq!(assignable(&f, "g-1").unwrap(), Ok(()));
}

/// `setChannelReaders` with a holder of unknown kind on the former seat (a group whose part
/// `base:Group` the carrier does not read): nothing is written, the answer shows the holder, as
/// for one seated already; unseating takes it off.
#[test]
fn set_channel_readers_leaves_a_holder_of_unknown_kind_on_the_former_seat() {
    let (mut c, mut s) = (admin(), system());
    s.views.insert(
        "g-blind".into(),
        json!({ "id": "g-blind", "types": [{ "type": "base:Group" }], "parts": [{ "type": "base:Carrier", "attributes": {} }], "references": {} }),
    );
    c.may_caller_on.push(("g-blind".into(), "read".into()));
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-blind".into()]);
    let out = set_channel_readers(&c, &s, &p("g-blind", "seat")).unwrap();
    assert_eq!(out, answer(json!(["g-blind"]), 1));
    assert!(s.ops().is_empty(), "{:?}", s.ops());
    set_channel_readers(&c, &s, &p("g-blind", "unseat")).unwrap();
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unseat", "room": ROOM, "seat": "readers", "holder": "g-blind" })]
    );
}

/// A holder whose type is a subtype of `base:Group` (the kernel lists the part `base:Group`) counts
/// as a group: it stays on the former seat `einvoice`, which the new one refuses for groups.
#[test]
fn a_subtype_of_group_counts_as_a_group() {
    let f = tenant(vec![
        channel_room("room-1", "c1", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
        json!({ "id": "g-team", "types": [{ "type": "x:Team" }], "parts": [{ "type": "base:Group", "attributes": {} }], "references": {} }),
    ]);
    f.seats
        .borrow_mut()
        .insert(("room-1".into(), "einvoice".into()), vec!["g-team".into()]);
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    assert_eq!(out["seats"], json!({ "moved": 0, "kept": { "group": 1 }, "protected": 0 }), "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// The former name of the seat, `readers`, is an alias: it seats `recipients`, and
/// a holder still on the former seat moves over (seated at the new one, unseated from the old one
/// in the same order); unseating takes a holder off both.
#[test]
fn the_former_seat_name_is_an_alias_and_moves_the_holder() {
    let (c, mut s) = (admin(), system());
    for g in ["g-1", "g-2"] {
        s.views
            .insert(g.into(), json!({ "id": g, "types": [{ "type": "base:Group" }], "parts": [{ "type": "base:Group", "attributes": {} }], "references": {} }));
    }
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-1".into()]);
    let params = json!({ "room": ROOM, "seat": "readers", "holder": "g-1", "change": "seat" });
    let out = set_channel_readers(&c, &s, &params).unwrap();
    assert_eq!(out, answer(json!(["g-1"]), 1));
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "seat", "room": ROOM, "seat": "recipients", "holder": "g-1" }),
            json!({ "op": "unseat", "room": ROOM, "seat": "readers", "holder": "g-1" }),
        ]
    );
    // a holder only on the former seat, unseated
    s.seats.borrow_mut().insert((ROOM.into(), "readers".into()), vec!["g-2".into()]);
    s.orders.borrow_mut().clear();
    let out = set_channel_readers(&c, &s, &p("g-2", "unseat")).unwrap();
    assert_eq!(out, answer(json!(["g-1"]), 1));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unseat", "room": ROOM, "seat": "readers", "holder": "g-2" })]
    );
    // another seat is refused
    let e = set_channel_readers(
        &c,
        &s,
        &json!({ "room": ROOM, "seat": "einvoice", "holder": "g-1", "change": "seat" }),
    )
    .unwrap_err();
    assert!(e.contains("recipients"), "{e}");
}

#[test]
fn a_channel_admin_seats_a_reader_as_the_carrier() {
    let s = system();
    let out = set_channel_readers(&admin(), &s, &p("g-1", "seat")).unwrap();
    assert_eq!(out, answer(json!(["g-1"]), 1));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "seat", "room": ROOM, "seat": "recipients", "holder": "g-1" })]
    );
    // a second reader comes beside the first (`add` is the same as `seat`)
    let out = set_channel_readers(&admin(), &s, &p("g-2", "add")).unwrap();
    assert_eq!(out, answer(json!(["g-1", "g-2"]), 2));
}

/// Seating a holder already seated writes nothing, nor does unseating one not seated.
#[test]
fn seating_twice_writes_nothing() {
    let s = system();
    s.seats.borrow_mut().insert((ROOM.into(), "recipients".into()), vec!["g-1".into()]);
    let out = set_channel_readers(&admin(), &s, &p("g-1", "seat")).unwrap();
    assert_eq!(out, answer(json!(["g-1"]), 1));
    assert!(s.ops().is_empty());
    let out = set_channel_readers(&admin(), &s, &p("g-2", "remove")).unwrap();
    assert_eq!(out, answer(json!(["g-1"]), 1));
    assert!(s.ops().is_empty());
}

#[test]
fn a_channel_admin_unseats_a_reader() {
    let s = system();
    s.seats
        .borrow_mut()
        .insert((ROOM.into(), "recipients".into()), vec!["g-1".into(), "g-2".into()]);
    let out = set_channel_readers(&admin(), &s, &p("g-1", "unseat")).unwrap();
    assert_eq!(out, answer(json!(["g-2"]), 1));
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unseat", "room": ROOM, "seat": "recipients", "holder": "g-1" })]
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
/// room that is no channel's is answered as an unknown id.
#[test]
fn only_at_a_channel_the_module_made() {
    let s = system();
    let e = set_channel_readers(
        &admin(),
        &s,
        &json!({ "room": "room-mail", "seat": "recipients", "holder": "g-1", "change": "add" }),
    )
    .unwrap_err();
    assert!(e.contains("dms.channel_managed") && e.contains("adopted"), "{e}");
    let e = set_channel_readers(
        &admin(),
        &s,
        &json!({ "room": "room-plain", "seat": "recipients", "holder": "g-1", "change": "add" }),
    )
    .unwrap_err();
    assert_eq!(error_of(&e), error_of(&crate::not_found("room-plain")), "{e}");
    let e = set_channel_readers(
        &admin(),
        &s,
        &json!({ "room": "room-none", "seat": "recipients", "holder": "g-1", "change": "add" }),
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
    s.seats.borrow_mut().insert((ROOM.into(), "recipients".into()), vec!["g-2".into()]);
    for (holder, change) in [("g-1", "add"), ("g-2", "remove")] {
        let e = set_channel_readers(&agent, &s, &p(holder, change)).unwrap_err();
        assert!(e.contains("object.not_found") && e.contains(holder), "{change}: {e}");
    }
    assert!(s.ops().is_empty());
    let mut s = system();
    s.delegated = true;
    s.seats.borrow_mut().insert((ROOM.into(), "recipients".into()), vec!["g-2".into()]);
    let e = set_channel_readers(&admin(), &s, &p("g-1", "add")).unwrap_err();
    assert!(e.contains("grant.reserved") && e.contains("\"reason\":\"delegated\""), "{e}");
    // nothing changed at the seat
    assert_eq!(
        s.seat_holders(ROOM, Some("recipients")).unwrap(),
        json!({ "seats": [{ "name": "recipients", "holders": [{ "id": "g-2", "type": "group" }] }] })
    );
}

/// The holders are read as the kernel answers them, accounts beside groups. The answer lists only
/// the holders the caller may read (here not `acct-7`) and counts all of them.
#[test]
fn accounts_and_groups_are_holders() {
    let s = system();
    s.seats
        .borrow_mut()
        .insert((ROOM.into(), "recipients".into()), vec!["acct-7".into(), "g-1".into()]);
    s.seats.borrow_mut().insert((ROOM.into(), "einvoice".into()), vec!["acct-9".into()]);
    let out = set_channel_readers(&admin(), &s, &p("g-2", "add")).unwrap();
    assert_eq!(out, answer(json!(["g-1", "g-2"]), 3));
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
            json!({ "room": ROOM, "seat": "recipients", "holder": "g-1", "change": "replace" }),
            "change",
        ),
        (json!({ "room": ROOM, "seat": "recipients", "change": "add" }), "holder"),
        (json!({ "seat": "recipients", "holder": "g-1", "change": "add" }), "room"),
    ] {
        let e = set_channel_readers(&admin(), &s, &params).unwrap_err();
        assert!(e.contains(&format!("\"param\":\"{param}\"")), "{e}");
    }
    assert!(s.ops().is_empty());
}

fn error_of(e: &str) -> Value {
    serde_json::from_str(e).unwrap()
}

/// One answer, the room not found, for an unknown id, a room that is no channel's, a room the
/// caller cannot read and a channel the caller cannot read.
#[test]
fn a_room_or_channel_the_caller_cannot_read_is_not_found() {
    let s = system();
    let expected = error_of(&crate::not_found(ROOM));
    let mut blind_room = admin();
    blind_room.views.remove(ROOM);
    let e = set_channel_readers(&blind_room, &s, &p("g-1", "seat")).unwrap_err();
    assert_eq!(error_of(&e), expected, "{e}");
    let mut blind_channel = admin();
    blind_channel.views.remove(CH);
    let e = set_channel_readers(&blind_channel, &s, &p("g-1", "seat")).unwrap_err();
    assert_eq!(error_of(&e), expected, "{e}");
    assert!(s.ops().is_empty());
}

/// A frozen channel keeps its readers (`object.frozen`), and naming readers needs the right to
/// write the channel, as up to 0.7.
#[test]
fn a_frozen_channel_or_a_caller_who_may_not_write_it_seats_no_one() {
    let mut s = system();
    s.views.get_mut(CH).unwrap()["frozen"] = json!(true);
    let e = set_channel_readers(&admin(), &s, &p("g-1", "seat")).unwrap_err();
    assert!(e.contains("object.frozen") && e.contains(CH), "{e}");
    assert!(s.ops().is_empty());
    let s = system();
    let mut reader = admin();
    reader.may_on.retain(|(i, _)| i != CH);
    let e = set_channel_readers(&reader, &s, &p("g-1", "seat")).unwrap_err();
    assert!(e.contains("dms.channel_managed") && e.contains("write"), "{e}");
    assert!(s.ops().is_empty());
}

/// A protected channel room: the channel admin's questions answer no under the protection (the
/// module room's `create@dms:Channel` when the protection lies above, the channel's write when it
/// lies on the channel). The answer is the kernel's `room.protected` instead of
/// `dms.channel_managed`, naming the protecting room; a caller who does not read the room still
/// gets `dms.channel_managed`, and without the protection the answers stay. Nobody is seated.
#[test]
fn a_protected_channel_room_answers_room_protected() {
    // the protection above the module room: create@dms:Channel answers no
    let mut s = system();
    s.protected = vec![(ROOM.into(), "room-dms".into())];
    let mut under = admin();
    under.may_on.clear();
    under.protected = s.protected.clone();
    let e = set_channel_readers(&under, &s, &p("g-1", "seat")).unwrap_err();
    assert_eq!(
        (error_of(&e)["error_id"].as_str(), error_of(&e)["params"]["room"].as_str()),
        (Some("room.protected"), Some("room-dms")),
        "{e}"
    );
    // a caller who does not read the room learns nothing of it
    let mut blind = admin();
    blind.may_on.clear();
    blind.views.remove(ROOM);
    let e = set_channel_readers(&blind, &s, &p("g-1", "seat")).unwrap_err();
    assert!(e.contains("dms.channel_managed"), "{e}");
    // the channel's room protected, and the channel lies there only: the channel's write answers no
    let mut s = system();
    s.views.get_mut(CH).unwrap()["rooms"] = json!([ROOM]);
    s.protected = vec![(ROOM.into(), ROOM.into())];
    let mut under = admin();
    under.may_on.retain(|(i, _)| i != CH);
    under.protection_unknown = true;
    let e = set_channel_readers(&under, &s, &p("g-1", "unseat")).unwrap_err();
    assert_eq!(error_of(&e)["error_id"], "room.protected", "{e}");
    assert_eq!(error_of(&e)["params"]["art"], "write", "{e}");
    assert!(s.ops().is_empty());
    s.protected.clear();
    let e = set_channel_readers(&under, &s, &p("g-1", "unseat")).unwrap_err();
    assert!(e.contains("dms.channel_managed"), "{e}");
}

/// A write-protected channel (kernel 0.13.0-beta.7, `protectedBy`) that also lies in a free room:
/// the channel's refused write answers `room.protected` naming `protectedBy`, not
/// `dms.channel_managed`; nobody is seated.
#[test]
fn set_channel_readers_of_a_write_protected_channel_answers_room_protected() {
    let mut s = system();
    s.views.get_mut(CH).unwrap()["rooms"] = json!([ROOM, "room-free"]);
    s.views.get_mut(CH).unwrap()["protectedBy"] = json!("room-p");
    let mut under = admin();
    under.may_on.retain(|(i, _)| i != CH);
    let e = set_channel_readers(&under, &s, &p("g-1", "seat")).unwrap_err();
    assert_eq!(
        (
            error_of(&e)["error_id"].as_str(),
            error_of(&e)["params"]["room"].as_str(),
            error_of(&e)["params"]["art"].as_str()
        ),
        (Some("room.protected"), Some("room-p"), Some("write")),
        "{e}"
    );
    assert!(s.ops().is_empty());
    s.views.get_mut(CH).unwrap().as_object_mut().unwrap().remove("protectedBy");
    let e = set_channel_readers(&under, &s, &p("g-1", "seat")).unwrap_err();
    assert!(e.contains("dms.channel_managed"), "{e}");
}

// ---------------------------------------------------------------------------------------------
// The upgrade hook `upgradeChannels`: the readers of earlier versions become holders of the seat

fn tenant(views: Vec<Value>) -> Fake {
    let mut f = Fake {
        live: true,
        typed_queries: true,
        ..Fake::default()
    };
    // the reverse end `assignments` of each holder, as the kernel lists it
    let mut views = views;
    let pairs: Vec<(String, String)> = views
        .iter()
        .filter(|v| crate::view::has_type(v, "base:Assignment"))
        .filter_map(|v| Some((crate::view::listed(v, "holder").first()?.clone(), v["id"].as_str()?.to_string())))
        .collect();
    for (holder, a) in pairs {
        if let Some(h) = views.iter_mut().find(|v| v["id"] == holder.as_str()) {
            let refs = &mut h["references"];
            if refs.get("assignments").is_none() {
                refs["assignments"] = json!([]);
            }
            refs["assignments"].as_array_mut().unwrap().push(json!(a));
        }
    }
    for v in views {
        f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
        f.query_items.push(v);
    }
    f.rooms = json!({ "dms": "room-dms" });
    f
}

fn room(id: &str, parent: &str, kind: Option<&str>) -> Value {
    let attrs = kind.map_or(json!({}), |k| json!({ "kind": k }));
    json!({ "id": id, "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": attrs }],
            "references": { "parent": [parent] } })
}

/// A channel of an earlier version: its room and the readers `channelReaders` linked.
fn old_channel(id: &str, room: &str, readers: &[&str]) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Channel" }],
            "parts": [{ "type": "dms:Channel", "attributes": { "name": id, "kind": "folder", "state": "active" } }],
            "references": { "channelRoom": [room], "channelReaders": readers } })
}

/// A carrier of type `t` as the module's carriers read it: its own part (readable, empty), and for
/// an agent or drone account also the part `base:AgentAccount`, as the kernel shows supertype
/// parts.
fn carrier(id: &str, t: &str) -> Value {
    let mut parts = vec![json!({ "type": t, "attributes": {} })];
    if t == "base:DroneAccount" {
        parts.push(json!({ "type": "base:AgentAccount", "attributes": {} }));
    }
    json!({ "id": id, "types": [{ "type": t }], "parts": parts, "references": {} })
}

/// An assignment of `profile` to `holder` at `room`, made by `origin` (`None`: by hand).
fn assignment(id: &str, profile: &str, holder: &str, room: &str, origin: Option<&str>) -> Value {
    let mut attrs = json!({ "profile": profile });
    if let Some(o) = origin {
        attrs["origin"] = json!(o);
    }
    json!({ "id": id, "types": [{ "type": "base:Assignment" }], "parts": [{ "type": "base:Assignment", "attributes": attrs }],
            "rooms": [room], "references": { "holder": [holder] } })
}

fn upgrade(f: &Fake, params: Value) -> Value {
    crate::upgrade_channels(f, f, f, &params).unwrap()
}

fn seated(f: &Fake, room: &str) -> Vec<String> {
    f.seats
        .borrow()
        .get(&(room.to_string(), "recipients".to_string()))
        .cloned()
        .unwrap_or_default()
}

/// After the update from 0.7, every reader of a channel the module made holds the seat `readers`
/// of its room: the holders of assignments of `dms:channelReader` at the room, made by the module
/// or by hand. Each such assignment ends, in an order after the one that seats its holder, so no
/// reader loses access in between. A `dms:sourceReader` (it has had no rights since 0.7.0-alpha.12,
/// whoever made it), assignments of another origin, at a room the module did not make, or of a
/// holder the carrier does not read are left and counted. Groups stay groups. A later update from 0.8
/// to a higher version converts a live `dms:channelReader` made by hand since (it keeps its rights, so the seat keeps
/// who reads), but still no `dms:sourceReader`.
#[test]
fn the_readers_of_earlier_versions_hold_the_seat_after_the_upgrade() {
    let mut f = tenant(vec![
        room("room-1", "room-dms", None),
        room("room-mail", "room-mailboxes", None),
        old_channel("c1", "room-1", &["g-1", "a-2"]),
        old_channel("c-mail", "room-mail", &[]),
        carrier("g-1", "base:Group"),
        carrier("a-2", "base:Account"),
        carrier("a-3", "base:Account"),
        carrier("a-4", "base:Account"),
        carrier("a-5", "base:Account"),
        carrier("a-7", "base:Account"),
        assignment("asg-1", "dms:channelReader", "g-1", "room-1", Some("module:dms")),
        assignment("asg-2", "dms:channelReader", "a-2", "room-1", None),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-1", None),
        assignment("asg-4", "dms:channelReader", "a-4", "room-1", Some("invite:agent")),
        assignment("asg-5", "dms:channelReader", "a-5", "room-mail", Some("module:dms")),
        assignment("asg-6", "dms:channelReader", "a-ghost", "room-1", Some("module:dms")),
        assignment("asg-7", "dms:sourceReader", "a-7", "room-1", Some("module:dms")),
    ]);
    let out = upgrade(
        &f,
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.32", "to": "0.8.0-alpha.1" }),
    );
    assert!(out.get("more").is_none(), "{out}");
    assert_eq!(out["kinds"], json!({ "set": 1, "present": 0, "skipped": 1 }), "{out}");
    assert_eq!(
        out["readers"],
        json!({ "seated": 2, "present": 0, "ended": 2, "left": 4, "kept": { "unreadable": 1 },
                "keptHolders": ["a-ghost"], "keptAssignments": ["asg-6"], "named": 0, "namedHolders": [], "converted": 0, "convertedAssignments": [] }),
        "{out}"
    );
    assert_eq!(seated(&f, "room-1"), vec!["g-1", "a-2"]);
    assert!(seated(&f, "room-mail").is_empty());
    let orders = f.orders.borrow().clone();
    assert_eq!(
        orders,
        vec![
            json!([{ "op": "update", "id": "room-1", "types": { "base:Room": { "kind": "dms:channel" } } }]),
            json!([
                { "op": "seat", "room": "room-1", "seat": "recipients", "holder": "g-1" },
                { "op": "seat", "room": "room-1", "seat": "recipients", "holder": "a-2" },
            ]),
            json!([{ "op": "delete", "id": "asg-1" }, { "op": "delete", "id": "asg-2" }]),
        ]
    );
    // run again as an update from 0.7: nothing to do, nothing refused
    f.orders.borrow_mut().clear();
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.32" }));
    assert_eq!(out["kinds"], json!({ "set": 0, "present": 1, "skipped": 1 }), "{out}");
    assert_eq!(out["readers"]["left"], 4, "{out}");
    assert_eq!(out["readers"]["kept"], json!({ "unreadable": 1 }), "{out}");
    assert_eq!(out["readers"]["seated"], 0);
    assert_eq!(out["readers"]["ended"], 0);
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // a reader assignment made by hand under 0.8, then an update from 0.8: the channel reader is
    // converted, the source readers are still left
    let later = assignment("asg-8", "dms:channelReader", "a-5", "room-1", None);
    f.views.insert("asg-8".into(), later.clone());
    f.query_items.push(later);
    let out = upgrade(
        &f,
        json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.1", "to": "0.8.0-alpha.2" }),
    );
    assert!(out.get("more").is_none(), "{out}");
    assert_eq!(out["readers"]["seated"], 1, "{out}");
    assert_eq!(out["readers"]["ended"], 1, "{out}");
    assert_eq!(out["readers"]["left"], 4, "{out}");
    assert_eq!(seated(&f, "room-1"), vec!["g-1", "a-2", "a-5"]);
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "seat", "room": "room-1", "seat": "recipients", "holder": "a-5" }),
            json!({ "op": "delete", "id": "asg-8" }),
        ]
    );
}

/// Stock converted by an administrator already (readers seated by hand, the room with its kind):
/// the former assignments end without a second seat, and nothing is refused.
#[test]
fn readers_seated_already_lose_only_their_former_assignment() {
    let f = tenant(vec![
        room("room-1", "room-dms", Some("dms:channel")),
        old_channel("c1", "room-1", &["g-1"]),
        carrier("g-1", "base:Group"),
        assignment("asg-1", "dms:channelReader", "g-1", "room-1", Some("module:dms")),
    ]);
    f.seats
        .borrow_mut()
        .insert(("room-1".into(), "recipients".into()), vec!["g-1".into()]);
    let out = upgrade(&f, json!({}));
    assert_eq!(
        out["readers"],
        json!({ "seated": 0, "present": 1, "ended": 1, "left": 0, "kept": {}, "keptHolders": [], "keptAssignments": [],
                "named": 0, "namedHolders": [], "converted": 0, "convertedAssignments": [] }),
        "{out}"
    );
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "asg-1" })]);
}

/// A frozen room keeps its data: it gets no kind, so it has no seat; its readers keep their
/// former assignments (left and counted). A frozen assignment is left as well.
#[test]
fn a_frozen_room_keeps_its_readers_assignments() {
    let mut frozen_room = room("room-1", "room-dms", None);
    frozen_room["frozen"] = json!(true);
    let mut frozen_asg = assignment("asg-2", "dms:channelReader", "a-2", "room-2", Some("module:dms"));
    frozen_asg["frozen"] = json!(true);
    let f = tenant(vec![
        frozen_room,
        room("room-2", "room-dms", Some("dms:channel")),
        old_channel("c1", "room-1", &["a-1"]),
        carrier("a-1", "base:Account"),
        carrier("a-2", "base:Account"),
        assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms")),
        frozen_asg,
    ]);
    let out = upgrade(&f, json!({}));
    assert_eq!(out["kinds"], json!({ "set": 0, "present": 0, "skipped": 1 }), "{out}");
    assert_eq!(out["readers"]["left"], 2, "{out}");
    assert_eq!(out["readers"]["ended"], 0, "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A link at `channelReaders` or an entry of the former list `readers` of a scan source granted
/// nothing under 0.7: such a reader without an assignment of a former reader profile at the room
/// is not seated, it is named in the answer (`named`, `namedHolders`), and the former list is
/// unlinked. A reader named so who holds a reader assignment there is seated through it (here
/// `dms:sourceReader`, made by the module or by hand, on an update from before 0.7.0-alpha.12,
/// when it still granted reading to every holder).
#[test]
fn readers_named_without_an_assignment_are_not_seated() {
    let mut source = old_channel("s1", "room-1", &["a-1", "a-3"]);
    source["types"] = json!([{ "type": "dms:ScanSource" }, { "type": "dms:Channel" }]);
    source["references"]["readers"] = json!(["a-1", "a-2", "a-2"]);
    let f = tenant(vec![
        room("room-1", "room-dms", None),
        source,
        carrier("a-1", "base:Account"),
        carrier("a-2", "base:Account"),
        carrier("a-3", "base:Account"),
        assignment("asg-1", "dms:sourceReader", "a-1", "room-1", Some("module:dms")),
        // a source reader made by hand: it read up to 0.7.0-alpha.11 too
        assignment("asg-3", "dms:sourceReader", "a-3", "room-1", None),
    ]);
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.11" }));
    assert_eq!(out["readers"]["seated"], 2, "{out}");
    assert_eq!(out["readers"]["named"], 1, "{out}");
    assert_eq!(out["readers"]["namedHolders"], json!(["a-2"]), "{out}");
    assert_eq!(out["readers"]["left"], 0, "{out}");
    assert_eq!(
        f.orders.borrow()[1],
        json!([
            { "op": "unlink", "id": "s1", "end": "readers", "target": "a-1" },
            { "op": "unlink", "id": "s1", "end": "readers", "target": "a-2" },
        ])
    );
    assert_eq!(seated(&f, "room-1"), vec!["a-1", "a-3"]);
}

/// `dms:sourceReader` granted reading (to every holder) only before 0.7.0-alpha.12: its
/// assignments, made by the module or by hand, are converted only on an update from such a
/// version; one of another origin never. An activation, an update from 0.7.0-alpha.12 on, from an
/// unrecorded or unreadable version, or a run without `on` leave them (`left`), and their holders
/// gain no seat; a link to such a holder alone does not seat it either.
#[test]
fn a_source_reader_is_converted_only_from_before_alpha_12() {
    let stock = || {
        tenant(vec![
            room("room-1", "room-dms", Some("dms:channel")),
            old_channel("c1", "room-1", &["a-7"]),
            carrier("a-7", "base:Account"),
            carrier("a-8", "base:Account"),
            carrier("a-9", "base:Account"),
            assignment("asg-7", "dms:sourceReader", "a-7", "room-1", Some("module:dms")),
            assignment("asg-8", "dms:sourceReader", "a-8", "room-1", None),
            assignment("asg-9", "dms:sourceReader", "a-9", "room-1", Some("invite:agent")),
        ])
    };
    for params in [
        json!({ "on": "activate", "module": "dms", "version": "0.8.0-alpha.1" }),
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.12", "to": "0.8.0-alpha.1" }),
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.32", "to": "0.8.0-alpha.1" }),
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-beta.1", "to": "0.8.0-alpha.1" }),
        json!({ "on": "upgrade", "module": "dms", "from": null, "to": "0.8.0-alpha.1" }),
        json!({ "on": "upgrade", "module": "dms", "from": "seven", "to": "0.8.0-alpha.1" }),
        json!({}),
    ] {
        let f = stock();
        let out = upgrade(&f, params.clone());
        assert_eq!(out["readers"]["seated"], 0, "{params}: {out}");
        assert_eq!(out["readers"]["ended"], 0, "{params}: {out}");
        assert_eq!(out["readers"]["left"], 3, "{params}: {out}");
        assert!(seated(&f, "room-1").is_empty(), "{params}");
        assert!(f.ops().is_empty(), "{params}: {:?}", f.ops());
    }
    for from in ["0.7.0-alpha.11", "0.7.0-alpha.2", "0.6.3"] {
        let f = stock();
        let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": from, "to": "0.8.0-alpha.1" }));
        assert_eq!(out["readers"]["seated"], 2, "{from}: {out}");
        assert_eq!(out["readers"]["ended"], 2, "{from}: {out}");
        assert_eq!(out["readers"]["left"], 1, "{from}: {out}");
        assert_eq!(out["readers"]["named"], 0, "{from}: {out}");
        assert_eq!(seated(&f, "room-1"), vec!["a-7", "a-8"], "{from}");
    }
}

/// A reader linked at `channelReaders` who also holds an assignment of `dms:channelReader` at the
/// room is seated once, through the assignment, and is not named.
#[test]
fn a_reader_linked_and_assigned_is_seated_once() {
    let f = tenant(vec![
        room("room-1", "room-dms", None),
        old_channel("c1", "room-1", &["a-1", "a-1"]),
        carrier("a-1", "base:Account"),
        assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms")),
    ]);
    let out = upgrade(
        &f,
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.32", "to": "0.8.0-alpha.1" }),
    );
    assert_eq!(
        out["readers"],
        json!({ "seated": 1, "present": 0, "ended": 1, "left": 0, "kept": {}, "keptHolders": [], "keptAssignments": [],
                "named": 0, "namedHolders": [], "converted": 0, "convertedAssignments": [] }),
        "{out}"
    );
    assert_eq!(seated(&f, "room-1"), vec!["a-1"]);
    let seats: Vec<Value> = f.ops().into_iter().filter(|o| o["op"] == "seat").collect();
    assert_eq!(
        seats,
        vec![json!({ "op": "seat", "room": "room-1", "seat": "recipients", "holder": "a-1" })]
    );
}

/// The readers phase works in sections of a page of 20 assignments; each section seats before it
/// ends, and the counts are carried in the state.
#[test]
fn the_readers_phase_goes_on_in_sections() {
    let mut views = vec![room("room-1", "room-dms", Some("dms:channel")), old_channel("c1", "room-1", &[])];
    for i in 0..50 {
        let a = format!("a-{i:03}");
        views.push(carrier(&a, "base:Account"));
        views.push(assignment(
            &format!("asg-{i:03}"),
            "dms:channelReader",
            &a,
            "room-1",
            Some("module:dms"),
        ));
    }
    // counts of the other phases, to be carried into the last section's report: a frozen scan
    // source (`channels.frozen`), the room with its kind (`kinds.present`), a holder on the former
    // seat (`seats.moved`)
    views.push(json!({ "id": "s-frozen", "frozen": true, "types": [{ "type": "dms:ScanSource" }],
                       "parts": [{ "type": "dms:ScanSource", "attributes": { "name": "old" } }], "references": {} }));
    views.push(carrier("g-old", "base:Group"));
    let f = tenant(views);
    f.seats
        .borrow_mut()
        .insert(("room-1".into(), "readers".into()), vec!["g-old".into()]);
    let first = upgrade(&f, json!({}));
    assert_eq!(first["more"], true, "{first}");
    assert_eq!(first["state"]["phase"], "readers");
    assert_eq!(first["readers"]["ended"], 20);
    // a section that ends with `more` carries no report: only the last answer's counts
    assert!(first.get("report").is_none(), "{first}");
    let mut out = first;
    let mut sections = 1;
    while out.get("more").is_some() {
        out = upgrade(&f, json!({ "state": out["state"], "section": sections }));
        assert_eq!(out.get("report").is_some(), out.get("more").is_none(), "{out}");
        sections += 1;
    }
    assert_eq!(sections, 3, "{out}");
    // the last answer's report: the counts of this run summed over every section, without ids
    let report = &out["report"];
    assert_eq!(report["readers"]["seated"], 50, "{report}");
    assert_eq!(report["readers"]["ended"], 50, "{report}");
    assert_eq!(report["channels"]["frozen"], 1, "{report}");
    assert_eq!(report["kinds"]["present"], 1, "{report}");
    assert_eq!(report["seats"]["moved"], 1, "{report}");
    assert_eq!(report["kinds"], out["kinds"]);
    assert_eq!(report["seats"], out["seats"]);
    assert_eq!(out["channels"]["frozenIds"], json!(["s-frozen"]), "{out}");
    assert!(report["channels"].get("frozenIds").is_none(), "{report}");
    for k in ["keptHolders", "keptAssignments", "namedHolders", "convertedAssignments"] {
        assert!(out["readers"].get(k).is_some(), "{k}");
        assert!(report["readers"].get(k).is_none(), "{k} in {report}");
    }
    assert_eq!(report.as_object().unwrap().len(), 4, "{report}");
    assert_eq!(out["readers"]["seated"], 50);
    assert_eq!(out["readers"]["ended"], 50);
    assert_eq!(out["readers"]["left"], 0);
    // the 50 readers and the holder moved from the former seat
    assert_eq!(seated(&f, "room-1").len(), 51);
    // first the move from the former seat, then in every section the seat order before the order
    // that ends the assignments
    let orders = f.orders.borrow();
    assert_eq!(
        orders[0],
        json!([
            { "op": "seat", "room": "room-1", "seat": "recipients", "holder": "g-old" },
            { "op": "unseat", "room": "room-1", "seat": "readers", "holder": "g-old" },
        ])
    );
    for pair in orders[1..].chunks(2) {
        assert_eq!(pair[0][0]["op"], "seat");
        assert_eq!(pair[1][0]["op"], "delete");
    }
}

/// Where the host has a clock, a section of the readers phase ends once its time is up, after the
/// assignment it handled last, and hands that one on as `after`: the next section goes on from
/// there, and nothing is converted twice or passed over.
#[test]
fn a_section_ends_when_its_time_is_up() {
    let mut views = vec![room("room-1", "room-dms", Some("dms:channel")), old_channel("c1", "room-1", &[])];
    for i in 0..6 {
        let a = format!("a-{i:03}");
        views.push(carrier(&a, "base:Account"));
        views.push(assignment(
            &format!("asg-{i:03}"),
            "dms:channelReader",
            &a,
            "room-1",
            Some("module:dms"),
        ));
    }
    let mut f = tenant(views);
    // each look at the clock moves it on by a second and a half: the third look finds 4 s gone
    f.clock.set(Some(0));
    f.tick_ms = 1500;
    let first = upgrade(&f, json!({}));
    assert_eq!(first["more"], true, "{first}");
    assert_eq!(first["state"]["phase"], "readers", "{first}");
    let handed = first["state"]["after"].as_str().unwrap().to_string();
    let done = first["readers"]["ended"].as_u64().unwrap();
    assert!(done > 0 && done < 6, "{first}");
    assert_eq!(handed, format!("asg-{:03}", done - 1), "{first}");
    let mut out = first;
    let mut n = 1;
    while out.get("more").is_some() {
        out = upgrade(&f, json!({ "state": out["state"], "section": n }));
        n += 1;
        assert!(n < 20, "{out}");
    }
    assert_eq!(out["readers"]["ended"], 6, "{out}");
    assert_eq!(seated(&f, "room-1").len(), 6);
}

/// The kernel refuses a seat for a holder that does not fit (`seat.holder_invalid`), and with it
/// the whole section of the upgrade, so the hook checks first. Kept with their former assignment
/// and reported: the account of an agent a person invited (a `sponsor` and no `origin`, or its
/// invitation at `delegation`) and a seat group (named as a reader by a link or holding an
/// assignment), which the kernel refuses; a deactivated account (`deactivated` in its part
/// `base:Account`), which the kernel refuses too (`seat.holder_invalid`) and the module leaves
/// before it asks. An agent account a module
/// made (`origin` `module:…`) is seated.
#[test]
fn holders_that_do_not_fit_the_seat_keep_their_assignment_and_are_reported() {
    let agent = |id: &str, refs: Value, origin: Option<&str>| {
        let attrs = origin.map_or(json!({ "login": id }), |o| json!({ "login": id, "origin": o }));
        json!({ "id": id, "types": [{ "type": "base:AgentAccount" }],
                "parts": [{ "type": "base:AgentAccount", "attributes": attrs }], "references": refs })
    };
    let f = tenant(vec![
        room("room-1", "room-dms", None),
        old_channel("c1", "room-1", &["a-invited", "g-seat", "a-ok"]),
        agent("a-invited", json!({ "sponsor": ["p-1"] }), None),
        agent("a-delegated", json!({ "delegation": ["d-1"] }), None),
        agent("a-module", json!({ "sponsor": ["p-1"] }), Some("module:mail")),
        json!({ "id": "a-off", "types": [{ "type": "base:PersonAccount" }],
                "parts": [{ "type": "base:Account", "attributes": { "login": "off", "deactivated": true } },
                          { "type": "base:PersonAccount", "attributes": {} }], "references": {} }),
        json!({ "id": "g-seat", "types": [{ "type": "base:Group" }],
                "parts": [{ "type": "base:Group", "attributes": { "name": "seat:room-9:readers", "seat": "dms:channel/readers" } }], "references": {} }),
        carrier("a-ok", "base:PersonAccount"),
        assignment("asg-1", "dms:channelReader", "a-invited", "room-1", None),
        assignment("asg-2", "dms:channelReader", "a-delegated", "room-1", Some("module:dms")),
        assignment("asg-3", "dms:channelReader", "a-off", "room-1", Some("module:dms")),
        assignment("asg-4", "dms:channelReader", "g-seat", "room-1", Some("module:dms")),
        assignment("asg-5", "dms:channelReader", "a-module", "room-1", Some("module:dms")),
        assignment("asg-6", "dms:channelReader", "a-ok", "room-1", Some("module:dms")),
    ]);
    let out = upgrade(&f, json!({}));
    let r = &out["readers"];
    // the links name only holders of assignments: nobody is named; the assignments' holders
    // a-invited, a-delegated, a-off and g-seat are kept
    assert_eq!(r["named"], 0, "{out}");
    assert_eq!(r["kept"], json!({ "invited": 2, "seatGroup": 1, "inactive": 1 }), "{out}");
    assert_eq!(r["keptHolders"], json!(["a-invited", "a-delegated", "a-off", "g-seat"]), "{out}");
    assert_eq!(r["keptAssignments"], json!(["asg-1", "asg-2", "asg-3", "asg-4"]), "{out}");
    assert_eq!(r["seated"], 2, "{out}");
    assert_eq!(r["ended"], 2, "{out}");
    assert_eq!(seated(&f, "room-1"), vec!["a-module", "a-ok"]);
    // only the fitting holders' assignments end; the kept ones stay
    let deleted: Vec<Value> = f
        .ops()
        .into_iter()
        .filter(|o| o["op"] == "delete")
        .map(|o| o["id"].clone())
        .collect();
    assert_eq!(deleted, vec![json!("asg-5"), json!("asg-6")]);
    assert!(
        !f.ops()
            .iter()
            .any(|o| o["op"] == "seat" && ["a-invited", "a-delegated", "a-off", "g-seat"].contains(&o["holder"].as_str().unwrap()))
    );
    // a second run keeps them again and writes nothing
    f.orders.borrow_mut().clear();
    let again = upgrade(&f, json!({}));
    assert_eq!(
        again["readers"]["kept"],
        json!({ "invited": 2, "seatGroup": 1, "inactive": 1 }),
        "{again}"
    );
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// The query for the former assignments is a plain `where` on the indexed attribute `profile`,
/// no named filter, asked as the carrier `readers`.
#[test]
fn the_former_assignments_are_found_with_a_plain_query() {
    let f = tenant(vec![room("room-1", "room-dms", Some("dms:channel"))]);
    upgrade(&f, json!({}));
    assert!(
        f.queries
            .borrow()
            .iter()
            .any(|q| q["where"] == "profile in ('dms:channelReader', 'dms:sourceReader', 'dms:einvoiceReader')"),
        "{:?}",
        f.queries.borrow()
    );
}

/// `deactivated` lies in the part `base:Account`, which the carrier `system` does not read (its
/// rights on `base:AgentAccount` and `base:Carrier` do not cover it): the check reads it as the
/// carrier `readers`, which reads `base:Account`. A deactivated account is kept (the kernel would
/// seat it); an account whose part says nothing, or one the carrier does not read, counts as
/// active.
#[test]
fn a_deactivated_account_is_read_where_its_part_lies() {
    let person = |parts: Value| json!({ "id": "a-off", "types": [{ "type": "base:PersonAccount" }], "parts": parts, "references": {} });
    let account_part = json!({ "type": "base:Account", "attributes": { "login": "off", "deactivated": true } });
    let own_part = json!({ "type": "base:PersonAccount", "attributes": {} });
    // as the carriers see the account: `system` without the part `base:Account`, `readers` with it
    let system = tenant(vec![person(json!([own_part.clone()]))]);
    let readers = tenant(vec![person(json!([account_part.clone(), own_part.clone()]))]);
    assert_eq!(
        crate::seats::fit(&system, &readers, "a-off").unwrap(),
        Err(crate::seats::Unfit::Inactive)
    );
    // read as `system` alone, the account looked active: the defect of the first runs
    assert_eq!(crate::seats::fit(&system, &system, "a-off").unwrap(), Ok(()));
    // active, as `readers` reads it
    let active = tenant(vec![person(
        json!([{ "type": "base:Account", "attributes": { "login": "off", "deactivated": false } }, own_part.clone()]),
    )]);
    assert_eq!(crate::seats::fit(&system, &active, "a-off").unwrap(), Ok(()));
    // an account `readers` does not find counts as active; one it fails to read is an error
    let none = tenant(vec![]);
    assert_eq!(crate::seats::fit(&system, &none, "a-off").unwrap(), Ok(()));
    let mut failing = tenant(vec![]);
    failing.fail_get = vec!["a-off".into()];
    assert!(crate::seats::fit(&system, &failing, "a-off").is_err());
}

/// `deleteChannel` ends the module's own reader assignments of 0.7 the upgrade kept at the
/// channel's room (a holder that did not fit the seat), as the carrier `readers`, before the
/// channel and its room are deleted; assignments elsewhere, of another origin or frozen stay.
#[test]
fn delete_channel_ends_the_kept_reader_assignments_of_its_room() {
    let mut frozen = assignment("asg-4", "dms:channelReader", "a-4", "room-1", Some("module:dms"));
    frozen["frozen"] = json!(true);
    let f = tenant(vec![
        room("room-1", "room-dms", Some("dms:channel")),
        room("room-2", "room-dms", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
        assignment("asg-1", "dms:channelReader", "a-off", "room-1", Some("module:dms")),
        assignment("asg-2", "dms:sourceReader", "a-off", "room-1", Some("module:dms")),
        assignment("asg-3", "dms:channelReader", "a-3", "room-1", None),
        frozen,
        assignment("asg-5", "dms:channelReader", "a-off", "room-2", Some("module:dms")),
    ]);
    let mut caller = Fake::default().with("c1", f.views["c1"].clone());
    caller.may_on = vec![
        ("room-dms".into(), "create@dms:Channel".into()),
        ("c1".into(), "write@dms:Channel".into()),
    ];
    let out = crate::delete_channel(&caller, &f, &f, &json!({ "id": "c1" })).unwrap();
    assert_eq!(out, json!({ "id": "c1", "room": "room-1" }));
    let orders = f.orders.borrow().clone();
    assert_eq!(
        orders[0],
        json!([{ "op": "delete", "id": "asg-1" }, { "op": "delete", "id": "asg-2" }]),
        "{orders:?}"
    );
    assert!(
        orders[1]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o == &json!({ "op": "delete", "id": "c1" })),
        "{orders:?}"
    );
    assert!(
        f.queries
            .borrow()
            .iter()
            .any(|q| q == &json!({ "room": "room-1", "references": true, "limit": 500 })),
        "{:?}",
        f.queries.borrow()
    );
}

/// A seat the kernel did not take: the order went through, but the seat's holders, read again,
/// do not name the holder. Its assignment is not ended and it is kept (`notSeated`); the others
/// of the page are converted.
#[test]
fn an_assignment_ends_only_when_the_seat_names_its_holder() {
    let mut f = tenant(vec![
        room("room-1", "room-dms", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
        carrier("a-1", "base:Account"),
        carrier("a-2", "base:Account"),
        assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms")),
        assignment("asg-2", "dms:channelReader", "a-2", "room-1", Some("module:dms")),
    ]);
    f.seat_ignored = vec!["a-2".into()];
    let out = upgrade(&f, json!({}));
    assert_eq!(
        out["readers"],
        json!({ "seated": 1, "present": 0, "ended": 1, "left": 0, "kept": { "notSeated": 1 }, "keptHolders": ["a-2"],
                "keptAssignments": ["asg-2"], "named": 0, "namedHolders": [], "converted": 0, "convertedAssignments": [] }),
        "{out}"
    );
    assert_eq!(seated(&f, "room-1"), vec!["a-1"]);
    let deletes: Vec<Value> = f.ops().into_iter().filter(|o| o["op"] == "delete").collect();
    assert_eq!(deletes, vec![json!({ "op": "delete", "id": "asg-1" })]);
}

/// An assignment at more than one room is left for an administrator (`left`), not converted.
#[test]
fn an_assignment_at_several_rooms_is_left() {
    let mut two = assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms"));
    two["rooms"] = json!(["room-1", "room-2"]);
    let f = tenant(vec![
        room("room-1", "room-dms", Some("dms:channel")),
        room("room-2", "room-dms", Some("dms:channel")),
        carrier("a-1", "base:Account"),
        two,
    ]);
    let out = upgrade(&f, json!({}));
    assert_eq!(out["readers"]["left"], 1, "{out}");
    assert_eq!(out["readers"]["seated"], 0, "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A channel the module made stays its own when its room of kind `dms:channel` is moved out of the
/// module room: `deleteChannel` deletes it with its room.
#[test]
fn a_moved_channel_room_of_the_kind_is_still_the_modules() {
    let f = tenant(vec![
        room("room-moved", "room-elsewhere", Some("dms:channel")),
        old_channel("c1", "room-moved", &[]),
    ]);
    let mut caller = Fake::default().with("c1", f.views["c1"].clone());
    caller.may_on = vec![
        ("room-dms".into(), "create@dms:Channel".into()),
        ("c1".into(), "write@dms:Channel".into()),
    ];
    assert!(crate::channel::is_dms_room(&f, "room-moved"));
    let out = crate::delete_channel(&caller, &f, &f, &json!({ "id": "c1" })).unwrap();
    assert_eq!(out, json!({ "id": "c1", "room": "room-moved" }));
    let orders = f.orders.borrow().clone();
    let last = orders.last().unwrap().as_array().unwrap().clone();
    assert!(last.contains(&json!({ "op": "delete", "id": "c1" })), "{orders:?}");
    assert!(last.contains(&json!({ "op": "delete", "id": "room-moved" })), "{orders:?}");
}

/// On an update from before 0.7.0-alpha.12 a `dms:sourceReader` outside a channel's room (it read
/// there under 0.5 and up to 0.7.0-alpha.11; at the root every document of the tenant) becomes a
/// `dms:reader` of the same holder at the same room, made by the module or by hand, whatever the
/// holder (a deactivated account too); the reader assignment comes in an order of its own before
/// the old one ends. One at a channel's room still goes to the seat; a frozen room, a frozen
/// assignment, one of another origin and a `dms:channelReader` outside a channel's room are left.
#[test]
fn a_source_reader_outside_a_channel_room_becomes_a_reader() {
    let root = json!({ "id": "room-root", "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": {} }], "references": {} });
    let mut frozen_room = room("room-cold", "room-root", None);
    frozen_room["frozen"] = json!(true);
    let mut frozen_asg = assignment("asg-6", "dms:sourceReader", "a-6", "room-root", None);
    frozen_asg["frozen"] = json!(true);
    let mut inactive = carrier("a-5", "base:Account");
    inactive["parts"] = json!([{ "type": "base:Account", "attributes": { "deactivated": true } }]);
    let stock = || {
        tenant(vec![
            root.clone(),
            room("room-dms", "room-root", None),
            room("room-x", "room-root", None),
            room("room-1", "room-dms", Some("dms:channel")),
            frozen_room.clone(),
            old_channel("c1", "room-1", &[]),
            carrier("g-1", "base:Group"),
            carrier("a-2", "base:Account"),
            carrier("a-3", "base:Account"),
            carrier("a-4", "base:Account"),
            inactive.clone(),
            carrier("a-6", "base:Account"),
            carrier("a-7", "base:Account"),
            carrier("a-8", "base:Account"),
            carrier("a-9", "base:Account"),
            assignment("asg-1", "dms:sourceReader", "g-1", "room-root", None),
            assignment("asg-2", "dms:sourceReader", "a-2", "room-root", Some("module:dms")),
            assignment("asg-3", "dms:sourceReader", "a-3", "room-x", None),
            assignment("asg-4", "dms:sourceReader", "a-4", "room-dms", Some("module:dms")),
            assignment("asg-5", "dms:sourceReader", "a-5", "room-root", None),
            frozen_asg.clone(),
            assignment("asg-7", "dms:sourceReader", "a-7", "room-1", None),
            assignment("asg-8", "dms:sourceReader", "a-8", "room-root", Some("invite:agent")),
            assignment("asg-9", "dms:sourceReader", "a-9", "room-cold", None),
            assignment("asg-10", "dms:channelReader", "a-9", "room-x", None),
        ])
    };
    let f = stock();
    let out = upgrade(
        &f,
        json!({ "on": "upgrade", "module": "dms", "from": "0.5.3", "to": "0.8.0-alpha.3" }),
    );
    assert!(out.get("more").is_none(), "{out}");
    let r = &out["readers"];
    assert_eq!(r["converted"], 5, "{out}");
    assert_eq!(
        r["convertedAssignments"],
        json!(["asg-1", "asg-2", "asg-3", "asg-4", "asg-5"]),
        "{out}"
    );
    // the channel's room: seated as before
    assert_eq!(r["seated"], 1, "{out}");
    assert_eq!(seated(&f, "room-1"), vec!["a-7"]);
    // frozen assignment, other origin, frozen room, a channel reader outside a channel's room
    assert_eq!(r["left"], 4, "{out}");
    let orders = f.orders.borrow().clone();
    let made: Vec<(String, String)> = orders
        .iter()
        .filter(|o| o[0]["op"] == "create")
        .map(|o| {
            assert_eq!(o.as_array().unwrap().len(), 2, "an order of its own: {o}");
            assert_eq!(o[0]["types"], json!({ "base:Assignment": { "profile": "dms:reader" } }), "{o}");
            assert_eq!(o[1]["reference"], "base:Assignment.holder", "{o}");
            (o[0]["room"].as_str().unwrap().to_string(), o[1]["to"].as_str().unwrap().to_string())
        })
        .collect();
    let pair = |r: &str, h: &str| (r.to_string(), h.to_string());
    assert_eq!(
        made,
        vec![
            pair("room-root", "g-1"),
            pair("room-root", "a-2"),
            pair("room-x", "a-3"),
            pair("room-dms", "a-4"),
            pair("room-root", "a-5")
        ]
    );
    // the old ones end after every reader assignment is made, in the order that ends the
    // channel's former readers
    let last = orders.last().unwrap();
    let deleted: Vec<&str> = last.as_array().unwrap().iter().filter_map(|o| o["id"].as_str()).collect();
    assert_eq!(deleted, vec!["asg-1", "asg-2", "asg-3", "asg-4", "asg-5", "asg-7"], "{last}");
    let first_delete = orders.iter().position(|o| o[0]["op"] == "delete").unwrap();
    let last_create = orders.iter().rposition(|o| o[0]["op"] == "create").unwrap();
    assert!(last_create < first_delete, "{orders:?}");

    // from 0.7.0-alpha.12 on a source reader granted nothing: nothing is converted
    let f = stock();
    let out = upgrade(
        &f,
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.12", "to": "0.8.0-alpha.3" }),
    );
    assert_eq!(out["readers"]["converted"], 0, "{out}");
    assert!(f.ops().iter().all(|o| o["op"] != "create"), "{:?}", f.ops());
}

/// A holder that holds a `dms:reader` at the room already (an earlier run, or an administrator)
/// gets no second one; its source reader ends all the same.
#[test]
fn a_reader_already_there_is_not_made_twice() {
    let root = json!({ "id": "room-root", "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": {} }], "references": {} });
    let f = tenant(vec![
        root,
        carrier("a-1", "base:Account"),
        assignment("asg-1", "dms:sourceReader", "a-1", "room-root", None),
        assignment("asg-r", "dms:reader", "a-1", "room-root", Some("module:dms")),
    ]);
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.6.3" }));
    assert_eq!(out["readers"]["converted"], 1, "{out}");
    assert_eq!(f.ops(), vec![json!({ "op": "delete", "id": "asg-1" })]);
}

/// Holders the kernel would refuse a `dms:reader` (an invited agent's account, another module's
/// agent or drone account, a seat group) or that the module cannot read get none: no order is
/// sent for them (a refused order would abort the hook on every attempt), their source readers
/// are kept with the reason; a `dms:reader` of a rule does not count as there already.
#[test]
fn a_source_reader_whose_holder_the_kernel_refuses_is_kept() {
    let root = json!({ "id": "room-root", "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": {} }], "references": {} });
    let mut invited = carrier("a-inv", "base:AgentAccount");
    invited["references"]["delegation"] = json!(["del-1"]);
    let mut module_agent = carrier("a-mod", "base:AgentAccount");
    module_agent["parts"] = json!([{ "type": "base:AgentAccount", "attributes": { "origin": "module:mail" } }]);
    let mut seat_group = carrier("g-seat", "base:Group");
    seat_group["parts"] = json!([{ "type": "base:Group", "attributes": { "seat": "recipients" } }]);
    let f = tenant(vec![
        root,
        invited,
        module_agent,
        seat_group,
        carrier("a-ok", "base:Account"),
        assignment("asg-1", "dms:sourceReader", "a-inv", "room-root", None),
        assignment("asg-2", "dms:sourceReader", "a-mod", "room-root", None),
        assignment("asg-3", "dms:sourceReader", "g-seat", "room-root", None),
        assignment("asg-4", "dms:sourceReader", "a-ghost", "room-root", None),
        assignment("asg-5", "dms:sourceReader", "a-ok", "room-root", None),
        assignment("asg-r", "dms:reader", "a-ok", "room-root", Some("rule:dms:x")),
    ]);
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.5.3" }));
    let r = &out["readers"];
    assert_eq!(r["converted"], 1, "{out}");
    assert_eq!(
        r["kept"],
        json!({ "invited": 1, "moduleAgent": 1, "seatGroup": 1, "unreadable": 1 }),
        "{out}"
    );
    assert_eq!(r["keptAssignments"], json!(["asg-1", "asg-2", "asg-3", "asg-4"]), "{out}");
    let ops = f.ops();
    let creates: Vec<&Value> = ops.iter().filter(|o| o["op"] == "create").collect();
    assert_eq!(creates.len(), 1, "{ops:?}");
    let links: Vec<&str> = ops.iter().filter(|o| o["op"] == "link").filter_map(|o| o["to"].as_str()).collect();
    assert_eq!(links, vec!["a-ok"], "a reader of a rule is not the module's: {ops:?}");
    let deleted: Vec<&str> = ops
        .iter()
        .filter(|o| o["op"] == "delete")
        .filter_map(|o| o["id"].as_str())
        .collect();
    assert_eq!(deleted, vec!["asg-5"], "{ops:?}");
}

/// The invited agent as the carrier reads it in practice: an agent account with a sponsor and
/// no `origin`, its `delegation` end not visible. Its source reader is kept as `invited`; no
/// order is sent for it.
#[test]
fn a_source_reader_of_an_invited_agent_without_a_visible_delegation_is_kept() {
    let root = json!({ "id": "room-root", "types": [{ "type": "base:Room" }], "parts": [{ "type": "base:Room", "attributes": {} }], "references": {} });
    let mut agent = carrier("a-agent", "base:AgentAccount");
    agent["references"]["sponsor"] = json!(["a-person"]);
    let f = tenant(vec![
        root,
        agent,
        carrier("a-person", "base:Account"),
        assignment("asg-1", "dms:sourceReader", "a-agent", "room-root", None),
    ]);
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.5.3" }));
    let r = &out["readers"];
    assert_eq!(r["converted"], 0, "{out}");
    assert_eq!(r["kept"], json!({ "invited": 1 }), "{out}");
    assert_eq!(r["keptAssignments"], json!(["asg-1"]), "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// `deleteChannel` at a protected channel room: the admin's questions answer no under the
/// protection, and the answer is the kernel's `room.protected` (art `delete`) instead of
/// `rights.denied`; nothing is deleted. Without the protection it stays `rights.denied`.
#[test]
fn delete_channel_in_a_protected_room_answers_room_protected() {
    let mut f = tenant(vec![
        room("room-1", "room-dms", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
    ]);
    // the channel lies in its room only
    f.views.get_mut("c1").unwrap()["rooms"] = json!(["room-1"]);
    f.protected = vec![("room-1".into(), "room-1".into())];
    let mut caller = Fake::default().with("c1", f.views["c1"].clone());
    caller.may_on = vec![("room-dms".into(), "create@dms:Channel".into())];
    caller.protection_unknown = true;
    let e = crate::delete_channel(&caller, &f, &f, &json!({ "id": "c1" })).unwrap_err();
    let v = error_of(&e);
    assert_eq!(
        (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
        (Some("room.protected"), Some("room-1"), Some("delete")),
        "{e}"
    );
    assert!(f.orders.borrow().is_empty());
    caller.may_on.clear();
    let e = crate::delete_channel(&caller, &f, &f, &json!({ "id": "c1" })).unwrap_err();
    assert!(e.contains("room.protected"), "{e}");
    f.protected.clear();
    let e = crate::delete_channel(&caller, &f, &f, &json!({ "id": "c1" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
}

/// `deleteChannel` of a write-protected channel (`protectedBy`) whose own room is free and that
/// also lies in a free room: `room.protected` (art `delete`) naming `protectedBy`; without it,
/// `rights.denied`. Nothing is deleted.
#[test]
fn delete_channel_of_a_write_protected_channel_answers_room_protected() {
    for marked in [true, false] {
        let mut f = tenant(vec![
            room("room-1", "room-dms", Some("dms:channel")),
            old_channel("c1", "room-1", &[]),
        ]);
        f.views.get_mut("c1").unwrap()["rooms"] = json!(["room-1", "room-2"]);
        if marked {
            f.views.get_mut("c1").unwrap()["protectedBy"] = json!("room-2");
        }
        f.protected = vec![("room-2".into(), "room-2".into())];
        let mut caller = Fake::default().with("c1", f.views["c1"].clone());
        caller.may_on = vec![("room-dms".into(), "create@dms:Channel".into())];
        caller.protection_unknown = true;
        let e = crate::delete_channel(&caller, &f, &f, &json!({ "id": "c1" })).unwrap_err();
        let v = error_of(&e);
        if marked {
            assert_eq!(
                (v["error_id"].as_str(), v["params"]["room"].as_str(), v["params"]["art"].as_str()),
                (Some("room.protected"), Some("room-2"), Some("delete")),
                "{e}"
            );
        } else {
            assert_eq!(v["error_id"], "rights.denied", "{e}");
        }
        assert!(f.orders.borrow().is_empty());
    }
}

/// A failure mark of the update (`dms:UpgradeFailure`, step `upgradeChannels`) for assignment
/// `object`, created by `by`, in the work room.
fn deferred_mark(id: &str, object: &str, by: &str, cause: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:UpgradeFailure" }],
            "parts": [{ "type": "dms:UpgradeFailure", "attributes": { "objectId": object, "step": "upgradeChannels", "cause": cause } }],
            "rooms": ["room-work"], "references": {}, "created_by": by })
}

fn add(f: &mut Fake, v: Value) {
    f.views.insert(v["id"].as_str().unwrap().into(), v.clone());
    f.query_items.push(v);
}

/// A clerk in the module room `room-dms`.
fn stock_clerk() -> Fake {
    Fake {
        rooms: json!({ "dms": "room-dms", "dms-work": "room-work" }),
        room_ids: vec!["room-dms".into()],
        may_on: vec![("room-dms".into(), "create@dms:Binder".into())],
        reads_all_ids: true,
        ..Fake::default()
    }
}

/// A whole run of `upgradeStock` with the carrier `readers` (`f` for every carrier), call after
/// call; the answers.
fn stock_run(f: &Fake, params: Value) -> Vec<Value> {
    let clerk = stock_clerk();
    let mut out = vec![];
    let mut p = params.clone();
    loop {
        let a = crate::upgrade_stock_with(&clerk, f, Some(f), &p, None).unwrap();
        let next = a.get("next").cloned();
        out.push(a);
        match next {
            // `next` carries the run's options
            Some(n) => {
                p = json!({ "next": n });
                if let Some(l) = params.get("limit") {
                    p["limit"] = l.clone();
                }
            }
            None => return out,
        }
        assert!(out.len() < 40, "no end");
    }
}

/// The sum of `caughtUp.readers.<key>` over the answers of a run.
fn caught(answers: &[Value], key: &str) -> u64 {
    answers.iter().filter_map(|a| a["caughtUp"]["readers"][key].as_u64()).sum()
}

/// A channel room of the module (under `room-dms`, linked by `channel`), with or without its kind.
fn channel_room(id: &str, channel: &str, kind: Option<&str>) -> Value {
    let mut r = room(id, "room-dms", kind);
    r["references"]["channel"] = json!([channel]);
    r
}

fn reader_creates(f: &Fake) -> Vec<Value> {
    f.ops()
        .into_iter()
        .filter(|o| o["op"] == "create" && o["types"]["base:Assignment"].is_object())
        .collect()
}

/// An update from before 0.7.0-alpha.12 while the channel's room is protected: the room gets no
/// kind, the hook writes nothing there and still succeeds, and the source reader it would convert
/// gets a mark. Once the protection is lifted, `upgradeStock` does not take the room, which still
/// has no kind, for a plain room: the source reader does not become a reader of the whole room,
/// and its mark stays. The next update gives the room its kind and seats both readers, the marked
/// one as the update it was passed over in would have; the mark goes.
#[test]
fn a_protected_channel_room_without_its_kind_waits_for_the_next_update() {
    let mut f = tenant(vec![
        channel_room("room-1", "c1", None),
        old_channel("c1", "room-1", &[]),
        carrier("a-1", "base:Account"),
        carrier("a-3", "base:Account"),
        assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms")),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-1", None),
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-1".into(), "room-1".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.11" }));
    assert!(out.get("more").is_none(), "{out}");
    assert_eq!(
        out["kinds"],
        json!({ "set": 0, "present": 0, "skipped": 0, "protected": 1 }),
        "{out}"
    );
    assert_eq!(out["readers"]["protected"], 2, "{out}");
    let ops = f.ops();
    assert_eq!(ops.len(), 1, "{ops:?}");
    assert_eq!(ops[0]["room"], "room-work");
    assert_eq!(
        ops[0]["types"]["dms:UpgradeFailure"],
        json!({ "objectId": "asg-3", "step": "upgradeChannels", "cause": "room.protected" })
    );
    add(
        &mut f,
        deferred_mark("m-3", "asg-3", super::fake::CARRIER_ACCOUNT, "room.protected"),
    );
    // lifted: the room has no kind, so no seat and no plain room either
    f.protected.clear();
    f.orders.borrow_mut().clear();
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    // nothing changed, but the work still pending is shown
    assert_eq!(caught(&answers, "waitingForKind"), 2, "{answers:?}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // the next update gives the room its kind and seats the readers
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    assert_eq!(out["kinds"]["set"], 1, "{out}");
    assert_eq!(out["readers"]["seated"], 2, "{out}");
    assert_eq!(out["readers"]["ended"], 2, "{out}");
    assert_eq!(seated(&f, "room-1"), vec!["a-1", "a-3"]);
    assert!(reader_creates(&f).is_empty(), "{:?}", f.ops());
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "m-3" })), "{:?}", f.ops());
}

/// The account of the carrier `rooms` in these tests, which created the channel rooms: another
/// identity than `system` and `readers`.
const ROOMS_ACCOUNT: &str = "acct-rooms";

/// A channel room the update left without its kind, as the carrier `rooms` created it, with a
/// reader assignment and a reader the channel named without one.
fn kindless_tenant(kind: Option<&str>, creator: &str) -> Fake {
    kindless_tenant_in(kind, creator, None)
}

/// [`kindless_tenant`] with the channel placed in the room `placed` as well.
fn kindless_tenant_in(kind: Option<&str>, creator: &str, placed: Option<&str>) -> Fake {
    let mut channel = old_channel("c1", "room-1", &["a-2"]);
    if let Some(r) = placed {
        channel["rooms"] = json!([r]);
    }
    kindless_tenant_with(kind, creator, channel, vec![])
}

/// [`kindless_tenant`] with the channel `channel` and further objects `more`.
fn kindless_tenant_with(kind: Option<&str>, creator: &str, channel: Value, more: Vec<Value>) -> Fake {
    let mut room = channel_room("room-1", "c1", kind);
    room["created_by"] = json!(creator);
    let mut views = vec![
        room,
        channel,
        carrier("a-1", "base:Account"),
        carrier("a-2", "base:Account"),
        assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms")),
    ];
    views.extend(more);
    let mut f = tenant(views);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f
}

/// The carrier `rooms` of the tenant `f` (set up in full before): an identity of its own
/// ([`ROOMS_ACCOUNT`]) with the same protections, living in one state with `f`, with its own
/// orders.
fn rooms_carrier(f: &mut Fake) -> Fake {
    let mut rooms = Fake {
        me: ROOMS_ACCOUNT.into(),
        live: true,
        typed_queries: true,
        rooms: f.rooms.clone(),
        protected: f.protected.clone(),
        views: f.views.clone(),
        query_items: f.query_items.clone(),
        ..Fake::default()
    };
    f.share_live(&mut rooms);
    rooms
}

/// A whole run of `upgradeStock` with the carriers `system` and `readers` (`f`) and `rooms`; the
/// answers.
fn stock_run_rooms(f: &Fake, rooms: Option<&Fake>, params: Value) -> Vec<Value> {
    let clerk = stock_clerk();
    let mut out = vec![];
    let mut p = params;
    let rooms: Option<&dyn crate::Host> = rooms.map(|r| r as &dyn crate::Host);
    loop {
        let a = crate::upgrade_stock_carriers(&clerk, f, Some(f), rooms, &p, None).unwrap();
        let next = a.get("next").cloned();
        out.push(a);
        match next {
            // `next` carries the run's options
            Some(n) => p = json!({ "next": n }),
            None => return out,
        }
        assert!(out.len() < 40, "no end");
    }
}

/// The kinds of channel rooms `upgradeStock` counted over a run.
fn caught_kinds(answers: &[Value], key: &str) -> u64 {
    answers.iter().filter_map(|a| a["caughtUp"]["kinds"][key].as_u64()).sum()
}

const CATCH_UP: [&str; 3] = ["catchUpChannels", "catchUpSeats", "catchUpReaders"];

fn kind_update() -> Value {
    json!({ "op": "update", "id": "room-1", "types": { "base:Room": { "kind": "dms:channel" } } })
}

/// A kernel with the feature `room-kind-later` lets the carrier that created a room give it its
/// kind outside a lifecycle hook: in a run with `roomKindLater`, the step `catchUpSeats` gives the
/// channel room the update left without its kind the kind `dms:channel`, as `rooms` (not as
/// `system`), in the same `update` as the hook; the reader the channel named without an assignment
/// is counted as named, and the step `catchUpReaders` seats the holder of the reader assignment and
/// ends it. The option is carried in `next`, and a second run finds nothing left.
#[test]
fn a_channel_room_without_its_kind_gets_it_from_upgrade_stock_where_the_kernel_lets_it() {
    let mut f = kindless_tenant(None, ROOMS_ACCOUNT);
    let rooms = rooms_carrier(&mut f);
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&answers, "set"), 1, "{answers:?}");
    assert_eq!(rooms.ops(), vec![kind_update()], "as the carrier rooms");
    assert!(!f.ops().contains(&kind_update()), "{:?}", f.ops());
    assert_eq!(seated(&f, "room-1"), vec!["a-1"]);
    assert_eq!(caught(&answers, "seated"), 1, "{answers:?}");
    assert_eq!(caught(&answers, "ended"), 1, "{answers:?}");
    assert_eq!(caught(&answers, "named"), 1, "{answers:?}");
    assert_eq!(caught(&answers, "waitingForKind"), 0, "{answers:?}");
    assert!(reader_creates(&f).is_empty(), "{:?}", f.ops());
    // the option goes along in `next`
    let first = crate::upgrade_stock_carriers(
        &stock_clerk(),
        &f,
        Some(&f),
        Some(&rooms),
        &json!({ "roomKindLater": true, "limit": 1 }),
        None,
    )
    .unwrap();
    assert_eq!(first["next"]["roomKindLater"], true, "{first}");
    // again: the room has its kind, nothing to do
    f.orders.borrow_mut().clear();
    rooms.orders.borrow_mut().clear();
    let again = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&again, "set"), 0, "{again:?}");
    assert!(f.ops().is_empty() && rooms.ops().is_empty(), "{:?} {:?}", f.ops(), rooms.ops());
}

/// The creator is compared with the account of the carrier `rooms`: a room `system` created (the
/// account of `system` and `readers` here) is not the one of `rooms`, so it waits as `notOwn`.
#[test]
fn the_creator_is_compared_with_the_carrier_rooms() {
    let mut f = kindless_tenant(None, super::fake::CARRIER_ACCOUNT);
    let rooms = rooms_carrier(&mut f);
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&answers, "notOwn"), 1, "{answers:?}");
    assert!(f.ops().is_empty() && rooms.ops().is_empty(), "{:?} {:?}", f.ops(), rooms.ops());
}

/// A scan source of an earlier version whose room gets the kind from `upgradeStock`: its former
/// list is read first and unlinked after the kind is set, as `system`; a reader named there
/// without an assignment is counted as named, one whose `dms:sourceReader` the update marked for
/// conversion is not (as in the hook, which converts it).
#[test]
fn a_scan_source_loses_its_former_list_when_its_room_gets_the_kind_later() {
    let mut source = old_channel("c1", "room-1", &[]);
    source["types"] = json!([{ "type": "dms:ScanSource" }, { "type": "dms:Channel" }]);
    source["references"]["readers"] = json!(["a-2", "a-3"]);
    let mut f = kindless_tenant_with(
        None,
        ROOMS_ACCOUNT,
        source,
        vec![
            carrier("a-3", "base:Account"),
            assignment("asg-3", "dms:sourceReader", "a-3", "room-1", None),
            deferred_mark("m-3", "asg-3", super::fake::CARRIER_ACCOUNT, "room.protected"),
        ],
    );
    let rooms = rooms_carrier(&mut f);
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&answers, "set"), 1, "{answers:?}");
    assert_eq!(caught(&answers, "named"), 1, "only a-2: {answers:?}");
    let unlink = json!([
        { "op": "unlink", "id": "c1", "end": "readers", "target": "a-2" },
        { "op": "unlink", "id": "c1", "end": "readers", "target": "a-3" },
    ]);
    assert!(f.orders.borrow().contains(&unlink), "{:?}", f.orders.borrow());
    assert_eq!(seated(&f, "room-1"), vec!["a-1", "a-3"]);
}

/// A frozen channel room keeps its data: no kind, nothing written.
#[test]
fn a_frozen_channel_room_gets_no_kind_later() {
    let mut f = kindless_tenant(None, ROOMS_ACCOUNT);
    f.views.get_mut("room-1").unwrap()["frozen"] = json!(true);
    for v in f.query_items.iter_mut().filter(|v| v["id"] == "room-1") {
        v["frozen"] = json!(true);
    }
    let rooms = rooms_carrier(&mut f);
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&answers, "set"), 0, "{answers:?}");
    assert!(rooms.ops().is_empty(), "{:?}", rooms.ops());
}

/// Without `roomKindLater`, or without the carrier `rooms`, the run is as before: the room waits
/// for the next activation or update of the module, its reader counted as waiting for the kind.
/// `roomKindLater: false` with a `next` that carries the option switches it off.
#[test]
fn without_room_kind_later_the_channel_room_waits_as_before() {
    for (params, with_rooms) in [
        (json!({ "only": CATCH_UP }), true),
        (json!({ "only": CATCH_UP, "roomKindLater": false }), true),
        (json!({ "only": CATCH_UP, "roomKindLater": true }), false),
    ] {
        let mut f = kindless_tenant(None, ROOMS_ACCOUNT);
        let rooms = rooms_carrier(&mut f);
        let answers = stock_run_rooms(&f, with_rooms.then_some(&rooms), params.clone());
        assert!(
            f.ops().is_empty() && rooms.ops().is_empty(),
            "{params} {:?} {:?}",
            f.ops(),
            rooms.ops()
        );
        assert_eq!(caught(&answers, "waitingForKind"), 1, "{params} {answers:?}");
        assert!(answers.iter().all(|a| a["caughtUp"].get("kinds").is_none()), "{params} {answers:?}");
    }
    // a `next` with the option, and `roomKindLater: false`: off from this call on
    let mut f = kindless_tenant(None, ROOMS_ACCOUNT);
    let rooms = rooms_carrier(&mut f);
    let clerk = stock_clerk();
    let next = json!({ "step": "catchUpChannels", "after": null, "pass": 1, "only": CATCH_UP, "roomKindLater": true });
    assert_eq!(crate::upgrade::Cursor::from_state(&next).map(|c| c.kind_later), Some(true));
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "next": next, "roomKindLater": false }));
    assert!(
        answers
            .iter()
            .all(|a| a.get("next").is_none_or(|n| n.get("roomKindLater").is_none())),
        "{answers:?}"
    );
    assert!(rooms.ops().is_empty(), "{:?}", rooms.ops());
    let e = crate::upgrade_stock_carriers(&clerk, &stock_clerk(), None, None, &json!({ "roomKindLater": "yes" }), None).unwrap_err();
    assert_eq!(error_of(&e)["params"]["param"], "roomKindLater", "{e}");
}

/// `roomKindLater` on a kernel without the feature `room-kind-later`: the kernel refuses the kind
/// (`room.kind_fixed`). The call fails as the kernel took it back, but its `next` goes on without
/// the option and carries no failure, with a hint; the run then ends as one without it, and no
/// mark is written.
#[test]
fn room_kind_later_on_a_kernel_without_the_feature_switches_itself_off() {
    let mut f = kindless_tenant(None, ROOMS_ACCOUNT);
    let mut rooms = rooms_carrier(&mut f);
    rooms.kind_later_missing = true;
    let clerk = stock_clerk();
    let e = crate::upgrade_stock_carriers(
        &clerk,
        &f,
        Some(&f),
        Some(&rooms),
        &json!({ "only": CATCH_UP, "roomKindLater": true }),
        None,
    )
    .unwrap_err();
    let v = error_of(&e);
    assert_eq!(v["error_id"], "dms.upgrade_object_failed", "{e}");
    assert_eq!(v["params"]["cause"]["error_id"], "room.kind_fixed", "{e}");
    assert_eq!(v["params"]["roomKindLater"], false, "{e}");
    assert!(v["params"]["hint"].as_str().unwrap().contains("room-kind-later"), "{e}");
    let next = v["params"]["next"].clone();
    assert!(
        next.get("roomKindLater").is_none() && next.get("failure").is_none() && next.get("until").is_none(),
        "{next}"
    );
    f.orders.borrow_mut().clear();
    rooms.orders.borrow_mut().clear();
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "next": next }));
    assert_eq!(caught(&answers, "waitingForKind"), 1, "{answers:?}");
    assert!(
        f.ops().iter().all(|o| o["types"]["dms:UpgradeFailure"].is_null()),
        "no mark: {:?}",
        f.ops()
    );
    assert!(f.ops().is_empty() && rooms.ops().is_empty(), "{:?} {:?}", f.ops(), rooms.ops());
}

/// In a run with `roomKindLater`, a room still protected, or whose channel lies in a protected
/// room, gets no kind and is counted as protected; nothing is written, so the call goes through.
#[test]
fn a_channel_room_still_protected_gets_no_kind_from_upgrade_stock() {
    for protector in ["room-1", "room-x"] {
        let mut f = kindless_tenant_in(None, ROOMS_ACCOUNT, Some("room-x"));
        f.protected = vec![(protector.into(), protector.into())];
        let rooms = rooms_carrier(&mut f);
        let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
        assert_eq!(caught_kinds(&answers, "protected"), 1, "{protector} {answers:?}");
        assert_eq!(caught_kinds(&answers, "set"), 0, "{protector} {answers:?}");
        assert!(f.ops().is_empty() && rooms.ops().is_empty(), "{protector} {:?}", rooms.ops());
    }
}

/// In a run with `roomKindLater`, a channel room with a kind of another module keeps it (a room's
/// kind is fixed once set, `room.kind_fixed`), and a room another identity created waits for the
/// next update (the kernel lets only the creator give the kind outside a lifecycle hook,
/// `room.kind_fixed` too): both are counted, nothing is written, and the call goes through.
#[test]
fn a_channel_room_of_a_foreign_kind_or_creator_is_left_and_counted() {
    let mut f = kindless_tenant(Some("other:desk"), ROOMS_ACCOUNT);
    let rooms = rooms_carrier(&mut f);
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&answers, "foreign"), 1, "{answers:?}");
    assert!(f.ops().is_empty() && rooms.ops().is_empty(), "{:?}", rooms.ops());
    let mut f = kindless_tenant(None, "acct-someone");
    let rooms = rooms_carrier(&mut f);
    let answers = stock_run_rooms(&f, Some(&rooms), json!({ "only": CATCH_UP, "roomKindLater": true }));
    assert_eq!(caught_kinds(&answers, "notOwn"), 1, "{answers:?}");
    assert_eq!(caught_kinds(&answers, "set"), 0, "{answers:?}");
    assert!(f.ops().is_empty() && rooms.ops().is_empty(), "{:?}", rooms.ops());
    assert_eq!(caught(&answers, "waitingForKind"), 1, "{answers:?}");
}

/// The channel lies in a protected room, its own room does not: the room gets no kind (the hook
/// would unlink from the channel), and the readers phase leaves its readers as they are, with the
/// mark of the source reader; none becomes a reader of the whole room.
#[test]
fn a_channel_in_a_protected_room_keeps_its_readers_until_its_room_has_the_kind() {
    let mut channel = old_channel("c1", "room-1", &[]);
    channel["rooms"] = json!(["room-x"]);
    let mut f = tenant(vec![
        channel_room("room-1", "c1", None),
        channel,
        carrier("a-1", "base:Account"),
        carrier("a-3", "base:Account"),
        assignment("asg-1", "dms:channelReader", "a-1", "room-1", Some("module:dms")),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-1", None),
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-x".into(), "room-x".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.11" }));
    assert_eq!(out["kinds"]["protected"], 1, "{out}");
    assert_eq!(out["readers"]["waitingForKind"], 2, "{out}");
    assert!(out["readers"].get("protected").is_none(), "{out}");
    assert!(reader_creates(&f).is_empty(), "{:?}", f.ops());
    let ops = f.ops();
    assert_eq!(ops.len(), 1, "the mark only: {ops:?}");
    assert_eq!(ops[0]["types"]["dms:UpgradeFailure"]["objectId"], "asg-3");
}

/// The tenant of the next tests: a channel's room with the kind, protected during the update,
/// with a reader and a source reader; the hook (an update from before 0.7.0-alpha.12) passed both
/// over and marked the source reader (the mark `m-3`, made by `by`). The protection is lifted.
fn passed_over(by: &str, cause: &str) -> Fake {
    let mut f = tenant(vec![
        channel_room("room-2", "c2", Some("dms:channel")),
        old_channel("c2", "room-2", &[]),
        carrier("a-2", "base:Account"),
        carrier("a-3", "base:Account"),
        assignment("asg-2", "dms:channelReader", "a-2", "room-2", Some("module:dms")),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-2", None),
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-2".into(), "room-dms".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.11" }));
    assert_eq!(out["readers"]["protected"], 2, "{out}");
    assert!(seated(&f, "room-2").is_empty());
    add(&mut f, deferred_mark("m-3", "asg-3", by, cause));
    f.protected.clear();
    f.orders.borrow_mut().clear();
    f
}

/// `upgradeStock` catches up what the update passed over in a protected room once the protection
/// is lifted, in its steps `catchUpChannels` and `catchUpReaders`, which keep their position from
/// call to call (`next`): the readers take the seat before their assignments end, the marked
/// source reader too, and its mark goes. `caughtUp` answers counts, no ids. A run without the
/// steps changes nothing; a second run finds nothing to do.
#[test]
fn upgrade_stock_catches_up_the_readers_call_by_call() {
    let f = passed_over(super::fake::CARRIER_ACCOUNT, "room.protected");
    // without the steps that catch up: nothing
    let answers = stock_run(&f, json!({ "only": "catchUpChannels" }));
    assert!(answers.iter().all(|a| a.get("caughtUp").is_none()), "{answers:?}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // one assignment per call: the position goes on from call to call
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"], "limit": 1 }));
    assert!(answers.len() >= 2, "{answers:?}");
    assert_eq!(answers[0]["next"]["step"], "catchUpReaders", "{answers:?}");
    assert_eq!(answers[0]["caughtUp"]["readers"]["seated"], 1, "{answers:?}");
    assert_eq!(caught(&answers, "seated"), 2, "{answers:?}");
    assert_eq!(caught(&answers, "ended"), 2, "{answers:?}");
    for a in &answers {
        let r = &a["caughtUp"]["readers"];
        for k in ["keptHolders", "keptAssignments", "namedHolders", "convertedAssignments"] {
            assert!(r.get(k).is_none(), "{k} in {a}");
        }
    }
    assert_eq!(seated(&f, "room-2"), vec!["a-2", "a-3"]);
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "m-3" })), "{:?}", f.ops());
    assert!(reader_creates(&f).is_empty(), "{:?}", f.ops());
    // again: nothing to do
    f.orders.borrow_mut().clear();
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert_eq!(caught(&answers, "seated") + caught(&answers, "ended"), 0, "{answers:?}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A mark the carrier did not make (the role responsible for the stock may create marks), or one
/// with another cause, converts nothing: the source reader stays as the update left it, and the
/// mark stays.
#[test]
fn a_mark_the_carrier_did_not_make_converts_nothing() {
    for (by, cause) in [("acct-stock", "room.protected"), (super::fake::CARRIER_ACCOUNT, "internal")] {
        let f = passed_over(by, cause);
        let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
        // the channel reader is seated, the source reader is left
        assert_eq!(caught(&answers, "seated"), 1, "{by}: {answers:?}");
        assert_eq!(seated(&f, "room-2"), vec!["a-2"], "{by}");
        assert!(!f.ops().contains(&json!({ "op": "delete", "id": "asg-3" })), "{by}: {:?}", f.ops());
        assert!(!f.ops().contains(&json!({ "op": "delete", "id": "m-3" })), "{by}: {:?}", f.ops());
    }
}

/// A protected work room as well: the mark cannot be written, the hook still succeeds and counts
/// the source reader as unrecorded.
#[test]
fn a_protected_work_room_leaves_the_source_reader_unrecorded() {
    let mut f = tenant(vec![
        channel_room("room-2", "c2", Some("dms:channel")),
        old_channel("c2", "room-2", &[]),
        carrier("a-3", "base:Account"),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-2", None),
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-2".into(), "room-dms".into()), ("room-work".into(), "room-dms".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.11" }));
    assert_eq!(out["readers"]["protected"], 1, "{out}");
    assert_eq!(out["readers"]["protectedUnrecorded"], 1, "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A scan source in a protected room: the hook passes it over (`channels.protected`) and
/// succeeds; once the protection is lifted, `upgradeStock` makes it a channel.
#[test]
fn a_scan_source_in_a_protected_room_becomes_a_channel_in_upgrade_stock() {
    let source = json!({ "id": "s1", "types": [{ "type": "dms:ScanSource" }],
        "parts": [{ "type": "dms:ScanSource", "attributes": { "name": "Scanner", "location": "/srv/scans" } }],
        "rooms": ["room-s"], "references": { "room": ["room-s"] } });
    let mut f = tenant(vec![room("room-s", "room-dms", None), source]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-s".into(), "room-s".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.5.4" }));
    assert_eq!(out["channels"]["protected"], 1, "{out}");
    assert_eq!(out["channels"]["attached"], 0, "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // still protected: passed over, shown as work still pending
    let answers = stock_run(&f, json!({ "only": "catchUpChannels" }));
    assert_eq!(
        answers.iter().filter_map(|a| a["caughtUp"]["protected"].as_u64()).sum::<u64>(),
        1,
        "{answers:?}"
    );
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    f.protected.clear();
    let answers = stock_run(&f, json!({ "only": "catchUpChannels" }));
    assert_eq!(
        answers.iter().filter_map(|a| a["caughtUp"]["channels"].as_u64()).sum::<u64>(),
        1,
        "{answers:?}"
    );
    assert!(
        f.ops()
            .iter()
            .any(|o| o["op"] == "attach" && o["id"] == "s1" && o["type"] == "dms:Channel"),
        "{:?}",
        f.ops()
    );
}

/// The failure marks the calls of `upgradeStock` created, made readable as the kernel would
/// (the fake's queries see only what the test gives them).
fn sync_marks(f: &mut Fake) {
    for o in f.ops() {
        if o["op"] == "create" && o["types"]["dms:UpgradeFailure"].is_object() {
            let id = o["ref"].as_str().unwrap().to_string();
            if !f.views.contains_key(&id) {
                let mark = json!({ "id": id, "types": [{ "type": "dms:UpgradeFailure" }],
                    "parts": [{ "type": "dms:UpgradeFailure", "attributes": o["types"]["dms:UpgradeFailure"].clone() }],
                    "rooms": ["room-work"], "references": {}, "created_by": super::fake::CARRIER_ACCOUNT });
                add(f, mark);
            }
        }
    }
}

/// Runs `upgradeStock` with `params` to its end, taking failed calls as the kernel answers them
/// (nothing of the call kept) and going on with their `next`; the ids of the objects that failed.
fn stock_run_failing(f: &mut Fake, params: Value) -> Vec<String> {
    stock_run_failing_in(f, params, "catchUpReaders")
}

/// [`stock_run_failing`] with the failures expected in `step`.
fn stock_run_failing_in(f: &mut Fake, params: Value, step: &str) -> Vec<String> {
    let clerk = stock_clerk();
    let mut p = params;
    let mut failed = vec![];
    for _ in 0..60 {
        let before = f.orders.borrow().len();
        match crate::upgrade_stock_with(&clerk, &*f, Some(&*f), &p, None) {
            Ok(a) => {
                sync_marks(f);
                match a.get("next") {
                    Some(n) => p = json!({ "next": n }),
                    None => return failed,
                }
            }
            Err(e) => {
                let v = error_of(&e);
                assert_eq!(v["error_id"], "dms.upgrade_object_failed", "{e}");
                assert_eq!(v["params"]["step"], step, "{e}");
                failed.push(v["params"]["id"].as_str().unwrap().to_string());
                f.orders.borrow_mut().truncate(before);
                p = json!({ "next": v["params"]["next"] });
            }
        }
    }
    panic!("no end");
}

/// A write of the step `catchUpReaders` that the kernel refuses fails the call as in every step:
/// the answer `dms.upgrade_object_failed` carries a `next` that marks the assignment, and the run
/// goes on after it; after three failures the mark is final, and a fresh run passes the
/// assignment over instead of failing on it again. The mark of the update itself is no failure:
/// `acceptFailure` refuses it with its own hint.
#[test]
fn a_refused_catch_up_is_marked_and_the_run_goes_on() {
    let mut f = passed_over(super::fake::CARRIER_ACCOUNT, "room.protected");
    f.fail_at = Some(("asg-2".into(), crate::error("rights.denied", "denied", json!({ "id": "asg-2" }))));
    let failed = stock_run_failing(&mut f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert_eq!(failed, vec!["asg-2"; 3], "three tries, then the mark is final");
    let final_mark = f.ops().into_iter().any(|o| o["types"]["dms:UpgradeFailure"]["tries"] == 3);
    assert!(final_mark, "{:?}", f.ops());
    // a fresh run passes the final mark over
    let failed = stock_run_failing(&mut f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert!(failed.is_empty(), "{failed:?}");
    let clerk = stock_clerk();
    let f = passed_over(super::fake::CARRIER_ACCOUNT, "room.protected");
    let e = crate::accept_failure(&clerk, &f, &json!({ "id": "m-3" }), "2027-01-01T00:00:00Z").unwrap_err();
    let v = error_of(&e);
    assert_eq!(v["error_id"], "dms.not_final", "{e}");
    assert!(v["params"]["hint"].as_str().unwrap().contains("lift the protection"), "{e}");
}

/// A marked source reader whose conversion fails once: the failure gets a mark of its own (step
/// `catchUpReaders`), the update's mark stays as it is, and the next call converts the assignment
/// and deletes both marks.
#[test]
fn a_marked_source_reader_that_failed_once_is_converted_and_both_marks_go() {
    let mut f = passed_over(super::fake::CARRIER_ACCOUNT, "room.protected");
    f.fail_at = Some(("asg-3".into(), crate::error("rights.denied", "denied", json!({ "id": "asg-3" }))));
    let clerk = stock_clerk();
    let mut p = json!({ "only": ["catchUpChannels", "catchUpReaders"] });
    let mut failures = 0;
    for _ in 0..40 {
        let before = f.orders.borrow().len();
        match crate::upgrade_stock_with(&clerk, &f, Some(&f), &p, None) {
            Ok(a) => {
                sync_marks(&mut f);
                match a.get("next") {
                    Some(n) => p = json!({ "next": n }),
                    None => break,
                }
            }
            Err(e) => {
                let v = error_of(&e);
                assert_eq!(v["params"]["id"], "asg-3", "{e}");
                failures += 1;
                f.fail_at = None;
                f.orders.borrow_mut().truncate(before);
                p = json!({ "next": v["params"]["next"] });
            }
        }
    }
    assert_eq!(failures, 1);
    let ops = f.ops();
    let failure = ops
        .iter()
        .find(|o| o["op"] == "create" && o["types"]["dms:UpgradeFailure"]["step"] == "catchUpReaders")
        .unwrap_or_else(|| panic!("a mark of its own: {ops:?}"));
    assert_eq!(failure["types"]["dms:UpgradeFailure"]["objectId"], "asg-3", "{ops:?}");
    let failure_id = failure["ref"].as_str().unwrap();
    assert!(
        !ops.iter().any(|o| o["id"] == "m-3" && o["op"] != "delete"),
        "the update's mark is not written over: {ops:?}"
    );
    assert_eq!(seated(&f, "room-2"), vec!["a-2", "a-3"]);
    assert!(ops.contains(&json!({ "op": "delete", "id": "asg-3" })), "{ops:?}");
    assert!(ops.contains(&json!({ "op": "delete", "id": "m-3" })), "{ops:?}");
    assert!(ops.contains(&json!({ "op": "delete", "id": failure_id })), "{ops:?}");
}

/// A marked assignment that is gone: the end of the step `catchUpReaders` deletes its mark, also
/// when the step has no assignment left to handle; `caughtUp` is answered then (it changed
/// something), and not on a run that changes nothing.
#[test]
fn the_mark_of_a_gone_assignment_goes_at_the_end_of_the_catch_up() {
    let mut f = Fake {
        rooms: json!({ "dms": "room-dms", "dms-work": "room-work" }),
        live: true,
        typed_queries: true,
        ..Fake::default()
    };
    add(
        &mut f,
        deferred_mark("m-9", "asg-9", super::fake::CARRIER_ACCOUNT, "room.protected"),
    );
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "m-9" })), "{:?}", f.ops());
    assert_eq!(
        answers.iter().filter_map(|a| a["caughtUp"]["marks"].as_u64()).sum::<u64>(),
        1,
        "{answers:?}"
    );
}

/// An assignment left for good (at several rooms) is counted, but a run that changes nothing
/// answers no `caughtUp`.
#[test]
fn caught_up_is_answered_only_when_something_changed() {
    let mut a = assignment("asg-7", "dms:channelReader", "a-7", "room-2", Some("module:dms"));
    a["rooms"] = json!(["room-2", "room-dms"]);
    let mut f = tenant(vec![
        channel_room("room-2", "c2", Some("dms:channel")),
        old_channel("c2", "room-2", &[]),
        carrier("a-7", "base:Account"),
        a,
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert!(answers.iter().all(|a| a.get("caughtUp").is_none()), "{answers:?}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// `retryFailed` leaves every mark with the update's step and cause, whoever made it (safe rather
/// than tidy: it converts nothing unless the carrier made it); one with the update's step but
/// another cause is no record of the update and goes as any other mark.
#[test]
fn retry_failed_deletes_a_mark_that_only_looks_like_the_updates() {
    let mut f = Fake {
        rooms: json!({ "dms": "room-dms", "dms-work": "room-work" }),
        live: true,
        typed_queries: true,
        ..Fake::default()
    };
    add(&mut f, deferred_mark("m-1", "asg-1", "acct-stock", "room.protected"));
    add(
        &mut f,
        deferred_mark("m-2", "asg-2", super::fake::CARRIER_ACCOUNT, "room.protected"),
    );
    add(&mut f, deferred_mark("m-3", "asg-3", super::fake::CARRIER_ACCOUNT, "internal"));
    // the carrier's mark is of an assignment still there (the end of the catch-up would delete
    // the mark of one gone)
    add(&mut f, assignment("asg-2", "dms:sourceReader", "a-2", "room-2", None));
    add(&mut f, assignment("asg-1", "dms:sourceReader", "a-1", "room-2", None));
    let clerk = stock_clerk();
    crate::upgrade_stock_with(&clerk, &f, Some(&f), &json!({ "retryFailed": true, "limit": 50 }), None).unwrap();
    let ops = f.ops();
    assert!(!ops.iter().any(|o| o["id"] == "m-1"), "{ops:?}");
    assert!(ops.contains(&json!({ "op": "delete", "id": "m-3" })), "{ops:?}");
    assert!(!ops.iter().any(|o| o["id"] == "m-2"), "{ops:?}");
}

/// A scan source of an earlier version in a protected room (`room-x`) that links the plain room
/// `room-s` as its room, with a source reader at `room-s`: the hook (an update from before
/// 0.7.0-alpha.12) passes the scan source over and lets the source reader wait with a mark, as at
/// a channel's room without its kind: `room-s` becomes a channel's room. The protection is lifted.
fn source_passed_over() -> Fake {
    let source = json!({ "id": "s1", "types": [{ "type": "dms:ScanSource" }],
        "parts": [{ "type": "dms:ScanSource", "attributes": { "name": "Scanner", "location": "/srv/scans" } }],
        "rooms": ["room-x"], "references": { "room": ["room-s"] } });
    // the room lists the channel that links it as its room (the kernel's reverse end, once the
    // scan source is a channel)
    let mut room_s = room("room-s", "room-dms", None);
    room_s["references"]["channel"] = json!(["s1"]);
    let mut f = tenant(vec![
        room_s,
        room("room-x", "room-dms", None),
        source,
        carrier("a-3", "base:Account"),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-s", None),
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-x".into(), "room-x".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.11" }));
    assert_eq!(out["channels"]["protected"], 1, "{out}");
    assert_eq!(out["readers"]["waitingForKind"], 1, "{out}");
    assert!(reader_creates(&f).is_empty(), "no reader of the whole room: {:?}", f.ops());
    let marks: Vec<Value> = f
        .ops()
        .into_iter()
        .filter(|o| o["types"]["dms:UpgradeFailure"].is_object())
        .collect();
    assert_eq!(marks.len(), 1, "{:?}", f.ops());
    assert_eq!(marks[0]["types"]["dms:UpgradeFailure"]["objectId"], "asg-3");
    add(
        &mut f,
        deferred_mark("m-3", "asg-3", super::fake::CARRIER_ACCOUNT, "room.protected"),
    );
    f.protected.clear();
    f.orders.borrow_mut().clear();
    f
}

/// `catchUpReaders` needs `catchUpChannels` in the same run: without it, the source reader at the
/// scan source's room would become a reader of the whole room.
#[test]
fn catch_up_readers_needs_catch_up_channels() {
    let f = source_passed_over();
    let clerk = stock_clerk();
    for p in [json!({ "only": ["catchUpReaders"] }), json!({ "skip": ["catchUpChannels"] })] {
        let e = crate::upgrade_stock_with(&clerk, &f, Some(&f), &p, None).unwrap_err();
        let v = error_of(&e);
        assert_eq!(v["error_id"], "dms.bad_params", "{p}: {e}");
        assert!(e.contains("catchUpChannels"), "{p}: {e}");
    }
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// Lifted: `catchUpChannels` makes the scan source a channel, and `catchUpReaders` does not make
/// the source reader a reader of the room, which is a channel's room now; the mark stays for the
/// next update.
#[test]
fn a_source_reader_at_a_scan_sources_room_never_becomes_a_reader_of_it() {
    let f = source_passed_over();
    let answers = stock_run(&f, json!({ "only": "catchUpChannels" }));
    assert_eq!(
        answers.iter().filter_map(|a| a["caughtUp"]["channels"].as_u64()).sum::<u64>(),
        1,
        "{answers:?}"
    );
    // the link `channelRoom` the order made (the test host applies no links)
    {
        let mut state = f.state.borrow_mut();
        let s1 = state.get_mut("s1").expect("s1 changed by the order");
        s1["references"]["channelRoom"] = json!(["room-s"]);
    }
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert_eq!(caught(&answers, "converted"), 0, "{answers:?}");
    assert!(reader_creates(&f).is_empty(), "{:?}", f.ops());
    assert!(!f.ops().contains(&json!({ "op": "delete", "id": "asg-3" })), "{:?}", f.ops());
    assert!(!f.ops().contains(&json!({ "op": "delete", "id": "m-3" })), "{:?}", f.ops());
}

/// Making the scan source a channel fails (three tries, then final): the source reader at its
/// room waits, it does not become a reader of the room.
#[test]
fn a_source_reader_waits_while_its_scan_source_failed_to_become_a_channel() {
    let mut f = source_passed_over();
    f.fail_at = Some(("s1".into(), crate::error("rights.denied", "denied", json!({ "id": "s1" }))));
    let failed = stock_run_failing_in(&mut f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }), "catchUpChannels");
    assert_eq!(failed, vec!["s1"; 3], "three tries, then the mark is final");
    assert!(reader_creates(&f).is_empty(), "{:?}", f.ops());
    assert!(!f.ops().contains(&json!({ "op": "delete", "id": "asg-3" })), "{:?}", f.ops());
    assert!(!f.ops().contains(&json!({ "op": "delete", "id": "m-3" })), "{:?}", f.ops());
}

/// The `next` of a run at the start of `step` (as a call that ended there hands it on).
fn next_at(step: crate::upgrade::Step) -> Value {
    crate::upgrade::Cursor::start(step).to_state()
}

/// `stepOver` at the step `catchUpChannels` (no named filter: every scan source) passes the next
/// scan source after the position over; from an earlier step, the walk goes on through it.
#[test]
fn step_over_passes_a_scan_source_in_catch_up_channels() {
    let source = |id: &str| {
        json!({ "id": id, "types": [{ "type": "dms:ScanSource" }],
            "parts": [{ "type": "dms:ScanSource", "attributes": { "name": id, "location": "/srv/scans" } }],
            "rooms": ["room-dms"], "references": {} })
    };
    let mut f = tenant(vec![source("s1"), source("s2")]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    let clerk = stock_clerk();
    // at the step itself
    let mut next = next_at(crate::upgrade::Step::CatchUpChannels);
    next["after"] = json!("s1");
    let out = crate::upgrade_stock_with(&clerk, &f, Some(&f), &json!({ "next": next, "stepOver": true }), None).unwrap();
    assert_eq!(out["steppedOver"], "s2", "{out}");
    assert_eq!(out["next"]["step"], "catchUpChannels", "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // from the step before (mdplain, empty): the walk takes the step without a named filter
    let out = crate::upgrade_stock_with(
        &clerk,
        &f,
        Some(&f),
        &json!({ "next": next_at(crate::upgrade::Step::Mdplain), "stepOver": true }),
        None,
    )
    .unwrap();
    assert_eq!(out["steppedOver"], "s1", "{out}");
    assert_eq!(out["next"]["step"], "catchUpChannels", "{out}");
}

/// The walk of `stepOver` goes on past the empty step `catchUpChannels` to the reader assignments
/// of `catchUpReaders` (searched as the carrier `readers`). A caller who cannot read the
/// assignment gets `steppedOver: null`, not its id.
#[test]
fn step_over_walks_on_to_the_reader_assignments() {
    let mut f = tenant(vec![
        room("room-p", "room-dms", None),
        carrier("a-5", "base:Account"),
        assignment("asg-5", "dms:sourceReader", "a-5", "room-p", None),
    ]);
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    let params = json!({ "next": next_at(crate::upgrade::Step::Mdplain), "stepOver": true });
    let out = crate::upgrade_stock_with(&stock_clerk(), &f, Some(&f), &params, None).unwrap();
    assert_eq!(out["steppedOver"], "asg-5", "{out}");
    assert_eq!(out["next"]["step"], "catchUpReaders", "{out}");
    let mut stranger = stock_clerk();
    stranger.reads_all_ids = false;
    let out = crate::upgrade_stock_with(&stranger, &f, Some(&f), &params, None).unwrap();
    assert!(out.get("steppedOver").is_some_and(Value::is_null), "{out}");
    assert_eq!(out["next"]["step"], "catchUpReaders", "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A mark of the update that a live reference points at stays: its delete would take back the
/// whole order (the hook would stay in `module.upgrade_pending`, the run would stop at the same
/// place every call). The assignment is still converted; the mark is counted as left.
#[test]
fn a_referenced_mark_of_the_update_stays_and_the_catch_up_goes_on() {
    let f = passed_over(super::fake::CARRIER_ACCOUNT, "room.protected");
    f.referrers
        .borrow_mut()
        .push(("x-1".into(), "dms:Note".into(), "mark".into(), "m-3".into()));
    let answers = stock_run(&f, json!({ "only": ["catchUpChannels", "catchUpReaders"] }));
    assert_eq!(seated(&f, "room-2"), vec!["a-2", "a-3"]);
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "asg-3" })), "{:?}", f.ops());
    assert!(!f.ops().contains(&json!({ "op": "delete", "id": "m-3" })), "{:?}", f.ops());
    assert!(caught(&answers, "marksReferenced") >= 1, "{answers:?}");
    // the hook leaves it in place as well, and succeeds
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    assert!(out.get("more").is_none(), "{out}");
}

// ---------------------------------------------------------------------------------------------
// 0.8.0-alpha.5: the seats renamed (`readers` to `recipients`, `einvoice` to `einvoiceProcessor`)
// and the assignments of `dms:einvoiceReader` converted

fn holders_at(f: &Fake, room: &str, seat: &str) -> Vec<String> {
    f.seats
        .borrow()
        .get(&(room.to_string(), seat.to_string()))
        .cloned()
        .unwrap_or_default()
}

/// A channel's room with the kind whose seats still carry their former names: the upgrade hook
/// moves each holder to the new seat in one order, seated there before it leaves the former one
/// (one seated at both only leaves). A group on the former seat `einvoice` stays there (the new
/// seat takes accounts only) and reads on through it. A second run writes nothing.
#[test]
fn the_holders_of_the_renamed_seats_move_to_the_new_ones() {
    let f = tenant(vec![
        channel_room("room-1", "c1", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
        carrier("g-1", "base:Group"),
        carrier("a-2", "base:Account"),
        carrier("a-3", "base:Account"),
        carrier("g-4", "base:Group"),
    ]);
    {
        let mut s = f.seats.borrow_mut();
        s.insert(("room-1".into(), "readers".into()), vec!["g-1".into(), "a-2".into()]);
        s.insert(("room-1".into(), "recipients".into()), vec!["a-2".into()]);
        s.insert(("room-1".into(), "einvoice".into()), vec!["a-3".into(), "g-4".into()]);
    }
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    assert_eq!(out["seats"], json!({ "moved": 3, "kept": { "group": 1 }, "protected": 0 }), "{out}");
    assert_eq!(
        f.orders.borrow().clone(),
        vec![json!([
            { "op": "seat", "room": "room-1", "seat": "recipients", "holder": "g-1" },
            { "op": "unseat", "room": "room-1", "seat": "readers", "holder": "g-1" },
            { "op": "unseat", "room": "room-1", "seat": "readers", "holder": "a-2" },
            { "op": "seat", "room": "room-1", "seat": "einvoiceProcessor", "holder": "a-3" },
            { "op": "unseat", "room": "room-1", "seat": "einvoice", "holder": "a-3" },
        ])]
    );
    assert_eq!(holders_at(&f, "room-1", "recipients"), vec!["a-2", "g-1"]);
    assert!(holders_at(&f, "room-1", "readers").is_empty());
    assert_eq!(holders_at(&f, "room-1", "einvoiceProcessor"), vec!["a-3"]);
    assert_eq!(holders_at(&f, "room-1", "einvoice"), vec!["g-4"]);
    f.orders.borrow_mut().clear();
    let again = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    assert_eq!(again["seats"]["moved"], 0, "{again}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// A protected channel's room: the hook moves no seat there and still succeeds (counted as
/// `protected`); once the protection is lifted, `upgradeStock` moves the holders in its step
/// `catchUpSeats`, answered in `caughtUp.seats`; a second run finds nothing to do.
#[test]
fn upgrade_stock_moves_the_seats_the_hook_passed_over() {
    let mut f = tenant(vec![
        channel_room("room-2", "c2", Some("dms:channel")),
        old_channel("c2", "room-2", &[]),
        carrier("a-2", "base:Account"),
        carrier("a-3", "base:Account"),
    ]);
    {
        let mut s = f.seats.borrow_mut();
        s.insert(("room-2".into(), "readers".into()), vec!["a-2".into()]);
        s.insert(("room-2".into(), "einvoice".into()), vec!["a-3".into()]);
    }
    f.rooms = json!({ "dms": "room-dms", "dms-work": "room-work" });
    f.protected = vec![("room-2".into(), "room-dms".into())];
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    assert_eq!(out["seats"], json!({ "moved": 0, "kept": {}, "protected": 1 }), "{out}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    // still protected: the step counts the room as pending
    let answers = stock_run(&f, json!({ "only": "catchUpSeats" }));
    assert_eq!(
        answers
            .iter()
            .filter_map(|a| a["caughtUp"]["seats"]["protected"].as_u64())
            .sum::<u64>(),
        1,
        "{answers:?}"
    );
    assert!(f.ops().is_empty(), "{:?}", f.ops());
    f.protected.clear();
    let answers = stock_run(&f, json!({ "only": "catchUpSeats" }));
    assert_eq!(
        answers.iter().filter_map(|a| a["caughtUp"]["seats"]["moved"].as_u64()).sum::<u64>(),
        2,
        "{answers:?}"
    );
    assert_eq!(holders_at(&f, "room-2", "recipients"), vec!["a-2"]);
    assert_eq!(holders_at(&f, "room-2", "einvoiceProcessor"), vec!["a-3"]);
    assert!(holders_at(&f, "room-2", "readers").is_empty() && holders_at(&f, "room-2", "einvoice").is_empty());
    f.orders.borrow_mut().clear();
    let answers = stock_run(&f, json!({ "only": "catchUpSeats" }));
    assert!(answers.iter().all(|a| a.get("caughtUp").is_none()), "{answers:?}");
    assert!(f.ops().is_empty(), "{:?}", f.ops());
}

/// The assignments of `dms:einvoiceReader` made by a person: at a channel's room with the kind an
/// account takes the seat `einvoiceProcessor` (a group is kept: the seat takes accounts only);
/// outside a channel's room (here the module room) the holder gets `dms:readsEInvoices` at the
/// same room, made before the old assignment ends. One without a room given (`profileRooms`, it
/// acts at `dms-nobody` and reads nothing) and the copy of an invited agent are left.
#[test]
fn the_einvoice_readers_take_the_new_seat_or_the_new_profile() {
    let mut rooted = assignment("asg-r", "dms:einvoiceReader", "a-4", "room-root", None);
    rooted["parts"][0]["attributes"]["profileRooms"] = json!(true);
    let f = tenant(vec![
        room("room-dms", "room-root", None),
        channel_room("room-1", "c1", Some("dms:channel")),
        old_channel("c1", "room-1", &[]),
        carrier("a-1", "base:Account"),
        carrier("a-2", "base:Account"),
        carrier("g-3", "base:Group"),
        carrier("a-4", "base:Account"),
        carrier("a-5", "base:Account"),
        assignment("asg-1", "dms:einvoiceReader", "a-1", "room-1", None),
        assignment("asg-2", "dms:einvoiceReader", "a-2", "room-dms", None),
        assignment("asg-3", "dms:einvoiceReader", "g-3", "room-1", None),
        rooted,
        assignment("asg-5", "dms:einvoiceReader", "a-5", "room-1", Some("invite:agent")),
    ]);
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms", "from": "0.8.0-alpha.4" }));
    let r = &out["readers"];
    assert_eq!(
        (r["seated"].as_u64(), r["ended"].as_u64(), r["converted"].as_u64()),
        (Some(1), Some(1), Some(1)),
        "{out}"
    );
    assert_eq!(r["kept"], json!({ "group": 1 }), "{out}");
    assert_eq!(r["left"], 2, "{out}");
    assert_eq!(holders_at(&f, "room-1", "einvoiceProcessor"), vec!["a-1"]);
    assert!(holders_at(&f, "room-1", "recipients").is_empty());
    let creates = reader_creates(&f);
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert_eq!(creates[0]["room"], "room-dms");
    assert_eq!(creates[0]["types"]["base:Assignment"]["profile"], "dms:readsEInvoices");
    let ops = f.ops();
    for gone in ["asg-1", "asg-2"] {
        assert!(ops.contains(&json!({ "op": "delete", "id": gone })), "{gone}: {ops:?}");
    }
    for kept in ["asg-3", "asg-r", "asg-5"] {
        assert!(!ops.contains(&json!({ "op": "delete", "id": kept })), "{kept}: {ops:?}");
    }
    // the new assignment is made before the old one ends
    let made = ops.iter().position(|o| o["op"] == "create").unwrap();
    let ended = ops.iter().position(|o| o == &json!({ "op": "delete", "id": "asg-2" })).unwrap();
    assert!(made < ended, "{ops:?}");
}

/// The hook's report in the worst case (every id list of the answer full, with ids as long as the
/// kernel's, every reason counted, counts at their largest), built as the hook builds it: counts
/// only, so it stays far below the kernel's limit of 16 KiB.
#[test]
fn the_report_of_the_update_hook_stays_under_the_kernels_limit() {
    let id = |p: &str, i: usize| format!("{p}{i:0>35}");
    let mut former = crate::seats::Former {
        seated: u64::MAX,
        present: u64::MAX,
        ended: u64::MAX,
        left: u64::MAX,
        named: u64::MAX,
        converted: u64::MAX,
        protected: u64::MAX,
        protected_unrecorded: u64::MAX,
        waiting: u64::MAX,
        marks_referenced: u64::MAX,
        ..Default::default()
    };
    for k in [
        "unreadable",
        "noCarrier",
        "inactive",
        "invited",
        "seatGroup",
        "notSeated",
        "moduleAgent",
        "group",
        "unknownKind",
    ] {
        former.kept.insert(k.into(), u64::MAX);
    }
    for i in 0..crate::seats::MAX_KEPT_IDS {
        former.kept_holders.push(id("h", i));
        former.kept_assignments.push(id("a", i));
        former.named_holders.push(id("n", i));
        former.converted_assignments.push(id("c", i));
    }
    let mut seats = crate::seats::SeatMoves {
        moved: u64::MAX,
        protected: u64::MAX,
        ..Default::default()
    };
    for k in [
        "unreadable",
        "noCarrier",
        "inactive",
        "invited",
        "seatGroup",
        "group",
        "unknownKind",
    ] {
        seats.kept.insert(k.into(), u64::MAX);
    }
    let done = crate::channel::Adopted {
        attached: u64::MAX,
        present: u64::MAX,
        frozen: u64::MAX,
        frozen_ids: (0..crate::channel::MAX_FROZEN_IDS).map(|i| id("f", i)).collect(),
        without_room: u64::MAX,
        protected: u64::MAX,
    };
    let kinds = crate::channel::Kinds {
        set: u64::MAX,
        present: u64::MAX,
        skipped: u64::MAX,
        protected: u64::MAX,
    };
    let report = crate::channel::hook_report(&done, &kinds, &seats, &former);
    let text = serde_json::to_string(&report).unwrap();
    assert!(!text.contains("00000000"), "no ids: {text}");
    assert!(text.len() < 2048, "{} bytes", text.len());
    assert!(text.len() < crate::channel::REPORT_MAX_BYTES);
}
