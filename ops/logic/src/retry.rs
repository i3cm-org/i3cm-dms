//! Checks of `retry {id, what: "render" | "unpack"}` and `sweepRecords {after?}`.
//!
//! `retry`: the caller reads the document and may write documents in at least one of its rooms; the
//! rooms are read as the carrier, the question is asked per room as the caller. The same for
//! frozen and other documents; renderers, unpackers and importers have no such right. A document
//! that is gone leaves only its record to delete; that needs the right of `sweepRecords`.
//!
//! `sweepRecords`: the caller may write documents in the module room.

use serde_json::{Value, json};

use crate::view::rooms_of;
use crate::{DOCUMENT, Host, bad_param, error, is_not_found, module_room, opt_str, required};

/// What `retry` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Render,
    Unpack,
}

/// A checked request of `retry`.
#[derive(Debug, PartialEq, Eq)]
pub enum Retry {
    /// The document is gone: delete its record, answer `done: "document_gone"`.
    Gone { id: String, what: What },
    /// Go on; `rooms` as the carrier read them.
    Proceed { id: String, what: What, rooms: Vec<String> },
}

pub fn check_retry(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Retry, String> {
    let id = required(params, "id", "give the id of the document")?;
    let what = match required(params, "what", "give what to start again: render or unpack")? {
        "render" => What::Render,
        "unpack" => What::Unpack,
        _ => return Err(bad_param("what", "unknown kind of work", "use render or unpack")),
    };
    let art = format!("write@{DOCUMENT}");
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => {
            let room = module_room(caller)?;
            if !caller.may(&room, &art)? {
                return Err(denied(id));
            }
            return Ok(Retry::Gone { id: id.into(), what });
        }
        Err(e) => return Err(e),
    };
    caller.get(id)?;
    let rooms = rooms_of(&view);
    for r in &rooms {
        if caller.may(r, &art)? {
            return Ok(Retry::Proceed {
                id: id.into(),
                what,
                rooms,
            });
        }
    }
    Err(denied(id))
}

/// The cursor of a checked request of `sweepRecords`.
pub fn check_sweep(caller: &dyn Host, params: &Value) -> Result<Option<String>, String> {
    let after = opt_str(params, "after")?.map(String::from);
    let room = module_room(caller)?;
    if !caller.may(&room, &format!("write@{DOCUMENT}"))? {
        return Err(error(
            "rights.denied",
            "sweeping records needs the right to write documents in the module room",
            json!({ "hint": "use an account with the profile dms:clerk" }),
        ));
    }
    Ok(after)
}

fn denied(id: &str) -> String {
    error(
        "rights.denied",
        "starting the work again needs the right to write documents in a room of the document",
        json!({ "id": id, "hint": "use an account with the profile dms:clerk" }),
    )
}
