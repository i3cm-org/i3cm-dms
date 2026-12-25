//! Hook `onGone`: the filter hook `leave` on the named filter `stored` (every document with
//! content). It acts only when the document was deleted (`"deleted": true`), also for parts the
//! kernel deletes with their whole and for documents another module deletes: as the carrier
//! `system`, it deletes the records of rendering and unpacking whose `documentId` is the deleted
//! id, and the loose images and parts of the deleted document (`looseOf` equal to its id), at most
//! 50 per call, frozen ones left out, and the failure marks `upgradeStock` left for it
//! (`dms:UpgradeFailure` whose `objectId` is the deleted id). Deleting a loose part runs the hook again for it. A record
//! locked by a drone makes the whole delete fail with the kernel's `lock.held`; the module adds a
//! hint. Records and loose objects left by ways without hooks, or beyond the 50, are cleared by
//! `dms:sweepRecords`. A task part on any of them is detached first, in the same order.

use serde_json::{Value, json};

use crate::loose::{LOOSE_PER_GONE, loose_deletions};
use crate::records::find_record_ids;
use crate::task::{deletions, read_delete_ops};
use crate::{Host, RENDER_RECORD, UNPACK_RECORD, UPGRADE_FAILURE, error, with_hint};

/// The hint for a delete that meets a drone's lock on a record.
pub const HINT_LOCKED: &str = "a renderer or unpacker is working on this document; try again when its lock is released";

pub fn on_gone(system: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    if params.get("deleted").and_then(Value::as_bool) != Some(true) {
        return Ok(json!({ "deleted": 0 }));
    }
    // each read before its delete: a task part goes first, in the same order
    let mut ops = vec![];
    for type_ in [RENDER_RECORD, UNPACK_RECORD] {
        for r in find_record_ids(system, type_, id)? {
            ops.extend(read_delete_ops(system, &r)?);
        }
    }
    ops.extend(loose_deletions(system, id, LOOSE_PER_GONE)?);
    for m in crate::records::find_marks(system, UPGRADE_FAILURE, id)? {
        ops.extend(read_delete_ops(system, &m)?);
    }
    if !ops.is_empty() {
        system
            .order(&Value::Array(ops.clone()))
            .map_err(|e| with_hint(e, "lock.held", HINT_LOCKED))?;
    }
    Ok(json!({ "deleted": deletions(&ops) }))
}
