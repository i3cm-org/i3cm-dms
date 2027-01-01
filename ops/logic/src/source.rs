//! `createChannel {name, kind, parent?, location?, description?, einvoiceDetection?} -> {id, room}`
//!
//! Three steps, all in the one order of the call. As the carrier `rooms`: a room for the channel
//! under `dms`, of kind `dms:channel` (its seats `readers` and `einvoice`), linked to its parent. In the caller's identity: the channel, created directly in
//! that room, active. As the carrier `system`: the link from the channel to its room. The link is a
//! datum of the channel, so it needs the right to create or write channels, and it reads the room;
//! the caller may not read rooms and `rooms` does not write channels, while `system` does both. The
//! room of a channel always lies directly under `dms`: `parent` is taken only when it is the module
//! room (`dms.bad_parent` otherwise), since rights act downwards (the readers of a channel above
//! would read the documents of one below) and the carrier creates rooms only there.
//!
//! A scanner is a channel of kind `scanner` like any other (since 0.7.0-alpha.3; the former
//! operation `createScanSource` is gone). `createChannel` takes no readers; a channel admin seats
//! them afterwards with `setChannelReaders` (the seat `recipients` of the room).
//!
//! `deleteChannel {id}` -> `{id, room}` deletes a channel the module made (also a scan source of an
//! earlier version, which is a channel with the same id) with its room in one order; the seats of
//! the room end with it. A channel adopted from another module is its module's.

use serde_json::{Map, Value, json};

use crate::channel::{STATE_ACTIVE, valid_kind};

/// Kinds of channels that carry a facet type of another module (a mail module's mailbox).
pub const OWNED_KINDS: [&str; 1] = ["mailbox"];
use crate::view::{all_ends, has_type, is_frozen, listed};
use crate::{
    CHANNEL, Host, KIND_CHANNEL, LINK_CHANNEL_ROOM, LINK_PARENT, ROOM, SCAN_SOURCE, bad_param, created, error, module_room, opt_str,
    required,
};

/// The end of a scan source at the documents that came from it (`dms:Document.source`).
pub const END_IMPORTS: &str = "imports";
/// The end of a channel at the documents that arrived through it (`dms:Document.channel`).
pub const END_ARRIVALS: &str = "arrivals";

pub fn create_channel(caller: &dyn Host, rooms: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    if params.get("readers").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "readers",
            "createChannel takes no readers",
            "create the channel, then seat its readers with dms:setChannelReaders",
        ));
    }
    let kind = required(params, "kind", "give the kind of the channel, e.g. folder or upload")?;
    if !valid_kind(kind) {
        return Err(bad_param(
            "kind",
            "not the form of a kind",
            "give lowercase letters, digits and -, at most 32 characters",
        ));
    }
    // kinds whose channels carry a facet type: a channel of such a kind without the facet would
    // be one that its module does not know
    if OWNED_KINDS.contains(&kind) {
        return Err(bad_param(
            "kind",
            "this kind belongs to a type of its own",
            "create a mailbox in the mail module; other kinds (scanner, folder, upload, …) here",
        ));
    }
    let name = required(params, "name", "give a display name for the channel")?;
    let parent_param = opt_str(params, "parent")?;
    let location = opt_str(params, "location")?;
    let description = opt_str(params, "description")?;
    if location.is_some_and(has_credentials) {
        return Err(bad_param(
            "location",
            "the location contains credentials",
            "give the path or device without user and password; credentials belong to the importer's configuration",
        ));
    }
    // the reading of e-invoices in the channel's documents: off unless given as true
    let einvoice = match params.get(crate::einvoice::SWITCH) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                crate::einvoice::SWITCH,
                "expected true or false",
                "give true to have the channel's documents read for e-invoices, or leave it out",
            ));
        }
    };
    let module = module_room(rooms)?;
    if let Some(p) = parent_param
        && p != module
    {
        return Err(error(
            "dms.bad_parent",
            "the room of a channel lies directly under the module room",
            json!({ "parent": p, "hint": "leave out parent, or give the id of the module room dms" }),
        ));
    }
    let parent = module.as_str();

    // local names unique in the order: another module's code may create two channels in one
    let room_ref = crate::local_ref(rooms, "dms-source-room", &[name]);
    let source_ref = crate::local_ref(caller, "dms-source", &[name]);
    let room_ops = json!([
        { "op": "create", "ref": room_ref, "room": parent, "types": { ROOM: { "name": name, "kind": KIND_CHANNEL } } },
        { "op": "link", "reference": LINK_PARENT, "from": room_ref, "to": parent },
    ]);
    let room = created(&rooms.order(&room_ops)?, &room_ref)?;

    let mut channel = Map::new();
    channel.insert("name".into(), json!(name));
    if let Some(l) = location {
        channel.insert("location".into(), json!(l));
    }
    if let Some(d) = description {
        channel.insert("description".into(), json!(d));
    }
    channel.insert("kind".into(), json!(kind));
    channel.insert("state".into(), json!(STATE_ACTIVE));
    if einvoice {
        channel.insert(crate::einvoice::SWITCH.into(), json!(true));
    }
    let mut types = Map::new();
    types.insert(CHANNEL.into(), Value::Object(channel));
    let ops = vec![json!({ "op": "create", "ref": source_ref, "room": room, "types": types })];
    let id = created(&caller.order(&Value::Array(ops))?, &source_ref)?;

    // the room as `system`; readers come later, seated by a channel admin through setChannelReaders
    let links = vec![json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room })];
    system.order(&Value::Array(links))?;
    Ok(json!({ "id": id, "room": room }))
}

/// `scheme://user:password@host/…` or `user@host:…`: an authority with a user part.
fn has_credentials(location: &str) -> bool {
    let rest = location.split_once("://").map_or(location, |(_, r)| r);
    let authority = rest.split(['/', '\\']).next().unwrap_or("");
    authority.contains('@')
}

/// `deleteChannel {id} -> {id, room}`: deletes a channel the module made (also a scan
/// source of an earlier version, one object with its channel; not an adopted channel) with its
/// room, in one order as the carrier `system`, after the checks:
///
/// 1. the caller reads the channel (`object.not_found`, as the kernel answers for an object the
///    caller cannot see, otherwise), may write it and is a channel admin (`create@dms:Channel` at
///    the module room; `rights.denied`);
/// 2. a channel whose room the module made (an adopted channel is its module's; a channel without
///    a room was not made by `createChannel`: `dms.bad_params`, except a scan source of an earlier
///    version without `channelRoom`, whose own `room` counts as below); not frozen
///    (`object.frozen`);
/// 3. no type of another module attached to it (`dms.channel_foreign_type`, 409, naming the type,
///    as the caller or the carrier reads it, or as the kernel's refusal of the order names it): the
///    kernel asks `delete` on every explicit type both to delete an object and to detach a type,
///    and the carrier holds that right on no type of another module;
/// 4. no document came from it or arrived through it (`source`, `channel`): `dms.source_in_use`
///    with the count, to be filed or deleted first. Anything else left in its room makes the
///    kernel refuse the deletion of the room, and with it the whole order;
/// 5. no live reference of another object points at the channel or its room (asked of the kernel
///    as the carrier, [`crate::blocked`]): `dms.referenced` (409) with `count`, the number of
///    referencing objects the caller may read, and `moreHidden: true` when the carrier saw more;
///    never their ids. When the kernel refuses the question (the room is not empty, …), the order
///    goes as before and the kernel decides.
///
/// A task part that is not the module's (another role, or none), or the module's with a `parent`,
/// subtasks or a `recurrence`, is refused (`dms.foreign_task`): whoever attached it takes it off.
///
/// The order detaches the module's own task of a channel with a fault (with it go the marks `tasks`
/// 0.8 puts on an open task, which the carrier may not delete), then deletes the channel and its
/// room; the seats of the room and their memberships end with the room. Assignments, groups and
/// memberships at the room do not stop its deletion (the kernel does not count them as objects
/// left in the room) and end with it. Before that, in the same order, the module's own assignments
/// of `dms:channelReader` and `dms:sourceReader` at the room that the upgrade to 0.8 kept are ended
/// as the carrier `readers` ([`crate::seats::module_assignments_at`]), so that none outlives its
/// channel. The room of a
/// scan source without `channelRoom` is taken from its `room` only when that room names this
/// source at `scanSource` and no channel links it.
pub fn delete_channel(caller: &dyn Host, system: &dyn Host, readers: &dyn Host, params: &Value) -> Result<Value, String> {
    let what = "channel";
    let id = required(params, "id", "give the id of the channel")?;
    let not_found = || crate::not_found(id);
    let Ok(seen) = caller.get(id) else {
        return Err(not_found());
    };
    let view = system.get(id).map_err(|_| not_found())?;
    let admin = module_room(system).is_ok_and(|m| caller.may(&m, &format!("create@{CHANNEL}")).unwrap_or(false));
    let denied = || {
        error(
            "rights.denied",
            "deleting a channel needs the right to write it and the profile dms:channelAdmin",
            json!({ "id": id, "hint": "use an account with the profile dms:channelAdmin" }),
        )
    };
    // a refusal that a protection stands behind is the kernel's `room.protected`
    // ([`crate::protection`]): the channel's room, which goes with the channel (a protection of
    // the module room above it takes the channel administrator's right there), or every room the
    // channel lies in (the kernel deletes it through any unprotected one)
    let room_protected = |denied: String| {
        let rooms: Vec<String> = crate::channel::Channel::of(&view).and_then(|c| c.room).into_iter().collect();
        crate::protection::or_protected(&[caller, system], &rooms, "delete", denied)
    };
    if !admin {
        return Err(room_protected(denied()));
    }
    // `write@dms:Channel` only of an object that carries the type: the kernel answers `false` for
    // any other, so an object that is no channel is said so first (the caller reads it)
    let Some(channel) = crate::channel::Channel::of(&view) else {
        return Err(bad_param("id", "not a channel", "give the id of a channel"));
    };
    if !caller.may(id, &format!("write@{CHANNEL}"))? {
        return Err(crate::protection::or_all_protected(
            &[caller, system],
            &crate::view::rooms_of(&view),
            "delete",
            denied(),
        ));
    }
    // a scan source of an earlier version whose room another channel took has no `channelRoom`:
    // its own `room`, when that room names it and no channel links it
    let is_source = has_type(&view, SCAN_SOURCE);
    let own_room = || {
        crate::view::sole(&view, crate::END_ROOM).filter(|r| {
            crate::channel::is_dms_room(system, r)
                && system.get(r).is_ok_and(|rv| {
                    listed(&rv, crate::END_SCAN_SOURCE).iter().any(|s| s == id) && crate::channel::channels_at(system, r, &rv).is_empty()
                })
        })
    };
    // a channel without a room was not made by createChannel: deleteChannel has no room to take
    if channel.room.is_none() && !is_source {
        return Err(bad_param(
            "id",
            "a channel without a room made by dms",
            "deleteChannel takes channels made by createChannel; this one has no room and so no readers: whoever may delete channels deletes it directly",
        ));
    }
    // adopted channels lie in rooms of other modules (the carrier cannot see their module's type)
    if channel.room.as_deref().is_some_and(|r| !crate::channel::is_dms_room(system, r)) {
        return Err(bad_param(
            "id",
            "a channel adopted from another module",
            "the module that owns the object deletes it (its channel first, then its room)",
        ));
    }
    if is_frozen(&view) {
        return Err(error("object.frozen", &format!("the {what} is frozen"), json!({ "id": id })));
    }
    // a task part of someone else (another role, or none) would go with the channel: refused; the
    // module's own task of a failing channel goes with it, detached in the same order before the
    // delete (from `tasks` 0.8 an open task carries marks the carrier may not delete)
    if matches!(
        crate::task::held(&view, crate::task::ROLE_INTAKE),
        crate::task::Held::Foreign | crate::task::Held::Blocked
    ) {
        return Err(error(
            "dms.foreign_task",
            &format!("the {what} carries a task that is not the module's"),
            json!({ "id": id, "hint": "whoever attached the task takes it off (detach tasks:Task), then delete the channel" }),
        ));
    }
    // a type of another module attached to the channel: the carrier may neither delete the object
    // nor detach that type (the kernel asks `delete` on every explicit type for both), so the order
    // would fail with a bare refusal. Named here, as the caller or the carrier reads it
    if let Some(t) = attached_type(&seen).or_else(|| attached_type(&view)) {
        return Err(foreign_on_channel(id, &t));
    }
    let documents = all_ends(system, id, &view, END_IMPORTS)?.len() + all_ends(system, id, &view, END_ARRIVALS)?.len();
    if documents > 0 {
        return Err(error(
            "dms.source_in_use",
            &format!("documents still come from this {what}"),
            json!({ "id": id, "documents": documents, "hint": format!("file the documents into another room or delete them, then delete the {what}") }),
        ));
    }
    let room = channel.room.clone().or_else(own_room);
    // live references to the channel or its room would make the kernel refuse the whole order:
    // asked first, and answered as the module's error with their number
    let asked: Vec<String> = std::iter::once(id.to_string()).chain(room.clone()).collect();
    if let Some(references) = crate::blocked::referrers(caller, system, &asked)? {
        return Err(crate::blocked::referenced_error(
            id,
            &references,
            "live objects still point at the channel or its room (a task that concerns it, for example): whoever holds such a reference ends it, then delete the channel again",
        ));
    }
    let mut ops: Vec<Value> = crate::task::before_delete(id, &view);
    // a type neither identity reads (the kernel shows a type only to its readers): the kernel's
    // refusal names it, but only a refusal of the channel's own delete (the kernel names the
    // operation that failed, `op_index`) is about the channel's types
    let at = ops.len();
    ops.push(json!({ "op": "delete", "id": id }));
    if let Some(r) = &room {
        // the room too, read first: a task part someone attached to it goes before its delete
        ops.extend(crate::task::read_delete_ops(system, r)?);
    }
    // the reader assignments of 0.7 the upgrade kept at the room end first, in the same open order
    // (a refusal of the delete below aborts them too)
    if let Some(r) = &room {
        let kept = crate::seats::module_assignments_at(readers, r)?;
        if !kept.is_empty() {
            readers.order(&Value::Array(kept.iter().map(|a| json!({ "op": "delete", "id": a })).collect()))?;
        }
    }
    system
        .order(&Value::Array(ops))
        .map_err(|e| denied_type(&e, at).map_or(e, |t| foreign_on_channel(id, &t)))?;
    Ok(json!({ "id": id, "room": room }))
}

/// An explicit type of the view outside `dms` and the base, not the task part or its marks (a task
/// is handled on its own): a type another module attached to a channel.
fn attached_type(view: &Value) -> Option<String> {
    crate::channel::module_types(view, true)
        .into_iter()
        .find(|t| !t.starts_with("base:"))
}

/// The type of a kernel refusal to delete (`rights.denied` with `art` `delete`) when it is a type
/// of another module and the refused operation is the one at `op_index` `at` (the delete of the
/// channel). A refusal without `op_index`, or of another operation, is none.
fn denied_type(e: &str, at: usize) -> Option<String> {
    let v: Value = serde_json::from_str(e).ok()?;
    let p = v.get("params")?;
    let t = p.get("type").and_then(Value::as_str)?;
    (v.get("error_id").and_then(Value::as_str) == Some("rights.denied")
        && p.get("op_index").and_then(Value::as_u64) == Some(at as u64)
        && p.get("art").and_then(Value::as_str) == Some("delete")
        && !t.starts_with("dms:")
        && !t.starts_with("base:")
        && !crate::task::is_task_type(t))
    .then(|| t.to_string())
}

fn foreign_on_channel(id: &str, t: &str) -> String {
    error(
        "dms.channel_foreign_type",
        "the channel carries a type of another module, which the module may neither detach nor delete",
        json!({ "id": id, "type": t, "hint": "a tenant administrator (or the module that owns the type) detaches that type from the channel, then delete the channel again" }),
    )
}
