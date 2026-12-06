//! Deleting the parts of an archive as the carrier, in batches.
//!
//! The carrier may delete any document, so the check is here: only documents whose `container` is
//! the archive being worked on (or, below it, a part of it) are deleted, each read before. Records
//! are never deleted here; they go with the hook on deleted documents.
//!
//! The batch counts documents over the whole tree: the kernel deletes a whole with its parts, so a
//! part that has parts itself is deleted only once it is empty, its own parts first (leaves first).
//! Frozen parts are kept and counted; a part above a frozen one stays as well.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::view::{all_ends, is_frozen, listed};
use crate::{END_CONTAINER, END_PARTS, Host, error};

/// At most this many documents are deleted per call.
pub const PARTS_PER_CALL: usize = 50;

/// Deepest nesting of archives followed.
const MAX_DEPTH: usize = 32;

/// The outcome of one batch.
#[derive(Debug, Default)]
pub struct Parts {
    /// The deletions, leaves first; empty when nothing is to be deleted.
    pub ops: Vec<Value>,
    /// Documents deleted (the length of `ops`).
    pub deleted: usize,
    /// Frozen parts kept; complete only when `more` is false (a batch stops at its limit).
    pub kept: usize,
    /// Deletable parts remain after this batch: call again.
    pub more: bool,
}

/// Plans the deletion of at most `limit` parts of `archive`, read as `system`; writes nothing.
/// A target that is not bound to its whole is refused with `dms.not_a_part`.
pub fn plan_delete_parts(system: &dyn Host, archive: &str, limit: usize) -> Result<Parts, String> {
    let view = system.get(archive)?;
    let mut walk = Walk {
        system,
        limit,
        out: Parts::default(),
        seen: HashSet::from([archive.to_string()]),
    };
    walk.empty(archive, &view, 0)?;
    walk.out.deleted = walk.out.ops.len();
    Ok(walk.out)
}

/// Deletes at most `limit` parts of `archive` as `system` (one order) and reports the batch.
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
    out: Parts,
    seen: HashSet<String>,
}

impl Walk<'_> {
    /// Deletes the parts of `whole` within the budget; true when none remains after this batch.
    fn empty(&mut self, whole: &str, view: &Value, depth: usize) -> Result<bool, String> {
        let parts = all_ends(self.system, whole, view, END_PARTS)?;
        if !parts.is_empty() && depth >= MAX_DEPTH {
            return Err(chain(whole));
        }
        let mut emptied = true;
        for part in parts {
            if self.out.ops.len() >= self.limit {
                self.out.more = true;
                return Ok(false);
            }
            if !self.seen.insert(part.clone()) {
                return Err(chain(&part));
            }
            let pv = self.system.get(&part)?;
            if !listed(&pv, END_CONTAINER).iter().any(|c| c == whole) {
                return Err(error(
                    "dms.not_a_part",
                    "the object to delete is not a part of the archive",
                    json!({ "id": part, "archive": whole, "hint": "only parts bound to the archive by container are deleted with it" }),
                ));
            }
            if is_frozen(&pv) {
                self.out.kept += 1;
                emptied = false;
                continue;
            }
            if !self.empty(&part, &pv, depth + 1)? {
                emptied = false;
                continue;
            }
            if self.out.ops.len() >= self.limit {
                self.out.more = true;
                return Ok(false);
            }
            self.out.ops.push(json!({ "op": "delete", "id": part }));
        }
        Ok(emptied)
    }
}

fn chain(id: &str) -> String {
    error(
        "dms.container_chain",
        "the chain of archives is too deep or runs in a circle",
        json!({ "id": id, "hint": "a circle is unlinked by a clerk" }),
    )
}
