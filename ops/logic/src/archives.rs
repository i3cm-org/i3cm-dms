//! The unpacking of an archive as types at the archive (since 0.7.0):
//!
//! * `dms:UnpackPending` (`sha256`): work to do, unpack the content with that hash. Attached by the
//!   module when an archive gets content ([`crate::content::on_content`]), by `dms:retry` and by
//!   `dms:upgradeStock`; detached by `dms:finishUnpack`. A processing type of the kernel: the
//!   kernel counts the failed attempts and attaches `dms:UnpackPendingFailure` after the last one.
//! * `dms:UnpackLog`: the last unpacking that came through, written by `dms:finishUnpack`.
//! * `archiveSha256` at each part (and loose part): the archive's content the part was stored or
//!   confirmed for. A part with another value (or none) belongs to earlier content.
//!
//! The transaction hook `checkArchives` ([`check_archives`]) holds the rules together at the end of
//! every order that changed documents. The hook `onUnpackDetached` ([`on_unpack_detached`]) writes
//! the log of an unpacking that ends without `finishUnpack`: when the kernel's failure list discards
//! a failure, it detaches the failure type and `dms:UnpackPending` in one order.

use serde_json::{Value, json};

use crate::unpack::is_archive;
use crate::view::{attribute, content_sha, has_type, is_frozen, is_mail, media_type};
use crate::{DOCUMENT, Host, UNPACK, UNPACK_FAILURE, UNPACK_LOG, UNPACK_PENDING, UNPACK_RECORD, error, quote};

/// The attribute of a part that names the archive's content it belongs to.
pub const ARCHIVE_SHA: &str = "archiveSha256";

/// The hash of the content an archive is to be unpacked for: `sha256` of its `dms:UnpackPending`.
pub fn pending_sha(view: &Value) -> Option<&str> {
    attribute(view, UNPACK_PENDING, "sha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Whether the archive carries `dms:UnpackPending`.
pub fn is_pending(view: &Value) -> bool {
    has_type(view, UNPACK_PENDING)
}

/// Whether the kernel attached the failure type of the unpacking: the work failed for good.
pub fn has_failure(view: &Value) -> bool {
    has_type(view, UNPACK_FAILURE)
}

/// The hash of the content of the archive's last unpacking: `sha256` of its `dms:UnpackLog`.
pub fn log_sha(view: &Value) -> Option<&str> {
    attribute(view, UNPACK_LOG, "sha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The archive content a part belongs to (`archiveSha256`).
pub fn part_sha(view: &Value) -> Option<&str> {
    attribute(view, DOCUMENT, ARCHIVE_SHA)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Attaches `dms:UnpackPending` for content `sha` to archive `id`.
pub fn attach_pending(id: &str, sha: &str) -> Value {
    crate::declared::attach(id, UNPACK_PENDING, json!({ "sha256": sha }))
}

/// Moves `dms:UnpackPending` of archive `id` to content `sha`.
pub fn update_pending(id: &str, sha: &str) -> Value {
    json!({ "op": "update", "id": id, "types": { UNPACK_PENDING: { "sha256": sha } } })
}

/// The time of a log the content hook writes when it was given none: the document's creation, else
/// this.
const FALLBACK_TIME: &str = "1970-01-01T00:00:00Z";

/// The log of an archive that is not unpacked, written instead of `dms:UnpackPending`: content
/// `sha`, the tool `unknown`, no parts and the one note `note`. `archive.recursive` for an archive
/// that contains itself (a part whose content is that of an archive above it, or whose chain of
/// archives above runs in a circle): it would be unpacked without end. `archive.nesting_limit` for
/// an archive with 32 archives or more above it, whose unpacking would be refused with
/// `dms.nesting_limit`. With the log `checkArchives`, `upgradeStock` and every other way that looks
/// for work or a log see its state. Written at the time `now`, else at the document's creation.
/// `None` when a log of that content stands: one of an unpacking, or one written instead of the
/// work with the same note.
pub fn skip_log(id: &str, view: &Value, sha: &str, now: Option<&str>, note: &str) -> Option<Value> {
    if log_sha(view).is_some_and(|l| l.eq_ignore_ascii_case(sha)) && skip_note(view, sha).is_none_or(|n| n == note) {
        return None;
    }
    let at = now
        .or_else(|| view.get("created_at").and_then(Value::as_str))
        .unwrap_or(FALLBACK_TIME);
    let mut values = serde_json::Map::new();
    values.insert("sha256".into(), json!(sha));
    values.insert("tool".into(), json!(crate::unpack::UNKNOWN_TOOL));
    values.insert("at".into(), json!(at));
    values.insert("partCount".into(), json!(0));
    values.insert("byteCount".into(), json!(0));
    values.insert("notes".into(), json!([{ "code": note }]));
    Some(if has_type(view, UNPACK_LOG) {
        values.insert("toolVersion".into(), Value::Null);
        values.insert("total".into(), Value::Null);
        json!({ "op": "update", "id": id, "types": { UNPACK_LOG: values } })
    } else {
        crate::declared::attach(id, UNPACK_LOG, Value::Object(values))
    })
}

/// The note of a log written instead of the work ([`skip_log`]): the log is of content `sha`, has
/// no parts, and one of its notes without a path is `archive.recursive` or `archive.nesting_limit`.
/// `None` for any other log, and without one.
pub fn skip_note<'a>(view: &'a Value, sha: &str) -> Option<&'a str> {
    if !log_sha(view).is_some_and(|l| l.eq_ignore_ascii_case(sha)) {
        return None;
    }
    if attribute(view, UNPACK_LOG, "partCount").and_then(Value::as_i64).unwrap_or(0) != 0 {
        return None;
    }
    attribute(view, UNPACK_LOG, "notes")
        .and_then(Value::as_array)?
        .iter()
        .filter(|n| n.get("path").is_none_or(Value::is_null))
        .filter_map(|n| n.get("code").and_then(Value::as_str))
        .find(|c| [crate::unpack::NOTE_RECURSIVE, crate::unpack::NOTE_NESTING_LIMIT].contains(c))
}

/// Judges again the log an archive `id` (`view`, not frozen) carries instead of the work
/// ([`skip_log`]), read as `host`, when what lies above it may have changed (its archive's content
/// was replaced and the part kept): the operations that bring it in step. Nothing when it carries
/// no such log of its current content, or the note still holds. When nothing stands in the way any
/// more, `dms:UnpackPending` is attached for its content and the stale log detached, as for a fresh
/// archive; when another note holds, the log is rewritten with it at the time `now`.
pub fn rejudge(host: &dyn Host, id: &str, view: &Value, now: Option<&str>) -> Result<Vec<Value>, String> {
    let Some(sha) = crate::view::content_sha(view) else {
        return Ok(vec![]);
    };
    let Some(old) = skip_note(view, sha) else {
        return Ok(vec![]);
    };
    if is_frozen(view) || is_mail(view) || !is_archive(media_type(view)) {
        return Ok(vec![]);
    }
    Ok(match crate::unpack::above(host, id, view, sha)?.note() {
        Some(note) if note == old => vec![],
        // another note: the log rewritten, and work armed meanwhile ended, as the content hook does
        Some(note) => {
            let mut ops: Vec<Value> = skip_log(id, view, sha, now, note).into_iter().collect();
            if is_pending(view) && !has_failure(view) {
                ops.push(detach_pending(id));
            }
            ops
        }
        None if is_pending(view) => vec![],
        None => rearm(id, sha),
    })
}

/// The work for content `sha` attached to archive `id` and its stale log ([`skip_log`]) detached.
pub fn rearm(id: &str, sha: &str) -> Vec<Value> {
    vec![attach_pending(id, sha), json!({ "op": "detach", "id": id, "type": UNPACK_LOG })]
}

/// Detaches `dms:UnpackPending` from archive `id`.
pub fn detach_pending(id: &str) -> Value {
    json!({ "op": "detach", "id": id, "type": UNPACK_PENDING })
}

/// The operation that brings the unpacking of an archive that is not frozen to content `sha`: none
/// when it carries `dms:UnpackPending` for that content already, or its `dms:UnpackLog` is of that
/// content (the same bytes written again); otherwise the work type is moved to the content or
/// attached.
pub fn pending_for(id: &str, view: &Value, sha: &str) -> Option<Value> {
    if is_pending(view) {
        return (pending_sha(view) != Some(sha)).then(|| update_pending(id, sha));
    }
    if log_sha(view) == Some(sha) {
        return None;
    }
    Some(attach_pending(id, sha))
}

/// `checkArchives`, the transaction hook on `dms:Document` (`create`, `content`, `attach`, `detach`,
/// `part`), as the module's first carrier, read only: for every changed document that is an archive
/// with content, not frozen and not deleted,
///
/// 1. it carries `dms:UnpackPending`, its failure type, or a `dms:UnpackLog` of its current
///    content; an archive from a version before 0.7.0 that still has its unpacking record
///    (`dms:UnpackRecord`), or the attached `dms:UnpackAttempt` or `unpackState` of an earlier
///    version, passes until `dms:upgradeStock` brought it over (a part whose content is that of an
///    archive above it carries a log of its content from the content hook, see
///    [`skip_log`]);
/// 2. without `dms:UnpackPending` it has no part or loose part that is not frozen with an
///    `archiveSha256` of other content and that the next unpacking would delete (parts without
///    one, from versions before 0.7.0, are not judged; parts kept for an open task or a live
///    reference, as `addParts` and `finishUnpack` keep them, pass).
///
/// An archive whose log of the current content says `discarded` (see [`on_unpack_detached`]) is not
/// judged by rule 2: its parts of earlier content stay until a clerk's `retry`.
///
/// Otherwise it refuses the order with `dms.archive_without_work` or `dms.archive_earlier_parts`.
/// Documents it cannot read are passed over. Answers `{checked}`: the archives judged.
pub fn check_archives(system: &dyn Host, params: &Value) -> Result<Value, String> {
    let mut checked = 0;
    for entry in params.get("changed").and_then(Value::as_array).into_iter().flatten() {
        if entry.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(id) = entry.get("id").and_then(Value::as_str) else {
            continue;
        };
        let view = match system.get(id) {
            Ok(v) => v,
            Err(e) if crate::is_not_found(&e) => continue,
            Err(e) => return Err(e),
        };
        if is_frozen(&view) || is_mail(&view) || !is_archive(media_type(&view)) {
            continue;
        }
        let Some(sha) = content_sha(&view) else {
            continue;
        };
        checked += 1;
        if is_pending(&view) || has_failure(&view) {
            continue;
        }
        if log_sha(&view) != Some(sha) && !earlier_version(system, id, &view)? {
            return Err(error(
                "dms.archive_without_work",
                "an archive with content carries neither its unpacking nor the log of its current content",
                json!({ "id": id, "hint": "content of an archive is unpacked: leave dms:UnpackPending at it until dms:finishUnpack, or call dms:retry with what unpack" }),
            ));
        }
        if is_discarded(&view, sha) {
            continue;
        }
        if let Some(part) = earlier_part(system, id, sha)? {
            return Err(error(
                "dms.archive_earlier_parts",
                "an archive without unpacking work keeps parts of earlier content",
                json!({ "id": id, "part": part, "hint": "parts of earlier content go with the next unpacking: call dms:retry with what unpack" }),
            ));
        }
    }
    Ok(json!({ "checked": checked }))
}

/// Whether an archive is still in the state of a version before 0.7.0: an unpacking record, or the
/// attached state of an earlier version.
fn earlier_version(system: &dyn Host, id: &str, view: &Value) -> Result<bool, String> {
    if has_type(view, UNPACK) || attribute(view, DOCUMENT, "unpackState").is_some_and(|v| !v.is_null()) {
        return Ok(true);
    }
    Ok(!crate::records::find_record_ids(system, UNPACK_RECORD, id)?.is_empty())
}

/// Pages of earlier parts [`earlier_part`] reads before it lets an archive pass.
const EARLIER_PAGES: usize = 5;
/// Parts per page in [`earlier_part`].
const EARLIER_PAGE: usize = 10;

/// A part or loose part of archive `id` that is not frozen, belongs to content other than `sha` and
/// would go with the next unpacking. Parts the unpacking keeps on purpose do not count: those with
/// an open task (or whose image carries one) and those live references point at, as `addParts`
/// and `finishUnpack` keep them and name them in `referenced` (since 0.7.0-alpha.21). The check
/// plans the deletion of each page as the unpacking does and names the first part it would delete
/// (or, when the plan only reaches the own parts of such a part, the first of those). Limits:
/// the check looks at the first [`EARLIER_PAGES`] pages of [`EARLIER_PAGE`] parts of earlier
/// content, and its questions to the kernel (`blockers`) share the budget of one hook call
/// ([`crate::blocked::QUESTIONS`] for all archives of the order); what is not proven free within
/// them is treated as kept and passes, as `finishUnpack` keeps it. When the first question is
/// refused for another reason (`blockers.unavailable`), nothing is left out and the part is
/// named. A part bound badly (`dms.bad_binding`, `dms.container_chain`, `dms.nesting_limit`)
/// refuses the order with that code.
fn earlier_part(system: &dyn Host, id: &str, sha: &str) -> Result<Option<String>, String> {
    let filter = format!(
        "archiveId = {} and {ARCHIVE_SHA}.exists() and not({ARCHIVE_SHA} = {}) and not(_frozen = true)",
        quote(id),
        quote(sha)
    );
    let mut after: Option<String> = None;
    for _ in 0..EARLIER_PAGES {
        let mut q = json!({ "where": filter, "limit": EARLIER_PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &q)?;
        let ids: Vec<String> = page
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|v| !is_frozen(v) && part_sha(v).is_some_and(|s| s != sha))
            .filter_map(|v| v.get("id").and_then(Value::as_str))
            .map(String::from)
            .collect();
        if !ids.is_empty() {
            let plan = crate::parts::plan_delete_listed(system, id, &ids, EARLIER_PAGE)?;
            // every planned deletion is a leftover: the plan deletes a part's own parts first and
            // within its budget may not reach the part itself
            let deleted = crate::blocked::deleted_ids(&plan.ops);
            if let Some(first) = deleted.first() {
                return Ok(Some(ids.iter().find(|p| deleted.contains(p)).unwrap_or(first).clone()));
            }
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => return Ok(None),
        }
    }
    Ok(None)
}

/// The code of the note in a log the module writes when `dms:UnpackPending` was detached without
/// `finishUnpack`, as when the kernel's failure list discards a failure.
pub const NOTE_DISCARDED: &str = "discarded";

/// Whether the archive's log is of content `sha` and says that the unpacking was discarded.
pub fn is_discarded(view: &Value, sha: &str) -> bool {
    log_sha(view) == Some(sha)
        && attribute(view, UNPACK_LOG, "notes")
            .and_then(Value::as_array)
            .is_some_and(|n| n.iter().any(|x| x.get("code").and_then(Value::as_str) == Some(NOTE_DISCARDED)))
}

/// Whether the hook `onUnpackDetached` has anything to do for these parameters: only a detach of
/// `dms:UnpackPending`. Lets the component answer every other detach without a carrier.
pub fn detaches_pending(params: &Value) -> bool {
    params.get("typeName").and_then(Value::as_str) == Some(UNPACK_PENDING)
}

/// `onUnpackDetached`, the hook after `detach` on `dms:Document`, as the carrier `system`: when
/// `dms:UnpackPending` leaves an archive with content that is not frozen and carries neither the
/// work type nor its failure any more, and no `dms:UnpackLog` of its current content stands, the
/// unpacking ended without `finishUnpack`. That is the kernel's `discard` of a failure (it
/// detaches `dms:UnpackPendingFailure` and `dms:UnpackPending` in one order), or a detach by
/// someone with the right to. The hook writes the log of the current content in the same order:
/// tool `unknown`, the parts and bytes of the current content counted, the note `discarded`. So the
/// archive keeps its state, and `checkArchives` takes the order and every later one. `finishUnpack`
/// writes its log before it detaches the work type, and content that is no archive or none at all
/// needs no log: the hook writes nothing there. Answers `{logged}`.
pub fn on_unpack_detached(system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    if !detaches_pending(params) {
        return Ok(json!({ "logged": false }));
    }
    let Some(id) = params.get("id").and_then(Value::as_str) else {
        return Ok(json!({ "logged": false }));
    };
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(json!({ "logged": false })),
        Err(e) => return Err(e),
    };
    if is_frozen(&view) || is_mail(&view) || !is_archive(media_type(&view)) || is_pending(&view) || has_failure(&view) {
        return Ok(json!({ "logged": false }));
    }
    let Some(sha) = content_sha(&view).map(String::from) else {
        return Ok(json!({ "logged": false }));
    };
    if log_sha(&view) == Some(sha.as_str()) {
        return Ok(json!({ "logged": false }));
    }
    let (counted, complete) = crate::unpack::count_parts(system, id, &sha, &[])?;
    let (count, bytes) = (counted.count, counted.bytes);
    let mut notes = vec![json!({ "code": NOTE_DISCARDED })];
    if !complete {
        notes.push(json!({ "code": crate::unpack::NOTE_COUNT_PARTIAL }));
    }
    let mut values = serde_json::Map::new();
    values.insert("sha256".into(), json!(sha));
    values.insert("tool".into(), json!(crate::unpack::UNKNOWN_TOOL));
    values.insert("at".into(), json!(now));
    values.insert("partCount".into(), json!(count));
    values.insert("byteCount".into(), json!(bytes));
    values.insert("notes".into(), json!(notes));
    let op = if has_type(&view, UNPACK_LOG) {
        values.insert("toolVersion".into(), Value::Null);
        values.insert("total".into(), Value::Null);
        json!({ "op": "update", "id": id, "types": { UNPACK_LOG: values } })
    } else {
        crate::declared::attach(id, UNPACK_LOG, Value::Object(values))
    };
    system.order(&json!([op]))?;
    Ok(json!({ "logged": true }))
}
