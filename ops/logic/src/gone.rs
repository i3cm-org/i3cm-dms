//! Hook `onGone`: the filter hook `leave` on the named filter `stored` (every document with
//! content). It acts only when the document was deleted (`"deleted": true`), also for parts the
//! kernel deletes with their whole and for documents another module deletes: as the carrier
//! `system`, it deletes the records of rendering and unpacking whose `documentId` is the deleted
//! id, and the loose images and parts of the deleted document (`looseOf` equal to its id), at most
//! 50 per call, frozen ones left out, and the failure marks `upgradeStock` left for it
//! (`dms:UpgradeFailure` whose `objectId` is the deleted id). Deleting a loose part runs the hook
//! again for it. Records and loose objects left by ways without hooks, or beyond the 50, are
//! cleared by `dms:sweepRecords`. A task part on any of them is detached first, in the same order.
//!
//! The links of records and loose objects to their document (`document`, `of`, `containerOf`) are
//! weak: the kernel ends them when the document is deleted, before this hook runs, so nothing of
//! the module points at the deleted document and none of them can refuse the delete. The kernel's
//! ending of the link is also where a drone's lock on a record refuses the delete (`lock.held`, in
//! the deleter's order); the hint this hook adds to a `lock.held` of its own order stays.
//!
//! A record or loose object that a live reference points at (a task that concerns it), or that is
//! not proven free of one, is not deleted ([`crate::blocked`]): deleting it would fail the order.
//! It stays until `dms:sweepRecords` takes it once the reference is gone; its link to the deleted
//! document is ended here only where it still exists (a fallback, never the case with weak links).
//! A failure mark that a live reference points at stays.
//!
//! Records past the first 20 of a kind, and loose objects past the first 50, are not deleted here:
//! `dms:sweepRecords` deletes them (it finds them by `documentId` and `looseOf`). A loose object
//! past the 50 whose link to the deleted document still exists has it ended (at most
//! [`UNLINK_PER_GONE`]; a fallback as above); the answer counts those in `unlinked`, absent when
//! none. `referenced` ([`crate::blocked`]) names no ids, since a hook's answer may reach whoever
//! deleted the document.

use serde_json::{Value, json};

use crate::blocked::{Reader, guard};
use crate::loose::{LOOSE_PER_GONE, loose_gone};
use crate::records::find_record_ids;
use crate::task::{deletions, read_delete_ops};
use crate::view::{has_type, listed};
use crate::{END_CONTAINER_OF, END_DOCUMENT, END_OF, Host, IMAGE, RENDER_RECORD, UNPACK_RECORD, UPGRADE_FAILURE, error, with_hint};

/// Loose objects past the ones deleted whose link to the deleted document is ended where it still
/// exists.
pub const UNLINK_PER_GONE: usize = 400;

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
    let mut records: Vec<String> = vec![];
    let mut unlinks: Vec<Value> = vec![];
    for type_ in [RENDER_RECORD, UNPACK_RECORD] {
        for r in find_record_ids(system, type_, id)? {
            ops.extend(read_delete_ops(system, &r)?);
            records.push(r);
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
    let (mut ops, referenced) = guard(system, ops)?;
    // a referenced object stays; its link to the deleted document is ended only where the kernel
    // did not end it already
    for o in referenced.ids() {
        if !records.iter().any(|r| r == o) && !loose_ids.iter().any(|l| l == o) {
            continue;
        }
        let Ok(view) = system.get(o) else { continue };
        let end = if records.iter().any(|r| r == o) {
            END_DOCUMENT
        } else if has_type(&view, IMAGE) {
            END_OF
        } else {
            END_CONTAINER_OF
        };
        if listed(&view, end).iter().any(|d| d == id) {
            ops.push(json!({ "op": "unlink", "id": o, "end": end }));
        }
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
