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
//! A record or loose object that a live reference points at (a task that concerns it), or that is
//! not proven free of one, is not deleted ([`crate::blocked`]): the deletion of the document would
//! fail with it. Its own link to the deleted document (`document` of a record, `of` or
//! `containerOf` of a loose object) is ended instead, so that nothing of the module points at the
//! deleted document any more, and `dms:sweepRecords` takes it once the reference is gone. A failure
//! mark that a live reference points at stays.
//!
//! Records past the first 20 of a kind, and loose objects past the first 50, are not deleted
//! here: their link to the deleted document is ended in the same order (at most
//! [`UNLINK_PER_GONE`] records of each kind and as many loose objects), which costs no question
//! about references, and `dms:sweepRecords` deletes them. So a direct delete of a big archive is
//! not refused for the module's own objects. The answer gives their number in `unlinked`;
//! `referenced` ([`crate::blocked`]) names no ids, since a hook's answer may reach whoever deleted
//! the document.

use serde_json::{Value, json};

use crate::blocked::{Reader, guard};
use crate::loose::{LOOSE_PER_GONE, loose_gone};
use crate::records::{find_record_ids, record_ids_beyond};
use crate::task::{deletions, read_delete_ops};
use crate::view::has_type;
use crate::{END_CONTAINER_OF, END_DOCUMENT, END_OF, Host, IMAGE, RENDER_RECORD, UNPACK_RECORD, UPGRADE_FAILURE, error, with_hint};

/// Records of a kind, and loose objects, whose link to the deleted document is ended past the ones
/// deleted.
pub const UNLINK_PER_GONE: usize = 400;

/// The hint for a delete that meets a drone's lock on a record.
pub const HINT_LOCKED: &str = "a renderer or unpacker is working on this document; try again when its lock is released";

/// [`on_gone`], and first the assignments of the deleted document ended as the carrier `facets`
/// ([`crate::assign::end_assignments`]): a part with content deleted with its whole gets no delete
/// hook of its own. Only when the hook's view of the document before the delete (`old`) shows
/// assignments at `assignedTo` (or cuts that end short, or is missing): a document deleted directly
/// had them ended by `onDocumentDeleted` already, and a question then finds nothing. The answer
/// adds `unassigned` when some were ended.
pub fn on_gone_with(system: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let ended = match params.get("id").and_then(Value::as_str) {
        Some(id) if params.get("deleted").and_then(Value::as_bool) == Some(true) && was_assigned(params) => {
            crate::assign::end_assignments(facets, id)?
        }
        _ => 0,
    };
    let mut out = on_gone(system, params)?;
    if ended > 0 {
        out["unassigned"] = json!(ended);
    }
    Ok(out)
}

/// Whether the hook's view of the deleted document (`old`) shows it assigned: links at
/// `assignedTo`, or that end cut short; without the view, assumed so.
fn was_assigned(params: &Value) -> bool {
    let Some(old) = params.get("old").filter(|o| o.is_object()) else {
        return true;
    };
    let end = crate::END_ASSIGNED_TO;
    !crate::view::listed(old, end).is_empty()
        || old.get("referencesTruncated").is_some_and(|t| match t {
            Value::Array(a) => a.iter().any(|e| e.as_str() == Some(end)),
            Value::Object(o) => o.contains_key(end),
            _ => false,
        })
}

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
    let mut unlinks: Vec<Value> = vec![];
    for type_ in [RENDER_RECORD, UNPACK_RECORD] {
        for r in find_record_ids(system, type_, id)? {
            ops.extend(read_delete_ops(system, &r)?);
            records.push(r);
        }
        for r in record_ids_beyond(system, type_, id, UNLINK_PER_GONE)? {
            unlinks.push(json!({ "op": "unlink", "id": r, "end": END_DOCUMENT }));
        }
    }
    let (loose, beyond) = loose_gone(system, id, LOOSE_PER_GONE, UNLINK_PER_GONE)?;
    let loose_ids = crate::blocked::deleted_ids(&loose);
    ops.extend(loose);
    for (o, end) in beyond {
        unlinks.push(json!({ "op": "unlink", "id": o, "end": end }));
    }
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
    let unlinked = unlinks.len();
    ops.extend(unlinks);
    if !ops.is_empty() {
        system
            .order(&Value::Array(ops.clone()))
            .map_err(|e| with_hint(e, "lock.held", HINT_LOCKED))?;
    }
    let mut out = json!({ "deleted": deletions(&ops) });
    if unlinked > 0 {
        out["unlinked"] = json!(unlinked);
    }
    referenced.answer(&mut out, Reader::None);
    Ok(out)
}
