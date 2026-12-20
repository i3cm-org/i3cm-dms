//! Operations `retry {id, what: "render" | "unpack"}`, `dismiss {id, what, note?}` and
//! `sweepRecords {after?, skip?}`, for clerks.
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
//! `dismiss` accepts a rendering or unpacking given up without trying again: the record is closed
//! as `skipped`, its task comes off, and the document stays as it is. Same callers as `retry`.
//!
//! `sweepRecords` deletes records whose document is gone and loose images and parts whose whole
//! is gone (left by ways that run no hooks), links records back to their document and settles
//! documents with the mark of new content, one write per call; the caller is a clerk in the
//! module room. The module's schedule runs the same steps on its own
//! ([`sweep_schedule`](crate::schedule::sweep_schedule)).

use serde_json::{Value, json};

use crate::loose::{LOOSE_OF, check_binding, is_carriers, is_loose_of, loose_of};
use crate::parts::{PARTS_PER_CALL, plan_delete_parts};
use crate::records::{
    DONE_NO_CONTENT, done, find_records, heal_gone, new_render_record, new_unpack_record, record_media_type, renderable,
    reset_render_record, reset_unpack_values, unpackable,
};
use crate::view::{all_ends, attribute, has_type, is_frozen, is_mail, listed, media_type, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER_OF, END_IMAGES, END_LOOSE_IMAGES, END_OF, Host, IMAGE, RENDER_RECORD, RENDITION, UNPACK, UNPACK_RECORD,
    bad_param, error, error_id, is_clerk_in, is_not_found, module_room, opt_str, required, with_hint,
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
            if !is_clerk_in(caller, &room)? && !is_responsible_for(caller, system, id, what)? {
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
    // the role is recognised on the record: without one, say so rather than "denied" (the caller
    // reads the document)
    if crate::records::find_record_ids(system, record_type(what), id)?.is_empty() {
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

/// Whether the caller holds the role responsible for the preparation of document `id`: it may
/// read the earlier versions of the document's record of that kind (`history@dms:RenderRecord`
/// or `history@dms:UnpackRecord`, which only `dms:preparationResponsible` and administrators
/// hold; renderers and unpackers read and write records but have no `history`). A document
/// without such a record gives false: then only a clerk starts it again.
pub fn is_responsible_for(caller: &dyn Host, system: &dyn Host, id: &str, what: What) -> Result<bool, String> {
    let type_ = record_type(what);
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

/// The record type of a kind of work.
fn record_type(what: What) -> &'static str {
    match what {
        What::Render => RENDER_RECORD,
        What::Unpack => UNPACK_RECORD,
    }
}

/// The document has no record of that kind of work (`dms.no_record`, 404): nothing was started or
/// given up there; a clerk in a room of the document starts it with `retry`.
fn no_record(id: &str, what: What) -> String {
    let (what, label) = match what {
        What::Render => ("render", "rendering"),
        What::Unpack => ("unpack", "unpacking"),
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

/// `retry {id, what: "render" | "unpack"} -> {id, kept, more?: true} | {id, done}`: the
/// checks of [`check_retry`], then as the carrier `system`, in one order:
///
/// * `render`: the rendering record is reset
///   ([`reset_render_values`](crate::records::reset_render_values), first, so that the text hook
///   finds it reset), `md` and `mdplain` are ended, the images are deleted, at a frozen document
///   also its loose images; frozen images are kept and counted in `kept` (checked before, never
///   tried). A missing record is created when a tool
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
    for (r, _) in records.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }
    ops.extend(crate::mdplain::end_md_texts(id, view));
    let mut kept = 0;
    let parts = all_ends(system, id, view, END_IMAGES)?;
    let loose = all_ends(system, id, view, END_LOOSE_IMAGES)?;
    let me = if loose.is_empty() { String::new() } else { system.me()? };
    let n = parts.len();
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
        } else {
            ops.push(json!({ "op": "delete", "id": image }));
        }
    }
    if has_type(view, RENDITION) && !is_frozen(view) {
        ops.push(json!({ "op": "detach", "id": id, "type": RENDITION }));
    }
    system.order(&Value::Array(ops)).map_err(locked)?;
    // the record is on the current content now: new content it had not caught up with is settled
    let caught: Vec<&str> = records.first().map(|(r, _)| r.as_str()).into_iter().collect();
    crate::records::settle(system, id, &caught).map_err(locked)?;
    // starting again ends the task of a rendering given up: from a fresh read after the reset and
    // the hooks it ran (ending `md` runs the hook on `md`)
    let mut out = json!({ "id": id, "kept": kept });
    if let Some((r, _)) = records.first() {
        crate::task::answer(&mut out, crate::task::sync(system, crate::task::Kind::Render, r)?);
    }
    Ok(out)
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
        crate::records::settle(system, id, &[]).map_err(locked)?;
        return Ok(json!({ "id": id, "kept": parts.kept }));
    }
    let values = if parts.more {
        json!({ "unpackState": "stale" })
    } else if parts.kept > 0 {
        json!({ "unpackState": null, "unpackOutcome": "skipped", "unpackNote": format!("frozen parts kept: {}", parts.kept),
                "dismissed": null })
    } else {
        ops.extend(crate::mdplain::end_md_texts(id, view));
        Value::Object(reset_unpack_values(None, crate::view::content_sha(view)))
    };
    match records.first() {
        Some((r, _)) => ops.insert(0, json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: values } })),
        None => {
            let mut new = new_unpack_record(id, None, crate::view::content_sha(view));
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
    // the record is on the current content once the leftover parts are cleared
    if !parts.more {
        let caught: Vec<&str> = records.first().map(|(r, _)| r.as_str()).into_iter().collect();
        crate::records::settle(system, id, &caught).map_err(locked)?;
    }
    let mut out = json!({ "id": id, "kept": parts.kept });
    // starting again ends the task of an unpacking given up, from a fresh read
    if let Some((r, _)) = records.first() {
        crate::task::answer(&mut out, crate::task::sync(system, crate::task::Kind::Unpack, r)?);
    }
    if parts.more {
        out["more"] = json!(true);
    }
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
        What::Unpack => (UNPACK_RECORD, crate::task::Kind::Unpack, "unpackOutcome", "unpackNote", "unpacking"),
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

/// A held lock on a record or on the document, with the module's hint.
fn locked(e: String) -> String {
    with_hint(e, "lock.held", crate::gone::HINT_LOCKED)
}

/// Objects looked at per page of `sweepRecords` (records, loose images, loose parts).
pub const SWEEP_PER_CALL: usize = 50;
/// Marked documents looked at per page of the part `pending`: each one costs a read of its
/// records, so its pages are smaller.
pub const SWEEP_PENDING_PAGE: usize = 10;

/// What `sweepRecords` goes through, in this order, with the name in its cursor.
const SWEEP_KINDS: [(&str, &str); 5] = [
    (RENDER_RECORD, "render"),
    (UNPACK_RECORD, "unpack"),
    (IMAGE, "image"),
    (DOCUMENT, "part"),
    (DOCUMENT, "pending"),
];

/// The named filter of the documents with the mark of new content (the upgrade's step of the
/// same name uses it as well).
pub const PENDING_FILTER: &str = "@dms:upgradeContentPending";

/// What one step of the sweep did ([`sweep_step`]).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SweepStep {
    pub deleted: u64,
    pub kept: u64,
    pub staled: u64,
    pub reset: u64,
    pub cleared: u64,
    pub relinked: u64,
    /// The items passed over (`skip`), by their ids.
    pub skipped: Vec<String>,
    /// Whether the step wrote (at most one item).
    pub wrote: bool,
    /// [`StepHow::Peek`]: an item on the page needs a write (by its id); `next` is then the
    /// cursor the step began at, so that the page is looked at again.
    pub found: Option<String>,
    /// The kernel did not take the query for an empty end `document`: every record was looked at.
    pub full_scan: bool,
    /// The cursor for the next step; `None` at the end of a pass.
    pub next: Option<String>,
}

impl SweepStep {
    /// Adds the counts of `other` to these.
    pub fn add(&mut self, other: &SweepStep) {
        self.deleted += other.deleted;
        self.kept += other.kept;
        self.staled += other.staled;
        self.reset += other.reset;
        self.cleared += other.cleared;
        self.relinked += other.relinked;
        self.full_scan |= other.full_scan;
    }

    /// The counts as an answer (only those above zero).
    pub fn counts(&self) -> Value {
        let mut out = json!({ "deleted": self.deleted });
        for (k, v) in [
            ("kept", self.kept),
            ("staled", self.staled),
            ("reset", self.reset),
            ("marksCleared", self.cleared),
            ("relinked", self.relinked),
        ] {
            if v > 0 {
                out[k] = json!(v);
            }
        }
        if self.full_scan {
            out["fullScan"] = json!(true);
        }
        out
    }
}

/// What a step of the sweep does with the first item that needs a write ([`sweep_step`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepHow {
    Write,
    /// Pass over the first item that needs a write (or whose read fails).
    Skip,
    /// Pass over every item of the page that needs a write (or whose read fails).
    SkipPage,
    Peek,
}

/// Why a step of the sweep failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SweepError {
    /// Its one write was refused (a lock someone holds, a newer version, ...): `id` the item,
    /// `past` the cursor past it.
    Write { error: String, id: String, past: String },
    /// Anything else (a bad cursor, a failed read).
    Other(String),
}

impl From<String> for SweepError {
    fn from(e: String) -> Self {
        SweepError::Other(e)
    }
}

/// `sweepRecords {after?, skip?} -> {deleted, kept?, staled?, reset?, marksCleared?, relinked?,
/// skipped?, fullScan?, next?}`: one step of the sweep ([`sweep_step`]) as the carrier `system`,
/// for a clerk in the module room ([`check_sweep`]). Each call writes at most one item: a refused
/// order fails the whole call (the kernel has no savepoints), so a lock someone holds fails only
/// the call that meets it, with `dms.sweep_locked` and the cursor past the item in `next`.
/// `skip: true` passes over the first item after `after` that needs a write, writes nothing,
/// names it in `skipped` and goes on after it: for a caller that met a lock on it often enough;
/// the item comes back in the next full pass. The module's schedule `sweepSchedule` goes the same
/// way on its own ([`sweep_schedule`](crate::schedule::sweep_schedule)).
pub fn sweep_records(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let after = check_sweep(caller, params)?;
    let skip = match params.get("skip") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                "skip",
                "expected true or false",
                "pass skip: true to pass over the first item that needs a write",
            ));
        }
    };
    let how = if skip { StepHow::Skip } else { StepHow::Write };
    let step = match sweep_step(system, after.as_deref(), how, false) {
        Ok(s) => s,
        Err(SweepError::Other(e)) => return Err(e),
        Err(SweepError::Write { error, id, past }) => return Err(sweep_locked(error, &id, &past)),
    };
    let mut out = step.counts();
    if let Some(s) = step.skipped.first() {
        out["skipped"] = json!(s);
    }
    if let Some(n) = &step.next {
        out["next"] = json!(n);
    }
    Ok(out)
}

/// One step of the sweep from the cursor `after` (`render:<id>`, `unpack:<id>`, `image:<id>`,
/// `part:<id>`, `pending:<id>`, or a name with nothing after the colon to start that part; none
/// to start a pass): it looks at one page of one part and writes at most one item, as the carrier
/// `system`; `next` goes on after the item written (or passed over), else after the page, and is
/// `None` at the end of the pass. The parts, in this order:
///
/// * `render`, `unpack`: records whose document is gone (the carrier cannot read it,
///   `object.not_found`) are deleted. A record whose end `document` was ended while its document
///   is there gets the link back (`relinked`), unless the document has another record of the kind:
///   the work lists read the document's mark of new content through that end only. The records
///   are found by a query for an empty end `document`; a kernel that does not take that query is
///   served by going through all records page by page (`fullScan`).
/// * `image`, `part`: a loose object is deleted only by its own mark: `looseOf` set, created by
///   the carrier, its end at the whole (`of`, `containerOf`) empty, and the whole named by
///   `looseOf` gone for the carrier. An image or document without `looseOf`, or not created by the
///   carrier, is never touched, whatever it lacks. A frozen loose object whose whole is gone stays
///   and is counted in `kept`.
/// * `pending`: documents with the mark `contentPending` (found by the named filter
///   [`PENDING_FILTER`]) are settled
///   ([`settle_ops`](crate::records::settle_ops)), [`SWEEP_PENDING_PAGE`] per page: records of a
///   kind the current media type no longer has are deleted (an unpacking record whose archive has
///   parts is set `stale` instead), a rendering record that claims an `md` the document no longer
///   has is reset (`reset`), and the mark is emptied once no record is left on earlier content
///   (`marksCleared`).
///
/// `how`: [`StepHow::Write`] writes the first item that needs a write; [`StepHow::Skip`] passes it
/// over instead (`skipped`) and the step ends there without writing; [`StepHow::SkipPage`] passes
/// over every such item of the page and goes on after the page; [`StepHow::Peek`] writes nothing
/// either, names the item in `found` and leaves the cursor where the step began. In both ways of
/// passing over, an item whose read fails (other than not found) is passed over like one that
/// needs a write, so that it stops no sweep; with `pass_failing_reads` (the schedule) such an item
/// is passed over and named in `skipped` in every way.
pub fn sweep_step(system: &dyn Host, after: Option<&str>, how: StepHow, pass_failing_reads: bool) -> Result<SweepStep, SweepError> {
    let (kind, cursor) = match after.map(|a| a.split_once(':')) {
        None => (0, None),
        Some(Some((name, c))) => match SWEEP_KINDS.iter().position(|(_, n)| *n == name) {
            Some(k) => (k, Some(c.to_string()).filter(|c| !c.is_empty())),
            None => return Err(bad_cursor().into()),
        },
        Some(None) => return Err(bad_cursor().into()),
    };
    let (type_, name) = SWEEP_KINDS[kind];
    let mut step = SweepStep::default();
    let skipping = matches!(how, StepHow::Skip | StepHow::SkipPage);
    let pass_failing_reads = pass_failing_reads || skipping;
    // the items of the page in order, each with what it needs: `Ok(None)` nothing, `Ok(Some(..))`
    // a write (operations, what it counts), `Err` a read that failed
    let page = match name {
        "pending" => query_page(
            system,
            DOCUMENT,
            // the named filter of the catalog, `contentPending.exists()`
            PENDING_FILTER,
            cursor.as_deref(),
            SWEEP_PENDING_PAGE,
        )?,
        _ if kind < 2 => sweep_page(system, type_, cursor.as_deref())?,
        _ => {
            let end = if type_ == IMAGE { END_OF } else { END_CONTAINER_OF };
            loose_page(system, type_, end, cursor.as_deref())?
        }
    };
    if kind < 2 {
        step.full_scan = !page.unlinked;
    }
    let me = if kind >= 2 && name != "pending" { Some(system.me()?) } else { None };
    let need = |item: &(String, Option<String>, bool), kept: &mut u64| -> Result<Option<(Value, SweepStep)>, String> {
        let (id, document, linked) = item;
        if name == "pending" {
            let (o, done) = crate::records::settle_ops(system, id, &[])?;
            if o.is_empty() {
                return Ok(None);
            }
            let counts = SweepStep {
                deleted: o.iter().filter(|x| x["op"] == "delete").count() as u64,
                staled: done.staled,
                reset: done.reset,
                cleared: u64::from(done.cleared),
                ..Default::default()
            };
            return Ok(Some((crate::records::settle_order(o, &[(id.as_str(), &done)]), counts)));
        }
        if kind < 2 {
            let orphan = match document {
                None => true,
                Some(d) => gone(system, d)?,
            };
            if orphan {
                return Ok(Some((
                    json!([{ "op": "delete", "id": id }]),
                    SweepStep {
                        deleted: 1,
                        ..Default::default()
                    },
                )));
            }
            if let (Some(d), false) = (document, *linked) {
                // a record whose end `document` was ended while its document is there: the work
                // lists read the document's mark of new content only through that end, so it gets
                // the link back, unless the document has another record of the kind
                let other = crate::records::find_records(system, type_, d)?.iter().any(|(r, _)| r != id);
                if !other {
                    let op = json!([{ "op": "link", "reference": format!("{type_}.document"), "from": id, "to": d }]);
                    return Ok(Some((
                        op,
                        SweepStep {
                            relinked: 1,
                            ..Default::default()
                        },
                    )));
                }
            }
            return Ok(None);
        }
        let end = if type_ == IMAGE { END_OF } else { END_CONTAINER_OF };
        let view = match system.get(id) {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => return Ok(None),
            Err(e) => return Err(e),
        };
        // only by the module's own mark, never by a missing binding alone
        let Some(whole) = loose_of(&view).filter(|_| me.as_deref().is_some_and(|m| is_carriers(&view, m))) else {
            return Ok(None);
        };
        if !listed(&view, end).is_empty() || !gone(system, whole)? {
            return Ok(None);
        }
        if is_frozen(&view) {
            *kept += 1;
            return Ok(None);
        }
        Ok(Some((
            json!([{ "op": "delete", "id": id }]),
            SweepStep {
                deleted: 1,
                ..Default::default()
            },
        )))
    };
    // the one write of the step: `(item, operations, what it counts)`
    let mut write: Option<(String, Value, SweepStep)> = None;
    for item in &page.records {
        let needed = match need(item, &mut step.kept) {
            Ok(n) => n,
            // passing over: a read that keeps failing on this item stops no sweep
            Err(_) if skipping => Some((Value::Null, SweepStep::default())),
            Err(_) if pass_failing_reads => {
                step.skipped.push(item.0.clone());
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let Some((order, counts)) = needed else { continue };
        if how == StepHow::SkipPage {
            step.skipped.push(item.0.clone());
            continue;
        }
        write = Some((item.0.clone(), order, counts));
        break;
    }
    if let (StepHow::Peek, Some((item, _, _))) = (how, &write) {
        step.found = Some(item.clone());
        step.next = Some(after.map_or_else(|| format!("{name}:"), String::from));
        return Ok(step);
    }
    let next = match &write {
        Some((item, _, _)) => Some(item.clone()),
        None => page.next,
    };
    step.next = match next {
        Some(n) => Some(format!("{name}:{n}")),
        None => SWEEP_KINDS.get(kind + 1).map(|(_, n)| format!("{n}:")),
    };
    if let Some((item, order, counts)) = write {
        if how == StepHow::Skip {
            step.skipped.push(item);
        } else {
            system.order(&order).map_err(|e| SweepError::Write {
                error: e,
                id: item.clone(),
                past: format!("{name}:{item}"),
            })?;
            step.add(&counts);
            step.wrote = true;
        }
    }
    Ok(step)
}

/// A refused write of `sweepRecords`: the call fails (the kernel has no savepoints). A lock
/// someone holds answers `dms.sweep_locked` rather than the kernel's `lock.held`, whose answer the
/// kernel would put back in place of the module's: only an error of the module's own keeps `next`,
/// the cursor past the item, for a caller that has tried it often enough. The next full pass
/// visits the item again. Other errors stay as they are.
fn sweep_locked(e: String, id: &str, past: &str) -> String {
    if crate::error_id(&e).as_deref() != Some("lock.held") {
        return e;
    }
    let lock = serde_json::from_str::<Value>(&e)
        .ok()
        .and_then(|v| v.get("params").cloned())
        .unwrap_or(Value::Null);
    error(
        "dms.sweep_locked",
        "an object the sweep would write is locked; nothing of this call was written",
        json!({ "id": id, "skipped": id, "next": past, "lock": lock,
            "hint": "call again with the same after once the lock is gone; after about three tries go on with next (or call with skip: true): the object comes back in the next full pass" }),
    )
}

/// Whether `cursor` is one [`sweep_step`] takes (a part's name, a colon, an id or nothing).
pub fn valid_cursor(cursor: &str) -> bool {
    cursor
        .split_once(':')
        .is_some_and(|(name, _)| SWEEP_KINDS.iter().any(|(_, n)| *n == name))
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
    match query_page(
        system,
        type_,
        &format!("{LOOSE_OF}.exists() and {end}.empty()"),
        after,
        SWEEP_PER_CALL,
    ) {
        Ok(p) => Ok(p),
        Err(e) if refused_filter(&e) => query_page(system, type_, &format!("{LOOSE_OF}.exists()"), after, SWEEP_PER_CALL),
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
    match query_page(system, type_, "document.empty()", after, SWEEP_PER_CALL) {
        Ok(p) => Ok(SweepPage {
            unlinked: true,
            records: p.records.into_iter().map(|(r, d, _)| (r, d, false)).collect(),
            next: p.next,
        }),
        Err(e) if refused_filter(&e) => query_page(system, type_, "documentId.exists()", after, SWEEP_PER_CALL),
        Err(e) => Err(e),
    }
}

fn query_page(system: &dyn Host, type_: &str, filter: &str, after: Option<&str>, limit: usize) -> Result<SweepPage, String> {
    let mut q = json!({ "where": filter, "limit": limit });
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
