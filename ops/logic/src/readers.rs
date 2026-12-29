//! The readers of a channel as assignments the module makes.
//!
//! `channelReaders` names the accounts and groups meant to read a channel's documents. For each of
//! them the module's carrier `readers` keeps one assignment of the profile `dms:channelReader` at
//! the channel's room (`channelRoom`), for every channel, also a scan source of an earlier version
//! (since 0.7.0-alpha.3; earlier versions gave the readers of a scan source `dms:sourceReader`).
//! The hook `keepReaders` runs after each link and unlink of `channelReaders`; the steps `readers`
//! and `sourceAssignments` of `upgradeStock` bring the channels of earlier versions in step. A
//! channel with readers is deleted only through `deleteChannel`, which unlinks the readers first (a
//! hook cannot write when an object is deleted).
//!
//! `dms:sourceReader` is deprecated: still declared, without rights since 0.7.0-alpha.12 (up to
//! 0.7.0-alpha.11 with the rights of `dms:channelReader`), and never assigned by the module any
//! more. Linking a reader ends every assignment of it to `dms:sourceReader` at the channel's
//! room, also one an administrator made, once its `dms:channelReader` is there: the reader keeps
//! what it read, under the profile that stays. One of another `origin` (the copy of an invited
//! agent, a rule) is left: the kernel lets the module not end it. Unlinking ends only the ones the
//! module made.
//!
//! Finding what the module made reads every assignment of the holder (the kernel's filters
//! cannot name a holder or a room by id): the cost grows with the assignments a group holds.
//!
//! - The module makes an assignment only where none of that profile, holder and room exists yet
//!   (also one an administrator made by hand), and ends only the ones it made itself (`origin`
//!   `module:dms`, set by the kernel): it takes back what it gave, nothing else. The one exception
//!   is the deprecated `dms:sourceReader`, replaced at a link as above.
//! - A channel without a room gets no assignments; they come with the link of its room.
//! - An assignment is created in an order with its holder link and carries no other type; the
//!   carrier hands on only rights it holds itself at that room (it reads documents, images,
//!   channels, their faults and refused items everywhere and may grant assignments; nothing else).
//!   The kernel asks the same when an assignment ends: `dms:sourceReader` holds no right at all
//!   any more, so the carrier may end it.

use serde_json::{Value, json};

use crate::view::{all_ends, attribute, has_type, listed, rooms_of};
use crate::{CHANNEL, END_CHANNEL_READERS, Host};

pub const ASSIGNMENT: &str = "base:Assignment";
pub const LINK_HOLDER: &str = "base:Assignment.holder";
/// The end of an account or group at its assignments.
pub const END_ASSIGNMENTS: &str = "assignments";
/// The `origin` the kernel gives assignments made by the module's code.
pub const ORIGIN: &str = "module:dms";
pub const CHANNEL_READER: &str = "dms:channelReader";
/// The former profile of the readers of a scan source: deprecated, replaced by
/// [`CHANNEL_READER`] (see the module documentation above).
pub const SOURCE_READER: &str = "dms:sourceReader";
/// The former name of `dms:channelAdmin`: deprecated, assigned by administrators, never by the
/// module; `upgradeStock` reports its assignments.
pub const SOURCE_ADMIN: &str = "dms:sourceAdmin";

/// Who made an assignment, by its `origin`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Made {
    /// `module:dms`: the module's code.
    Module,
    /// No `origin`: a person through the kernel's API.
    Hand,
    /// Any other `origin` (the copy of an invited agent, a rule): the module leaves it alone; the
    /// kernel lets only the person, a tenant administrator or the kernel itself end it.
    Other,
}

impl Made {
    /// The kind of the assignment `view`.
    pub fn of(view: &Value) -> Made {
        match attribute(view, ASSIGNMENT, "origin").and_then(Value::as_str) {
            Some(ORIGIN) => Made::Module,
            None | Some("") => Made::Hand,
            Some(_) => Made::Other,
        }
    }
}

/// The assignments of `holder` at `room` with `profile`, as `(id, who made it)`.
fn assignments_at(grantor: &dyn Host, holder: &str, room: &str, profile: &str) -> Result<Vec<(String, Made)>, String> {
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
            out.push((a, Made::of(&v)));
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
    let local = crate::local_ref(grantor, "dms-reader", &[room, holder, profile]);
    grantor.order(&json!([
        { "op": "create", "ref": local, "room": room, "types": { ASSIGNMENT: { "profile": profile } } },
        { "op": "link", "reference": LINK_HOLDER, "from": local, "to": holder },
    ]))?;
    Ok(true)
}

/// Ends the assignments of `profile` for `holder` at `room` that the module made; how many.
pub fn revoke(grantor: &dyn Host, room: &str, holder: &str, profile: &str) -> Result<usize, String> {
    end(grantor, room, holder, profile, true)
}

/// Ends the assignments of `profile` for `holder` at `room` that the module made, with `ours_only`
/// those alone, else also those made by hand; never one of another origin; how many.
fn end(grantor: &dyn Host, room: &str, holder: &str, profile: &str, ours_only: bool) -> Result<usize, String> {
    let ours: Vec<Value> = assignments_at(grantor, holder, room, profile)?
        .into_iter()
        .filter(|(_, made)| *made == Made::Module || (*made == Made::Hand && !ours_only))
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
    let mut out = vec![];
    for r in all_ends(reader, id, view, END_CHANNEL_READERS)? {
        // a reader linked twice (an earlier version let a second link through) is named once
        if out.contains(&r) {
            continue;
        }
        if reader.get(&r).is_ok() && assignments_at(reader, &r, &room, CHANNEL_READER)?.is_empty() {
            out.push(r);
        }
    }
    Ok(out)
}

/// The hook `keepReaders` (phase `after`, on `link` and `unlink` of `dms:Channel` at the end
/// `channelReaders`), acting as the carrier `readers` (`grantor`):
/// - a reader linked: its assignment of `dms:channelReader` at the channel's room, when that room
///   is one the module made ([`crate::channel::is_dms_room`]); none while the channel has no room.
///   Then every assignment of it to the deprecated `dms:sourceReader` there ends (also one an
///   administrator made): the reader reads on under `dms:channelReader`;
/// - a reader unlinked: the module's assignments of it there end (`dms:channelReader`, and
///   `dms:sourceReader` of an earlier version), once no link names it any more (an earlier version
///   let a second link of the same reader through; `guardChannel` refuses it since 0.7.0-alpha.32).
///
/// The room is linked only by the module's code, before any reader (`createChannel`); the
/// lifecycle hook links no readers, so it grants nothing. The view is read as `grantor`, which
/// reads channels but not the deprecated `dms:ScanSource`; whether the channel is a scan source of
/// an earlier version is read as `system`.
pub fn keep_readers(grantor: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let s = |k: &str| params.get(k).and_then(Value::as_str).unwrap_or("");
    let (on, id, other) = (s("on"), s("id"), s("other"));
    // a channel deleted in the order leaves nothing to keep here
    let Ok(view) = grantor.get(id) else {
        return Ok(json!({}));
    };
    if !has_type(&view, CHANNEL) {
        return Ok(json!({}));
    }
    if listed(&view, crate::END_CHANNEL_ROOM).is_empty() {
        return Ok(json!({ "granted": 0, "revoked": 0 }));
    }
    let (mut granted, mut revoked) = (0, 0);
    // after an unlink: whether a link still names the reader (read once per call)
    let still_named = on == "unlink" && all_ends(grantor, id, &view, END_CHANNEL_READERS)?.iter().any(|r| r == other);
    match on {
        // a grant only at the channel's one room: none at a channel whose view lists two (a second
        // link standing inside an order), which `Channel::of` reads as no room
        "link" => {
            if let Some(room) = crate::channel::Channel::of(&view)
                .and_then(|c| c.room)
                .filter(|r| crate::channel::is_dms_room(grantor, r))
            {
                if grant(grantor, &room, other, CHANNEL_READER)? {
                    granted += 1;
                }
                // the deprecated profile goes once the one that stays is there
                revoked += end(grantor, &room, other, SOURCE_READER, false)?;
            }
        }
        // a reader removed loses the module's assignments at every room the channel lists, once
        // no link names it any more (a reader linked twice by an earlier version keeps them while
        // one link stays)
        "unlink" if still_named => {}
        "unlink" => {
            for room in listed(&view, crate::END_CHANNEL_ROOM) {
                revoked += revoke(grantor, &room, other, CHANNEL_READER)?;
                revoked += revoke(grantor, &room, other, SOURCE_READER)?;
            }
        }
        _ => {}
    }
    // a reader removed from the channel is removed from the scan source's former list as well, so
    // that the upgrade does not name it again
    if on == "unlink"
        && !still_named
        && let Ok(full) = system.get(id)
        && has_type(&full, crate::SCAN_SOURCE)
        && crate::view::all_ends(system, id, &full, crate::END_READERS)?
            .iter()
            .any(|r| r == other)
    {
        system.order(&json!([{ "op": "unlink", "id": id, "end": crate::END_READERS, "target": other }]))?;
    }
    Ok(json!({ "granted": granted, "revoked": revoked }))
}
