//! `intoBinder {folder, compartment?, ticket, filename?, mediaType} -> {object, readable,
//! duplicateOf?}`: the upload into a binder.
//!
//! `dms:Binder` is a folder type of the kernel (`extends base:Folder`, `folderTypes` in
//! `module.ts`). An upload into a binder (or into a free subfolder below one) comes to this
//! operation from the kernel only (`kernelOnly`): the kernel checked that the caller may write the
//! folder and runs the operation as the module's carrier, with the caller in the context of the
//! call, not in its input. The operation asks the caller's rights of the kernel
//! ([`Host::may_caller`]).
//!
//! 1. **Where:** the document lies in every room of the folder, in one order. The module's
//!    reserved rooms and the rooms of channels are passed over; when no room is left, the module
//!    room `dms`.
//! 2. **Right:** the caller may create documents (`create@dms:Document`) in at least one of these
//!    rooms; the document is created in the first such room, the other rooms are placements of the
//!    carrier `system`. Otherwise `rights.denied`, and nothing is written.
//! 3. **Created** the way `import` creates (duplicate key, records through the hooks), without a
//!    channel and without `concerns`.
//! 4. **Filed:** the carrier `system` links the document at the folder's `items`; the caller need
//!    not be able to read it afterwards. The answer says whether the caller reads it (`readable`).

use serde_json::{Value, json};

use crate::view::{has_type, is_frozen, rooms_of};
use crate::{
    BINDER, DOCUMENT, FOLDER, Host, LINK_FOLDER_ITEMS, bad_param, error, is_channel_room, module_room, not_found, opt_str, reserved_rooms,
};

/// `caller`: the identity of the call (the carrier the kernel runs it as), which answers
/// [`Host::may_caller`] for the person who uploads; `system`: the carrier `system`.
pub fn into_binder(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let folder = crate::required(params, "folder", "the kernel names the folder")?;
    // binders of dms have no compartments; a free subfolder is a folder of its own
    opt_str(params, "compartment")?;
    // the caller comes from the context only: an input that names one is refused, not trusted
    if params.get("caller").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "caller",
            "the caller is not an input",
            "upload through the kernel's folder route; the kernel names the caller",
        ));
    }
    let view = system.get(folder).map_err(|_| not_found(folder))?;
    if !has_type(&view, BINDER) && !has_type(&view, FOLDER) {
        return Err(bad_param("folder", "not a folder", "give the id of a binder"));
    }
    if is_frozen(&view) {
        return Err(error("object.frozen", "the folder is frozen", json!({ "id": folder })));
    }
    let reserved = reserved_rooms(system)?;
    let mut rooms: Vec<String> = rooms_of(&view)
        .into_iter()
        .filter(|r| !reserved.contains(r))
        .filter(|r| !system.get(r).is_ok_and(|v| is_channel_room(system, r, &v)))
        .collect();
    if rooms.is_empty() {
        rooms.push(module_room(system)?);
    }
    let mut at = None;
    for r in &rooms {
        if caller.may_caller(r, &format!("create@{DOCUMENT}"))? {
            at = Some(r.clone());
            break;
        }
    }
    let Some(at) = at else {
        return Err(error(
            "rights.denied",
            "uploading into the binder needs the right to create documents in one of its rooms",
            json!({ "folder": folder, "art": "create", "type": DOCUMENT, "hint": "ask for dms:clerk (or an importer profile) in a room of the binder" }),
        ));
    };
    let mut import = json!({ "ticket": crate::ticket(params, "ticket", "the kernel names the pickup ticket")?, "room": at });
    for k in ["mediaType", "filename"] {
        if let Some(v) = params.get(k).filter(|v| !v.is_null()) {
            import[k] = v.clone();
        }
    }
    let stored = crate::import::import(system, system, &import, now)?;
    let doc = crate::created(&stored, "id")?;
    let mut ops: Vec<Value> = rooms
        .iter()
        .filter(|r| **r != at)
        .map(|r| json!({ "op": "place", "id": doc, "room": r }))
        .collect();
    ops.push(json!({ "op": "link", "reference": LINK_FOLDER_ITEMS, "from": folder, "to": doc }));
    system.order(&Value::Array(ops))?;
    let readable = caller.may_caller(&doc, "read")?;
    let mut out = json!({ "object": doc, "readable": readable });
    // the original of a duplicate only when the caller reads it, as `import` answers
    if let Some(d) = stored.get("duplicateOf").and_then(Value::as_str)
        && caller.may_caller(d, "read")?
    {
        out["duplicateOf"] = json!(d);
    }
    Ok(out)
}
