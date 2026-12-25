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
//!
//! A record or loose object that a live reference points at (a task that concerns it) is not
//! deleted ([`crate::blocked`]): the deletion of the document would fail with it. Its own link to
//! the deleted document (`document` of a record, `of` or `containerOf` of a loose object) is ended
//! instead, so that nothing of the module points at the deleted document any more, and
//! `dms:sweepRecords` takes it once the reference is gone. A failure mark that a live reference
//! points at stays. The answer names them in `referenced`.

use serde_json::{Value, json};

use crate::blocked::{Reader, guard};
use crate::loose::{LOOSE_PER_GONE, loose_deletions};
use crate::records::find_record_ids;
use crate::task::{deletions, read_delete_ops};
use crate::view::has_type;
use crate::{END_CONTAINER_OF, END_DOCUMENT, END_OF, Host, IMAGE, RENDER_RECORD, UNPACK_RECORD, UPGRADE_FAILURE, error, with_hint};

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
    // each read before its delete: a task part goes first, in the same order; the end each holds
    // at the deleted document, ended instead of the delete when a live reference points at it
    let mut ops = vec![];
    let mut records: Vec<String> = vec![];
    for type_ in [RENDER_RECORD, UNPACK_RECORD] {
        for r in find_record_ids(system, type_, id)? {
            ops.extend(read_delete_ops(system, &r)?);
            records.push(r);
        }
    }
    let loose = loose_deletions(system, id, LOOSE_PER_GONE)?;
    let loose_ids = crate::blocked::deleted_ids(&loose);
    ops.extend(loose);
    for m in crate::records::find_marks(system, UPGRADE_FAILURE, id)? {
        ops.extend(read_delete_ops(system, &m)?);
    }
    let (mut ops, referenced) = guard(system, ops);
    for o in referenced.ids() {
        let end = if records.iter().any(|r| r == o) {
            END_DOCUMENT
        } else if !loose_ids.iter().any(|l| l == o) {
            continue;
        } else if system.get(o).is_ok_and(|v| has_type(&v, IMAGE)) {
            END_OF
        } else {
            END_CONTAINER_OF
        };
        ops.push(json!({ "op": "unlink", "id": o, "end": end }));
    }
    if !ops.is_empty() {
        system
            .order(&Value::Array(ops.clone()))
            .map_err(|e| with_hint(e, "lock.held", HINT_LOCKED))?;
    }
    let mut out = json!({ "deleted": deletions(&ops) });
    referenced.answer(&mut out, Reader::Kernel);
    Ok(out)
}
