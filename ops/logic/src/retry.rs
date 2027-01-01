//! Operations `retry {id, what: "render" | "unpack" | "einvoice"}`, `dismiss {id, what, note?}` and
//! `sweepRecords {after?}`, for clerks.
//!
//! `retry` starts the work on a document again: it resets the document's record so that the
//! document is back in its work list, and clears what the earlier attempt stored. The caller reads
//! the document and is a clerk in at least one of its rooms ([`is_clerk_in`](crate::is_clerk_in)),
//! or the role responsible for the preparation (`dms:preparationResponsible`, recognised by its
//! `history` right on the document's record of that kind, see [`is_responsible_for`]); the rooms
//! are read as the carrier, the question is asked per room as the caller. The same for frozen and
//! other documents; renderers, unpackers and importers have no such right. A document that is gone
//! leaves only its records to delete; that needs the right of `sweepRecords` or the responsible
//! role, and is answered with success and `done: "document_gone"` like the other operations.
//!
//! A renderer or unpacker holding the lock on a record makes `retry` fail with `lock.held` and
//! the module's hint.
//!
//! `dismiss` accepts a rendering given up without trying again: the record is closed as `skipped`,
//! its task comes off, and the document stays as it is. Same callers as `retry`. An unpacking
//! given up is the kernel's failure (`dms:UnpackPendingFailure`), resolved in its failure list;
//! `dismiss` with `what: "unpack"` is refused with `dms.not_given_up` and the route's hint.
//!
//! `sweepRecords` deletes records whose document is gone and loose images and parts whose whole
//! is gone (left by ways that run no hooks); the caller is a clerk in the module room.

use serde_json::{Value, json};

use crate::archives::{attach_pending, detach_pending, has_failure, is_pending, log_sha, pending_sha, update_pending};
use crate::blocked::{Reader, guard};
use crate::loose::{LOOSE_OF, check_binding, is_carriers, is_loose_of, loose_of};
use crate::parts::{PARTS_PER_CALL, plan_delete_parts};
use crate::records::{
    DONE_NO_CONTENT, done, find_records, heal_gone, new_render_record, record_media_type, renderable, reset_render_record, unpackable,
};
use crate::unpack::failure_open;
use crate::view::{all_ends, attribute, content_sha, has_type, is_frozen, is_mail, listed, media_type, rooms_of};
use crate::{
    DOCUMENT, EINVOICE_FAILURE, EINVOICE_LOG, EINVOICE_PENDING, END_CONTAINER_OF, END_IMAGES, END_LOOSE_IMAGES, END_LOOSE_PARTS, END_OF,
    END_PARTS, Host, IMAGE, RENDER_RECORD, RENDITION, UNPACK, UNPACK_FAILURE, UNPACK_LOG, UNPACK_PENDING, UNPACK_RECORD, bad_param, error,
    error_id, is_clerk_in, is_not_found, module_room, opt_str, required, with_hint,
};

/// What `retry` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Render,
    Unpack,
    /// The reading of an e-invoice (since 0.7.0-alpha.15).
    EInvoice,
}

/// A checked request of `retry`.
#[derive(Debug, PartialEq, Eq)]
pub enum Retry {
    /// The caller cannot read the document but reads a record of it in its role: answer
    /// `done: "document_gone"`, deleting the records when `heal` (the carrier does not see the
    /// document either).
    Gone { id: String, what: What, heal: bool },
    /// Go on; `rooms` as the carrier read them.
    Proceed { id: String, what: What, rooms: Vec<String> },
}

pub fn check_retry(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Retry, String> {
    let id = required(params, "id", "give the id of the document")?;
    let what = match required(params, "what", "give what to start again: render, unpack or einvoice")? {
        "render" => What::Render,
        "unpack" => What::Unpack,
        "einvoice" => What::EInvoice,
        _ => return Err(bad_param("what", "unknown kind of work", "use render, unpack or einvoice")),
    };
    // the document as the caller reads it first: an id it cannot read is answered alike, whether
    // unknown, deleted or not readable for it
    match caller.get(id) {
        Ok(_) => {}
        Err(e) if is_not_found(&e) => return unseen(caller, system, id, what),
        Err(e) => return Err(e),
    }
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(crate::not_found(id)),
        Err(e) => return Err(e),
    };
    let rooms = rooms_of(&view);
    for r in &rooms {
        if is_clerk_in(caller, r)? {
            return Ok(Retry::Proceed {
                id: id.into(),
                what,
                rooms,
            });
        }
    }
    // the role is recognised on the record (for unpacking: on the archive's types): without one,
    // say so rather than "denied" (the caller reads the document)
    let unpack_state = what == What::Unpack
        && (has_type(&view, UNPACK_PENDING) || has_type(&view, UNPACK_LOG) || has_type(&view, UNPACK_FAILURE) || log_sha(&view).is_some());
    let einvoice_state =
        what == What::EInvoice && (has_type(&view, EINVOICE_PENDING) || has_type(&view, EINVOICE_LOG) || has_type(&view, EINVOICE_FAILURE));
    let no_records = match record_type(what) {
        Some(t) => crate::records::find_record_ids(system, t, id)?.is_empty(),
        None => true,
    };
    if !unpack_state && !einvoice_state && no_records {
        return Err(no_record(id, what));
    }
    if is_responsible_for(caller, system, id, what)? {
        return Ok(Retry::Proceed {
            id: id.into(),
            what,
            rooms,
        });
    }
    Err(denied(id))
}

/// An id the caller cannot read (unknown, deleted, or not readable for it), answered from what the
/// caller sees only: with a record of either kind that names the id and that the caller reads, and
/// the caller a clerk in the module room or responsible for such a record (`history` on it),
/// [`Retry::Gone`]; its records are deleted only when the carrier does not see the document
/// either. Otherwise [`crate::not_found`], the same as for an unknown id.
fn unseen(caller: &dyn Host, system: &dyn Host, id: &str, what: What) -> Result<Retry, String> {
    let mut records = vec![];
    for t in [RENDER_RECORD, UNPACK_RECORD] {
        let found = match crate::records::find_record_ids(caller, t, id) {
            Ok(f) => f,
            Err(e) if is_not_found(&e) => vec![],
            Err(e) => return Err(e),
        };
        records.extend(found.into_iter().map(|r| (r, t)));
    }
    let entitled = !records.is_empty()
        && (is_clerk_in(caller, &module_room(caller)?)?
            || records.iter().any(|(r, t)| caller.may(r, &format!("history@{t}")).unwrap_or(false)));
    if !entitled {
        return Err(crate::not_found(id));
    }
    let heal = match system.get(id) {
        Ok(_) => false,
        Err(e) if is_not_found(&e) => true,
        Err(e) => return Err(e),
    };
    Ok(Retry::Gone { id: id.into(), what, heal })
}

/// Whether the caller holds the role responsible for the preparation of document `id`: it may
/// read the earlier versions of the document's record of that kind (`history@dms:RenderRecord`
/// or `history@dms:UnpackRecord`, which only `dms:preparationResponsible` and administrators
/// hold; renderers and unpackers read and write records but have no `history`); for unpacking
/// also of the archive's `dms:UnpackPending` or `dms:UnpackLog` (`history` on the document for
/// these types). A document without any of them gives false: then only a clerk starts it again.
pub fn is_responsible_for(caller: &dyn Host, system: &dyn Host, id: &str, what: What) -> Result<bool, String> {
    let on_document: &[&str] = match what {
        // since 0.7.0 on the archive itself: `history` on its work type or its log
        What::Unpack => &[UNPACK_PENDING, UNPACK_LOG],
        What::EInvoice => &[EINVOICE_PENDING, EINVOICE_LOG],
        What::Render => &[],
    };
    for t in on_document {
        if caller.may(id, &format!("history@{t}")).unwrap_or(false) {
            return Ok(true);
        }
    }
    let Some(type_) = record_type(what) else {
        return Ok(false);
    };
    for r in crate::records::find_record_ids(system, type_, id)? {
        if caller.may(&r, &format!("history@{type_}")).unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The start of `retry`: the checks, then for a gone document the deletion of its records as
/// `system` and the answer `done` beside the request; without an answer, go on and reset.
pub fn start_retry(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<(Retry, Option<Value>), String> {
    let retry = check_retry(caller, system, params)?;
    let answer = match &retry {
        Retry::Gone { id, heal: true, .. } => Some(heal_gone(system, id)?),
        Retry::Gone { id, heal: false, .. } => Some(done(id, crate::records::DONE_DOCUMENT_GONE)),
        Retry::Proceed { .. } => None,
    };
    Ok((retry, answer))
}

/// The cursor of a checked request of `sweepRecords`.
pub fn check_sweep(caller: &dyn Host, params: &Value) -> Result<Option<String>, String> {
    let after = opt_str(params, "after")?.map(String::from);
    let room = module_room(caller)?;
    if !is_clerk_in(caller, &room)? {
        return Err(error(
            "rights.denied",
            "sweeping records needs the profile dms:clerk in the module room",
            json!({ "hint": "use an account with the profile dms:clerk" }),
        ));
    }
    Ok(after)
}

/// The record type of a kind of work; none for the reading of e-invoices, which has no records.
fn record_type(what: What) -> Option<&'static str> {
    match what {
        What::Render => Some(RENDER_RECORD),
        What::Unpack => Some(UNPACK_RECORD),
        What::EInvoice => None,
    }
}

/// The document has no record of that kind of work (`dms.no_record`, 404): nothing was started or
/// given up there; a clerk in a room of the document starts it with `retry`.
fn no_record(id: &str, what: What) -> String {
    let (what, label) = match what {
        What::Render => ("render", "rendering"),
        What::Unpack => ("unpack", "unpacking"),
        What::EInvoice => ("einvoice", "e-invoice"),
    };
    error(
        "dms.no_record",
        &format!("the document has no {label} record"),
        json!({ "id": id, "what": what,
                "hint": "only documents with a record of that kind are started again or dismissed; a clerk in a room of the document starts new work with retry" }),
    )
}

fn denied(id: &str) -> String {
    error(
        "rights.denied",
        "starting the work again needs the profile dms:clerk in a room of the document, or dms:preparationResponsible",
        json!({ "id": id, "hint": "use an account with the profile dms:clerk or dms:preparationResponsible" }),
    )
}

/// `retry {id, what: "render" | "unpack" | "einvoice"} -> {id, kept, more?: true} | {id, sha256} | {id, done}`: the
/// checks of [`check_retry`], then as the carrier `system`, in one order:
///
/// * `render`: the rendering record is reset
///   ([`reset_render_values`](crate::records::reset_render_values), first, so that the text hook
///   finds it reset), `md` and `mdplain` are ended, the images are deleted, at a frozen document
///   also its loose images; frozen images are kept and counted in `kept` (checked before, never
///   tried). An image to delete that carries an open task ([`crate::task::open_task`]) refuses
///   the call with `dms.open_tasks` (409, since 0.7.0-alpha.21), before anything is written. A missing record is created when a tool
///   family handles the media type, else `dms.not_renderable`. A document without content loses
///   its record and is answered `done: "no_content"`; its texts stay.
/// * `unpack`: an archive whose unpacking failed for good (the kernel's `dms:UnpackPendingFailure`)
///   is `dms.failure_open`: the failure is resolved in the kernel's failure list
///   (`POST /v1/failures/{id}/dms:UnpackPending/retry`); a frozen archive is `dms.archive_frozen`.
///   The parts are deleted within the budget of [`PARTS_PER_CALL`], leaves first, frozen parts
///   kept (a new unpacking keeps one with the same path and bytes and meets one with other bytes
///   as a duplicate). A part of the batch that carries an open task, or whose image does, refuses
///   the call with `dms.open_tasks` (409, since 0.7.0-alpha.21): nothing of this call is deleted
///   (parts that earlier calls of the same `retry` deleted stay deleted). While deletable parts remain, the answer is `more: true`: call again. With
///   the last of them, in one order: `dms:UnpackPending` for the current content attached (back in
///   the filter `unpack`), `dms:UnpackLog` detached, `md` and `mdplain` ended, and the unpacking
///   records and attached state of versions before 0.7.0 deleted. A document that is not an
///   archive with content and has no unpacking state and no parts is `dms.not_an_archive`; one that is
///   no archive any more (its content was replaced) loses its `dms:UnpackPending` and records once
///   its leftover parts are cleared, and keeps its texts and its log.
/// * `einvoice` (since 0.7.0-alpha.15): see [`retry_einvoice`]; answered `{id, sha256}`.
pub fn retry(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let (checked, answer) = start_retry(caller, system, params)?;
    if let Some(a) = answer {
        return Ok(a);
    }
    let Retry::Proceed { id, what, .. } = checked else {
        unreachable!("a gone document is answered")
    };
    let view = system.get(&id)?;
    match what {
        What::Render => retry_render(caller, system, &id, &view),
        What::Unpack => retry_unpack(caller, system, &id, &view),
        What::EInvoice => retry_einvoice(system, &id, &view),
    }
}

fn retry_render(caller: &dyn Host, system: &dyn Host, id: &str, view: &Value) -> Result<Value, String> {
    let media = if is_mail(view) { None } else { record_media_type(view) };
    let records = find_records(system, RENDER_RECORD, id)?;
    // without content there is nothing to render: the record goes, the texts stay
    if !view.get("content").is_some_and(Value::is_object) {
        let ops: Vec<Value> = records.iter().flat_map(|(r, rv)| crate::task::delete_ops(r, rv)).collect();
        let (ops, referenced) = guard(system, ops)?;
        if !ops.is_empty() {
            system.order(&Value::Array(ops)).map_err(locked)?;
        }
        let mut out = done(id, DONE_NO_CONTENT);
        referenced.answer(&mut out, Reader::Caller(caller));
        return Ok(out);
    }
    let mut ops = vec![];
    match records.first() {
        Some((r, rv)) => {
            let m = media
                .clone()
                .or_else(|| attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str).map(String::from))
                .unwrap_or_default();
            ops.push(reset_render_record(r, &m, crate::view::content_sha(view)));
        }
        None if renderable(media.as_deref()) => {
            ops.extend(new_render_record(
                id,
                media.as_deref().unwrap_or(""),
                false,
                crate::view::content_sha(view),
            ));
        }
        None => {
            return Err(error(
                "dms.not_renderable",
                "no tool family handles the document's media type",
                json!({ "id": id, "mediaType": media, "hint": "only documents with a media type of the renderers' work lists are rendered" }),
            ));
        }
    }
    for (r, rv) in records.iter().skip(1) {
        ops.extend(crate::task::delete_ops(r, rv));
    }
    ops.extend(crate::mdplain::end_md_texts(id, view));
    let mut kept = 0;
    let parts = all_ends(system, id, view, END_IMAGES)?;
    let loose = all_ends(system, id, view, END_LOOSE_IMAGES)?;
    let me = if loose.is_empty() { String::new() } else { system.me()? };
    let n = parts.len();
    let mut open = vec![];
    for (k, image) in parts.into_iter().chain(loose).enumerate() {
        let iv = system.get(&image)?;
        // a loose image only if it is one of this document; anything else linked there stays,
        // however it is bound
        if k >= n && !is_loose_of(&iv, id, &me) {
            continue;
        }
        check_binding(&iv, &image)?;
        if is_frozen(&iv) {
            kept += 1;
        } else if crate::task::open_task(&iv) {
            open.push(image);
        } else {
            ops.extend(crate::task::delete_ops(&image, &iv));
        }
    }
    // an image with an open task: the caller asked to render again, not to delete what someone
    // still works on (since 0.7.0-alpha.21); nothing is written
    if !open.is_empty() {
        return Err(crate::task::open_tasks_error(caller, id, &open));
    }
    if has_type(view, RENDITION) && !is_frozen(view) {
        ops.push(json!({ "op": "detach", "id": id, "type": RENDITION }));
    }
    // an image or extra record a live reference points at stays, named in `referenced`
    let (ops, referenced) = guard(system, ops)?;
    system.order(&Value::Array(ops)).map_err(locked)?;
    // the record is on the current content now: new content it had not caught up with is settled
    let caught: Vec<&str> = records.first().map(|(r, _)| r.as_str()).into_iter().collect();
    crate::records::settle(system, id, &caught).map_err(locked)?;
    // starting again ends the task of a rendering given up: from a fresh read after the reset and
    // the hooks it ran (ending `md` runs the hook on `md`)
    let mut out = json!({ "id": id, "kept": kept });
    referenced.answer(&mut out, Reader::Caller(caller));
    if let Some((r, _)) = records.first() {
        crate::task::answer(&mut out, crate::task::sync(system, crate::task::Kind::Render, r)?);
    }
    Ok(out)
}

fn retry_unpack(caller: &dyn Host, system: &dyn Host, id: &str, view: &Value) -> Result<Value, String> {
    if has_failure(view) {
        return Err(failure_open(id));
    }
    if is_frozen(view) {
        return Err(error(
            "dms.archive_frozen",
            "a frozen archive is not unpacked again",
            json!({ "id": id, "hint": "its parts and table of contents stay as they are" }),
        ));
    }
    let records = find_records(system, UNPACK_RECORD, id)?;
    let archive = unpackable(media_type(view)) && content_sha(view).is_some();
    let has_parts = !listed(view, END_PARTS).is_empty() || !listed(view, END_LOOSE_PARTS).is_empty();
    if !archive && records.is_empty() && !is_pending(view) && !has_parts {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive the module unpacks",
            json!({ "id": id, "mediaType": media_type(view), "hint": "only archives with content are unpacked" }),
        ));
    }
    let parts = plan_delete_parts(system, id, PARTS_PER_CALL)?;
    // a part, or an image of one, with an open task: the caller asked to unpack again, not to
    // delete what someone still works on (since 0.7.0-alpha.21)
    if !parts.open_tasks.is_empty() {
        return Err(crate::task::open_tasks_error(caller, id, &parts.open_tasks));
    }
    let mut referenced = parts.referenced.clone();
    let mut ops = parts.ops.clone();
    if parts.more {
        // the parts go first, in batches; the work is attached with the last one
        system.order(&Value::Array(ops)).map_err(locked)?;
        let mut out = json!({ "id": id, "kept": parts.kept, "more": true });
        referenced.answer(&mut out, Reader::Caller(caller));
        return Ok(out);
    }
    // the records and the attached state of versions before 0.7.0 go
    ops.extend(records.iter().flat_map(|(r, rv)| crate::task::delete_ops(r, rv)));
    if has_type(view, UNPACK) {
        ops.push(json!({ "op": "detach", "id": id, "type": UNPACK }));
    }
    if attribute(view, DOCUMENT, "unpackState").is_some_and(|v| !v.is_null()) {
        ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": null } } }));
    }
    if archive {
        // a new unpacking of the current content: the earlier log and table of contents go
        let sha = content_sha(view).unwrap_or_default();
        if is_pending(view) {
            if pending_sha(view) != Some(sha) {
                ops.push(update_pending(id, sha));
            }
        } else {
            ops.push(attach_pending(id, sha));
        }
        if has_type(view, UNPACK_LOG) {
            ops.push(json!({ "op": "detach", "id": id, "type": UNPACK_LOG }));
        }
        ops.extend(crate::mdplain::end_md_texts(id, view));
    } else if is_pending(view) {
        // a document that is no archive (any more) keeps its texts
        ops.push(detach_pending(id));
    }
    // a record a live reference points at stays (the parts were asked about with their plan)
    let (ops, records_referenced) = guard(system, ops)?;
    referenced.extend(records_referenced);
    if !ops.is_empty() {
        system.order(&Value::Array(ops)).map_err(locked)?;
    }
    if !records.is_empty() {
        referenced.extend(crate::records::settle(system, id, &[]).map_err(locked)?.referenced);
    }
    let mut out = json!({ "id": id, "kept": parts.kept });
    referenced.answer(&mut out, Reader::Caller(caller));
    Ok(out)
}

/// The most characters of the note `dismiss` writes.
pub const MAX_DISMISS_NOTE: usize = 2000;
/// The most characters of the caller's part of that note.
pub const MAX_DISMISS_CALLER_NOTE: usize = 500;
/// The hint of `dismiss` when the record was written since it was read.
pub const HINT_DISMISS_CHANGED: &str =
    "the record changed while it was being dismissed; read it again and call dismiss again if it is still given up";

/// `dismiss {id, what: "render" | "unpack", note?} -> {id, dismissed: true, task?} | {id, done}`:
/// accepts a rendering or unpacking given up ([`crate::task::given_up`]) without trying again,
/// for the callers of `retry` ([`check_retry`]). As the carrier `system`, the document's record
/// is closed with the outcome `skipped` (`mdOutcome` or `unpackOutcome`; the tries stay), its note
/// says `dismissed`, with the caller's `note` (on one line, at most [`MAX_DISMISS_CALLER_NOTE`]
/// characters) and the earlier note after it, and `dismissed: true` sets a dismissal apart from a
/// tool's `skipped` (who and when: the record's version list, `GET /v1/objects/{id}/versions`,
/// which names the calling account of a module operation). The
/// update is bound to the record's version as read (`version.changed` with a hint when someone
/// wrote it meanwhile: read it again). No work list takes a record closed so, and it leaves the
/// given-up filter: its task comes off, from a fresh read. The document, its texts, images and
/// parts stay as they are. `retry`, new content and every later result of a drone empty
/// `dismissed`.
/// Dismissing a record dismissed already writes nothing and answers the same. A record that is
/// not given up is `dms.not_given_up` (use `retry`, or wait for the work); a document without
/// such a record is `dms.no_record` (404), as in `retry` for a caller who is no clerk there. A
/// document that is gone is answered as `retry`
/// answers it (its records go).
pub fn dismiss(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let note = opt_str(params, "note")?;
    let (checked, answer) = start_retry(caller, system, params)?;
    if let Some(a) = answer {
        return Ok(a);
    }
    let Retry::Proceed { id, what, .. } = checked else {
        unreachable!("a gone document is answered")
    };
    let (type_, kind, outcome_attr, note_attr, label) = match what {
        What::Render => (RENDER_RECORD, crate::task::Kind::Render, "mdOutcome", "mdNote", "rendering"),
        What::Unpack => return Err(dismiss_unpack(system, &id)),
        What::EInvoice => return dismiss_einvoice(system, &id),
    };
    let records = find_records(system, type_, &id)?;
    if records.is_empty() {
        return Err(no_record(&id, what));
    }
    // dismissed already (and not reset since): the same answer, nothing written
    if let Some((r, rv)) = records.first()
        && attribute(rv, type_, "dismissed").and_then(Value::as_bool) == Some(true)
        && attribute(rv, type_, outcome_attr).and_then(Value::as_str) == Some("skipped")
    {
        let mut out = json!({ "id": id, "dismissed": true });
        crate::task::answer(&mut out, crate::task::sync(system, kind, r)?);
        return Ok(out);
    }
    let given_up = records
        .first()
        .filter(|(_, rv)| crate::task::given_up(type_, |n| attribute(rv, type_, n)));
    let Some((r, rv)) = given_up else {
        return Err(error(
            "dms.not_given_up",
            &format!("the document's {label} is not given up"),
            json!({ "id": id, "what": params.get("what"),
                    "hint": "dismiss only work given up after three failed tries; use retry to start it again" }),
        ));
    };
    let mut text = String::from("dismissed");
    if let Some(n) = note
        .map(|n| crate::task::one_line_max(n, MAX_DISMISS_CALLER_NOTE))
        .filter(|n| !n.is_empty())
    {
        text.push_str(": ");
        text.push_str(&n);
    }
    if let Some(old) = attribute(rv, type_, note_attr).and_then(Value::as_str).filter(|o| !o.is_empty()) {
        text.push_str("; earlier: ");
        text.push_str(old);
    }
    let text: String = text.chars().take(MAX_DISMISS_NOTE).collect();
    let mut values = serde_json::Map::new();
    values.insert(outcome_attr.into(), json!("skipped"));
    values.insert(note_attr.into(), json!(text));
    values.insert("dismissed".into(), json!(true));
    let ops = json!([{ "op": "update", "id": r, "types": { type_: values } }]);
    // bound to the version read: a drone or person who wrote the record meanwhile wins
    let order = match rv.get("_version").filter(|v| v.is_number()) {
        Some(v) => json!({ "ops": ops, "expectVersions": { r.as_str(): v } }),
        None => ops,
    };
    system
        .order(&order)
        .map_err(locked)
        .map_err(|e| with_hint(e, "version.changed", HINT_DISMISS_CHANGED))?;
    let mut out = json!({ "id": id, "dismissed": true });
    crate::task::answer(&mut out, crate::task::sync(system, kind, r)?);
    Ok(out)
}

/// `dismiss` of the reading of an e-invoice (since 0.7.0-alpha.15): the work is taken off as the
/// carrier (`dms:EInvoicePending` detached) and answered `{id, dismissed: true}`; nothing else is
/// written, no log. A reading given up stands as the kernel's failure and is resolved in its
/// failure list (`dms.not_given_up` names the route); a document without the work type is
/// `dms.einvoice_closed`. New content brings the work back as the content hook decides.
fn dismiss_einvoice(system: &dyn Host, id: &str) -> Result<Value, String> {
    let view = system.get(id)?;
    if crate::einvoice::has_failure(&view) {
        return Err(error(
            "dms.not_given_up",
            "a reading of an e-invoice given up is resolved in the kernel's failure list",
            json!({ "id": id, "what": "einvoice",
                    "hint": "discard the failure: POST /v1/failures/{id}/dms:EInvoicePending/discard (or …/retry to try again)" }),
        ));
    }
    if !crate::einvoice::is_pending(&view) {
        return Err(crate::einvoice::closed(id));
    }
    system.order(&json!([crate::einvoice::detach_pending(id)])).map_err(locked)?;
    Ok(json!({ "id": id, "dismissed": true }))
}

/// `retry` of the reading of an e-invoice: an open failure of the kernel is `dms.failure_open`,
/// a frozen document `dms.einvoice_frozen`; a document without content loses its work and is
/// answered `done: "no_content"`; content of another media type than the ones read
/// ([`crate::einvoice::MEDIA_TYPES`]) is `dms.not_einvoice_media`. Otherwise, as the carrier, in
/// one order: `dms:EInvoicePending` for the current content attached (or moved there) and the
/// earlier `dms:EInvoiceLog` detached. The switch of the document's channel is not asked: a clerk
/// starts the reading of one document on purpose, also in a channel whose switch is off.
fn retry_einvoice(system: &dyn Host, id: &str, view: &Value) -> Result<Value, String> {
    use crate::einvoice::{
        attach_pending as attach, detach_pending as detach, has_failure as failed, is_pending as pending, pending_sha as on,
    };
    if failed(view) {
        return Err(crate::einvoice::failure_open(id));
    }
    if is_frozen(view) {
        return Err(error(
            "dms.einvoice_frozen",
            "the e-invoice of a frozen document is not read again",
            json!({ "id": id, "hint": "its log stays as it is" }),
        ));
    }
    let Some(sha) = content_sha(view) else {
        if pending(view) {
            system.order(&json!([detach(id)])).map_err(locked)?;
        }
        return Ok(done(id, DONE_NO_CONTENT));
    };
    let media = if is_mail(view) { None } else { record_media_type(view) };
    if !crate::einvoice::readable_media(media.as_deref()) {
        return Err(error(
            "dms.not_einvoice_media",
            "the document's media type is not read for e-invoices",
            json!({ "id": id, "mediaType": media, "hint": "only application/xml, text/xml and application/pdf are read" }),
        ));
    }
    let mut ops = vec![];
    if pending(view) {
        if on(view) != Some(sha) {
            ops.push(crate::einvoice::update_pending(id, sha));
        }
    } else {
        ops.push(attach(id, sha));
    }
    if has_type(view, EINVOICE_LOG) {
        ops.push(json!({ "op": "detach", "id": id, "type": EINVOICE_LOG }));
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops)).map_err(locked)?;
    }
    Ok(json!({ "id": id, "sha256": sha }))
}

/// `dismiss` of an unpacking: since 0.7.0 an unpacking given up is the kernel's failure of
/// `dms:UnpackPending`, resolved in its failure list; the module dismisses nothing.
fn dismiss_unpack(system: &dyn Host, id: &str) -> String {
    let failed = system.get(id).is_ok_and(|v| has_failure(&v));
    if failed {
        error(
            "dms.not_given_up",
            "an unpacking given up is resolved in the kernel's failure list",
            json!({ "id": id, "what": "unpack",
                    "hint": "discard the failure: POST /v1/failures/{id}/dms:UnpackPending/discard (or …/retry to try again)" }),
        )
    } else {
        error(
            "dms.not_given_up",
            "the document's unpacking is not given up",
            json!({ "id": id, "what": "unpack", "hint": "use retry to start it again, or wait for the work" }),
        )
    }
}

/// A held lock on a record or on the document, with the module's hint.
fn locked(e: String) -> String {
    with_hint(e, "lock.held", crate::gone::HINT_LOCKED)
}

/// Records deleted at most per call of `sweepRecords`, and records looked at per page.
pub const SWEEP_PER_CALL: usize = 50;

/// What `sweepRecords` goes through, in this order, with the name in its cursor.
const SWEEP_KINDS: [(&str, &str); 5] = [
    (RENDER_RECORD, "render"),
    (UNPACK_RECORD, "unpack"),
    (IMAGE, "image"),
    (DOCUMENT, "part"),
    (DOCUMENT, "pending"),
];

/// `sweepRecords {after?} -> {deleted, kept?, referenced?, next?}`: deletes, as the carrier `system`, for a
/// clerk in the module room ([`check_sweep`]), records whose document is gone and loose objects
/// whose whole is gone. One page of at most [`SWEEP_PER_CALL`] objects per call, first of
/// `dms:RenderRecord`, then of `dms:UnpackRecord`, then loose images, then loose parts; `next` is
/// the cursor for the next call (`render:<id>`, `unpack:<id>`, `image:<id>`, `part:<id>`,
/// `pending:<id>`, or the name with nothing after the colon to start that kind), absent at the
/// end. Last, documents with the mark `contentPending` are settled, at most one written per call
/// (a refused order fails the whole call: a lock someone holds fails that call with `lock.held`,
/// and the next one from the same cursor tries the document again)
/// ([`settle`](crate::records::settle)): records of a kind the current media type no longer has
/// are deleted (an unpacking record whose archive has parts is set `stale` instead), and the mark
/// is emptied once no record is left on earlier content (`marksCleared`). A record whose end
/// `document` was ended while its document is there and carries the mark gets the link back
/// (`relinked`): the work lists read the mark through that end only.
///
/// * A record is deleted only when its document cannot be read by the carrier
///   (`object.not_found`). The records are found by a query for an empty end `document`; a kernel
///   that does not take that query is served by going through all records page by page.
/// * A loose object is deleted only by its own mark: `looseOf` set, created by the carrier, its
///   end at the whole (`of`, `containerOf`) empty, and the whole named by `looseOf` gone for the
///   carrier. An image or document without `looseOf`, or not created by the carrier, is never
///   touched, whatever it lacks. A frozen loose object whose
///   whole is gone stays and is counted in `kept` (deleting it would fail the whole batch).
/// * A record or loose object that a live reference points at stays and is named in `referenced`
///   ([`crate::blocked`]); the others of the page go. It comes back in the next full pass.
pub fn sweep_records(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let after = check_sweep(caller, params)?;
    // `skip: true`: the first marked document after `after` that needs a write is passed over (a
    // caller that met a lock on it often enough); it comes back in the next full pass
    let skip = match params.get("skip") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                "skip",
                "expected true or false",
                "pass skip: true to pass over the first marked document that needs a write",
            ));
        }
    };
    let mut skipped: Option<String> = None;
    let (kind, cursor) = match after.as_deref().map(|a| a.split_once(':')) {
        None => (0, None),
        Some(Some((name, c))) => match SWEEP_KINDS.iter().position(|(_, n)| *n == name) {
            Some(k) => (k, Some(c.to_string()).filter(|c| !c.is_empty())),
            None => return Err(bad_cursor()),
        },
        Some(None) => return Err(bad_cursor()),
    };
    let (type_, name) = SWEEP_KINDS[kind];
    let mut ops = vec![];
    let mut kept = 0;
    let mut cleared = 0;
    let mut staled = 0;
    let mut relinked = 0;
    let mut settled_deletes = 0;
    let mut referenced = crate::blocked::Blocked::default();
    let mut full_scan = false;
    let next_page = if name == "pending" {
        let page = query_page(
            system,
            DOCUMENT,
            &format!("{}.exists()", crate::records::CONTENT_PENDING),
            cursor.as_deref(),
        )?;
        // at most one document written per call: a refused order fails the whole call (the kernel
        // has no savepoints), so a record under a drone's lock fails only the call that meets it,
        // and the next call, from the same cursor, tries that document again
        let mut next = page.next.clone();
        for (d, _, _) in &page.records {
            let (o, done) = crate::records::settle_ops(system, d, &[])?;
            referenced.extend(done.referenced.clone());
            if o.is_empty() {
                continue;
            }
            if skip && skipped.is_none() {
                skipped = Some(d.clone());
                next = Some(d.clone());
                continue;
            }
            let deletes = o.iter().filter(|x| x["op"] == "delete").count();
            system
                .order(&crate::records::settle_order(o, &[(d.as_str(), &done)]))
                .map_err(|e| sweep_locked(e, d))?;
            cleared += u64::from(done.cleared);
            staled += done.staled;
            settled_deletes += deletes;
            next = Some(d.clone());
            break;
        }
        next
    } else if kind < 2 {
        let page = sweep_page(system, type_, cursor.as_deref())?;
        full_scan = !page.unlinked;
        for (record, document, linked) in &page.records {
            let orphan = match document {
                None => true,
                Some(d) => gone(system, d)?,
            };
            if orphan {
                ops.extend(crate::task::read_delete_ops(system, record)?);
            } else if let (Some(d), false) = (document, *linked) {
                // a record whose end `document` was ended while its document is there: the work
                // lists read the document's mark of new content only through that end, so it gets
                // the link back, unless the document has another record of the kind
                let other = crate::records::find_records(system, type_, d)?.iter().any(|(r, _)| r != record);
                if !other {
                    ops.push(json!({ "op": "link", "reference": format!("{type_}.document"), "from": record, "to": d }));
                    relinked += 1;
                }
            }
        }
        page.next
    } else {
        let end = if type_ == IMAGE { END_OF } else { END_CONTAINER_OF };
        let me = system.me()?;
        let page = loose_page(system, type_, end, cursor.as_deref())?;
        for (o, _, _) in &page.records {
            let view = match system.get(o) {
                Ok(v) => v,
                Err(e) if is_not_found(&e) => continue,
                Err(e) => return Err(e),
            };
            // only by the module's own mark, never by a missing binding alone
            let Some(whole) = loose_of(&view).filter(|_| is_carriers(&view, &me)) else {
                continue;
            };
            if !listed(&view, end).is_empty() || !gone(system, whole)? {
                continue;
            }
            if is_frozen(&view) {
                kept += 1;
            } else {
                ops.extend(crate::task::delete_ops(o, &view));
            }
        }
        page.next
    };
    // a record or loose object a live reference points at stays, named in `referenced`
    let (ops, page_referenced) = guard(system, ops)?;
    referenced.extend(page_referenced);
    let deleted = ops.iter().filter(|o| o["op"] == "delete").count() + settled_deletes;
    if !ops.is_empty() {
        system.order(&Value::Array(ops)).map_err(locked)?;
    }
    let next = match next_page {
        Some(n) => Some(format!("{name}:{n}")),
        None => SWEEP_KINDS.get(kind + 1).map(|(_, n)| format!("{n}:")),
    };
    let mut out = json!({ "deleted": deleted });
    if kept > 0 {
        out["kept"] = json!(kept);
    }
    if staled > 0 {
        out["staled"] = json!(staled);
    }
    if cleared > 0 {
        out["marksCleared"] = json!(cleared);
    }
    if relinked > 0 {
        out["relinked"] = json!(relinked);
    }
    referenced.answer(&mut out, Reader::Caller(caller));
    if let Some(s) = skipped {
        out["skipped"] = json!(s);
    }
    if full_scan {
        // the kernel did not take the query for an empty end `document`: every record was looked at
        out["fullScan"] = json!(true);
    }
    if let Some(n) = next {
        out["next"] = json!(n);
    }
    Ok(out)
}

/// A lock someone holds on a record of the marked document `document`: the call fails (the kernel
/// has no savepoints). It answers `dms.sweep_locked` rather than the kernel's `lock.held`, whose
/// answer the kernel would put back in place of the module's: only an error of the module's own
/// keeps `next`, the cursor past the document, for a caller that has tried it often enough. The
/// next full pass visits the document again. Other errors stay as they are.
fn sweep_locked(e: String, document: &str) -> String {
    if crate::error_id(&e).as_deref() != Some("lock.held") {
        return e;
    }
    let lock = serde_json::from_str::<Value>(&e)
        .ok()
        .and_then(|v| v.get("params").cloned())
        .unwrap_or(Value::Null);
    error(
        "dms.sweep_locked",
        "a record of a marked document is locked; nothing of this call was written",
        json!({ "id": document, "skipped": document, "next": format!("pending:{document}"), "lock": lock,
            "hint": "call again with the same after once the lock is gone; after about three tries go on with next: the document comes back in the next full pass" }),
    )
}

fn bad_cursor() -> String {
    bad_param(
        "after",
        "not a cursor of this operation",
        "pass next of the previous answer unchanged, or leave after out",
    )
}

/// Whether the object is gone for the carrier.
fn gone(system: &dyn Host, id: &str) -> Result<bool, String> {
    match system.get(id) {
        Ok(_) => Ok(false),
        Err(e) if is_not_found(&e) => Ok(true),
        Err(e) => Err(e),
    }
}

/// One page of loose objects of `type_` without their whole: those with `looseOf` and an empty
/// end `end`; if the kernel refuses the test of the end, every object with `looseOf` (the end is
/// checked on each one).
fn loose_page(system: &dyn Host, type_: &str, end: &str, after: Option<&str>) -> Result<SweepPage, String> {
    match query_page(system, type_, &format!("{LOOSE_OF}.exists() and {end}.empty()"), after) {
        Ok(p) => Ok(p),
        Err(e) if refused_filter(&e) => query_page(system, type_, &format!("{LOOSE_OF}.exists()"), after),
        Err(e) => Err(e),
    }
}

fn refused_filter(e: &str) -> bool {
    matches!(
        error_id(e).as_deref(),
        Some("path.bad_filter" | "query.path_not_allowed" | "filter.bad")
    )
}

/// One page of records to look at: `(record, documentId)`, and the id to go on after.
pub struct SweepPage {
    /// `(record, documentId, linked)`: `linked` whether its end `document` is set (from the query
    /// for an empty end: never; else as the item's references say, set when they are not given).
    pub records: Vec<(String, Option<String>, bool)>,
    pub next: Option<String>,
    /// Every record of the page has an empty end `document` (the query for it was taken).
    pub unlinked: bool,
}

/// The records of `type_` without document, after `after`: the query for an empty end
/// `document`; if the kernel refuses that filter, every record by `documentId`.
pub fn sweep_page(system: &dyn Host, type_: &str, after: Option<&str>) -> Result<SweepPage, String> {
    match query_page(system, type_, "document.empty()", after) {
        Ok(p) => Ok(SweepPage {
            unlinked: true,
            records: p.records.into_iter().map(|(r, d, _)| (r, d, false)).collect(),
            next: p.next,
        }),
        Err(e) if refused_filter(&e) => query_page(system, type_, "documentId.exists()", after),
        Err(e) => Err(e),
    }
}

fn query_page(system: &dyn Host, type_: &str, filter: &str, after: Option<&str>) -> Result<SweepPage, String> {
    let mut q = json!({ "where": filter, "limit": SWEEP_PER_CALL });
    let records_of = type_ == RENDER_RECORD || type_ == UNPACK_RECORD;
    if records_of {
        // whether a record's end `document` is set
        q["references"] = json!(true);
    }
    if let Some(a) = after {
        q["after"] = json!(a);
    }
    let page = system.query(type_, &q)?;
    let items: Vec<&Value> = page.get("items").and_then(Value::as_array).into_iter().flatten().collect();
    let records = items
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(Value::as_str)?;
            let doc = attribute(v, type_, "documentId").and_then(Value::as_str).map(String::from);
            let linked = !records_of || v.get("references").is_none_or(|r| !r.is_object()) || !listed(v, crate::END_DOCUMENT).is_empty();
            Some((id.to_string(), doc, linked))
        })
        .collect();
    let next = page.get("next").and_then(Value::as_str).map(String::from);
    Ok(SweepPage {
        records,
        next,
        unlinked: false,
    })
}
