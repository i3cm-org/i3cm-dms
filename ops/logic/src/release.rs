//! A document of an adopted channel leaves its channel, or comes back to it, on behalf of the module
//! that adopted the channel.
//!
//! * `releaseFromChannel {id, room} -> {id, channel, room}`: the document ends its link `channel`
//!   and lies in `room` instead of the channel's room.
//! * `returnToChannel {id, channel, from} -> {id, channel}`: a document without a channel is linked
//!   to `channel` again and leaves `from`; the filing rule holds it in the channel's room.
//!
//! **Who calls.** Only the carrier of another module (an agent account with `base:Registered`
//! whose key is `<module>:<carrier>`, the module not `dms`, as [`adopt_channel`] recognises it),
//! and only at a channel that carries a type of that module's namespace (read as the caller, who
//! reads its own types, and as the carrier of `dms`). Everyone else gets `rights.denied`.
//!
//! **Rights in the rooms.** The kernel checks them in the caller's identity, by the caller's own
//! operation in the call's one order: in `releaseFromChannel` the caller places the document in
//! `room` (`place` there for each explicit type of the document); in `returnToChannel` the caller
//! takes it out of `from` (`remove` there). The kernel's `may` answers no question about `place`
//! and only `create@ns:Type` at a room, so the rights cannot be asked beforehand; a refusal is the
//! kernel's `rights.denied`, and the whole call is taken back. Everything else (the link `channel`,
//! the channel's room, the loose images and parts) is written by the carrier `system`, which the
//! hook `guardChannel` lets through.
//!
//! Both refuse what `file` refuses for the document (a part, a type of another module) and as the
//! room (`dms-nobody`, the work room, the room of a channel), and take the loose images and parts
//! along as `file` does ([`plan_loose`]).
//!
//! [`adopt_channel`]: crate::channel::adopt_channel

use serde_json::{Value, json};

use crate::channel::{all_types, bad_channel, carrier_module, read_channel};
use crate::file::{check_movable, loose_answer, not_a_document, plan_loose};
use crate::view::{has_type, is_document, listed, rooms_of};
use crate::{
    END_CHANNEL, Host, LINK_CHANNEL, ROOM, bad_param, channel_room, error, is_channel_room, required, reserved_room, reserved_rooms,
};

/// The module of the caller: a carrier of a module other than `dms`, else `rights.denied`.
fn calling_module(caller: &dyn Host, system: &dyn Host) -> Result<String, String> {
    match carrier_module(system, &caller.me()?) {
        Some(m) if m != "dms" => Ok(m),
        _ => Err(denied_caller()),
    }
}

fn denied_caller() -> String {
    error(
        "rights.denied",
        "only the carrier of the module that adopted the channel may release its documents or return them",
        json!({ "hint": "call it from an operation of the module that owns the channel, on a handle of its carrier; a person files documents with dms:file" }),
    )
}

fn denied_channel(channel: &str) -> String {
    error(
        "rights.denied",
        "the channel carries no type of the calling module",
        json!({ "channel": channel, "hint": "only the module that adopted a channel releases its documents and returns them to it" }),
    )
}

/// Whether the channel carries a type of `module`'s namespace, as the caller reads it (its own
/// types, which the carrier of `dms` does not read) or as the carrier does.
fn of_module(caller: &dyn Host, system: &dyn Host, channel: &str, module: &str) -> bool {
    let mut types = caller.get(channel).map(|v| all_types(&v)).unwrap_or_default();
    types.extend(system.get(channel).map(|v| all_types(&v)).unwrap_or_default());
    types.iter().any(|t| t.split_once(':').is_some_and(|(ns, _)| ns == module))
}

/// The document `id`, read by the caller (its error passes through, as in `file`) and by the
/// carrier, whose view is returned.
fn document(caller: &dyn Host, system: &dyn Host, id: &str) -> Result<Value, String> {
    caller.get(id)?;
    let view = system.get(id)?;
    if !is_document(&view) {
        return Err(not_a_document(id));
    }
    Ok(view)
}

/// `r` given as `param`: a room (read as the carrier), not the room of a channel, not reserved.
fn check_room(system: &dyn Host, r: &str, param: &str) -> Result<(), String> {
    let view = match system.get(r) {
        Ok(v) if has_type(&v, ROOM) => v,
        _ => return Err(bad_param(param, "the object is not a room", "give the id of a room")),
    };
    if is_channel_room(system, r, &view) {
        return Err(channel_room(param, r));
    }
    if reserved_rooms(system)?.iter().any(|x| x == r) {
        return Err(reserved_room(param, r));
    }
    Ok(())
}

/// Whether the document has a placement of its own in `room` (created, placed or moved there), as
/// the kernel's `placements` tell it; a view without `placements` counts as one (an import into a
/// channel creates the document in the channel's room). A placement of the filing rule alone ends
/// with the link and is not removed (the kernel would refuse with `placement.owned`).
fn own_placement(view: &Value, room: &str) -> bool {
    match view.get("placements").and_then(Value::as_array) {
        Some(p) => p
            .iter()
            .any(|x| x.get("room").and_then(Value::as_str) == Some(room) && x.get("origin").and_then(Value::as_str) == Some("own")),
        None => true,
    }
}

/// `releaseFromChannel {id, room} -> {id, channel, room, placed?, removed?, more?, next?, skipped?}`.
///
/// In this order: the caller is the carrier of another module; the caller and the carrier read the
/// document, which is a `dms:Document` (`dms.not_a_document`) linked to a channel
/// (`dms.not_in_channel`, 409) that carries a type of the caller's module (`rights.denied`);
/// `room` is a room, not a channel's, not reserved; the document is no part and has no type of
/// another module; the loose objects as in `file`. Then, in the call's one order: the caller
/// places the document in `room` (not when it lies there already), the carrier takes it out of
/// the channel's room (a placement of its own there), ends `channel` and aligns the loose objects
/// with the rooms the document will have (its rooms, minus the channel's room, plus `room`).
pub fn release_from_channel(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let module = calling_module(caller, system)?;
    let id = required(params, "id", "give the id of the document")?;
    let room = required(params, "room", "give the id of the room the document goes to")?;
    let view = document(caller, system, id)?;
    let Some(channel) = listed(&view, END_CHANNEL).into_iter().next() else {
        return Err(error(
            "dms.not_in_channel",
            "the document is linked to no channel",
            json!({ "id": id, "hint": "the document has left its channel already; move it between rooms with dms:file" }),
        ));
    };
    if !of_module(caller, system, &channel, &module) {
        return Err(denied_channel(&channel));
    }
    let channel_room_id = read_channel(system, &channel).and_then(|(_, ch)| ch.room);
    check_room(system, room, "room")?;
    check_movable(&view, id)?;
    let current = rooms_of(&view);
    let mut target: Vec<String> = current.iter().filter(|r| Some(*r) != channel_room_id.as_ref()).cloned().collect();
    if !target.iter().any(|r| r == room) {
        target.push(room.to_string());
    }
    let (loose, alignment) = plan_loose(caller, system, id, &view, &current, &target)?;
    // the caller places: the kernel checks `place` in `room` in the caller's identity
    if !current.iter().any(|r| r == room) {
        caller.order(&json!([{ "op": "place", "id": id, "room": room }]))?;
    }
    let mut ops = vec![];
    if let Some(cr) = &channel_room_id
        && current.contains(cr)
        && own_placement(&view, cr)
    {
        ops.push(json!({ "op": "remove", "id": id, "room": cr }));
    }
    ops.push(json!({ "op": "unlink", "id": id, "end": END_CHANNEL, "target": channel }));
    ops.extend(alignment.ops.iter().cloned());
    system.order(&Value::Array(ops))?;
    let mut out = json!({ "id": id, "channel": channel, "room": room });
    loose_answer(&mut out, id, loose, &alignment);
    Ok(out)
}

/// `returnToChannel {id, channel, from} -> {id, channel, placed?, removed?, more?, next?, skipped?}`.
///
/// In this order: the caller is the carrier of another module; the caller and the carrier read the
/// document, which is a `dms:Document` without a channel (`dms.in_channel`, 409); `channel`
/// carries a type of the caller's module (`rights.denied`) and has a room (`dms.bad_channel`);
/// `from` is a room, not a channel's, not reserved, and the document lies in it
/// (`dms.bad_params`); the document is no part and has no type of another module; the loose
/// objects as in `file`. Then, in the call's one order: the carrier places the document in the
/// channel's room (not when it lies there already), links `channel` and aligns the loose objects;
/// the caller takes the document out of `from` (the kernel checks `remove` there in the caller's
/// identity).
pub fn return_to_channel(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let module = calling_module(caller, system)?;
    let id = required(params, "id", "give the id of the document")?;
    let channel = required(params, "channel", "give the id of the channel")?;
    let from = required(params, "from", "give the id of the room the document leaves")?;
    let view = document(caller, system, id)?;
    if let Some(c) = listed(&view, END_CHANNEL).into_iter().next() {
        return Err(error(
            "dms.in_channel",
            "the document is linked to a channel",
            json!({ "id": id, "channel": c, "hint": "release it from its channel first with dms:releaseFromChannel" }),
        ));
    }
    if !of_module(caller, system, channel, &module) {
        return Err(denied_channel(channel));
    }
    let channel_room_id = read_channel(system, channel)
        .and_then(|(_, ch)| ch.room)
        .ok_or_else(|| bad_channel(channel))?;
    check_room(system, from, "from")?;
    let current = rooms_of(&view);
    if !current.iter().any(|r| r == from) {
        return Err(bad_param(
            "from",
            "the document does not lie in this room",
            "give one of the document's rooms as from",
        ));
    }
    check_movable(&view, id)?;
    let mut target: Vec<String> = current.iter().filter(|r| r.as_str() != from).cloned().collect();
    if !target.contains(&channel_room_id) {
        target.push(channel_room_id.clone());
    }
    let (loose, alignment) = plan_loose(caller, system, id, &view, &current, &target)?;
    let mut ops = vec![];
    if !current.contains(&channel_room_id) {
        ops.push(json!({ "op": "place", "id": id, "room": channel_room_id }));
    }
    ops.push(json!({ "op": "link", "reference": LINK_CHANNEL, "from": id, "to": channel }));
    ops.extend(alignment.ops.iter().cloned());
    system.order(&Value::Array(ops))?;
    // the caller takes it out: the kernel checks `remove` in `from` in the caller's identity; the
    // document lies in the channel's room already, so `from` is not its last room
    caller.order(&json!([{ "op": "remove", "id": id, "room": from }]))?;
    let mut out = json!({ "id": id, "channel": channel });
    loose_answer(&mut out, id, loose, &alignment);
    Ok(out)
}
