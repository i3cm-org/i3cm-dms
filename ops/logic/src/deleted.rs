//! Hook `onDocumentDeleted` (phase `after`, on `delete` of `dms:Document` and its subtypes, as the
//! carrier `system`): what of the module points at a deleted document lets go in the order that
//! deletes it, right after the delete. The filter hook `onGone` does the same work, but runs only
//! once at the end of an order; inside an explicit transaction that is after the kernel's check of
//! references (`object.referenced`), so a document with records could not be deleted there. The
//! hook runs inside the order that deletes, long before that check.
//!
//! * **One question first.** The hook asks the kernel what still points at the deleted document
//!   (`blockers` with its id; an id the order deleted needs no read right). Only the module's own
//!   links count: `document` of a rendering or unpacking record, `of` of a loose image and
//!   `containerOf` of a loose part. A document that none of them names (no records, no loose
//!   objects: every document without content) costs this question and nothing more.
//! * **The document itself** (`target` the deleted id): the work of `onGone`
//!   ([`crate::gone::release`]): its records and loose objects are deleted, those someone else
//!   points at let go of the document instead ([`crate::blocked`]), those beyond the limits are
//!   unlinked, and the failure marks of `upgradeStock` go. The same code, so both ways agree.
//! * **Parts deleted with it** (another `target`: the kernel runs no hook for them): the links of
//!   the module that point at them are ended (at most [`UNLINK_PER_CALL`]); `onGone` deletes the
//!   records and loose objects at the end of the order, as it always did.
//! * **Long answers.** The kernel names at most 100 references. When it counts more and named some
//!   of the module's, the hook asks again after its work, at most [`ROUNDS`] questions per delete,
//!   within the call's budget. Then `onGone` at the end of the order and the kernel's check decide.
//! * **Other answers.** A refused question does the work for the document itself as `onGone`
//!   would (the hook cannot tell that nothing points at it); a detach of the type (the document
//!   stays) asks nothing.
//!
//! The answer names no ids, as `onGone`'s: `deleted`, and `unlinked` and `referenced` when there
//! were any.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::{DOCUMENT, END_CONTAINER_OF, END_DOCUMENT, END_OF, Host, IMAGE, RENDER_RECORD, UNPACK_RECORD};

/// Questions per deleted document, at most.
pub const ROUNDS: usize = 4;
/// Links to parts deleted with the document ended per call.
pub const UNLINK_PER_CALL: usize = 400;

/// Whether a blocker names a link of the module's own objects to a document.
fn ours(b: &Value) -> Option<(&str, &str, &str)> {
    let s = |k: &str| b.get(k).and_then(Value::as_str).filter(|x| !x.is_empty());
    let (holder, type_, field, target) = (s("object")?, s("type")?, s("field")?, s("target")?);
    let mine = matches!(
        (type_, field),
        (RENDER_RECORD, END_DOCUMENT) | (UNPACK_RECORD, END_DOCUMENT) | (IMAGE, END_OF) | (DOCUMENT, END_CONTAINER_OF)
    );
    (mine && holder != target).then_some((holder, field, target))
}

pub fn on_document_deleted(system: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = params.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Ok(json!({ "deleted": 0 }));
    };
    // a detach of the type leaves the document and everything at it
    if params.pointer("/op/op").and_then(Value::as_str) == Some("detach") {
        return Ok(json!({ "deleted": 0 }));
    }
    let mut out = json!({ "deleted": 0 });
    let mut released = false;
    let mut ended: BTreeSet<(String, String)> = BTreeSet::new();
    let mut unlinked = 0;
    for _ in 0..ROUNDS {
        if !crate::blocked::take_question() {
            break;
        }
        let answer = match system.blockers(&[id.to_string()]) {
            Ok(a) => a,
            Err(_) => {
                // nothing proven: the work of `onGone` for the document itself
                if !released {
                    out = crate::gone::release(system, id)?;
                }
                break;
            }
        };
        let all: Vec<Value> = answer.get("blockers").and_then(Value::as_array).cloned().unwrap_or_default();
        let total = answer.get("total").and_then(Value::as_u64).unwrap_or(all.len() as u64);
        let truncated = total > all.len() as u64 || answer.get("total_capped").and_then(Value::as_bool).unwrap_or(false);
        let mine: Vec<(&str, &str, &str)> = all.iter().filter_map(ours).collect();
        if mine.is_empty() {
            break;
        }
        let mut progress = false;
        if !released && mine.iter().any(|(_, _, t)| *t == id) {
            released = true;
            progress = true;
            out = crate::gone::release(system, id)?;
        }
        let mut ops = vec![];
        for (holder, field, target) in mine.into_iter().filter(|(_, _, t)| *t != id) {
            if unlinked + ops.len() >= UNLINK_PER_CALL {
                break;
            }
            if ended.insert((holder.to_string(), field.to_string())) {
                ops.push(json!({ "op": "unlink", "id": holder, "end": field, "target": target }));
            }
        }
        if !ops.is_empty() {
            progress = true;
            unlinked += ops.len();
            system
                .order(&Value::Array(ops))
                .map_err(|e| crate::with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
        }
        if !truncated || !progress {
            break;
        }
    }
    if unlinked > 0 {
        let before = out.get("unlinked").and_then(Value::as_u64).unwrap_or(0);
        out["unlinked"] = json!(before + unlinked as u64);
    }
    Ok(out)
}
