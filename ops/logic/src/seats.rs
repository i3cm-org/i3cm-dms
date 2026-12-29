//! The readers of a channel as holders of a seat.
//!
//! The rooms the module makes for its channels have the kind `dms:channel` (`roomKinds` in
//! `module.ts`) with two seats:
//!
//! * `readers` (`fill: "operation"`, profile `dms:readsChannel`): accounts and groups that read the
//!   channel's documents. Only the module seats and unseats them, through
//!   `setChannelReaders {room, seat, holder, change}` with `change` `seat` or `unseat`, the form in
//!   which the kernel's user interface calls the operation of a seat (`add` and `remove` are
//!   accepted as the same). The kernel derives `dms:Channel.channelReaders` from
//!   the holders (read only).
//! * `einvoice` (`fill: "grant"`, profile `dms:readsEInvoices`): accounts of drones that read
//!   e-invoices, seated by whoever may grant there (a tenant administrator); no code of the module.
//!
//! `setChannelReaders` seats or unseats one holder at the seat `readers`, as the carrier `system`
//! (it holds `grant` on `base:GroupMembership` at the module room and the rights of the seat's
//! profile), after the checks the hook on `channelReaders` made up to 0.7:
//!
//! 1. the caller is a channel admin (`create@dms:Channel` at the module room), else
//!    `dms.channel_managed`;
//! 2. the room is the room of a channel the caller reads, and the module made it (directly under
//!    the module room); an adopted channel's readers are its module's business
//!    (`dms.channel_managed`);
//! 3. the caller may read the holder (`may-caller(holder, read)`, asked of the kernel for the
//!    caller), else `object.not_found` naming the holder, as for an unknown id. The kernel checks
//!    reading first on purpose, so that nothing leaks; the account of an agent a person invited
//!    lies in a park room nobody reads, so such an agent is never seated.
//!
//! An agent a person invited, as the caller, is refused by the module itself: `may-caller` is
//! always false for such a caller, so the third check answers `object.not_found` naming the holder
//! (or the first `dms.channel_managed`, when the agent lacks `create@dms:Channel` at the module
//! room); no order is sent. Seating a holder already seated, or unseating one not seated, writes
//! nothing. The answer is `{channel, readers}`: the channel and the holders of the seat after the
//! change.

use serde_json::{Value, json};

use crate::channel::{channels_at, is_dms_room};
use crate::view::{attribute, listed};
use crate::{CHANNEL, Host, SEAT_READERS, bad_param, error, holders_of, module_room, not_found, read_as_caller, required};

pub fn set_channel_readers(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let room = required(params, "room", "give the id of the channel's room")?;
    let seat = required(params, "seat", "give the seat: readers")?;
    let holder = required(params, "holder", "give the id of the account or group")?;
    let change = required(params, "change", "give seat or unseat")?;
    if seat != SEAT_READERS {
        return Err(bad_param(
            "seat",
            "setChannelReaders seats only the readers",
            "give seat readers; the seat einvoice is granted directly by an administrator",
        ));
    }
    let add = match change {
        "seat" | "add" => true,
        "unseat" | "remove" => false,
        _ => return Err(bad_param("change", "expected seat or unseat", "give seat or unseat")),
    };
    let module = module_room(system)?;
    if !caller.may(&module, &format!("create@{CHANNEL}"))? {
        return Err(managed("naming the readers of a channel needs dms:channelAdmin"));
    }
    let Ok(room_view) = system.get(room) else {
        return Err(not_found(room));
    };
    // the room of exactly one channel: a room is the room of one channel only, and one that lists
    // two (a second link standing inside an order) decides for neither
    let channels = channels_at(system, room, &room_view);
    if channels.len() > 1 {
        return Err(crate::channel::second_target(crate::END_CHANNEL));
    }
    let Some(channel) = channels.into_iter().next() else {
        return Err(bad_param(
            "room",
            "not the room of a channel",
            "give the room of a channel (its channelRoom)",
        ));
    };
    read_as_caller(caller, &channel)?;
    if !is_dms_room(system, room) {
        return Err(managed(
            "readers are named only at a channel with a room made by dms; who reads an adopted channel is answered by the module that owns it",
        ));
    }
    // false for every holder when the caller is an agent a person invited
    if !caller.may_caller(holder, "read")? {
        return Err(not_found(holder));
    }
    let mut readers = holders_of(system, room, SEAT_READERS)?;
    let seated = readers.iter().any(|h| h == holder);
    if add && !seated {
        system.order(&json!([{ "op": "seat", "room": room, "seat": SEAT_READERS, "holder": holder }]))?;
        readers.push(holder.to_string());
    } else if !add && seated {
        system.order(&json!([{ "op": "unseat", "room": room, "seat": SEAT_READERS, "holder": holder }]))?;
        readers.retain(|h| h != holder);
    }
    Ok(json!({ "channel": channel, "readers": readers }))
}

fn managed(why: &str) -> String {
    error(
        "dms.channel_managed",
        "the readers of a channel are set by a channel admin through the module",
        json!({ "what": "channelReaders", "hint": why }),
    )
}

// ---------------------------------------------------------------------------------------------
// The readers of earlier versions become holders of the seat (upgrade hook `upgradeChannels`)

/// The kernel's assignment type.
pub const ASSIGNMENT: &str = "base:Assignment";
/// The `origin` the kernel gives assignments made by the module's code.
pub const ORIGIN: &str = "module:dms";
/// The profile of a channel's readers up to 0.7 (deprecated since 0.8.0): one assignment per
/// reader at the channel's room, made by the module from `channelReaders`.
pub const CHANNEL_READER: &str = "dms:channelReader";
/// The profile of a scan source's readers before 0.7.0-alpha.3 (deprecated, without rights since
/// 0.7.0-alpha.12); up to 0.7 `upgradeStock` replaced its assignments by [`CHANNEL_READER`].
pub const SOURCE_READER: &str = "dms:sourceReader";
/// The named filter over the assignments of both former reader profiles.
pub const FILTER_READER_ASSIGNMENTS: &str = "@dms:upgradeReaderAssignments";

/// What the upgrade hook did with the readers of earlier versions.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Former {
    /// Holders seated at the seat `readers` (each once per room).
    pub seated: u64,
    /// Former readers that held the seat already.
    pub present: u64,
    /// Assignments of the former profiles ended, each after its holder was seated.
    pub ended: u64,
    /// Assignments of the former profiles left as they are (see [`former_assignments`]).
    pub left: u64,
}

impl Former {
    pub fn to_json(&self) -> Value {
        json!({ "seated": self.seated, "present": self.present, "ended": self.ended, "left": self.left })
    }
    pub fn from_json(v: &Value) -> Former {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        Former {
            seated: n("seated"),
            present: n("present"),
            ended: n("ended"),
            left: n("left"),
        }
    }
}

/// Whether `holder`, read as `system`, can hold the seat: a carrier the module reads (an account or
/// group; the account of an agent a person invited lies in a park room no one reads) that is no
/// seat group of the kernel's.
fn seatable(system: &dyn Host, holder: &str) -> bool {
    system.get(holder).is_ok_and(|v| {
        attribute(&v, "base:Group", "seat")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
    })
}

/// The seat operations that seat `holders` at the seat `readers` of `room`, as the carrier
/// `system` (seated: the holders the seat had before, extended with those planned): holders the
/// carrier cannot seat are passed over, holders seated already are counted.
pub fn seat_ops(system: &dyn Host, room: &str, holders: &[String], seated: &mut Vec<String>, former: &mut Former) -> Vec<Value> {
    let mut ops = vec![];
    for h in holders {
        if seated.contains(h) {
            former.present += 1;
            continue;
        }
        if !seatable(system, h) {
            continue;
        }
        ops.push(json!({ "op": "seat", "room": room, "seat": SEAT_READERS, "holder": h }));
        seated.push(h.clone());
        former.seated += 1;
    }
    ops
}

/// The former list `readers` of a scan source of an earlier version that is not frozen (`view`, the
/// channel `id`), each reader once; empty for any other channel.
pub fn former_list(system: &dyn Host, id: &str, view: &Value) -> Result<Vec<String>, String> {
    if !crate::view::has_type(view, crate::SCAN_SOURCE) || crate::view::is_frozen(view) {
        return Ok(vec![]);
    }
    let mut list = crate::view::all_ends(system, id, view, crate::END_READERS)?;
    let mut seen = std::collections::HashSet::new();
    list.retain(|r| seen.insert(r.clone()));
    Ok(list)
}

/// The readers of the channel `id` (its `view`, read before its room got the kind) that are to
/// hold the seat: the accounts and groups `channelReaders` linked up to 0.7 and the former list
/// ([`former_list`]); each once. The view must be read before the room gets its kind: the kernel
/// then writes `channelReaders` from the seat's holders (none yet) and ends the links of earlier
/// versions.
pub fn named_readers(system: &dyn Host, id: &str, view: &Value, list: &[String]) -> Result<Vec<String>, String> {
    let mut named = crate::view::all_ends(system, id, view, crate::END_CHANNEL_READERS)?;
    named.extend(list.iter().cloned());
    let mut seen = std::collections::HashSet::new();
    named.retain(|r| seen.insert(r.clone()));
    Ok(named)
}

/// A section of the readers phase of `upgradeChannels`: the assignments of `dms:channelReader` and
/// `dms:sourceReader` (named filter [`FILTER_READER_ASSIGNMENTS`], read as the carrier `readers`,
/// which reads and ends assignments) after `after`, one page. An assignment is converted when
///
/// - the module made it (`origin` `module:dms`) or a person did (no `origin`): one of another
///   origin (the copy of an invited agent, a rule) only its person, a tenant administrator or the
///   kernel may end;
/// - it is not frozen and has no `profileRooms`;
/// - its room is the room of a channel the module made (directly under the module room), with the
///   kind `dms:channel` and not frozen;
/// - its holder can hold the seat (read as `system`: live, an account or group, no seat group).
///
/// Then its holder is seated at the seat `readers` of that room (unless it holds it already), in
/// one order of the carrier `system` for the whole page, and only after that order the
/// assignments end, in one order of the carrier `readers`: a reader holds the seat before its
/// former assignment ends, so it never loses access in between. Any other assignment is left and
/// counted (`left`) for an administrator. Converted assignments are gone, so a later run passes
/// over them: the phase is safe to run again. Returns the cursor of the next page.
pub fn former_assignments(
    system: &dyn Host,
    readers: &dyn Host,
    after: Option<&str>,
    limit: u32,
    former: &mut Former,
) -> Result<Option<String>, String> {
    let mut q = json!({ "where": FILTER_READER_ASSIGNMENTS, "limit": limit });
    if let Some(a) = after {
        q["after"] = json!(a);
    }
    let page = readers.query(ASSIGNMENT, &q)?;
    let ids: Vec<String> = page
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
        .collect();
    if ids.is_empty() {
        return Ok(page.get("next").and_then(Value::as_str).map(String::from));
    }
    let module = module_room(system)?;
    // per room: whether it takes seats, and its holders as planned so far
    let mut rooms: std::collections::HashMap<String, Option<Vec<String>>> = std::collections::HashMap::new();
    let (mut seats, mut ends) = (vec![], vec![]);
    for id in &ids {
        let Ok(v) = readers.get(id) else { continue };
        let profile = attribute(&v, ASSIGNMENT, "profile").and_then(Value::as_str).unwrap_or("");
        if profile != CHANNEL_READER && profile != SOURCE_READER {
            continue;
        }
        let origin = attribute(&v, ASSIGNMENT, "origin").and_then(Value::as_str).unwrap_or("");
        let profile_rooms = attribute(&v, ASSIGNMENT, "profileRooms").and_then(Value::as_bool).unwrap_or(false);
        let room = crate::view::rooms_of(&v).into_iter().next();
        let holder = listed(&v, "holder").into_iter().next();
        let (Some(room), Some(holder)) = (room, holder) else {
            former.left += 1;
            continue;
        };
        if !(origin.is_empty() || origin == ORIGIN) || profile_rooms || crate::view::is_frozen(&v) {
            former.left += 1;
            continue;
        }
        if !rooms.contains_key(&room) {
            let takes = match system.get(&room) {
                Ok(rv) => {
                    !crate::view::is_frozen(&rv)
                        && crate::view::room_parent(&rv).contains(&module)
                        && attribute(&rv, crate::ROOM, "kind").and_then(Value::as_str) == Some(crate::KIND_CHANNEL)
                }
                Err(e) if crate::is_not_found(&e) => false,
                Err(e) => return Err(e),
            };
            let holders = if takes {
                Some(holders_of(system, &room, SEAT_READERS)?)
            } else {
                None
            };
            rooms.insert(room.clone(), holders);
        }
        let Some(Some(seated)) = rooms.get_mut(&room) else {
            former.left += 1;
            continue;
        };
        if !seated.contains(&holder) && !seatable(system, &holder) {
            former.left += 1;
            continue;
        }
        seats.extend(seat_ops(system, &room, std::slice::from_ref(&holder), seated, former));
        ends.push(json!({ "op": "delete", "id": id }));
        former.ended += 1;
    }
    if !seats.is_empty() {
        system.order(&Value::Array(seats))?;
    }
    if !ends.is_empty() {
        readers.order(&Value::Array(ends))?;
    }
    Ok(page.get("next").and_then(Value::as_str).map(String::from))
}
