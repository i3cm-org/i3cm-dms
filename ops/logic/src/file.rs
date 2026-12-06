//! Checks of `file {id, room, from?} -> {id, rooms}`: placing a document in a room through the
//! module, moved by the carrier `system`.
//!
//! In the caller's identity: the caller reads the document; may write documents in `room` (and in
//! `from`); a document that is not frozen also needs the write right on it, because placing gives
//! the object every right of the target room. The rooms are read as the carrier (a clerk may not
//! read every room of a document), the questions are asked as the caller.
//!
//! Refused: a part (it lies where its whole lies), a type of another module (moved by its own
//! module), the work room and the room of a scan source as `room` or `from` (documents get there
//! only through `source`).

use serde_json::{Value, json};

use crate::view::{is_frozen, listed};
use crate::{DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_SCAN_SOURCE, Host, WORK_ROOM, bad_param, error, opt_str, required};

/// A checked request of `file`.
#[derive(Debug, PartialEq, Eq)]
pub struct Filing {
    pub id: String,
    pub room: String,
    pub from: Option<String>,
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
    caller.get(id)?;
    let view = system.get(id)?;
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
    let work = system.rooms()?.get(WORK_ROOM).and_then(Value::as_str).map(String::from);
    for r in std::iter::once(room).chain(from) {
        let source_room = || -> Result<bool, String> { Ok(!listed(&system.get(r)?, END_SCAN_SOURCE).is_empty()) };
        if work.as_deref() == Some(r) || source_room()? {
            return Err(error(
                "dms.reserved_room",
                "the room is reserved",
                json!({ "room": r, "hint": "the work room holds records only; a document comes into the room of a scan source through source" }),
            ));
        }
    }
    let art = format!("write@{DOCUMENT}");
    for r in std::iter::once(room).chain(from) {
        if !caller.may(r, &art)? {
            return Err(denied(id, "filing needs the right to write documents in the room", r));
        }
    }
    if !is_frozen(&view) && !caller.may(id, "write")? {
        return Err(denied(id, "filing a document that is not frozen needs the right to write it", id));
    }
    Ok(Filing {
        id: id.into(),
        room: room.into(),
        from: from.map(String::from),
    })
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
