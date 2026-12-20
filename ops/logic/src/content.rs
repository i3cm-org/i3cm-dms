//! Hook `onContent`: runs after new content of a `dms:Document` (also of subtypes), on every way of
//! writing content, as the module's carrier. In this order, and writing only what changes:
//!
//! 1. **Records first**, before any early exit: a document whose media type a tool family handles
//!    has exactly one rendering record (`dms:RenderRecord` in the work room: `documentId`,
//!    `mediaType` normalized, `hasMd` as the document has `md`, `mdTries = 0`); an archive has
//!    exactly one unpacking record (`dms:UnpackRecord`), with `unpackState = waiting` when it lies
//!    in an archive (as a part or a loose part) whose own record is not finished (no attempt yet,
//!    or `partial`). Mails (`message/rfc822`) get none. A second record of a kind is deleted.
//! 2. No content hash, a mail, or a `contentHash` with another prefix than `sha256:`: nothing more
//!    to do, the owning module keeps that hash. `contentHash` equal to the content's hash: nothing
//!    more (this also ends the hook chain). No `contentHash` yet (first content): set it.
//! 3. Another `sha256:` hash (content replaced): set the new hash, end `md` and `mdplain`, delete
//!    the images, end the link `duplicateOf` (the content differs now), detach the attached records
//!    of earlier versions and end their `unpackState`; reset the records
//!    ([`reset_render_values`], [`reset_unpack_values`]) with the new media type, or delete a
//!    record whose kind the new media type no longer has. The reset always writes, so that a
//!    renderer still working on the old content fails at the record's version.
//! 4. The parts of an archive with new content go through [`plan_delete_parts`] (at most
//!    [`PARTS_PER_CALL`] documents, leaves first, only documents bound to the archive by
//!    `container`; frozen parts are kept). Parts left over (`partsMore`, or frozen parts kept:
//!    `partsKept`) set `unpackState = stale` at the archive's record: it stays off the unpackers'
//!    list until a clerk clears it with `dms:retry` (`what: "unpack"`).
//!
//! All in one order. A frozen document gets no new content, so step 3 meets no frozen document.
//! A renderer or unpacker that holds the lock on a record makes the order fail with the kernel's
//! `lock.held` (the new content is refused); the module adds a hint. One without a lock fails
//! later at the record's version.

use serde_json::{Value, json};

use crate::parts::{PARTS_PER_CALL, plan_delete_parts};
use crate::records::{
    find_records, new_render_record, new_unpack_record, record_media_type, renderable, reset_render_values, reset_unpack_values, unpackable,
};
use crate::view::{all_ends, attribute, container_of, has_text, has_type, is_mail, listed};
use crate::{
    DOCUMENT, END_DUPLICATE, END_IMAGES, END_PARTS, HASH_PREFIX, Host, RENDER_RECORD, RENDITION, TEXT_MD, UNPACK, UNPACK_RECORD, error,
    with_hint,
};

pub fn on_content(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    let view = host.get(id)?;
    let Some(content) = view.get("content").filter(|c| c.is_object()) else {
        return Ok(unchanged("no content"));
    };
    let media = if is_mail(&view) { None } else { record_media_type(&view) };
    let wants_render = renderable(media.as_deref());
    let wants_unpack = unpackable(media.as_deref());
    let renders = find_records(host, RENDER_RECORD, id)?;
    let unpacks = find_records(host, UNPACK_RECORD, id)?;

    // the content's hash: does it replace earlier content?
    let new_hash = content
        .get("sha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && !is_mail(&view))
        .map(|sha| format!("{HASH_PREFIX}{sha}"));
    let old_hash = attribute(&view, DOCUMENT, "contentHash")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let replaced = match (&new_hash, old_hash) {
        (Some(n), Some(o)) => o != n && o.starts_with(HASH_PREFIX),
        _ => false,
    };
    let set_hash = match (&new_hash, old_hash) {
        (Some(_), None) => true,
        (Some(_), Some(_)) => replaced,
        _ => false,
    };

    let mut ops = vec![];
    if set_hash {
        ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "contentHash": new_hash } } }));
    }

    // the rendering record, before `md` is ended: ending `md` runs the hook on `md` within this
    // order, and the hook creates a missing record of a renderable document itself; created here
    // first, the hook finds it
    let has_md = has_text(&view, TEXT_MD) && !replaced;
    let mut created = vec![];
    match (renders.first(), wants_render) {
        (None, true) => {
            ops.extend(new_render_record(id, media.as_deref().unwrap_or(""), has_md));
            created.push("render");
        }
        (Some((r, rv)), true) if replaced => {
            let reset = reset_render_values(media.as_deref().unwrap_or(""));
            // new content starts the work again: the task of a rendering given up goes
            let task = crate::task::record_task_ops(RENDER_RECORD, r, rv, &reset, Some(&view));
            ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: reset } }));
            ops.extend(task);
        }
        (Some((r, _)), false) if replaced => ops.push(json!({ "op": "delete", "id": r })),
        _ => {}
    }
    for (r, _) in renders.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }

    // the parts of a replaced archive, within the budget
    let mut images = vec![];
    let mut parts = crate::parts::Parts::default();
    if replaced {
        ops.extend(crate::mdplain::end_md_texts(id, &view));
        images = all_ends(host, id, &view, END_IMAGES)?;
        for image in &images {
            ops.push(json!({ "op": "delete", "id": image }));
        }
        if !all_ends(host, id, &view, END_PARTS)?.is_empty() {
            parts = plan_delete_parts(host, id, PARTS_PER_CALL)?;
            ops.extend(parts.ops.iter().cloned());
        }
        if !listed(&view, END_DUPLICATE).is_empty() {
            ops.push(json!({ "op": "unlink", "id": id, "end": END_DUPLICATE }));
        }
        // what earlier versions attached to the document
        for t in [RENDITION, UNPACK] {
            if has_type(&view, t) {
                ops.push(json!({ "op": "detach", "id": id, "type": t }));
            }
        }
        if attribute(&view, DOCUMENT, "unpackState").is_some() {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": null } } }));
        }
    }
    let leftovers = parts.more || parts.kept > 0;

    // the unpacking record
    let state = if replaced && leftovers {
        Some("stale")
    } else if waits(host, &view)? {
        Some("waiting")
    } else {
        None
    };
    match (unpacks.first(), wants_unpack || (replaced && leftovers)) {
        (None, true) => {
            ops.extend(new_unpack_record(id, state));
            created.push("unpack");
        }
        (Some((r, rv)), true) if replaced => {
            let reset = reset_unpack_values(state);
            let task = crate::task::record_task_ops(UNPACK_RECORD, r, rv, &reset, Some(&view));
            ops.push(json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: reset } }));
            ops.extend(task);
        }
        (Some((r, _)), false) if replaced => ops.push(json!({ "op": "delete", "id": r })),
        _ => {}
    }
    for (r, _) in unpacks.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }

    if ops.is_empty() {
        return Ok(unchanged(if new_hash.is_none() {
            if is_mail(&view) { "mail" } else { "no hash" }
        } else if old_hash.is_some_and(|h| !h.starts_with(HASH_PREFIX)) {
            "hash of another method"
        } else {
            "same content"
        }));
    }
    host.order(&Value::Array(ops))
        .map_err(|e| with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
    Ok(json!({
        "changed": true, "replaced": replaced, "contentHash": if set_hash { new_hash.map_or(Value::Null, |h| json!(h)) } else { Value::Null },
        "records": created, "imagesDeleted": images.len(), "partsDeleted": parts.deleted, "partsKept": parts.kept, "partsMore": parts.more,
    }))
}

/// Whether a new archive waits for the archive it lies in: that one's record has no attempt yet
/// or is `partial`.
pub(crate) fn waits(host: &dyn Host, view: &Value) -> Result<bool, String> {
    let Some(container) = container_of(view) else {
        return Ok(false);
    };
    let outer = find_records(host, UNPACK_RECORD, &container)?;
    Ok(match outer.first() {
        Some((_, r)) => matches!(
            attribute(r, UNPACK_RECORD, "unpackOutcome").and_then(Value::as_str),
            None | Some("partial")
        ),
        None => false,
    })
}

fn unchanged(reason: &str) -> Value {
    json!({ "changed": false, "reason": reason })
}
