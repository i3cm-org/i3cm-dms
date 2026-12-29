//! `releaseChannel`: the module that adopted a channel gives it up again.

use serde_json::{Value, json};

use super::fake::{CARRIER_ACCOUNT, Fake, atomically};
use crate::readers::{CHANNEL_READER, keep_readers};
use crate::{release_channel, status_of};

/// The carrier account of the module `demo`, which adopted the channel `c-demo`.
const DEMO: &str = "acct-demo";
/// The carrier account of the module `other`.
const OTHER: &str = "acct-other";
const PERSON: &str = "acct-person";
const CH: &str = "c-demo";
const ROOM: &str = "r-demo";

fn room(id: &str, refs: Value) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

fn account(id: &str, key: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
            "parts": [{ "type": "base:Registered", "attributes": { "key": key } }], "references": {} })
}

/// The adopted channel as the carrier of dms reads it: paused, with a reader, a fault with the
/// module's task, refused items and one released document.
fn full_channel() -> Value {
    json!({
        "id": CH,
        "_version": 7,
        "rooms": [ROOM],
        "types": [{ "type": "dms:Channel" }, { "type": "dms:ChannelFault" }, { "type": "dms:RejectedCases" }, { "type": "tasks:Task" }],
        "parts": [
            { "type": "dms:Channel", "attributes": { "name": "Inbox", "kind": "mailbox", "state": "paused" } },
            { "type": "dms:ChannelFault", "attributes": { "code": "login", "since": "2026-12-01T00:00:00Z", "lastAt": "2026-12-02T00:00:00Z", "run": 4 } },
            { "type": "dms:RejectedCases", "attributes": { "cases": [{ "code": "too_large", "ref": "m1" }, { "code": "too_large", "ref": "m2" }], "open": 2 } },
            { "type": "tasks:Task", "attributes": { "role": "dms:intakeResponsible", "status": "open", "subject": "Inbox" } }
        ],
        "references": { "channelRoom": [ROOM], "channelReaders": ["g1"], "channelReleased": ["d-released"] }
    })
}

/// A plain adopted channel in `state`, without fault, refused items, readers or documents.
fn plain_channel(state: &str) -> Value {
    json!({ "id": CH, "rooms": [ROOM], "types": [{ "type": "dms:Channel" }],
            "parts": [{ "type": "dms:Channel", "attributes": { "name": "Inbox", "kind": "mailbox", "state": state } }],
            "references": { "channelRoom": [ROOM] } })
}

/// The carrier of dms with the channel `view`, its room (below a room of the module `demo`), the
/// module room and the accounts.
fn carrier(view: Option<Value>) -> Fake {
    let mut f = Fake::new(json!({ "id": "unused", "types": [] }))
        .with(ROOM, room(ROOM, json!({ "channel": [CH], "parent": ["r-mail"] })))
        .with("r-dms", room("r-dms", json!({})))
        .with("r-made", room("r-made", json!({ "channel": ["c-made"], "parent": ["r-dms"] })))
        .with(DEMO, account(DEMO, "demo:system"))
        .with(OTHER, account(OTHER, "other:system"))
        .with(
            PERSON,
            json!({ "id": PERSON, "types": [{ "type": "base:PersonAccount" }], "references": {} }),
        );
    if let Some(v) = view {
        f.views.insert(CH.into(), v);
    }
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

/// The calling carrier `me`, which reads the object with its own type (`demo:Mailbox`, and
/// `dms:Channel` while it is one) and may write its types there.
fn caller(me: &str, channel: bool) -> Fake {
    let mut types = vec![json!({ "type": "demo:Mailbox" })];
    if channel {
        types.push(json!({ "type": "dms:Channel" }));
    }
    let mut f = Fake::new(json!({ "id": "unused", "types": [] })).with(CH, json!({ "id": CH, "types": types }));
    f.me = me.into();
    f.may = vec!["write".into()];
    f
}

/// The view with the type of the module `demo` as well, for the tests in which both identities
/// read one shared state.
fn with_own_type(mut v: Value) -> Value {
    v["types"].as_array_mut().unwrap().insert(0, json!({ "type": "demo:Mailbox" }));
    v
}

fn err(e: &str) -> Value {
    serde_json::from_str(e).unwrap()
}

fn release(c: &Fake, s: &Fake, p: Value) -> Result<Value, String> {
    atomically(&[c, s], || release_channel(c, s, &p))
}

/// Everything of dms goes in one order of the carrier, bound to the version read: the readers
/// first (their assignments end in the hook while the room is linked), the links to released
/// documents, the fault with the module's task, the refused items, the room link, and `dms:Channel`.
/// Nothing is deleted: the object and its room stay. The caller writes nothing.
#[test]
fn a_paused_channel_is_released() {
    let s = carrier(Some(full_channel()));
    let c = caller(DEMO, true);
    let out = release(&c, &s, json!({ "id": CH })).unwrap();
    assert_eq!(
        out,
        json!({ "id": CH, "released": true, "rejectedCases": 2, "readers": 1, "releasedDocuments": 1, "task": "detached" })
    );
    assert!(c.ops().is_empty());
    let orders = s.orders.borrow().clone();
    assert_eq!(orders.len(), 2, "{orders:?}");
    assert_eq!(orders[0], json!([{ "op": "hold", "id": CH }]));
    assert_eq!(orders[1]["expectVersions"], json!({ CH: 7 }));
    let mut want = vec![
        json!({ "op": "unlink", "id": CH, "end": "channelReaders", "target": "g1" }),
        json!({ "op": "unlink", "id": CH, "end": "channelReleased", "target": "d-released" }),
        json!({ "op": "detach", "id": CH, "type": "dms:ChannelFault" }),
    ];
    want.extend(crate::task::detach_ops(CH));
    want.extend([
        json!({ "op": "detach", "id": CH, "type": "dms:RejectedCases" }),
        json!({ "op": "unlink", "id": CH, "end": "channelRoom", "target": ROOM }),
        json!({ "op": "detach", "id": CH, "type": "dms:Channel" }),
    ]);
    assert_eq!(orders[1]["ops"], Value::Array(want));
    let ops = s.ops();
    assert!(!ops.iter().any(|o| o["op"] == "delete"), "nothing is deleted: {ops:?}");
    assert!(!ops.iter().any(|o| o["op"] == "attach"), "nothing is attached: {ops:?}");
    assert!(
        !ops.iter().any(|o| o["op"] == "remove" || o["op"] == "move"),
        "the object keeps its rooms"
    );
}

/// With the shared state of one call: afterwards the object carries neither the channel, nor its
/// fault, refused items or task, and still lies in its room; a retired channel is released too.
#[test]
fn afterwards_only_the_object_and_its_room_are_left() {
    let mut v = with_own_type(full_channel());
    v["parts"][0]["attributes"]["state"] = json!("retired");
    let mut s = carrier(Some(v));
    let mut c = caller(DEMO, true);
    s.share_live(&mut c);
    release(&c, &s, json!({ "id": CH })).unwrap();
    let left = s.state.borrow().get(CH).cloned().expect("the object stays");
    for t in ["dms:Channel", "dms:ChannelFault", "dms:RejectedCases", "tasks:Task"] {
        assert!(!crate::view::has_type(&left, t), "{t} is gone: {left}");
    }
    assert!(crate::view::has_type(&left, "demo:Mailbox"), "{left}");
    for end in ["channelRoom", "channelReaders", "channelReleased"] {
        assert!(crate::view::listed(&left, end).is_empty(), "{end}: {left}");
    }
    assert_eq!(crate::view::rooms_of(&left), vec![ROOM.to_string()]);
    assert!(s.state.borrow().get(ROOM).is_some_and(|r| !r.is_null()), "the room stays");
}

/// The readers' assignments end in the hook `keepReaders`, which runs after each unlink and finds
/// the room still linked: the readers' links come before the room's in the order.
#[test]
fn the_readers_assignments_end_while_the_room_is_linked() {
    let s = carrier(Some(full_channel()));
    release(&caller(DEMO, true), &s, json!({ "id": CH })).unwrap();
    let ops = s.ops();
    let at = |end: &str| ops.iter().position(|o| o["op"] == "unlink" && o["end"] == end).unwrap();
    assert!(at("channelReaders") < at("channelRoom"));
    // the hook as it runs after that unlink: the channel still links its room, no longer the reader
    let mut after_unlink = full_channel();
    after_unlink["references"]["channelReaders"] = json!([]);
    let mut grantor = Fake::new(json!({ "id": "unused", "types": [] }))
        .with(CH, after_unlink)
        .with("g1", json!({ "id": "g1", "types": [{ "type": "base:Group" }], "references": { "assignments": ["a1"] } }))
        .with(
            "a1",
            json!({ "id": "a1", "types": [{ "type": "base:Assignment" }], "rooms": [ROOM],
                    "parts": [{ "type": "base:Assignment", "attributes": { "profile": CHANNEL_READER, "origin": "module:dms" } }], "references": {} }),
        );
    grantor.rooms = json!({ "dms": "r-dms" });
    let hook = json!({ "phase": "after", "on": "unlink", "type": "dms:Channel", "id": CH, "end": "channelReaders", "other": "g1", "reference": "dms:Channel.channelReaders" });
    let out = keep_readers(&grantor, &grantor, &hook).unwrap();
    assert_eq!(out["revoked"], 1, "{out}");
    assert_eq!(grantor.ops(), vec![json!({ "op": "delete", "id": "a1" })]);
}

/// `dryRun` writes nothing (no hold either) and counts what a call would do; what would refuse it
/// is named, not answered as an error.
#[test]
fn a_dry_run_counts_and_writes_nothing() {
    let s = carrier(Some(full_channel()));
    let c = caller(DEMO, true);
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(
        out,
        json!({ "id": CH, "dryRun": true, "released": false, "state": "paused", "fault": true, "rejectedCases": 2,
                "readers": 1, "releasedDocuments": 1, "documents": 0, "blockedBy": [] })
    );
    assert!(s.ops().is_empty() && c.ops().is_empty());

    let mut v = plain_channel("active");
    v["references"]["arrivals"] = json!(["d1", "d2"]);
    let s = carrier(Some(v));
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(out["blockedBy"], json!(["dms.channel_active", "dms.source_in_use"]), "{out}");
    assert_eq!(out["documents"], 2);
    assert_eq!(out["fault"], false);
    assert!(s.ops().is_empty());

    let e = release(&c, &s, json!({ "id": CH, "dryRun": "yes" })).unwrap_err();
    assert_eq!(err(&e)["params"]["param"], "dryRun", "{e}");
}

/// A channel that still takes deliveries (`active`, or `failing` of an earlier version) is refused
/// with 409, before anything is written.
#[test]
fn an_active_channel_is_refused() {
    for state in ["active", "failing"] {
        let s = carrier(Some(plain_channel(state)));
        let c = caller(DEMO, true);
        let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
        assert_eq!(err(&e)["error_id"], "dms.channel_active", "{state}: {e}");
        assert_eq!(err(&e)["params"]["state"], state);
        assert_eq!(err(&e)["status"], 409);
        assert!(s.ops().is_empty() && c.ops().is_empty(), "{state}");
    }
    assert_eq!(status_of("dms.channel_active"), 409);
}

/// Documents linked to the channel lie in its room by the filing rule, which stops with the
/// channel: refused with 409 and their count, whichever identity reads them, whatever else holds.
#[test]
fn documents_in_the_channel_are_refused() {
    let mut v = plain_channel("paused");
    v["references"]["arrivals"] = json!(["d1"]);
    let s = carrier(Some(v));
    let c = caller(DEMO, true);
    let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.source_in_use", "{e}");
    assert_eq!(err(&e)["params"]["documents"], 1);
    assert!(err(&e)["hint"].as_str().unwrap().contains("releaseFromChannel"), "{e}");
    assert_eq!(status_of("dms.source_in_use"), 409);
    assert!(s.ops().is_empty() && c.ops().is_empty());

    // a document only the caller reads (one of its own module's types) counts too
    let s = carrier(Some(plain_channel("paused")));
    let mut c = caller(DEMO, true);
    c.views.get_mut(CH).unwrap()["references"] = json!({ "arrivals": ["d-own"] });
    let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["params"]["documents"], 1, "{e}");

    // released documents lie in rooms of their own: they do not refuse, their links end
    let mut v = plain_channel("retired");
    v["references"]["channelReleased"] = json!(["d1", "d2"]);
    let s = carrier(Some(v));
    let out = release(&caller(DEMO, true), &s, json!({ "id": CH })).unwrap();
    assert_eq!(out["releasedDocuments"], 2, "{out}");
    let unlinked: Vec<Value> = s.ops().into_iter().filter(|o| o["end"] == "channelReleased").collect();
    assert_eq!(unlinked.len(), 2);
}

/// Only the carrier of the module that adopted the channel and writes its types there: a person,
/// the carrier of dms, a carrier of another module, a carrier without the right to write, and any
/// caller at a channel dms made get `rights.denied` before anything is written.
#[test]
fn only_the_adopting_module_releases() {
    for me in [PERSON, CARRIER_ACCOUNT, OTHER, "acct-unknown"] {
        let s = carrier(Some(plain_channel("paused")));
        let c = caller(me, true);
        let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
        assert_eq!(err(&e)["error_id"], "rights.denied", "{me}: {e}");
        assert!(s.ops().is_empty() && c.ops().is_empty(), "{me}");
    }
    // the carrier of dms read as a module carrier is still no other module
    let mut s = carrier(Some(plain_channel("paused")));
    s.views.insert(CARRIER_ACCOUNT.into(), account(CARRIER_ACCOUNT, "dms:system"));
    let e = release(&caller(CARRIER_ACCOUNT, true), &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    // the adopting carrier without the right to write its own type there
    let s = carrier(Some(plain_channel("paused")));
    let mut c = caller(DEMO, true);
    c.may.clear();
    let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    // an object the caller cannot read answers the same
    let c = caller(DEMO, true);
    let e = release(&c, &s, json!({ "id": "nothing" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    // a channel dms made, with the caller's type attached to it, is not the caller's
    let mut made = plain_channel("paused");
    made["id"] = json!("c-made");
    made["references"]["channelRoom"] = json!(["r-made"]);
    let s = carrier(None).with("c-made", made);
    let mut c = caller(DEMO, true);
    c.views.insert(
        "c-made".into(),
        json!({ "id": "c-made", "types": [{ "type": "demo:Mailbox" }, { "type": "dms:Channel" }] }),
    );
    let e = release(&c, &s, json!({ "id": "c-made" })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
    assert!(s.ops().is_empty() && c.ops().is_empty());
}

/// A frozen channel takes no detach: refused (the kernel's `object.frozen`), named in a dry run.
#[test]
fn a_frozen_channel_is_refused() {
    let mut v = plain_channel("paused");
    v["frozen"] = json!(true);
    let s = carrier(Some(v));
    let c = caller(DEMO, true);
    let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "object.frozen", "{e}");
    assert!(s.ops().is_empty());
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(out["blockedBy"], json!(["object.frozen"]), "{out}");
}

/// A second call finds no channel on the object (the carrier of dms no longer sees it, the caller
/// sees only its own type): `released: false`, nothing written, also as a dry run.
#[test]
fn a_second_call_answers_released_false() {
    let mut s = carrier(Some(with_own_type(plain_channel("paused"))));
    let mut c = caller(DEMO, true);
    s.share_live(&mut c);
    assert_eq!(release(&c, &s, json!({ "id": CH })).unwrap()["released"], true);
    let again = release(&c, &s, json!({ "id": CH })).unwrap();
    assert_eq!(again["released"], false, "{again}");

    let s = carrier(None);
    let c = caller(DEMO, false);
    let out = release(&c, &s, json!({ "id": CH })).unwrap();
    assert_eq!(
        out,
        json!({ "id": CH, "released": false, "rejectedCases": 0, "readers": 0, "releasedDocuments": 0 })
    );
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(out["released"], false);
    assert_eq!(out["blockedBy"], json!([]));
    assert!(s.ops().is_empty() && c.ops().is_empty());
    // the same checks of the caller come first: another module's carrier is still refused
    let e = release(&caller(OTHER, false), &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "rights.denied", "{e}");
}

/// The operation is declared like the other operations between modules, and dispatched.
#[test]
fn release_channel_is_declared() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "releaseChannel", impersonates: ["system"] },"#));
    assert!(include_str!("../../../component/src/lib.rs").contains("\"releaseChannel\" =>"));
    for lang in [
        include_str!("../../../../i3cm/i18n/en.ftl"),
        include_str!("../../../../i3cm/i18n/de.ftl"),
    ] {
        assert!(lang.contains("dms-error-channel_active = "));
        assert!(lang.contains("dms-error-source_in_use = "));
    }
}

/// More links than one call ends: readers first, then the released documents, at most
/// `RELEASE_PAGE` per call; the calls before the last write only unlinks and answer `more` with
/// `next`; the last detaches. A dry run counts all of them.
#[test]
fn many_links_go_in_pages() {
    let readers: Vec<String> = (0..150).map(|i| format!("g{i}")).collect();
    let docs: Vec<String> = (0..60).map(|i| format!("d{i}")).collect();
    let mut v = full_channel();
    v["references"]["channelReaders"] = json!(readers);
    v["references"]["channelReleased"] = json!(docs);
    let mut s = carrier(Some(v));
    let c = caller(DEMO, true);
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(
        (out["readers"].as_u64(), out["releasedDocuments"].as_u64()),
        (Some(150), Some(60)),
        "{out}"
    );
    assert!(s.ops().is_empty());

    let mut pages = vec![];
    for _ in 0..5 {
        let mark = s.orders.borrow().len();
        let out = release(&c, &s, json!({ "id": CH })).unwrap();
        let ops: Vec<Value> = s.orders.borrow()[mark..]
            .iter()
            .flat_map(|o| o.get("ops").unwrap_or(o).as_array().cloned().unwrap_or_default())
            .collect();
        assert_eq!(ops[0], json!({ "op": "hold", "id": CH }));
        pages.push((out.clone(), ops.clone()));
        if out["released"] == true {
            break;
        }
        assert_eq!(out["more"], true, "{out}");
        assert_eq!(out["next"], json!({ "id": CH }));
        assert!(
            ops[1..].iter().all(|o| o["op"] == "unlink"),
            "only unlinks before the last call: {ops:?}"
        );
        assert_eq!(ops.len() - 1, crate::release::RELEASE_PAGE);
        // what the kernel would show at the next call: the links ended are gone
        let view = s.views.get_mut(CH).unwrap();
        for o in &ops[1..] {
            let end = o["end"].as_str().unwrap();
            view["references"][end].as_array_mut().unwrap().retain(|x| *x != o["target"]);
        }
    }
    assert_eq!(pages.len(), 3);
    let count = |i: usize, k: &str| pages[i].0[k].as_u64().unwrap();
    assert_eq!((count(0, "readers"), count(0, "releasedDocuments")), (100, 0));
    assert_eq!((count(1, "readers"), count(1, "releasedDocuments")), (50, 50));
    assert_eq!((count(2, "readers"), count(2, "releasedDocuments")), (0, 10));
    let last = &pages[2].1;
    assert_eq!(last.last().unwrap(), &json!({ "op": "detach", "id": CH, "type": "dms:Channel" }));
    assert!(last.iter().any(|o| o["type"] == "dms:ChannelFault"));
}

/// A task of the module that the rules of `tasks` would not let go (a parent, subtasks, a
/// recurrence) refuses the call as in `deleteChannel`; a dry run names it. A task part of another
/// role stays on the object and refuses nothing; one the carrier may not take off is `denied`.
#[test]
fn a_blocked_task_refuses_the_call() {
    let mut v = full_channel();
    v["references"]["subtasks"] = json!(["t2"]);
    let s = carrier(Some(v));
    let c = caller(DEMO, true);
    let e = release(&c, &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.foreign_task", "{e}");
    assert!(s.ops().is_empty());
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(out["blockedBy"], json!(["dms.foreign_task"]), "{out}");

    let mut v = full_channel();
    v["parts"][3]["attributes"]["role"] = json!("demo:owner");
    let s = carrier(Some(v));
    let out = release(&c, &s, json!({ "id": CH })).unwrap();
    assert!(out.get("task").is_none(), "{out}");
    assert!(!s.ops().iter().any(|o| o["type"] == "tasks:Task"));

    let mut s = carrier(Some(full_channel()));
    s.tasks_denied = true;
    let out = release(&c, &s, json!({ "id": CH })).unwrap();
    assert_eq!(out["task"], "denied", "{out}");
    assert!(!s.ops().iter().any(|o| o["type"] == "tasks:Task"));
}

/// A scan source of an earlier version is a channel of dms: refused with a parameter error.
#[test]
fn a_scan_source_is_refused() {
    let mut v = plain_channel("paused");
    v["types"].as_array_mut().unwrap().push(json!({ "type": "dms:ScanSource" }));
    let s = carrier(Some(v));
    let e = release(&caller(DEMO, true), &s, json!({ "id": CH })).unwrap_err();
    assert_eq!(err(&e)["error_id"], "dms.bad_params", "{e}");
    assert_eq!(err(&e)["params"]["param"], "id");
    assert!(err(&e)["hint"].as_str().unwrap().contains("deleteChannel"), "{e}");
    assert!(s.ops().is_empty());
}

/// A reader linked twice (an earlier version let a second link through) is unlinked once (the
/// unlink by target ends every link to it) and counted once, also in a dry run.
#[test]
fn a_reader_listed_twice_is_released_once() {
    let mut v = full_channel();
    v["references"]["channelReaders"] = json!(["g1", "g1"]);
    let s = carrier(Some(v.clone()));
    let c = caller(DEMO, true);
    let out = release(&c, &s, json!({ "id": CH, "dryRun": true })).unwrap();
    assert_eq!(out["readers"], 1, "{out}");
    let s = carrier(Some(v));
    let out = release(&c, &s, json!({ "id": CH })).unwrap();
    assert_eq!(out["readers"], 1, "{out}");
    let unlinks = s
        .ops()
        .iter()
        .filter(|o| o["op"] == "unlink" && o["end"] == "channelReaders")
        .count();
    assert_eq!(unlinks, 1);
}
