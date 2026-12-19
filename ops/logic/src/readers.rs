//! The readers of a channel as assignments the module makes.
//!
//! `channelReaders` names the accounts and groups meant to read a channel's documents. For each of
//! them the module's carrier `readers` keeps one assignment at the channel's room (`channelRoom`):
//! of the profile `dms:sourceReader` for a scan source (an object that also carries
//! `dms:ScanSource`), of `dms:channelReader` for any other channel. The hook `keepReaders` runs
//! after each link and unlink of `channelReaders`; the step `readers` of `upgradeStock` brings the
//! channels of earlier versions in step. A channel with readers is deleted only through
//! `deleteChannel` or `deleteScanSource`, which unlink the readers first (a hook cannot write
//! when an object is deleted).
//!
//! Finding what the module made reads every assignment of the holder (the kernel's filters
//! cannot name a holder or a room by id): the cost grows with the assignments a group holds.
//!
//! - The module makes an assignment only where none of that profile, holder and room exists yet
//!   (also one an administrator made by hand), and ends only the ones it made itself (`origin`
//!   `module:dms`, set by the kernel): it takes back what it gave, nothing else.
//! - A channel without a room gets no assignments; they come with the link of its room.
//! - An assignment is created in an order with its holder link and carries no other type; the
//!   carrier hands on only rights it holds itself at that room (it reads documents, images,
//!   channels and scan sources everywhere and may grant assignments; nothing else).

use serde_json::{Value, json};

use crate::view::{all_ends, attribute, has_type, rooms_of};
use crate::{CHANNEL, END_CHANNEL_READERS, Host, SCAN_SOURCE};

pub const ASSIGNMENT: &str = "base:Assignment";
pub const LINK_HOLDER: &str = "base:Assignment.holder";
/// The end of an account or group at its assignments.
pub const END_ASSIGNMENTS: &str = "assignments";
/// The `origin` the kernel gives assignments made by the module's code.
pub const ORIGIN: &str = "module:dms";
pub const CHANNEL_READER: &str = "dms:channelReader";
pub const SOURCE_READER: &str = "dms:sourceReader";

/// The profile the readers of a channel get: `dms:sourceReader` for a scan source, else
/// `dms:channelReader`.
pub fn profile_for(view: &Value) -> &'static str {
    if has_type(view, SCAN_SOURCE) {
        SOURCE_READER
    } else {
        CHANNEL_READER
    }
}

/// The assignments of `holder` at `room` with `profile`, as `(id, made by the module)`.
fn assignments_at(grantor: &dyn Host, holder: &str, room: &str, profile: &str) -> Result<Vec<(String, bool)>, String> {
    let Ok(view) = grantor.get(holder) else {
        // a holder the carrier cannot read (deleted meanwhile) has nothing to keep
        return Ok(vec![]);
    };
    let mut out = vec![];
    for a in all_ends(grantor, holder, &view, END_ASSIGNMENTS)? {
        let Ok(v) = grantor.get(&a) else { continue };
        let is = |k: &str, want: &str| attribute(&v, ASSIGNMENT, k).and_then(Value::as_str) == Some(want);
        if is("profile", profile)
            && rooms_of(&v).iter().any(|r| r == room)
            && !attribute(&v, ASSIGNMENT, "profileRooms").and_then(Value::as_bool).unwrap_or(false)
        {
            out.push((a, is("origin", ORIGIN)));
        }
    }
    Ok(out)
}

/// Makes the assignment of `profile` for `holder` at `room` unless one exists; whether it made one.
pub fn grant(grantor: &dyn Host, room: &str, holder: &str, profile: &str) -> Result<bool, String> {
    if !assignments_at(grantor, holder, room, profile)?.is_empty() {
        return Ok(false);
    }
    // a local name is unique in the whole order, across every call and hook: one of its own per
    // grant (the same reader may be granted, revoked and granted again in one order)
    let local = reader_ref(grantor, room, holder, profile);
    grantor.order(&json!([
        { "op": "create", "ref": local, "room": room, "types": { ASSIGNMENT: { "profile": profile } } },
        { "op": "link", "reference": LINK_HOLDER, "from": local, "to": holder },
    ]))?;
    Ok(true)
}

/// A local name for one grant that no other call in the order uses. Each hook call runs in a new
/// instance, so a counter alone repeats: the name hashes the holder, room, profile and clock with
/// keys the standard library draws at random (from the host's random source) in each instance.
fn reader_ref(host: &dyn Host, room: &str, holder: &str, profile: &str) -> String {
    use std::hash::BuildHasher;
    use std::sync::atomic::{AtomicU64, Ordering};
    static GRANTS: AtomicU64 = AtomicU64::new(0);
    let key = (room, holder, profile, host.millis(), GRANTS.fetch_add(1, Ordering::Relaxed));
    format!("dms-reader-{:016x}", std::collections::hash_map::RandomState::new().hash_one(key))
}

/// Ends the assignments of `profile` for `holder` at `room` that the module made; how many.
pub fn revoke(grantor: &dyn Host, room: &str, holder: &str, profile: &str) -> Result<usize, String> {
    let ours: Vec<Value> = assignments_at(grantor, holder, room, profile)?
        .into_iter()
        .filter(|(_, ours)| *ours)
        .map(|(id, _)| json!({ "op": "delete", "id": id }))
        .collect();
    let n = ours.len();
    if n > 0 {
        grantor.order(&Value::Array(ours))?;
    }
    Ok(n)
}

/// The readers of channel `id` (with its `view`) without their assignment at its room, as
/// `reader` reads them (the carrier `system`, which reads assignments but grants none, in
/// `upgradeStock`). None for a channel without a room.
pub fn missing(reader: &dyn Host, id: &str, view: &Value) -> Result<Vec<String>, String> {
    let Some(room) = crate::channel::Channel::of(view).and_then(|c| c.room) else {
        return Ok(vec![]);
    };
    let profile = profile_for(view);
    let mut out = vec![];
    for r in all_ends(reader, id, view, END_CHANNEL_READERS)? {
        if reader.get(&r).is_ok() && assignments_at(reader, &r, &room, profile)?.is_empty() {
            out.push(r);
        }
    }
    Ok(out)
}

/// The hook `keepReaders` (phase `after`, on `link` and `unlink` of `dms:Channel` at the end
/// `channelReaders`), acting as the carrier `readers` (`grantor`):
/// - a reader linked: its assignment at the channel's room, when that room is one the module
///   made ([`crate::channel::is_dms_room`]); none while the channel has no room;
/// - a reader unlinked: the module's assignment of it there ends.
///
/// The room is linked only by the module's code, before any reader (`createChannel`,
/// `createScanSource`); the lifecycle hook links no readers, so it grants nothing.
pub fn keep_readers(grantor: &dyn Host, params: &Value) -> Result<Value, String> {
    let s = |k: &str| params.get(k).and_then(Value::as_str).unwrap_or("");
    let (on, id, other) = (s("on"), s("id"), s("other"));
    // a channel deleted in the order leaves nothing to keep here
    let Ok(view) = grantor.get(id) else {
        return Ok(json!({}));
    };
    if !has_type(&view, CHANNEL) {
        return Ok(json!({}));
    }
    let profile = profile_for(&view);
    let Some(room) = crate::channel::Channel::of(&view).and_then(|c| c.room) else {
        return Ok(json!({ "granted": 0, "revoked": 0 }));
    };
    let (mut granted, mut revoked) = (0, 0);
    match on {
        "link" if crate::channel::is_dms_room(grantor, &room) => {
            if grant(grantor, &room, other, profile)? {
                granted += 1;
            }
        }
        "unlink" => revoked += revoke(grantor, &room, other, profile)?,
        _ => {}
    }
    Ok(json!({ "granted": granted, "revoked": revoked }))
}
