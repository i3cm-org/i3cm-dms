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

// ---------------------------------------------------------------------------------------------
// The upgrade hook `upgradeChannels`: the readers of earlier versions become holders of the seat

fn tenant(views: Vec<Value>) -> Fake {
    let mut f = Fake {
        live: true,
        typed_queries: true,
        ..Fake::default()
    };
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

fn carrier(id: &str, t: &str) -> Value {
    json!({ "id": id, "types": [{ "type": t }], "references": {} })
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
        .get(&(room.to_string(), "readers".to_string()))
        .cloned()
        .unwrap_or_default()
}

/// After the update from 0.7, every reader of a channel the module made holds the seat `readers`
/// of its room: the readers `channelReaders` linked (read before the room gets its kind, which
/// lets the kernel write the reference from the seat), and the holders of assignments of
/// `dms:channelReader` and `dms:sourceReader` at the room, made by the module or by hand. Each
/// such assignment ends, in an order after the one that seats its holder, so no reader loses
/// access in between. Assignments of another origin, at a room the module did not make, or of a
/// holder the carrier does not read are left and counted. Groups stay groups.
#[test]
fn the_readers_of_earlier_versions_hold_the_seat_after_the_upgrade() {
    let f = tenant(vec![
        room("room-1", "room-dms", None),
        room("room-mail", "room-mailboxes", None),
        old_channel("c1", "room-1", &["g-1", "a-2"]),
        old_channel("c-mail", "room-mail", &[]),
        carrier("g-1", "base:Group"),
        carrier("a-2", "base:Account"),
        carrier("a-3", "base:Account"),
        carrier("a-4", "base:Account"),
        carrier("a-5", "base:Account"),
        assignment("asg-1", "dms:channelReader", "g-1", "room-1", Some("module:dms")),
        assignment("asg-2", "dms:channelReader", "a-2", "room-1", Some("module:dms")),
        assignment("asg-3", "dms:sourceReader", "a-3", "room-1", None),
        assignment("asg-4", "dms:channelReader", "a-4", "room-1", Some("invite:agent")),
        assignment("asg-5", "dms:channelReader", "a-5", "room-mail", Some("module:dms")),
        assignment("asg-6", "dms:channelReader", "a-ghost", "room-1", Some("module:dms")),
    ]);
    let out = upgrade(
        &f,
        json!({ "on": "upgrade", "module": "dms", "from": "0.7.0-alpha.32", "to": "0.8.0-alpha.1" }),
    );
    assert!(out.get("more").is_none(), "{out}");
    assert_eq!(out["kinds"], json!({ "set": 1, "present": 0, "skipped": 1 }), "{out}");
    assert_eq!(
        out["readers"],
        json!({ "seated": 3, "present": 2, "ended": 3, "left": 2, "kept": { "unreadable": 1 },
                "keptHolders": ["a-ghost"], "keptAssignments": ["asg-6"] }),
        "{out}"
    );
    assert_eq!(seated(&f, "room-1"), vec!["g-1", "a-2", "a-3"]);
    assert!(seated(&f, "room-mail").is_empty());
    let orders = f.orders.borrow().clone();
    assert_eq!(
        orders,
        vec![
            json!([{ "op": "update", "id": "room-1", "types": { "base:Room": { "kind": "dms:channel" } } }]),
            json!([
                { "op": "seat", "room": "room-1", "seat": "readers", "holder": "g-1" },
                { "op": "seat", "room": "room-1", "seat": "readers", "holder": "a-2" },
            ]),
            json!([{ "op": "seat", "room": "room-1", "seat": "readers", "holder": "a-3" }]),
            json!([{ "op": "delete", "id": "asg-1" }, { "op": "delete", "id": "asg-2" }, { "op": "delete", "id": "asg-3" }]),
        ]
    );
    // run again: nothing to do, nothing refused
    f.orders.borrow_mut().clear();
    let out = upgrade(&f, json!({ "on": "upgrade", "module": "dms" }));
    assert_eq!(out["kinds"], json!({ "set": 0, "present": 1, "skipped": 1 }), "{out}");
    assert_eq!(out["readers"]["left"], 2, "{out}");
    assert_eq!(out["readers"]["kept"], json!({ "unreadable": 1 }), "{out}");
    assert_eq!(out["readers"]["seated"], 0);
    assert_eq!(out["readers"]["ended"], 0);
    assert!(f.ops().is_empty(), "{:?}", f.ops());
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
    f.seats.borrow_mut().insert(("room-1".into(), "readers".into()), vec!["g-1".into()]);
    let out = upgrade(&f, json!({}));
    assert_eq!(
        out["readers"],
        json!({ "seated": 0, "present": 1, "ended": 1, "left": 0, "kept": {}, "keptHolders": [], "keptAssignments": [] }),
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

/// The former list `readers` of a scan source of an earlier version: its readers are seated with
/// the linked ones, and the list is unlinked in the same order, so a reader unseated later is not
/// seated again by a later run.
#[test]
fn the_former_list_of_a_scan_source_is_seated_and_unlinked() {
    let mut source = old_channel("s1", "room-1", &["a-1"]);
    source["types"] = json!([{ "type": "dms:ScanSource" }, { "type": "dms:Channel" }]);
    source["references"]["readers"] = json!(["a-1", "a-2", "a-2"]);
    let f = tenant(vec![
        room("room-1", "room-dms", None),
        source,
        carrier("a-1", "base:Account"),
        carrier("a-2", "base:Account"),
    ]);
    let out = upgrade(&f, json!({}));
    assert_eq!(out["readers"]["seated"], 2, "{out}");
    assert_eq!(out["readers"]["kept"], json!({}), "{out}");
    assert_eq!(
        f.orders.borrow()[1],
        json!([
            { "op": "seat", "room": "room-1", "seat": "readers", "holder": "a-1" },
            { "op": "seat", "room": "room-1", "seat": "readers", "holder": "a-2" },
            { "op": "unlink", "id": "s1", "end": "readers", "target": "a-1" },
            { "op": "unlink", "id": "s1", "end": "readers", "target": "a-2" },
        ])
    );
    assert_eq!(seated(&f, "room-1"), vec!["a-1", "a-2"]);
}

/// The readers phase works in sections of a page of assignments; each section seats before it
/// ends, and the counts are carried in the state.
#[test]
fn the_readers_phase_goes_on_in_sections() {
    let mut views = vec![room("room-1", "room-dms", Some("dms:channel")), old_channel("c1", "room-1", &[])];
    for i in 0..120 {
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
    let f = tenant(views);
    let first = upgrade(&f, json!({}));
    assert_eq!(first["more"], true, "{first}");
    assert_eq!(first["state"]["phase"], "readers");
    assert_eq!(first["readers"]["ended"], 100);
    let second = upgrade(&f, json!({ "state": first["state"], "section": 1 }));
    assert!(second.get("more").is_none(), "{second}");
    assert_eq!(second["readers"]["seated"], 120);
    assert_eq!(second["readers"]["ended"], 120);
    assert_eq!(second["readers"]["left"], 0);
    assert_eq!(seated(&f, "room-1").len(), 120);
    // in every section the seat order comes before the order that ends the assignments
    let orders = f.orders.borrow();
    for pair in orders.chunks(2) {
        assert_eq!(pair[0][0]["op"], "seat");
        assert_eq!(pair[1][0]["op"], "delete");
    }
}

/// The kernel refuses a seat for a holder that does not fit (`seat.holder_invalid`), and with it
/// the whole section of the upgrade, so the hook checks first. Kept with their former assignment
/// and reported: the account of an agent a person invited (a `sponsor` and no `origin`, or its
/// invitation at `delegation`) and a seat group (named as a reader by a link or holding an
/// assignment), which the kernel refuses; a deactivated account (`deactivated` in its part
/// `base:Account`), which the kernel would seat but the module does not. An agent account a module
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
    // the links name a-invited and g-seat (kept), a-ok (seated); the assignments again a-invited
    // and g-seat, and a-delegated and a-off
    assert_eq!(r["kept"], json!({ "invited": 3, "seatGroup": 2, "inactive": 1 }), "{out}");
    assert_eq!(r["keptHolders"], json!(["a-invited", "g-seat", "a-delegated", "a-off"]), "{out}");
    assert_eq!(r["keptAssignments"], json!(["asg-1", "asg-2", "asg-3", "asg-4"]), "{out}");
    assert_eq!(r["seated"], 2, "{out}");
    assert_eq!(r["ended"], 2, "{out}");
    assert_eq!(seated(&f, "room-1"), vec!["a-ok", "a-module"]);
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
            .any(|q| q["where"] == "profile in ('dms:channelReader', 'dms:sourceReader')"),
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
