//! Hook `onContent`: runs after new content of a `dms:Document` (also of subtypes), on every way of
//! writing content, as the module's carrier. It never writes an existing record: a renderer or
//! unpacker may hold the lock on it, and a write would make the kernel refuse the new content
//! (`lock.held`). The records catch up later, in the operation that next works on them. In this
//! order, and writing only what changes:
//!
//! 1. **Missing records**, before any early exit: a document whose media type a tool family
//!    handles gets a rendering record (`dms:RenderRecord` in the work room: `documentId`,
//!    `mediaType` normalized, `hasMd` as the document has `md`, `mdTries = 0`) when it has none.
//!    Mails (`message/rfc822`) get none. A new record carries `inputSha256`, the kernel's hash of
//!    the content (`_content.sha256`). A new record cannot be locked yet.
//!
//!    **Unpacking** (since 0.7.0): an archive that is not frozen gets `dms:UnpackPending` for the
//!    current hash ([`pending_for`](crate::archives::pending_for)): attached, or moved to the new
//!    hash when it carries one, nothing when its `dms:UnpackLog` is of this content (the same bytes
//!    written again). An archive inside another gets its own at once, also while the outer one is
//!    being unpacked, unless its content is that of an archive above it: an archive that contains
//!    itself (its content is that of an archive above it, or the chain of archives above meets an
//!    archive twice) is not unpacked again; it gets a log of its content with no parts and the
//!    note `archive.recursive` instead ([`skip_log`](crate::archives::skip_log)). An
//!    archive with 32 archives or more above it, whose unpacking would be refused with
//!    `dms.nesting_limit`, gets such a log with the note `archive.nesting_limit` instead
//!    ([`skip_log`](crate::archives::skip_log)). Such a log that no longer holds when the same
//!    content is written again is detached and the work attached as for a fresh archive. A
//!    document whose new content is no archive loses its `dms:UnpackPending` (not while the kernel's failure of it stands, which requires it). An archive of a version
//!    before 0.7.0 that has its unpacking record and neither type is left to `dms:upgradeStock`,
//!    unless its content was replaced. The work type is the archive's own type, not a record a
//!    drone locks: whoever writes content writes past no lock of an unpacker.
//!
//!    **E-invoices** (since 0.7.0-alpha.15): a document that is not frozen, with content of the
//!    media type `application/xml`, `text/xml` or `application/pdf`, in a channel whose switch
//!    `einvoiceDetection` is on, gets `dms:EInvoicePending` for the current hash, moved there when
//!    it carries one, nothing when its `dms:EInvoiceLog` is of this content; with the switch off or
//!    another media type, new content loses the work of earlier content (see [`crate::einvoice`]).
//! 2. **Same or new content?** The kernel runs the hook on every content write, also of the same
//!    bytes, and reports only the current hash. Each record keeps the hash of the content its work
//!    is on (`inputSha256`, written when the record is created, reset, and with each result), and
//!    the hook compares ([`judge`]):
//!    For an archive, the hash its unpacking is on comes from `dms:UnpackPending`, else from its
//!    `dms:UnpackLog`, else from an unpacking record of an earlier version.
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
//!    content; a frozen one is kept and counted in `imagesKept`, one a live reference points at
//!    is kept and named in `referenced`, see [`crate::blocked`]), end the link `duplicateOf` (the
//!    content differs), detach what earlier versions attached (`dms:Rendition`,
//!    `dms:UnpackAttempt`) and end their `unpackState`. Parts are not deleted here: they are
//!    reconciled by the next unpacking (`dms:addParts`, `dms:finishUnpack`: a part whose path and
//!    content are unchanged is kept, the others go), and stay readable until then. The parts of
//!    a document whose new content is no archive stay until a clerk clears them with `dms:retry`
//!    (`what: "unpack"`).
//!
//! All in one order, which writes only the document and new records. A frozen document gets no
//! new content, so step 3 meets no frozen document; one frozen after its new content keeps the
//! mark, and its records say `caughtUp` once they caught up.

use serde_json::{Value, json};

use crate::archives::{detach_pending, has_failure, is_pending, log_sha, pending_for, pending_sha, rearm, skip_log, skip_note};
use crate::records::{
    CAUGHT_UP, CONTENT_PENDING, Input, compared_hash, find_records, judge, new_render_record, pending_media, record_media_type, renderable,
    unpackable,
};
use crate::view::{all_ends, attribute, content_sha, has_text, has_type, is_frozen, is_mail, listed};
use crate::{
    DOCUMENT, END_DUPLICATE, END_IMAGES, END_LOOSE_PARTS, END_PARTS, Host, RENDER_RECORD, RENDITION, TEXT_MD, UNPACK, UNPACK_RECORD, error,
};

/// The mark of new content without a media type.
const UNKNOWN_MEDIA: &str = "application/octet-stream";

/// The content hook without the current time: as [`on_content_at`], a log it writes instead of the
/// work (for an archive that contains itself or lies 32 archives deep) bears the document's
/// creation time.
pub fn on_content(host: &dyn Host, params: &Value) -> Result<Value, String> {
    on_content_at(host, params, None)
}

/// The content hook at the time `now` (RFC 3339), which a log it writes bears.
pub fn on_content_at(host: &dyn Host, params: &Value, now: Option<&str>) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    let view = host.get(id)?;
    work(host, id, &view, now, None)
}

/// The content work of document `id` (`view`, as read). With `clone` (the operations the clone
/// hook writes first, in the same order) the document is a clone: it has no records (none are
/// looked up), and a clone that gets a rendering record is rendered anew, so its taken-over `md`
/// is ended in the same order (its images, parts of the source, are not cloned).
pub(crate) fn work(host: &dyn Host, id: &str, view: &Value, now: Option<&str>, clone: Option<Vec<Value>>) -> Result<Value, String> {
    if !view.get("content").is_some_and(Value::is_object) {
        return match clone {
            Some(ops) if !ops.is_empty() => {
                host.order(&Value::Array(ops))?;
                Ok(json!({ "changed": true, "replaced": false, "records": [] }))
            }
            _ => Ok(unchanged("no content")),
        };
    }
    let is_clone = clone.is_some();
    let media = if is_mail(view) { None } else { record_media_type(view) };
    let wants_render = renderable(media.as_deref());
    let wants_unpack = unpackable(media.as_deref());
    let (renders, unpacks) = if is_clone {
        (vec![], vec![])
    } else {
        (find_records(host, RENDER_RECORD, id)?, find_records(host, UNPACK_RECORD, id)?)
    };

    let new_hash = content_sha(view).filter(|_| !is_mail(view));
    let other_method = new_hash.is_some() && compared_hash(view).is_none();
    let render_input = renders.first().map(|(_, rv)| judge(rv, RENDER_RECORD, view));
    // the content the unpacking is on: the work type, the log, else a record of an earlier version
    let unpack_input = match pending_sha(view).or_else(|| log_sha(view)) {
        Some(on) => new_hash.map(|h| if on.eq_ignore_ascii_case(h) { Input::Same } else { Input::Other }),
        None => unpacks.first().map(|(_, uv)| judge(uv, UNPACK_RECORD, view)),
    };
    let replaced = render_input == Some(Input::Other) || unpack_input == Some(Input::Other);
    // the same content under another media type: the rendering starts again
    let media_changed = !replaced
        && compared_hash(view).is_some()
        && renders.first().is_some_and(|(_, rv)| {
            attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str) != Some(media.as_deref().unwrap_or(""))
        });

    let mut ops = clone.unwrap_or_default();
    // the mark first: the text hook, which ending `md` runs within this order, finds it and leaves
    // the records alone
    // a mark that stands follows the current media type, also when the content is the same as the
    // records' again (earlier content back before they caught up): what was derived from them is
    // ended, so they are stale all the same; without records the mark has nothing to wait for
    let had = !renders.is_empty() || !unpacks.is_empty();
    let marked = pending_media(view).is_some();
    let pending = had && (replaced || media_changed || marked);
    if pending {
        let mark = media.as_deref().unwrap_or(UNKNOWN_MEDIA);
        if pending_media(view) != Some(mark) {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { CONTENT_PENDING: mark } } }));
        }
    } else if marked {
        ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { CONTENT_PENDING: null } } }));
    }

    // a missing rendering record, before `md` is ended: ending `md` runs the hook on `md` within
    // this order, and the hook creates a missing record of a renderable document itself; created
    // here first, the hook finds it
    // a clone is rendered anew: its `md` links images of the source, which are not cloned
    let has_md = has_text(view, TEXT_MD) && !replaced && !media_changed && !is_clone;
    let mut created = vec![];
    // an archive that contains itself, or lies too deep, got a log instead of the work
    let mut skipped: Option<&str> = None;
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

    if replaced || media_changed || (is_clone && created.contains(&"render")) {
        ops.extend(crate::mdplain::end_md_texts(id, view));
    }
    // the images of the earlier `md` are derived from the earlier content: they go with it
    // a frozen image cannot be deleted: kept and counted, as in `render`, so that it never stops
    // the content write
    let mut images = vec![];
    let mut images_kept = 0;
    let mut referenced = crate::blocked::Blocked::default();
    if replaced {
        for image in all_ends(host, id, view, END_IMAGES)? {
            match host.get(&image) {
                Ok(iv) if is_frozen(&iv) => images_kept += 1,
                Err(e) if crate::is_not_found(&e) => {}
                Ok(iv) => images.push((image, iv)),
                Err(e) => return Err(e),
            }
        }
        // an image a live reference points at stays (named in `referenced`), as a frozen one:
        // it never stops the content write
        let ids: Vec<String> = images.iter().map(|(i, _)| i.clone()).collect();
        referenced = crate::blocked::among(host, &ids)?;
        // an image with an open task stays as well, named with them (since 0.7.0-alpha.21)
        referenced.extend(crate::blocked::Blocked {
            items: images
                .iter()
                .filter(|(_, iv)| crate::task::open_task(iv))
                .map(|(i, _)| i.clone())
                .collect(),
            ..Default::default()
        });
        images.retain(|(i, _)| !referenced.contains(i));
        // a task part someone attached to an image is detached first, in the same order
        for (image, iv) in &images {
            ops.extend(crate::task::delete_ops(image, iv));
        }
    }
    let has_parts = !listed(view, END_PARTS).is_empty() || !listed(view, END_LOOSE_PARTS).is_empty();
    if replaced {
        if !listed(view, END_DUPLICATE).is_empty() {
            ops.push(json!({ "op": "unlink", "id": id, "end": END_DUPLICATE }));
        }
        // what earlier versions attached to the document
        for t in [RENDITION, UNPACK] {
            if has_type(view, t) {
                ops.push(json!({ "op": "detach", "id": id, "type": t }));
            }
        }
        if attribute(view, DOCUMENT, "unpackState").is_some() {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": null } } }));
        }
    }

    // the unpacking of an archive that is not frozen: the work type for the current content; an
    // archive of an earlier version with its record is left to `upgradeStock` unless replaced
    if !is_frozen(view) && !is_mail(view) {
        if let (true, Some(sha)) = (wants_unpack, new_hash) {
            let stock = !is_pending(view) && log_sha(view).is_none() && !unpacks.is_empty();
            if let Some(note) = crate::unpack::above(host, id, view, sha)?.note() {
                // an archive that contains itself, or one too deep in other archives: a log of its
                // content instead of the work, and the work of earlier content ended (the log
                // first, so the detach hook finds it)
                if let Some(op) = skip_log(id, view, sha, now, note) {
                    ops.push(op);
                    skipped = Some(note);
                }
                if is_pending(view) && !has_failure(view) {
                    ops.push(detach_pending(id));
                }
            } else if skip_note(view, sha).is_some() && !is_pending(view) {
                // a log written instead of the work that no longer holds (what lies above
                // changed): the work as for a fresh archive, the stale log detached
                ops.extend(rearm(id, sha));
                created.push("unpack");
            } else if (!stock || replaced)
                && let Some(op) = pending_for(id, view, sha)
            {
                ops.push(op);
                created.push("unpack");
            }
        } else if !wants_unpack && is_pending(view) && !has_failure(view) {
            ops.push(detach_pending(id));
        }
    }

    // the reading of e-invoices in a channel whose switch is on: the work for the current content
    let (einvoice_ops, einvoice) = crate::einvoice::hook_ops(host, id, view, media.as_deref(), new_hash)?;
    ops.extend(einvoice_ops);
    if einvoice {
        created.push("einvoice");
    }

    if ops.is_empty() {
        return Ok(unchanged(if new_hash.is_none() {
            if is_mail(view) { "mail" } else { "no hash" }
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
    referenced.answer(&mut out, crate::blocked::Reader::None);
    if media_changed {
        out["mediaTypeChanged"] = json!(true);
    }
    match skipped {
        Some(crate::unpack::NOTE_RECURSIVE) => out["recursive"] = json!(true),
        Some(_) => out["nestingLimit"] = json!(true),
        None => {}
    }
    if replaced && has_parts {
        out["parts"] = json!(if wants_unpack { "reconciledByUnpacking" } else { "stale" });
    }
    Ok(out)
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

/// `guardDocument` on `delete` (phase `before`, in the deleter's identity): the module's own rule
/// for deleting a document, whatever the kernel's rule for deleting a whole object is.
///
/// Deleted by name, a standalone document is deleted with `delete@dms:Document`; a right on a
/// type attached to it later (a facet, a work or failure type, such as those the preparation
/// responsible resolves) does not delete it. Passes:
///
/// 1. a caller with `delete@dms:Document` on the object (clerks, the carrier `system`);
/// 2. the module's carriers (`carriers`, looked up only when 1 does not hold);
/// 3. for an object of another module's subtype of `dms:Document` (it carries no explicit
///    `dms:Document`; read with `read`, as the carrier `facets`, which reads every type): a caller
///    with `delete` on one of its explicit types outside `dms`, the base and the task part
///    (`tasks:Task` and its marks name no owner; since 0.7.0-alpha.32 a `base:` type, a folder
///    attached to the object, does not count). Which of them may delete the object is the
///    kernel's rule, which it checks after this hook for a delete by name (the right on `*` or
///    on a type the object has carried since its creation; facets and failure types never
///    count): `dms` only keeps its own facets and the base types from counting;
/// 4. an object `read` does not find (gone): the kernel answers.
///
/// Deleted with its whole (`deletedWith`, since 0.7.0-alpha.32): the kernel checks the rights on
/// the whole only, and runs the hook also for a part the caller cannot read. The module's carriers
/// pass; anyone else needs the kernel's right to delete the part as a whole object (`may(id,
/// "delete")`: `*` or a type it has carried since its creation, no block; `false` for an object
/// the caller cannot see, also a hidden one). A hook without the part's `id` refuses.
///
/// Anyone else is refused with `rights.denied` (status 404 in the module's error, as the module
/// answers a missing right). An error of a rights question is returned.
pub fn guard_delete(
    caller: &dyn Host,
    read: &dyn Fn(&str) -> Result<Value, String>,
    carriers: &dyn Fn() -> Result<Vec<String>, String>,
    params: &Value,
) -> Result<Value, String> {
    let with_whole = crate::channel::deleted_with_a_whole(params);
    let named = params.get("id").and_then(Value::as_str).filter(|i| !i.is_empty());
    let id = named
        .or_else(|| params["op"].get("id").and_then(Value::as_str).filter(|_| !with_whole))
        .unwrap_or("");
    let denied = || {
        error(
            "rights.denied",
            "deleting a document needs the right to delete dms:Document",
            json!({ "id": id, "hint": "use an account with the profile dms:clerk; a right on a type attached to the document does not delete it" }),
        )
    };
    if with_whole {
        let me = caller.me()?;
        if carriers()?.contains(&me) {
            return Ok(json!({}));
        }
        if id.is_empty() || !caller.may(id, "delete")? {
            return Err(denied());
        }
        return Ok(json!({}));
    }
    if caller.may(id, &format!("delete@{DOCUMENT}"))? {
        return Ok(json!({}));
    }
    let me = caller.me()?;
    if carriers()?.contains(&me) {
        return Ok(json!({}));
    }
    let view = match read(id) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(json!({})),
        Err(e) => return Err(e),
    };
    let explicit: Vec<&str> = view
        .get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| t.get("implied").and_then(Value::as_bool) != Some(true))
        .filter_map(|t| t.get("type").and_then(Value::as_str))
        .collect();
    // the task part and its marks name no owner (the carriers detach the task before their
    // deletes, in the same order); nor does a base type (a folder) attached to the object
    let own: Vec<&str> = explicit
        .iter()
        .copied()
        .filter(|t| !t.starts_with("dms:") && !t.starts_with("base:") && !crate::task::is_task_type(t))
        .collect();
    if !explicit.contains(&DOCUMENT) {
        for t in &own {
            if caller.may(id, &format!("delete@{t}"))? {
                return Ok(json!({}));
            }
        }
    }
    Err(denied())
}
