//! The objects that follow a document out of rooms it leaves: those the channel lay in before it
//! moved (`adoptChannel` with another room, step `movedDocuments` of `upgradeStock`), and since
//! 0.7.0-alpha.21 `from` of `file`, the channel's room (and those of a move under way) of
//! `releaseFromChannel`, and `from` of `returnToChannel` ([`followers`]). Those three align the
//! loose objects directly at the document as before ([`crate::loose::Alignment`]); the walk goes
//! through them to their own followers and moves everything below. What one call leaves goes on
//! with `dms:alignRooms` and the `next` of the answer (`from`, `room`, `walk`).
//!
//! Two kinds of objects lie where a document lies without being moved with it by the kernel:
//!
//! * **Parts at every level** (`parts`, `images`; `@partOf`). They lie in every room of their whole
//!   through it, and they keep the placement of their own they were created with (`addParts` and
//!   `render` create them in the first room of their whole, which for a document of a channel is
//!   the channel's room). When the document leaves the old room, that own placement stays.
//! * **The module's loose objects at any of them** (`looseImages`, `looseParts`; see
//!   [`loose`](crate::loose)): a plain reference, so they lie only by placements of their own, in
//!   every room of the outermost document. The loose parts of an archive at the fourth level hang at
//!   a part of the document, not at the document itself.
//!
//! [`follow`] walks the document's parts, images and loose objects at every level, depth first in
//! the order of the kernel's ends, and plans for each follower with a placement of origin `own` in
//! a room the document leaves (`vacated`, the rooms of earlier moves): a placement of its own in
//! the channel's room first, where it has none (a part keeps the state it had before the move: one
//! placement of its own beside the one through its whole, so that unlinking it from its whole later
//! still leaves it a room), then `remove` there. A loose object is also placed in each room the
//! document will lie in (`target`) where it does not lie yet. Places come before removes, so that
//! no object loses its last room. Placements of other origins and in other rooms are never touched.
//! Only the module's own loose objects count ([`is_loose_of`](crate::loose::is_loose_of)); anything
//! else at the loose ends is passed over.
//!
//! **Bounded, and resumed.** The walk shares a [`Budget`] of reads, movements and time with the
//! rest of the call. Once it is spent (checked before each follower, after the first one of the
//! call's walk), the walk stops and answers where it stood ([`Frame`]s, at most one per level):
//! the movements planned so far go, and the next call goes on from there instead of reading the
//! followers done again. Size alone never stops a document for good. The walk gives up
//! ([`Follow::Stuck`]: nothing more of it is planned in this call, the caller leaves the document)
//! only at a follower the module cannot move: one with a type of another module, one whose types
//! the carrier `facets` cannot read, one listed that the carrier `system` does not read although
//! it is there, a view without `placements`, or a chain deeper than
//! [`MAX_DEPTH`](crate::parts::MAX_DEPTH). When earlier calls moved part of the walk already, those
//! movements stay: the document is left with some of its followers in the new room. That is the
//! move of a channel; the operations that take a document out of a room ([`followers`], since
//! 0.7.0-alpha.21) do not give up there but pass over such a follower with everything below it
//! ([`Rooms::skip`]) and move the rest.
//!
//! A resumed walk is checked first: each frame must still be the object before the position of
//! the frame above it (a loose one still the module's loose object of its node, with a valid
//! binding), and the position of the top frame must lie within its end; otherwise the walk starts
//! again from the document. Positions are positions in the kernel's ends: a follower deleted or
//! unlinked between two calls shifts them, so the resumed walk may pass a follower over. The
//! closing pass of the move (one that finds nothing to move) walks every document again from the
//! start and takes such a follower along.
//!
//! **Weak links of loose objects.** `of` and `containerOf` are weak references: deleting the whole
//! a loose object hangs at (a part of an archive, or the document) ends the link in the same
//! order, so the loose object is no longer listed at `looseImages` or `looseParts` and the walk does
//! not meet it. It is not moved: the hook `onGone` (or `sweepRecords`) deletes it by its `looseOf`.
//! A whole deleted in the call's own order reads as not found ([`Host::get`]), as before kernel
//! 0.13.0-beta.2.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::loose::{check_binding, is_loose_of};
use crate::view::{listed, rooms_of, strings};
use crate::{END_IMAGES, END_LOOSE_IMAGES, END_LOOSE_PARTS, END_PARTS, Host, is_not_found};

/// Reads per call of `adoptChannel` (the documents of the page, their types, and their followers:
/// views, pages of ends, the types of a follower that moves), as in `alignRooms`.
pub const FOLLOW_READS: usize = crate::loose::ALIGN_READS;

/// Movements per call of `adoptChannel` (the documents' and their followers'), and per document in
/// the step `movedDocuments` of `upgradeStock`. Each one the kernel carries out after the module's
/// time, in the call's order (and the move of a whole carries its parts along), so fewer than the
/// reads.
pub const FOLLOW_MOVES: usize = 250;

/// Module time per call of `adoptChannel`, in milliseconds, where the host has a clock, and of a
/// section of the step `movedDocuments`. The kernel's deadline for an order of module code is
/// 10 s and covers the kernel's own work on the order as well: the movements, and for the move of
/// a whole the placements of all its parts, which the module cannot time. Measured on kernel
/// 0.13.0-beta.1 with a budget of 4 s: steady calls took 4.0 to 4.1 s in all, a call that also
/// moved an archive of 1000 parts took 9.7 to 11.1 s. 2.5 s leaves about 7.5 s to the kernel.
pub const FOLLOW_MILLIS: u64 = 2500;

/// Ids read per page of an end that a view lists only in part.
const ENDS_PAGE: u32 = 100;

/// The ends a walk follows, and whether the objects there are loose (bound by a plain reference).
pub const ENDS: [(&str, bool); 4] = [
    (END_PARTS, false),
    (END_IMAGES, false),
    (END_LOOSE_IMAGES, true),
    (END_LOOSE_PARTS, true),
];

/// The reference ends a walk reads of a follower: those it follows, and those that tell how a loose
/// object is bound to its whole ([`crate::loose::check_binding`]); read with
/// [`Host::get_with`], so that the other references of a follower cost nothing.
pub const WALK_ENDS: [&str; 8] = [
    END_PARTS,
    END_IMAGES,
    END_LOOSE_IMAGES,
    END_LOOSE_PARTS,
    crate::END_DOCUMENT,
    crate::END_OF,
    crate::END_CONTAINER,
    crate::END_CONTAINER_OF,
];

/// What one call may spend: reads, movements (operations of the call's order) and time.
pub struct Budget<'a> {
    clock: &'a dyn Host,
    began: Option<u64>,
    millis: u64,
    max_reads: usize,
    max_ops: usize,
    /// Reads so far.
    pub reads: usize,
    /// Movements so far.
    pub ops: usize,
}

impl<'a> Budget<'a> {
    /// A budget from `began` (a time of `clock`; `None`: no time limit).
    pub fn new(clock: &'a dyn Host, began: Option<u64>, millis: u64, max_reads: usize, max_ops: usize) -> Self {
        Budget {
            clock,
            began,
            millis,
            max_reads,
            max_ops,
            reads: 0,
            ops: 0,
        }
    }

    /// Whether the reads, the movements or the time are spent.
    pub fn spent(&self) -> bool {
        self.reads >= self.max_reads
            || self.ops >= self.max_ops
            || self
                .began
                .is_some_and(|b| self.clock.millis().is_some_and(|n| n.saturating_sub(b) >= self.millis))
    }
}

/// Where a walk stood: an object of the walk, the end it was at ([`ENDS`]) and the position of the
/// next object there. The first frame is the document; each further one is the object at the
/// position before that of the frame above it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub id: String,
    pub end: usize,
    pub pos: usize,
}

/// The frames of a walk as `[[id, end, pos], …]`.
pub fn frames_json(frames: &[Frame]) -> Value {
    json!(frames.iter().map(|f| json!([f.id, f.end, f.pos])).collect::<Vec<_>>())
}

/// Frames from [`frames_json`]: at most one more than [`MAX_DEPTH`](crate::parts::MAX_DEPTH), each
/// with an id, an end of [`ENDS`] and a position; `None` for anything else.
pub fn frames_of(v: &Value) -> Option<Vec<Frame>> {
    let a = v.as_array()?;
    if a.is_empty() || a.len() > crate::parts::MAX_DEPTH + 1 {
        return None;
    }
    a.iter()
        .map(|f| {
            let f = f.as_array().filter(|f| f.len() == 3)?;
            let id = f[0].as_str().filter(|s| !s.is_empty())?.to_string();
            let end = usize::try_from(f[1].as_u64()?).ok().filter(|e| *e < ENDS.len())?;
            let pos = usize::try_from(f[2].as_u64()?).ok().filter(|p| *p <= u32::MAX as usize)?;
            Some(Frame { id, end, pos })
        })
        .collect()
}

/// What the walk over the followers of one document comes to.
#[derive(Debug, PartialEq)]
pub enum Follow {
    /// Through: the movements (none when every follower lies right already).
    Done { ops: Vec<Value> },
    /// The budget is spent: the movements so far, and where the next call goes on.
    Partial { ops: Vec<Value>, rest: Vec<Frame> },
    /// A follower the module cannot move: nothing is planned.
    Stuck,
}

/// Where the followers go: the channel's room, the rooms the document will lie in, the rooms it
/// leaves.
pub struct Rooms<'r> {
    pub room: &'r str,
    pub target: &'r [String],
    pub vacated: &'r [String],
    /// Whether the loose objects directly at the document get movements of their own here (the
    /// move of a channel). `file`, `releaseFromChannel`, `returnToChannel` and `alignRooms` align
    /// them by [`crate::loose::Alignment`] and pass `false`: the walk still goes through them to
    /// their own parts, images and loose objects.
    pub loose_at_document: bool,
    /// When set (the operations that take a document out of a room, since 0.7.0-alpha.21), a
    /// follower the module cannot move is passed over with everything below it and noted here,
    /// and the walk goes on with the rest; without it (the move of a channel) the walk gives up
    /// ([`Follow::Stuck`]) and the caller leaves the document.
    pub skip: Option<&'r std::cell::RefCell<Vec<String>>>,
    /// The namespace of the module whose type the document is, when that module goes on with
    /// `alignRooms` (since 0.7.0-alpha.22; only with `skip`): a follower whose types are all the
    /// module's or of `dms` (the base types and the task part aside) is passed through: it gets no
    /// movement (the module moves it itself), is noted in `skip`, and the walk goes on below it.
    pub owner: Option<&'r str>,
}

/// Whether a document view has objects that may follow it: parts, images, loose images or loose
/// parts (listed, or cut short in the view).
pub fn has_followers(view: &Value) -> bool {
    ENDS.iter().any(|(e, _)| !listed(view, e).is_empty() || truncated(view, e))
}

fn truncated(view: &Value, end: &str) -> bool {
    view.get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(end)))
}

/// An object of the walk with its view and the page of the end it is at, as read so far.
struct Node {
    frame: Frame,
    view: Value,
    page: Option<(usize, Vec<String>)>,
}

impl Node {
    fn new(frame: Frame, view: Value) -> Self {
        Node { frame, view, page: None }
    }

    /// The id at position `pos` of the end `end`: from the view, or from a page of the kernel's
    /// ends when the view lists only the first (one read per page).
    fn child(&mut self, system: &dyn Host, budget: &mut Budget, end: usize, pos: usize) -> Result<Option<String>, String> {
        let name = ENDS[end].0;
        if !truncated(&self.view, name) {
            return Ok(listed(&self.view, name).get(pos).cloned());
        }
        let cached = self
            .page
            .as_ref()
            .filter(|(at, ids)| *at <= pos && pos < at + ids.len().max(1) && self.frame.end == end);
        if cached.is_none() {
            budget.reads += 1;
            let ids = strings(Some(&system.ends(&self.frame.id, name, pos as u32, ENDS_PAGE)?));
            self.page = Some((pos, ids));
        }
        let (at, ids) = self.page.as_ref().expect("read above");
        Ok(ids.get(pos - at).cloned())
    }
}

/// The movements that bring the followers of document `id` (its carrier's `view`) out of the
/// rooms `rooms.vacated` (see the module text); read as `system`, which reads every type of an
/// object it moves through [`Host::all_types`]. `resume`: where an earlier call stopped (a walk
/// that does not lead from `id` along the ends as given starts again from the document). `seen`:
/// the objects the call's walks went to so far (a follower reached twice is planned once); this
/// walk adds its own.
pub fn follow(
    system: &dyn Host,
    budget: &mut Budget,
    seen: &mut HashSet<String>,
    rooms: &Rooms,
    id: &str,
    view: &Value,
    resume: Option<Vec<Frame>>,
) -> Result<Follow, String> {
    let me = system.me()?;
    let mut stack = match resume {
        Some(frames) => resumed(system, budget, &me, id, view, frames)?,
        None => None,
    }
    .unwrap_or_else(|| {
        vec![Node::new(
            Frame {
                id: id.to_string(),
                end: 0,
                pos: 0,
            },
            view.clone(),
        )]
    });
    let mut ops: Vec<Value> = vec![];
    let mut first = true;
    // a follower the module cannot move: the walk gives up, or (with `rooms.skip`) passes over it
    // and everything below it
    macro_rules! stuck {
        ($o:expr) => {{
            match rooms.skip {
                Some(s) => {
                    seen.insert($o.clone());
                    if !s.borrow().contains(&$o) {
                        s.borrow_mut().push($o.clone());
                    }
                    continue;
                }
                None => return Ok(Follow::Stuck),
            }
        }};
    }
    loop {
        let depth = stack.len();
        let Some(top) = stack.last_mut() else {
            return Ok(Follow::Done { ops });
        };
        if top.frame.end >= ENDS.len() {
            stack.pop();
            continue;
        }
        let (end, pos) = (top.frame.end, top.frame.pos);
        let Some(o) = top.child(system, budget, end, pos)? else {
            top.frame.end += 1;
            top.frame.pos = 0;
            top.page = None;
            continue;
        };
        // the budget is looked at before each follower, after the first of this walk; the walk
        // goes on at this follower
        if !first && budget.spent() {
            let rest = stack.iter().map(|n| n.frame.clone()).collect();
            return Ok(Follow::Partial { ops, rest });
        }
        first = false;
        top.frame.pos += 1;
        let node = top.frame.id.clone();
        if seen.contains(&o) {
            continue;
        }
        budget.reads += 1;
        let v = match system.get_with(&o, &WALK_ENDS) {
            Ok(v) => v,
            // listed but not read: gone (deleted since the list was read) is passed over; one that
            // is there and the carrier does not read is not moved blindly
            Err(e) if is_not_found(&e) => {
                budget.reads += 1;
                match system.all_types(&o) {
                    Err(e) if is_not_found(&e) => continue,
                    Err(e) => return Err(e),
                    Ok(_) => stuck!(o),
                }
            }
            Err(e) => return Err(e),
        };
        // at the loose ends only the module's own loose objects of this node follow
        let loose = ENDS[end].1;
        if loose && (check_binding(&v, &o).is_err() || !is_loose_of(&v, &node, &me)) {
            continue;
        }
        seen.insert(o.clone());
        // below the deepest level the module walks nothing is planned for the follower: passed over
        // as a whole, or the walk gives up
        if depth > crate::parts::MAX_DEPTH {
            stuck!(o);
        }
        // the loose objects directly at the document are the caller's to align: walked through only
        let mine = if loose && depth == 1 && !rooms.loose_at_document {
            vec![]
        } else {
            match movements(&v, &o, loose, rooms) {
                Some(m) => m,
                None => stuck!(o),
            }
        };
        if !mine.is_empty() {
            // a follower with a type of another module is moved by that module; one whose types
            // cannot be read is not moved blindly
            budget.reads += 1;
            match system.all_types(&o) {
                Ok(types) if crate::file::foreign_type(&types).is_none() => {
                    budget.ops += mine.len();
                    ops.extend(mine);
                }
                // the owning module's own follower: it moves it itself; the walk goes on below it
                Ok(types) if rooms.skip.is_some() && rooms.owner.is_some_and(|m| owned_only(&types, m)) => {
                    let s = rooms.skip.expect("checked");
                    if !s.borrow().contains(&o) {
                        s.borrow_mut().push(o.clone());
                    }
                }
                Ok(_) => stuck!(o),
                Err(e) if is_not_found(&e) => stuck!(o),
                Err(e) => return Err(e),
            }
        }
        stack.push(Node::new(Frame { id: o, end: 0, pos: 0 }, v));
    }
}

/// Whether the types of a follower are all of `dms`, the base, the task part or `module`, with at
/// least one of `module` (a follower [`Rooms::owner`] passes through).
fn owned_only(types: &[String], module: &str) -> bool {
    let own = |t: &String| t.split_once(':').is_some_and(|(ns, _)| ns == module);
    types.iter().any(own) && crate::file::foreign_type(&types.iter().filter(|t| !own(t)).cloned().collect::<Vec<_>>()).is_none()
}

/// The movements of one follower `o` (its view `v`; `loose`: reached at a loose end); `None` for a
/// view without `placements`.
fn movements(v: &Value, o: &str, loose: bool, rooms: &Rooms) -> Option<Vec<Value>> {
    let placements = v.get("placements").and_then(Value::as_array)?;
    let own = |r: &str| {
        placements
            .iter()
            .any(|p| p.get("room").and_then(Value::as_str) == Some(r) && p.get("origin").and_then(Value::as_str) == Some("own"))
    };
    let removes: Vec<&String> = rooms
        .vacated
        .iter()
        .filter(|r| !rooms.target.contains(*r) && own(r.as_str()))
        .collect();
    let mut mine = vec![];
    if loose {
        let have = rooms_of(v);
        for r in rooms.target.iter().filter(|r| !have.contains(*r)) {
            mine.push(json!({ "op": "place", "id": o, "room": r }));
        }
    } else if !removes.is_empty() && !own(rooms.room) {
        mine.push(json!({ "op": "place", "id": o, "room": rooms.room }));
    }
    for r in removes {
        mine.push(json!({ "op": "remove", "id": o, "room": r }));
    }
    Some(mine)
}

/// The nodes of a walk resumed at `frames`: each frame after the first must be the object at the
/// position before that of the frame above it, read again (a loose one still the module's loose
/// object of its node); `None` when they do not lead from `id` so.
fn resumed(
    system: &dyn Host,
    budget: &mut Budget,
    me: &str,
    id: &str,
    view: &Value,
    frames: Vec<Frame>,
) -> Result<Option<Vec<Node>>, String> {
    if frames.first().is_none_or(|f| f.id != id) {
        return Ok(None);
    }
    let mut nodes: Vec<Node> = vec![];
    for f in frames {
        let Some(parent) = nodes.last_mut() else {
            nodes.push(Node::new(f, view.clone()));
            continue;
        };
        let (end, pos) = (parent.frame.end, parent.frame.pos);
        if pos == 0 || parent.child(system, budget, end, pos - 1)?.as_deref() != Some(f.id.as_str()) {
            return Ok(None);
        }
        budget.reads += 1;
        let v = match system.get_with(&f.id, &WALK_ENDS) {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => return Ok(None),
            Err(e) => return Err(e),
        };
        if ENDS[end].1 && (check_binding(&v, &f.id).is_err() || !is_loose_of(&v, &parent.frame.id, me)) {
            return Ok(None);
        }
        nodes.push(Node::new(f, v));
    }
    // the position of the top frame lies within its end: the object before it is there
    let top = nodes.last_mut().expect("the document's frame");
    let (end, pos) = (top.frame.end, top.frame.pos);
    if pos > 0 && top.child(system, budget, end, pos - 1)?.is_none() {
        return Ok(None);
    }
    Ok(Some(nodes))
}

/// What the walk over the followers of one document came to in a call of `file`,
/// `releaseFromChannel`, `returnToChannel` or `alignRooms` (since 0.7.0-alpha.21).
#[derive(Debug, Default, PartialEq)]
pub struct Followers {
    /// The movements, places before removes.
    pub ops: Vec<Value>,
    pub placed: usize,
    pub removed: usize,
    /// Where the budget stopped the walk: the next call goes on there.
    pub rest: Option<Vec<Frame>>,
    /// Followers the module cannot move (a type of another module, one the carrier cannot read
    /// although it is listed, a view without `placements`, a chain deeper than
    /// [`MAX_DEPTH`](crate::parts::MAX_DEPTH)): passed over with everything below them; they keep
    /// their placements in the rooms left. The rest of the walk goes on.
    pub skipped: Vec<String>,
    /// The walk did not start in this call (the loose objects did not get through): the next
    /// call walks.
    pub pending: bool,
}

/// Followers named in `followers.skipped` at most.
pub const MAX_SKIPPED_NAMED: usize = 10;

impl Followers {
    /// `followers: {placed, removed, left?: true, skipped?, skippedCount?, moreHidden?, recover?}` in
    /// the answer `out`, when the walk planned movements or passed followers over: `skipped` names
    /// the first [`MAX_SKIPPED_NAMED`] followers passed over that `caller` may read, `skippedCount`
    /// counts those, `moreHidden: true` says that the carrier passed over others. They are this
    /// call's: a walk over several calls reports each call's own. `recover` (set by
    /// [`crate::file::Leaving`]) is `{id, from, room}` for `alignRooms` once the obstacle is gone.
    pub fn answer(&self, out: &mut Value, caller: &dyn Host) {
        if self.ops.is_empty() && self.skipped.is_empty() {
            return;
        }
        let mut f = json!({ "placed": self.placed, "removed": self.removed });
        if !self.skipped.is_empty() {
            let readable: Vec<&String> = self.skipped.iter().filter(|o| caller.get(o).is_ok()).collect();
            f["left"] = json!(true);
            f["skipped"] = json!(readable.iter().take(MAX_SKIPPED_NAMED).collect::<Vec<_>>());
            f["skippedCount"] = json!(readable.len());
            if readable.len() < self.skipped.len() {
                f["moreHidden"] = json!(true);
            }
            // filled in by the operation: the parameters of `alignRooms` that take them along later
            f["recover"] = Value::Null;
        }
        out["followers"] = f;
    }
}

/// The followers of document `id` (its carrier's `view`) out of the rooms `vacated`: a part or
/// image (at every level) with a placement of its own in such a room gets one in `room` first,
/// where it has none, then loses the one in the left room; the loose objects below the document's
/// own (those of its parts and loose objects) are placed in every room of `target` and leave the
/// rooms left. The loose objects directly at the document are walked through, not moved: the
/// caller aligns them ([`crate::loose::Alignment`]). Rooms of `target` are never left. A follower
/// the module cannot move is passed over with everything below it ([`Followers::skipped`]). One
/// walk with a budget of [`FOLLOW_READS`] reads, [`FOLLOW_MOVES`] movements (`used` of them spent
/// by the call already) and [`FOLLOW_MILLIS`] of module time from `began` (the start of the call),
/// resumed at `resume`.
#[allow(clippy::too_many_arguments)]
pub fn followers(
    system: &dyn Host,
    id: &str,
    view: &Value,
    room: &str,
    target: &[String],
    vacated: &[String],
    resume: Option<Vec<Frame>>,
    used: usize,
    began: Option<u64>,
    owner: Option<&str>,
) -> Result<Followers, String> {
    let mut budget = Budget::new(system, began, FOLLOW_MILLIS, FOLLOW_READS, FOLLOW_MOVES);
    budget.ops = used;
    let mut seen = HashSet::new();
    let skipped = std::cell::RefCell::new(vec![]);
    let rooms = Rooms {
        room,
        target,
        vacated,
        loose_at_document: false,
        skip: Some(&skipped),
        owner,
    };
    let (ops, rest) = match follow(system, &mut budget, &mut seen, &rooms, id, view, resume)? {
        Follow::Done { ops } => (ops, None),
        Follow::Partial { ops, rest } => (ops, Some(rest)),
        // not met with `skip` set
        Follow::Stuck => (vec![], None),
    };
    let count = |op: &str| ops.iter().filter(|o| o["op"] == op).count();
    Ok(Followers {
        placed: count("place"),
        removed: count("remove"),
        ops,
        rest,
        skipped: skipped.into_inner(),
        ..Default::default()
    })
}
