//! Deleting around live references. The kernel refuses a whole order (`object.referenced`) when, at
//! its end, a live object outside what the order deletes still points at something it deletes. The
//! module deletes many objects in one order (parts, images, records, marks), and one reference of
//! someone else (a task that concerns a part, a binder that holds it) would make every deletion of
//! the order fail. So before such a batch the module asks the kernel what stands in the way
//! (`blockers`, as the identity that deletes, the carrier `system`), leaves the objects that are
//! referenced out of the batch and reports them; everything else of the batch goes as before.
//!
//! * **What counts.** Every reference the kernel names, except those of the module's own records
//!   (`dms:RenderRecord.document`, `dms:UnpackRecord.document`): the hook on deleted documents
//!   (`onGone`) deletes those records in the same order, or ends their link when a record is
//!   referenced itself, so they never stand in the way at the end of the order.
//! * **Which object.** A reference names the object of the deleted set it points at (`target`):
//!   a candidate itself, or a part or image deleted with it, which is followed up along `container`
//!   and `document` to its candidate. When the answer cannot be attributed (references the carrier
//!   may not read, more than the kernel lists, a target it does not name), each candidate is asked
//!   on its own.
//! * **Rounds.** An object left out may itself point at another candidate: the rest is asked
//!   again, at most [`ROUNDS`] times in all; what the last round finds is left out without a
//!   further question (should that leave something referenced, the kernel refuses the order, as
//!   it did before).
//! * **Other refusals.** When the question is refused for another reason (`object.frozen`,
//!   `room.not_empty`, `object.not_found`, `blockers.unavailable`, …), nothing is left out: the
//!   delete goes as before and the kernel decides.
//!
//! The answer of an operation names the objects left out as `referenced: {count, items: [{id,
//! by}]}` ([`Blocked::answer`]): `count` all of them, `items` the first [`MAX_LISTED`] the caller
//! may read, `by` the number of live references the carrier found pointing at the object (at
//! least 1). The counts are the carrier's; the referencing objects are never named.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::view::{has_type, listed};
use crate::{END_CONTAINER, END_DOCUMENT, Host, IMAGE, RENDER_RECORD, UNPACK_RECORD};

/// Questions to the kernel per batch, each after leaving out what the one before found.
pub const ROUNDS: usize = 4;
/// Objects named in `referenced.items`.
pub const MAX_LISTED: usize = 10;
/// Levels followed up from a part or image to its candidate.
const MAX_UP: usize = 40;

/// Objects left out of a deletion because live references point at them: `(id, references)`, in
/// the order they were found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub items: Vec<(String, u64)>,
}

/// Who reads the ids of an answer's `referenced`.
#[derive(Clone, Copy)]
pub enum Reader<'a> {
    /// The caller of the operation: only the ids it may read are listed.
    Caller(&'a dyn Host),
    /// The kernel (a hook): the ids are listed.
    Kernel,
    /// Nobody: the count only.
    None,
}

impl Blocked {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn contains(&self, id: &str) -> bool {
        self.items.iter().any(|(i, _)| i == id)
    }
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|(i, _)| i.as_str())
    }
    /// Adds the objects of `other` not listed yet.
    pub fn extend(&mut self, other: Blocked) {
        for (id, by) in other.items {
            if !self.contains(&id) {
                self.items.push((id, by));
            }
        }
    }
    /// Puts `referenced` into the answer `out` when something was left out (see the module text):
    /// the ids only as far as `reader` may read them.
    pub fn answer(&self, out: &mut Value, reader: Reader) {
        if self.items.is_empty() {
            return;
        }
        let mut items = vec![];
        for (id, by) in &self.items {
            if items.len() >= MAX_LISTED {
                break;
            }
            let listed = match reader {
                Reader::Caller(c) => c.get(id).is_ok(),
                Reader::Kernel => true,
                Reader::None => false,
            };
            if listed {
                items.push(json!({ "id": id, "by": by }));
            }
        }
        out["referenced"] = json!({ "count": self.items.len(), "items": items });
    }
}

/// Whether a blocker of the kernel's answer is a link of the module's own records, which go with
/// their document in the same order.
fn own(b: &Value) -> bool {
    let t = b.get("type").and_then(Value::as_str);
    (t == Some(RENDER_RECORD) || t == Some(UNPACK_RECORD)) && b.get("field").and_then(Value::as_str) == Some(END_DOCUMENT)
}

/// The kernel's answer to `blockers(ids)` as the references that count, and whether there may be
/// more than these (references the identity may not read, more than the list holds). `None` when
/// the question is refused: then nothing is left out.
fn ask(system: &dyn Host, ids: &[String]) -> Option<(Vec<Value>, bool)> {
    let a = system.blockers(ids).ok()?;
    let all: Vec<Value> = a.get("blockers").and_then(Value::as_array).cloned().unwrap_or_default();
    let total = a.get("total").and_then(Value::as_u64).unwrap_or(all.len() as u64);
    let more = a.get("more_hidden").and_then(Value::as_bool).unwrap_or(false)
        || a.get("total_capped").and_then(Value::as_bool).unwrap_or(false)
        || total > all.len() as u64;
    Some((all.into_iter().filter(|b| !own(b)).collect(), more))
}

/// The candidate `target` belongs to: itself, or the whole above it (along `container`, for an
/// image `document`) that is a candidate.
fn candidate_of(system: &dyn Host, target: &str, set: &HashSet<&str>) -> Option<String> {
    let mut at = target.to_string();
    for _ in 0..MAX_UP {
        if set.contains(at.as_str()) {
            return Some(at);
        }
        let v = system.get(&at).ok()?;
        let end = if has_type(&v, IMAGE) { END_DOCUMENT } else { END_CONTAINER };
        at = listed(&v, end).into_iter().next()?;
    }
    None
}

/// One question: which of `ids` live references point at, were they deleted together now.
pub fn find(system: &dyn Host, ids: &[String]) -> Blocked {
    let mut out = Blocked::default();
    if ids.is_empty() {
        return out;
    }
    let Some((refs, more)) = ask(system, ids) else {
        return out;
    };
    if refs.is_empty() && !more {
        return out;
    }
    let set: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut by: HashMap<String, u64> = HashMap::new();
    let mut unclear = more;
    for b in &refs {
        match b.get("target").and_then(Value::as_str).and_then(|t| candidate_of(system, t, &set)) {
            Some(c) => *by.entry(c).or_default() += 1,
            None => unclear = true,
        }
    }
    if unclear && ids.len() > 1 {
        // each candidate on its own: references from the other candidates do not count
        let open: Vec<&String> = ids.iter().filter(|i| !by.contains_key(*i)).collect();
        for id in open {
            let Some((refs, more)) = ask(system, std::slice::from_ref(id)) else {
                continue;
            };
            let n = refs
                .iter()
                .filter(|b| b.get("object").and_then(Value::as_str).is_none_or(|o| !set.contains(o)))
                .count() as u64;
            if n > 0 || more {
                by.insert(id.clone(), n.max(1));
            }
        }
    } else if unclear {
        by.entry(ids[0].clone()).or_insert(1);
    }
    out.items = ids.iter().filter_map(|i| by.get(i).map(|n| (i.clone(), *n))).collect();
    out
}

/// Which of `ids` are left out of deleting them together: [`find`] in up to [`ROUNDS`] rounds, each
/// on the rest.
pub fn among(system: &dyn Host, ids: &[String]) -> Blocked {
    let mut out = Blocked::default();
    let mut rest: Vec<String> = vec![];
    for id in ids {
        if !rest.contains(id) {
            rest.push(id.clone());
        }
    }
    for _ in 0..ROUNDS {
        let found = find(system, &rest);
        if found.is_empty() {
            break;
        }
        rest.retain(|i| !found.contains(i));
        out.extend(found);
    }
    out
}

/// The ids `ops` deletes, in order.
pub fn deleted_ids(ops: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for o in ops.iter().filter(|o| o["op"] == "delete") {
        if let Some(id) = o["id"].as_str()
            && !out.iter().any(|x| x == id)
        {
            out.push(id.to_string());
        }
    }
    out
}

/// `ops` without the deletion of the objects in `blocked`: their `delete` and the detach of a task
/// part in front of it ([`crate::task::before_delete`]) go; every other operation stays.
pub fn without(ops: Vec<Value>, blocked: &Blocked) -> Vec<Value> {
    if blocked.is_empty() {
        return ops;
    }
    ops.into_iter()
        .filter(|o| {
            let at = o["id"].as_str().is_some_and(|i| blocked.contains(i));
            !(at && (o["op"] == "delete" || (o["op"] == "detach" && o["type"] == crate::task::TASK)))
        })
        .collect()
}

/// The operations `ops` with the deletions left out that live references stand in the way of
/// ([`among`]), and those objects.
pub fn guard(system: &dyn Host, ops: Vec<Value>) -> (Vec<Value>, Blocked) {
    let ids = deleted_ids(&ops);
    let blocked = among(system, &ids);
    (without(ops, &blocked), blocked)
}

/// The error for a single object the caller asked to delete that live references point at
/// (`dms.referenced`, 409): with the number of references the carrier found, never their objects.
pub fn referenced_error(id: &str, count: u64, hint: &str) -> String {
    crate::error(
        "dms.referenced",
        "live references point at the object; it is not deleted",
        json!({ "id": id, "count": count, "hint": hint }),
    )
}

/// The references that stand in the way of deleting `ids` together, as the carrier counts them
/// (at least 1 when the kernel says there are some it does not list); 0 when nothing does or the
/// question is refused.
pub fn count(system: &dyn Host, ids: &[String]) -> u64 {
    match ask(system, ids) {
        Some((refs, more)) if more => (refs.len() as u64).max(1),
        Some((refs, _)) => refs.len() as u64,
        None => 0,
    }
}
