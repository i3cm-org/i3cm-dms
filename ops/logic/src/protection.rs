//! Rooms protected against writing (kernel 0.13.0-beta.6, feature `host-room-protection`).
//!
//! Where a protected room lies on the path of a placement, that placement grants only `read`,
//! `history` and `derive`; the kernel refuses every other write with `room.protected` (`params.room`
//! the protecting room, `params.art`). The module's own checks ask the kernel's rights first
//! (`may`, `create@…` at a room), and under a protection these say no: without a look at the
//! protection the caller would get `rights.denied`, `dms.channel_managed` or `dms.bad_channel`,
//! naming a profile it holds already.
//!
//! * **Operations.** Where a check of the module refuses a write, the module asks whether a room
//!   the write concerns is protected ([`or_protected`]) and then answers the kernel's
//!   `room.protected` instead, with the protecting room and the art; a refusal with no protected
//!   room among them stays what it was. The question comes only after a refusal, so a call that
//!   passes its checks costs no question, and a protection never lets anything through that the
//!   checks refuse. The module cannot tell whether the caller would hold the right without the
//!   protection (`may` answers for the protected state): a caller without the right in a protected
//!   room also gets `room.protected`, as drones and clients handle both alike.
//! * **Who asks.** The caller first, then the module's carrier: the kernel answers only an identity
//!   that reads the room or may protect it (`room.unknown` otherwise), and a drone may write
//!   documents in a room whose room object it does not read. Only ids the caller named or reads
//!   through the object it works on are asked about.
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
