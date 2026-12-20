//! `createChannel {name, kind, parent?, location?, description?} -> {id, room}` and
//! `createScanSource {name, parent?, location?, description?, readers?: [id]} -> {id, room}`
//!
//! Three steps, all in the one order of the call. As the carrier `rooms`: a room for the channel
//! under `dms`, linked to its parent. In the caller's identity: the channel, created directly in
//! that room, active (with its readers for a scan source: the caller needs to be able to read them).
//! As the carrier `system`: the link from the channel to its room. The link is a datum of the
//! channel, so it needs the right to create or write channels, and it reads the room; the caller may
//! not read rooms and `rooms` does not write channels, while `system` does both. The room of a
//! channel always lies directly under `dms`: `parent` is taken only when it is the module room
//! (`dms.bad_parent` otherwise), since rights act downwards (the readers of a channel above would
//! read the documents of one below) and the carrier creates rooms only there.
//!
//! `createScanSource`, the former way, creates one object with both types: a channel of kind
//! `scanner` and its scan source, with the same values in the attributes of both (those of the
//! scan source are kept for one release) and the room and readers linked at both: the scan
//! source's readers in the caller's identity, the channel's readers by `system` after the room, so
//! that the module's hook `keepReaders` finds the room when it grants each one
//! `dms:sourceReader` there. `createChannel` takes no readers; a channel admin links them to the
//! channel afterwards.
//!
//! `deleteScanSource {id}` and `deleteChannel {id}` -> `{id, room, readers}` delete a scan source,
//! or another channel the module made, with its room in one order, after unlinking its readers
//! (the hook ends their assignments); a channel adopted from another module is its module's.

use serde_json::{Map, Value, json};

use crate::channel::{KIND_SCANNER, STATE_ACTIVE, valid_kind};

/// Kinds of channels that carry a facet type (`dms:ScanSource`, a mail module's mailbox).
pub const OWNED_KINDS: [&str; 2] = [KIND_SCANNER, "mailbox"];
use crate::view::{all_ends, has_type, is_frozen, listed};
use crate::{
    CHANNEL, Host, LINK_CHANNEL_READERS, LINK_CHANNEL_ROOM, LINK_PARENT, LINK_SOURCE_ROOM, ROOM, SCAN_SOURCE, bad_param, created, error,
    id_list, module_room, opt_str, required,
};

/// The end of a scan source at the documents that came from it (`dms:Document.source`).
pub const END_IMPORTS: &str = "imports";
/// The end of a channel at the documents that arrived through it (`dms:Document.channel`).
pub const END_ARRIVALS: &str = "arrivals";

/// At most this many readers; more are a case for a group.
pub const MAX_READERS: usize = 50;

pub fn create_scan_source(caller: &dyn Host, rooms: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let readers = id_list(params, "readers", MAX_READERS, "name a group instead of many accounts")?;
    create(caller, rooms, system, params, KIND_SCANNER, &readers, true)
}

pub fn create_channel(caller: &dyn Host, rooms: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    if params.get("readers").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "readers",
            "createChannel takes no readers",
            "create the channel, then write its readers; assign dms:channelReader at its room",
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
            "create a scanner with createScanSource and a mailbox in the mail module; other kinds (folder, upload, …) here",
        ));
    }
    create(caller, rooms, system, params, kind, &[], false)
}

/// The channel with its room; with `scan_source` as one object with a scan source.
fn create(
    caller: &dyn Host,
    rooms: &dyn Host,
    system: &dyn Host,
    params: &Value,
    kind: &str,
    readers: &[String],
    scan_source: bool,
) -> Result<Value, String> {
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

    // the caller names only readers it can read (the module links them as its carrier)
    if let Some(r) = readers.iter().find(|r| caller.get(r).is_err()) {
        return Err(bad_param(
            "readers",
            "not an account or group you can read",
            &format!("leave out {r}, or name accounts and groups you can read"),
        ));
    }
    // local names unique in the order: another module's code may create two channels in one
    let room_ref = crate::local_ref(rooms, "dms-source-room", &[name]);
    let source_ref = crate::local_ref(caller, "dms-source", &[name]);
    let room_ops = json!([
        { "op": "create", "ref": room_ref, "room": parent, "types": { ROOM: { "name": name } } },
        { "op": "link", "reference": LINK_PARENT, "from": room_ref, "to": parent },
    ]);
    let room = created(&rooms.order(&room_ops)?, &room_ref)?;

    let mut attrs = Map::new();
    attrs.insert("name".into(), json!(name));
    if let Some(l) = location {
        attrs.insert("location".into(), json!(l));
    }
    if let Some(d) = description {
        attrs.insert("description".into(), json!(d));
    }
    let mut channel = attrs.clone();
    channel.insert("kind".into(), json!(kind));
    channel.insert("state".into(), json!(STATE_ACTIVE));
    let mut types = Map::new();
    types.insert(CHANNEL.into(), Value::Object(channel));
    if scan_source {
        types.insert(SCAN_SOURCE.into(), Value::Object(attrs));
    }
    // the readers go to the channel only (as `system`, after the room, where they grant); the
    // scan source's former list `readers` is no longer written
    let ops = vec![json!({ "op": "create", "ref": source_ref, "room": room, "types": types })];
    let id = created(&caller.order(&Value::Array(ops))?, &source_ref)?;

    let mut links = vec![json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room })];
    if scan_source {
        links.push(json!({ "op": "link", "reference": LINK_SOURCE_ROOM, "from": id, "to": room }));
    }
    for r in readers {
        links.push(json!({ "op": "link", "reference": LINK_CHANNEL_READERS, "from": id, "to": r }));
    }
    system.order(&Value::Array(links))?;
    Ok(json!({ "id": id, "room": room }))
}

/// `scheme://user:password@host/…` or `user@host:…`: an authority with a user part.
fn has_credentials(location: &str) -> bool {
    let rest = location.split_once("://").map_or(location, |(_, r)| r);
    let authority = rest.split(['/', '\\']).next().unwrap_or("");
    authority.contains('@')
}

/// `deleteScanSource {id} -> {id, room, readers}`: deletes a scan source (and the channel it is,
/// one object) with its room; see [`delete_channel`] for the checks and the order.
pub fn delete_scan_source(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    delete(caller, system, params, true)
}

/// `deleteChannel {id} -> {id, room, readers}`: deletes a channel the module made (not a scan
/// source, not an adopted channel) with its room, in one order as the carrier `system`, after the
/// checks:
///
/// 1. the caller reads the channel (`object.not_found`, as the kernel answers for an object the
///    caller cannot see, otherwise), may write it (and, for a scan source, write it as one) and
///    is a channel admin (`create@dms:Channel` at the module room; `rights.denied`);
/// 2. `deleteChannel`: a channel that is no scan source (`deleteScanSource` for those) whose room,
///    if any, the module made (an adopted channel is its module's; `dms.bad_params`);
///    `deleteScanSource`: a scan source (`dms.bad_params`); not frozen (`object.frozen`);
/// 3. no document came from it or arrived through it (`source`, `channel`): `dms.source_in_use`
///    with the count, to be filed or deleted first. Anything else left in its room makes the
///    kernel refuse the deletion of the room, and with it the whole order.
///
/// The order ends the links to the readers first (the module's hook ends their assignments at the
/// room), then deletes the channel and its room. An assignment someone else made at the room makes
/// the deletion of the room fail with the kernel's refusal: nothing is deleted then. The room of a
/// scan source without `channelRoom` is taken from its `room` only when that room names this
/// source at `scanSource` and no channel links it.
pub fn delete_channel(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    delete(caller, system, params, false)
}

fn delete(caller: &dyn Host, system: &dyn Host, params: &Value, scan: bool) -> Result<Value, String> {
    let what = if scan { "scan source" } else { "channel" };
    let id = required(params, "id", &format!("give the id of the {what}"))?;
    let not_found = || error("object.not_found", "no such object", json!({ "id": id }));
    if caller.get(id).is_err() {
        return Err(not_found());
    }
    let view = system.get(id).map_err(|_| not_found())?;
    let admin = module_room(system).is_ok_and(|m| caller.may(&m, &format!("create@{CHANNEL}")).unwrap_or(false));
    let writes = caller.may(id, &format!("write@{CHANNEL}"))? && (!scan || caller.may(id, &format!("write@{SCAN_SOURCE}"))?);
    if !admin || !writes {
        return Err(error(
            "rights.denied",
            &format!("deleting a {what} needs the right to write it and the profile dms:channelAdmin"),
            json!({ "id": id, "hint": "use an account with the profile dms:channelAdmin" }),
        ));
    }
    let Some(channel) = crate::channel::Channel::of(&view) else {
        return Err(bad_param("id", "not a channel", "give the id of a channel"));
    };
    let is_source = has_type(&view, SCAN_SOURCE);
    if scan && !is_source {
        return Err(bad_param(
            "id",
            "not a scan source",
            "give the id of a scan source; other channels go with deleteChannel",
        ));
    }
    if !scan && is_source {
        return Err(bad_param("id", "a scan source", "delete a scan source with deleteScanSource"));
    }
    // a channel without a room was not made by createChannel: deleteChannel has no room to take
    if !scan && channel.room.is_none() {
        return Err(bad_param(
            "id",
            "a channel without a room made by dms",
            "deleteChannel takes channels made by createChannel; this one has no room and so no readers: whoever may delete channels deletes it directly",
        ));
    }
    // adopted channels lie in rooms of other modules (the carrier cannot see their module's type)
    if !scan && channel.room.as_deref().is_some_and(|r| !crate::channel::is_dms_room(system, r)) {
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
    // module's own task of a failing channel goes with it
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
    let documents = all_ends(system, id, &view, END_IMPORTS)?.len() + all_ends(system, id, &view, END_ARRIVALS)?.len();
    if documents > 0 {
        return Err(error(
            "dms.source_in_use",
            &format!("documents still come from this {what}"),
            json!({ "id": id, "documents": documents, "hint": format!("file the documents into another room or delete them, then delete the {what}") }),
        ));
    }
    let room = channel.room.or_else(|| {
        listed(&view, crate::END_ROOM).into_iter().next().filter(|r| {
            crate::channel::is_dms_room(system, r)
                && system.get(r).is_ok_and(|rv| {
                    listed(&rv, crate::END_SCAN_SOURCE).iter().any(|s| s == id) && crate::channel::channels_at(system, r, &rv).is_empty()
                })
        })
    });
    let readers = all_ends(system, id, &view, crate::END_CHANNEL_READERS)?;
    let mut ops: Vec<Value> = readers
        .iter()
        .map(|r| json!({ "op": "unlink", "id": id, "end": crate::END_CHANNEL_READERS, "target": r }))
        .collect();
    ops.push(json!({ "op": "delete", "id": id }));
    if let Some(r) = &room {
        ops.push(json!({ "op": "delete", "id": r }));
    }
    system.order(&Value::Array(ops))?;
    Ok(json!({ "id": id, "room": room, "readers": readers.len() }))
}
