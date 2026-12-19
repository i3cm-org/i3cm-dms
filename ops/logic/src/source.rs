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
//! scan source are kept for one release) and the room and readers linked at both. `readers` gives no
//! right by itself: a reader reads the channel and its documents through an assignment of
//! `dms:channelReader` at the channel's room. `createChannel` takes no readers; they are written
//! to the channel afterwards.

use serde_json::{Map, Value, json};

use crate::channel::{KIND_SCANNER, ROOM_ID, STATE_ACTIVE, valid_kind};

/// Kinds of channels that carry a facet type (`dms:ScanSource`, a mail module's mailbox).
pub const OWNED_KINDS: [&str; 2] = [KIND_SCANNER, "mailbox"];
use crate::{
    CHANNEL, Host, LINK_CHANNEL_READERS, LINK_CHANNEL_ROOM, LINK_PARENT, LINK_READERS, LINK_SOURCE_ROOM, ROOM, SCAN_SOURCE, bad_param,
    created, error, id_list, module_room, opt_str, required,
};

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

    let room_ops = json!([
        { "op": "create", "ref": "dms-source-room", "room": parent, "types": { ROOM: { "name": name } } },
        { "op": "link", "reference": LINK_PARENT, "from": "dms-source-room", "to": parent },
    ]);
    let room = created(&rooms.order(&room_ops)?, "dms-source-room")?;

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
    let mut ops = vec![json!({ "op": "create", "ref": "dms-source", "room": room, "types": types })];
    for r in readers {
        ops.push(json!({ "op": "link", "reference": LINK_CHANNEL_READERS, "from": "dms-source", "to": r }));
        ops.push(json!({ "op": "link", "reference": LINK_READERS, "from": "dms-source", "to": r }));
    }
    let id = created(&caller.order(&Value::Array(ops))?, "dms-source")?;

    // the carrier links the room and pins it (`roomId`, which only the module writes)
    let mut links = vec![
        json!({ "op": "link", "reference": LINK_CHANNEL_ROOM, "from": id, "to": room }),
        json!({ "op": "update", "id": id, "types": { CHANNEL: { ROOM_ID: room } } }),
    ];
    if scan_source {
        links.push(json!({ "op": "link", "reference": LINK_SOURCE_ROOM, "from": id, "to": room }));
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
