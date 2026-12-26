//! The objects that follow a document of a channel out of the rooms the channel lay in before it
//! moved (`adoptChannel` with another room, step `movedDocuments` of `upgradeStock`).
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
//! [`follow`] walks the document's parts, images and loose objects at every level, and the parts
//! and loose objects of those, and plans: for each part or loose object with a placement of origin
//! `own` in a room the document leaves (`vacated`, the rooms of earlier moves), `remove` there;
//! for each loose object also `place` in each room the document will lie in (`target`) where it
//! does not lie yet, before its removes, so that no object loses its last room. Parts are not
//! placed: they lie in the target rooms through their whole. Placements of other origins and in
//! other rooms are never touched. Only the module's own loose objects count
//! ([`is_loose_of`](crate::loose::is_loose_of)); anything else at the loose ends is passed over.
//!
//! **Bounded.** At most [`FOLLOW_READS`] reads (views, pages of ends, types) and
//! [`FOLLOW_MOVES`] movements per document, and at most [`MAX_DEPTH`](crate::parts::MAX_DEPTH)
//! levels. Beyond, and at a follower that the carrier cannot move (a type of another module, a view
//! without `placements`), the walk gives up ([`Follow::Stuck`]): nothing of it is planned, and the
//! caller leaves the document as it is (it counts as left, and the channel keeps the rooms in
//! `formerRooms`, so the placements stay known).

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::loose::{check_binding, is_loose_of};
use crate::view::{listed, rooms_of, strings};
use crate::{END_IMAGES, END_LOOSE_IMAGES, END_LOOSE_PARTS, END_PARTS, Host, is_not_found};

/// Reads for the followers of one document at most (views, pages of ends, the types of a follower
/// that moves), and the reads after which `adoptChannel` takes up no further document with
/// followers in the same call (the same as the reads of `alignRooms`).
pub const FOLLOW_READS: usize = crate::loose::ALIGN_READS;

/// Movements for the followers of one document at most.
pub const FOLLOW_MOVES: usize = crate::loose::ALIGN_READS;

/// Ids read per page of an end that a view lists only in part.
const ENDS_PAGE: u32 = 100;

/// The ends a walk follows, and whether the objects there are loose (bound by a plain reference).
const ENDS: [(&str, bool); 4] = [
    (END_PARTS, false),
    (END_IMAGES, false),
    (END_LOOSE_IMAGES, true),
    (END_LOOSE_PARTS, true),
];

/// What the walk over the followers of one document comes to.
#[derive(Debug, PartialEq)]
pub enum Follow {
    /// The movements (none when every follower lies right already) and the reads they took.
    Done { ops: Vec<Value>, reads: usize },
    /// Given up after `reads` reads: more than the budget, or a follower the carrier cannot move.
    /// Nothing is planned.
    Stuck { reads: usize },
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

/// The movements that bring the followers of document `id` (its carrier's `view`) out of the
/// rooms `vacated` and, for loose objects, into the rooms `target` (see the module text); read as
/// `system`, which reads every type of an object it moves through [`Host::all_types`].
pub fn follow(system: &dyn Host, id: &str, view: &Value, target: &[String], vacated: &[String]) -> Result<Follow, String> {
    let me = system.me()?;
    let mut reads = 0usize;
    let mut ops: Vec<Value> = vec![];
    let mut seen: HashSet<String> = HashSet::from([id.to_string()]);
    let mut todo: Vec<(String, Value, usize)> = vec![(id.to_string(), view.clone(), 0)];
    while let Some((node, node_view, depth)) = todo.pop() {
        if depth > crate::parts::MAX_DEPTH {
            return Ok(Follow::Stuck { reads });
        }
        for (end, loose) in ENDS {
            let Some(ids) = ends_within(system, &node, &node_view, end, &mut reads)? else {
                return Ok(Follow::Stuck { reads });
            };
            for o in ids {
                if !seen.insert(o.clone()) {
                    continue;
                }
                reads += 1;
                if reads > FOLLOW_READS {
                    return Ok(Follow::Stuck { reads });
                }
                let v = match system.get(&o) {
                    Ok(v) => v,
                    Err(e) if is_not_found(&e) => continue,
                    Err(e) => return Err(e),
                };
                // at the loose ends only the module's own loose objects of this node follow
                if loose && (check_binding(&v, &o).is_err() || !is_loose_of(&v, &node, &me)) {
                    continue;
                }
                let Some(placements) = v.get("placements").and_then(Value::as_array) else {
                    return Ok(Follow::Stuck { reads });
                };
                let own = |r: &str| {
                    placements
                        .iter()
                        .any(|p| p.get("room").and_then(Value::as_str) == Some(r) && p.get("origin").and_then(Value::as_str) == Some("own"))
                };
                let mut mine = vec![];
                if loose {
                    let have = rooms_of(&v);
                    for r in target.iter().filter(|r| !have.contains(*r)) {
                        mine.push(json!({ "op": "place", "id": o, "room": r }));
                    }
                }
                for r in vacated.iter().filter(|r| !target.contains(*r) && own(r.as_str())) {
                    mine.push(json!({ "op": "remove", "id": o, "room": r }));
                }
                if !mine.is_empty() {
                    // a follower with a type of another module is moved by that module
                    reads += 1;
                    if reads > FOLLOW_READS || ops.len() + mine.len() > FOLLOW_MOVES {
                        return Ok(Follow::Stuck { reads });
                    }
                    match system.all_types(&o) {
                        Ok(types) if crate::file::foreign_type(&types).is_some() => return Ok(Follow::Stuck { reads }),
                        Ok(_) => {}
                        Err(e) if is_not_found(&e) => continue,
                        Err(e) => return Err(e),
                    }
                    ops.extend(mine);
                }
                todo.push((o, v, depth + 1));
            }
        }
    }
    Ok(Follow::Done { ops, reads })
}

/// The ids at `end` of `id`: from the view, or page by page when the view lists only the first
/// (each page one read); `None` once the reads or the ids pass [`FOLLOW_READS`].
fn ends_within(system: &dyn Host, id: &str, view: &Value, end: &str, reads: &mut usize) -> Result<Option<Vec<String>>, String> {
    if !truncated(view, end) {
        return Ok(Some(listed(view, end)));
    }
    let mut all: Vec<String> = vec![];
    loop {
        *reads += 1;
        if *reads > FOLLOW_READS {
            return Ok(None);
        }
        let page = strings(Some(&system.ends(id, end, all.len() as u32, ENDS_PAGE)?));
        let n = page.len();
        all.extend(page);
        // each id costs a read of its own
        if all.len() > FOLLOW_READS {
            return Ok(None);
        }
        if n < ENDS_PAGE as usize {
            return Ok(Some(all));
        }
    }
}
