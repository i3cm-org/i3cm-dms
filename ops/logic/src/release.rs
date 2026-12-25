//! A document of an adopted channel leaves its channel, or comes back to it, on behalf of the module
//! that adopted the channel.
//!
//! * `releaseFromChannel {id, room} -> {id, channel, room}`: the document ends its link `channel`,
//!   the channel lists it at `channelReleased` (the document's end `releasedFrom`), and it lies in
//!   `room` instead of the channel's room.
//! * `returnToChannel {id, channel, from} -> {id, channel}`: a released document is linked to the
//!   channel it was released from again (the channel's `channelReleased` link to it ends) and
//!   leaves `from`; the filing rule holds it in the channel's room.
//!
//! The link of a released document is held by the channel (`dms:Channel.channelReleased`), which
//! is never frozen: a document frozen after its release blocks neither the link nor the channel's
//! delete, and a channel may hold any number of released documents.
//!
//! **Who calls.** Only the carrier of another module (an agent account with `base:Registered`
//! whose key is `<module>:<carrier>`, the module not `dms`, as [`adopt_channel`] recognises it),
//! and only at a channel that carries an explicit, not implied type of that module's namespace
//! ([`module_types`], read as the caller, who reads its own types, and as the carrier of `dms`).
//! Everyone else gets `rights.denied`.
//!
//! **Rights in the rooms.** The kernel checks them in the caller's identity, by the caller's own
//! operation in the call's one order: in `releaseFromChannel` the caller places the document in
//! `room` (`place` there for each explicit type of the document); in `returnToChannel` the caller
//! takes it out of `from` (`remove` there). The kernel's `may` answers no question about `place`
//! and only `create@ns:Type` at a room, so the rights cannot be asked beforehand; a refusal is the
//! kernel's `rights.denied`, and the whole call is taken back. Everything else (the links `channel`
//! and `channelReleased`, the channel's room, the loose images and parts) is written by the carrier
//! `system`, which the hook `guardChannel` lets through.
//!
//! Frozen documents are neither released nor returned (`dms.frozen_in_channel`): a frozen document
//! takes no link or unlink of `channel`. Both refuse what `file` refuses for the document (a part,
//! a type of another module) and as the room (`dms-nobody`, the work room, the room of a channel),
//! and take the loose images and parts along as `file` does ([`plan_loose`]).
//!
//! [`adopt_channel`]: crate::channel::adopt_channel

use serde_json::{Value, json};

use crate::channel::{STATE_RETIRED, bad_channel, carrier_module, closed, module_types, read_channel};
use crate::file::{check_movable, loose_answer, not_a_document, plan_loose};
use crate::view::{has_type, is_document, is_frozen, listed, rooms_of};
use crate::{
    END_CHANNEL, END_CHANNEL_RELEASED, END_RELEASED_FROM, Host, LINK_CHANNEL, LINK_CHANNEL_RELEASED, ROOM, bad_param, channel_room, error,
    is_channel_room, required, reserved_room, reserved_rooms,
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
        "the channel carries no type of the calling module or was not adopted by it",
        json!({ "channel": channel, "hint": "only the module that adopted a channel releases its documents and returns them to it" }),
    )
}

/// Whether the channel carries an explicit type of `module`'s namespace ([`module_types`]: not a
/// task part, not implied), as the caller reads it (its own types, which the carrier of `dms` does not read) or
/// as the carrier does.
fn of_module(caller: &dyn Host, system: &dyn Host, channel: &str, module: &str) -> bool {
    let mut types = caller.get(channel).map(|v| module_types(&v, true)).unwrap_or_default();
    types.extend(system.get(channel).map(|v| module_types(&v, true)).unwrap_or_default());
    types.iter().any(|t| t.split_once(':').is_some_and(|(ns, _)| ns == module)) && adopted(system, channel)
}

/// Whether the channel was adopted: its room is not one the module made below the module room
/// ([`crate::channel::dms_room_checked`]; a read that fails counts as "made by dms"). A type of
/// another module attached to a channel of dms (`createChannel`) does not make that module the
/// channel's owner. A channel without a readable room passes here and is refused later with
/// `dms.bad_channel`, before anything is written.
fn adopted(system: &dyn Host, channel: &str) -> bool {
    match read_channel(system, channel).and_then(|(_, ch)| ch.room) {
        Some(r) => crate::channel::dms_room_checked(system, &r) == Ok(false),
        None => true,
    }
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

/// A frozen document takes no link or unlink of `channel` (the kernel's `object.frozen`).
fn not_frozen(view: &Value, id: &str) -> Result<(), String> {
    if is_frozen(view) {
        return Err(error(
            "dms.frozen_in_channel",
            "a frozen document is neither released from its channel nor returned to it",
            json!({ "id": id, "hint": "release a document from its channel before it is frozen" }),
        ));
    }
    Ok(())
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
/// the kernel's `placements` tell it. A placement of the filing rule alone ends with the link and
/// is not removed (the kernel would refuse with `placement.owned`). A view without `placements`
/// (a kernel that does not report them) is refused with `dms.no_placements`: guessing could leave
/// the document in the channel's room or fail the call.
fn own_placement(view: &Value, id: &str, room: &str) -> Result<bool, String> {
    let p = view.get("placements").and_then(Value::as_array).ok_or_else(|| {
        error(
            "dms.no_placements",
            "the kernel did not report why the document lies in its rooms",
            json!({ "id": id, "hint": "run the module on a kernel whose object view names placements" }),
        )
    })?;
    Ok(p.iter()
        .any(|x| x.get("room").and_then(Value::as_str) == Some(room) && x.get("origin").and_then(Value::as_str) == Some("own")))
}

/// The origins of the document's placements in `room` (`own`, `rule`, `whole`, …), as the kernel's
/// `placements` name them; none for a view without `placements`.
pub(crate) fn origins_in(view: &Value, room: &str) -> Vec<String> {
    view.get("placements")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|x| x.get("room").and_then(Value::as_str) == Some(room))
        .map(|x| x.get("origin").and_then(Value::as_str).unwrap_or("").to_string())
        .collect()
}

/// `releaseFromChannel {id, room} -> {id, channel, room, placed?, removed?, more?, next?, skipped?}`.
///
/// In this order: the caller is the carrier of another module; the caller and the carrier read the
/// document, which is a `dms:Document` (`dms.not_a_document`) linked to a channel
/// (`dms.not_in_channel`, 409) that carries a type of the caller's module (`rights.denied`); the
/// document is not frozen (`dms.frozen_in_channel`); the channel has a room (`dms.bad_channel`); `room` is a
/// room, not a channel's, not reserved; the document is no part and has no type of another module;
/// the loose objects as in `file`. Then, in the call's one order: the caller places the document in
/// `room` (not when it lies there already), the carrier takes it out of the channel's room (a
/// placement of its own there), ends `channel`, links the channel's `channelReleased` to the
/// document and aligns the
/// loose objects with the rooms the document will have (its rooms, minus the channel's room, plus
/// `room`).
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
    not_frozen(&view, id)?;
    let (channel_view, channel_room_id) = read_channel(system, &channel)
        .and_then(|(v, ch)| ch.room.map(|r| (v, r)))
        .ok_or_else(|| bad_channel(&channel))?;
    check_room(system, room, "room")?;
    check_movable(&view, id)?;
    let current = rooms_of(&view);
    let remove = current.contains(&channel_room_id) && own_placement(&view, id, &channel_room_id)?;
    // a move of the channel under way: the document's own placements in the rooms the channel lay
    // in before end with the release, as the move would have ended them (a released document is
    // no longer at `arrivals`, where the move looks); not in `room`, where the caller puts it
    let mut former = vec![];
    for r in crate::channel::former_rooms(&channel_view) {
        if r != channel_room_id && r != room && current.contains(&r) && own_placement(&view, id, &r)? {
            former.push(r);
        }
    }
    let mut target: Vec<String> = current
        .iter()
        .filter(|r| **r != channel_room_id && !former.contains(r))
        .cloned()
        .collect();
    if !target.iter().any(|r| r == room) {
        target.push(room.to_string());
    }
    let (loose, alignment) = plan_loose(caller, system, id, &view, &current, &target)?;
    // the caller places: the kernel checks `place` in `room` in the caller's identity
    if !current.iter().any(|r| r == room) {
        caller.order(&json!([{ "op": "place", "id": id, "room": room }]))?;
    }
    let mut ops = vec![];
    if remove {
        ops.push(json!({ "op": "remove", "id": id, "room": channel_room_id }));
    }
    for r in &former {
        ops.push(json!({ "op": "remove", "id": id, "room": r }));
    }
    ops.push(json!({ "op": "unlink", "id": id, "end": END_CHANNEL, "target": channel }));
    // a link left from an earlier release (a document linked to a channel again by other means)
    // gives way to this one: a document is released from at most one channel
    for old in listed(&view, END_RELEASED_FROM) {
        ops.push(json!({ "op": "unlink", "id": old, "end": END_CHANNEL_RELEASED, "target": id }));
    }
    ops.push(json!({ "op": "link", "reference": LINK_CHANNEL_RELEASED, "from": channel, "to": id }));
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
/// carries a type of the caller's module (`rights.denied`); the document is not frozen
/// (`dms.frozen_in_channel`) and was released from `channel` (its end `releasedFrom`, else
/// `dms.not_released`, 409); `channel` has a room (`dms.bad_channel`) and is not retired (`dms.channel_retired`; a paused channel takes it);
/// `from` is a room, not a channel's, not reserved, and the document lies in it
/// (`dms.bad_params`); the document is no part and has no type of another module; the loose
/// objects as in `file`. Then, in the call's one order: the carrier places the document in the
/// channel's room (not when it lies there already), ends the channel's link to it at
/// `channelReleased`, links `channel` and
/// aligns the loose objects; the caller takes the document out of `from` (the kernel checks
/// `remove` there in the caller's identity).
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
    not_frozen(&view, id)?;
    let released = listed(&view, END_RELEASED_FROM).into_iter().next();
    if released.as_deref() != Some(channel) {
        let mut p = json!({ "id": id, "hint": "a document returns only to the channel it was released from, once released by dms:releaseFromChannel" });
        // the channel it was released from, named only to a caller who may read it
        if let Some(r) = released.filter(|r| caller.get(r).is_ok()) {
            p["channel"] = json!(r);
        }
        return Err(error("dms.not_released", "the document was not released from this channel", p));
    }
    let (_, ch) = read_channel(system, channel)
        .filter(|(_, ch)| ch.room.is_some())
        .ok_or_else(|| bad_channel(channel))?;
    if ch.state == STATE_RETIRED
        && let Some(e) = closed(&ch)
    {
        return Err(e);
    }
    let channel_room_id = ch.room.clone().unwrap_or_default();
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
    ops.push(json!({ "op": "unlink", "id": channel, "end": END_CHANNEL_RELEASED, "target": id }));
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
