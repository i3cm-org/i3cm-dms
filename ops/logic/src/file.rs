//! Checks of `file {id, room, from?} -> {id, rooms}`: placing a document in a room through the
//! module, moved by the carrier `system`.
//!
//! In this order, so that a caller learns nothing about rooms they have no rights in:
//!
//! 1. the caller reads the object, and it is a `dms:Document`;
//! 2. the caller may write documents in `room` and in `from`; both are rooms (read as the carrier,
//!    a room the carrier cannot read counts as no right); `from` is a room of the document;
//! 3. a document that is not frozen also needs the write right on it: placing gives the object
//!    every right of the target room;
//! 4. refused: a part (it lies where its whole lies), a type of another module (moved by its own
//!    module), the work room and the room of a scan source as `room` or `from` (documents get there
//!    only through `source`).
//!
//! A document already in `room` (without `from`) needs no move: success without writing.
//! The rooms of the document are read as the carrier (a clerk may not read every room of a
//! document), the questions are asked as the caller.

use serde_json::{Value, json};

use crate::view::{has_type, is_frozen, listed, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_SCAN_SOURCE, Host, ROOM, WORK_ROOM, bad_param, error, may_write_documents_in, opt_str,
    required,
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
        if !may_write_documents_in(caller, r)? {
            return Err(denied(id, "filing needs the right to write documents in the room", r));
        }
        let rv = match system.get(r) {
            Ok(v) if has_type(&v, ROOM) => v,
            Ok(_) => {
                let param = if r == room { "room" } else { "from" };
                return Err(bad_param(param, "the object is not a room", "give the id of a room"));
            }
            Err(_) => return Err(denied(id, "filing needs the right to write documents in the room", r)),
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
    let work = system
        .rooms()?
        .get(WORK_ROOM)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| {
            error(
                "dms.no_work_room",
                "the work room dms/work is missing in this tenant",
                json!({ "hint": "activate the module again" }),
            )
        })?;
    for (r, rv) in &rooms_read {
        if *r == work || !listed(rv, END_SCAN_SOURCE).is_empty() {
            return Err(error(
                "dms.reserved_room",
                "the room is reserved",
                json!({ "room": r, "hint": "the work room holds records only; a document comes into the room of a scan source through source" }),
            ));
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
