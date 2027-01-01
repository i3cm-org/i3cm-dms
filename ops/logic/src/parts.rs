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
//! Frozen parts are kept and counted; a part above a frozen one stays as well. Since
//! 0.7.0-alpha.21 a part that carries an open task ([`crate::task::open_task`]), or whose image
//! carries one, is kept the same way (not counted in `kept`, named in `open_tasks`): the carrier
//! sees such a task in the module's rooms, and the kernel would let it delete what someone still
//! works on. The images of a part are read for that only when the part goes in the batch. `more` is set only
//! when a deletable part remains: past the budget the walk goes on reading, without deleting,
//! until it finds one. `kept` is complete only when `more` is false.
//!
//! **References.** A part that a live reference points at (a task that concerns it, a binder that
//! holds it) would make the kernel refuse the whole batch ([`crate::blocked`]). So a page of up to
//! [`PAGE`] candidates (in the walk's order, counted as the budget is) is asked of the kernel in one
//! question first, the batch is planned from those proven free, and the batch is asked once more
//! before it goes. When the page leaves nothing to delete, the next page is asked in the same call
//! (at most [`PAGES`], while questions are left). A referenced part is left out and named in `referenced`; as with a frozen part,
//! the parts above it stay, its own parts go, and the budget goes to the others.
//!
//! `more` stays truthful without loops: it is set when a deletable part remains past the budget,
//! or when parts beyond the page, or not proven free (the budget of questions is spent), remain and
//! this batch deletes something. A batch that deletes nothing answers `more: false`, and
//! `referenced.more: true` when such parts remain: the referenced parts fill the pages, and the
//! references are ended first (or the parts deleted one by one) before the call is made again.

use std::cell::Cell;
use std::collections::HashSet;

use serde_json::{Value, json};

use crate::blocked::{Blocked, ROUNDS, among, among_keeping, deleted_ids};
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
    /// Parts left out because live references point at them (see the module text).
    pub referenced: Blocked,
    /// Parts and images that carry an open task ([`crate::task::open_task`], since
    /// 0.7.0-alpha.21): such a part is kept with the parts above it, as a frozen one, and so is a
    /// part whose image carries one. `retry` refuses the call for them (`dms.open_tasks`); the
    /// other callers keep them and name them with the referenced parts ([`Parts::open_as_referenced`]).
    pub open_tasks: Vec<String>,
    /// Set by [`crate::unpack::leftovers`] only: the direct parts of earlier content it found that
    /// this batch leaves in place (frozen parts inside, an open task, a live reference, not proven
    /// free, not bound to the archive), in the order found. `finishUnpack` records them in the log
    /// (since 0.7.0-alpha.25).
    pub remaining: Vec<String>,
    /// Set by [`crate::unpack::leftovers`] only: parts of earlier content were not read in this
    /// call, so `remaining` may be short.
    pub unread: bool,
}

impl Parts {
    /// The parts and images with open tasks named among the parts left out (`referenced`), for
    /// the callers that keep them and go on (the parts of earlier content in `addParts`,
    /// `finishUnpack` and `upgradeStock`).
    pub fn open_as_referenced(&mut self) {
        let open = std::mem::take(&mut self.open_tasks);
        self.referenced.extend(Blocked {
            items: open,
            ..Default::default()
        });
    }

    fn note_open(&mut self, id: &str) {
        if !self.open_tasks.iter().any(|o| o == id) {
            self.open_tasks.push(id.to_string());
        }
    }
}

/// Which parts one plan leaves out: those in `exclude`, and with `allow` every part not in it
/// (noted in `unasked`); `page` plans a page of candidates instead of the call's budget.
struct Limits<'a> {
    exclude: &'a HashSet<String>,
    allow: Option<&'a HashSet<String>>,
    page: bool,
    unasked: Cell<bool>,
}

impl<'a> Limits<'a> {
    fn new(exclude: &'a HashSet<String>, allow: Option<&'a HashSet<String>>, page: bool) -> Self {
        Limits {
            exclude,
            allow,
            page,
            unasked: Cell::new(false),
        }
    }
    fn limit(&self, limit: usize) -> usize {
        if self.page { PAGE.max(limit) } else { limit }
    }
}

/// Candidates asked about in one question before a batch is planned (counted as the budget is:
/// parts with their images).
pub const PAGE: usize = 200;

/// Pages asked about in one call at most, each only when the ones before leave nothing to delete
/// and questions are left.
pub const PAGES: usize = 4;

/// Plans a batch around live references (see the module text): a page of candidates is asked
/// first, the batch is planned from what is free, and the batch is asked again before it goes.
fn guarded(system: &dyn Host, plan: &dyn Fn(&Limits) -> Result<Parts, String>) -> Result<Parts, String> {
    let mut referenced = Blocked::default();
    let mut exclude: HashSet<String> = HashSet::new();
    let mut allow: HashSet<String> = HashSet::new();
    let mut kept = 0;
    let mut open: Vec<String> = vec![];
    for n in 0..PAGES {
        // the next page: candidates not asked about yet, those left out passed over
        let dry = plan(&Limits::new(&exclude, None, true))?;
        kept = dry.kept;
        let page: Vec<String> = deleted_ids(&dry.ops).into_iter().filter(|i| !allow.contains(i)).collect();
        if page.is_empty() {
            if n == 0 {
                return Ok(dry);
            }
            break;
        }
        // one question for the page; one kept back for the batch
        let found = among_keeping(system, &page, 1, true)?;
        exclude.extend(found.ids().map(String::from));
        referenced.extend(found);
        allow.extend(page);
        // a page that leaves nothing to delete: the next one, while questions are left
        let limits = Limits::new(&exclude, Some(&allow), false);
        let p = plan(&limits)?;
        open = p.open_tasks.clone();
        if !p.ops.is_empty() || !limits.unasked.get() || crate::blocked::left().is_some_and(|q| q <= 1) {
            break;
        }
    }
    for _ in 0..ROUNDS {
        let limits = Limits::new(&exclude, Some(&allow), false);
        let mut p = plan(&limits)?;
        open = p.open_tasks.clone();
        let asked = deleted_ids(&p.ops);
        let found = among(system, &asked)?;
        if found.is_empty() {
            // parts not asked about, or not proven free, remain: another call takes them, as
            // long as this one deletes something; else they are reported and stay
            let waiting = limits.unasked.get() || referenced.is_more();
            if waiting && !p.ops.is_empty() {
                p.more = true;
            } else if waiting {
                referenced.more = true;
            }
            p.referenced = referenced;
            return Ok(p);
        }
        exclude.extend(found.ids().map(String::from));
        allow = asked.into_iter().filter(|i| !found.contains(i)).collect();
        referenced.extend(found);
    }
    // no batch was proven free: nothing goes, the rest stays for a later call
    referenced.more = true;
    Ok(Parts {
        kept,
        referenced,
        open_tasks: open,
        ..Default::default()
    })
}

/// Plans the deletion of the parts of `archive` within `limit`, read as `system`; writes nothing.
/// A target that is not bound to its whole is refused with `dms.not_a_part`.
pub fn plan_delete_parts(system: &dyn Host, archive: &str, limit: usize) -> Result<Parts, String> {
    plan_delete_some(system, archive, limit, &|_, _| true)
}

/// As [`plan_delete_parts`], but only the direct parts of `archive` for which `select` (id, view)
/// holds, each with all of its own parts; the others are passed over and not counted.
pub fn plan_delete_some(system: &dyn Host, archive: &str, limit: usize, select: &dyn Fn(&str, &Value) -> bool) -> Result<Parts, String> {
    guarded(system, &|limits| plan_some_once(system, archive, limit, select, limits))
}

fn plan_some_once(
    system: &dyn Host,
    archive: &str,
    limit: usize,
    select: &dyn Fn(&str, &Value) -> bool,
    limits: &Limits,
) -> Result<Parts, String> {
    let view = system.get(archive)?;
    let mut walk = Walk {
        system,
        limit: limits.limit(limit),
        cost: 0,
        full: false,
        out: Parts::default(),
        seen: HashSet::from([archive.to_string()]),
        me: None,
        select,
        limits,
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
    guarded(system, &|limits| plan_listed_once(system, archive, ids, limit, limits))
}

fn plan_listed_once(system: &dyn Host, archive: &str, ids: &[String], limit: usize, limits: &Limits) -> Result<Parts, String> {
    let mut walk = Walk {
        system,
        limit: limits.limit(limit),
        cost: 0,
        full: false,
        out: Parts::default(),
        seen: HashSet::from([archive.to_string()]),
        me: None,
        select: &|_, _| true,
        limits,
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
    /// Parts left out for references.
    limits: &'a Limits<'a>,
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
        // an open task on the part keeps it, as a frozen one: its parts are not walked
        if crate::task::open_task(pv) {
            self.out.note_open(part);
            return Ok(false);
        }
        let inner = self.empty(part, pv, depth + 1)?;
        if self.out.more || !inner {
            return Ok(false);
        }
        // left out for references: its own parts went, it stays, and so does its whole
        if self.limits.exclude.contains(part) {
            return Ok(false);
        }
        if self.limits.allow.is_some_and(|a| !a.contains(part)) {
            self.limits.unasked.set(true);
            return Ok(false);
        }
        // deletable now
        let images = if self.full {
            0
        } else {
            let images = all_ends(self.system, part, pv, END_IMAGES)?;
            // an image with an open task would go with the part: the part stays (read only for
            // the batch itself, not for a page of candidates)
            if !self.limits.page {
                let mut open = false;
                for i in &images {
                    match self.system.get(i) {
                        Ok(iv) if crate::task::open_task(&iv) => {
                            self.out.note_open(i);
                            open = true;
                        }
                        Ok(_) => {}
                        Err(e) if crate::is_not_found(&e) => {}
                        Err(e) => return Err(e),
                    }
                }
                if open {
                    return Ok(false);
                }
            }
            images.len()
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
