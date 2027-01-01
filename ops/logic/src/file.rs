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
//!    room of a scan source as `room` or `from` (documents get there only through `source`);
//! 5. a document with loose images or parts ([`loose`](crate::loose)): they come along. The
//!    module plans their alignment with the rooms the document will have (its rooms, plus `room`,
//!    minus `from`), at most 50 movements and 500 objects read, and the caller needs the right to
//!    write each loose object it takes along, unless the caller is a clerk in a room the document
//!    lies in already (more than 500 loose objects to check one by one: `dms.too_many_loose`).
//!    Only the module's own loose objects count ([`is_loose_of`](crate::loose::is_loose_of)):
//!    objects that others link to the document by `of` or `containerOf` are passed over and never
//!    block filing. To count them, `file` first reads each object at the ends `looseImages` and
//!    `looseParts` once (up to 501 of its own), before the plan reads at most 500 of them again;
//!    the 500 reads of the plan bound the movements, not this count.
//!
//! A document already in `room` (without `from`) needs no move. The move of the document and the
//! movements of its loose objects go in one order of the carrier `system`: either all happen or
//! none. The answer then names `placed` and `removed`, `skipped` for objects passed over (see
//! [`Alignment`]), and `more` with `next` when some are left: `dms:alignRooms` with `next` aligns
//! the rest (a second `file` with the same `from` would fail, the document is no longer there).
//! The rooms of the document are read as the carrier (a clerk may not read every room of a
//! document), the questions are asked as the caller. The carrier places the document (`place`) or
//! moves it (`move` with `from`). Errors of the kernel pass through unchanged: `object.last_room`,
//! and `placement.owned` for a placement the document has through its whole.
//!
//! **Parts and images leave `from` too** (since 0.7.0-alpha.21). The kernel ends only the
//! placements of the parts and images through their whole; one created in the document's first
//! room keeps its own placement there. `file` with `from` walks them (at every level, also those
//! of the loose objects, [`crate::follow::followers`]) in the same order: a follower with a
//! placement of its own in `from` gets one in `room` first, where it has none, then loses the one
//! in `from`; the loose objects of parts and loose objects are placed in every room the document
//! will lie in and leave `from`. They are moved by the carrier `system` without a right of the
//! caller per follower: they are parts of the document the caller files. At most 250 movements
//! in all, 500 reads and 2.5 s of module time per call (counted from the start of the call); the
//! rest goes on with `dms:alignRooms` and `next` (`from`, `room`, `walk`), after the loose objects.
//! A follower the module cannot move (a type of another module, one it cannot read) is passed over
//! with everything below it; the rest moves, and the answer says `followers.left: true` with the
//! ids the caller may read (`skipped`, `skippedCount`, `moreHidden`). Once the obstacle is gone,
//! `dms:alignRooms {id, from, room}` takes them out of the room left.
//!
//! The kernel's view tells no provenance of a placement: a part's own placement in the room its
//! document leaves is removed whoever made it (the part gets one in `room`). A part cannot stay
//! alone in a room its document leaves; whoever wants it there places it again afterwards.
//! Placements in rooms the carrier cannot read are not in its view and stay.

use serde_json::{Value, json};

use crate::loose::{
    ALIGN_PER_CALL, Alignment, MAX_LOOSE_CHECK, check_loose_count, check_loose_writes, clerk_in_any, count_own_loose, loose_objects,
};
use crate::view::{has_type, is_frozen, listed, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_CONTAINER_OF, Host, ROOM, bad_param, channel_room, error, is_channel_room, is_clerk_in, opt_str, required,
    reserved_room, reserved_rooms,
};

/// A checked request of `file`.
#[derive(Debug, PartialEq, Eq)]
pub struct Filing {
    pub id: String,
    pub room: String,
    pub from: Option<String>,
    /// The document lies in `room` already and nothing is taken out: nothing to move.
    pub unchanged: bool,
    /// The number of the module's own loose images and parts at the document (counted up to one
    /// more than the most that are checked one by one).
    pub loose: usize,
    /// The movements of the loose objects, planned for the rooms after the move.
    pub alignment: Alignment,
}

pub fn check_file(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Filing, String> {
    Ok(checked_file(caller, system, params)?.0)
}

/// [`check_file`], with the carrier's view of the document and the rooms it will lie in.
fn checked_file(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<(Filing, Value, Vec<String>), String> {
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
    // 1: the object; an id the caller cannot read is one answer, whether it exists or not
    let view = crate::read_both(caller, system, id)?;
    if !crate::view::is_document(&view) {
        return Err(not_a_document(id));
    }
    // 2: the rooms, rights first; a refusal that a protected room stands behind is the kernel's
    // `room.protected` ([`crate::protection`])
    let mut rooms_read = vec![];
    for r in std::iter::once(room).chain(from) {
        if !is_clerk_in(caller, r)? {
            let art = if r == room { "place" } else { "remove" };
            let denied = denied(id, "filing needs the profile dms:clerk in the room", r);
            // asked about only when the caller reads the room it named: an id tells nobody else
            // whether a room exists or is protected
            return Err(match caller.get(r) {
                Ok(_) => crate::protection::or_protected(&[caller, system], &[r.to_string()], art, denied),
                Err(e) if crate::protection::unseen(&e) => denied,
                Err(e) => e,
            });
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
    // 3: the document itself
    // write on the document's own type only: a document of an earlier version still carries an
    // attached record type (rendition, unpacking attempt) until `upgradeStock` detaches it, and a
    // plain `write` would ask for every explicit type of the object
    if !is_frozen(&view) && !caller.may(id, &format!("write@{DOCUMENT}"))? {
        let denied = denied(id, "filing a document that is not frozen needs the right to write it", id);
        // written through any unprotected room of the document: only every room protected is
        // the protection's refusal
        return Err(crate::protection::or_all_protected(
            &[caller, system],
            &rooms_of(&view),
            "write",
            denied,
        ));
    }
    // 4: what is never filed
    check_movable(system, &view, id)?;
    let reserved = reserved_rooms(system)?;
    for (r, rv) in &rooms_read {
        let param = if *r == room { "room" } else { "from" };
        if is_channel_room(system, r, rv) {
            return Err(channel_room(param, r));
        }
        if reserved.iter().any(|x| x == r) {
            return Err(reserved_room(param, r));
        }
    }
    // 5: the loose objects come along; only the module's own count (others may link objects of
    // theirs to the document, which must not block filing it)
    let mut target: Vec<String> = current.iter().filter(|c| Some(c.as_str()) != from).cloned().collect();
    if !target.iter().any(|c| c == room) {
        target.push(room.to_string());
    }
    let (own, alignment) = plan_loose(caller, system, id, &view, &current, &target)?;
    let unchanged = from.is_none() && current.iter().any(|c| c == room);
    Ok((
        Filing {
            id: id.into(),
            room: room.into(),
            from: from.map(String::from),
            unchanged,
            loose: own,
            alignment,
        },
        view,
        target,
    ))
}

/// `file {id, room, from?} -> {id, rooms: [id], placed?, removed?, more?: true, next?, skipped?}`:
/// the checks above, then the move and the alignment of the loose objects as the carrier `system`
/// in one order; `rooms` as the carrier reads them afterwards. `placed`, `removed` (and `more`,
/// `next`, `skipped`) only at a document with loose objects.
pub fn file(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    // the call's clock starts here: the walk of the followers counts the checks and the loose
    // objects' plan too
    let began = system.millis();
    let (f, view, target) = checked_file(caller, system, params)?;
    let mut ops = vec![];
    if !f.unchanged {
        ops.push(match &f.from {
            Some(from) => json!({ "op": "move", "id": f.id, "room": f.room, "from": from }),
            None => json!({ "op": "place", "id": f.id, "room": f.room }),
        });
    }
    ops.extend(f.alignment.ops.iter().cloned());
    // the parts and images (at every level) leave `from` with the document (since 0.7.0-alpha.21)
    let vacated: Vec<String> = f.from.iter().cloned().collect();
    let leaving = Leaving {
        vacated: &vacated,
        room: &f.room,
        began,
        owner: None,
    };
    let followers = leaving.walk(system, &f.id, &view, &target, &f.alignment, None, ops.len())?;
    ops.extend(followers.ops.iter().cloned());
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    let rooms = rooms_of(&system.get(&f.id)?);
    let mut out = json!({ "id": f.id, "rooms": rooms });
    leaving.answer(&mut out, caller, &f.id, f.loose, &f.alignment, &followers);
    Ok(out)
}

/// The rooms a document leaves in a call of `file` (with `from`), `releaseFromChannel`,
/// `returnToChannel` or `alignRooms` (with `from`), and the room its parts and images get a
/// placement of their own in where they lose one (since 0.7.0-alpha.21; see
/// [`crate::follow`]).
pub(crate) struct Leaving<'a> {
    pub vacated: &'a [String],
    pub room: &'a str,
    /// The start of the call on the module's clock: the walk's 2.5 s count from there.
    pub began: Option<u64>,
    /// The module whose type the document is, going on with `alignRooms` (since 0.7.0-alpha.22):
    /// its own followers are passed through ([`crate::follow::Rooms::owner`]).
    pub owner: Option<&'a str>,
}

impl Leaving<'_> {
    /// Whether the walk has anything to do for the document `view` that will lie in `target`.
    fn applies(&self, view: &Value, target: &[String]) -> bool {
        self.vacated.iter().any(|r| !target.contains(r)) && crate::follow::has_followers(view)
    }

    /// The movements of the followers of document `id` (the carrier's `view`), which will lie in
    /// `target`: nothing when the loose objects of the call did not get through (`alignment.more`:
    /// the next call walks), or when no room is left. `used`: the movements of the call so far.
    /// Read and moved as the carrier `system`, which reads every type through [`Host::all_types`].
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn walk(
        &self,
        system: &dyn Host,
        id: &str,
        view: &Value,
        target: &[String],
        alignment: &Alignment,
        resume: Option<Vec<crate::follow::Frame>>,
        used: usize,
    ) -> Result<crate::follow::Followers, String> {
        if !self.applies(view, target) {
            return Ok(Default::default());
        }
        if alignment.more {
            // the loose objects first: the next call walks the followers
            return Ok(crate::follow::Followers {
                pending: true,
                ..Default::default()
            });
        }
        crate::follow::followers(
            system,
            id,
            view,
            self.room,
            target,
            self.vacated,
            resume,
            used,
            self.began,
            self.owner,
        )
    }

    /// The fields of the answer: those about loose objects ([`loose_answer`]), `followers:
    /// {placed, removed, left?, skipped?, skippedCount?, moreHidden?}` when the walk planned
    /// movements or passed followers over, and `more` with `next`
    /// when loose objects or followers are left for `dms:alignRooms`: `next` is `{id, at}` for the
    /// loose objects, with `from` and `room` when the followers still have to move, and `walk` where
    /// their walk stopped.
    pub(crate) fn answer(
        &self,
        out: &mut Value,
        caller: &dyn Host,
        id: &str,
        loose: usize,
        alignment: &Alignment,
        followers: &crate::follow::Followers,
    ) {
        loose_answer(out, id, loose, alignment);
        self.followers_answer(out, caller, id, followers);
    }

    /// `followers` of the answer, and `more` with `next` (`from`, `room` and `walk` added to the
    /// `next` of the loose objects, if any) while the followers are not through.
    pub(crate) fn followers_answer(&self, out: &mut Value, caller: &dyn Host, id: &str, followers: &crate::follow::Followers) {
        followers.answer(out, caller);
        if let Some(f) = out.get_mut("followers").filter(|f| f.get("recover").is_some()) {
            f["recover"] = json!({ "id": id, "from": self.vacated, "room": self.room });
        }
        if followers.pending || followers.rest.is_some() {
            let mut next = out.get("next").cloned().unwrap_or_else(|| json!({ "id": id }));
            let fields = json!({ "from": self.vacated, "room": self.room });
            for (k, v) in fields.as_object().into_iter().flatten() {
                next[k] = v.clone();
            }
            if let Some(rest) = &followers.rest {
                next["walk"] = crate::follow::frames_json(rest);
            }
            out["next"] = next;
            out["more"] = json!(true);
        }
    }
}

/// The error for an object that is no document.
pub(crate) fn not_a_document(id: &str) -> String {
    error(
        "dms.not_a_document",
        "only documents are filed",
        json!({ "id": id, "hint": "images and records follow their document; file the document" }),
    )
}

/// Step 4 of `file` for the document itself, shared with the operations that release a document
/// from its channel and return it and with the move of a channel's documents: a part lies where
/// its whole lies, and an object with a type of another module is moved by that module. The types
/// are read as an identity that reads every type ([`Host::all_types`], the carrier `facets`):
/// `system`'s own view never shows another module's facet, and `system` may place every type.
pub(crate) fn check_movable(system: &dyn Host, view: &Value, id: &str) -> Result<(), String> {
    check_part(view, id)?;
    if let Some(t) = foreign_type(&system.all_types(id)?) {
        return Err(error(
            "dms.foreign_type",
            "the object has a type of another module",
            json!({ "id": id, "type": t, "hint": "the object is moved by its own module" }),
        ));
    }
    Ok(())
}

/// The first half of [`check_movable`]: a part is refused (`dms.part_follows_whole`).
pub(crate) fn check_part(view: &Value, id: &str) -> Result<(), String> {
    if !listed(view, END_CONTAINER).is_empty() || !listed(view, END_CONTAINER_OF).is_empty() {
        return Err(error(
            "dms.part_follows_whole",
            "a part lies where its whole lies",
            json!({ "id": id, "hint": "file the whole; its parts follow it" }),
        ));
    }
    Ok(())
}

/// Step 5 of `file`, shared as [`check_movable`]: the module's own loose images and parts of the
/// document (counted up to one more than [`MAX_LOOSE_CHECK`]) and the plan of their movements to
/// `target`, the rooms the document will have. The caller needs the right to write each loose
/// object the plan takes along, unless it is a clerk in one of `current`, the document's rooms now.
pub(crate) fn plan_loose(
    caller: &dyn Host,
    system: &dyn Host,
    id: &str,
    view: &Value,
    current: &[String],
    target: &[String],
) -> Result<(usize, Alignment), String> {
    let loose = loose_objects(system, id, view)?;
    let own = count_own_loose(system, &system.me()?, id, &loose, MAX_LOOSE_CHECK)?;
    let mut alignment = Alignment::default();
    if own > 0 {
        let clerk = clerk_in_any(caller, current)?;
        if !clerk {
            check_loose_count(id, own)?;
        }
        alignment.add(system, &system.me()?, id, target, &loose, 0, ALIGN_PER_CALL)?;
        if !clerk {
            check_loose_writes(caller, id, &alignment.taken)?;
        }
    }
    Ok((own, alignment))
}

/// The fields of the answer about loose objects (`placed`, `removed`, `more`, `next`, `skipped`),
/// only at a document with loose objects of its own.
pub(crate) fn loose_answer(out: &mut Value, id: &str, loose: usize, alignment: &Alignment) {
    if loose > 0 {
        for (k, v) in alignment.answer().as_object().into_iter().flatten() {
            out[k] = v.clone();
        }
        if let Some((_, at)) = &alignment.stop {
            out["next"] = json!({ "id": id, "at": at });
        }
    }
}

/// The first of `types` outside this module and the base, if any; since 0.7.0-alpha.17 the task
/// part and its marks (`tasks:Task`, `tasks:Open`, `tasks:Escalation`: a task attached to the
/// document) do not count: the document stays the module's, and the task moves with it.
pub(crate) fn foreign_type(types: &[String]) -> Option<String> {
    types
        .iter()
        .find(|t| !t.starts_with("dms:") && !t.starts_with("base:") && !crate::task::is_task_type(t))
        .cloned()
}

fn denied(id: &str, description: &str, at: &str) -> String {
    error(
        "rights.denied",
        description,
        json!({ "id": id, "at": at, "hint": "use an account with the profile dms:clerk in that room" }),
    )
}
