//! A document of an adopted channel leaves its channel, or comes back to it, on behalf of the module
//! that adopted the channel.
//!
//! * `releaseFromChannel {id, room} -> {id, channel, room}`: the document ends its link `channel`,
//!   the channel lists it at `channelReleased` (the document's end `releasedFrom`), and it lies in
//!   `room` instead of the channel's room.
//! * `returnToChannel {id, channel, from} -> {id, channel}`: a released document is linked to the
//!   channel it was released from again (the channel's `channelReleased` link to it ends) and
//!   leaves `from`; the filing rule holds it in the channel's room.
//! * `releaseChannel {id, dryRun?} -> {id, released, rejectedCases, readers, releasedDocuments}`:
//!   the module gives the channel up; everything of `dms` on the object goes, the object and its
//!   room stay ([`release_channel`]).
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
//! `room` (`place` there on `*` or on one type the document has carried since its creation, kernel
//! 0.13.0-beta.3); in `returnToChannel` the caller takes it out of `from` (`remove` there, likewise).
//! The kernel's `may` answers no question about `place`
//! and only `create@ns:Type` at a room, so the rights cannot be asked beforehand; a refusal is the
//! kernel's `rights.denied`, and the whole call is taken back. Everything else (the links `channel`
//! and `channelReleased`, the channel's room, the loose images and parts) is written by the carrier
//! `system`, which the hook `guardChannel` lets through.
//!
//! Frozen documents are neither released nor returned (`dms.frozen_in_channel`): a frozen document
//! takes no link or unlink of `channel`. Both refuse what `file` refuses for the document (a part,
//! a type of another module) and as the room (`dms-nobody`, the work room, the room of a channel),
//! and take the loose images and parts along as `file` does ([`plan_loose`]). Since 0.7.0-alpha.21
//! the parts and images at every level leave the rooms the document leaves as with `file` with
//! `from` ([`Leaving`]): the channel's room (and the rooms of a move under way) for
//! `releaseFromChannel`, `from` for `returnToChannel`, with a placement of their own in `room` or
//! the channel's room; moved by the carrier `system`. The caller's own operation (the document's
//! `place` in `room`, its `remove` from `from`) is checked by the kernel in the caller's identity
//! as before; the followers ask nothing more of the caller. What does not fit in the call goes on
//! with `dms:alignRooms` and `next`, which the calling module may call for the document as the
//! carrier of the module that owns its channel. In `returnToChannel` the followers' order comes
//! after the caller's own `remove`: a refused remove fails the call before any follower moves (and
//! the whole call is taken back in any case).
//!
//! [`adopt_channel`]: crate::channel::adopt_channel

use serde_json::{Value, json};

use crate::channel::{STATE_PAUSED, STATE_RETIRED, at_version, bad_channel, carrier_module, closed, module_types, read_channel};
use crate::file::{Leaving, check_movable, not_a_document, plan_loose};
use crate::view::{all_ends, attribute, has_type, is_document, is_frozen, listed, rooms_of};
use crate::{
    CHANNEL, CHANNEL_FAULT, END_CHANNEL, END_CHANNEL_READERS, END_CHANNEL_RELEASED, END_CHANNEL_ROOM, END_RELEASED_FROM, Host,
    LINK_CHANNEL, LINK_CHANNEL_RELEASED, REJECTED_CASES, ROOM, SCAN_SOURCE, bad_param, channel_room, error, is_channel_room, required,
    reserved_room, reserved_rooms,
};

/// The module of the caller: a carrier of a module other than `dms`, else `rights.denied`.
pub(crate) fn calling_module(caller: &dyn Host, system: &dyn Host) -> Result<String, String> {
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
pub(crate) fn of_module(caller: &dyn Host, system: &dyn Host, channel: &str, module: &str) -> bool {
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

/// The document `id`, read by the caller (an id it cannot read is [`crate::not_found`], as in
/// `file`) and by the carrier, whose view is returned.
fn document(caller: &dyn Host, system: &dyn Host, id: &str) -> Result<Value, String> {
    let view = crate::read_both(caller, system, id)?;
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
    let began = system.millis();
    let module = calling_module(caller, system)?;
    let id = required(params, "id", "give the id of the document")?;
    let room = required(params, "room", "give the id of the room the document goes to")?;
    let view = document(caller, system, id)?;
    // a document holds one channel: a second link (standing inside an order until its end) is
    // refused, not released from whichever comes first
    if listed(&view, END_CHANNEL).len() > 1 {
        return Err(crate::channel::second_target(END_CHANNEL));
    }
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
    check_movable(system, &view, id)?;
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
    // the parts and images (at every level) leave the channel's room, and the rooms of a move
    // under way, with the document (since 0.7.0-alpha.21)
    let mut vacated = vec![channel_room_id.clone()];
    vacated.extend(former.iter().cloned());
    let leaving = Leaving {
        vacated: &vacated,
        room,
        began,
        owner: None,
    };
    let followers = leaving.walk(system, id, &view, &target, &alignment, None, ops.len())?;
    ops.extend(followers.ops.iter().cloned());
    system.order(&Value::Array(ops))?;
    let mut out = json!({ "id": id, "channel": channel, "room": room });
    leaving.answer(&mut out, caller, id, loose, &alignment, &followers);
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
    let began = system.millis();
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
    let released = crate::view::sole(&view, END_RELEASED_FROM);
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
    check_movable(system, &view, id)?;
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
    // the parts and images (at every level) leave `from` with the document and get a placement
    // of their own in the channel's room (since 0.7.0-alpha.21)
    let vacated = vec![from.to_string()];
    let leaving = Leaving {
        vacated: &vacated,
        room: &channel_room_id,
        began,
        owner: None,
    };
    let followers = leaving.walk(system, id, &view, &target, &alignment, None, ops.len())?;
    system.order(&Value::Array(ops))?;
    // the caller takes it out: the kernel checks `remove` in `from` in the caller's identity; the
    // document lies in the channel's room already, so `from` is not its last room
    caller.order(&json!([{ "op": "remove", "id": id, "room": from }]))?;
    // the followers only after the caller's own remove went through (a refusal fails the whole
    // call, and nothing of it stays, either way)
    if !followers.ops.is_empty() {
        system.order(&Value::Array(followers.ops.clone()))?;
    }
    let mut out = json!({ "id": id, "channel": channel });
    leaving.answer(&mut out, caller, id, loose, &alignment, &followers);
    Ok(out)
}

fn denied_release(id: &str) -> String {
    error(
        "rights.denied",
        "only the carrier of the module that adopted the channel, writing its own types there, may release the channel",
        json!({ "id": id, "hint": "call it from an operation of the module that owns the object, on a handle of its carrier; a channel made by dms goes with dms:deleteChannel" }),
    )
}

/// What `releaseChannel` finds at a channel, read as the carrier (and the documents also as the
/// caller).
struct Release {
    /// The documents linked to the channel at `channel` (its end `arrivals`).
    arrivals: Vec<String>,
    /// The documents released from it (`channelReleased`).
    released: Vec<String>,
    readers: Vec<String>,
    rejected: usize,
    fault: bool,
}

/// The ids at `end` of the channel, as both identities read them (each lists only the documents
/// it may read), without repeats.
fn ends_of_both(caller: &dyn Host, system: &dyn Host, id: &str, seen: &Value, view: &Value, end: &str) -> Result<Vec<String>, String> {
    let mut out = all_ends(system, id, view, end)?;
    for d in all_ends(caller, id, seen, end)? {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    Ok(out)
}

/// The links `releaseChannel` ends in one call, readers and released documents together: a channel
/// with more goes in several calls (`more`, `next`).
pub const RELEASE_PAGE: usize = 100;

/// The answer for an object that carries no `dms:Channel` (any more).
fn released_already(id: &str, dry: bool) -> Value {
    let mut out = json!({ "id": id, "released": false, "rejectedCases": 0, "readers": 0, "releasedDocuments": 0 });
    if dry {
        out["dryRun"] = json!(true);
        out["state"] = Value::Null;
        out["fault"] = json!(false);
        out["documents"] = json!(0);
        out["blockedBy"] = json!([]);
    }
    out
}

/// `releaseChannel {id, dryRun?} -> {id, released, rejectedCases, readers, releasedDocuments,
/// more?, next?, task?}`: the module that adopted a channel gives it up. The object, its own types
/// and its room stay; everything of `dms` on it goes, as the carrier `system`: the readers' links
/// (the hook `keepReaders` ends their assignments while the room is still linked) and the links to
/// the documents released from the channel (`channelReleased`: they lie in rooms of their own and
/// only lose the way back, as when a channel is deleted), at most [`RELEASE_PAGE`] per call; in
/// the last call the fault (`dms:ChannelFault`) with the module's task, the refused items
/// (`dms:RejectedCases`), the room link `channelRoom` and `dms:Channel` itself. A call that leaves
/// links answers `released: false`, `more: true` and `next` (the parameters of the next call); it
/// wrote only unlinks, so a repeat is safe.
///
/// In this order: the caller is the carrier of another module (`rights.denied`); it reads the
/// object and may write each of its types outside `dms` (as in `adoptChannel`); the object is no
/// scan source of an earlier version (`dms.bad_params`); one of the caller's types is of its own
/// namespace and the channel is adopted ([`of_module`]; else `rights.denied`, also for a channel
/// `dms` made). An object without `dms:Channel` (released already) answers `released: false`.
/// Then the channel is not frozen (`object.frozen`), is `paused` or `retired`
/// (`dms.channel_active`, 409), no document is linked to it at `channel` (`dms.source_in_use`,
/// 409, `documents`: those lie in the channel's room by the filing rule, which stops with the
/// channel and would put a document whose last room that is into the module room, the rule's
/// fallback) and the module's task part on it can be taken off (`dms.foreign_task`, 409, for one
/// with a parent, subtasks or a recurrence, as `deleteChannel` refuses it).
///
/// With `dryRun: true` nothing is written, the gates refuse nothing, and the answer counts what the
/// calls would do (`state`, `fault`, `rejectedCases`, `readers`, `releasedDocuments`,
/// `documents`, all of them, not one page) and names the errors a call would answer in
/// `blockedBy`.
pub fn release_channel(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let module = calling_module(caller, system)?;
    let id = required(params, "id", "give the id of the channel")?;
    let dry = match params.get("dryRun") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                "dryRun",
                "not true or false",
                "give true to count only, or leave dryRun out",
            ));
        }
    };
    // the caller's own object, its types written by the caller, as `adoptChannel` asks
    let seen = caller.get(id).map_err(|_| denied_release(id))?;
    let own = module_types(&seen, false);
    if own.is_empty() || !own.iter().all(|t| caller.may(id, &format!("write@{t}")).unwrap_or(false)) {
        return Err(denied_release(id));
    }
    // a scan source of an earlier version is a channel of dms with its own facet: never released
    if system.get(id).is_ok_and(|v| has_type(&v, SCAN_SOURCE)) {
        return Err(bad_param(
            "id",
            "a scan source of an earlier version",
            "a scan source is a channel of dms; it goes with dms:deleteChannel",
        ));
    }
    if !of_module(caller, system, id, &module) {
        return Err(denied_release(id));
    }
    let Some((view, _)) = read_channel(system, id) else {
        if has_type(&seen, CHANNEL) {
            return Err(bad_channel(id));
        }
        // released already (or never a channel): nothing of dms is left on the object
        return Ok(released_already(id, dry));
    };
    let frozen = is_frozen(&view).then(|| error("object.frozen", "the channel is frozen", json!({ "id": id })));
    if let Some(e) = frozen.clone().filter(|_| !dry) {
        return Err(e);
    }
    // held before the channel and its documents are read again, as `import` holds the channel: no
    // import links a document while the channel goes; the state and the room are those of the
    // fresh read
    let (view, ch) = if dry {
        let ch = crate::channel::Channel::of(&view).ok_or_else(|| bad_channel(id))?;
        (view, ch)
    } else {
        system.order(&json!([{ "op": "hold", "id": id }]))?;
        match read_channel(system, id) {
            Some(x) => x,
            None => return Ok(released_already(id, false)),
        }
    };
    let found = Release {
        arrivals: ends_of_both(caller, system, id, &seen, &view, crate::source::END_ARRIVALS)?,
        released: all_ends(system, id, &view, END_CHANNEL_RELEASED)?,
        // a reader linked twice (an earlier version let a second link through) is unlinked once:
        // the unlink by target ends every link to it
        readers: {
            let mut r = all_ends(system, id, &view, END_CHANNEL_READERS)?;
            let mut seen = std::collections::HashSet::new();
            r.retain(|x| seen.insert(x.clone()));
            r
        },
        rejected: crate::fault::rejected_of(&view).map_or_else(
            || {
                attribute(&view, CHANNEL, "rejectedCases")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len)
            },
            |(cases, _)| cases.len(),
        ),
        fault: has_type(&view, CHANNEL_FAULT) || crate::fault::legacy_fault(&view, "").is_some(),
    };
    let held = crate::task::held(&view, crate::task::ROLE_INTAKE);
    let mut blocked: Vec<String> = frozen.into_iter().collect();
    if ch.state != STATE_PAUSED && ch.state != STATE_RETIRED {
        blocked.push(error(
            "dms.channel_active",
            "the channel still takes deliveries",
            json!({ "id": id, "state": ch.state, "hint": "pause or retire the channel first (dms:setChannelState), then release it" }),
        ));
    }
    if !found.arrivals.is_empty() {
        blocked.push(error(
            "dms.source_in_use",
            "documents still lie in the channel",
            json!({ "id": id, "documents": found.arrivals.len(), "hint": "take the documents out of the channel first with dms:releaseFromChannel (into a room of your module), or delete them; then release the channel" }),
        ));
    }
    if held == crate::task::Held::Blocked {
        blocked.push(error(
            "dms.foreign_task",
            "the channel carries a task of the module that cannot be taken off (it has a parent, subtasks or a recurrence)",
            json!({ "id": id, "hint": "whoever linked the task's parent, subtasks or recurrence ends them (or detaches tasks:Task), then release the channel" }),
        ));
    }
    if dry {
        let ids: Vec<Value> = blocked.iter().filter_map(|e| crate::error_id(e)).map(Value::from).collect();
        return Ok(json!({
            "id": id,
            "dryRun": true,
            "released": false,
            "state": ch.state,
            "fault": found.fault,
            "rejectedCases": found.rejected,
            "readers": found.readers.len(),
            "releasedDocuments": found.released.len(),
            "documents": found.arrivals.len(),
            "blockedBy": ids,
        }));
    }
    if let Some(e) = blocked.into_iter().next() {
        return Err(e);
    }
    // the readers first: the hook ends their assignments at the room, which is still linked; then
    // the released documents, one page per call
    let readers: Vec<&String> = found.readers.iter().take(RELEASE_PAGE).collect();
    let released: Vec<&String> = found.released.iter().take(RELEASE_PAGE - readers.len()).collect();
    let last = readers.len() == found.readers.len() && released.len() == found.released.len();
    let mut ops: Vec<Value> = readers
        .iter()
        .map(|r| json!({ "op": "unlink", "id": id, "end": END_CHANNEL_READERS, "target": r }))
        .collect();
    for d in &released {
        ops.push(json!({ "op": "unlink", "id": id, "end": END_CHANNEL_RELEASED, "target": d }));
    }
    if !last {
        // only unlinks: a repeat takes the links that are left
        system.order(&at_version(&view, Value::Array(ops)))?;
        return Ok(json!({
            "id": id,
            "released": false,
            "rejectedCases": 0,
            "readers": readers.len(),
            "releasedDocuments": released.len(),
            "more": true,
            "next": { "id": id },
        }));
    }
    // the fault as a successful import ends it, with the module's own task; a task part of
    // someone else stays theirs, one the carrier may not take off is answered as `denied`
    if has_type(&view, CHANNEL_FAULT) {
        ops.push(crate::fault::detach_fault(id));
    }
    let task = match held {
        crate::task::Held::Ours { .. } if system.may(id, &format!("delete@{}", crate::task::TASK)).unwrap_or(false) => {
            ops.extend(crate::task::detach_ops(id));
            crate::task::Outcome::Detached
        }
        crate::task::Held::Ours { .. } => crate::task::Outcome::Denied,
        _ => crate::task::Outcome::None,
    };
    if has_type(&view, REJECTED_CASES) {
        ops.push(json!({ "op": "detach", "id": id, "type": REJECTED_CASES }));
    }
    if let Some(r) = &ch.room {
        ops.push(json!({ "op": "unlink", "id": id, "end": END_CHANNEL_ROOM, "target": r }));
    }
    ops.push(json!({ "op": "detach", "id": id, "type": CHANNEL }));
    system.order(&at_version(&view, Value::Array(ops)))?;
    let mut out = json!({
        "id": id,
        "released": true,
        "rejectedCases": found.rejected,
        "readers": readers.len(),
        "releasedDocuments": released.len(),
    });
    crate::task::answer(&mut out, task);
    Ok(out)
}
