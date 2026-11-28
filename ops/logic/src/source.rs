//! `createScanSource {name, parent, location?, description?, readers?: [id]} -> {id, room}`
//!
//! In the caller's identity: the scan source in `parent` with its readers (the caller needs to be
//! able to read them). As the carrier `rooms`: a room for the source under `parent`, the source
//! moved into it and linked to it. `parent` is the module room until the kernel resolves module
//! rooms by name.

use serde_json::{Map, Value, json};

use crate::{Host, LINK_PARENT, LINK_READERS, LINK_SOURCE_ROOM, ROOM, SCAN_SOURCE, bad_param, created, required, str_param};

/// At most this many readers; more are a case for a group.
const MAX_READERS: usize = 50;

pub fn create_scan_source(caller: &dyn Host, rooms: &dyn Host, params: &Value) -> Result<Value, String> {
    let name = required(params, "name", "give a display name for the scan source")?;
    let parent = required(
        params,
        "parent",
        "give the id of the room the source's room goes under (the module room dms)",
    )?;
    let location = str_param(params, "location");
    if location.is_some_and(has_credentials) {
        return Err(bad_param(
            "location",
            "the location contains credentials",
            "give the path or device without user and password; credentials belong to the importer's configuration",
        ));
    }
    let mut readers: Vec<&str> = vec![];
    if let Some(v) = params.get("readers").filter(|v| !v.is_null()) {
        let a = v
            .as_array()
            .ok_or_else(|| bad_param("readers", "expected a list of ids", "give a JSON array of accounts or groups"))?;
        for r in a.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            if !readers.contains(&r) {
                readers.push(r);
            }
        }
    }
    if readers.len() > MAX_READERS {
        return Err(bad_param("readers", "too many readers", "name a group instead of many accounts"));
    }

    let mut attrs = Map::new();
    attrs.insert("name".into(), json!(name));
    if let Some(l) = location {
        attrs.insert("location".into(), json!(l));
    }
    if let Some(d) = str_param(params, "description") {
        attrs.insert("description".into(), json!(d));
    }
    let mut ops = vec![json!({ "op": "create", "ref": "s", "room": parent, "types": { SCAN_SOURCE: attrs } })];
    for r in &readers {
        ops.push(json!({ "op": "link", "reference": LINK_READERS, "from": "s", "to": r }));
    }
    let source = created(&caller.order(&Value::Array(ops))?, "s")?;

    let room_ops = json!([
        { "op": "create", "ref": "r", "room": parent, "types": { ROOM: { "name": name } } },
        { "op": "link", "reference": LINK_PARENT, "from": "r", "to": parent },
        { "op": "move", "id": source, "room": "r" },
        { "op": "link", "reference": LINK_SOURCE_ROOM, "from": source, "to": "r" },
    ]);
    let room = created(&rooms.order(&room_ops)?, "r")?;
    Ok(json!({ "id": source, "room": room }))
}

/// `scheme://user:password@host/…` or `user@host:…`: an authority with a user part.
fn has_credentials(location: &str) -> bool {
    let rest = location.split_once("://").map_or(location, |(_, r)| r);
    let authority = rest.split(['/', '\\']).next().unwrap_or("");
    authority.contains('@')
}
