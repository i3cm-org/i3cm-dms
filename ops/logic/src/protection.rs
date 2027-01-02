//! Rooms protected against writing (kernel 0.13.0-beta.6, feature `host-room-protection`).
//!
//! Where a protected room lies on the path of a placement, that placement grants only `read`,
//! `history` and `derive`; the kernel refuses every other write with `room.protected` (`params.room`
//! the protecting room, `params.art`). The module's own checks ask the kernel's rights first
//! (`may`, `create@…` at a room), and under a protection these say no: without a look at the
//! protection the caller would get `rights.denied`, `dms.channel_managed` or `dms.bad_channel`,
//! naming a profile it holds already.
//!
//! * **Operations.** Where a check of the module refuses a write, the module asks whether the
//!   rooms the write concerns are protected and then answers the kernel's `room.protected`
//!   instead, with the protecting room and the art; a refusal without a protection behind it stays
//!   what it was. A write at a room (placing in it, taking out of it, creating or seating there)
//!   is refused when that room is protected ([`or_protected`]). A write of an object that is not
//!   write-protected goes through an unprotected room it lies in (the kernel checks per
//!   placement), so only an object whose every room is protected is refused for the protection
//!   ([`or_all_protected`]), or one the
//!   kernel marks write-protected (`protectedBy`, kernel 0.13.0-beta.7: none of its own placements
//!   lies outside a protection; a placement through its whole or a placement rule does not lift
//!   it; [`or_object_protected`]); otherwise the module's own refusal is the real one. `derive` stays granted in a protected room, so a
//!   refused `derive` is never answered with `room.protected`. The question comes only after a
//!   refusal, so a call that passes its checks costs no question, and a protection never lets
//!   anything through that the checks refuse. The module cannot tell whether the caller would
//!   hold the right without the protection (`may` answers for the protected state): a caller
//!   without the right in a protected room also gets `room.protected`, as drones and clients
//!   handle both alike.
//! * **Who asks.** The caller first, then the module's carrier: the kernel answers only an identity
//!   that reads the room or may protect it (`room.unknown` otherwise), and a drone may write
//!   documents in a room whose room object it does not read. Only rooms of an object the caller
//!   reads, and rooms the caller named and reads, are asked about as the carrier; an importer that
//!   reads no channel is asked about only when it may deliver into the module room, so that an id
//!   tells nobody else that a channel exists.
//! * **Hooks.** The lifecycle hook asks before it writes and passes over what a protection stands
//!   in the way of (see [`crate::channel::upgrade_channels`]): a refused write in a lifecycle hook
//!   would fail the whole update and hold the module back.

use serde_json::{Value, json};

use crate::{Host, error, error_id};

/// The kernel's error id for a write a protected room refuses.
pub const PROTECTED: &str = "room.protected";

/// Whether an error of `room-protection` says only that the identity does not know the room.
fn unknown(e: &str) -> bool {
    matches!(error_id(e).as_deref(), Some("room.unknown" | "object.not_found" | "object.bad_id"))
}

/// The protecting room of an answer of `room-protection`: `protectedBy`, else the room itself;
/// `None` when it is not protected.
fn protecting(v: &Value) -> Option<String> {
    if v.get("protected").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    v.get("protectedBy")
        .and_then(Value::as_str)
        .or_else(|| v.get("id").and_then(Value::as_str))
        .map(String::from)
}

/// The room that protects `room` (the nearest protected room on its path, the room itself first),
/// asked of each identity in `hosts` in turn until one knows the room; `None` when it is not
/// protected or none of them knows it. Any other failed question is passed on.
pub fn protected_by(hosts: &[&dyn Host], room: &str) -> Result<Option<String>, String> {
    for h in hosts {
        match h.room_protection(room) {
            Ok(v) => return Ok(protecting(&v)),
            Err(e) if unknown(&e) => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

/// The protecting room of the first protected room among `rooms` ([`protected_by`]).
pub fn first_protected(hosts: &[&dyn Host], rooms: &[String]) -> Result<Option<String>, String> {
    for r in rooms {
        if let Some(p) = protected_by(hosts, r)? {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

/// The protecting room of the first of `rooms` when every one of them is protected
/// ([`protected_by`]); `None` when one of them is not, when none is given, or when no identity in
/// `hosts` knows one of them (it may grant the write).
pub fn all_protected(hosts: &[&dyn Host], rooms: &[String]) -> Result<Option<String>, String> {
    let mut first = None;
    for r in rooms {
        match protected_by(hosts, r)? {
            Some(p) => {
                first.get_or_insert(p);
            }
            None => return Ok(None),
        }
    }
    Ok(first)
}

/// The rooms of a whole to create a part in (`rooms`, the kernel's order, which follows the rooms'
/// ids), with the room the part is created in first: the first room that is not protected, so that
/// a whole that lies in a protected and a free room takes its parts through the free one (the
/// kernel lists a part in every room of its whole). `every`: the part must lie in every room (a
/// loose part the module places in the others, [`crate::loose::place_in_rest`]), so one protected
/// room refuses it (`room.protected`, art `place`). Every room protected: `room.protected`, art
/// `create`. A single room is not asked about: the kernel's own refusal answers then. The
/// protection is asked of `hosts` in turn ([`protected_by`]).
pub fn creation_rooms(hosts: &[&dyn Host], rooms: &[String], every: bool) -> Result<Vec<String>, String> {
    if rooms.len() < 2 {
        return Ok(rooms.to_vec());
    }
    let mut free: Option<usize> = None;
    let mut first_protector: Option<String> = None;
    for (i, r) in rooms.iter().enumerate() {
        match protected_by(hosts, r)? {
            Some(p) => {
                if every {
                    return Err(protected_error(&p, "place"));
                }
                first_protector.get_or_insert(p);
            }
            None => {
                if free.is_none() {
                    free = Some(i);
                }
                if !every {
                    break;
                }
            }
        }
    }
    let Some(i) = free else {
        return Err(protected_error(first_protector.as_deref().unwrap_or(&rooms[0]), "create"));
    };
    let mut out = rooms.to_vec();
    let room = out.remove(i);
    out.insert(0, room);
    Ok(out)
}

/// The kernel's refusal of a write in a protected room: `room.protected` with the protecting room
/// and the art, as the kernel answers it (403; a module error with that status goes out as 400 on
/// kernels up to 0.13.0-beta.6).
pub fn protected_error(room: &str, art: &str) -> String {
    error(
        PROTECTED,
        "the room is protected against writing",
        json!({ "room": room, "art": art, "hint": "reading, earlier versions and derived texts stay possible; whoever may protect the room lifts the protection (POST /v1/rooms/{id}/unprotect), then the call is repeated" }),
    )
}

/// The refusal for a write that a check of the module refused at `rooms` (the rooms the write
/// concerns): `room.protected` when one of them is protected ([`first_protected`], asked of `hosts`
/// in turn), else `denied` as it is. A question that fails for another reason than an unknown room
/// is answered with its own error.
pub fn or_protected(hosts: &[&dyn Host], rooms: &[String], art: &str, denied: String) -> String {
    match first_protected(hosts, rooms) {
        Ok(Some(r)) => protected_error(&r, art),
        Ok(None) => denied,
        Err(e) => e,
    }
}

/// The refusal for a write of an object that a check of the module refused, the object lying in
/// `rooms`: `room.protected` when every one of them is protected ([`all_protected`]; an object
/// that is not write-protected is written through an unprotected room it lies in), else `denied`
/// as it is. For the write of an object whose view is at hand, [`or_object_protected`] asks the
/// kernel's `protectedBy` first. A question
/// that fails for another reason than an unknown room is answered with its own error.
pub fn or_all_protected(hosts: &[&dyn Host], rooms: &[String], art: &str, denied: String) -> String {
    match all_protected(hosts, rooms) {
        Ok(Some(r)) => protected_error(&r, art),
        Ok(None) => denied,
        Err(e) => e,
    }
}

/// The refusal for a write of an object (its `view`, as the caller or the carrier reads it) that
/// a check of the module refused: `room.protected` naming the object's `protectedBy` when the
/// kernel marks it write-protected (kernel 0.13.0-beta.7, feature `object-protected-by`: none of
/// its own placements lies outside a protection, whatever rooms its whole or a placement rule adds),
/// else as [`or_all_protected`] over the rooms it lies in (kernels without `protectedBy`).
pub fn or_object_protected(hosts: &[&dyn Host], view: &Value, art: &str, denied: String) -> String {
    match view.get("protectedBy").and_then(Value::as_str) {
        Some(room) => protected_error(room, art),
        None => or_all_protected(hosts, &crate::view::rooms_of(view), art, denied),
    }
}

/// Whether an error of a read says only that the identity does not see the object (`object.not_found`,
/// `room.unknown`): the caller is then answered as before; any other failure is passed on.
pub fn unseen(e: &str) -> bool {
    crate::is_not_found(e) || matches!(error_id(e).as_deref(), Some("room.unknown"))
}
