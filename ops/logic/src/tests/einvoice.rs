//! The reading of e-invoices: the channel switch `einvoiceDetection`, the work type
//! `dms:EInvoicePending` attached by the content hook, `finishEInvoice` with its log
//! `dms:EInvoiceLog`, and `retry` with `what: "einvoice"`.

use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::{EINVOICE_FAILURE, EINVOICE_LOG, EINVOICE_PENDING, create_channel, finish_einvoice, on_content, retry, status_of};

const NOW: &str = "2026-12-25T10:00:00Z";
const DOC: &str = "dms:Document";
const CH: &str = "ch-1";
const ROOM: &str = "room-ch";

/// A document with content `bbbb` of `media` in the channel's room, linked to the channel when
/// `linked`.
fn doc(media: &str, linked: bool) -> Value {
    let refs = if linked { json!({ "channel": [CH] }) } else { json!({}) };
    json!({
        "id": ID, "rooms": [ROOM], "_version": 2,
        "types": [ { "type": DOC } ],
        "parts": [ { "type": DOC, "attributes": { "title": "Invoice" } } ],
        "texts": [], "content": { "sha256": "bbbb", "mediaType": media, "size": 10 }, "references": refs,
    })
}

/// Puts type `t` with `attrs` on a view.
fn with_type(mut v: Value, t: &str, attrs: Value) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": t }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": t, "attributes": attrs }));
    v
}

/// The channel with its room, the switch as given (`None`: never set).
fn channel(switch: Option<bool>) -> Value {
    let mut a = json!({ "name": "Invoices", "kind": "mailbox", "state": "active" });
    if let Some(s) = switch {
        a["einvoiceDetection"] = json!(s);
    }
    json!({ "id": CH, "types": [ { "type": "dms:Channel" } ], "parts": [ { "type": "dms:Channel", "attributes": a } ],
            "references": { "channelRoom": [ROOM] } })
}

/// The carrier, reading the document, the channel and its room.
fn carrier(view: Value, switch: Option<bool>) -> Fake {
    Fake::new(view).with(CH, channel(switch)).with(
        ROOM,
        json!({ "id": ROOM, "types": [ { "type": "base:Room" } ], "references": { "channel": [CH] } }),
    )
}

fn hook(f: &Fake) -> Value {
    on_content(
        f,
        &json!({ "phase": "after", "on": "content", "type": DOC, "id": ID, "op": "onContent" }),
    )
    .unwrap()
}

fn attach(sha: &str) -> Value {
    json!({ "op": "attach", "id": ID, "type": EINVOICE_PENDING, "values": { "einvoiceSha256": sha } })
}

fn detach(t: &str) -> Value {
    json!({ "op": "detach", "id": ID, "type": t })
}

/// The ops of the hook that touch the work type or the log.
fn einvoice_ops(f: &Fake) -> Vec<Value> {
    f.ops()
        .into_iter()
        .filter(|o| {
            o["type"] == EINVOICE_PENDING
                || o["type"] == EINVOICE_LOG
                || o["types"].get(EINVOICE_PENDING).is_some()
                || o["types"].get(EINVOICE_LOG).is_some()
        })
        .collect()
}

/// Content of a read media type in a channel whose switch is on gets the work for its hash, by
/// the link `channel` and by the channel's room alike; XML of both media types and PDF.
#[test]
fn the_hook_attaches_the_work_in_a_channel_whose_switch_is_on() {
    for media in ["application/xml", "Text/XML; charset=utf-8", "application/pdf"] {
        for linked in [true, false] {
            let f = carrier(doc(media, linked), Some(true));
            let out = hook(&f);
            assert!(
                out["records"].as_array().unwrap().contains(&json!("einvoice")),
                "{media} {linked}: {out}"
            );
            assert_eq!(einvoice_ops(&f), vec![attach("bbbb")], "{media} {linked}");
        }
    }
}

/// With the switch off or never set, of another media type, at a frozen document or a mail:
/// nothing.
#[test]
fn the_hook_leaves_other_documents_alone() {
    for switch in [None, Some(false)] {
        let f = carrier(doc("application/xml", true), switch);
        hook(&f);
        assert!(einvoice_ops(&f).is_empty(), "{switch:?}");
    }
    let f = carrier(doc("image/png", true), Some(true));
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());
    let mut frozen = doc("application/xml", true);
    frozen["frozen"] = json!(true);
    let f = carrier(frozen, Some(true));
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());
    let f = carrier(doc("message/rfc822", true), Some(true));
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());
    // a room whose channel names another room is not that channel's room
    let mut ch = channel(Some(true));
    ch["references"]["channelRoom"] = json!(["room-other"]);
    let f = Fake::new(doc("application/xml", false)).with(CH, ch).with(
        ROOM,
        json!({ "id": ROOM, "types": [ { "type": "base:Room" } ], "references": { "channel": [CH] } }),
    );
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());
    // a document outside any channel
    let f = Fake::new(doc("application/xml", false));
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());
}

/// New content moves the work to its hash; a log of the current content stops it; the same bytes
/// again change nothing, whatever the switch says now.
#[test]
fn the_hook_moves_the_work_and_a_log_of_the_content_stops_it() {
    let pending = with_type(doc("application/pdf", true), EINVOICE_PENDING, json!({ "einvoiceSha256": "aaaa" }));
    let f = carrier(pending, Some(true));
    hook(&f);
    assert_eq!(
        einvoice_ops(&f),
        vec![json!({ "op": "update", "id": ID, "types": { EINVOICE_PENDING: { "einvoiceSha256": "bbbb" } } })]
    );

    let logged = with_type(
        doc("application/pdf", true),
        EINVOICE_LOG,
        json!({ "einvoiceSha256": "bbbb", "einvoiceOutcome": "none" }),
    );
    let f = carrier(logged, Some(true));
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());

    // a log of earlier content does not stop the work for new content
    let earlier = with_type(
        doc("application/pdf", true),
        EINVOICE_LOG,
        json!({ "einvoiceSha256": "aaaa", "einvoiceOutcome": "found" }),
    );
    let f = carrier(earlier, Some(true));
    hook(&f);
    assert_eq!(einvoice_ops(&f), vec![attach("bbbb")]);

    for switch in [Some(true), Some(false)] {
        let same = with_type(doc("application/pdf", true), EINVOICE_PENDING, json!({ "einvoiceSha256": "bbbb" }));
        let f = carrier(same, switch);
        hook(&f);
        assert!(einvoice_ops(&f).is_empty(), "{switch:?}");
        assert!(
            !f.trace.borrow().iter().any(|t| t == &format!("get {CH}")),
            "the channel is not read"
        );
    }
}

/// Turned off, the work of earlier content goes with new content; the work of the current content
/// stays (turning the switch off detaches nothing); a standing failure of the kernel keeps it.
#[test]
fn with_the_switch_off_new_content_loses_the_work() {
    let pending = with_type(doc("application/pdf", true), EINVOICE_PENDING, json!({ "einvoiceSha256": "aaaa" }));
    let f = carrier(pending.clone(), Some(false));
    hook(&f);
    assert_eq!(einvoice_ops(&f), vec![detach(EINVOICE_PENDING)]);

    // another media type: the work goes as well
    let mut png = pending.clone();
    png["content"]["mediaType"] = json!("image/png");
    let f = carrier(png, Some(true));
    hook(&f);
    assert_eq!(einvoice_ops(&f), vec![detach(EINVOICE_PENDING)]);

    let failed = with_type(pending, EINVOICE_FAILURE, json!({}));
    let f = carrier(failed, Some(false));
    hook(&f);
    assert!(einvoice_ops(&f).is_empty());
}

/// The drone: reads the document and writes the work type there.
fn drone(view: &Value) -> Fake {
    let mut f = Fake::new(view.clone());
    f.may_on = vec![(ID.into(), format!("write@{EINVOICE_PENDING}"))];
    f
}

fn pending_doc() -> Value {
    with_type(doc("application/xml", true), EINVOICE_PENDING, json!({ "einvoiceSha256": "bbbb" }))
}

fn finish(caller: &Fake, system: &Fake, p: Value) -> Result<Value, String> {
    finish_einvoice(caller, system, &p, NOW)
}

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"].as_str().unwrap().to_string()
}

/// Each outcome writes the log of the current content and detaches the work, in one order; an
/// earlier log is replaced.
#[test]
fn finish_einvoice_writes_the_log_and_detaches_the_work() {
    for outcome in ["found", "none", "failed"] {
        let view = pending_doc();
        let (caller, system) = (drone(&view), Fake::new(view));
        let notes = json!([{ "code": "einvoice.invalid", "path": "/Invoice", "count": 2 }]);
        let out = finish(
            &caller,
            &system,
            json!({ "id": ID, "outcome": outcome, "contentHash": "sha256:bbbb", "tool": "reader", "toolVersion": "1.2", "notes": notes }),
        )
        .unwrap();
        assert_eq!(out, json!({ "id": ID, "outcome": outcome }));
        assert_eq!(system.orders.borrow().len(), 1);
        assert_eq!(
            system.ops(),
            vec![
                json!({ "op": "attach", "id": ID, "type": EINVOICE_LOG, "values": {
                    "einvoiceSha256": "bbbb", "einvoiceOutcome": outcome, "einvoiceAt": NOW, "einvoiceTool": "reader", "einvoiceToolVersion": "1.2", "einvoiceNotes": notes } }),
                detach(EINVOICE_PENDING),
            ]
        );
    }
    // an earlier log is updated; without a tool, `unknown`
    let view = with_type(
        pending_doc(),
        EINVOICE_LOG,
        json!({ "einvoiceSha256": "aaaa", "einvoiceOutcome": "found" }),
    );
    let (caller, system) = (drone(&view), Fake::new(view));
    finish(
        &caller,
        &system,
        json!({ "id": ID, "outcome": "none", "contentHash": "sha256:bbbb" }),
    )
    .unwrap();
    assert_eq!(
        system.ops(),
        vec![
            json!({ "op": "update", "id": ID, "types": { EINVOICE_LOG: {
                "einvoiceSha256": "bbbb", "einvoiceOutcome": "none", "einvoiceAt": NOW, "einvoiceTool": "unknown", "einvoiceToolVersion": null, "einvoiceNotes": null } } }),
            detach(EINVOICE_PENDING),
        ]
    );
}

/// Repeated after the reading was closed: `dms.einvoice_closed` (409, final); new content since
/// the document was taken: `dms.content_changed`; nothing written.
#[test]
fn finish_einvoice_refuses_a_closed_reading_and_changed_content() {
    let closed = with_type(
        doc("application/xml", true),
        EINVOICE_LOG,
        json!({ "einvoiceSha256": "bbbb", "einvoiceOutcome": "found" }),
    );
    let (caller, system) = (drone(&closed), Fake::new(closed));
    let e = finish(
        &caller,
        &system,
        json!({ "id": ID, "outcome": "found", "contentHash": "sha256:bbbb" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "dms.einvoice_closed");
    assert_eq!(status_of("dms.einvoice_closed"), 409);
    assert!(system.orders.borrow().is_empty());

    let view = pending_doc();
    let (caller, system) = (drone(&view), Fake::new(view));
    let e = finish(
        &caller,
        &system,
        json!({ "id": ID, "outcome": "found", "contentHash": "sha256:aaaa" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "dms.content_changed");
    assert!(system.orders.borrow().is_empty());

    // the work on other content than the current one
    let view = with_type(doc("application/xml", true), EINVOICE_PENDING, json!({ "einvoiceSha256": "aaaa" }));
    let (caller, system) = (drone(&view), Fake::new(view));
    let e = finish(
        &caller,
        &system,
        json!({ "id": ID, "outcome": "found", "contentHash": "sha256:bbbb" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "dms.content_changed");
    assert!(system.orders.borrow().is_empty());
}

/// Read first: an id the caller cannot read is `object.not_found` (done, for a drone); then the
/// right on the work type, the kernel's failure and the parameters.
#[test]
fn finish_einvoice_checks_the_caller_and_the_parameters() {
    let view = pending_doc();
    let p = json!({ "id": ID, "outcome": "found", "contentHash": "sha256:bbbb" });
    let e = finish(&Fake::default(), &Fake::new(view.clone()), p.clone()).unwrap_err();
    assert_eq!(error_id(&e), "object.not_found");
    assert_eq!(status_of("object.not_found"), 404);

    let e = finish(&Fake::new(view.clone()), &Fake::new(view.clone()), p.clone()).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");

    let failed = with_type(view.clone(), EINVOICE_FAILURE, json!({}));
    let e = finish(&drone(&failed), &Fake::new(failed), p.clone()).unwrap_err();
    assert_eq!(error_id(&e), "dms.failure_open");

    for bad in [
        json!({ "id": ID, "outcome": "ok", "contentHash": "sha256:bbbb" }),
        json!({ "id": ID, "outcome": "found" }),
        json!({ "id": ID, "outcome": "found", "contentHash": "sha256:bbbb", "notes": [{ "text": "x" }] }),
    ] {
        let system = Fake::new(view.clone());
        let e = finish(&drone(&view), &system, bad.clone()).unwrap_err();
        assert_eq!(error_id(&e), "dms.bad_params", "{bad}");
        assert!(system.orders.borrow().is_empty());
    }

    // content removed: still the right on the work type first
    let mut gone = view.clone();
    gone.as_object_mut().unwrap().remove("content");
    let system = Fake::new(gone.clone());
    let e = finish(&Fake::new(gone), &system, p.clone()).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    assert!(system.orders.borrow().is_empty());

    // content removed since the work was attached: done, the work goes
    let mut gone = view.clone();
    gone.as_object_mut().unwrap().remove("content");
    let system = Fake::new(gone.clone());
    let out = finish(&drone(&gone), &system, p).unwrap();
    assert_eq!(out, json!({ "id": ID, "done": "no_content" }));
    assert_eq!(system.ops(), vec![detach(EINVOICE_PENDING)]);
}

/// A clerk in a room of the document.
fn clerk() -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = vec![(ROOM.into(), "create@dms:Binder".into())];
    f.room_ids = vec![ROOM.into()];
    f
}

fn run_retry(system: &Fake) -> Result<Value, String> {
    retry(&clerk(), system, &json!({ "id": ID, "what": "einvoice" }))
}

/// `retry` with `what: "einvoice"` attaches the work for the current content and detaches the log,
/// whatever the channel's switch says; it moves work of earlier content.
#[test]
fn retry_einvoice_attaches_the_work_for_the_current_content() {
    let view = with_type(
        doc("application/pdf", true),
        EINVOICE_LOG,
        json!({ "einvoiceSha256": "bbbb", "einvoiceOutcome": "none" }),
    );
    let system = carrier(view, Some(false));
    let out = run_retry(&system).unwrap();
    assert_eq!(out, json!({ "id": ID, "sha256": "bbbb" }));
    assert_eq!(system.ops(), vec![attach("bbbb"), detach(EINVOICE_LOG)]);

    let view = with_type(doc("application/pdf", true), EINVOICE_PENDING, json!({ "einvoiceSha256": "aaaa" }));
    let system = carrier(view, None);
    run_retry(&system).unwrap();
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "update", "id": ID, "types": { EINVOICE_PENDING: { "einvoiceSha256": "bbbb" } } })]
    );

    // the work of the current content stands already: nothing written
    let system = carrier(pending_doc(), Some(true));
    run_retry(&system).unwrap();
    assert!(system.orders.borrow().is_empty());
}

/// `retry` refuses another media type, a frozen document and an open failure.
#[test]
fn retry_einvoice_refuses_what_is_not_read() {
    let system = carrier(doc("image/png", true), Some(true));
    let e = run_retry(&system).unwrap_err();
    assert_eq!(error_id(&e), "dms.not_einvoice_media");
    assert_eq!(status_of("dms.not_einvoice_media"), 422);

    let mut frozen = doc("application/pdf", true);
    frozen["frozen"] = json!(true);
    let e = run_retry(&carrier(frozen, Some(true))).unwrap_err();
    assert_eq!(error_id(&e), "dms.einvoice_frozen");
    assert_eq!(status_of("dms.einvoice_frozen"), 409);

    let failed = with_type(pending_doc(), EINVOICE_FAILURE, json!({}));
    let e = run_retry(&carrier(failed, Some(true))).unwrap_err();
    assert_eq!(error_id(&e), "dms.failure_open");

    let e = retry(&clerk(), &carrier(pending_doc(), None), &json!({ "id": ID, "what": "ocr" })).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_params");
}

/// `createChannel` takes the switch: off unless given as true; anything but a boolean is refused
/// before anything is written.
#[test]
fn create_channel_takes_the_switch() {
    for (given, want) in [(json!(true), Some(true)), (json!(false), None), (Value::Null, None)] {
        let caller = Fake::default().creating(json!({ "dms-source": "ch-9" }));
        let mut rooms = Fake::default().creating(json!({ "dms-source-room": "room-9" }));
        rooms.rooms = json!({ "dms": "room-dms" });
        let p = json!({ "name": "Invoices", "kind": "upload", "einvoiceDetection": given });
        create_channel(&caller, &rooms, &Fake::default(), &p).unwrap();
        let ops = caller.ops();
        assert_eq!(
            ops[0]["types"]["dms:Channel"].get("einvoiceDetection").cloned(),
            want.map(Value::from),
            "{given}"
        );
    }
    let rooms = Fake {
        rooms: json!({ "dms": "room-dms" }),
        ..Default::default()
    };
    let e = create_channel(
        &Fake::default(),
        &rooms,
        &Fake::default(),
        &json!({ "name": "Invoices", "kind": "upload", "einvoiceDetection": "yes" }),
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_params");
    assert!(rooms.orders.borrow().is_empty());
}

const MODULE_ROOM: &str = "room-dms";

/// The carrier, reading the channel (its room directly under the module room, or `room-other`),
/// the room, and the account `acct-mail` as the carrier of the module `mail`.
fn switch_system(made_by_dms: bool, switch: Option<bool>) -> Fake {
    let mut ch = channel(switch);
    if !made_by_dms {
        ch["references"]["channelRoom"] = json!(["room-other"]);
    }
    let mut f = Fake::new(json!({ "id": ID }))
        .with(CH, ch)
        .with(
            ROOM,
            json!({ "id": ROOM, "types": [ { "type": "base:Room" } ], "references": { "parent": [MODULE_ROOM], "channel": [CH] } }),
        )
        .with(
            "room-other",
            json!({ "id": "room-other", "types": [ { "type": "base:Room" } ], "references": { "parent": ["room-mail"] } }),
        )
        .with(
            "acct-mail",
            json!({ "id": "acct-mail", "types": [ { "type": "base:AgentAccount" }, { "type": "base:Registered" } ],
                                    "parts": [ { "type": "base:Registered", "attributes": { "key": "mail:system" } } ] }),
        );
    f.rooms = json!({ "dms": MODULE_ROOM });
    f
}

/// A caller who writes the channel; a channel admin when `admin`.
fn switch_caller(me: &str, admin: bool, view: Value) -> Fake {
    let mut f = Fake::new(json!({ "id": ID })).with(CH, view);
    f.me = me.into();
    f.may_on = vec![(CH.into(), "write@dms:Channel".into()), (CH.into(), "read@dms:Channel".into())];
    if admin {
        f.may_on.push((MODULE_ROOM.into(), "create@dms:Channel".into()));
    }
    f.room_ids = vec![MODULE_ROOM.into(), ROOM.into()];
    f
}

fn set_switch(caller: &Fake, system: &Fake, values: Value) -> Result<Value, String> {
    let p = json!({ "phase": "before", "on": "update", "type": "dms:Channel", "id": CH,
                    "op": { "op": "update", "id": CH, "types": { "dms:Channel": values } } });
    crate::guard_channel(caller, system, &["acct-carrier".to_string()], &p)
}

/// The switch decides that the content of the channel's documents is read into another module's
/// data: only a channel admin turns it at a channel the module made, and the owning module's
/// carrier at an adopted one; a writer of the channel (the intake responsible) is refused, but
/// may write the other attributes and repeat the current value.
#[test]
fn the_switch_is_turned_by_a_channel_admin_only() {
    let system = switch_system(true, None);
    let admin = switch_caller("acct-admin", true, channel(None));
    assert!(set_switch(&admin, &system, json!({ "einvoiceDetection": true })).is_ok());

    let intake = switch_caller("acct-intake", false, channel(None));
    let e = set_switch(&intake, &system, json!({ "einvoiceDetection": true })).unwrap_err();
    assert_eq!(error_id(&e), "dms.channel_managed");
    assert_eq!(serde_json::from_str::<Value>(&e).unwrap()["params"]["what"], "einvoiceDetection");
    assert!(
        set_switch(&intake, &system, json!({ "einvoiceDetection": false })).is_ok(),
        "the current value, off"
    );
    assert!(set_switch(&intake, &system, json!({ "description": "x" })).is_ok());

    // an adopted channel: not a channel admin's, but its module's carrier's
    let system = switch_system(false, Some(false));
    let e = set_switch(&admin, &system, json!({ "einvoiceDetection": true })).unwrap_err();
    assert_eq!(error_id(&e), "dms.channel_managed");
    let mut mailbox = channel(Some(false));
    mailbox["types"].as_array_mut().unwrap().push(json!({ "type": "mail:Mailbox" }));
    let mail = switch_caller("acct-mail", false, mailbox);
    assert!(set_switch(&mail, &system, json!({ "einvoiceDetection": true })).is_ok());
}

fn delete_params() -> Value {
    json!({ "phase": "before", "on": "delete", "type": DOC, "id": ID, "op": { "op": "delete", "id": ID } })
}

fn deleter(arts: &[&str]) -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.me = "acct-person".into();
    f.may_on = arts.iter().map(|a| (ID.to_string(), a.to_string())).collect();
    f
}

fn guard_delete(caller: &Fake, facets: &Fake) -> Result<Value, String> {
    crate::content::guard_delete(
        caller,
        &|id: &str| crate::Host::get(facets, id),
        &|| Ok(vec!["acct-carrier".to_string()]),
        &delete_params(),
    )
}

/// A right on a facet or work type of a document does not delete the document: only
/// `delete@dms:Document`, the module's carriers, and for another module's subtype `delete` on each
/// of its own explicit types.
#[test]
fn deleting_a_document_needs_the_right_on_the_document() {
    let failed = with_type(pending_doc(), EINVOICE_FAILURE, json!({}));
    let facets = Fake::new(failed);
    assert!(guard_delete(&deleter(&["delete@dms:Document"]), &facets).is_ok(), "a clerk");
    let e = guard_delete(
        &deleter(&["delete@dms:EInvoicePendingFailure", "delete@dms:UnpackPendingFailure"]),
        &facets,
    )
    .unwrap_err();
    assert_eq!(error_id(&e), "rights.denied", "the preparation responsible");
    let e = guard_delete(&deleter(&["delete@einvoice:Data"]), &facets).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied", "a right on another module's facet");
    let mut carrier = deleter(&[]);
    carrier.me = "acct-carrier".into();
    assert!(guard_delete(&carrier, &facets).is_ok(), "the module's carrier");

    // another module's subtype: its own rule
    let mail = json!({ "id": ID, "types": [ { "type": "mail:Mail" }, { "type": EINVOICE_PENDING } ],
                       "parts": [ { "type": "mail:Mail", "attributes": {} }, { "type": DOC, "attributes": {} } ] });
    let facets = Fake::new(mail.clone());
    assert!(guard_delete(&deleter(&["delete@mail:Mail"]), &facets).is_ok());
    // a task on it names no owner: no right on it is asked
    let mut tasked = mail;
    tasked["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    tasked["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    assert!(guard_delete(&deleter(&["delete@mail:Mail"]), &Fake::new(tasked)).is_ok());
    let e = guard_delete(&deleter(&["delete@dms:EInvoicePending"]), &facets).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");

    // gone: the kernel answers
    assert!(guard_delete(&deleter(&[]), &Fake::default()).is_ok());
}

/// A mail that carries a third module's facet and failure type is deleted with the right on its
/// own type alone: one of its types outside `dms` and the base is enough; which counts is the
/// kernel's rule, checked after the hook.
#[test]
fn a_subtype_with_a_foreign_facet_is_deleted_with_the_right_on_its_own_type() {
    let mail = json!({ "id": ID, "types": [ { "type": "mail:Mail" }, { "type": "einvoice:Data" },
                                            { "type": "einvoice:CheckFailure" }, { "type": EINVOICE_LOG } ],
                       "parts": [ { "type": "mail:Mail", "attributes": {} }, { "type": DOC, "attributes": {} } ] });
    let facets = Fake::new(mail);
    assert!(guard_delete(&deleter(&["delete@mail:Mail"]), &facets).is_ok());
    // a right on a type of `dms` attached to it alone does not count
    let e = guard_delete(&deleter(&["delete@dms:EInvoiceLog"]), &facets).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    assert_eq!(crate::status_of("rights.denied"), 404);
}

/// `dismiss` with `what: "einvoice"` takes the work off when no failure is open; with one, the
/// failure list; without work, closed.
#[test]
fn dismiss_einvoice_takes_the_work_off() {
    let system = carrier(pending_doc(), Some(true));
    let out = crate::dismiss(&clerk(), &system, &json!({ "id": ID, "what": "einvoice" })).unwrap();
    assert_eq!(out, json!({ "id": ID, "dismissed": true }));
    assert_eq!(system.ops(), vec![detach(EINVOICE_PENDING)]);

    let failed = with_type(pending_doc(), EINVOICE_FAILURE, json!({}));
    let system = carrier(failed, Some(true));
    let e = crate::dismiss(&clerk(), &system, &json!({ "id": ID, "what": "einvoice" })).unwrap_err();
    assert_eq!(error_id(&e), "dms.not_given_up");
    assert!(system.orders.borrow().is_empty());

    let logged = with_type(
        doc("application/pdf", true),
        EINVOICE_LOG,
        json!({ "einvoiceSha256": "bbbb", "einvoiceOutcome": "none" }),
    );
    let e = crate::dismiss(&clerk(), &carrier(logged, Some(true)), &json!({ "id": ID, "what": "einvoice" })).unwrap_err();
    assert_eq!(error_id(&e), "dms.einvoice_closed");
}

/// A write-protected document (`protectedBy`) whose own placement lies only in the protected room:
/// `finishEInvoice` answers `room.protected` naming it, though the document also lies in a free
/// room.
#[test]
fn finish_einvoice_of_a_write_protected_document_answers_room_protected() {
    let mut view = pending_doc();
    view["rooms"] = json!([ROOM, "room-free"]);
    view["protectedBy"] = json!(ROOM);
    let p = json!({ "id": ID, "outcome": "found", "contentHash": "sha256:bbbb" });
    let mut system = Fake::new(view.clone());
    system.protected = vec![(ROOM.into(), ROOM.into())];
    let e = finish(&Fake::new(view), &system, p).unwrap_err();
    assert_eq!(error_id(&e), "room.protected", "{e}");
    assert!(system.orders.borrow().is_empty());
}

/// A document in a protected room: the e-invoice drone's question answers no under the
/// protection, and `finishEInvoice` answers the kernel's `room.protected` instead of
/// `rights.denied`; nothing is written. Without the protection the refusal stays.
#[test]
fn finish_einvoice_in_a_protected_room_answers_room_protected() {
    let view = pending_doc();
    let p = json!({ "id": ID, "outcome": "found", "contentHash": "sha256:bbbb" });
    let mut system = Fake::new(view.clone());
    system.protected = vec![(ROOM.into(), ROOM.into())];
    // the drone does not read the room: the carrier answers
    let mut drone = Fake::new(view.clone());
    drone.protection_unknown = true;
    let e = finish(&drone, &system, p.clone()).unwrap_err();
    assert_eq!(error_id(&e), "room.protected", "{e}");
    assert_eq!(status_of("room.protected"), 403);
    assert!(system.orders.borrow().is_empty());
    system.protected.clear();
    let e = finish(&Fake::new(view), &system, p).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
}
