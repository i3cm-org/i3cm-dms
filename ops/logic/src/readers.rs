//! The readers of a channel as assignments the module makes.
//!
//! `channelReaders` names the accounts and groups meant to read a channel's documents. For each of
//! them the module's carrier `readers` keeps one assignment at the channel's room (`channelRoom`):
//! of the profile `dms:sourceReader` for a scan source (an object that also carries
//! `dms:ScanSource`), of `dms:channelReader` for any other channel. The hook `keepReaders` runs
//! after each link and unlink of `channelReaders` and `channelRoom`; the lifecycle hook brings the
//! channels of earlier versions in step ([`sync_channel`]).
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
    grantor.order(&json!([
        { "op": "create", "ref": "dms-reader", "room": room, "types": { ASSIGNMENT: { "profile": profile } } },
        { "op": "link", "reference": LINK_HOLDER, "from": "dms-reader", "to": holder },
    ]))?;
    Ok(true)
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

/// Counts of [`sync_channel`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    pub granted: usize,
    pub revoked: usize,
}

/// Brings the assignments of one channel in step with its readers: one per reader at its room.
/// Assignments of readers no longer named are not found from the channel; they are ended when the
/// reader is unlinked (hook) or with the room.
pub fn sync_channel(grantor: &dyn Host, id: &str, view: &Value) -> Result<Kept, String> {
    let mut kept = Kept::default();
    let Some(room) = crate::channel::Channel::of(view).and_then(|c| c.room) else {
        return Ok(kept);
    };
    let profile = profile_for(view);
    for r in all_ends(grantor, id, view, END_CHANNEL_READERS)? {
        if grant(grantor, &room, &r, profile)? {
            kept.granted += 1;
        }
    }
    Ok(kept)
}

/// The hook `keepReaders` (phase `after`, on `link` and `unlink` of `dms:Channel` at the ends
/// `channelReaders` and `channelRoom`), acting as the carrier `readers` (`grantor`):
/// - a reader linked: its assignment at the channel's room (none while the channel has no room);
/// - a reader unlinked: the module's assignment of it there ends;
/// - the room linked: every reader's assignment there;
/// - the room unlinked (only the module's carriers do that): the module's assignments of every
///   reader at that room end.
pub fn keep_readers(grantor: &dyn Host, params: &Value) -> Result<Value, String> {
    let s = |k: &str| params.get(k).and_then(Value::as_str).unwrap_or("");
    let (on, id, end, other) = (s("on"), s("id"), s("end"), s("other"));
    // a channel deleted in the order (its links end with it) leaves nothing to keep: its room
    // goes with it or keeps what an administrator made
    let Ok(view) = grantor.get(id) else {
        return Ok(json!({}));
    };
    if !has_type(&view, CHANNEL) {
        return Ok(json!({}));
    }
    let profile = profile_for(&view);
    let room = crate::channel::Channel::of(&view).and_then(|c| c.room);
    let mut kept = Kept::default();
    match (on, end) {
        ("link", END_CHANNEL_READERS) => {
            if let Some(room) = room
                && grant(grantor, &room, other, profile)?
            {
                kept.granted += 1;
            }
        }
        ("unlink", END_CHANNEL_READERS) => {
            if let Some(room) = room {
                kept.revoked += revoke(grantor, &room, other, profile)?;
            }
        }
        ("link", crate::END_CHANNEL_ROOM) => kept = sync_channel(grantor, id, &view)?,
        ("unlink", crate::END_CHANNEL_ROOM) => {
            for r in all_ends(grantor, id, &view, END_CHANNEL_READERS)? {
                kept.revoked += revoke(grantor, other, &r, profile)?;
            }
        }
        _ => {}
    }
    Ok(json!({ "granted": kept.granted, "revoked": kept.revoked }))
}
