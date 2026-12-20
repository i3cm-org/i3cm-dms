//! Hook `onContent`: runs after new content of a `dms:Document` (also of subtypes), on every way of
//! writing content, as the module's carrier. It never writes an existing record: a renderer or
//! unpacker may hold the lock on it, and a write would make the kernel refuse the new content
//! (`lock.held`). The records catch up later, in the operation that next works on them. In this
//! order, and writing only what changes:
//!
//! 1. **Missing records**, before any early exit: a document whose media type a tool family
//!    handles gets a rendering record (`dms:RenderRecord` in the work room: `documentId`,
//!    `mediaType` normalized, `hasMd` as the document has `md`, `mdTries = 0`) when it has none; an
//!    archive gets an unpacking record (`dms:UnpackRecord`) when it has none, with
//!    `unpackState = waiting` when it lies in an archive (as a part or a loose part) whose own
//!    record is not finished (no attempt yet, or `partial`). Mails (`message/rfc822`) get none. A
//!    new record carries `inputSha256`, the kernel's hash of the content (`_content.sha256`). A new
//!    record cannot be locked yet.
//! 2. **Same or new content?** The kernel runs the hook on every content write, also of the same
//!    bytes, and reports only the current hash. Each record keeps the hash of the content its work
//!    is on (`inputSha256`, written when the record is created, reset, and with each result), and
//!    the hook compares ([`judge`]):
//!    * equal at every record: the same content written again; nothing is started again, unless
//!      the media type of the rendering record differs (the same bytes under another media type);
//!    * a record without `inputSha256` (made before 0.6.0-alpha.3 and not yet filled by
//!      `dms:upgradeStock`): the document's deprecated `contentHash` (`sha256:…`), which earlier
//!      versions wrote with the work, stands in for it: different from the current hash is new
//!      content. Without `contentHash` (or equal) it is left to the next result, which fills it;
//!    * different at a record: new content. A document without any record is unknown and keeps
//!      its `md`: until the kernel passes the earlier hash to the hook, a document without a
//!      record keeps its old `md` when its content is replaced.
//!
//!    Without a hash, at a mail, or with a `contentHash` of another method than `sha256:` (an
//!    object whose module keeps its own key): nothing more to do.
//! 3. **New content** (or another media type): the document gets the mark `contentPending`, the
//!    new media type (normalized; `application/octet-stream` without one), while it has records
//!    made before: their work is on the earlier content (they are stale). The work lists offer a
//!    record of a marked document by the mark's media type, so a renderer or unpacker that crashed
//!    on the earlier content leaves it to the next one once its lock expires. The operation that
//!    next works on a stale record with the current content resets it first, in its first write
//!    ([`catch_up_values`](crate::records::catch_up_values)), deletes the records of a kind the new
//!    media type no longer has, and empties the mark ([`settle`](crate::records::settle)). A
//!    drone still working on the earlier content gets `dms.content_changed` and releases its
//!    lock. Then, on the document: end `md` and `mdplain` (the text hook leaves the records of a
//!    marked document alone), delete the images of the earlier `md` (derived from the earlier
//!    content; a frozen one is kept and counted in `imagesKept`), end the link `duplicateOf` (the
//!    content differs), detach what earlier versions attached (`dms:Rendition`,
//!    `dms:UnpackAttempt`) and end their `unpackState`. Parts are not deleted here: they are
//!    reconciled by the next unpacking (`dms:addParts`, `dms:finishUnpack`: a part whose path and
//!    content are unchanged is kept, the others go), and stay readable until then. An archive
//!    with parts whose new content is no archive and that has no unpacking record gets one with
//!    `unpackState = stale`: a clerk clears the parts with `dms:retry` (`what: "unpack"`); one
//!    that has a record keeps it until the record catches up, which sets it `stale`.
//!
//! All in one order, which writes only the document and new records. A frozen document gets no
//! new content, so step 3 meets no frozen document; one frozen after its new content keeps the
//! mark, and its records say `caughtUp` once they caught up.

use serde_json::{Value, json};

use crate::records::{
    CAUGHT_UP, CONTENT_PENDING, Input, compared_hash, find_records, judge, new_render_record, new_unpack_record, pending_media,
    record_media_type, renderable, unpackable,
};
use crate::view::{all_ends, attribute, container_of, content_sha, has_text, has_type, is_frozen, is_mail, listed};
use crate::{
    DOCUMENT, END_DUPLICATE, END_IMAGES, END_LOOSE_PARTS, END_PARTS, Host, RENDER_RECORD, RENDITION, TEXT_MD, UNPACK, UNPACK_RECORD, error,
};

/// The mark of new content without a media type.
const UNKNOWN_MEDIA: &str = "application/octet-stream";

pub fn on_content(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    let view = host.get(id)?;
    if !view.get("content").is_some_and(Value::is_object) {
        return Ok(unchanged("no content"));
    }
    let media = if is_mail(&view) { None } else { record_media_type(&view) };
    let wants_render = renderable(media.as_deref());
    let wants_unpack = unpackable(media.as_deref());
    let renders = find_records(host, RENDER_RECORD, id)?;
    let unpacks = find_records(host, UNPACK_RECORD, id)?;

    let new_hash = content_sha(&view).filter(|_| !is_mail(&view));
    let other_method = new_hash.is_some() && compared_hash(&view).is_none();
    let render_input = renders.first().map(|(_, rv)| judge(rv, RENDER_RECORD, &view));
    let unpack_input = unpacks.first().map(|(_, uv)| judge(uv, UNPACK_RECORD, &view));
    let replaced = render_input == Some(Input::Other) || unpack_input == Some(Input::Other);
    // the same content under another media type: the rendering starts again
    let media_changed = !replaced
        && compared_hash(&view).is_some()
        && renders.first().is_some_and(|(_, rv)| {
            attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str) != Some(media.as_deref().unwrap_or(""))
        });

    let mut ops = vec![];
    // the mark first: the text hook, which ending `md` runs within this order, finds it and leaves
    // the records alone
    // a mark that stands follows the current media type, also when the content is the same as the
    // records' again (earlier content back before they caught up): what was derived from them is
    // ended, so they are stale all the same; without records the mark has nothing to wait for
    let had = !renders.is_empty() || !unpacks.is_empty();
    let marked = pending_media(&view).is_some();
    let pending = had && (replaced || media_changed || marked);
    if pending {
        let mark = media.as_deref().unwrap_or(UNKNOWN_MEDIA);
        if pending_media(&view) != Some(mark) {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { CONTENT_PENDING: mark } } }));
        }
    } else if marked {
        ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { CONTENT_PENDING: null } } }));
    }

    // a missing rendering record, before `md` is ended: ending `md` runs the hook on `md` within
    // this order, and the hook creates a missing record of a renderable document itself; created
    // here first, the hook finds it
    let has_md = has_text(&view, TEXT_MD) && !replaced && !media_changed;
    let mut created = vec![];
    // a record made now is on the current content: while the mark stands it says so (`caughtUp`),
    // so that it does not keep the mark for the records of earlier content
    let caught = |mut new: Vec<Value>, type_: &str| {
        if pending {
            new[0]["types"][type_][CAUGHT_UP] = json!(true);
        }
        new
    };
    if renders.is_empty() && wants_render {
        ops.extend(caught(
            new_render_record(id, media.as_deref().unwrap_or(""), has_md, new_hash),
            RENDER_RECORD,
        ));
        created.push("render");
    }

    if replaced || media_changed {
        ops.extend(crate::mdplain::end_md_texts(id, &view));
    }
    // the images of the earlier `md` are derived from the earlier content: they go with it
    // a frozen image cannot be deleted: kept and counted, as in `render`, so that it never stops
    // the content write
    let mut images = vec![];
    let mut images_kept = 0;
    if replaced {
        for image in all_ends(host, id, &view, END_IMAGES)? {
            match host.get(&image) {
                Ok(iv) if is_frozen(&iv) => images_kept += 1,
                Err(e) if crate::is_not_found(&e) => {}
                Ok(_) => images.push(image),
                Err(e) => return Err(e),
            }
        }
        for image in &images {
            ops.push(json!({ "op": "delete", "id": image }));
        }
    }
    let has_parts = !listed(&view, END_PARTS).is_empty() || !listed(&view, END_LOOSE_PARTS).is_empty();
    if replaced {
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

    // a missing unpacking record
    if unpacks.is_empty() {
        if wants_unpack {
            let mut new = new_unpack_record(id, waits(host, &view)?.then_some("waiting"), new_hash);
            // parts without a record (it was deleted with the content): of an earlier run, which
            // the next unpacking reconciles
            if has_parts {
                new[0]["types"][UNPACK_RECORD]["unpackRun"] = json!(1);
            }
            ops.extend(caught(new, UNPACK_RECORD));
            created.push("unpack");
        } else if has_parts && replaced {
            // parts without a record, and content that is no archive: the parts are of earlier
            // content and wait for a clerk
            let mut new = new_unpack_record(id, Some("stale"), new_hash);
            new[0]["types"][UNPACK_RECORD]["unpackRun"] = json!(1);
            ops.extend(caught(new, UNPACK_RECORD));
            created.push("unpack");
        }
    }

    if ops.is_empty() {
        return Ok(unchanged(if new_hash.is_none() {
            if is_mail(&view) { "mail" } else { "no hash" }
        } else if other_method {
            "hash of another method"
        } else {
            "in step"
        }));
    }
    host.order(&Value::Array(ops))?;
    let mut out = json!({ "changed": true, "replaced": replaced, "records": created });
    if pending {
        out["pending"] = json!(media.as_deref().unwrap_or(UNKNOWN_MEDIA));
    }
    if !images.is_empty() {
        out["imagesDeleted"] = json!(images.len());
    }
    if images_kept > 0 {
        out["imagesKept"] = json!(images_kept);
    }
    if media_changed {
        out["mediaTypeChanged"] = json!(true);
    }
    if replaced && has_parts {
        out["parts"] = json!(if wants_unpack { "reconciledByUnpacking" } else { "stale" });
    }
    Ok(out)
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

/// Whether the write a `before` hook guards gives `contentPending` (also as `null`): only then
/// does `guardDocument` need the module's carriers.
pub fn gives_content_pending(params: &Value) -> bool {
    params["op"]["types"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .any(|v| v.get(CONTENT_PENDING).is_some())
}

/// `guardDocument`, a `before` hook on `create` and `update` of a `dms:Document`, in the writer's
/// identity: the mark `contentPending` is set and emptied by the module's carriers only (`carriers`
/// pass). Anyone else who gives it, also as `null`, is refused (`dms.document_managed`): a forged
/// mark would put the document's records back in the work lists, an emptied one would leave them
/// on earlier content. As in `guardChannel`, a caller who may neither read nor write documents
/// there and could not have created the document either is left to the kernel's own refusal.
pub fn guard_document(caller: &dyn Host, system: &dyn Host, carriers: &[String], params: &Value) -> Result<Value, String> {
    if !gives_content_pending(params) {
        return Ok(json!({}));
    }
    let me = caller.me()?;
    if carriers.contains(&me) {
        return Ok(json!({}));
    }
    let op = &params["op"];
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .or_else(|| op.get("id").and_then(Value::as_str))
        .unwrap_or("");
    let on = params.get("on").and_then(Value::as_str).unwrap_or("");
    let blind =
        !caller.may(id, &format!("read@{DOCUMENT}")).unwrap_or(false) && !caller.may(id, &format!("write@{DOCUMENT}")).unwrap_or(false);
    let for_the_kernel = on == "update"
        && blind
        && system.get(id).is_ok_and(|v| {
            !v.get("rooms")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|r| caller.may(r, &format!("create@{DOCUMENT}")).unwrap_or(false))
        });
    if for_the_kernel {
        return Ok(json!({}));
    }
    Err(error(
        "dms.document_managed",
        "this part of a document is set by the module only",
        json!({ "what": CONTENT_PENDING, "hint": "contentPending marks new content until the records caught up; the module sets and empties it" }),
    ))
}
