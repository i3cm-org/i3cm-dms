//! The loose form: images and parts of a frozen document, and parts below the fourth level.
//!
//! A frozen document takes no new parts: `@partOf` makes both ends data, and the frozen end
//! refuses the link. New images (`render`) and the files of a frozen archive (`addParts`) are
//! therefore created as objects of their own, with a plain reference to the whole and a mark. The
//! kernel also nests parts of one type at most four levels below the outermost whole
//! ([`MAX_PART_LEVEL`]): the files of an archive at the fourth level are loose parts as well.
//!
//! | whole frozen | image | part of an archive |
//! |---|---|---|
//! | reference | `Image.of` (end `looseImages`) | `Document.containerOf` (end `looseParts`) |
//! | mark | `Image.looseOf` | `Document.looseOf` |
//!
//! [`image_form`] and [`part_form`] choose the form from `frozen` of the whole (and, for a part,
//! from the level of the archive); both forms may stand
//! side by side at one whole. An image carries `document` or `of`, a part at most one of
//! `container` and `containerOf` ([`check_binding`], `dms.bad_binding`).
//!
//! `looseOf` is the id of the whole, set by the module when it creates the object and never
//! changed. It stays when the whole is gone and the reference ends; only by it do `onGone` and
//! `sweepRecords` know a loose object whose whole is gone. A plain reference can be linked by
//! anyone who may write the object, so the module counts as loose objects of a whole only those
//! whose `looseOf` names it and which the carrier created ([`is_loose_of`]); anything else at the
//! ends `looseImages` and `looseParts` is never moved or deleted as loose.
//!
//! **Rooms.** A plain reference passes no rights and no placements: the module places each loose
//! object in every room of its whole (created in the first, `place` in the others); a loose part
//! below the fourth level, when it is created, in every room of the outermost archive above it.
//! Loose objects are not frozen; a clerk in one of their rooms may change and delete them. Moving
//! the whole leaves them behind until they are aligned: `file` aligns those directly at the
//! document in the same call, [`align_rooms`] does it for any reader of the whole, and a module
//! that moves frozen documents of this module by its own rules calls it afterwards. The loose
//! parts below the fourth level hang at an archive at the fourth level, a part of a part: they
//! follow when `alignRooms` names that archive (its rooms are those of the outermost archive).
//! Moving a channel takes them along with the rest of a document's followers
//! ([`crate::follow`]).
//!
//! **Image links.** `md` of a frozen document links its loose images as
//! `loose-images/<name>/<name>` ([`relink_images`]): the view shows them in the folder
//! `loose-images` beside `images`.

use serde_json::{Value, json};

use crate::view::{all_ends, attribute, has_type, is_frozen, listed, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_DOCUMENT, END_LOOSE_IMAGES, END_LOOSE_PARTS, END_OF, Host, IMAGE, LINK_CONTAINER,
    LINK_CONTAINER_OF, LINK_IMAGE, LINK_IMAGE_OF, bad_param, error, id_list, is_not_found, opt_str, quote,
};

/// The mark of a loose object: the id of its whole.
pub const LOOSE_OF: &str = "looseOf";

/// Movements per call of `alignRooms`, and per call of `file` after its own move.
pub const ALIGN_PER_CALL: usize = 50;

/// Ids per call of `alignRooms {ids}`.
pub const MAX_ALIGN_IDS: usize = 50;

/// Loose objects checked one by one in `file` (write right each), when the caller is a clerk in
/// none of the document's rooms.
pub const MAX_LOOSE_CHECK: usize = 500;

/// Objects read per call of `alignRooms`, and by `file` for its alignment.
pub const ALIGN_READS: usize = 500;

/// Ids named in `skipped` of `alignRooms` and `file`.
pub const MAX_SKIPPED: usize = 50;

/// Loose objects deleted per call of the hook `onGone`.
pub const LOOSE_PER_GONE: usize = 50;

/// How a new image or part is bound to its whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    /// The reference linked from the new object to the whole.
    pub link: &'static str,
    /// Loose: the object gets `looseOf` and is placed in every room of the whole by the module.
    pub loose: bool,
}

/// The form of a new image: a part (`document`) of a whole that is not frozen, loose (`of`) at a
/// frozen one.
pub fn image_form(whole_frozen: bool) -> Form {
    if whole_frozen {
        Form {
            link: LINK_IMAGE_OF,
            loose: true,
        }
    } else {
        Form {
            link: LINK_IMAGE,
            loose: false,
        }
    }
}

/// The deepest level of a part below the outermost whole of its kind (`@partOf`): the kernel refuses
/// a part nested deeper (`partOf.too_deep`).
pub const MAX_PART_LEVEL: usize = 4;

/// The form of a new part of an archive: a part (`container`) of an archive that is not frozen,
/// loose (`containerOf`) at a frozen one and at an archive whose own `level` below the outermost
/// whole of its parts is [`MAX_PART_LEVEL`] or more (its parts would lie deeper than the kernel
/// nests them).
pub fn part_form(whole_frozen: bool, level: usize) -> Form {
    if whole_frozen || level >= MAX_PART_LEVEL {
        Form {
            link: LINK_CONTAINER_OF,
            loose: true,
        }
    } else {
        Form {
            link: LINK_CONTAINER,
            loose: false,
        }
    }
}

/// An image bound by `document` and `of`, or a document by `container` and `containerOf`, is
/// refused with `dms.bad_binding`: a module object has one form.
pub fn check_binding(view: &Value, id: &str) -> Result<(), String> {
    let both = |a: &str, b: &str| !listed(view, a).is_empty() && !listed(view, b).is_empty();
    let clash = if has_type(view, IMAGE) && both(END_DOCUMENT, END_OF) {
        Some(("document", "of"))
    } else if both(END_CONTAINER, END_CONTAINER_OF) {
        Some(("container", "containerOf"))
    } else {
        None
    };
    match clash {
        Some((a, b)) => Err(error(
            "dms.bad_binding",
            "the object is bound to its whole in both forms",
            json!({ "id": id, "ends": [a, b], "hint": format!("a clerk unlinks one of {a} and {b}; a loose object keeps {b}") }),
        )),
        None => Ok(()),
    }
}

/// `looseOf` of an image or document view, if set.
pub fn loose_of(view: &Value) -> Option<&str> {
    attribute(view, IMAGE, LOOSE_OF)
        .or_else(|| attribute(view, DOCUMENT, LOOSE_OF))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Whether `view` is a loose object of `whole`: its `looseOf` names the whole and the carrier
/// (account `me`) created it. Anyone who may write an object can link it to a whole by `of` or
/// `containerOf` and even set `looseOf`; only the creator is beyond reach. The module moves and
/// deletes as loose objects only those that pass.
pub fn is_loose_of(view: &Value, whole: &str, me: &str) -> bool {
    is_carriers(view, me) && loose_of(view) == Some(whole)
}

/// Whether the carrier (account `me`) created the object.
pub fn is_carriers(view: &Value, me: &str) -> bool {
    !me.is_empty() && view.get("created_by").and_then(Value::as_str) == Some(me)
}

/// The loose objects of a whole: its loose images, then its loose parts (only those directly at
/// it; parts of a loose object follow it through `@partOf`).
pub fn loose_objects(system: &dyn Host, id: &str, view: &Value) -> Result<Vec<String>, String> {
    let mut out = all_ends(system, id, view, END_LOOSE_IMAGES)?;
    out.extend(all_ends(system, id, view, END_LOOSE_PARTS)?);
    Ok(out)
}

/// The operations that put a loose object created in this order (`local`) into the rooms of its
/// whole after the first, where it was created.
pub fn place_in_rest(local: &str, rooms: &[String]) -> Vec<Value> {
    rooms
        .iter()
        .skip(1)
        .map(|r| json!({ "op": "place", "id": local, "room": r }))
        .collect()
}

/// Rewrites image links of `md` to the loose images: `![…](images/<name>/<name>)` becomes
/// `![…](loose-images/<name>/<name>)`, only in image links (`![…](…)`, also with `<…>` around the
/// target and with a title after it) and only for names in `names` (compared exactly). Plain links
/// and other text stay.
pub fn relink_images(md: &str, names: &[&str]) -> String {
    if names.is_empty() {
        return md.to_string();
    }
    let mut out = String::with_capacity(md.len() + 16);
    let mut rest = md;
    while let Some(start) = rest.find("![") {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        match image_target(tail) {
            Some((open, len)) => {
                // `open`: where the target starts in `tail`; `len`: its length
                let target = &tail[open..open + len];
                out.push_str(&tail[..open]);
                if is_listed_target(target, names) {
                    out.push_str("loose-");
                }
                out.push_str(target);
                rest = &tail[open + len..];
            }
            None => {
                out.push_str("![");
                rest = &tail[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// For text starting with `![`: the byte offset and length of the link target (without `<`), if
/// the text is an inline image link `![alt](target …)`.
fn image_target(s: &str) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 1;
    // the alt text: brackets balanced, backslash escapes skipped
    let close = loop {
        match *bytes.get(i)? {
            b'\\' => i += 2,
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' => {
                depth -= 1;
                if depth == 0 {
                    break i;
                }
                i += 1;
            }
            b'\n' if bytes.get(i + 1) == Some(&b'\n') => return None,
            _ => i += 1,
        }
    };
    if bytes.get(close + 1) != Some(&b'(') {
        return None;
    }
    let mut open = close + 2;
    while matches!(bytes.get(open), Some(&(b' ' | b'\t'))) {
        open += 1;
    }
    let angle = bytes.get(open) == Some(&b'<');
    if angle {
        open += 1;
    }
    let len = s[open..].find(|c: char| if angle { c == '>' } else { c == ')' || c.is_whitespace() })?;
    Some((open, len))
}

fn is_listed_target(target: &str, names: &[&str]) -> bool {
    let Some(rest) = target.strip_prefix("images/") else {
        return false;
    };
    names
        .iter()
        .any(|n| rest.len() == 2 * n.len() + 1 && rest.starts_with(n) && rest[n.len()..].starts_with('/') && rest.ends_with(n))
}

/// The movements of one call: places before removes per object, so that an object never loses its
/// last room. Reads at most [`ALIGN_READS`] objects per call; a call that stops early names the
/// whole and the position in its list of loose objects to go on from (`stop`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Alignment {
    pub ops: Vec<Value>,
    pub placed: usize,
    pub removed: usize,
    /// Loose objects still unread or out of step after this call: call again.
    pub more: bool,
    /// Where the call stopped: the whole and the position in its list of loose objects.
    pub stop: Option<(String, usize)>,
    /// Objects passed over (at most [`MAX_SKIPPED`] named): gone meanwhile, bound in both forms,
    /// or not a loose object of the whole (see [`is_loose_of`]).
    pub skipped: Vec<String>,
    /// The loose objects of the whole read in this call and aligned (or in step already), each with
    /// its own type as the carrier reads it ([`loose_type`]).
    pub taken: Vec<(String, &'static str)>,
    reads: usize,
}

impl Alignment {
    /// Adds the movements that bring the loose objects `loose` of `whole`, from position `at` on,
    /// into the rooms `rooms`, within `budget` movements and [`ALIGN_READS`] reads over the whole
    /// call; read as `system`, whose account is `me`. Only loose objects of `whole` move; anything
    /// else at its ends is passed over and named in `skipped`.
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        system: &dyn Host,
        me: &str,
        whole: &str,
        rooms: &[String],
        loose: &[String],
        at: usize,
        budget: usize,
    ) -> Result<(), String> {
        for (i, o) in loose.iter().enumerate().skip(at) {
            if self.more {
                return Ok(());
            }
            if self.reads >= ALIGN_READS {
                self.stop_at(whole, i);
                return Ok(());
            }
            self.reads += 1;
            let view = match system.get(o) {
                Ok(v) => v,
                Err(e) if is_not_found(&e) => {
                    self.skip(o);
                    continue;
                }
                Err(e) => return Err(e),
            };
            if check_binding(&view, o).is_err() || !is_loose_of(&view, whole, me) {
                self.skip(o);
                continue;
            }
            let have = rooms_of(&view);
            let places: Vec<&String> = rooms.iter().filter(|r| !have.contains(r)).collect();
            let removes: Vec<&String> = have.iter().filter(|r| !rooms.contains(r)).collect();
            if !(places.is_empty() && removes.is_empty()) && self.placed + self.removed >= budget {
                self.stop_at(whole, i);
                return Ok(());
            }
            self.taken.push((o.clone(), loose_type(&view)));
            for (room, op) in places.iter().map(|r| (r, "place")).chain(removes.iter().map(|r| (r, "remove"))) {
                if self.placed + self.removed >= budget {
                    // this object again in the next call: its places are done, its removes follow
                    self.stop_at(whole, i);
                    return Ok(());
                }
                self.ops.push(json!({ "op": op, "id": o, "room": room }));
                if op == "place" {
                    self.placed += 1;
                } else {
                    self.removed += 1;
                }
            }
        }
        Ok(())
    }

    fn stop_at(&mut self, whole: &str, at: usize) {
        self.more = true;
        self.stop = Some((whole.to_string(), at));
    }

    fn skip(&mut self, id: &str) {
        if self.skipped.len() < MAX_SKIPPED && !self.skipped.iter().any(|s| s == id) {
            self.skipped.push(id.to_string());
        }
    }

    /// Orders the movements as `system` (one order), if any.
    pub fn apply(&self, system: &dyn Host) -> Result<(), String> {
        if !self.ops.is_empty() {
            system.order(&Value::Array(self.ops.clone()))?;
        }
        Ok(())
    }

    /// `{placed, removed, more?: true, skipped?: [id]}`.
    pub fn answer(&self) -> Value {
        let mut out = json!({ "placed": self.placed, "removed": self.removed });
        if self.more {
            out["more"] = json!(true);
        }
        if !self.skipped.is_empty() {
            out["skipped"] = json!(self.skipped);
        }
        out
    }
}

/// `alignRooms {id, at?} | {ids: [id, …], at?} -> {placed, removed, more?: true, next?, skipped?}`:
/// puts the loose objects of each document named into the rooms of that document and takes them
/// out of the others. A channel's room in which only the filing rule holds a document that no
/// longer links to that channel (later in the order of `releaseFromChannel`) does not count
/// ([`following_rooms`]). Each id must be a document the caller reads (`object.not_found` for one the
/// caller cannot read, `dms.not_a_document` for another object; nothing moves then); that is the
/// only check: the call only mirrors where the whole lies. `{id}` aligns the loose objects
/// directly at `id`, not those of its parts or of its loose objects; a loose object frozen later
/// with loose objects of its own is aligned by its own id. Only loose objects of the document
/// move: `looseOf` names it and the carrier created them; anything else at the ends, an object
/// gone meanwhile and one bound in both forms are passed over and named in `skipped`.
///
/// At most 50 ids, 50 movements and 500 objects read per call. When the call stops early it
/// answers `more` and `next`, the parameters of the next call (`{ids, at}` or `{id, at}`: the
/// documents not done yet, `at` the position in the list of loose objects of the first, in the
/// order of the kernel's ends). A call without anything out of step changes nothing.
///
/// **The followers of a document that left rooms** (since 0.7.0-alpha.21): `{id, at?, from,
/// room?, walk?}`, only for a clerk in every room of `from`, for the carrier of the module whose
/// type the document is (since 0.7.0-alpha.22: such a module moves its documents itself, then goes
/// on here; every room of `from`) or, in the rooms of the document's channel, for the carrier of the
/// module that owns the channel ([`check_leaving`]; a part as `id` is refused as in `file`), as `next` of `file`, `releaseFromChannel` and `returnToChannel` (and of an
/// earlier call of this kind) names it, goes on with the parts and images (at every level) of the
/// document that still have a placement of their own in a room of `from` the document no longer
/// lies in ([`crate::follow::followers`]): such a follower gets one in `room` (one of the
/// document's rooms; another room is replaced by the document's first) first, where it has none,
/// then loses the one in the room left. `walk` is where the walk stood; without it the loose
/// objects are aligned first and the walk starts at the document. The budget is that of the walk
/// (500 reads, 250 movements, 2.5 s of module time). `from` and `room` only with `id`; at most
/// [`MAX_FROM`] rooms in `from`. The answer adds `followers: {placed, removed, left?, skipped?,
/// skippedCount?, moreHidden?}`, and `more` with `next` while the walk is not through; `left: true`
/// when the walk passed over followers the module cannot move (a type of another module, one it
/// cannot read) with everything below them; the rest moves. A later call with the same `from` and
/// `room` takes them once the obstacle is gone.
pub fn align_rooms(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    // the call's clock starts here: the walk of the followers counts the reads and checks before it
    let began = system.millis();
    let id = opt_str(params, "id")?;
    let has_ids = params.get("ids").is_some_and(|v| !v.is_null());
    if id.is_some() && has_ids {
        return Err(bad_param(
            "ids",
            "id and ids exclude each other",
            "give id for one document or ids for several",
        ));
    }
    let from = crate::id_list(params, "from", MAX_FROM, "name at most 16 rooms in from")?;
    let room = opt_str(params, "room")?;
    let walk = match params.get("walk") {
        None | Some(Value::Null) => None,
        Some(v) => Some(crate::follow::frames_of(v).ok_or_else(|| {
            bad_param(
                "walk",
                "not a position of a walk",
                "pass next of the previous answer unchanged, or leave walk out",
            )
        })?),
    };
    if (!from.is_empty() || room.is_some() || walk.is_some()) && id.is_none() {
        return Err(bad_param(
            "id",
            "from, room and walk go with id only",
            "pass next of the previous answer unchanged",
        ));
    }
    if (room.is_some() || walk.is_some()) && from.is_empty() {
        return Err(bad_param(
            "from",
            "room and walk need the rooms the document left",
            "pass next of the previous answer unchanged",
        ));
    }
    let mut ids = match id {
        Some(i) => vec![i.to_string()],
        None => id_list(params, "ids", MAX_ALIGN_IDS, "send at most 50 ids per call")?,
    };
    if ids.is_empty() {
        let param = if has_ids { "ids" } else { "id" };
        return Err(bad_param(
            param,
            "a required parameter is missing",
            "give id, or ids as a list of document ids",
        ));
    }
    let mut seen = std::collections::HashSet::new();
    ids.retain(|i| seen.insert(i.clone()));
    let at = match params.get("at") {
        None | Some(Value::Null) => 0,
        Some(v) => v.as_u64().ok_or_else(|| {
            bad_param(
                "at",
                "not a position",
                "pass next of the previous answer unchanged, or leave at out",
            )
        })? as usize,
    };
    // every id read by the caller and checked first: a refusal moves nothing
    let mut views = Vec::with_capacity(ids.len());
    for i in &ids {
        let view = crate::read_both(caller, system, i)?;
        if !crate::view::is_document(&view) {
            return Err(error(
                "dms.not_a_document",
                "only documents have loose images and parts",
                json!({ "id": i, "hint": "name documents; their loose images and parts follow them" }),
            ));
        }
        views.push(view);
    }
    // taking followers out of rooms: the rights of `file` in those rooms, or the module that owns
    // the document's channel (the `next` of its `releaseFromChannel` and `returnToChannel`)
    let owner = if from.is_empty() {
        None
    } else {
        check_leaving(caller, system, &ids[0], &views[0], &from)?
    };
    let me = system.me()?;
    let mut alignment = Alignment::default();
    let mut rest = vec![];
    // a walk under way: the loose objects were aligned by the call that started it
    let skip_loose = walk.is_some();
    for (k, (i, view)) in ids.iter().zip(&views).enumerate().filter(|_| !skip_loose) {
        let loose = loose_objects(system, i, view)?;
        if loose.is_empty() {
            continue;
        }
        alignment.add(
            system,
            &me,
            i,
            &following_rooms(system, view),
            &loose,
            if k == 0 { at } else { 0 },
            ALIGN_PER_CALL,
        )?;
        if alignment.more {
            rest = ids[k..].to_vec();
            break;
        }
    }
    // the followers of a document that left the rooms `from`
    let mut followers = crate::follow::Followers::default();
    let mut leaving_room = String::new();
    let target = if from.is_empty() {
        vec![]
    } else {
        following_rooms(system, &views[0])
    };
    if let Some(first) = target.first() {
        leaving_room = room.filter(|r| target.iter().any(|t| t == r)).unwrap_or(first).to_string();
        let leaving = crate::file::Leaving {
            vacated: &from,
            room: &leaving_room,
            began,
            owner: owner.as_deref(),
        };
        followers = leaving.walk(system, &ids[0], &views[0], &target, &alignment, walk, alignment.ops.len())?;
    }
    let mut ops = alignment.ops.clone();
    ops.extend(followers.ops.iter().cloned());
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    let mut out = alignment.answer();
    if let Some((_, pos)) = &alignment.stop {
        out["next"] = if id.is_some() {
            json!({ "id": rest[0], "at": pos })
        } else {
            json!({ "ids": rest, "at": pos })
        };
    }
    if !leaving_room.is_empty() {
        let leaving = crate::file::Leaving {
            vacated: &from,
            room: &leaving_room,
            began,
            owner: owner.as_deref(),
        };
        leaving.followers_answer(&mut out, caller, &ids[0], &followers);
    }
    Ok(out)
}

/// The checks of `alignRooms` with `from` (since 0.7.0-alpha.21), before anything moves. The carrier
/// of the module whose type the document is ([`owns_document_type`], since 0.7.0-alpha.22) passes
/// for every room of `from` that the carrier reads as a room, and no type of the document is
/// refused to it: it moved the document itself, and the walk only takes the followers of `dms` out
/// of rooms the document no longer lies in, after placing them where it lies; followers of the
/// module's own types are passed through (named, not moved, the walk goes on below them), those of
/// a third module passed over with everything below them. Only a part as `id` is refused. The
/// owning module, if any, is what this returns. Otherwise first the
/// rights, per room of `from`: the caller is a clerk there (asked as in `file`; a room the carrier
/// cannot read, or an object that is no room, counts as no right), or the caller is the carrier of
/// another module whose module owns a channel the document is linked to (`channel`) or was
/// released from (`releasedFrom`), as `releaseFromChannel` and `returnToChannel` recognise it, and
/// the room is that channel's room or one of its `formerRooms` (the rooms `releaseFromChannel`
/// leaves). Otherwise `rights.denied`. Only then the document: no part and no type of another
/// module (as in `file`), so a caller without rights learns nothing of its types.
///
/// The room a document left with `returnToChannel` (its `from`) is no room of the channel. The
/// kernel checked the caller's `remove` there, but it answers a question about rights at a room only
/// for `create@ns:Type`, so the module cannot ask that right again without writing (a place and
/// remove of the document as the caller would write history and run the filing rules), and nothing
/// the module keeps proves that this caller left that room (a `walk` in `next` is the caller's to
/// forge). So the continuation of `returnToChannel` out of `from` is a clerk's there.
fn check_leaving(caller: &dyn Host, system: &dyn Host, id: &str, view: &Value, from: &[String]) -> Result<Option<String>, String> {
    let mut channel_rooms: Vec<String> = vec![];
    let mut owner = None;
    if let Ok(module) = crate::release::calling_module(caller, system) {
        if owns_document_type(caller, system, id, view, &module) {
            // the module whose type the document is moved it itself: every room of `from`
            owner = Some(module);
        } else {
            let channels = listed(view, crate::END_CHANNEL)
                .into_iter()
                .chain(listed(view, crate::END_RELEASED_FROM));
            for c in channels {
                if !crate::release::of_module(caller, system, &c, &module) {
                    continue;
                }
                if let Some((cv, ch)) = crate::channel::read_channel(system, &c) {
                    channel_rooms.extend(ch.room);
                    channel_rooms.extend(crate::channel::former_rooms(&cv));
                }
            }
        }
    }
    for r in from {
        if owner.is_none() && channel_rooms.contains(r) {
            continue;
        }
        let room = matches!(system.get(r), Ok(v) if has_type(&v, crate::ROOM));
        if !room || (owner.is_none() && !crate::is_clerk_in(caller, r)?) {
            let denied = error(
                "rights.denied",
                "taking the parts and images of a document out of a room needs the profile dms:clerk in that room, or the module that owns the document's type or channel",
                json!({ "id": id, "at": r, "hint": "use an account with the profile dms:clerk in the rooms of from; the module whose subtype of dms:Document the document is may name any room, the module that owns the document's channel only its room and former rooms" }),
            );
            // a protected room of `from` is the kernel's `room.protected` ([`crate::protection`]),
            // for a caller who reads the room it named
            if !room {
                return Err(denied);
            }
            return Err(match caller.get(r) {
                Ok(_) => crate::protection::or_protected(&[caller, system], std::slice::from_ref(r), "remove", denied),
                Err(e) if crate::protection::unseen(&e) => denied,
                Err(e) => e,
            });
        }
    }
    match owner {
        Some(m) => {
            crate::file::check_part(view, id)?;
            Ok(Some(m))
        }
        None => {
            crate::file::check_movable(system, view, id)?;
            Ok(None)
        }
    }
}

/// Whether `module` (the calling module, never `dms`) owns the document's type (since
/// 0.7.0-alpha.22): the document was created as a subtype of `dms:Document` (it does not carry
/// `dms:Document` itself, as the carrier that reads every type sees it), and it carries an explicit,
/// not implied type of `module`'s namespace (the task part and its marks name no owner), as the
/// caller reads it (its own types) or as the carrier does. A module that only attached a facet of
/// its own to a plain `dms:Document` owns no document. The kernel's view does not tell a subtype
/// from a facet another module attached beside it: on a document of a subtype every module with an
/// explicit type counts.
fn owns_document_type(caller: &dyn Host, system: &dyn Host, id: &str, view: &Value, module: &str) -> bool {
    // types that cannot be read make no owner: the caller gets `rights.denied`, not an error about types
    match system.all_types(id) {
        Ok(t) if !t.iter().any(|t| t == crate::DOCUMENT) => {}
        _ => return false,
    }
    let mut types = caller.get(id).map(|v| crate::channel::module_types(&v, true)).unwrap_or_default();
    types.extend(crate::channel::module_types(view, true));
    types.iter().any(|t| t.split_once(':').is_some_and(|(ns, _)| ns == module))
}

/// Rooms named in `from` of `alignRooms` at most.
pub const MAX_FROM: usize = 16;

/// The rooms the loose objects of a document follow ([`align_rooms`]): the rooms it lies in, without
/// the room of a channel it no longer links to when the filing rule alone holds it there. Within
/// the order of `releaseFromChannel` the link `channel` has ended, but the kernel ends the rule's
/// placement in the channel's room only at the end of the order: the room still shows in `rooms`
/// with `placements` of origin `rule` only. A view without `placements`, and one linked to a
/// channel the carrier cannot read, keeps every room.
fn following_rooms(system: &dyn Host, view: &Value) -> Vec<String> {
    let rooms = rooms_of(view);
    if view.get("placements").and_then(Value::as_array).is_none() {
        return rooms;
    }
    let rule_only = |r: &str| {
        let origins = crate::release::origins_in(view, r);
        !origins.is_empty() && origins.iter().all(|o| o == "rule")
    };
    // the rooms of the channels the document links to: there the rule's placement holds. A linked
    // channel the carrier cannot read could hold any of the rooms: every room counts then
    let mut linked: Vec<String> = vec![];
    for c in listed(view, crate::END_CHANNEL) {
        match crate::channel::read_channel(system, &c) {
            Some((_, ch)) => linked.extend(ch.room),
            None => return rooms,
        }
    }
    rooms
        .into_iter()
        .filter(|r| !(rule_only(r) && !linked.contains(r) && system.get(r).is_ok_and(|rv| crate::is_channel_room(system, r, &rv))))
        .collect()
}

/// Whether the caller is a clerk in one of `rooms` (the rooms a document lies in): such a caller
/// may write the loose objects there already, and `file` checks no loose object one by one.
pub fn clerk_in_any(caller: &dyn Host, rooms: &[String]) -> Result<bool, String> {
    for r in rooms {
        if crate::is_clerk_in(caller, r)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The number of the module's own loose objects of `whole` among `loose` ([`is_loose_of`]), read
/// as the carrier (account `me`); counting stops at one more than `cap`. Objects gone meanwhile and
/// objects of others do not count.
pub fn count_own_loose(system: &dyn Host, me: &str, whole: &str, loose: &[String], cap: usize) -> Result<usize, String> {
    let mut n = 0;
    for o in loose {
        let view = match system.get(o) {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => continue,
            Err(e) => return Err(e),
        };
        if is_loose_of(&view, whole, me) {
            n += 1;
            if n > cap {
                break;
            }
        }
    }
    Ok(n)
}

/// More than [`MAX_LOOSE_CHECK`] loose objects to check one by one: `dms.too_many_loose`.
pub fn check_loose_count(id: &str, count: usize) -> Result<(), String> {
    if count > MAX_LOOSE_CHECK {
        return Err(error(
            "dms.too_many_loose",
            "the document has too many loose images and parts to check one by one",
            json!({ "id": id, "count": count, "max": MAX_LOOSE_CHECK, "hint": "file it with an account that has the profile dms:clerk in a room the document lies in" }),
        ));
    }
    Ok(())
}

/// The module's own type of a loose object: `dms:Image` for an image, else `dms:Document` (a part;
/// `write@dms:Document` covers a subtype such as a mail).
pub fn loose_type(view: &Value) -> &'static str {
    if has_type(view, IMAGE) { IMAGE } else { DOCUMENT }
}

/// The right to write the module's own part of each loose object `taken` along by `file`
/// (`write@dms:Image` or `write@dms:Document`); a missing right is `rights.denied`. Only the own
/// type is asked: a foreign part on the object (a task attached to it) the caller may not write
/// does not refuse the filing, which changes nothing of that part.
pub fn check_loose_writes(caller: &dyn Host, id: &str, taken: &[(String, &'static str)]) -> Result<(), String> {
    for (o, type_) in taken {
        if !caller.may(o, &format!("write@{type_}"))? {
            return Err(error(
                "rights.denied",
                "filing a document takes its loose images and parts along, which needs the right to write them",
                json!({ "id": id, "at": o, "hint": "use an account that may write the loose images and parts of the document, such as a clerk in one of its rooms" }),
            ));
        }
    }
    Ok(())
}

/// The deletions of the loose objects of a whole `id` that is gone (hook `onGone`): images and
/// documents with `looseOf` equal to `id` that the carrier created, found by query as `system`, at
/// most `limit` deletions; frozen ones are left out (deleting them would fail the whole order). A
/// task part on one is detached first, in the same order (not counted).
pub fn loose_deletions(system: &dyn Host, id: &str, limit: usize) -> Result<Vec<Value>, String> {
    Ok(loose_gone(system, id, limit, 0)?.0)
}

/// A loose object and the end it holds at its whole.
pub type Unlink = (String, &'static str);

/// As [`loose_deletions`], and for up to `unlink` loose objects past `limit` the end each holds at
/// the gone whole (`of` of an image, `containerOf` of a part) as `(id, end)`: the hook ends that
/// link and leaves the delete to `sweepRecords`.
pub fn loose_gone(system: &dyn Host, id: &str, limit: usize, unlink: usize) -> Result<(Vec<Value>, Vec<Unlink>), String> {
    let mut ops = vec![];
    let mut beyond = vec![];
    let mut deleted = 0;
    let me = system.me()?;
    let filter = format!("{LOOSE_OF} = {}", quote(id));
    for type_ in [IMAGE, DOCUMENT] {
        let end = if type_ == IMAGE { END_OF } else { END_CONTAINER_OF };
        let mut after: Option<String> = None;
        // frozen ones are passed over; a few pages at most
        for _ in 0..GONE_PAGES {
            if deleted >= limit && beyond.len() >= unlink {
                return Ok((ops, beyond));
            }
            let mut q = json!({ "where": filter, "limit": GONE_PAGE });
            if let Some(a) = &after {
                q["after"] = json!(a);
            }
            let page = system.query(type_, &q)?;
            for o in page
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("id").and_then(Value::as_str))
            {
                if deleted >= limit && beyond.len() >= unlink {
                    return Ok((ops, beyond));
                }
                let view = match system.get(o) {
                    Ok(v) => v,
                    Err(e) if is_not_found(&e) => continue,
                    Err(e) => return Err(e),
                };
                if !is_loose_of(&view, id, &me) || is_frozen(&view) {
                    continue;
                }
                if deleted < limit {
                    ops.extend(crate::task::delete_ops(o, &view));
                    deleted += 1;
                } else if listed(&view, end).iter().any(|w| w == id) {
                    beyond.push((o.to_string(), end));
                }
            }
            match page.get("next").and_then(Value::as_str) {
                Some(n) => after = Some(n.to_string()),
                None => break,
            }
        }
    }
    Ok((ops, beyond))
}

const GONE_PAGE: u32 = 50;
const GONE_PAGES: usize = 10;
