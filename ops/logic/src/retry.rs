//! Operations `retry {id, what: "render" | "unpack"}` and `sweepRecords {after?}`, for clerks.
//!
//! `retry` starts the work on a document again: it resets the document's record so that the
//! document is back in its work list, and clears what the earlier attempt stored. The caller reads
//! the document and is a clerk in at least one of its rooms ([`is_clerk_in`](crate::is_clerk_in));
//! the rooms are read as the carrier, the question is asked per room as the caller. The same for
//! frozen and other documents; renderers, unpackers and importers have no such right. A document
//! that is gone leaves only its records to delete; that needs the right of `sweepRecords`, and is
//! answered with success and `done: "document_gone"` like the other operations.
//!
//! A renderer or unpacker holding the lock on a record makes `retry` fail with `lock.held` and
//! the module's hint.
//!
//! `sweepRecords` deletes records whose document is gone (left by ways that run no hooks); the
//! caller is a clerk in the module room.

use serde_json::{Value, json};

use crate::parts::{PARTS_PER_CALL, plan_delete_parts};
use crate::records::{
    DONE_NO_CONTENT, done, find_records, heal_gone, new_render_record, new_unpack_record, record_media_type, renderable,
    reset_render_record, reset_unpack_values, unpackable,
};
use crate::view::{all_ends, attribute, has_text, has_type, is_frozen, is_mail, media_type, rooms_of};
use crate::{
    DOCUMENT, END_IMAGES, Host, RENDER_RECORD, RENDITION, TEXT_MD, TEXT_MDPLAIN, UNPACK, UNPACK_RECORD, bad_param, error, error_id,
    is_clerk_in, is_not_found, module_room, opt_str, required, with_hint,
};

/// What `retry` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Render,
    Unpack,
}

/// A checked request of `retry`.
#[derive(Debug, PartialEq, Eq)]
pub enum Retry {
    /// The document is gone: delete its record, answer `done: "document_gone"`.
    Gone { id: String, what: What },
    /// Go on; `rooms` as the carrier read them.
    Proceed { id: String, what: What, rooms: Vec<String> },
}

pub fn check_retry(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Retry, String> {
    let id = required(params, "id", "give the id of the document")?;
    let what = match required(params, "what", "give what to start again: render or unpack")? {
        "render" => What::Render,
        "unpack" => What::Unpack,
        _ => return Err(bad_param("what", "unknown kind of work", "use render or unpack")),
    };
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => {
            let room = module_room(caller)?;
            if !is_clerk_in(caller, &room)? {
                return Err(denied(id));
            }
            return Ok(Retry::Gone { id: id.into(), what });
        }
        Err(e) => return Err(e),
    };
    caller.get(id)?;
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
    Err(denied(id))
}

/// The start of `retry`: the checks, then for a gone document the deletion of its records as
/// `system` and the answer `done` beside the request; without an answer, go on and reset.
pub fn start_retry(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<(Retry, Option<Value>), String> {
    let retry = check_retry(caller, system, params)?;
    let answer = match &retry {
        Retry::Gone { id, .. } => Some(heal_gone(system, id)?),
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

fn denied(id: &str) -> String {
    error(
        "rights.denied",
        "starting the work again needs the profile dms:clerk in a room of the document",
        json!({ "id": id, "hint": "use an account with the profile dms:clerk" }),
    )
}

/// `retry {id, what: "render" | "unpack"} -> {id, kept, more?: true} | {id, done}`: the
/// checks of [`check_retry`], then as the carrier `system`, in one order:
///
/// * `render`: the rendering record is reset
///   ([`reset_render_values`](crate::records::reset_render_values), first, so that the text hook
///   finds it reset), `md` and `mdplain` are ended, the images are deleted; frozen images are kept
///   and counted in `kept` (checked before, never tried). A missing record is created when a tool
///   family handles the media type, else `dms.not_renderable`. A document without content loses
///   its record and is answered `done: "no_content"`; its texts stay.
/// * `unpack`: the parts are deleted within the budget of [`PARTS_PER_CALL`], leaves first, frozen
///   parts kept. While deletable parts remain, the record says `stale` (the unpackers leave it)
///   and the answer `more: true`: call again. Once none remains and none was kept, `md` and
///   `mdplain` of the archive are ended and the record reset; it is back in `needsUnpack`. With
///   frozen parts kept, a new unpacking would meet their paths: the record is closed with
///   `skipped`, note `frozen parts kept: <n>`, and the table of contents stays. A document that
///   is not an archive and has no unpacking record is `dms.not_an_archive`; one that is no archive
///   any more (its content was replaced) loses its record once its leftover parts are cleared,
///   and keeps its texts.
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
        What::Render => retry_render(system, &id, &view),
        What::Unpack => retry_unpack(system, &id, &view),
    }
}

fn retry_render(system: &dyn Host, id: &str, view: &Value) -> Result<Value, String> {
    let media = if is_mail(view) { None } else { record_media_type(view) };
    let records = find_records(system, RENDER_RECORD, id)?;
    // without content there is nothing to render: the record goes, the texts stay
    if !view.get("content").is_some_and(Value::is_object) {
        let ops: Vec<Value> = records.iter().map(|(r, _)| json!({ "op": "delete", "id": r })).collect();
        if !ops.is_empty() {
            system.order(&Value::Array(ops)).map_err(locked)?;
        }
        return Ok(done(id, DONE_NO_CONTENT));
    }
    let mut ops = vec![];
    match records.first() {
        Some((r, rv)) => {
            let m = media
                .clone()
                .or_else(|| attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str).map(String::from))
                .unwrap_or_default();
            ops.push(reset_render_record(r, &m));
        }
        None if renderable(media.as_deref()) => {
            ops.extend(new_render_record("rr", id, media.as_deref().unwrap_or(""), false));
        }
        None => {
            return Err(error(
                "dms.not_renderable",
                "no tool family handles the document's media type",
                json!({ "id": id, "mediaType": media, "hint": "only documents with a media type of the renderers' work lists are rendered" }),
            ));
        }
    }
    for (r, _) in records.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }
    for text in [TEXT_MD, TEXT_MDPLAIN] {
        if has_text(view, text) {
            ops.push(json!({ "op": "text", "id": id, "textType": text, "content": null }));
        }
    }
    let mut kept = 0;
    for image in all_ends(system, id, view, END_IMAGES)? {
        if is_frozen(&system.get(&image)?) {
            kept += 1;
        } else {
            ops.push(json!({ "op": "delete", "id": image }));
        }
    }
    if has_type(view, RENDITION) && !is_frozen(view) {
        ops.push(json!({ "op": "detach", "id": id, "type": RENDITION }));
    }
    system.order(&Value::Array(ops)).map_err(locked)?;
    Ok(json!({ "id": id, "kept": kept }))
}

fn retry_unpack(system: &dyn Host, id: &str, view: &Value) -> Result<Value, String> {
    let records = find_records(system, UNPACK_RECORD, id)?;
    if records.is_empty() && !unpackable(media_type(view)) {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive the module unpacks",
            json!({ "id": id, "mediaType": media_type(view), "hint": "only archives of the unpackers' work list are unpacked" }),
        ));
    }
    let parts = plan_delete_parts(system, id, PARTS_PER_CALL)?;
    let mut ops = parts.ops.clone();
    // a document that is no archive (any more) keeps its texts; once its leftover parts are
    // cleared, its record goes
    if !unpackable(media_type(view)) && !parts.more {
        ops.extend(records.iter().map(|(r, _)| json!({ "op": "delete", "id": r })));
        system.order(&Value::Array(ops)).map_err(locked)?;
        return Ok(json!({ "id": id, "kept": parts.kept }));
    }
    let values = if parts.more {
        json!({ "unpackState": "stale" })
    } else if parts.kept > 0 {
        json!({ "unpackState": null, "unpackOutcome": "skipped", "unpackNote": format!("frozen parts kept: {}", parts.kept) })
    } else {
        for text in [TEXT_MD, TEXT_MDPLAIN] {
            if has_text(view, text) {
                ops.push(json!({ "op": "text", "id": id, "textType": text, "content": null }));
            }
        }
        Value::Object(reset_unpack_values(None))
    };
    match records.first() {
        Some((r, _)) => ops.insert(0, json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: values } })),
        None => {
            let mut new = new_unpack_record("ur", id, None);
            if let (Some(create), Some(v)) = (new[0]["types"][UNPACK_RECORD].as_object_mut(), values.as_object()) {
                for (k, x) in v.iter().filter(|(_, x)| !x.is_null()) {
                    create.insert(k.clone(), x.clone());
                }
            }
            ops.splice(0..0, new);
        }
    }
    for (r, _) in records.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }
    // what earlier versions attached to the archive
    if !is_frozen(view) {
        if has_type(view, UNPACK) {
            ops.push(json!({ "op": "detach", "id": id, "type": UNPACK }));
        }
        if attribute(view, DOCUMENT, "unpackState").is_some() {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": null } } }));
        }
    }
    system.order(&Value::Array(ops)).map_err(locked)?;
    let mut out = json!({ "id": id, "kept": parts.kept });
    if parts.more {
        out["more"] = json!(true);
    }
    Ok(out)
}

/// A held lock on a record or on the document, with the module's hint.
fn locked(e: String) -> String {
    with_hint(e, "lock.held", crate::gone::HINT_LOCKED)
}

/// Records deleted at most per call of `sweepRecords`, and records looked at per page.
pub const SWEEP_PER_CALL: usize = 50;

/// `sweepRecords {after?} -> {deleted, next?}`: deletes records whose document is gone, as the
/// carrier `system`, for a clerk in the module room ([`check_sweep`]). One page of at most
/// [`SWEEP_PER_CALL`] records per call, first of `dms:RenderRecord`, then of `dms:UnpackRecord`;
/// `next` is the cursor for the next call (`render:<id>`, `unpack:<id>`, or `unpack:` to start
/// that kind), absent at the end. A record is deleted only when its document cannot be read by
/// the carrier (`object.not_found`). The records are found by a query for an empty end
/// `document`; a kernel that does not take that query is served by going through all records
/// page by page.
pub fn sweep_records(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let after = check_sweep(caller, params)?;
    let (kind, cursor) = match after.as_deref().map(|a| a.split_once(':')) {
        None => (0, None),
        Some(Some(("render", c))) => (0, Some(c.to_string()).filter(|c| !c.is_empty())),
        Some(Some(("unpack", c))) => (1, Some(c.to_string()).filter(|c| !c.is_empty())),
        Some(_) => {
            return Err(bad_param(
                "after",
                "not a cursor of this operation",
                "pass next of the previous answer unchanged, or leave after out",
            ));
        }
    };
    let (type_, name) = [(RENDER_RECORD, "render"), (UNPACK_RECORD, "unpack")][kind];
    let page = sweep_page(system, type_, cursor.as_deref())?;
    let mut ops = vec![];
    for (record, document) in &page.records {
        let gone = match document {
            None => true,
            Some(d) => match system.get(d) {
                Ok(_) => false,
                Err(e) if is_not_found(&e) => true,
                Err(e) => return Err(e),
            },
        };
        if gone {
            ops.push(json!({ "op": "delete", "id": record }));
        }
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops.clone())).map_err(locked)?;
    }
    let next = match (&page.next, kind) {
        (Some(n), _) => Some(format!("{name}:{n}")),
        (None, 0) => Some("unpack:".to_string()),
        (None, _) => None,
    };
    let mut out = json!({ "deleted": ops.len() });
    if let Some(n) = next {
        out["next"] = json!(n);
    }
    Ok(out)
}

/// One page of records to look at: `(record, documentId)`, and the id to go on after.
pub struct SweepPage {
    pub records: Vec<(String, Option<String>)>,
    pub next: Option<String>,
}

/// The records of `type_` without document, after `after`: the query for an empty end
/// `document`; if the kernel refuses that filter, every record by `documentId`.
pub fn sweep_page(system: &dyn Host, type_: &str, after: Option<&str>) -> Result<SweepPage, String> {
    match query_page(system, type_, "document.empty()", after) {
        Ok(p) => Ok(p),
        Err(e)
            if matches!(
                error_id(&e).as_deref(),
                Some("path.bad_filter" | "query.path_not_allowed" | "filter.bad")
            ) =>
        {
            query_page(system, type_, "documentId.exists()", after)
        }
        Err(e) => Err(e),
    }
}

fn query_page(system: &dyn Host, type_: &str, filter: &str, after: Option<&str>) -> Result<SweepPage, String> {
    let mut q = json!({ "where": filter, "limit": SWEEP_PER_CALL });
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
            Some((id.to_string(), doc))
        })
        .collect();
    let next = page.get("next").and_then(Value::as_str).map(String::from);
    Ok(SweepPage { records, next })
}
