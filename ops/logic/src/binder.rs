//! `intoBinder {folder, compartment?, ticket, filename?, mediaType} -> {object, readable,
//! duplicateOf?}`: the upload into a binder.
//!
//! `dms:Binder` is a folder type of the kernel (`extends base:Folder`, `folderTypes` in
//! `module.ts`). An upload into a binder comes to this
//! operation from the kernel only (`kernelOnly`): the kernel checked that the caller may write the
//! folder and runs the operation as the module's carrier, with the caller in the context of the
//! call, not in its input. The operation asks the caller's rights of the kernel
//! ([`Host::may_caller`]).
//!
//! 0. **What:** only a binder (`dms:Binder` or a type that extends it); any other folder, a free
//!    subfolder included, is refused (`dms.bad_params`).
//! 1. **Where:** the binder's rooms, the module's reserved rooms and the rooms of channels passed
//!    over; when no room is left, the module room `dms`.
//! 2. **Right:** of these, only the rooms where the caller may create documents
//!    (`create@dms:Document`): the document is created in the first such room and placed by the
//!    carrier `system` in the others; a room where the caller may not create documents gets no
//!    placement (the upload gives no one more reading than the caller could). None:
//!    `rights.denied`, and nothing is written.
//! 3. **Created** the way `import` creates (duplicate key, records through the hooks), without a
//!    channel and without `concerns`.
//! 4. **Filed:** the carrier `system` links the document at the folder's `items`; the caller need
//!    not be able to read it afterwards. The answer says whether the caller reads it (`readable`).

use serde_json::{Value, json};

use crate::view::{has_type, is_frozen, rooms_of};
use crate::{
    BINDER, DOCUMENT, Host, LINK_FOLDER_ITEMS, bad_param, error, is_channel_room, module_room, not_found, opt_str, reserved_rooms,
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
    // a binder or a type that extends it (its part `dms:Binder`); a free folder is not the
    // module's
    let binder = has_type(&view, BINDER)
        || view
            .get("parts")
            .and_then(Value::as_array)
            .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(BINDER)));
    if !binder {
        return Err(bad_param(
            "folder",
            "not a binder",
            "upload into a binder of dms; other folders are not the module's",
        ));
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
    let mut allowed = vec![];
    for r in &rooms {
        if caller.may_caller(r, &format!("create@{DOCUMENT}"))? {
            allowed.push(r.clone());
        }
    }
    let rooms = allowed;
    let Some(at) = rooms.first().cloned() else {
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
    // two orders of the carrier, both in the call's open order: a refusal of the second (a
    // placement, the link) aborts the whole call, the created document included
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
