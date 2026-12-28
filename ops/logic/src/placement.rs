//! `guardPlacement`, a hook before `place` and `remove` of a document (also of another module's
//! subtype, such as a mail), in the identity of whoever moves it.
//!
//! Not declared yet: the kernel runs no hooks on `place` and `remove` so far (its module check
//! refuses them). Until it does, moves past `file` follow the kernel's rights alone. The input below
//! is the shape the module expects; check it against the kernel when the hooks come.
//!
//! The kernel lets anyone with `place` and `remove` in the rooms move an object; a profile of
//! another module may give a person those rights without types. The module's own way to file
//! documents is `file`, whose checks this hook holds for every other move:
//!
//! * the module's reserved rooms (the placeholder room, the work room) and the rooms of the
//!   module's channels (directly under the module room `dms`; also the room of a frozen scan source
//!   of an earlier version) take no placement and give none up (`dms.reserved_room`): a channel's
//!   documents come into its room by the filing rule only. Rooms of channels other modules adopted
//!   (a mailbox) are that module's business;
//! * a document that is not frozen is moved only by an identity that may write it
//!   (`write@dms:Document`, the document's own type of `dms`, not every part it carries):
//!   placing opens it to the readers of the room, and without the write right that would be a way
//!   from reading to deleting (`rights.denied`).
//!
//! The module's carriers pass. Placements by placement rules and through a whole do not run the
//! hook, and a `before` hook cannot move parts and images along: `file` and `alignRooms` do that.
//!
//! Input as the kernel gives it: `{object, room, by, on}` (`on`: `place` or `remove`), all ids;
//! `by`, the acting account, is always set, and the hook decides by it alone.

use serde_json::{Value, json};

use crate::channel::is_dms_room;
use crate::view::is_frozen;
use crate::{DOCUMENT, Host, channel_room, error, is_channel_room, required, reserved_room, reserved_rooms};

pub fn guard_placement(caller: &dyn Host, system: &dyn Host, carriers: &[String], params: &Value) -> Result<Value, String> {
    let ok = Ok(json!({}));
    let by = required(params, "by", "the kernel names the acting account")?;
    if carriers.iter().any(|c| c == by) {
        return ok;
    }
    let object = required(params, "object", "the kernel names the object moved")?;
    let room = required(params, "room", "the kernel names the room")?;
    if reserved_rooms(system)?.iter().any(|r| r == room) {
        return Err(reserved_room("room", room));
    }
    if is_dms_room(system, room) && system.get(room).is_ok_and(|v| is_channel_room(system, room, &v)) {
        return Err(channel_room("room", room));
    }
    let view = system.get(object)?;
    if !is_frozen(&view) && !caller.may(object, &format!("write@{DOCUMENT}"))? {
        return Err(error(
            "rights.denied",
            "moving a document needs the right to write it",
            json!({ "id": object, "art": "write", "type": DOCUMENT, "hint": "file the document with dms:file, as a clerk who may write it" }),
        ));
    }
    ok
}
