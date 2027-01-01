//! Deleting around live references. The kernel refuses a whole order (`object.referenced`) when, at
//! its end, a live object outside what the order deletes still points at something it deletes. The
//! module deletes many objects in one order (parts, images, records, marks), and one reference of
//! someone else (a task that concerns a part, a binder that holds it) would make every deletion of
//! the order fail. So before such a batch the module asks the kernel what stands in the way
//! (`blockers`, as the identity that deletes, the carrier `system`), leaves the objects that are
//! referenced out of the batch and reports them; everything else of the batch goes as before.
//!
//! * **What counts.** Every reference the kernel names. The links of the module's own records and
//!   loose objects to their document (`dms:RenderRecord.document`, `dms:UnpackRecord.document`,
//!   `dms:Image.of`, `dms:Document.containerOf`) and `concerns` are weak: the kernel neither counts
//!   nor names them, and ends them with the delete. The exception kept for a record's link to a
//!   document that has content in its view, or that the carrier cannot read any more (deleted
//!   earlier in the same order), is a fallback only: with weak links the kernel never names it. A
//!   record's link to a live document without content would count like any other reference.
//! * **Which object.** A reference names the object of the deleted set it points at (`target`): a
//!   candidate itself, or a part or image deleted with it, which is followed up along `container`
//!   and `document` to its candidate. When the answer cannot be attributed (references the carrier
//!   may not read, more than the kernel lists, a target it does not name), the candidates not
//!   attributed are halved and each half asked on its own, down to single objects; references held
//!   by other candidates do not count there. A single object whose question is unclear or refused
//!   counts as referenced.
//! * **Rounds.** An object left out may itself point at another candidate: the rest is asked
//!   again, at most [`ROUNDS`] times in all. When the last round still finds something, the rest is
//!   not proven free and is left out as well.
//! * **Budget.** One call of an operation asks at most [`QUESTIONS`] questions in all
//!   ([`per_call`]). Once they are spent, nothing more is asked: what is not proven free yet is left
//!   out (`referenced.more`), and only what was proven free is deleted.
//! * **Other refusals.** When the first question of a batch is refused for another reason
//!   (`object.frozen`, `room.not_empty`, `object.not_found`, `blockers.unavailable`, …), nothing is
//!   left out: the delete goes as before and the kernel decides.
//! * **Failed reads.** A read on the way (the document a record points at, a whole above a part)
//!   that fails with anything but `object.not_found`, and a question that fails so that the
//!   database aborted the order ([`crate::aborts`]), end the call with that error: the order cannot
//!   go on after such a failure (the kernel ends it with `order.aborted`), and the caller learns the
//!   real cause instead.
//!
//! The answer of an operation names the objects left out as `referenced: {count, items: [{id}],
//! moreHidden?, more?}` ([`Blocked::answer`]): `count` the referenced objects the caller may read,
//! `items` the first [`MAX_LISTED`] of them, `moreHidden: true` when the carrier found referenced
//! objects the caller may not read, `more: true` when objects were left out without proof either
//! way (the budget was spent, or the rounds). Neither the referencing objects nor the number of
//! references are named. Hook answers name no ids (`count` 0, `moreHidden: true`).

use std::cell::Cell;
use std::collections::HashSet;

use serde_json::{Value, json};

use crate::view::{has_type, listed};
use crate::{END_CONTAINER, END_DOCUMENT, Host, IMAGE, RENDER_RECORD, UNPACK_RECORD};

/// Rounds per batch, each after leaving out what the one before found.
pub const ROUNDS: usize = 4;
/// Questions to the kernel per call of an operation ([`per_call`]).
pub const QUESTIONS: usize = 16;
/// Objects named in `referenced.items`.
pub const MAX_LISTED: usize = 10;
/// Levels followed up from a part or image to its candidate.
const MAX_UP: usize = 40;

thread_local! {
    /// Questions left in the current call of an operation; `None` outside one (no limit).
    static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Runs one call of an operation with a fresh budget of [`QUESTIONS`] questions.
pub fn per_call<T>(f: impl FnOnce() -> T) -> T {
    let before = LEFT.with(|l| l.replace(Some(QUESTIONS)));
    let out = f();
    LEFT.with(|l| l.set(before));
    out
}

/// Questions left in the current call (`None` outside [`per_call`]).
pub fn left() -> Option<usize> {
    LEFT.with(Cell::get)
}

/// Takes one question of the budget, unless no more than `keep` are left.
fn take(keep: usize) -> bool {
    LEFT.with(|l| match l.get() {
        None => true,
        Some(n) if n > keep => {
            l.set(Some(n - 1));
            true
        }
        Some(_) => false,
    })
}

/// Objects left out of a deletion: those live references point at (`items`) and those not
/// proven free (`unsure`), in the order they were found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub items: Vec<String>,
    pub unsure: Vec<String>,
    /// More may be referenced than these: a batch was not asked about in full.
    pub more: bool,
}

/// Who reads the ids of an answer's `referenced`.
#[derive(Clone, Copy)]
pub enum Reader<'a> {
    /// The caller of the operation: only the ids it may read are counted and listed.
    Caller(&'a dyn Host),
    /// Nobody (a hook, a log): no ids.
    None,
}

impl Blocked {
    /// Nothing left out.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.unsure.is_empty() && !self.more
    }
    /// Objects left out.
    pub fn len(&self) -> usize {
        self.items.len() + self.unsure.len()
    }
    /// Whether `id` is left out.
    pub fn contains(&self, id: &str) -> bool {
        self.items.iter().chain(&self.unsure).any(|i| i == id)
    }
    /// The objects left out, referenced first.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.items.iter().chain(&self.unsure).map(String::as_str)
    }
    /// Whether more may be left out or referenced than `items` says.
    pub fn is_more(&self) -> bool {
        self.more || !self.unsure.is_empty()
    }
    /// Adds the objects of `other` not listed yet.
    pub fn extend(&mut self, other: Blocked) {
        for id in other.items {
            self.unsure.retain(|u| *u != id);
            if !self.items.contains(&id) {
                self.items.push(id);
            }
        }
        for id in other.unsure {
            if !self.contains(&id) {
                self.unsure.push(id);
            }
        }
        self.more |= other.more;
    }
    /// Puts `referenced` into the answer `out` when something was left out (see the module text):
    /// the ids only as far as `reader` may read them.
    pub fn answer(&self, out: &mut Value, reader: Reader) {
        if self.is_empty() {
            return;
        }
        let readable: Vec<&String> = match reader {
            Reader::Caller(c) => self.items.iter().filter(|id| c.get(id).is_ok()).collect(),
            Reader::None => vec![],
        };
        let items: Vec<Value> = readable.iter().take(MAX_LISTED).map(|id| json!({ "id": id })).collect();
        let mut r = json!({ "count": readable.len(), "items": items });
        if readable.len() < self.items.len() {
            r["moreHidden"] = json!(true);
        }
        if self.is_more() {
            r["more"] = json!(true);
        }
        out["referenced"] = r;
    }
}

/// Whether a blocker of the kernel's answer is a link of the module's own records to a document
/// with content, or to one the carrier cannot read any more (it reads every live document: one
/// deleted earlier in the same order, whose hook has yet to run), which go with their document in
/// the same order (`onGone`). A live document without content keeps its records: they count.
/// A read that fails with anything but `object.not_found` is passed on (see the module text).
fn own(system: &dyn Host, b: &Value) -> Result<bool, String> {
    let t = b.get("type").and_then(Value::as_str);
    if !((t == Some(RENDER_RECORD) || t == Some(UNPACK_RECORD)) && b.get("field").and_then(Value::as_str) == Some(END_DOCUMENT)) {
        return Ok(false);
    }
    let Some(d) = b.get("target").and_then(Value::as_str) else {
        return Ok(false);
    };
    match system.get(d) {
        Ok(v) => Ok(v.get("content").is_some_and(Value::is_object)),
        Err(e) if crate::is_not_found(&e) => Ok(true),
        Err(e) => Err(e),
    }
}

/// The kernel's answer to one question.
enum Asked {
    /// Nothing stands in the way.
    Free,
    /// The references that count, and whether there may be more than these.
    Refs(Vec<Value>, bool),
    /// Refused for another reason.
    Refused,
    /// Not asked: the budget is spent.
    Spent,
}

/// Asks `blockers(ids)`, unless no more than `keep` questions are left. References held by an
/// object of `inner` do not count. A refusal after which the order cannot go on, and a read on the
/// way that fails, are passed on.
fn ask(system: &dyn Host, ids: &[String], keep: usize, inner: Option<&HashSet<&str>>) -> Result<Asked, String> {
    if !take(keep) {
        return Ok(Asked::Spent);
    }
    let a = match system.blockers(ids) {
        Ok(a) => a,
        Err(e) if crate::aborts(&e) => return Err(e),
        Err(_) => return Ok(Asked::Refused),
    };
    let all: Vec<Value> = a.get("blockers").and_then(Value::as_array).cloned().unwrap_or_default();
    let total = a.get("total").and_then(Value::as_u64).unwrap_or(all.len() as u64);
    let more = a.get("more_hidden").and_then(Value::as_bool).unwrap_or(false)
        || a.get("total_capped").and_then(Value::as_bool).unwrap_or(false)
        || total > all.len() as u64;
    let mut refs: Vec<Value> = vec![];
    for b in all {
        if own(system, &b)? {
            continue;
        }
        if inner.is_none_or(|s| b.get("object").and_then(Value::as_str).is_none_or(|o| !s.contains(o))) {
            refs.push(b);
        }
    }
    if refs.is_empty() && !more {
        Ok(Asked::Free)
    } else {
        Ok(Asked::Refs(refs, more))
    }
}

/// The candidate `target` belongs to: itself, or the whole above it (along `container`, for an
/// image `document`) that is a candidate. An object on the way that is not found ends the walk
/// (`None`); any other failed read is passed on.
fn candidate_of(system: &dyn Host, target: &str, set: &HashSet<&str>) -> Result<Option<String>, String> {
    let mut at = target.to_string();
    for _ in 0..MAX_UP {
        if set.contains(at.as_str()) {
            return Ok(Some(at));
        }
        let v = match system.get(&at) {
            Ok(v) => v,
            Err(e) if crate::is_not_found(&e) => return Ok(None),
            Err(e) => return Err(e),
        };
        let end = if has_type(&v, IMAGE) { END_DOCUMENT } else { END_CONTAINER };
        let Some(up) = listed(&v, end).into_iter().next() else {
            return Ok(None);
        };
        at = up;
    }
    Ok(None)
}

/// Which of `ids` live references point at, were they deleted together now: one question, and
/// halves of the candidates it leaves unclear (see the module text). `inner`: the candidates of the
/// round, whose own references do not count; `None` for the first question of a round, which the
/// kernel answers for the whole set, and whose refusal leaves nothing out.
fn probe(system: &dyn Host, ids: &[String], keep: usize, inner: Option<&HashSet<&str>>) -> Result<Blocked, String> {
    let mut out = Blocked::default();
    if ids.is_empty() {
        return Ok(out);
    }
    let (refs, more) = match ask(system, ids, keep, inner)? {
        Asked::Free => return Ok(out),
        Asked::Spent => {
            out.unsure = ids.to_vec();
            return Ok(out);
        }
        Asked::Refused if inner.is_none() => return Ok(out),
        Asked::Refused => (vec![], true),
        Asked::Refs(r, m) => (r, m),
    };
    let set: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut unclear = more;
    let mut found: HashSet<String> = HashSet::new();
    for b in &refs {
        let candidate = match b.get("target").and_then(Value::as_str) {
            Some(t) => candidate_of(system, t, &set)?,
            None => None,
        };
        match candidate {
            Some(c) => {
                found.insert(c);
            }
            None => unclear = true,
        }
    }
    out.items = ids.iter().filter(|i| found.contains(*i)).cloned().collect();
    if !unclear {
        return Ok(out);
    }
    let open: Vec<String> = ids.iter().filter(|i| !found.contains(*i)).cloned().collect();
    if open.is_empty() {
        return Ok(out);
    }
    if open.len() == 1 && ids.len() == 1 {
        // a single object whose question stays unclear counts as referenced
        out.items = open;
        return Ok(out);
    }
    let whole: HashSet<&str> = match inner {
        Some(s) => s.clone(),
        None => set.clone(),
    };
    let (a, b) = open.split_at(open.len().div_ceil(2));
    out.extend(probe(system, a, keep, Some(&whole))?);
    out.extend(probe(system, b, keep, Some(&whole))?);
    Ok(out)
}

/// Which of `ids` are left out of deleting them together, with `keep` questions kept back for
/// later: [`probe`] in up to [`ROUNDS`] rounds, each on the rest. With `checked_later` the caller
/// asks once more about what it deletes: a round the budget leaves no question for ends the
/// rounds, and the rest stays a candidate; without it, the rest counts as not proven free. A read
/// that fails on the way is passed on (see the module text).
pub fn among_keeping(system: &dyn Host, ids: &[String], keep: usize, checked_later: bool) -> Result<Blocked, String> {
    let mut out = Blocked::default();
    let mut rest: Vec<String> = vec![];
    for id in ids {
        if !rest.contains(id) {
            rest.push(id.clone());
        }
    }
    for round in 0..ROUNDS {
        if rest.is_empty() {
            return Ok(out);
        }
        if round > 0 && checked_later && left().is_some_and(|n| n <= keep) {
            return Ok(out);
        }
        let found = probe(system, &rest, keep, None)?;
        if found.is_empty() {
            return Ok(out);
        }
        rest.retain(|i| !found.contains(i));
        out.extend(found);
    }
    // the last round still found something: the rest is not proven free
    for id in rest {
        if !out.contains(&id) {
            out.unsure.push(id);
        }
    }
    Ok(out)
}

/// [`among_keeping`] with the whole budget.
pub fn among(system: &dyn Host, ids: &[String]) -> Result<Blocked, String> {
    among_keeping(system, ids, 0, false)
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
    if blocked.items.is_empty() && blocked.unsure.is_empty() {
        return ops;
    }
    ops.into_iter()
        .filter(|o| {
            let at = o["id"].as_str().is_some_and(|i| blocked.contains(i));
            !(at && (o["op"] == "delete" || (o["op"] == "detach" && o["type"] == crate::task::TASK)))
        })
        .collect()
}

/// The operations `ops` with the deletions left out that live references stand in the way of, or
/// that are not proven free ([`among`]), and those objects.
pub fn guard(system: &dyn Host, ops: Vec<Value>) -> Result<(Vec<Value>, Blocked), String> {
    let ids = deleted_ids(&ops);
    let blocked = among(system, &ids)?;
    Ok((without(ops, &blocked), blocked))
}

/// The error for a single object the caller asked to delete that live references point at
/// (`dms.referenced`, 409), with what the caller may know of them (see [`Referrers`]).
pub fn referenced_error(id: &str, r: &Referrers, hint: &str) -> String {
    let mut params = json!({ "id": id, "count": r.readable, "hint": hint });
    if r.hidden {
        params["moreHidden"] = json!(true);
    }
    crate::error("dms.referenced", "live references point at the object; it is not deleted", params)
}

/// The live objects that stand in the way of deleting a set, as far as the caller may know them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Referrers {
    /// Referencing objects the caller may read.
    pub readable: u64,
    /// The carrier saw more than these.
    pub hidden: bool,
}

/// What stands in the way of deleting `ids` together, as `caller` may know it; `None` when nothing
/// does or the question is refused (the kernel decides). A read that fails on the way is passed on.
pub fn referrers(caller: &dyn Host, system: &dyn Host, ids: &[String]) -> Result<Option<Referrers>, String> {
    let Asked::Refs(refs, more) = ask(system, ids, 0, None)? else {
        return Ok(None);
    };
    let mut holders: Vec<&str> = refs.iter().filter_map(|b| b.get("object").and_then(Value::as_str)).collect();
    holders.sort_unstable();
    holders.dedup();
    let readable = holders.iter().filter(|h| caller.get(h).is_ok()).count();
    Ok(Some(Referrers {
        readable: readable as u64,
        hidden: more || readable < holders.len(),
    }))
}
