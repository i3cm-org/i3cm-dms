//! `createScanSource {name, parent?, location?, description?, readers?: [id]} -> {id, room}`
//!
//! Three steps, all in the one order of the call. As the carrier `rooms`: a room for the source
//! under `dms`, linked to its parent. In the caller's identity: the scan source, created directly in
//! that room, with its readers (the caller needs to be able to read them). As the carrier `system`:
//! the link from the source to its room. The link is a datum of the source, so it needs the right to
//! create or write scan sources, and it reads the room; the caller may not read rooms and `rooms`
//! does not write scan sources, while `system` does both. The room of a source always lies directly under `dms`:
//! `parent` is taken only when it is the module room (`dms.bad_parent` otherwise), since rights act
//! downwards (the readers of a source above would read the documents of one below) and the carrier
//! creates rooms only there.
//!
//! `readers` is kept on the source; it gives no right by itself. A reader reads the source and its
//! documents through an assignment of `dms:sourceReader` at the room of the source.

use serde_json::{Map, Value, json};

use crate::{
    Host, LINK_PARENT, LINK_READERS, LINK_SOURCE_ROOM, ROOM, SCAN_SOURCE, bad_param, created, error, id_list, module_room, opt_str,
    required,
};

/// At most this many readers; more are a case for a group.
pub const MAX_READERS: usize = 50;

pub fn create_scan_source(caller: &dyn Host, rooms: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let name = required(params, "name", "give a display name for the scan source")?;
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
    let readers = id_list(params, "readers", MAX_READERS, "name a group instead of many accounts")?;
    let module = module_room(rooms)?;
    if let Some(p) = parent_param
        && p != module
    {
        return Err(error(
            "dms.bad_parent",
            "the room of a scan source lies directly under the module room",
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
    let mut ops = vec![json!({ "op": "create", "ref": "dms-source", "room": room, "types": { SCAN_SOURCE: attrs } })];
    for r in &readers {
        ops.push(json!({ "op": "link", "reference": LINK_READERS, "from": "dms-source", "to": r }));
    }
    let source = created(&caller.order(&Value::Array(ops))?, "dms-source")?;

    system.order(&json!([{ "op": "link", "reference": LINK_SOURCE_ROOM, "from": source, "to": room }]))?;
    Ok(json!({ "id": source, "room": room }))
}

/// `scheme://user:password@host/…` or `user@host:…`: an authority with a user part.
fn has_credentials(location: &str) -> bool {
    let rest = location.split_once("://").map_or(location, |(_, r)| r);
    let authority = rest.split(['/', '\\']).next().unwrap_or("");
    authority.contains('@')
}
