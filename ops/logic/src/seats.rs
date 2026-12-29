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
