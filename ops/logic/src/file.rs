//! Checks of `file {id, room, from?} -> {id, rooms}`: placing a document in a room through the
//! module, moved by the carrier `system`.
//!
//! In this order, so that a caller learns nothing about rooms they have no rights in:
//!
//! 1. the caller reads the object, and it is a `dms:Document`;
//! 2. the caller is a clerk in `room` and in `from` (`create@dms:Binder` asked at the room, see
//!    [`is_clerk_in`]); both are rooms (read as the carrier, a room the carrier cannot read counts
//!    as no right); `from` is a room of the document;
//! 3. a document that is not frozen also needs the write right on it: placing gives the object
//!    every right of the target room;
//! 4. refused: a part (it lies where its whole lies), a type of another module (moved by its own
//!    module), the placeholder room `dms-nobody`, the work room (once the tenant has it) and the
//!    room of a scan source as `room` or `from` (documents get there only through `source`).
//!
//! A document already in `room` (without `from`) needs no move: success without writing.
//! The rooms of the document are read as the carrier (a clerk may not read every room of a
//! document), the questions are asked as the caller. Then the carrier `system` places the document
//! (`place`) or moves it (`move` with `from`). Errors of the kernel pass through unchanged:
//! `object.last_room`, and `placement.owned` for a placement the document has through its whole.

use serde_json::{Value, json};

use crate::view::{has_type, is_frozen, listed, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_SCAN_SOURCE, Host, ROOM, bad_param, error, is_clerk_in, opt_str, required,
    reserved_room, reserved_rooms,
};

/// A checked request of `file`.
#[derive(Debug, PartialEq, Eq)]
pub struct Filing {
    pub id: String,
    pub room: String,
    pub from: Option<String>,
    /// The document lies in `room` already and nothing is taken out: nothing to write.
    pub unchanged: bool,
}

pub fn check_file(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Filing, String> {
    let id = required(params, "id", "give the id of the document")?;
    let room = required(params, "room", "give the id of the room to place the document in")?;
    let from = opt_str(params, "from")?;
    if from == Some(room) {
        return Err(bad_param(
            "from",
            "room and from are the same",
            "leave out from to place the document",
        ));
    }
    // 1: the object
    caller.get(id)?;
    let view = system.get(id)?;
    if !has_type(&view, DOCUMENT) {
        return Err(error(
            "dms.not_a_document",
            "only documents are filed",
            json!({ "id": id, "hint": "images and records follow their document; file the document" }),
        ));
    }
    // 2: the rooms, rights first
    let mut rooms_read = vec![];
    for r in std::iter::once(room).chain(from) {
        if !is_clerk_in(caller, r)? {
            return Err(denied(id, "filing needs the profile dms:clerk in the room", r));
        }
        let rv = match system.get(r) {
            Ok(v) if has_type(&v, ROOM) => v,
            Ok(_) => {
                let param = if r == room { "room" } else { "from" };
                return Err(bad_param(param, "the object is not a room", "give the id of a room"));
            }
            Err(_) => return Err(denied(id, "filing needs the profile dms:clerk in the room", r)),
        };
        rooms_read.push((r, rv));
    }
    let current = rooms_of(&view);
    if let Some(f) = from
        && !current.iter().any(|c| c == f)
    {
        return Err(bad_param(
            "from",
            "the document does not lie in this room",
            "give one of the document's rooms as from, or leave it out to add a room",
        ));
    }
    if from.is_some() && current.iter().any(|c| c == room) {
        return Err(bad_param(
            "from",
            "the document lies in room already",
            "leave out from to keep both rooms, or file into another room",
        ));
    }
    // 3: the document itself
    if !is_frozen(&view) && !caller.may(id, "write")? {
        return Err(denied(id, "filing a document that is not frozen needs the right to write it", id));
    }
    // 4: what is never filed
    if !listed(&view, END_CONTAINER).is_empty() || !listed(&view, END_CONTAINER_OF).is_empty() {
        return Err(error(
            "dms.part_follows_whole",
            "a part lies where its whole lies",
            json!({ "id": id, "hint": "file the whole; its parts follow it" }),
        ));
    }
    if let Some(t) = foreign_type(&view) {
        return Err(error(
            "dms.foreign_type",
            "the object has a type of another module",
            json!({ "id": id, "type": t, "hint": "the object is moved by its own module" }),
        ));
    }
    let reserved = reserved_rooms(system)?;
    for (r, rv) in &rooms_read {
        if reserved.iter().any(|x| x == r) || !listed(rv, END_SCAN_SOURCE).is_empty() {
            return Err(reserved_room(if *r == room { "room" } else { "from" }, r));
        }
    }
    let unchanged = from.is_none() && current.iter().any(|c| c == room);
    Ok(Filing {
        id: id.into(),
        room: room.into(),
        from: from.map(String::from),
        unchanged,
    })
}

/// `file {id, room, from?} -> {id, rooms: [id]}`: the checks above, then the move as the carrier
/// `system`; `rooms` as the carrier reads them afterwards.
pub fn file(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let f = check_file(caller, system, params)?;
    if !f.unchanged {
        let op = match &f.from {
            Some(from) => json!({ "op": "move", "id": f.id, "room": f.room, "from": from }),
            None => json!({ "op": "place", "id": f.id, "room": f.room }),
        };
        system.order(&json!([op]))?;
    }
    let rooms = rooms_of(&system.get(&f.id)?);
    Ok(json!({ "id": f.id, "rooms": rooms }))
}

/// The first type of the object outside this module, if any.
fn foreign_type(view: &Value) -> Option<String> {
    view.get("types")?
        .as_array()?
        .iter()
        .filter_map(|t| t.get("type").and_then(Value::as_str))
        .find(|t| !t.starts_with("dms:"))
        .map(String::from)
}

fn denied(id: &str, description: &str, at: &str) -> String {
    error(
        "rights.denied",
        description,
        json!({ "id": id, "at": at, "hint": "use an account with the profile dms:clerk in that room" }),
    )
}
