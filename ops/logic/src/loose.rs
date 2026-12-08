//! The loose form: images and parts of a frozen document.
//!
//! A frozen document takes no new parts: `@partOf` makes both ends data, and the frozen end
//! refuses the link. New images (`render`) and the files of a frozen archive (`addParts`) are
//! therefore created as objects of their own, with a plain reference to the whole and a mark:
//!
//! | whole frozen | image | part of an archive |
//! |---|---|---|
//! | reference | `Image.of` (end `looseImages`) | `Document.containerOf` (end `looseParts`) |
//! | mark | `Image.looseOf` | `Document.looseOf` |
//!
//! [`image_form`] and [`part_form`] choose the form from `frozen` of the whole; both forms may stand
//! side by side at one whole. An image carries `document` or `of`, a part at most one of
//! `container` and `containerOf` ([`check_binding`], `dms.bad_binding`).
//!
//! `looseOf` is the id of the whole, set by the module when it creates the object and never
//! changed. It stays when the whole is gone and the reference ends; only by it do `onGone` and
//! `sweepRecords` know a loose object whose whole is gone. Objects without it are never deleted
//! as loose.
//!
//! **Rooms.** A plain reference passes no rights and no placements: the module places each loose
//! object in every room of its whole (created in the first, `place` in the others). Loose
//! objects are not frozen; a clerk in one of their rooms may change and delete them. Moving the
//! whole leaves them behind until they are aligned: `file` aligns them in the same call,
//! [`align_rooms`] does it for any reader of the whole, and a module that moves frozen documents
//! of this module by its own rules calls it afterwards.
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

/// The form of a new part of an archive: a part (`container`) of an archive that is not frozen,
/// loose (`containerOf`) at a frozen one.
pub fn part_form(whole_frozen: bool) -> Form {
    if whole_frozen {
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
/// last room.
#[derive(Debug, Default)]
pub struct Alignment {
    pub ops: Vec<Value>,
    pub placed: usize,
    pub removed: usize,
    /// Loose objects still out of step after this call: call again.
    pub more: bool,
}

impl Alignment {
    /// Adds the movements that bring the loose objects `loose` into the rooms `rooms` of their
    /// whole, within `budget` movements over the whole call; read as `system`. An object that is
    /// gone meanwhile is passed over.
    pub fn add(&mut self, system: &dyn Host, rooms: &[String], loose: &[String], budget: usize) -> Result<(), String> {
        for o in loose {
            if self.more {
                return Ok(());
            }
            let view = match system.get(o) {
                Ok(v) => v,
                Err(e) if is_not_found(&e) => continue,
                Err(e) => return Err(e),
            };
            check_binding(&view, o)?;
            let have = rooms_of(&view);
            let places: Vec<&String> = rooms.iter().filter(|r| !have.contains(r)).collect();
            let removes: Vec<&String> = have.iter().filter(|r| !rooms.contains(r)).collect();
            for (room, op) in places.iter().map(|r| (r, "place")).chain(removes.iter().map(|r| (r, "remove"))) {
                if self.placed + self.removed >= budget {
                    self.more = true;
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

    /// Orders the movements as `system` (one order), if any.
    pub fn apply(&self, system: &dyn Host) -> Result<(), String> {
        if !self.ops.is_empty() {
            system.order(&Value::Array(self.ops.clone()))?;
        }
        Ok(())
    }

    /// `{placed, removed, more?: true}`.
    pub fn answer(&self) -> Value {
        let mut out = json!({ "placed": self.placed, "removed": self.removed });
        if self.more {
            out["more"] = json!(true);
        }
        out
    }
}

/// `alignRooms {id} | {ids: [id, …]} -> {placed, removed, more?: true}`: puts the loose objects
/// of each document named into the rooms of that document and takes them out of the others. The
/// caller reads each document (a document the caller cannot read answers `object.not_found`, and
/// nothing moves); that is the only check: the call only mirrors where the whole lies. `{id}`
/// aligns the loose objects directly at `id`, not those of its parts or of its loose objects; a
/// loose object frozen later with loose objects of its own is aligned by its own id. At most 50
/// ids and 50 movements per call; `more` tells the caller to call again. A call without anything
/// out of step changes nothing.
pub fn align_rooms(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = opt_str(params, "id")?;
    let has_ids = params.get("ids").is_some_and(|v| !v.is_null());
    if id.is_some() && has_ids {
        return Err(bad_param(
            "ids",
            "id and ids exclude each other",
            "give id for one document or ids for several",
        ));
    }
    let ids = match id {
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
    // every id read by the caller first: a refusal moves nothing
    for i in &ids {
        caller.get(i)?;
    }
    let mut alignment = Alignment::default();
    for i in &ids {
        let view = system.get(i)?;
        let loose = loose_objects(system, i, &view)?;
        if loose.is_empty() {
            continue;
        }
        alignment.add(system, &rooms_of(&view), &loose, ALIGN_PER_CALL)?;
        if alignment.more {
            break;
        }
    }
    alignment.apply(system)?;
    Ok(alignment.answer())
}

/// The check of `file` at a document with loose objects, before anything moves: the loose objects
/// come along into the target room, so the caller needs the right to write each of them. A clerk
/// in one of the rooms the document lies in may write them there already (they lie in the same
/// rooms): no check per object. Otherwise `write` per object, for at most [`MAX_LOOSE_CHECK`]
/// (`dms.too_many_loose` above); a missing right is `rights.denied`.
pub fn check_loose_rights(caller: &dyn Host, id: &str, rooms: &[String], loose: &[String]) -> Result<(), String> {
    if loose.is_empty() {
        return Ok(());
    }
    for r in rooms {
        if crate::is_clerk_in(caller, r)? {
            return Ok(());
        }
    }
    if loose.len() > MAX_LOOSE_CHECK {
        return Err(error(
            "dms.too_many_loose",
            "the document has too many loose images and parts to check one by one",
            json!({ "id": id, "count": loose.len(), "max": MAX_LOOSE_CHECK, "hint": "file it with an account that has the profile dms:clerk in a room the document lies in" }),
        ));
    }
    for o in loose {
        if !caller.may(o, "write")? {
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
/// documents with `looseOf` equal to `id`, found by query as `system`, at most `limit`; frozen
/// ones are left out (deleting them would fail the whole order).
pub fn loose_deletions(system: &dyn Host, id: &str, limit: usize) -> Result<Vec<Value>, String> {
    let mut ops = vec![];
    let filter = format!("{LOOSE_OF} = {}", quote(id));
    for type_ in [IMAGE, DOCUMENT] {
        let mut after: Option<String> = None;
        // frozen ones are passed over; a few pages at most
        for _ in 0..GONE_PAGES {
            if ops.len() >= limit {
                return Ok(ops);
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
                if ops.len() >= limit {
                    return Ok(ops);
                }
                let view = match system.get(o) {
                    Ok(v) => v,
                    Err(e) if is_not_found(&e) => continue,
                    Err(e) => return Err(e),
                };
                if loose_of(&view) == Some(id) && !is_frozen(&view) {
                    ops.push(json!({ "op": "delete", "id": o }));
                }
            }
            match page.get("next").and_then(Value::as_str) {
                Some(n) => after = Some(n.to_string()),
                None => break,
            }
        }
    }
    Ok(ops)
}

const GONE_PAGE: u32 = 50;
const GONE_PAGES: usize = 10;
