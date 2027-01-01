//! Inbound channels (`dms:Channel`): the streams through which documents arrive.
//!
//! * `createChannel {name, kind, parent?, location?, description?, einvoiceDetection?} -> {id, room}`: a channel with its
//!   own room directly under the module room (see [`crate::source`], which makes both).
//! * `setChannelState {channel, state} -> {channel, state, previous}`: `active`, `paused` or
//!   `retired`, written in the caller's identity (the kernel checks `write` on the channel).
//! * `reportChannel {channel, ok | error, imported?, rejected?, ingester?} -> {channel, state,
//!   errorRun}`: an ingester reports the health of its stream; the carrier writes the channel, its
//!   fault and its refused items (see [`crate::fault`]).
//! * `myChannels {kind?} -> {items}`: the channels the caller may deliver into.
//! * `mayIngest {channel} -> {ok}`: whether the caller may deliver into the channel; the one check
//!   that `myChannels`, `reportChannel` and the import operations of other modules share.
//! * `adoptChannel {id, kind, name, room, ingestTypes?, ingestRooms?} -> {id, room, adopted}`: another
//!   module makes one of its objects a channel with the same id; the carrier attaches `dms:Channel`.
//! * `upgradeChannels`, the lifecycle hook: every scan source of a version before 0.6.0 becomes a
//!   channel of kind `scanner` with the same id, in sections (kept for tenants that come from such
//!   a version; no new scan source is made since 0.7.0-alpha.3).
//!
//! **What an ingester must be allowed to do.** A channel names in `ingestTypes` the types and in
//! `ingestRooms` the rooms in which an import into it creates objects (empty: `dms:Document` in the
//! channel's room). The caller may deliver when the kernel answers `create@T` at every such room R
//! for every such type T in the caller's identity. The kernel answers this at rooms the caller
//! cannot read; the channel itself is read as the carrier, so no read right is needed.

use serde_json::{Map, Value, json};

use crate::time::{parse_rfc3339, rfc3339};
use crate::view::{attribute, has_type, is_frozen, listed};
use crate::{
    CHANNEL, CHANNEL_FAULT, DOCUMENT, END_CHANNEL, END_CHANNEL_ROOM, END_ROOM, Host, KIND_CHANNEL, LINK_CHANNEL_ROOM, REJECTED_CASES, ROOM,
    SCAN_SOURCE, bad_param, error, opt_str, required,
};

/// The most characters of a kind.
pub const MAX_KIND: usize = 32;
/// The most characters of an error code in `reportChannel`.
pub const MAX_CODE: usize = 64;
/// The most characters of an error text in `reportChannel`.
pub const MAX_TEXT: usize = 1000;
/// The most characters of the sender's key of a refused item.
pub const MAX_REF: usize = 500;
/// The most characters of an ingester's name.
pub const MAX_INGESTER: usize = 64;
/// The most refused items in one report.
pub const MAX_REJECTED_PER_REPORT: usize = 100;
/// The most refused items kept on a channel; beyond, `open` of `dms:RejectedCases` counts on
/// without keeping the case (so a repeated report of such a case counts again).
pub const MAX_REJECTED_KEPT: usize = 1000;
/// The most entries in `ingestTypes` and in `ingestRooms`.
pub const MAX_INGEST: usize = 10;
/// The most channels `myChannels` lists.
pub const MAX_LISTED: usize = 1000;
/// Channels read per query in `myChannels` and scan sources per section of the upgrade hook.
const PAGE: u32 = 100;
/// Channels and assignments per section of the phases `kinds` and `readers` of `upgradeChannels`:
/// each costs several reads and orders, so a section stays short.
const UPGRADE_PAGE: u32 = 20;
/// The most pages `myChannels` reads.
const MAX_PAGES: usize = 100;
/// Frozen scan sources listed by id in the upgrade hook's answer.
pub const MAX_FROZEN_IDS: usize = 50;

pub const STATE_ACTIVE: &str = "active";
pub const STATE_PAUSED: &str = "paused";
/// The state of a channel with three errors in a row up to 0.6.0-alpha.5; still declared, only read:
/// the step `channelFaults` of `upgradeStock` turns it into `active` with a `dms:ChannelFault`.
pub const STATE_FAILING: &str = "failing";
pub const STATE_RETIRED: &str = "retired";
/// The kind of the channels that scan sources become.
pub const KIND_SCANNER: &str = "scanner";

/// A channel as the module reads it (as the carrier).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub state: String,
    pub room: Option<String>,
    pub ingest_types: Vec<String>,
    pub ingest_rooms: Vec<String>,
}

impl Channel {
    /// The channel in an object view, if the object carries `dms:Channel`.
    pub fn of(view: &Value) -> Option<Channel> {
        if !has_type(view, CHANNEL) {
            return None;
        }
        let s = |n: &str| attribute(view, CHANNEL, n).and_then(Value::as_str).unwrap_or("").to_string();
        let list = |n: &str| -> Vec<String> {
            attribute(view, CHANNEL, n)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default()
        };
        Some(Channel {
            id: view.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
            name: s("name"),
            kind: s("kind"),
            state: Some(s("state")).filter(|x| !x.is_empty()).unwrap_or_else(|| STATE_ACTIVE.into()),
            room: crate::view::sole(view, END_CHANNEL_ROOM),
            ingest_types: list("ingestTypes"),
            ingest_rooms: list("ingestRooms"),
        })
    }

    /// The types an import into the channel creates: `ingestTypes`, else `dms:Document`.
    pub fn types(&self) -> Vec<String> {
        if self.ingest_types.is_empty() {
            vec![DOCUMENT.to_string()]
        } else {
            self.ingest_types.clone()
        }
    }

    /// Whether `dms:import` may store into the channel: it names no types, or `dms:Document` among
    /// them. A channel of another module whose import creates its own types takes its documents
    /// only through that module's import.
    pub fn takes_documents(&self) -> bool {
        self.ingest_types.is_empty() || self.ingest_types.iter().any(|t| t == DOCUMENT)
    }

    /// The rooms an import into the channel creates in: `ingestRooms`, else the channel's room.
    pub fn rooms(&self) -> Vec<String> {
        if self.ingest_rooms.is_empty() {
            self.room.iter().cloned().collect()
        } else {
            self.ingest_rooms.clone()
        }
    }
}

/// The channels whose room `room` is: the objects at the room's end `channel` that carry
/// `dms:Channel` and link `room` at `channelRoom`. Another module's reference whose end at the
/// room happens to be called `channel` as well neither reserves the room nor blocks a channel.
pub fn channels_at(system: &dyn Host, room: &str, room_view: &Value) -> Vec<String> {
    listed(room_view, END_CHANNEL)
        .into_iter()
        .filter(|c| {
            system
                .get(c)
                .is_ok_and(|v| has_type(&v, CHANNEL) && listed(&v, END_CHANNEL_ROOM).iter().any(|r| r == room))
        })
        .collect()
}

/// The channel under `id`, read as the carrier; `None` when there is no object, it is no channel,
/// or the carrier cannot read it.
pub fn read_channel(system: &dyn Host, id: &str) -> Option<(Value, Channel)> {
    let view = system.get(id).ok()?;
    let ch = Channel::of(&view)?;
    Some((view, ch))
}

/// Whether `caller` may deliver into the channel: `create@T` at every room of [`Channel::rooms`]
/// for every type of [`Channel::types`], as the kernel answers it in the caller's identity. A
/// channel without a room may take nothing. A question the kernel answers with an error counts as
/// not allowed.
pub fn may_deliver(caller: &dyn Host, ch: &Channel) -> bool {
    if ch.room.is_none() {
        return false;
    }
    let rooms = ch.rooms();
    !rooms.is_empty()
        && rooms
            .iter()
            .all(|r| ch.types().iter().all(|t| caller.may(r, &format!("create@{t}")).unwrap_or(false)))
}

/// The error for a channel that does not exist, is not visible, or has no room.
pub fn bad_channel(id: &str) -> String {
    error(
        "dms.bad_channel",
        "no inbound channel with its own room under this id",
        json!({ "channel": id, "hint": "give the id of a channel created with dms:createChannel (or of a scan source), or of a channel another module adopted" }),
    )
}

/// The error of `import` into a channel whose import creates other types than documents.
pub fn not_for_documents(id: &str) -> String {
    error(
        "dms.bad_channel",
        "the channel takes no documents of dms:import",
        json!({ "channel": id, "hint": "this channel belongs to another module; store into it through that module's import" }),
    )
}

/// Whether the caller can read the object: callers who cannot read a channel get the answer for
/// an unknown id, so that an id tells nothing about channels they have no right on.
fn readable(caller: &dyn Host, id: &str) -> bool {
    caller.get(id).is_ok()
}

/// The error of an import into a paused or retired channel; `None` for a channel that takes
/// documents (`active`, also with a fault, and `failing` of earlier versions). Other modules' import
/// operations answer the same.
pub fn closed(ch: &Channel) -> Option<String> {
    match ch.state.as_str() {
        STATE_PAUSED => Some(error(
            "dms.channel_paused",
            "the channel is paused",
            json!({ "channel": ch.id, "hint": "an administrator paused the channel; repeat later with the same Idempotency-Key" }),
        )),
        STATE_RETIRED => Some(error(
            "dms.channel_retired",
            "the channel is retired",
            json!({ "channel": ch.id, "hint": "the configured channel is out of use; configure another channel" }),
        )),
        _ => None,
    }
}

/// A kind: 1 to [`MAX_KIND`] lowercase letters, digits and `-`.
pub fn valid_kind(kind: &str) -> bool {
    !kind.is_empty() && kind.len() <= MAX_KIND && kind.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// An error code of a report: 1 to [`MAX_CODE`] lowercase letters, digits, `.`, `_` and `-`.
pub fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= MAX_CODE
        && code
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
}

/// A qualified type name `ns:Name`.
fn valid_type(t: &str) -> bool {
    let Some((ns, name)) = t.split_once(':') else { return false };
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    ok(ns) && ok(name) && name.as_bytes()[0].is_ascii_uppercase()
}

fn kind_param(params: &Value) -> Result<String, String> {
    let kind = required(
        params,
        "kind",
        "give the kind of the channel, e.g. scanner, folder, upload or mailbox",
    )?;
    if !valid_kind(kind) {
        return Err(bad_param(
            "kind",
            "not the form of a kind",
            "give lowercase letters, digits and -, at most 32 characters",
        ));
    }
    Ok(kind.to_string())
}

fn channel_param(params: &Value) -> Result<String, String> {
    Ok(required(params, "channel", "give the id of the channel")?.to_string())
}

/// The id of the channel in an answer, or the error that it is none.
fn known_channel(system: &dyn Host, id: &str) -> Result<(Value, Channel), String> {
    let (view, ch) = read_channel(system, id).ok_or_else(|| bad_channel(id))?;
    if ch.room.is_none() {
        return Err(bad_channel(id));
    }
    Ok((view, ch))
}

/// The ops of one write of the carrier at the channel: with the version read, so that two reports
/// at once do not lose a count (`version.changed`, which the client repeats).
pub fn at_version(view: &Value, ops: Value) -> Value {
    match view.get("_version").filter(|v| v.is_number()) {
        Some(v) => json!({ "ops": ops, "expectVersions": { view["id"].as_str().unwrap_or(""): v } }),
        None => ops,
    }
}

/// `setChannelState {channel, state} -> {channel, state, previous}`.
pub fn set_channel_state(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = channel_param(params)?;
    let state = required(params, "state", "give active, paused or retired")?;
    if ![STATE_ACTIVE, STATE_PAUSED, STATE_RETIRED].contains(&state) {
        return Err(bad_param(
            "state",
            if state == STATE_FAILING {
                "failing is no state any more"
            } else {
                "not a state"
            },
            "give active, paused or retired; a fault of the channel is resolved with resolveChannel",
        ));
    }
    let (view, ch) = read_channel(system, &id).ok_or_else(|| bad_channel(&id))?;
    if !readable(caller, &id) {
        return Err(bad_channel(&id));
    }
    if !caller.may(&id, &format!("write@{CHANNEL}"))? {
        return Err(error(
            "rights.denied",
            "setting the state of a channel needs the right to write it",
            json!({ "channel": id, "hint": "use an account with the profile dms:channelAdmin" }),
        ));
    }
    // the fields of an earlier version first, as the carrier (`failing` becomes `active` with a
    // fault): the caller's write then sets the state from there
    let current = match crate::fault::migrate(system, &id, &view, now, true)? {
        Some(v) => Channel::of(&v).map_or_else(|| ch.state.clone(), |c| c.state),
        None => ch.state.clone(),
    };
    if current != state {
        caller.order(&json!([{ "op": "update", "id": id, "types": { CHANNEL: { "state": state } } }]))?;
    }
    // the fault stays; its task is carried only while the channel is `active`: it goes when the
    // channel is paused or retired and comes back when it is active again. A task left over by a
    // direct write of `state` goes here too. Planned from a fresh read after the caller's write,
    // in an order of the carrier's own
    let task = crate::task::sync(system, crate::task::Kind::Channel, &id)?;
    let mut out = json!({ "channel": id, "state": state, "previous": ch.state });
    crate::task::answer(&mut out, task);
    Ok(out)
}

/// A refused item of a report.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rejected {
    code: String,
    reference: String,
    at: Option<String>,
}

fn rejected_param(params: &Value) -> Result<Vec<Rejected>, String> {
    let Some(v) = params.get("rejected").filter(|v| !v.is_null()) else {
        return Ok(vec![]);
    };
    let bad = |d: &str| bad_param("rejected", d, "give a list of {code, ref, at?}, at most 100 per report");
    let a = v.as_array().ok_or_else(|| bad("expected a list"))?;
    if a.len() > MAX_REJECTED_PER_REPORT {
        return Err(bad("more than 100 cases"));
    }
    let mut out: Vec<Rejected> = vec![];
    for c in a {
        let code = c
            .get("code")
            .and_then(Value::as_str)
            .filter(|s| valid_code(s))
            .ok_or_else(|| bad("a case needs a code of lowercase letters, digits, ., _ and -, at most 64 characters"))?;
        let reference = c
            .get("ref")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty() && s.chars().count() <= MAX_REF)
            .ok_or_else(|| bad("a case needs ref, the item's key at the sender, at most 500 characters"))?;
        let at = match c.get("at") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => match parse_rfc3339(s) {
                // in UTC with seconds, as the module writes every time
                Some((secs, _)) if secs >= 0 => Some(rfc3339(secs as u64)),
                _ => return Err(bad("at is not a time (RFC 3339)")),
            },
            Some(_) => return Err(bad("at is not a time (RFC 3339)")),
        };
        let r = Rejected {
            code: code.to_string(),
            reference: reference.to_string(),
            at,
        };
        if !out.iter().any(|o| o.code == r.code && o.reference == r.reference) {
            out.push(r);
        }
    }
    Ok(out)
}

/// `reportChannel {channel, ok | error: {code, text?}, imported?, rejected?, ingester?} ->
/// {channel, state, errorRun}`.
pub fn report_channel(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = channel_param(params)?;
    let ok = match params.get("ok") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(true)) => true,
        Some(_) => {
            return Err(bad_param(
                "ok",
                "ok is true or absent",
                "give ok: true for a working stream, or error",
            ));
        }
    };
    let err = params.get("error").filter(|v| !v.is_null());
    if ok == err.is_some() {
        return Err(bad_param(
            "ok",
            "give either ok or error",
            "ok: true when the stream works, error: {code, text} when it does not",
        ));
    }
    let error_of = match err {
        None => None,
        Some(e) => {
            let code = e.get("code").and_then(Value::as_str).filter(|s| valid_code(s)).ok_or_else(|| {
                bad_param(
                    "error",
                    "the code is missing or not of its form",
                    "give a code of lowercase letters, digits, ., _ and -, at most 64 characters, with a prefix for the transport (imap.auth)",
                )
            })?;
            let text = match e.get("text") {
                None | Some(Value::Null) => None,
                Some(Value::String(t)) if t.chars().count() <= MAX_TEXT => Some(t.clone()),
                Some(_) => {
                    return Err(bad_param(
                        "error",
                        "the text is not a string of at most 1,000 characters",
                        "shorten the text; never put credentials in it",
                    ));
                }
            };
            Some((code.to_string(), text))
        }
    };
    // `imported` is still checked but no longer kept (since 0.7.0-alpha.1): the channel carries no
    // times; its last delivery is its newest document
    if let Some(v) = params.get("imported").filter(|v| !v.is_null())
        && v.as_u64().is_none()
    {
        return Err(bad_param(
            "imported",
            "not a whole number of 0 or more",
            "give the number of documents stored since the last report",
        ));
    }
    let ingester = opt_str(params, "ingester")?.map(String::from);
    if ingester.as_ref().is_some_and(|i| i.chars().count() > MAX_INGESTER) {
        return Err(bad_param(
            "ingester",
            "longer than 64 characters",
            "give a short name of the ingester",
        ));
    }
    let rejected = rejected_param(params)?;

    let (view, ch) = known_channel(system, &id)?;
    let room = ch.room.clone().unwrap_or_default();
    if !(may_deliver(caller, &ch) || caller.may(&room, &format!("create@{DOCUMENT}")).unwrap_or(false)) {
        if !readable(caller, &id) {
            return Err(bad_channel(&id));
        }
        return Err(error(
            "rights.denied",
            "reporting on a channel needs the right to deliver into it",
            json!({ "channel": id, "hint": "use the importing account: dms:importer at the channel's room, or the importer profile of the module that owns the channel" }),
        ));
    }

    // the fields of an earlier version first: the report counts on from the fault they held
    let view = crate::fault::migrate(system, &id, &view, now, true)?.unwrap_or(view);
    let fault = crate::fault::Fault::of(&view);
    // the report writes no time at the channel (since 0.7.0-alpha.1): a report that the stream works
    // on a channel without a fault writes nothing
    let mut ops: Vec<Value> = vec![];
    // the fault: attached at the first error, counted on and kept current with every further one,
    // taken off by a report that the stream works
    let error_run = match (&error_of, &fault) {
        (Some((code, text)), None) => {
            let f = crate::fault::Fault {
                code: code.clone(),
                text: text.clone(),
                since: now.to_string(),
                last_at: now.to_string(),
                reported_by: ingester.clone(),
                run: 1,
            };
            ops.push(crate::declared::attach(&id, CHANNEL_FAULT, Value::Object(f.values())));
            1
        }
        (Some((code, text)), Some(f)) => {
            let run = f.run.max(0) + 1;
            let mut v = Map::new();
            v.insert("code".into(), json!(code));
            v.insert("text".into(), text.as_ref().map_or(Value::Null, |t| json!(t)));
            v.insert("lastAt".into(), json!(now));
            v.insert("reportedBy".into(), ingester.as_ref().map_or(Value::Null, |i| json!(i)));
            v.insert("run".into(), json!(run));
            ops.push(json!({ "op": "update", "id": id, "types": { CHANNEL_FAULT: v } }));
            run
        }
        (None, Some(_)) => {
            ops.push(crate::fault::detach_fault(&id));
            0
        }
        (None, None) => 0,
    };
    // refused items: merged into `dms:RejectedCases`, which stays until a person clears it
    if !rejected.is_empty() {
        let held = crate::fault::rejected_of(&view);
        let (mut cases, mut open) = held.clone().unwrap_or_default();
        let mut added = false;
        for r in &rejected {
            let known = cases.iter().any(|c| {
                c.get("code").and_then(Value::as_str) == Some(r.code.as_str())
                    && c.get("ref").and_then(Value::as_str) == Some(r.reference.as_str())
            });
            if known {
                continue;
            }
            added = true;
            open += 1;
            if cases.len() < MAX_REJECTED_KEPT {
                let mut c = json!({ "code": r.code, "ref": r.reference });
                if let Some(a) = &r.at {
                    c["at"] = json!(a);
                }
                if let Some(i) = &ingester {
                    c["ingester"] = json!(i);
                }
                cases.push(c);
            }
        }
        // a report repeated after a lost answer adds no case: nothing about refusals changes
        if added {
            ops.push(if held.is_some() {
                json!({ "op": "update", "id": id, "types": { REJECTED_CASES: { "cases": cases, "open": open, "reportedAt": now } } })
            } else {
                crate::fault::attach_rejected(&id, &cases, open, Some(now))
            });
        }
    }
    if !ops.is_empty() {
        system.order(&at_version(&view, Value::Array(ops)))?;
    }
    // the task of the fault, from a fresh read after the report's write: attached from the third
    // error in a row on, its subject kept current, detached with the fault; a task write the
    // carrier may not make is skipped, the report is kept
    let task = crate::task::sync(system, crate::task::Kind::Channel, &id)?;
    let state = Channel::of(&view).map_or(ch.state, |c| c.state);
    let mut out = json!({ "channel": id, "state": state, "errorRun": error_run });
    crate::task::answer(&mut out, task);
    Ok(out)
}

/// `mayIngest {channel} -> {ok}`: unknown ids, objects that are no channel and channels without a
/// room give `ok: false`.
pub fn may_ingest(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = channel_param(params)?;
    let ok = read_channel(system, &id).is_some_and(|(_, ch)| may_deliver(caller, &ch));
    Ok(json!({ "ok": ok }))
}

/// `myChannels {kind?} -> {items: [{channel, kind, name, state}]}`: the channels the caller may
/// deliver into ([`may_deliver`]), at most [`MAX_LISTED`], by name, then id.
pub fn my_channels(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let kind = opt_str(params, "kind")?;
    if kind.is_some_and(|k| !valid_kind(k)) {
        return Err(bad_param(
            "kind",
            "not the form of a kind",
            "give lowercase letters, digits and -, at most 32 characters, or leave it out",
        ));
    }
    let mut found: Vec<(String, String, Value)> = vec![];
    let mut after: Option<String> = None;
    // more channels than the pages read: the list may lack some
    let mut cut = false;
    for page_no in 0..MAX_PAGES {
        let mut q = json!({ "limit": PAGE, "references": true });
        if let Some(k) = kind {
            q["where"] = json!(format!("kind = '{k}'"));
        }
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(CHANNEL, &q)?;
        for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(ch) = Channel::of(v) else { continue };
            if kind.is_some_and(|k| k != ch.kind) || !may_deliver(caller, &ch) {
                continue;
            }
            let item = json!({ "channel": ch.id, "kind": ch.kind, "name": ch.name, "state": ch.state });
            found.push((ch.name, ch.id, item));
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => {
                after = Some(n.to_string());
                cut = page_no + 1 == MAX_PAGES;
            }
            None => break,
        }
    }
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let truncated = found.len() > MAX_LISTED || cut;
    let items: Vec<Value> = found.into_iter().take(MAX_LISTED).map(|(_, _, v)| v).collect();
    let mut out = json!({ "items": items });
    if truncated {
        out["truncated"] = json!(true);
    }
    Ok(out)
}

/// A list of strings for `adoptChannel`: absent is `None`; at most [`MAX_INGEST`], each checked.
fn ingest_list(params: &Value, name: &str, check: impl Fn(&str) -> bool, hint: &str) -> Result<Option<Vec<String>>, String> {
    let Some(v) = params.get(name).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let a = v.as_array().ok_or_else(|| bad_param(name, "expected a list", hint))?;
    if a.len() > MAX_INGEST {
        return Err(bad_param(name, "more than 10 entries", hint));
    }
    let mut out: Vec<String> = vec![];
    for x in a {
        let s = x
            .as_str()
            .map(str::trim)
            .filter(|s| check(s))
            .ok_or_else(|| bad_param(name, "an entry is not valid", hint))?;
        if !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    }
    Ok(Some(out))
}

/// The kernel's account type of agents, module carriers among them.
const AGENT_ACCOUNT: &str = "base:AgentAccount";
/// The facet that names a module carrier (`key` `<module>:<carrier>`).
const REGISTERED: &str = "base:Registered";

/// Whether `account` is a carrier of a module: an agent account with `base:Registered` whose `key`
/// is `<module>:<carrier>`, as the kernel makes carriers. Read as the module's carrier; an account
/// it cannot read counts as none.
pub fn is_module_carrier(system: &dyn Host, account: &str) -> bool {
    system.get(account).is_ok_and(|v| {
        has_type(&v, AGENT_ACCOUNT)
            && attribute(&v, REGISTERED, "key")
                .and_then(Value::as_str)
                .and_then(|k| k.split_once(':'))
                .is_some_and(|(m, c)| !m.is_empty() && !c.is_empty())
    })
}

/// The module of a module carrier (`<module>` of its `base:Registered` key `<module>:<carrier>`),
/// read as the carrier `system`; `None` for any other account.
pub fn carrier_module(system: &dyn Host, account: &str) -> Option<String> {
    let v = system.get(account).ok().filter(|v| has_type(v, AGENT_ACCOUNT))?;
    let (m, c) = attribute(&v, REGISTERED, "key").and_then(Value::as_str)?.split_once(':')?;
    (!m.is_empty() && !c.is_empty()).then(|| m.to_string())
}

/// The attributes another module's carrier may give a new channel of its facet type (see
/// [`guard_channel`]); everything else is the module's.
pub const FACET_CREATE_KEYS: [&str; 6] = ["name", "kind", "state", "description", "location", crate::einvoice::SWITCH];

/// The explicit types of an object view outside `dms` (those in `types`, not the implied ones of
/// `parts`), without the task part (`tasks:Task`) and its marks, which name no owner: the types by which
/// another module owns the object (`adoptChannel`, and the channel of `releaseFromChannel` and
/// `returnToChannel`).
///
/// With `skip_implied`, entries the kernel marks `"implied": true` (types an object carries because
/// another of its types brings them) do not count either.
pub(crate) fn module_types(view: &Value, skip_implied: bool) -> Vec<String> {
    view.get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| !(skip_implied && t.get("implied").and_then(Value::as_bool) == Some(true)))
        .filter_map(|t| t.get("type").and_then(Value::as_str))
        .filter(|t| !t.starts_with("dms:") && !crate::task::is_task_type(t))
        .map(String::from)
        .collect()
}

/// The types of an object view: those in `types` and those of its `parts` (an object of a
/// subtype lists the part of its supertype there).
fn all_types(view: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for key in ["types", "parts"] {
        for t in view.get(key).and_then(Value::as_array).into_iter().flatten() {
            if let Some(n) = t.get("type").and_then(Value::as_str)
                && !out.iter().any(|o| o == n)
            {
                out.push(n.to_string());
            }
        }
    }
    out
}

fn denied_adopt() -> String {
    error(
        "rights.denied",
        "only another module's carrier may make an object of that module a channel",
        json!({ "hint": "call adoptChannel from the operation or upgrade hook of the module that owns the object, on a handle of its carrier" }),
    )
}

/// `adoptChannel {id, kind, name, room, ingestTypes?, ingestRooms?} -> {id, room, adopted}`: another
/// module's object becomes a channel with the same id. In this order, before anything else is
/// looked at: the caller must be a module carrier (no account of a person or agent) and allowed to
/// write the object (an unknown object answers the same `rights.denied`). The object must carry no
/// type of `dms` (a document is no channel) and be no channel the module made (one whose room lies
/// directly under the module room, [`dms_room_checked`]: `dms.bad_params` with `param` `id`, also
/// when another module attached a type of its own to it), and `room` must be a room it lies in
/// whose end `channel` is free or names the object. The carrier `facets` attaches `dms:Channel` (the
/// kernel lets only a reader of an object change its types, and `system` reads no type of another
/// module), and `system` links the room, which stays where it lies. For an object that is a channel already with a room, only
/// `ingestTypes` and `ingestRooms` change, and only when given (`adopted: false`). A channel without
/// a room (one its module's carrier created together with its facet type) gets its room linked
/// after the same checks as a first adoption, and the lists when given; its name, kind and state
/// stay (`adopted: true`).
pub fn adopt_channel(caller: &dyn Host, system: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    // 1: who calls, before any parameter is checked: no answer tells an account more
    if !is_module_carrier(system, &caller.me()?) {
        return Err(denied_adopt());
    }
    let id = params.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if id.is_empty() {
        return Err(denied_adopt());
    }
    // the right to write the object, asked for each of its types outside `dms` (`write@ns:Type`):
    // a plain `write` asks for every explicit type, and once the object is a channel that
    // includes `dms:Channel`, which its own module's carrier does not write, so a repeat would
    // fail. An object with no type outside `dms` is refused the same way; a task part
    // (`tasks:Task`) names no owner and does not count.
    let object = caller.get(&id).map_err(|_| denied_adopt())?;
    let own = module_types(&object, false);
    if own.is_empty() || !own.iter().all(|t| caller.may(&id, &format!("write@{t}")).unwrap_or(false)) {
        return Err(denied_adopt());
    }
    // 2: the parameters
    let kind = kind_param(params)?;
    let name = required(params, "name", "give a display name for the channel")?.to_string();
    let room = required(params, "room", "give the id of the object's room")?.to_string();
    let types = ingest_list(params, "ingestTypes", valid_type, "give at most 10 qualified type names (ns:Type)")?;
    let rooms = ingest_list(params, "ingestRooms", |s| !s.is_empty(), "give at most 10 room ids")?;
    // the position in `arrivals` and whether the pass found nothing to move so far: only values
    // the module could hand out in `next` (below the largest end) are taken; since 0.7.0-alpha.19
    // a call may stop within a page (the followers of its documents took the budget), so any such
    // position counts
    let at = match params.get("at") {
        None | Some(Value::Null) => 0,
        Some(v) => v
            .as_u64()
            .and_then(|a| u32::try_from(a).ok())
            .filter(|a| a.checked_add(ARRIVALS_PAGE).is_some())
            .ok_or_else(|| {
                bad_param(
                    "at",
                    "not a position the module hands out",
                    "pass next of the previous answer unchanged, or leave at out",
                )
            })?,
    };
    let clean = match params.get("clean") {
        None | Some(Value::Null) => at == 0,
        Some(v) => v.as_bool().ok_or_else(|| {
            bad_param(
                "clean",
                "not true or false",
                "pass next of the previous answer unchanged, or leave clean out",
            )
        })?,
    };
    // whether the pass left a document in a room of `formerRooms` so far (a part, a document the
    // carrier cannot read or move): without it, a call that goes on counts as one that left one
    let left = match params.get("left") {
        None | Some(Value::Null) => at != 0,
        Some(v) => v.as_bool().ok_or_else(|| {
            bad_param(
                "left",
                "not true or false",
                "pass next of the previous answer unchanged, or leave left out",
            )
        })?,
    };
    // where the walk over the followers of the document at `at` stopped (since 0.7.0-alpha.19);
    // it only says where to go on: a walk that no longer leads from that document starts again
    let walk = match params.get("walk") {
        None | Some(Value::Null) => None,
        Some(v) => Some(Walk::of(v).ok_or_else(|| {
            bad_param(
                "walk",
                "not a walk the module hands out",
                "pass next of the previous answer unchanged, or leave walk out",
            )
        })?),
    };
    // how far an earlier call of this move checked `arrivals` for documents of another module
    // (since 0.7.0-alpha.19; a multiple of the page, read only when the channel moves)
    let checked = match params.get("checked") {
        None | Some(Value::Null) => 0,
        Some(v) => v
            .as_u64()
            .and_then(|a| u32::try_from(a).ok())
            .filter(|a| a % ARRIVALS_PAGE == 0 && a.checked_add(ARRIVALS_PAGE).is_some())
            .ok_or_else(|| {
                bad_param(
                    "checked",
                    "not a position the module hands out",
                    "pass next of the previous answer unchanged, or leave checked out",
                )
            })?,
    };
    // unknown types and rooms are refused: the check would be false for every ingester
    for t in types.iter().flatten() {
        if system.query(t, &json!({ "limit": 1 })).is_err() {
            return Err(bad_param(
                "ingestTypes",
                "an unknown type",
                "give types of installed modules (ns:Type)",
            ));
        }
    }
    let is_room = |r: &str| system.get(r).is_ok_and(|v| has_type(&v, ROOM));
    for r in rooms.iter().flatten() {
        if !is_room(r) {
            return Err(bad_param(
                "ingestRooms",
                "a room that does not exist",
                "give the ids of existing rooms",
            ));
        }
    }
    // 3: the object, as its own module's carrier reads it (`object` above)
    // the types as the carrier of dms reads them (it reads every type of dms), and as the caller
    // does: a part of dms the caller cannot see still counts
    let mut seen = system.get(&id).map(|v| all_types(&v)).unwrap_or_default();
    seen.extend(all_types(&object));
    if let Some(t) = seen.into_iter().find(|t| t.starts_with("dms:") && t != CHANNEL) {
        return Err(error(
            "dms.bad_params",
            "an object of dms cannot become a channel",
            json!({ "param": "id", "type": t, "hint": "adopt an object of your own module; dms creates its channels with createChannel" }),
        ));
    }
    let existing = read_channel(system, &id);
    // a channel dms made (`createChannel`, its room directly under the module room) is never
    // adopted, on any path and before anything is written: another module's type attached to it
    // names no owner, and the ingest lists decide who delivers into the channel. A room that cannot
    // be read fails the call (no "no" by default). The rooms an adoption links are never such
    // rooms ([`room_rules`]), so no legitimate adopter meets this
    if let Some(r) = existing.as_ref().and_then(|(_, ch)| ch.room.as_deref())
        && dms_room_checked(system, r)?
    {
        return Err(error(
            "dms.bad_params",
            "a channel made by dms is not adopted",
            json!({ "param": "id", "hint": "adopt an object of your own module; channels made by createChannel stay the module's and change through its operations" }),
        ));
    }
    let lists = || {
        let mut values = Map::new();
        if let Some(t) = &types {
            values.insert("ingestTypes".into(), json!(t));
        }
        if let Some(r) = &rooms {
            values.insert("ingestRooms".into(), json!(r));
        }
        values
    };
    // a repeat with the same room: the lists (a channel the module made was refused above), and
    // the documents left in the rooms of an earlier move, from `at`
    if let Some((view, _)) = existing.as_ref().filter(|(_, ch)| ch.room.as_deref() == Some(room.as_str())) {
        let mut values = lists();
        let former: Vec<String> = former_rooms(view).into_iter().filter(|r| *r != room).collect();
        let moves = if former.is_empty() {
            None
        } else {
            // held before `arrivals` is read, as `import` holds it: no import adds a document
            // while the page is read and moved
            system.order(&json!([{ "op": "hold", "id": id }]))?;
            Some(move_page(
                &crate::Mover { system, facets },
                &id,
                &room,
                &former,
                at,
                clean,
                left,
                walk,
            )?)
        };
        // the last page done and no document left in the pass: the rooms of the earlier moves are
        // through; a document left there keeps them in `formerRooms`, so its placement stays known
        if moves.as_ref().is_some_and(|m| m.done && !m.left) {
            values.insert(FORMER_ROOMS.into(), Value::Null);
        }
        let mut ops = vec![];
        if !values.is_empty() {
            ops.push(json!({ "op": "update", "id": id, "types": { CHANNEL: values } }));
        }
        if let Some(m) = &moves {
            ops.extend(m.ops.iter().cloned());
        }
        if !ops.is_empty() {
            system.order(&at_version(view, json!(ops)))?;
        }
        let mut out = json!({ "id": id, "room": room, "adopted": false });
        if let Some(m) = &moves {
            m.answer(&mut out, params);
        }
        return Ok(out);
    }
    let lies_in = check_adopt_room(system, &object, &id, &room)?;
    // an object that is a channel already is read by the carrier with every room it lies in
    if existing.is_some() && lies_in != LiesIn::Yes {
        return Err(not_its_room());
    }
    // an adopted channel moving to another room (its object moved): the link follows, and the
    // documents linked at `channel` follow by the filing rule; one of them with a type of another
    // module could not be placed by the module's carrier, so the move is refused before
    if let Some((view, ch)) = existing.as_ref().filter(|(_, ch)| ch.room.is_some()) {
        let current = ch.room.clone().unwrap_or_default();
        // the documents' own placements in the old room (from `import`) end: each is placed in the
        // new room first, then taken out of the old one, in the calls with `next` (a repeat with
        // the new room) after this one, and the old room is kept in `formerRooms` meanwhile,
        // with the rooms of earlier moves not through yet
        let mut former: Vec<String> = former_rooms(view).into_iter().filter(|r| *r != room).collect();
        if !former.contains(&current) {
            // the rooms of unfinished moves are never dropped: the move waits for them
            if former.len() >= MAX_FORMER_ROOMS {
                let mover = crate::Mover { system, facets };
                let mut params = pending_documents(&mover, caller, &id, &current, &former_rooms(view))?;
                params["id"] = json!(id);
                params["hint"] = json!(MOVES_PENDING_HINT);
                return Err(error(
                    "dms.moves_pending",
                    "the documents of earlier moves of this channel are not through yet",
                    params,
                ));
            }
            former.insert(0, current.clone());
        }
        // held before `arrivals` is read, as `import` holds it: no import adds a document to the
        // old room while the channel moves (an import after the order reads the new room)
        system.order(&json!([{ "op": "hold", "id": id }]))?;
        let mover = crate::Mover { system, facets };
        // the call's clock starts here, for the check
        let mut budget = crate::follow::Budget::new(
            system,
            system.millis(),
            crate::follow::FOLLOW_MILLIS,
            crate::follow::FOLLOW_READS,
            crate::follow::FOLLOW_MOVES,
        );
        match first_foreign_arrival(&mover, &id, view, checked, &mut budget)? {
            Arrivals::Foreign(d) => {
                return Err(error(
                    "dms.channel_foreign_documents",
                    "a document of this channel carries a type of another module, which the module cannot move",
                    json!({ "id": id, "document": d, "hint": "such documents block moving the channel; ask the tenant administrator to end their link channel or delete them" }),
                ));
            }
            // the budget is spent before the check got through: nothing moves yet, the next call
            // goes on checking from `checked`
            Arrivals::Checked(at) => {
                let mut next = params.clone();
                next["checked"] = json!(at);
                return Ok(json!({ "id": id, "room": room, "adopted": false, "rehomed": false, "more": true, "next": next }));
            }
            // a check that got through only by spending the budget leaves the relink, whose kernel
            // work is outside the module's clock, to the next call (which finds the rest checked)
            Arrivals::Clear(end) if end > checked && budget.spent() => {
                let mut next = params.clone();
                next["checked"] = json!(end);
                return Ok(json!({ "id": id, "room": room, "adopted": false, "rehomed": false, "more": true, "next": next }));
            }
            Arrivals::Clear(_) => {}
        }
        // the call that moves the channel only relinks it (since 0.7.0-alpha.19): the kernel moves
        // every document by the filing rule, and the parts with their wholes, within this order and
        // outside the module's clock, so no document or follower is moved in the same call. The
        // old room goes into `formerRooms` now; the calls with `next` (a repeat with the new room)
        // end the own placements page by page
        let mut values = lists();
        values.insert(FORMER_ROOMS.into(), json!(former));
        let ops = vec![
            json!({ "op": "update", "id": id, "types": { CHANNEL: values } }),
            json!({ "op": "unlink", "id": id, "end": END_CHANNEL_ROOM, "target": current }),
            json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room }),
        ];
        system.order(&at_version(view, json!(ops)))?;
        let mut next = params.clone();
        if let Some(o) = next.as_object_mut() {
            o.remove("checked");
            o.remove("walk");
        }
        next["at"] = json!(0);
        next["clean"] = json!(false);
        next["left"] = json!(false);
        return Ok(json!({ "id": id, "room": room, "adopted": false, "rehomed": true, "moved": 0,
            "skipped": [], "skippedCount": 0, "more": true, "next": next }));
    }
    // a channel its own module's carrier created together with its facet type: no room yet; the
    // room is linked and the lists set as at a first adoption, name, kind and state stay
    if let Some((view, _)) = existing {
        let mut ops = vec![];
        let values = lists();
        if !values.is_empty() {
            ops.push(json!({ "op": "update", "id": id, "types": { CHANNEL: values } }));
        }
        ops.push(json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room }));
        system.order(&at_version(&view, json!(ops)))?;
        return Ok(json!({ "id": id, "room": room, "adopted": true }));
    }
    let mut values = lists();
    values.insert("name".into(), json!(name));
    values.insert("kind".into(), json!(kind));
    values.insert("state".into(), json!(STATE_ACTIVE));
    let attach = crate::declared::attach(&id, CHANNEL, Value::Object(values));
    let link = json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room });
    match lies_in {
        LiesIn::Yes => {
            facets.order(&json!([attach]))?;
            system.order(&json!([link]))?;
        }
        LiesIn::No => return Err(not_its_room()),
        // neither identity sees the object in the room: an object of another module that carries
        // no type of dms yet is invisible to the carrier, and its own carrier may not read rooms.
        // The carrier `facets` attaches `dms:Channel` first, and `system` reads the object again,
        // now with every room it lies in (reads see the open order); a room it does not lie in
        // fails the call, and the kernel takes the attach back with it
        LiesIn::Unknown => {
            facets.order(&json!([attach]))?;
            let seen = system.get(&id).is_ok_and(|v| crate::view::rooms_of(&v).contains(&room));
            if !seen {
                // as below: the error aborts the call, the attach with it
                return Err(not_its_room());
            }
            // the rules of the room, now that the object is known to lie in it. The attach is
            // taken back only because the operation's error aborts the call's one order (the
            // kernel keeps no savepoints): nothing may catch this error
            room_rules(system, &id, &room)?;
            system.order(&json!([link]))?;
        }
    }
    Ok(json!({ "id": id, "room": room, "adopted": true }))
}

/// What [`first_foreign_arrival`] found.
enum Arrivals {
    /// A document with a type of another module.
    Foreign(String),
    /// None from the position given to the end: the position of the last page read (a multiple
    /// of the page, at or after the position given).
    Clear(u32),
    /// None before this position; the budget was spent there.
    Checked(u32),
}

/// The first document at the channel's `arrivals` that carries a type of another module, from
/// position `from` (a multiple of [`ARRIVALS_PAGE`]), read page by page and stopping at the first.
/// The types are read as the identity that reads every type ([`Host::all_types`], the carrier
/// `facets` beside `system`): neither the carrier `system` nor the caller sees a facet of a third
/// module, and the move would skip such a document. The task part and its marks do not count; a
/// document gone counts as none. Bounded by `budget` (one read per page and per document): once
/// it is spent after a page, the position of the next page is returned (since 0.7.0-alpha.19).
fn first_foreign_arrival(
    mover: &dyn Host,
    id: &str,
    view: &Value,
    from: u32,
    budget: &mut crate::follow::Budget,
) -> Result<Arrivals, String> {
    let first = listed(view, crate::source::END_ARRIVALS);
    let truncated = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(crate::source::END_ARRIVALS)));
    let find = |budget: &mut crate::follow::Budget, page: &[String]| -> Result<Option<String>, String> {
        for d in page {
            budget.reads += 1;
            match mover.all_types(d) {
                Ok(types) if crate::file::foreign_type(&types).is_some() => return Ok(Some(d.clone())),
                Ok(_) => {}
                Err(e) if crate::is_not_found(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    };
    if !truncated && from == 0 {
        return Ok(find(budget, &first)?.map_or(Arrivals::Clear(0), Arrivals::Foreign));
    }
    let mut at = from;
    loop {
        if at > from && budget.spent() {
            return Ok(Arrivals::Checked(at));
        }
        budget.reads += 1;
        let page = crate::view::strings(Some(&mover.ends(id, crate::source::END_ARRIVALS, at, ARRIVALS_PAGE)?));
        if let Some(d) = find(budget, &page)? {
            return Ok(Arrivals::Foreign(d));
        }
        if page.len() < ARRIVALS_PAGE as usize {
            return Ok(Arrivals::Clear(at));
        }
        match at.checked_add(ARRIVALS_PAGE) {
            Some(n) => at = n,
            None => return Ok(Arrivals::Clear(at)),
        }
    }
}

/// The hint of `dms.moves_pending`.
const MOVES_PENDING_HINT: &str = "repeat adoptChannel with the channel's current room until the earlier moves are through, or run dms:upgradeStock. A document that stays (params.documents: a part, a document with a type of another module, one the module cannot read) holds the rooms until it is released from the channel (releaseFromChannel), its own placement in the old room is removed, or its module removes its type; then move the channel";

/// Documents named in `dms.moves_pending` (`params.documents`).
const MAX_PENDING_NAMED: usize = 10;

/// Pages of `arrivals` read for `dms.moves_pending` at most (`params.countTruncated` beyond).
const MAX_PENDING_PAGES: u32 = 10;

/// The documents of the channel that still lie in a room of `former` (other than `room`, the
/// channel's room now) by a placement of their own, for `dms.moves_pending`: `documents`, the first
/// [`MAX_PENDING_NAMED`] the caller may read, `count`, how many the caller may read, `moreHidden`
/// when others are among them, and `countTruncated` when more than [`MAX_PENDING_PAGES`] pages
/// were not read. Ids the caller cannot read are never named nor counted.
fn pending_documents(mover: &dyn Host, caller: &dyn Host, id: &str, room: &str, former: &[String]) -> Result<Value, String> {
    let mut named = vec![];
    let mut count = 0u64;
    let mut hidden = false;
    let mut truncated = false;
    for n in 0..MAX_PENDING_PAGES {
        let page = crate::view::strings(Some(&mover.ends(
            id,
            crate::source::END_ARRIVALS,
            n * ARRIVALS_PAGE,
            ARRIVALS_PAGE,
        )?));
        for d in &page {
            let view = match mover.get(d) {
                Ok(v) => v,
                Err(e) if crate::is_not_found(&e) => continue,
                Err(e) => return Err(e),
            };
            // the document's own placements only: its followers are not read here
            if end_former(mover, d, Some(&view), room, former, None)?.0 == Former::Nothing {
                continue;
            }
            if caller.get(d).is_ok() {
                count += 1;
                if named.len() < MAX_PENDING_NAMED {
                    named.push(d.clone());
                }
            } else {
                hidden = true;
            }
        }
        if page.len() < ARRIVALS_PAGE as usize {
            break;
        }
        truncated = n + 1 == MAX_PENDING_PAGES;
    }
    let mut params = json!({ "documents": named, "count": count });
    if hidden {
        params["moreHidden"] = json!(true);
    }
    if truncated {
        params["countTruncated"] = json!(true);
    }
    Ok(params)
}

/// Documents read per page when an adopted channel moves.
const ARRIVALS_PAGE: u32 = 100;

/// The attribute of a channel that keeps the rooms it lay in before `adoptChannel` moved it, while
/// documents of the channel may still lie there by a placement of their own; only the module's
/// carriers write it ([`MANAGED`]).
pub const FORMER_ROOMS: &str = "formerRooms";

/// The most rooms [`FORMER_ROOMS`] keeps: a further move is refused (`dms.moves_pending`) until
/// the earlier ones are through.
pub const MAX_FORMER_ROOMS: usize = 10;

/// Documents named in `skipped` of `adoptChannel` (`skippedCount` counts them all).
const MAX_NAMED: usize = 50;

/// The rooms of earlier moves of a channel ([`FORMER_ROOMS`]).
pub fn former_rooms(view: &Value) -> Vec<String> {
    crate::view::strings(attribute(view, CHANNEL, FORMER_ROOMS))
}

/// What ending the own placements of one document in the rooms of earlier moves comes to.
#[derive(Debug, PartialEq)]
pub enum Former {
    /// No own placement in those rooms: nothing to do.
    Nothing,
    /// The operations: those of the document (from the rooms `from`, empty when only its
    /// followers move) and, since 0.7.0-alpha.19, those of its followers ([`crate::follow`]).
    Moved { ops: Vec<Value>, from: Vec<String> },
    /// Left as it is: gone, a part (it lies where its whole lies), a type of another module, a
    /// view without `placements`, or (since 0.7.0-alpha.19) followers it cannot take along
    /// ([`crate::follow::Follow::Stuck`]).
    Skipped,
}

/// The operations that end the own placements of document `id` (its carrier's `view`, `None`
/// when it is gone) in the rooms of `former` other than `room`, the channel's room now: a
/// placement of its own in `room` first, where it has none (an `import` gave it one in the
/// channel's room, and the filing rule's placement there comes only at the end of the order), then
/// `remove` from each. Frozen documents too: `place` and `remove` stay free at a frozen object.
/// Placements of other origins (the filing rule, a whole) are never touched. A document with a type
/// of another module is skipped: the types are read as an identity that reads every type
/// ([`Host::all_types`], `system` beside the carrier `facets`); without one every document is.
///
/// With `follow` (since 0.7.0-alpha.19), the document's parts, images and loose objects at every
/// level leave those rooms in the same operations ([`crate::follow::follow`]), also when the
/// document itself left them earlier. The rooms the document will lie in are its rooms, without
/// those of `former` where it lies only by a placement of its own or of the filing rule (both end
/// with the move), plus `room`. A document that is a part, or carries a type of another module,
/// is not walked (its whole, its module moves it). Followers the module cannot move leave the
/// document as it is ([`Former::Skipped`]); a walk the budget stopped answers where it stood
/// (the second value), with what it planned so far.
pub fn end_former(
    system: &dyn Host,
    id: &str,
    view: Option<&Value>,
    room: &str,
    former: &[String],
    follow: Option<Following>,
) -> Result<(Former, Option<Vec<crate::follow::Frame>>), String> {
    let Some(view) = view else {
        return Ok((Former::Skipped, None));
    };
    if view.get("placements").and_then(Value::as_array).is_none() {
        return Ok((Former::Skipped, None));
    }
    let own = |r: &str| crate::release::origins_in(view, r).iter().any(|o| o == "own");
    let from: Vec<String> = former.iter().filter(|r| r.as_str() != room && own(r)).cloned().collect();
    let walk = follow.as_ref().is_some() && crate::follow::has_followers(view);
    if from.is_empty() && !walk {
        return Ok((Former::Nothing, None));
    }
    if let Some(f) = &follow {
        f.budget.borrow_mut().reads += 1;
    }
    if crate::file::check_movable(system, view, id).is_err() {
        // a part's followers go with its whole; a document of another module is its module's
        let left = if from.is_empty() { Former::Nothing } else { Former::Skipped };
        return Ok((left, None));
    }
    let mut ops = vec![];
    if !from.is_empty() {
        if !own(room) {
            ops.push(json!({ "op": "place", "id": id, "room": room }));
        }
        for r in &from {
            ops.push(json!({ "op": "remove", "id": id, "room": r }));
        }
    }
    let mut rest = None;
    match follow {
        Some(f) if walk => {
            let vacated: Vec<String> = former.iter().filter(|r| r.as_str() != room).cloned().collect();
            // a room of `former` the document keeps by another placement stays one of its rooms:
            // through its whole, or a rule other than the module's filing rule (a placement names
            // no rule, so a rule placement counts as the filing rule's only in the room that rule
            // places in as the view was read)
            let filed_at = f.filed_at;
            let stays = |r: &str| {
                crate::release::origins_in(view, r)
                    .iter()
                    .any(|o| o != "own" && (o != "rule" || r != filed_at))
            };
            let mut target: Vec<String> = crate::view::rooms_of(view)
                .into_iter()
                .filter(|r| !vacated.contains(r) || stays(r))
                .collect();
            if !target.iter().any(|r| r == room) {
                target.push(room.to_string());
            }
            let rooms = crate::follow::Rooms {
                room,
                target: &target,
                vacated: &vacated,
                loose_at_document: true,
                skip: None,
                owner: None,
            };
            f.budget.borrow_mut().ops += ops.len();
            let mut budget = f.budget.borrow_mut();
            let mut seen = f.seen.borrow_mut();
            match crate::follow::follow(system, &mut budget, &mut seen, &rooms, id, view, f.resume)? {
                crate::follow::Follow::Done { ops: more } => ops.extend(more),
                crate::follow::Follow::Partial { ops: more, rest: r } => {
                    ops.extend(more);
                    rest = Some(r);
                }
                crate::follow::Follow::Stuck => return Ok((Former::Skipped, None)),
            }
        }
        Some(f) => f.budget.borrow_mut().ops += ops.len(),
        None => {}
    }
    if ops.is_empty() {
        return Ok((Former::Nothing, rest));
    }
    Ok((Former::Moved { ops, from }, rest))
}

/// What [`end_former`] needs to walk the followers: the call's budget, the followers reached so
/// far in the call, and where an earlier call stopped the walk of this document.
pub struct Following<'b, 'h> {
    pub budget: &'b std::cell::RefCell<crate::follow::Budget<'h>>,
    pub seen: &'b std::cell::RefCell<std::collections::HashSet<String>>,
    pub resume: Option<Vec<crate::follow::Frame>>,
    /// The room the module's filing rule places the channel's documents in as the views are read
    /// (the channel's room: since 0.7.0-alpha.19 the call that moves the channel moves no
    /// document): a placement by a rule in a room of `former` is another module's rule, which
    /// stays.
    pub filed_at: &'b str,
}

/// One page of a channel's documents (`arrivals`, from `at`) brought out of the rooms of earlier
/// moves.
pub struct Moves {
    pub ops: Vec<Value>,
    pub moved: u64,
    /// The documents left, at most [`MAX_NAMED`] named; `skipped_count` counts them all.
    pub skipped: Vec<String>,
    pub skipped_count: u64,
    /// The pass is through and found nothing left to move: the rooms of earlier moves are done.
    pub done: bool,
    /// Where the next call goes on, unless done: its position and whether its pass found nothing
    /// to move so far, and whether it left a document so far.
    pub next: Option<(u32, bool, bool)>,
    /// The walk over the followers of the document at the next position, where the budget stopped
    /// it (`next.walk`).
    pub walk: Option<Walk>,
    /// Whether the pass left a document so far, this page included ([`Former::Skipped`]): the
    /// rooms of the earlier moves stay in [`FORMER_ROOMS`] then, also once the move is done.
    pub left: bool,
}

impl Moves {
    /// `moved`, `skipped`, `skippedCount` and, unless done, `more` and `next`: `params` with `at`,
    /// `clean` and `left` of the next call. Done with a document left in the pass, `left: true`:
    /// the rooms stay in [`FORMER_ROOMS`]. Since 0.7.0-alpha.19 no `align`: the loose objects
    /// follow in the same order.
    fn answer(&self, out: &mut Value, params: &Value) {
        out["moved"] = json!(self.moved);
        out["skipped"] = json!(self.skipped);
        out["skippedCount"] = json!(self.skipped_count);
        if let Some((at, clean, left)) = self.next {
            let mut next = params.clone();
            if let Some(o) = next.as_object_mut() {
                o.remove("checked");
            }
            next["at"] = json!(at);
            next["clean"] = json!(clean);
            next["left"] = json!(left);
            match &self.walk {
                Some(w) => next["walk"] = w.to_json(),
                None => {
                    if let Some(o) = next.as_object_mut() {
                        o.remove("walk");
                    }
                }
            }
            out["more"] = json!(true);
            out["next"] = next;
        } else if self.done && self.left {
            out["left"] = json!(true);
        }
    }
}

/// One page of [`ARRIVALS_PAGE`] documents at the channel's end `arrivals`, from `at`, read as the
/// carrier ([`end_former`] for each); released documents are no longer at `arrivals`
/// (`releaseFromChannel` ends their own placements in the rooms of earlier moves itself).
///
/// The final check of a pass reads `arrivals` by position as well: a query could not find the
/// documents of one channel that still lie in a room of `formerRooms` (a named filter holds no
/// channel id, and placements cannot be filtered), so a document can still be missed when removals
/// shift the positions in two passes in a row; the steps of `upgradeStock` page by id. `clean`:
/// the pass this page belongs to found nothing to move before it.
///
/// A pass goes from position 0 to a page shorter than [`ARRIVALS_PAGE`]. Moving changes nothing
/// at `arrivals`, but documents deleted or released between two calls shift the positions, so a
/// pass over several calls may pass a document over. The rooms of earlier moves are therefore done
/// only after a pass that found nothing to move, or a pass of a single page (read and moved in one
/// call, one order); after any other pass that moved something, another pass starts at 0
/// (`clean: true`). A page empty because `at` lies beyond the end ends the pass the same way.
/// `left`: the pass left a document before this page ([`Moves::left`]).
///
/// Each document's followers come along ([`end_former`] with `follow`). The call has one
/// [`Budget`](crate::follow::Budget) of reads (the page, the documents, their types and their
/// followers), movements and time: once it is spent, the page stops before the next document, or
/// within a document's walk, and `next` goes on at that position (with `walk`, where the walk
/// stood). Every call decides at least one document or follower, so a pass always ends. A part at
/// `arrivals` that its whole's walk in the same call took along does not count as left.
#[allow(clippy::too_many_arguments)]
pub fn move_page(
    system: &dyn Host,
    id: &str,
    room: &str,
    former: &[String],
    at: u32,
    clean: bool,
    left: bool,
    walk: Option<Walk>,
) -> Result<Moves, String> {
    // the filing rule places the channel's documents in its room: the channel lies there already
    let filed_at = room;
    let budget = std::cell::RefCell::new(crate::follow::Budget::new(
        system,
        system.millis(),
        crate::follow::FOLLOW_MILLIS,
        crate::follow::FOLLOW_READS,
        crate::follow::FOLLOW_MOVES,
    ));
    let seen = std::cell::RefCell::new(std::collections::HashSet::new());
    budget.borrow_mut().reads += 1;
    let page = crate::view::strings(Some(&system.ends(id, crate::source::END_ARRIVALS, at, ARRIVALS_PAGE)?));
    let mut m = Moves {
        ops: vec![],
        moved: 0,
        skipped: vec![],
        skipped_count: 0,
        done: false,
        next: None,
        walk: None,
        left: false,
    };
    // a pass over a walk that spanned calls is no pass of a single page
    let resumed = walk.is_some();
    let mut walk = walk;
    let mut stop = None;
    // documents left because they are parts: a part whose whole's walk in this call took it along
    // is not left (its placement there ends in the same order)
    let mut parts_left: Vec<String> = vec![];
    for (i, d) in page.iter().enumerate() {
        // every call decides at least one document
        if i > 0 && budget.borrow().spent() {
            stop = Some(i);
            break;
        }
        budget.borrow_mut().reads += 1;
        let view = match system.get(d) {
            Ok(v) => Some(v),
            Err(e) if crate::is_not_found(&e) => None,
            Err(e) => return Err(e),
        };
        // the walk an earlier call stopped goes on at its document, the first of the page
        let resume = if i == 0 {
            walk.take().filter(|w| w.id == *d).map(|w| w.frames)
        } else {
            None
        };
        let going_on = resume.is_some();
        let following = Following {
            budget: &budget,
            seen: &seen,
            resume,
            filed_at,
        };
        let (outcome, rest) = end_former(system, d, view.as_ref(), room, former, Some(following))?;
        // a document counts in `moved` once, in the call that ends its walk (a walk over several
        // calls moved something in an earlier one unless the pass is still clean)
        let through = rest.is_none();
        match outcome {
            Former::Nothing if through && going_on && !clean => m.moved += 1,
            Former::Nothing => {}
            Former::Skipped if view.as_ref().is_some_and(is_part) => parts_left.push(d.clone()),
            Former::Skipped => m.skip(d),
            Former::Moved { ops, .. } => {
                m.ops.extend(ops);
                if through {
                    m.moved += 1;
                }
            }
        }
        if let Some(frames) = rest {
            stop = Some(i);
            m.walk = Some(Walk { id: d.clone(), frames });
            break;
        }
    }
    for d in parts_left {
        if !seen.borrow().contains(&d) {
            m.skip(&d);
        }
    }
    let clean = clean && m.ops.is_empty();
    m.left = left || m.skipped_count > 0;
    if let Some(i) = stop {
        // `at` was bounded on input and `i` lies within the page
        m.next = Some((at.saturating_add(i as u32), clean, m.left));
    } else if page.len() == ARRIVALS_PAGE as usize {
        // `at` was bounded on input, so the next position exists
        m.next = Some((at.saturating_add(ARRIVALS_PAGE), clean, m.left));
    } else if clean || (at == 0 && !resumed) {
        m.done = true;
    } else {
        // a new pass reads every document again, those left included
        m.next = Some((0, true, false));
    }
    Ok(m)
}

/// Whether a document view is a part (`container`) or a loose part (`containerOf`).
fn is_part(view: &Value) -> bool {
    !listed(view, crate::END_CONTAINER).is_empty() || !listed(view, crate::END_CONTAINER_OF).is_empty()
}

impl Moves {
    fn skip(&mut self, d: &str) {
        self.skipped_count += 1;
        if self.skipped.len() < MAX_NAMED {
            self.skipped.push(d.to_string());
        }
    }
}

/// Where the walk over a document's followers stopped (`next.walk` of `adoptChannel`:
/// `{id, frames}`, see [`crate::follow::Frame`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    pub id: String,
    pub frames: Vec<crate::follow::Frame>,
}

impl Walk {
    fn to_json(&self) -> Value {
        json!({ "id": self.id, "frames": crate::follow::frames_json(&self.frames) })
    }

    /// From [`Walk::to_json`]; `None` for anything else.
    fn of(v: &Value) -> Option<Walk> {
        let o = v.as_object().filter(|o| o.keys().all(|k| k == "id" || k == "frames"))?;
        let id = o.get("id")?.as_str().filter(|s| !s.is_empty())?.to_string();
        let frames = crate::follow::frames_of(o.get("frames")?)?;
        Some(Walk { id, frames })
    }
}

/// Whether an object view carries an explicit type of another module (a mail, an attachment of the
/// mail module): that module moves it, so it is never linked to a channel. Types of `dms` and of
/// the base do not count (the base's types are structural: rooms, accounts, groups, records of the
/// kernel; no document carries one), nor, since 0.7.0-alpha.17, the task part and its marks (a
/// task attached to a document; the carrier may place every type).
pub fn has_foreign_type(view: &Value) -> bool {
    foreign_types(view).next().is_some()
}

fn foreign_types(view: &Value) -> impl Iterator<Item = &str> {
    view.get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("type").and_then(Value::as_str))
        .filter(|t| !t.starts_with("dms:") && !t.starts_with("base:") && !crate::task::is_task_type(t))
}

/// Whether the object lies in the room named to `adoptChannel`, as far as the two identities can
/// tell before anything is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiesIn {
    Yes,
    No,
    /// Neither identity sees the room among the object's rooms, and the carrier cannot read the
    /// object at all: it is to be read again once it carries `dms:Channel`.
    Unknown,
}

fn not_its_room() -> String {
    bad_param(
        "room",
        "not a room the object lies in",
        "give the id of the room the object lies in",
    )
}

/// The checks of `room` in `adoptChannel`: a room (read as `system`) the object lies in; only then
/// the rules of the room ([`room_rules`]): before, every refusal is the generic "not a room the
/// object lies in". The kernel lists in an
/// object's `rooms` only the rooms the reader may read, and shows the object only to a reader of
/// one of its types: the carrier `system` reads every room but no type of another module, the
/// caller (`object`, its view) reads its object but perhaps no room. A room either lists counts;
/// the carrier's view, when it can read the object, is the whole truth; otherwise the answer is
/// [`LiesIn::Unknown`].
fn check_adopt_room(system: &dyn Host, object: &Value, id: &str, room: &str) -> Result<LiesIn, String> {
    if !system.get(room).is_ok_and(|v| has_type(&v, ROOM)) {
        return Err(not_its_room());
    }
    // whether the object lies in it comes first: until that is known, every other refusal is the
    // same generic one, so that the operation tells nothing about rooms the object is not in
    let listed_in = |v: &Value| crate::view::rooms_of(v).iter().any(|r| r == room);
    let lies_in = match system.get(id) {
        Ok(v) if listed_in(&v) => LiesIn::Yes,
        _ if listed_in(object) => LiesIn::Yes,
        Ok(_) => LiesIn::No,
        // only "not found" (the carrier reads no type of the object) is unknown; any other failed
        // read fails the operation
        Err(e) if crate::is_not_found(&e) => LiesIn::Unknown,
        Err(e) => return Err(e),
    };
    match lies_in {
        LiesIn::No => Err(not_its_room()),
        LiesIn::Yes => room_rules(system, id, room).map(|()| LiesIn::Yes),
        LiesIn::Unknown => Ok(LiesIn::Unknown),
    }
}

/// The rules of an adopted channel's room, checked once the object is known to lie in it: not the
/// root room nor a room of dms, no other channel's room.
fn room_rules(system: &dyn Host, id: &str, room: &str) -> Result<(), String> {
    let room_view = system.get(room)?;
    let module_rooms: Vec<String> = system
        .rooms()
        .ok()
        .and_then(|r| r.as_object().cloned())
        .map(|m| m.values().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();
    if crate::view::room_parent(&room_view).is_empty() || module_rooms.iter().any(|r| r == room) || is_dms_room(system, room) {
        return Err(bad_param(
            "room",
            "the root room, the rooms of dms and the rooms dms made are no adopted channel's room",
            "give the object's own room",
        ));
    }
    if channels_at(system, room, &room_view).iter().any(|c| c != id) {
        return Err(bad_param(
            "room",
            "the room belongs to another channel",
            "give the object's own room; a room is the room of one channel only",
        ));
    }
    Ok(())
}

/// The attributes of a channel only the module's carriers write: they decide who may deliver
/// into the channel (`mayIngest`) and what the channel is.
pub const MANAGED: [&str; 4] = ["kind", "ingestTypes", "ingestRooms", FORMER_ROOMS];

/// The refusal of a link that would give an end that takes one target a second one.
pub(crate) fn second_target(end: &str) -> String {
    error(
        "dms.channel_managed",
        "this end takes one target and holds one already",
        json!({ "what": end, "hint": "a link at this end is made only where it holds none: the module's operations end the earlier link first" }),
    )
}

/// The ends that take one target and are linked by the module's carriers, checked by
/// `guardChannel` before a `link`: the kernel counts the targets of an end only at the end of an
/// order, and a link at an end that holds one already adds a second one, which a hook in the same
/// order would see next to the first. So a link is refused where the end holds a target already
/// (read as `system`, which sees the order so far), whoever links: the module's own operations end
/// the earlier link first. Checked:
/// - `dms:Document.channel` and `dms:Document.source` at the document;
/// - `dms:Channel.channelRoom` at the channel, and at the room its end `channel` (a room is the
///   room of one channel only, [`channels_at`]);
/// - `dms:Channel.channelReleased` at the document's end `releasedFrom` (at both hooks of the
///   link, the channel's and the document's).
///
/// An end the view names in `referencesAmbiguous` (left out because ends of several references of
/// the object share its name) counts as taken: what it holds cannot be told. An object the carrier
/// does not see (`not found`) counts as holding nothing: the module's own operations read what they
/// link first. Any other read that fails refuses the link, also the read of a channel listed at
/// the room's end `channel`.
fn one_target(system: &dyn Host, params: &Value) -> Result<(), String> {
    let s = |k: &str| params.get(k).and_then(Value::as_str).unwrap_or("");
    if s("on") != "link" {
        return Ok(());
    }
    let (id, other) = (s("id"), s("other"));
    let (object, end) = match s("reference") {
        crate::LINK_CHANNEL => (id, END_CHANNEL),
        crate::LINK_SOURCE => (id, crate::END_SOURCE),
        LINK_CHANNEL_ROOM => (id, END_CHANNEL_ROOM),
        crate::LINK_CHANNEL_RELEASED if s("type") == DOCUMENT => (id, crate::END_RELEASED_FROM),
        crate::LINK_CHANNEL_RELEASED => (other, crate::END_RELEASED_FROM),
        _ => return Ok(()),
    };
    let read = |id: &str| match system.get(id) {
        Ok(v) => Ok(Some(v)),
        Err(e) if crate::is_not_found(&e) => Ok(None),
        Err(e) => Err(e),
    };
    let ambiguous = |v: &Value, end: &str| {
        v.get("referencesAmbiguous")
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().any(|e| e.as_str() == Some(end)))
    };
    if read(object)?.is_some_and(|v| !listed(&v, end).is_empty() || ambiguous(&v, end)) {
        return Err(second_target(end));
    }
    if s("reference") == LINK_CHANNEL_ROOM
        && let Some(room) = read(other)?
    {
        if ambiguous(&room, END_CHANNEL) {
            return Err(second_target(END_CHANNEL));
        }
        // as [`channels_at`], but a channel that cannot be read refuses instead of passing
        for c in listed(&room, END_CHANNEL) {
            if read(&c)?.is_some_and(|v| has_type(&v, CHANNEL) && listed(&v, END_CHANNEL_ROOM).iter().any(|r| r == other)) {
                return Err(second_target(END_CHANNEL));
            }
        }
    }
    Ok(())
}

fn managed(what: &str) -> String {
    error(
        "dms.channel_managed",
        "this part of a channel is set by the module only",
        json!({ "what": what, "hint": "channelRoom, kind, ingestTypes, ingestRooms and formerRooms are set by createChannel and adoptChannel; the state through setChannelState; einvoiceDetection by a channel admin; name, description, location and channelReaders may be written" }),
    )
}

/// Whether `me` (the caller) may turn the e-invoice switch of the channel `view` (as the carrier
/// read it): a channel admin (`create@dms:Channel` at the module room) at a channel whose room the
/// module made, or the carrier of the module whose explicit type the channel carries.
fn may_switch(caller: &dyn Host, system: &dyn Host, me: &str, view: Option<&Value>) -> bool {
    let Some(view) = view else {
        return false;
    };
    if let Some(m) = carrier_module(system, me).filter(|m| m != "dms") {
        // the other module's own types: read as the caller, which reads them (the carrier
        // `system` reads no type of another module)
        let prefix = format!("{m}:");
        let id = view.get("id").and_then(Value::as_str).unwrap_or("");
        if caller
            .get(id)
            .is_ok_and(|v| module_types(&v, true).iter().any(|t| t.starts_with(&prefix)))
        {
            return true;
        }
    }
    let admin = crate::module_room(system).is_ok_and(|m| caller.may(&m, &format!("create@{CHANNEL}")).unwrap_or(false));
    admin && Channel::of(view).and_then(|c| c.room).is_some_and(|r| is_dms_room(system, &r))
}

fn switch_managed() -> String {
    error(
        "dms.channel_managed",
        "this part of a channel is set by a channel admin only",
        json!({ "what": crate::einvoice::SWITCH, "hint": "einvoiceDetection decides that the content of the channel's documents is read into another module's data: a channel admin sets it at a channel made by dms, the owning module's carrier at an adopted channel" }),
    )
}

fn made_by_dms_managed() -> String {
    error(
        "dms.channel_managed",
        "a channel made by dms is deleted by the module",
        json!({ "what": "delete", "hint": "a channel made by dms goes with dms:deleteChannel, which deletes its room with it" }),
    )
}

/// Whether the hook runs for a part deleted with its whole: the kernel names the object deleted in
/// `deletedWith` (a delete by name carries no such key).
pub fn deleted_with_a_whole(params: &Value) -> bool {
    params.get("deletedWith").and_then(Value::as_str).is_some_and(|w| !w.is_empty())
}

/// `guardChannel` on `delete` of a channel deleted with its whole (`deletedWith`), in the deleter's
/// identity. The kernel checks the rights on the whole only, and runs the hook also for a part
/// the caller cannot read (a refusal then becomes its generic `delete.part_refused`), so nothing
/// is left to it. Passes the module's carriers (`carriers`), and a channel the module did not make
/// (read as `system`) for a caller with the kernel's right to delete it as a whole object (`may(id,
/// "delete")`: `*` or a type it has carried since its creation, so also the module that owns an
/// adopted channel; never a facet attached later; `false` for an object the caller cannot see).
///
/// A channel the module made ([`made_by_dms`]: its room lies directly under the module room or has
/// the kind `dms:channel`) is refused with
/// `dms.channel_managed` (it goes through `deleteChannel`, which deletes its room with it), anyone
/// else with `rights.denied`: also a channel the carrier does not find (a hidden part, which no
/// carrier reads) and a hook without the part's `id`. Any other failed read is returned.
pub fn guard_delete_with_whole(caller: &dyn Host, system: &dyn Host, carriers: &[String], params: &Value) -> Result<Value, String> {
    let me = caller.me()?;
    if carriers.contains(&me) {
        return Ok(json!({}));
    }
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    let denied = || {
        error(
            "rights.denied",
            "deleting a channel with a whole needs the right to delete the channel",
            json!({ "id": id, "hint": "a channel goes with dms:deleteChannel, or with the module that owns it; end its link to the whole first" }),
        )
    };
    if id.is_empty() {
        return Err(denied());
    }
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Err(denied()),
        Err(e) => return Err(e),
    };
    if made_by_dms(system, &view)? {
        return Err(made_by_dms_managed());
    }
    if caller.may(id, "delete")? { Ok(json!({})) } else { Err(denied()) }
}

/// Whether the channel `view` is one the module made, decided by its room alone
/// ([`dms_room_checked`]). The channel's `channelReaders` do not count: links of earlier versions
/// may stand at any channel. A channel without a room is no channel the module made; a failed read
/// of the room is an error.
fn made_by_dms(system: &dyn Host, view: &Value) -> Result<bool, String> {
    let Some(room) = Channel::of(view).and_then(|c| c.room) else {
        return Ok(false);
    };
    dms_room_checked(system, &room)
}

/// Whether `room` is a room the module made for a channel, read as `host` (a carrier that reads
/// rooms): it has the kind `dms:channel` (only the module's carrier sets that kind, so it stays
/// the module's when someone moves it), or it lies directly under the module room `dms`
/// (`createChannel`, and `createScanSource` of earlier versions). The one test of "a channel the
/// module made" for `guardChannel`, `deleteChannel`, `setChannelReaders` and the upgrade.
pub fn is_dms_room(host: &dyn Host, room: &str) -> bool {
    dms_room_checked(host, room).unwrap_or(false)
}

/// As [`is_dms_room`], but a read that fails is an error, not a "no": for decisions that would
/// destroy something on a "no".
pub fn dms_room_checked(host: &dyn Host, room: &str) -> Result<bool, String> {
    let module = crate::module_room(host)?;
    if room == module {
        return Ok(false);
    }
    let rv = host.get(room)?;
    Ok(
        attribute(&rv, ROOM, "kind").and_then(Value::as_str) == Some(crate::KIND_CHANNEL)
            || crate::view::room_parent(&rv).contains(&module),
    )
}

/// The hook `guardChannel` (phase `before`, on `create` and `update` of `dms:Channel` and on
/// `link` and `unlink` at its end `channelRoom`). Writers other than the module's carriers
/// (`carriers`, their accounts) may not
/// - change `kind`, `ingestTypes` or `ingestRooms` of a channel (an update that repeats the current
///   value passes; `system` reads it);
/// - attach `dms:Channel` to an existing object, create a channel together with any other type
///   (also the deprecated `dms:ScanSource`, which no one creates since 0.7.0-alpha.3), give a new
///   channel ingest lists, or create one of the kinds of facet types of other modules (`mailbox`);
/// - link or unlink a channel's room (`dms:Channel.channelRoom`), also for a channel the same order
///   creates.
///
/// It also guards, at the same rule for callers who cannot see the object, the links
/// `dms:Document.channel`, the deprecated `dms:Document.source` and `dms:Channel.channelReleased`
/// (at both its ends; only the module's carriers), and the delete of a channel the module made
/// (only through `deleteChannel`). The readers (`channelReaders`) are derived by the kernel from
/// the seat `readers` of the channel's room since 0.8.0: writing them is the kernel's refusal
/// (`attribute.derived`), and `setChannelReaders` holds the checks.
///
/// A link that would give an end that takes one target a second one is refused ([`one_target`]) for
/// the module's carriers. Anyone else is refused every link at these ends anyway, with the same
/// answer whether the end is taken or not (so the answer tells nothing about the object), or, left
/// to the kernel, gets the kernel's refusal (its rights check asks `write` on the holder's type,
/// which such a caller lacks).
///
/// On `delete` a channel the module made is refused for anyone but the module's carriers (it goes
/// through `deleteChannel`, which deletes its room with it); a channel deleted as a part of a whole (`deletedWith`) is never left
/// to the kernel, which checks the rights on the whole only ([`guard_delete_with_whole`]).
///
/// One exception for creates: the carrier of another module (`base:Registered` key
/// `<module>:<carrier>`, the module not `dms`) may create a new object of a type of its own
/// namespace together with `dms:Channel` (a facet type that requires it), with no other type of
/// `dms`, giving only `name`, `kind` (not `scanner`), `state`, `description` and `location`. The
/// room and the ingest lists then come through `adoptChannel`.
///
/// Refuses with `dms.channel_managed`.
pub fn guard_channel(caller: &dyn Host, system: &dyn Host, carriers: &[String], params: &Value) -> Result<Value, String> {
    let me = caller.me()?;
    if carriers.contains(&me) {
        // a second target at an end that takes one: refused for the module's carriers as well
        one_target(system, params)?;
        return Ok(json!({}));
    }
    let op = &params["op"];
    let types = op["types"].as_object();
    let values = &op["types"][CHANNEL];
    let ok = Ok(json!({}));
    let on = params.get("on").and_then(Value::as_str).unwrap_or("");
    // a before hook runs ahead of the kernel's rights check. A caller who may neither read nor
    // write the channel (`read@ns:Type`, `write@ns:Type` for that one type: a plain `write` would
    // ask for every explicit type of the object) is "blind". A blind caller who could not have
    // created the channel either (no `create@dms:Channel` in any of its rooms) is left to the
    // kernel: its rights check refuses the link or update and answers for an object the caller
    // cannot read exactly as for an unknown one (`object.not_found`, 404), so nothing tells that
    // the id is a channel. A blind caller who may create channels where the object lies is
    // refused here, without comparing any value: the kernel lets the creator of an object link
    // and update it in the same order with `create` alone, so a profile with `create@dms:Channel`
    // but neither `read` nor `write` would otherwise give its new channel a room or ingest lists.
    // An object the carrier cannot see yet counts as such a new one.
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .or_else(|| op.get("id").and_then(Value::as_str))
        .unwrap_or("");
    let reference = params.get("reference").and_then(Value::as_str).unwrap_or("");
    // the type the hook guards: a channel, or a document for its link `channel`; at the released
    // documents of a channel, the type of the end the hook runs at (`id` is the object there)
    let released_link = reference == crate::LINK_CHANNEL_RELEASED;
    let held_by_document = reference == crate::LINK_CHANNEL || reference == crate::LINK_SOURCE;
    let document_link = held_by_document || released_link;
    let guarded = if held_by_document || (released_link && params.get("type").and_then(Value::as_str) == Some(crate::DOCUMENT)) {
        crate::DOCUMENT
    } else {
        CHANNEL
    };
    let blind =
        || !caller.may(id, &format!("read@{guarded}")).unwrap_or(false) && !caller.may(id, &format!("write@{guarded}")).unwrap_or(false);
    // blind, and no creator: the kernel's own answer is the one to give
    let for_the_kernel = || {
        blind()
            && system.get(id).is_ok_and(|v| {
                !v.get("rooms")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .any(|r| caller.may(r, &format!("create@{guarded}")).unwrap_or(false))
            })
    };
    // the link of a document to its channel decides the document's room (the filing rule): only
    // the module's carriers make or end it (`import`, `upgradeStock`, `releaseFromChannel`, `returnToChannel`)
    // the released documents likewise: they decide to which channel a document may return; and
    // the deprecated `source`, from which `upgradeStock` links `channel`, is linked by no one
    if document_link {
        let end = reference.rsplit_once('.').map_or(reference, |(_, e)| e);
        return if for_the_kernel() { ok } else { Err(managed(end)) };
    }
    match on {
        // a channel the module made (its room lies directly under the module room or has the kind
        // `dms:channel`) goes with
        // deleteChannel, which deletes its room in the same order: deleted on its own, the room
        // would stay behind with its seats held
        //
        // A part deleted with its whole (`deletedWith` set: the kernel runs the delete hooks of
        // the parts it takes along) is never left to the kernel, which checks the rights on the
        // whole only: [`guard_delete_with_whole`].
        "delete" => {
            if deleted_with_a_whole(params) {
                return guard_delete_with_whole(caller, system, carriers, params);
            }
            if for_the_kernel() {
                return ok;
            }
            // a channel the carrier does not find is the kernel's to answer; any other failed read
            // refuses
            let made = match system.get(id) {
                Ok(v) => made_by_dms(system, &v)?,
                Err(e) if crate::is_not_found(&e) => false,
                Err(e) => return Err(e),
            };
            if made { Err(made_by_dms_managed()) } else { ok }
        }
        // the kernel runs the create hooks of the attached type only (and of its supertypes): an
        // attach of `dms:Channel`, or of a type that extends it, comes here. Attaching another
        // module's facet type (one that requires `dms:Channel`) to an existing channel runs no
        // hook of `dms:Channel`, so this hook cannot refuse it: `adoptChannel` refuses channels
        // the module made whatever types they carry, `releaseFromChannel` and `returnToChannel`
        // act only at adopted channels, and `deleteChannel` names such a type to the tenant
        // administrator
        "create" if op["op"] == "attach" => Err(managed("attach")),
        // a new object of another module's facet type that requires `dms:Channel` (the kernel
        // checks the requirement at the end of each order, so the channel comes in the create):
        // only that module's carrier, with a type of its own and no other type of dms, and only
        // the plain attributes; the room and the ingest lists follow through `adoptChannel`
        "create"
            if types.is_some_and(|m| m.keys().any(|t| !t.starts_with("dms:")))
                && carrier_module(system, &me).is_some_and(|m| m != "dms") =>
        {
            let module = carrier_module(system, &me).unwrap_or_default();
            let types = types.into_iter().flat_map(|m| m.keys());
            let mut own = false;
            for t in types {
                if t.split_once(':').is_some_and(|(ns, _)| ns == module) {
                    own = true;
                } else if t != CHANNEL {
                    return Err(managed(t));
                }
            }
            if !own {
                return Err(managed("types"));
            }
            if let Some(k) = values
                .as_object()
                .into_iter()
                .flat_map(|m| m.iter())
                .find(|(k, v)| !v.is_null() && !FACET_CREATE_KEYS.contains(&k.as_str()))
                .map(|(k, _)| k.clone())
            {
                return Err(managed(&k));
            }
            if values.get("kind").and_then(Value::as_str) == Some(KIND_SCANNER) {
                return Err(managed("kind"));
            }
            ok
        }
        "create" => {
            if let Some(t) = types.into_iter().flat_map(|m| m.keys()).find(|t| *t != CHANNEL) {
                return Err(managed(t));
            }
            if let Some(k) = ["ingestTypes", "ingestRooms", FORMER_ROOMS]
                .into_iter()
                .find(|k| values.get(*k).is_some_and(|v| !v.is_null()))
            {
                return Err(managed(k));
            }
            let kind = values.get("kind").and_then(Value::as_str).unwrap_or("");
            if crate::source::OWNED_KINDS.contains(&kind) {
                return Err(managed("kind"));
            }
            ok
        }
        "update" => {
            // the switch of e-invoices decides that the content of the channel's documents is
            // copied into another module's data: a channel admin at a channel the module made,
            // or the carrier of the module that owns an adopted channel
            if let Some(want) = values.get(crate::einvoice::SWITCH) {
                if blind() {
                    if !for_the_kernel() {
                        return Err(switch_managed());
                    }
                } else {
                    let current = system.get(id).ok();
                    let now = current
                        .as_ref()
                        .and_then(|v| attribute(v, CHANNEL, crate::einvoice::SWITCH))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let same = (now.as_bool() == Some(true)) == (want.as_bool() == Some(true));
                    if !same && !may_switch(caller, system, &me, current.as_ref()) {
                        return Err(switch_managed());
                    }
                }
            }
            let given: Vec<&str> = MANAGED.into_iter().filter(|k| values.get(*k).is_some()).collect();
            if given.is_empty() {
                return ok;
            }
            if blind() {
                return if for_the_kernel() { ok } else { Err(managed(given[0])) };
            }
            // read only when the update carries a managed attribute
            let current = system.get(id).ok();
            let now = |k: &str| {
                current
                    .as_ref()
                    .and_then(|v| attribute(v, CHANNEL, k))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            match given.into_iter().find(|k| values[*k] != now(k)) {
                Some(k) => Err(managed(k)),
                None => ok,
            }
        }
        "link" | "unlink" if reference == LINK_CHANNEL_ROOM => {
            if for_the_kernel() {
                ok
            } else {
                Err(managed(END_CHANNEL_ROOM))
            }
        }
        _ => ok,
    }
}

/// What the upgrade hook did, carried from section to section.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Adopted {
    /// Scan sources that got `dms:Channel`.
    pub attached: u64,
    /// Scan sources that were channels already.
    pub present: u64,
    /// Frozen scan sources, left as they are (a frozen object takes no new type).
    pub frozen: u64,
    /// The first [`MAX_FROZEN_IDS`] of them.
    pub frozen_ids: Vec<String>,
    /// Scan sources without a room: channels without a room, which take no documents.
    pub without_room: u64,
    /// Scan sources in a protected room, passed over (since 0.8.0-alpha.4): `upgradeStock` makes
    /// them channels once the protection is lifted.
    pub protected: u64,
}

impl Adopted {
    fn to_json(&self) -> Value {
        let mut out = json!({
            "attached": self.attached, "present": self.present, "frozen": self.frozen,
            "frozenIds": self.frozen_ids, "withoutRoom": self.without_room,
        });
        if self.protected > 0 {
            out["protected"] = json!(self.protected);
        }
        out
    }
    fn from_json(v: &Value) -> Adopted {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Adopted {
            attached: n("attached"),
            present: n("present"),
            frozen: n("frozen"),
            frozen_ids: v
                .get("frozenIds")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default(),
            without_room: n("withoutRoom"),
            protected: n("protected"),
        }
    }
}

/// What the upgrade hook did with the kinds of the channels' rooms.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Kinds {
    /// Rooms that got the kind `dms:channel`.
    pub set: u64,
    /// Rooms that had it already.
    pub present: u64,
    /// Rooms of channels left without it: a room of another module (an adopted channel) or one
    /// with another kind.
    pub skipped: u64,
    /// Rooms of channels passed over because a protection stands in the way (since
    /// 0.8.0-alpha.4): the room, or the channel, lies in a protected room. Only a lifecycle hook
    /// gives a room its kind, so such a room gets it at the module's next activation or update.
    pub protected: u64,
}

impl Kinds {
    fn to_json(&self) -> Value {
        let mut out = json!({ "set": self.set, "present": self.present, "skipped": self.skipped });
        if self.protected > 0 {
            out["protected"] = json!(self.protected);
        }
        out
    }
    fn from_json(v: &Value) -> Kinds {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Kinds {
            set: n("set"),
            present: n("present"),
            skipped: n("skipped"),
            protected: n("protected"),
        }
    }
}

/// The lifecycle hook `upgradeChannels` (`activate` and `upgrade`), in three phases.
///
/// 1. As the carrier `system`: every scan source becomes a channel of kind `scanner` with the same
///    id, its name, location, description and room copied; frozen scan sources are left and
///    reported. Idempotent: a scan source that is a channel already is passed over.
/// 2. `kinds` (since 0.8.0): the room of every channel the module made (directly under the module
///    room, linked at `channelRoom`, not frozen) gets the kind `dms:channel`, once, as the carrier
///    `rooms`; the kernel lets only the module's carrier set it, and only in this hook. Rooms with
///    a kind are passed over, and so are the rooms of adopted channels (another module's), frozen
///    rooms and those of frozen scan sources, which never became channels. The readers the
///    channel's `channelReaders` named up to 0.7 (read before the kind is set: the kernel then
///    writes the reference from the seat and ends the earlier links), and the former list
///    `readers` of a scan source of an earlier version, are not seated: a link or a list entry
///    granted nothing under 0.7, only an assignment did. Those that hold no reader assignment of
///    their own at the room (as phase 3 converts it) are named in the answer (`named`,
///    `namedHolders`) for an administrator; the former list is unlinked as the carrier `system`.
/// 3. `readers` (since 0.8.0): every live assignment of `dms:channelReader` (made by the module or
///    by a person) or, on an update from a version before 0.7.0-alpha.12, of `dms:sourceReader`
///    (made by the module or by a person; the profile has had no rights since) at the one room of
///    a channel the module made: its holder is seated, then the assignment ends
///    ([`crate::seats::former_assignments`]); the holder holds the seat before its former
///    assignment ends, so no reader loses access in between.
///
/// The update keeps who reads: nobody loses reading through the seat, nobody gains it there. A
/// `dms:sourceReader` outside a channel's room (on an update from before 0.7.0-alpha.12) becomes
/// a `dms:reader` at its room, whose rights differ from those the old profile had in the version
/// the update comes from ([`crate::seats::former_assignments`]). A live
/// `dms:channelReader` at a channel's room keeps its rights, so converting it keeps who reads
/// whenever the hook runs: on every activation and on every update to a higher version (also one
/// that follows an update that stopped before it was done; the kernel does not run the hook for a
/// sync of the same version). `dms:sourceReader` is converted only from before 0.7.0-alpha.12
/// (`from`), the last versions in which it granted reading.
///
/// Works in sections: the scan sources in pages of [`PAGE`], channels and assignments in pages of
/// [`UPGRADE_PAGE`]; where the host has a clock, a section of phase 2 or 3 also ends once
/// [`crate::upgrade::SECTION_MILLIS`] have passed, after the channel or assignment it handled
/// last. `{more, state}` hands on to the next order, `state` carries the phase, the position and
/// the counts. Safe to run again: rooms with the kind are passed over in phase 2, converted
/// assignments are gone in phase 3, and seating a holder seated already writes nothing.
///
/// Protected rooms (since 0.8.0-alpha.4): before each write the hook asks whether the room it
/// writes in is protected ([`crate::protection`]), and passes over what lies in one, counting it
/// (`channels.protected`, `kinds.protected`, `readers.protected`). It never fails for a
/// protection: a failed lifecycle hook leaves the module waiting for its update, and the kernel
/// refuses every such write until an administrator lifts the protection. What it passed over is
/// caught up by `upgradeStock` once the protection is lifted ([`catch_up`]); the kind of a room,
/// which only a lifecycle hook may set, at the next activation or update. The hook does not lift
/// a protection itself: the kernel advises that only for protections the module set, and the
/// module sets none.
pub fn upgrade_channels(system: &dyn Host, rooms: &dyn Host, readers: &dyn Host, params: &Value) -> Result<Value, String> {
    let state = params.get("state").filter(|v| v.is_object());
    let mut done = state.and_then(|s| s.get("channels")).map(Adopted::from_json).unwrap_or_default();
    let mut kinds = state.and_then(|s| s.get("kinds")).map(Kinds::from_json).unwrap_or_default();
    let mut former = state
        .and_then(|s| s.get("readers"))
        .map(crate::seats::Former::from_json)
        .unwrap_or_default();
    let after = state.and_then(|s| s.get("after")).and_then(Value::as_str);
    let phase = state.and_then(|s| s.get("phase")).and_then(Value::as_str).unwrap_or("");
    let sources = converts_source_readers(params);
    // the section's time, where the host has a clock: a section that handled a channel or an
    // assignment ends with `more` once it is up, handing on the last one handled as `after`
    let began = system.millis();
    let late = || {
        began.is_some_and(|b| {
            system
                .millis()
                .is_some_and(|n| n.saturating_sub(b) >= crate::upgrade::SECTION_MILLIS)
        })
    };
    let counts = |done: &Adopted, kinds: &Kinds, former: &crate::seats::Former| json!({ "channels": done.to_json(), "kinds": kinds.to_json(), "readers": former.to_json() });
    let mut q = json!({ "limit": PAGE });
    if let Some(a) = after {
        q["after"] = json!(a);
    }
    if phase.is_empty() {
        let page = system.query(SCAN_SOURCE, &q)?;
        for id in &page_ids(&page) {
            let Ok(view) = system.get(id) else { continue };
            if has_type(&view, CHANNEL) {
                done.present += 1;
                continue;
            }
            if is_frozen(&view) {
                done.frozen += 1;
                if done.frozen_ids.len() < MAX_FROZEN_IDS {
                    done.frozen_ids.push(id.clone());
                }
                continue;
            }
            // a scan source in a protected room takes no new type: passed over, never failing the
            // hook (which would hold the module back); `upgradeStock` makes it a channel once the
            // protection is lifted
            if crate::protection::first_protected(&[system, rooms], &crate::view::rooms_of(&view))?.is_some() {
                done.protected += 1;
                continue;
            }
            let (ops, linked_room) = scan_source_ops(system, id, &view)?;
            system.order(&json!(ops)).map_err(|e| naming(e, id))?;
            done.attached += 1;
            if !linked_room {
                done.without_room += 1;
            }
        }
        if let Some(n) = page.get("next").and_then(Value::as_str) {
            let mut out = counts(&done, &kinds, &former);
            out["more"] = json!(true);
            out["state"] = json!({ "after": n, "channels": done.to_json() });
            return Ok(out);
        }
    }
    if phase.is_empty() || phase == "kinds" {
        let mut q = json!({ "limit": UPGRADE_PAGE });
        if let Some(a) = after.filter(|_| phase == "kinds") {
            q["after"] = json!(a);
        }
        let page = system.query(CHANNEL, &q)?;
        let ids = page_ids(&page);
        let mut stopped: Option<String> = None;
        for (i, id) in ids.iter().enumerate() {
            if i > 0 && late() {
                stopped = Some(ids[i - 1].clone());
                break;
            }
            let Ok(view) = system.get(id) else { continue };
            let Some(room) = Channel::of(&view).and_then(|c| c.room) else {
                continue;
            };
            if !is_dms_room(rooms, &room) {
                kinds.skipped += 1;
                continue;
            }
            let rv = rooms.get(&room)?;
            match attribute(&rv, ROOM, "kind").and_then(Value::as_str).filter(|k| !k.is_empty()) {
                Some(KIND_CHANNEL) => {
                    kinds.present += 1;
                    // a former list of a scan source left from an earlier run: noted and unlinked,
                    // unless the channel lies in a protected room (the list grants nothing; the
                    // next run unlinks it)
                    let list = crate::seats::former_list(system, id, &view)?;
                    crate::seats::note_named(readers, &room, &list, sources, &mut former)?;
                    if !list.is_empty() && crate::protection::first_protected(&[system, rooms], &crate::view::rooms_of(&view))?.is_some() {
                        kinds.protected += 1;
                        continue;
                    }
                    unlink_former_list(system, id, &room, &list)?;
                }
                Some(_) => kinds.skipped += 1,
                // a frozen room keeps its data: no kind, so no seat either
                None if is_frozen(&rv) => kinds.skipped += 1,
                // the room or the channel protected: no kind now (only a lifecycle hook gives
                // one), never a failed hook; the readers of the channel keep their assignments
                None if crate::protection::protected_by(&[rooms, system], &room)?.is_some()
                    || crate::protection::first_protected(&[system, rooms], &crate::view::rooms_of(&view))?.is_some() =>
                {
                    kinds.protected += 1
                }
                None => {
                    // read before the kind is set: the kernel then writes `channelReaders` from the
                    // seat
                    let list = crate::seats::former_list(system, id, &view)?;
                    let named = crate::seats::named_readers(system, id, &view, &list)?;
                    // a link or a list entry alone granted nothing under 0.7: only holders of an
                    // assignment read, and the readers phase seats them; the others are named
                    crate::seats::note_named(readers, &room, &named, sources, &mut former)?;
                    rooms
                        .order(&json!([{ "op": "update", "id": room, "types": { ROOM: { "kind": KIND_CHANNEL } } }]))
                        .map_err(|e| naming_room(e, &room))?;
                    kinds.set += 1;
                    unlink_former_list(system, id, &room, &list)?;
                }
            }
        }
        if let Some(n) = stopped.or_else(|| page.get("next").and_then(Value::as_str).map(String::from)) {
            let mut out = counts(&done, &kinds, &former);
            out["more"] = json!(true);
            out["state"] =
                json!({ "phase": "kinds", "after": n, "channels": done.to_json(), "kinds": kinds.to_json(), "readers": former.to_json() });
            return Ok(out);
        }
    }
    let after = if phase == "readers" { after } else { None };
    let next = crate::seats::former_section(system, readers, after, UPGRADE_PAGE, &late, sources, true, &mut former)?;
    let mut out = counts(&done, &kinds, &former);
    if let Some(n) = next {
        out["more"] = json!(true);
        out["state"] =
            json!({ "phase": "readers", "after": n, "channels": done.to_json(), "kinds": kinds.to_json(), "readers": former.to_json() });
    }
    Ok(out)
}

/// What `upgradeStock` caught up of the update ([`catch_up`]).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CatchUp {
    /// Scan sources made channels.
    pub channels: u64,
    /// Scan sources still in a protected room.
    pub protected: u64,
    /// The readers phase.
    pub readers: crate::seats::Former,
    /// The time ran out before the end: the next run goes on.
    pub more: bool,
}

impl CatchUp {
    /// Whether it wrote anything.
    pub fn wrote(&self) -> bool {
        let r = &self.readers;
        self.channels > 0 || r.seated > 0 || r.ended > 0 || r.converted > 0
    }
    /// Whether there is anything to say.
    pub fn is_empty(&self) -> bool {
        !self.wrote() && self.protected == 0 && self.readers.protected == 0 && !self.more
    }
    pub fn to_json(&self) -> Value {
        let mut out = json!({ "channels": self.channels, "protected": self.protected, "readers": self.readers.to_json() });
        if self.more {
            out["more"] = json!(true);
        }
        out
    }
}

/// What the lifecycle hook passed over because a protection stood in the way, caught up in a run
/// of `upgradeStock` (at its start) once the protection is lifted; idempotent, as the hook.
///
/// * Scan sources that are no channels yet become channels (phase 1 of [`upgrade_channels`]), as
///   the carrier `system`; one still in a protected room is counted (`protected`).
/// * The readers phase runs as in the hook ([`crate::seats::former_section`]), with the carrier
///   `readers`: the assignments of `dms:channelReader` at a channel's room with the kind are
///   seated and end, and the assignments of `dms:sourceReader` the hook recorded are converted;
///   the marks of recorded assignments that are gone go. Without `readers` this part is left out.
/// * The kind of a channel's room is not caught up: only a lifecycle hook gives a room its kind,
///   so such a room gets it at the module's next activation or update.
///
/// No record is needed for the first two: the state tells what is left (a scan source without
/// `dms:Channel`, a live reader assignment); only the decision to convert `dms:sourceReader`
/// depends on the version the update came from, and the hook records it (see
/// [`crate::seats::Deferred`]). Stops after the page in hand once `late` says the time is up
/// (`more`); the next run starts over and passes over what is done.
pub fn catch_up(system: &dyn Host, readers: Option<&dyn Host>, late: &dyn Fn() -> bool) -> Result<CatchUp, String> {
    let mut out = CatchUp::default();
    let mut after: Option<String> = None;
    loop {
        let mut q = json!({ "limit": PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(SCAN_SOURCE, &q)?;
        for item in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            // a page that shows the types spares the read of every channel
            if item.get("types").is_some() && (has_type(item, CHANNEL) || is_frozen(item)) {
                continue;
            }
            let view = match system.get(id) {
                Ok(v) => v,
                Err(e) if crate::is_not_found(&e) => continue,
                Err(e) => return Err(e),
            };
            if has_type(&view, CHANNEL) || is_frozen(&view) {
                continue;
            }
            if crate::protection::first_protected(&[system], &crate::view::rooms_of(&view))?.is_some() {
                out.protected += 1;
                continue;
            }
            let (ops, _) = scan_source_ops(system, id, &view)?;
            system.order(&json!(ops)).map_err(|e| naming(e, id))?;
            out.channels += 1;
        }
        match page.get("next").and_then(Value::as_str) {
            Some(_) if late() => {
                out.more = true;
                return Ok(out);
            }
            Some(n) => after = Some(n.to_string()),
            None => break,
        }
    }
    let Some(readers) = readers else {
        return Ok(out);
    };
    // the marks of assignments gone since: nothing left to convert
    let marks = crate::seats::deferred_marks(system)?;
    let mut gone = vec![];
    for a in marks.keys() {
        match readers.get(a) {
            Ok(_) => {}
            Err(e) if crate::is_not_found(&e) => gone.push(a.clone()),
            Err(e) => return Err(e),
        }
    }
    crate::seats::settle_deferred(system, &marks, &gone)?;
    let mut after: Option<String> = None;
    loop {
        let next = crate::seats::former_section(
            system,
            readers,
            after.as_deref(),
            UPGRADE_PAGE,
            late,
            false,
            false,
            &mut out.readers,
        )?;
        match next {
            Some(_) if late() => {
                out.more = true;
                return Ok(out);
            }
            Some(n) => after = Some(n),
            None => return Ok(out),
        }
    }
}

/// Unlinks the former list `list` of a scan source of an earlier version (channel `id`), in one
/// order of the carrier `system`; a refusal names the room.
fn unlink_former_list(system: &dyn Host, id: &str, room: &str, list: &[String]) -> Result<(), String> {
    if list.is_empty() {
        return Ok(());
    }
    let ops: Vec<Value> = list
        .iter()
        .map(|r| json!({ "op": "unlink", "id": id, "end": crate::END_READERS, "target": r }))
        .collect();
    system.order(&Value::Array(ops)).map_err(|e| naming_seat(e, room))?;
    Ok(())
}

/// Whether this run of `upgradeChannels` converts the assignments of
/// `dms:sourceReader`: only an update from a version before 0.7.0-alpha.12 (`from`), the last in
/// which the profile granted reading. An activation, an update without a recorded version or with
/// one that does not parse, and a run without `on` leave them (counted as `left`): converting them
/// would let their holders gain reading they did not have.
fn converts_source_readers(params: &Value) -> bool {
    params.get("on").and_then(Value::as_str) == Some("upgrade")
        && params.get("from").and_then(Value::as_str).is_some_and(version_below_0_7_alpha_12)
}

/// Whether `version` (`major.minor.patch[-pre]`) lies before 0.7.0-alpha.12; a version that does
/// not parse does not.
fn version_below_0_7_alpha_12(version: &str) -> bool {
    let (core, pre) = match version.split('+').next().unwrap_or("").split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (version.split('+').next().unwrap_or(""), None),
    };
    let n: Vec<Option<u64>> = core.split('.').map(|x| x.parse::<u64>().ok()).collect();
    let [Some(major), Some(minor), Some(patch)] = n[..] else {
        return false;
    };
    match (major, minor, patch).cmp(&(0, 7, 0)) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        // 0.7.0: only its alpha releases before 12 (a beta, a release candidate or 0.7.0 itself
        // come later)
        std::cmp::Ordering::Equal => pre
            .and_then(|p| p.strip_prefix("alpha."))
            .and_then(|n| n.split('.').next())
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|n| n < 12),
    }
}

/// A refusal of the kernel while seating the readers of a channel's room, with the room named.
fn naming_seat(e: String, room: &str) -> String {
    let mut v: Value = serde_json::from_str(&e).unwrap_or_else(|_| json!({ "error_id": "dms.upgrade_object_failed", "description": e }));
    let hint = "the readers of earlier versions could not be seated at the seat readers of the channel's room; an administrator ends the assignment of dms:channelReader of the holder the kernel names (or seats the holders with dms:setChannelReaders), then the module is updated again";
    if !v["params"].is_object() {
        v["params"] = json!({});
    }
    if let Some(p) = v["params"].as_object_mut() {
        p.insert("room".into(), json!(room));
        p.insert("hint".into(), json!(hint));
    }
    v["hint"] = json!(hint);
    v.to_string()
}

/// The ids of a page of a query.
fn page_ids(page: &Value) -> Vec<String> {
    page.get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
        .collect()
}

/// A refusal of the kernel while giving the room of a channel its kind, with the room named.
fn naming_room(e: String, room: &str) -> String {
    let mut v: Value = serde_json::from_str(&e).unwrap_or_else(|_| json!({ "error_id": "dms.upgrade_object_failed", "description": e }));
    let hint = "the room of the channel could not get the kind dms:channel; an administrator looks at the room (does it lie directly under the module room dms?), then the module is updated again";
    if !v["params"].is_object() {
        v["params"] = json!({});
    }
    // the room as a parameter of the refusal (named so, not read as the room of an object)
    if let Some(p) = v["params"].as_object_mut() {
        p.insert("room".into(), json!(room));
        p.insert("hint".into(), json!(hint));
    }
    v["hint"] = json!(hint);
    v.to_string()
}

/// A refusal of the kernel while making the scan source `id` a channel, with the id named, so that
/// an administrator finds the object that holds the module's upgrade back.
fn naming(e: String, id: &str) -> String {
    let mut v: Value = serde_json::from_str(&e).unwrap_or_else(|_| json!({ "error_id": "dms.upgrade_object_failed", "description": e }));
    let hint = "the scan source could not become a channel; fix or delete it (create a new channel with dms:createChannel for its scanner), then activate the module again";
    if !v["params"].is_object() {
        v["params"] = json!({});
    }
    v["params"]["id"] = json!(id);
    v["params"]["hint"] = json!(hint);
    v["hint"] = json!(hint);
    v.to_string()
}

/// The operations that make the scan source `id` a channel: attach `dms:Channel` with the values
/// of the scan source, then its room and readers as the channel's; and whether the room is linked.
/// An empty name counts as missing (the id stands in); a room whose end `channel` names another
/// channel already is not linked (the channel then has no room and takes no documents).
pub fn scan_source_ops(system: &dyn Host, id: &str, view: &Value) -> Result<(Vec<Value>, bool), String> {
    let mut values = Map::new();
    let name = attribute(view, SCAN_SOURCE, "name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(id);
    values.insert("name".into(), json!(name));
    values.insert("kind".into(), json!(KIND_SCANNER));
    values.insert("state".into(), json!(STATE_ACTIVE));
    for f in ["location", "description"] {
        if let Some(v) = attribute(view, SCAN_SOURCE, f) {
            values.insert(f.into(), v.clone());
        }
    }
    let mut ops = vec![crate::declared::attach(id, CHANNEL, Value::Object(values))];
    let mut linked = false;
    if let Some(room) = crate::view::sole(view, END_ROOM) {
        let taken = system
            .get(&room)
            .is_ok_and(|r| channels_at(system, &room, &r).iter().any(|c| c != id));
        if !taken {
            ops.push(json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room }));
            linked = true;
        }
    }
    Ok((ops, linked))
}
