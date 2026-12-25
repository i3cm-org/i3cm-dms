//! Deleting the parts of an archive as the carrier, in batches.
//!
//! The carrier may delete any document, so the check is here: only documents whose `container` or
//! `containerOf` (a loose part of a frozen archive) is the archive being worked on (or, below it,
//! a part of it) are deleted, each read before. A loose part also needs its `looseOf` naming the
//! archive and the carrier as its creator; anything else at the end `looseParts` is passed over,
//! however it is bound. Records and the loose objects of deleted parts are never deleted here;
//! they go with the hook on deleted documents.
//!
//! **Budget:** a batch deletes at most `limit` objects over the whole tree, counting each part with
//! the images that go with it (from its view: the listed `images`, or all of them read page by page
//! when the view cuts the list short). The kernel deletes a whole with its parts, so a part that
//! has parts itself is deleted only once it is empty, its own parts first (leaves first). A single
//! part that alone exceeds the budget is deleted in a batch of its own. A task part on a part is
//! detached right before its delete, in the same order; the detach costs nothing of the budget.
//!
//! Frozen parts are kept and counted; a part above a frozen one stays as well. `more` is set only
//! when a deletable part remains: past the budget the walk goes on reading, without deleting,
//! until it finds one. `kept` is complete only when `more` is false.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::loose::{check_binding, is_loose_of};
use crate::view::{all_ends, is_frozen, listed};
use crate::{END_CONTAINER, END_CONTAINER_OF, END_IMAGES, END_LOOSE_PARTS, END_PARTS, Host, error};

/// At most this many objects are deleted per call.
pub const PARTS_PER_CALL: usize = 50;

/// Deepest nesting of archives followed.
pub const MAX_DEPTH: usize = 32;

/// The outcome of one batch.
#[derive(Debug, Default)]
pub struct Parts {
    /// The deletions, leaves first, each with the detach of a task part in front of it where the
    /// part carries one; empty when nothing is to be deleted.
    pub ops: Vec<Value>,
    /// Documents deleted (the deletions among `ops`).
    pub deleted: usize,
    /// Images that go with them.
    pub images: usize,
    /// Frozen parts kept; complete only when `more` is false.
    pub kept: usize,
    /// Deletable parts remain after this batch: call again.
    pub more: bool,
}

/// Plans the deletion of the parts of `archive` within `limit`, read as `system`; writes nothing.
/// A target that is not bound to its whole is refused with `dms.not_a_part`.
pub fn plan_delete_parts(system: &dyn Host, archive: &str, limit: usize) -> Result<Parts, String> {
    plan_delete_some(system, archive, limit, &|_, _| true)
}

/// As [`plan_delete_parts`], but only the direct parts of `archive` for which `select` (id, view)
/// holds, each with all of its own parts; the others are passed over and not counted.
pub fn plan_delete_some(system: &dyn Host, archive: &str, limit: usize, select: &dyn Fn(&str, &Value) -> bool) -> Result<Parts, String> {
    let view = system.get(archive)?;
    let mut walk = Walk {
        system,
        limit,
        cost: 0,
        full: false,
        out: Parts::default(),
        seen: HashSet::from([archive.to_string()]),
        me: None,
        select,
    };
    walk.empty(archive, &view, 0)?;
    walk.out.deleted = crate::task::deletions(&walk.out.ops);
    Ok(walk.out)
}

/// As [`plan_delete_some`], but for the direct parts `ids` of `archive` only, found by the caller
/// (a query by `archiveId`), without reading every part of the archive: each is read and checked as
/// the walk checks a part (bound to the archive by `container`, or a loose part of it by
/// `containerOf` and `looseOf`); one that is not bound to the archive, or gone, is passed over.
/// The cost is that of the listed parts and their own parts, whatever the size of the archive.
pub fn plan_delete_listed(system: &dyn Host, archive: &str, ids: &[String], limit: usize) -> Result<Parts, String> {
    let mut walk = Walk {
        system,
        limit,
        cost: 0,
        full: false,
        out: Parts::default(),
        seen: HashSet::from([archive.to_string()]),
        me: None,
        select: &|_, _| true,
    };
    for part in ids {
        if !walk.seen.insert(part.clone()) {
            continue;
        }
        let pv = match system.get(part) {
            Ok(v) => v,
            Err(e) if crate::is_not_found(&e) => continue,
            Err(e) => return Err(e),
        };
        let regular = listed(&pv, END_CONTAINER).iter().any(|c| c == archive);
        if !regular {
            if !listed(&pv, END_CONTAINER_OF).iter().any(|c| c == archive) {
                continue;
            }
            if walk.me.is_none() {
                walk.me = Some(system.me()?);
            }
            if !is_loose_of(&pv, archive, walk.me.as_deref().unwrap_or("")) {
                continue;
            }
        }
        walk.one(part, &pv, 0)?;
        if walk.out.more {
            break;
        }
    }
    walk.out.deleted = crate::task::deletions(&walk.out.ops);
    Ok(walk.out)
}

/// Deletes the parts of `archive` within `limit` as `system` (one order) and reports the batch.
pub fn delete_parts(system: &dyn Host, archive: &str, limit: usize) -> Result<Parts, String> {
    let parts = plan_delete_parts(system, archive, limit)?;
    if !parts.ops.is_empty() {
        system.order(&Value::Array(parts.ops.clone()))?;
    }
    Ok(parts)
}

struct Walk<'a> {
    system: &'a dyn Host,
    limit: usize,
    /// Objects deleted so far: parts and their images.
    cost: usize,
    /// The budget is spent: only look for a deletable part.
    full: bool,
    out: Parts,
    seen: HashSet<String>,
    /// The carrier's account, read once when a loose part is met.
    me: Option<String>,
    /// Which direct parts of the archive are deleted.
    select: &'a dyn Fn(&str, &Value) -> bool,
}

impl Walk<'_> {
    /// Deletes the parts of `whole` within the budget; true when none remains after this batch.
    fn empty(&mut self, whole: &str, view: &Value, depth: usize) -> Result<bool, String> {
        let mut parts = all_ends(self.system, whole, view, END_PARTS)?;
        let n = parts.len();
        parts.extend(all_ends(self.system, whole, view, END_LOOSE_PARTS)?);
        if !parts.is_empty() && depth >= MAX_DEPTH {
            return Err(too_deep(whole));
        }
        if parts.len() > n && self.me.is_none() {
            self.me = Some(self.system.me()?);
        }
        let mut emptied = true;
        for (k, part) in parts.into_iter().enumerate() {
            if !self.seen.insert(part.clone()) {
                return Err(chain(&part));
            }
            let pv = self.system.get(&part)?;
            // a loose part only if it is one of this archive; anything else linked there stays
            // and keeps nothing back
            if k >= n && !is_loose_of(&pv, whole, self.me.as_deref().unwrap_or("")) {
                continue;
            }
            if ![END_CONTAINER, END_CONTAINER_OF]
                .iter()
                .any(|end| listed(&pv, end).iter().any(|c| c == whole))
            {
                return Err(error(
                    "dms.not_a_part",
                    "the object to delete is not a part of the archive",
                    json!({ "id": part, "archive": whole, "hint": "only parts bound to the archive by container or containerOf are deleted with it" }),
                ));
            }
            if depth == 0 && !(self.select)(&part, &pv) {
                check_binding(&pv, &part)?;
                continue;
            }
            if !self.one(&part, &pv, depth)? {
                emptied = false;
            }
            if self.out.more {
                return Ok(false);
            }
        }
        Ok(emptied)
    }

    /// One part, bound to its whole: kept when frozen, else emptied and deleted within the
    /// budget; true when it is deleted with this batch.
    fn one(&mut self, part: &str, pv: &Value, depth: usize) -> Result<bool, String> {
        check_binding(pv, part)?;
        if is_frozen(pv) {
            self.out.kept += 1;
            return Ok(false);
        }
        let inner = self.empty(part, pv, depth + 1)?;
        if self.out.more || !inner {
            return Ok(false);
        }
        // deletable now
        let images = if self.full {
            0
        } else {
            all_ends(self.system, part, pv, END_IMAGES)?.len()
        };
        if self.full || (self.cost > 0 && self.cost + 1 + images > self.limit) {
            self.full = true;
            self.out.more = true;
            return Ok(false);
        }
        // a task part someone attached goes first, in the same order: no deletion, not counted
        self.out.ops.extend(crate::task::delete_ops(part, pv));
        self.out.images += images;
        self.cost += 1 + images;
        if self.cost >= self.limit {
            self.full = true;
        }
        Ok(true)
    }
}

/// A part met twice in the walk: the archives run in a circle, the archive contains itself
/// (`dms.container_chain`, as `addParts` and `finishUnpack` answer it).
fn chain(id: &str) -> String {
    error(
        "dms.container_chain",
        "the archive contains itself: the chain of archives runs in a circle",
        json!({ "id": id, "note": crate::unpack::NOTE_RECURSIVE,
                "hint": "a clerk unlinks container at the named part, then the archive is cleared again" }),
    )
}

/// Parts below [`MAX_DEPTH`] levels of archives: `dms.nesting_limit`, the technical limit the walk
/// follows.
fn too_deep(id: &str) -> String {
    error(
        "dms.nesting_limit",
        "the tree of archives is deeper than the module clears",
        json!({ "id": id, "max": MAX_DEPTH,
                "hint": "a clerk unlinks container at the named part, then the archive is cleared again" }),
    )
}
