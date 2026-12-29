//! One answer for an id the caller cannot read: every operation that takes the id of an object
//! answers an unknown id exactly as an object that exists but that the caller may not read (error
//! id, status, params, hint), with and without the profile of the operation, and writes nothing.

use serde_json::{Value, json};

use super::fake::{Fake, ID, new_call};

const NOW: &str = "2026-12-25T10:00:00Z";
const CH: &str = "c4a00000-0000-4000-8000-000000000001";
const MARK: &str = "m-1";
const DEMO: &str = "acct-demo";
const PERSON: &str = "acct-person";

fn room(id: &str, refs: Value) -> Value {
    json!({ "id": id, "types": [{ "type": "base:Room" }], "references": refs })
}

/// The objects the ids name when they exist: an archive up for unpacking in a channel, its
/// channel, a failure mark of the stock upgrade.
fn objects() -> Vec<(&'static str, Value)> {
    vec![
        (
            ID,
            json!({ "id": ID, "rooms": ["r-c"], "_version": 3,
                "placements": [{ "room": "r-c", "origin": "rule" }],
                "types": [{ "type": "dms:Document" }, { "type": "dms:UnpackPending" }, { "type": "demo:Item" }],
                "parts": [{ "type": "dms:Document", "attributes": { "title": "a.zip" } },
                          { "type": "dms:UnpackPending", "attributes": { "sha256": "abc" } }],
                "texts": [], "content": { "sha256": "abc", "mediaType": "application/zip" },
                "references": { "channel": [CH] } }),
        ),
        (
            CH,
            json!({ "id": CH, "_version": 2, "types": [{ "type": "dms:Channel" }, { "type": "demo:DemoChannel" }],
                "parts": [{ "type": "dms:Channel", "attributes": { "kind": "folder", "name": "In", "state": "active" } }],
                "references": { "channelRoom": ["r-c"] } }),
        ),
        (
            MARK,
            json!({ "id": MARK, "types": [{ "type": "dms:UpgradeFailure" }],
                "parts": [{ "type": "dms:UpgradeFailure", "attributes": { "objectId": ID, "tries": 3 } }] }),
        ),
    ]
}

/// The carrier of dms, with the objects when `present`: rooms, accounts, and the rendering record
/// of the archive.
fn carrier(present: bool) -> Fake {
    let mut f = Fake::default()
        .with("r-dms", room("r-dms", json!({})))
        .with("r-work", room("r-work", json!({})))
        .with("r-nobody", room("r-nobody", json!({})))
        .with("r-a", room("r-a", json!({})))
        .with("r-c", room("r-c", json!({ "channel": [CH] })))
        .with(
            DEMO,
            json!({ "id": DEMO, "types": [{ "type": "base:AgentAccount" }, { "type": "base:Registered" }],
                    "parts": [{ "type": "base:Registered", "attributes": { "key": "demo:system" } }], "references": {} }),
        )
        .with(
            PERSON,
            json!({ "id": PERSON, "types": [{ "type": "base:PersonAccount" }], "references": {} }),
        );
    f.rooms = json!({ "dms": "r-dms", "dms-work": "r-work", "dms-nobody": "r-nobody" });
    if present {
        for (id, v) in objects() {
            f.views.insert(id.into(), v.clone());
            f.query_items.push(v);
        }
        let record = json!({ "id": "rec-1", "_version": 1, "types": [{ "type": "dms:RenderRecord" }],
            "parts": [{ "type": "dms:RenderRecord", "attributes": { "documentId": ID, "mediaType": "application/zip", "hasMd": false, "mdTries": 0, "inputSha256": "abc" } }],
            "references": { "document": [ID] } });
        f.views.insert("rec-1".into(), record.clone());
        f.query_items.push(record);
    }
    f
}

/// The caller as `me` with the rights `may` (every room, every object), under the kernel's read
/// rule: it reads none of the objects, which it holds only when they exist.
fn caller(me: &str, may: &[&str], present: bool) -> Fake {
    let mut f = Fake::default();
    if present {
        for (id, v) in objects() {
            f.views.insert(id.into(), v);
        }
    }
    f.me = me.into();
    f.may = may.iter().map(|s| s.to_string()).collect();
    f.reads = Some(vec![]);
    f.read_first = true;
    f.rooms = json!({ "dms": "r-dms", "dms-work": "r-work", "dms-nobody": "r-nobody" });
    f.room_ids = ["r-dms", "r-work", "r-nobody", "r-a", "r-c"].map(String::from).to_vec();
    f
}

type Call = fn(&Fake, &Fake, &Value) -> Result<Value, String>;

/// An operation: its name, its params, the account and rights of a caller with its profile, and
/// the call.
struct Row {
    op: &'static str,
    params: Value,
    me: &'static str,
    may: &'static [&'static str],
    call: Call,
}

/// The rights of every profile but the ones that deliver into a channel (`create@dms:Document`):
/// that right lets an importer use a channel it does not read, by design.
const ALL: &[&str] = &[
    "create@dms:Channel",
    "write",
    "derive",
    "write@dms:UnpackPending",
    "write@dms:Channel",
    "write@dms:RenderRecord",
    "history@dms:RenderRecord",
    "history@dms:UnpackRecord",
    "history@dms:UnpackPending",
    "write@demo:Item",
    "write@demo:DemoChannel",
];

/// The rights of a clerk: those above with the two a clerk is recognized by in a room.
const CLERK: &[&str] = &[
    "create@dms:Document",
    "read@base:Room",
    "create@dms:Channel",
    "write",
    "derive",
    "write@dms:UnpackPending",
    "write@dms:Channel",
    "write@dms:RenderRecord",
    "history@dms:RenderRecord",
    "history@dms:UnpackRecord",
    "history@dms:UnpackPending",
    "write@demo:Item",
    "write@demo:DemoChannel",
];

fn rows() -> Vec<Row> {
    let row = |op, params, me, may, call| Row { op, params, me, may, call };
    vec![
        row(
            "render",
            json!({ "id": ID, "contentHash": "sha256:abc", "stage": "text", "outcome": "empty", "tool": "t" }),
            "acct-drone",
            ALL,
            |c, s, p| crate::render(c, s, p, NOW),
        ),
        row(
            "addParts",
            json!({ "id": ID, "contentHash": "sha256:abc", "tool": "unzip", "parts": [{ "ticket": "tk_1", "mediaType": "application/pdf", "path": "a.pdf", "size": 1 }] }),
            "acct-drone",
            ALL,
            |c, s, p| crate::add_parts(c, s, p, NOW),
        ),
        row(
            "finishUnpack",
            json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "tool": "unzip" }),
            "acct-drone",
            ALL,
            |c, s, p| crate::finish_unpack(c, s, p, NOW),
        ),
        row(
            "retry render",
            json!({ "id": ID, "what": "render" }),
            "acct-clerk",
            CLERK,
            |c, s, p| crate::retry(c, s, p),
        ),
        row(
            "retry unpack",
            json!({ "id": ID, "what": "unpack" }),
            "acct-clerk",
            CLERK,
            |c, s, p| crate::retry(c, s, p),
        ),
        row(
            "dismiss render",
            json!({ "id": ID, "what": "render" }),
            "acct-clerk",
            CLERK,
            |c, s, p| crate::dismiss(c, s, p),
        ),
        row(
            "dismiss unpack",
            json!({ "id": ID, "what": "unpack" }),
            "acct-clerk",
            CLERK,
            |c, s, p| crate::dismiss(c, s, p),
        ),
        row("file", json!({ "id": ID, "room": "r-a" }), "acct-clerk", CLERK, |c, s, p| {
            crate::file::file(c, s, p)
        }),
        row("alignRooms", json!({ "id": ID }), "acct-clerk", CLERK, |c, s, p| {
            crate::align_rooms(c, s, p)
        }),
        row("releaseFromChannel", json!({ "id": ID, "room": "r-a" }), DEMO, ALL, |c, s, p| {
            crate::release_from_channel(c, s, p)
        }),
        row(
            "returnToChannel",
            json!({ "id": ID, "channel": CH, "from": "r-a" }),
            DEMO,
            ALL,
            |c, s, p| crate::return_to_channel(c, s, p),
        ),
        row("releaseChannel", json!({ "id": CH }), DEMO, ALL, |c, s, p| {
            crate::release_channel(c, s, p)
        }),
        row(
            "adoptChannel",
            json!({ "id": CH, "kind": "folder", "name": "In", "room": "r-c" }),
            DEMO,
            ALL,
            |c, s, p| crate::adopt_channel(c, s, s, p),
        ),
        row("deleteChannel", json!({ "id": CH }), "acct-admin", ALL, |c, s, p| {
            crate::delete_channel(c, s, p)
        }),
        row(
            "setChannelState",
            json!({ "channel": CH, "state": "paused" }),
            "acct-admin",
            ALL,
            |c, s, p| crate::set_channel_state(c, s, p, NOW),
        ),
        row("resolveChannel", json!({ "channel": CH }), "acct-admin", ALL, |c, s, p| {
            crate::resolve_channel(c, s, p, NOW)
        }),
        row(
            "reportChannel",
            json!({ "channel": CH, "ok": true }),
            "acct-admin",
            ALL,
            |c, s, p| crate::report_channel(c, s, p, NOW),
        ),
        row("mayIngest", json!({ "channel": CH }), "acct-admin", ALL, |c, s, p| {
            crate::may_ingest(c, s, p)
        }),
        row(
            "import",
            json!({ "ticket": "tk_1", "mediaType": "application/pdf", "channel": CH }),
            "acct-admin",
            ALL,
            |c, s, p| crate::import(c, s, p, NOW),
        ),
        row("acceptFailure", json!({ "id": MARK }), "acct-clerk", CLERK, |c, s, p| {
            crate::accept_failure(c, s, p, NOW)
        }),
    ]
}

/// The answer as JSON: `{"ok": …}` or the error with its status.
fn answer(out: Result<Value, String>) -> Value {
    match out {
        Ok(v) => json!({ "ok": v }),
        Err(e) => {
            let v: Value = serde_json::from_str(&e).unwrap_or(json!(e));
            let status = v["error_id"].as_str().map(crate::status_of);
            json!({ "err": v, "status": status })
        }
    }
}

fn run(row: &Row, profile: bool, present: bool) -> Value {
    let (me, may) = if profile { (row.me, row.may) } else { (PERSON, &[][..]) };
    let system = carrier(present);
    let c = caller(me, may, present);
    new_call();
    let out = answer((row.call)(&c, &system, &row.params));
    assert!(
        system.ops().is_empty() && c.ops().is_empty(),
        "{} (profile {profile}, present {present}) wrote: {:?} {:?}",
        row.op,
        system.ops(),
        c.ops()
    );
    out
}

/// What a caller with the profile gets for both: the error id, or the success.
fn expected(op: &str) -> &'static str {
    match op {
        "releaseChannel" | "adoptChannel" => "rights.denied",
        "setChannelState" | "resolveChannel" | "reportChannel" | "import" => "dms.bad_channel",
        "acceptFailure" => "dms.bad_params",
        "mayIngest" => "ok",
        _ => "object.not_found",
    }
}

#[test]
fn an_unknown_id_and_an_unreadable_object_get_one_answer() {
    for row in rows() {
        let got = run(&row, true, false);
        let id = got["err"]["error_id"]
            .as_str()
            .unwrap_or(if got.get("ok").is_some() { "ok" } else { "" });
        assert_eq!(id, expected(row.op), "{}: {got}", row.op);
        for profile in [true, false] {
            let unknown = run(&row, profile, false);
            let unreadable = run(&row, profile, true);
            assert_eq!(unknown, unreadable, "{} (profile {profile})", row.op);
            // `object.not_found` carries the id only: no hint that tells an unknown id
            if unknown["err"]["error_id"] == "object.not_found" {
                assert_eq!(unknown["status"], 404, "{}", row.op);
                assert!(unknown["err"].get("hint").is_none(), "{}: {unknown}", row.op);
                assert!(unknown["err"]["params"].get("hint").is_none(), "{}: {unknown}", row.op);
            }
        }
    }
}

/// The drone operations answer an archive or document the caller cannot read with
/// `object.not_found`, before any right or state is looked at, also for an account without the
/// drone's profile.
#[test]
fn the_drone_operations_answer_object_not_found() {
    for row in rows()
        .iter()
        .filter(|r| ["render", "addParts", "finishUnpack", "file", "alignRooms"].contains(&r.op))
    {
        for profile in [true, false] {
            let out = run(row, profile, true);
            assert_eq!(out["err"]["error_id"], "object.not_found", "{}: {out}", row.op);
            assert_eq!(out["err"]["params"], json!({ "id": ID }), "{}: {out}", row.op);
        }
    }
}

/// A caller that reads the document but has not the profile gets `rights.denied` before any state
/// of the archive is told (here: an archive whose content was removed).
#[test]
fn unpacking_asks_the_rights_before_the_state() {
    let mut system = carrier(true);
    let mut v = system.views[ID].clone();
    v.as_object_mut().unwrap().remove("content");
    system.views.insert(ID.into(), v);
    let mut c = caller(PERSON, &[], true);
    c.reads = None;
    new_call();
    let e = crate::finish_unpack(
        &c,
        &system,
        &json!({ "id": ID, "contentHash": "sha256:abc", "outcome": "ok", "tool": "unzip" }),
        NOW,
    )
    .unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(system.ops().is_empty());
}
