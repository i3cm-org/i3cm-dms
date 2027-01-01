//! Reading e-invoices (since 0.7.0-alpha.15, first form): dms keeps only the state of the work. The
//! data an e-invoice drone reads from a document is not a type of dms; the drone writes it into the
//! other module's type with its own rights there.
//!
//! * `dms:EInvoicePending` (`einvoiceSha256`): work to do, read the content with that hash. Attached by the
//!   content hook ([`hook_ops`]) to a document that is not frozen, with content of the media type
//!   `application/xml`, `text/xml` or `application/pdf` (a PDF without an embedded invoice ends
//!   with the outcome `none`), in a channel whose switch `einvoiceDetection` is on; and by
//!   `dms:retry` with `what: "einvoice"`. Detached by `dms:finishEInvoice`. A processing type of the
//!   kernel: the kernel counts the failed attempts and attaches `dms:EInvoicePendingFailure` after
//!   the last one.
//! * `dms:EInvoiceLog`: the last reading that came through, written by `dms:finishEInvoice`.
//!
//! A document is in a channel when it links the channel at its end `channel` or lies in the
//! channel's own room (`channelRoom`): documents of other modules' imports into an adopted channel
//! lie there without the link. The switch is changed only by a channel admin at a channel the module
//! made or by the owning module's carrier (`guardChannel`). Turning the switch on attaches nothing to documents already stored;
//! turning it off detaches nothing: the work attached stays until it is finished or started again.
//! New content is judged by the switch at that time: the work moves to the new content, or goes
//! when the switch is off or the media type is another; the same bytes written again change
//! nothing.
//!
//! `finishEInvoice {id, outcome, contentHash, tool?, toolVersion?, notes?} -> {id, outcome}`
//! or `{id, done: "no_content"}`
//!
//! Checked in this order, before anything is written:
//!
//! 1. the parameters: `outcome` is `found` (an e-invoice was read; the drone wrote its data),
//!    `none` (the content holds no e-invoice) or `failed` (it holds one that cannot be read, such
//!    as one that is invalid; a final result, not a failed attempt, which goes to the kernel);
//!    `contentHash` is required; `notes` at most 100 notes `{code, path?, id?, count?}`;
//! 2. the document is read as the caller first: an id the caller cannot read is
//!    `object.not_found` (for a drone: done); while it carries `dms:EInvoicePending` the caller
//!    may write that type there (`rights.denied`); without content it is answered
//!    `done: "no_content"` (its work type is detached);
//! 3. it carries `dms:EInvoicePending`, else `dms.einvoice_closed` (409, final: it was read, or it
//!    is not up for reading); no open failure of the kernel (`dms.failure_open`);
//! 4. `contentHash` is the document's current content, which is the content the work names, else
//!    `dms.content_changed`.
//!
//! Then, as the carrier `system`, in one order: `dms:EInvoiceLog` written (attached or replaced)
//! with the hash, the outcome, the time, the tool and the notes, and `dms:EInvoicePending`
//! detached.

use serde_json::{Map, Value, json};

use crate::records::{DONE_NO_CONTENT, check_content, done};
use crate::view::{attribute, content_sha, has_type, is_frozen, is_mail, listed, rooms_of};
use crate::{
    CHANNEL, EINVOICE_FAILURE, EINVOICE_LOG, EINVOICE_PENDING, END_CHANNEL, END_CHANNEL_ROOM, Host, bad_param, error, is_not_found,
    opt_str, required, with_hint,
};

/// The attribute of `dms:Channel` that switches the reading of e-invoices on.
pub const SWITCH: &str = "einvoiceDetection";

/// The media types whose documents get the work: coarse on purpose; the drone decides.
pub const MEDIA_TYPES: [&str; 3] = ["application/xml", "text/xml", "application/pdf"];

/// The outcomes of `finishEInvoice`.
pub const OUTCOMES: [&str; 3] = ["found", "none", "failed"];

/// Whether documents of media type `media` (normalized) are read for e-invoices.
pub fn readable_media(media: Option<&str>) -> bool {
    media.is_some_and(|m| MEDIA_TYPES.contains(&m))
}

/// The hash of the content the document is to be read for: `einvoiceSha256` of its `dms:EInvoicePending`.
pub fn pending_sha(view: &Value) -> Option<&str> {
    attribute(view, EINVOICE_PENDING, "einvoiceSha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Whether the document carries `dms:EInvoicePending`.
pub fn is_pending(view: &Value) -> bool {
    has_type(view, EINVOICE_PENDING)
}

/// Whether the kernel attached the failure type of the reading: the work failed for good.
pub fn has_failure(view: &Value) -> bool {
    has_type(view, EINVOICE_FAILURE)
}

/// The hash of the content of the document's last reading: `einvoiceSha256` of its `dms:EInvoiceLog`.
pub fn log_sha(view: &Value) -> Option<&str> {
    attribute(view, EINVOICE_LOG, "einvoiceSha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Attaches `dms:EInvoicePending` for content `sha` to document `id`.
pub fn attach_pending(id: &str, sha: &str) -> Value {
    crate::declared::attach(id, EINVOICE_PENDING, json!({ "einvoiceSha256": sha }))
}

/// Moves `dms:EInvoicePending` of document `id` to content `sha`.
pub fn update_pending(id: &str, sha: &str) -> Value {
    json!({ "op": "update", "id": id, "types": { EINVOICE_PENDING: { "einvoiceSha256": sha } } })
}

/// Detaches `dms:EInvoicePending` from document `id`.
pub fn detach_pending(id: &str) -> Value {
    json!({ "op": "detach", "id": id, "type": EINVOICE_PENDING })
}

/// The operation that brings the reading of document `id` to content `sha`: none when it carries
/// the work for that content already, or its log is of that content; otherwise the work is moved
/// to the content or attached.
pub fn pending_for(id: &str, view: &Value, sha: &str) -> Option<Value> {
    if is_pending(view) {
        return (!pending_sha(view).is_some_and(|p| p.eq_ignore_ascii_case(sha))).then(|| update_pending(id, sha));
    }
    if log_sha(view).is_some_and(|l| l.eq_ignore_ascii_case(sha)) {
        return None;
    }
    Some(attach_pending(id, sha))
}

/// Whether the channel `view` has its switch on.
pub fn switched_on(view: &Value) -> bool {
    attribute(view, CHANNEL, SWITCH).and_then(Value::as_bool) == Some(true)
}

/// Whether the document `view` is in a channel whose switch is on, read as `host`: the channel it
/// links at `channel`, or a channel whose own room it lies in. An object that cannot be read
/// counts as no channel.
pub fn in_detecting_channel(host: &dyn Host, view: &Value) -> Result<bool, String> {
    let read = |id: &str| match host.get(id) {
        Ok(v) => Ok(Some(v)),
        Err(e) if is_not_found(&e) => Ok(None),
        Err(e) => Err(e),
    };
    for c in listed(view, END_CHANNEL) {
        if read(&c)?.is_some_and(|v| switched_on(&v)) {
            return Ok(true);
        }
    }
    for r in rooms_of(view) {
        let Some(rv) = read(&r)? else {
            continue;
        };
        for c in listed(&rv, END_CHANNEL) {
            if read(&c)?.is_some_and(|v| switched_on(&v) && listed(&v, END_CHANNEL_ROOM).contains(&r)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// What the content hook does for the reading of e-invoices at document `id` (`view`, with the
/// normalized media type `media` and the current hash `sha`), read as `host`: the work attached or
/// moved to the new content in a channel whose switch is on; the work of earlier content detached
/// when the switch is off or the media type is no longer read (not while the kernel's failure
/// stands, which requires it). The same bytes again change nothing. The flag is true when work
/// was attached or moved.
pub fn hook_ops(host: &dyn Host, id: &str, view: &Value, media: Option<&str>, sha: Option<&str>) -> Result<(Vec<Value>, bool), String> {
    if is_frozen(view) || is_mail(view) {
        return Ok((vec![], false));
    }
    let Some(sha) = sha else {
        return Ok((vec![], false));
    };
    // the work on this content stands already: nothing to judge, nothing to read
    if pending_sha(view).is_some_and(|p| p.eq_ignore_ascii_case(sha)) {
        return Ok((vec![], false));
    }
    let wants = readable_media(media) && in_detecting_channel(host, view)?;
    if wants {
        return Ok(match pending_for(id, view, sha) {
            Some(op) => (vec![op], true),
            None => (vec![], false),
        });
    }
    if is_pending(view) && !has_failure(view) {
        return Ok((vec![detach_pending(id)], false));
    }
    Ok((vec![], false))
}

/// The reading failed for good: the kernel's failure stands until it is resolved.
pub fn failure_open(id: &str) -> String {
    error(
        "dms.failure_open",
        "the reading of the e-invoice failed for good",
        json!({ "id": id, "hint": "resolve the failure in the kernel's failure list first: POST /v1/failures/{id}/dms:EInvoicePending/retry or …/discard" }),
    )
}

/// The document is not up for reading (`dms.einvoice_closed`, 409, final).
pub fn closed(id: &str) -> String {
    error(
        "dms.einvoice_closed",
        "the document is not up for reading an e-invoice",
        json!({ "id": id, "hint": "release the lock; to read it again, a clerk calls dms:retry with what einvoice" }),
    )
}

pub fn finish_einvoice(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the document")?;
    let outcome = required(params, "outcome", "give the outcome: found, none or failed")?;
    if !OUTCOMES.contains(&outcome) {
        return Err(bad_param("outcome", "unknown outcome", "use found, none or failed"));
    }
    let Some(want) = opt_str(params, "contentHash")? else {
        return Err(bad_param(
            "contentHash",
            "the hash of the content read",
            "send contentHash: sha256:<hex> of the document as read when it was taken",
        ));
    };
    let tool = opt_str(params, "tool")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let notes = crate::unpack::note_list(params)?;

    crate::read_as_caller(caller, id)?;
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(crate::not_found(id)),
        Err(e) => return Err(e),
    };
    let denied = || {
        error(
            "rights.denied",
            "reading e-invoices needs the right to write dms:EInvoicePending on the document",
            json!({ "id": id, "hint": "use the account of a drone seated at the seat einvoiceProcessor of the channel's room, or one with the profile dms:readsEInvoices assigned at a room above the document" }),
        )
    };
    // the right on the work type, asked while the document carries it (the kernel answers a right
    // on one type `false` for an object without it)
    if is_pending(&view) && !caller.may(id, &format!("write@{EINVOICE_PENDING}"))? {
        // every room of the document protected: the kernel's `room.protected`
        // ([`crate::protection`]); one unprotected room would grant the write
        return Err(crate::protection::or_all_protected(
            &[caller, system],
            &crate::view::rooms_of(&view),
            "write",
            denied(),
        ));
    }
    let Some(sha) = content_sha(&view).map(String::from) else {
        // content removed since the work was attached: nothing to read
        if is_pending(&view) && !has_failure(&view) {
            system
                .order(&json!([detach_pending(id)]))
                .map_err(|e| with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
        }
        return Ok(done(id, DONE_NO_CONTENT));
    };
    if !is_pending(&view) {
        return Err(closed(id));
    }
    if has_failure(&view) {
        return Err(failure_open(id));
    }
    check_content(&view, id, want)?;
    if pending_sha(&view).is_some_and(|p| !p.eq_ignore_ascii_case(&sha)) {
        return Err(error(
            "dms.content_changed",
            "the document's e-invoice work is on other content than the one read",
            json!({ "id": id, "hint": "release the lock; a clerk calls dms:retry with what einvoice" }),
        ));
    }

    let mut values = Map::new();
    values.insert("einvoiceSha256".into(), json!(sha));
    values.insert("einvoiceOutcome".into(), json!(outcome));
    values.insert("einvoiceAt".into(), json!(now));
    values.insert("einvoiceTool".into(), json!(tool.unwrap_or(crate::unpack::UNKNOWN_TOOL)));
    values.insert("einvoiceToolVersion".into(), tool_version.map_or(Value::Null, |v| json!(v)));
    values.insert(
        "einvoiceNotes".into(),
        if notes.is_empty() { Value::Null } else { Value::Array(notes) },
    );
    let log = if has_type(&view, EINVOICE_LOG) {
        json!({ "op": "update", "id": id, "types": { EINVOICE_LOG: values } })
    } else {
        crate::declared::attach(id, EINVOICE_LOG, Value::Object(values))
    };
    system.order(&json!([log, detach_pending(id)]))?;
    Ok(json!({ "id": id, "outcome": outcome }))
}
