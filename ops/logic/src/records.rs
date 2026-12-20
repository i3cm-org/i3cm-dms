//! Records of rendering and unpacking as objects of their own (`dms:RenderRecord`,
//! `dms:UnpackRecord` in the work room), found by `documentId`.
//!
//! A record carries copies of its document (`hasMd`, `mediaType`) that can drift apart from it
//! (redacting and restoring run no hooks). An operation goes in three steps:
//!
//! 1. **read** as the carrier ([`read_record_state`]): records, document, copies; writes nothing;
//! 2. **guard** in the caller's identity ([`guard`]): read right on the document (unless it is
//!    gone), write right on the record and the right `derive` on the document (writing its
//!    derived texts, also when it is frozen); nothing is written for a caller who fails it;
//! 3. **decide** per operation ([`render_start`], [`unpack_start`], [`retry_start`]) and, when the
//!    work turns out to be done, **heal** as the carrier ([`heal`]) and answer with success and a
//!    marker `done`. An error would take back the whole order, the correction too (no savepoints).
//!
//! | situation | heals | answer |
//! |---|---|---|
//! | the document is gone | deletes its records of both kinds | `{"id", "done": "document_gone"}` |
//! | `md` is there, the record said `hasMd = false` | corrects the copies | `{"id", "done": "md_present"}` |
//! | `render`, `retry`: the document has no content any more | deletes its rendering record | `{"id", "done": "no_content"}` |
//! | `addParts`, `finishUnpack`: the archive has no content any more | deletes its unpacking record | `{"id", "done": "no_content"}` |
//!
//! [`reset_render_values`] and [`reset_unpack_values`] put a record back to "not tried yet"; the
//! hooks and `retry` share them, so that every way of starting again clears the same fields.

use serde_json::{Map, Value, json};

use crate::docling::{Queue, docling_after};
use crate::render::FAMILIES;
use crate::unpack::is_archive;
use crate::view::{attribute, has_text, is_frozen, media_type};
use crate::{
    Host, LINK_RENDER_RECORD, LINK_UNPACK_RECORD, RENDER_RECORD, TEXT_MD, UNPACK_RECORD, WORK_ROOM, error, is_not_found,
    normalize_media_type, quote,
};

pub const DONE_NO_CONTENT: &str = "no_content";
pub const DONE_DOCUMENT_GONE: &str = "document_gone";
pub const DONE_MD_PRESENT: &str = "md_present";
/// Answered by versions before the loose form for a frozen archive; no operation answers it now.
pub const DONE_FROZEN_ARCHIVE: &str = "frozen_archive";

/// `unpackNote` of a record that versions before the loose form closed because its archive was
/// frozen; `retry` (`what: "unpack"`) unpacks such an archive into loose parts.
pub const NOTE_FROZEN: &str = "frozen";

/// The answer of an operation whose work is done: nothing stored, the matter settled.
pub fn done(id: &str, marker: &str) -> Value {
    json!({ "id": id, "done": marker })
}

/// The media type as records copy it: lower case, without parameters.
pub fn record_media_type(document: &Value) -> Option<String> {
    media_type(document).map(normalize_media_type).filter(|m| !m.is_empty())
}

/// The records of `type_` for document `id`, each with its view, as `system` reads them, ordered by
/// id. There should be one at most; until the record types carry a uniqueness constraint on
/// `documentId`, a second one is possible and is deleted by [`heal`] or [`drop_extra_records`].
pub fn find_records(system: &dyn Host, type_: &str, id: &str) -> Result<Vec<(String, Value)>, String> {
    find_record_ids(system, type_, id)?
        .into_iter()
        .map(|r| system.get(&r).map(|v| (r, v)))
        .collect()
}

/// The ids of the records of `type_` for document `id`, ordered by id (a query with the filter
/// expression `documentId = '<id>'`, first page; there are never more than a few).
pub fn find_record_ids(system: &dyn Host, type_: &str, id: &str) -> Result<Vec<String>, String> {
    let found = system.query(
        type_,
        &json!({ "where": format!("documentId = {}", quote(id)), "limit": RECORDS_PER_DOCUMENT }),
    )?;
    let mut ids: Vec<String> = found
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// The objects of `type_` whose indexed `objectId` is `id` (the failure marks of `upgradeStock`),
/// at most [`RECORDS_PER_DOCUMENT`].
pub fn find_marks(system: &dyn Host, type_: &str, id: &str) -> Result<Vec<String>, String> {
    let found = system.query(
        type_,
        &json!({ "where": format!("objectId = {}", quote(id)), "limit": RECORDS_PER_DOCUMENT }),
    )?;
    Ok(found
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
        .collect())
}

/// Records of one kind read per document; more than one is a leftover that is deleted.
const RECORDS_PER_DOCUMENT: u32 = 20;

/// Whether a tool family handles the media type: the document gets a rendering record.
pub fn renderable(media: Option<&str>) -> bool {
    let Some(m) = media.map(normalize_media_type) else {
        return false;
    };
    FAMILIES.iter().any(|(_, types)| types.iter().any(|t| t.eq_ignore_ascii_case(&m)))
}

/// The values of a rendering record that was not tried yet: every field of an attempt empty (also
/// those of docling after an earlier stage and the backlog mark), `mdTries = 0`, `hasMd = false`,
/// `mediaType` as given. A document reset so runs like a new one.
pub fn reset_render_values(media: &str, input: Option<&str>) -> Map<String, Value> {
    let mut v = Map::new();
    for f in [
        "mdStage",
        "mdOutcome",
        "mdTriedAt",
        "mdTool",
        "mdToolVersion",
        "mdPages",
        "mdChars",
        "mdTables",
        "mdNote",
        "imagesPending",
        "doclingOutcome",
        "doclingTries",
        "doclingBacklog",
        "doclingNote",
        "dismissed",
    ] {
        v.insert(f.into(), Value::Null);
    }
    v.insert("mdTries".into(), json!(0));
    v.insert("hasMd".into(), json!(false));
    v.insert("mediaType".into(), json!(media));
    v.insert("inputSha256".into(), input.map_or(Value::Null, |s| json!(s)));
    v
}

/// The update that resets the rendering record `record` ([`reset_render_values`]).
pub fn reset_render_record(record: &str, media: &str, input: Option<&str>) -> Value {
    json!({ "op": "update", "id": record, "types": { RENDER_RECORD: reset_render_values(media, input) } })
}

/// The values of an unpacking record that was not tried yet, with `unpackState` as given (`None`,
/// `waiting`, `stale`).
pub fn reset_unpack_values(state: Option<&str>, input: Option<&str>) -> Map<String, Value> {
    let mut v = Map::new();
    for f in [
        "unpackOutcome",
        "unpackTreeParts",
        "unpackTreeBytes",
        "unpackTriedAt",
        "unpackTool",
        "unpackToolVersion",
        "unpackTotal",
        "unpackNote",
        "dismissed",
    ] {
        v.insert(f.into(), Value::Null);
    }
    v.insert("unpackState".into(), state.map_or(Value::Null, |s| json!(s)));
    v.insert("unpackParts".into(), json!(0));
    v.insert("unpackBytes".into(), json!(0));
    v.insert("unpackTries".into(), json!(0));
    v.insert("inputSha256".into(), input.map_or(Value::Null, |s| json!(s)));
    v
}

/// The local name of a new rendering record of document `id`. All orders and hooks of one call
/// share one namespace of local names, so each names its document; a call creates at most one
/// rendering record per document.
pub fn render_ref(id: &str) -> String {
    format!("dms-rr-{id}")
}

/// The local name of a new unpacking record of document `id` (see [`render_ref`]).
pub fn unpack_ref(id: &str) -> String {
    format!("dms-ur-{id}")
}

/// The operations that create a rendering record for document `id` in the work room, linked to
/// it, named [`render_ref`] in the order.
pub fn new_render_record(id: &str, media: &str, has_md: bool, input: Option<&str>) -> Vec<Value> {
    let local = render_ref(id);
    let mut values = Map::new();
    if let Some(s) = input {
        values.insert("inputSha256".into(), json!(s));
    }
    values.insert("documentId".into(), json!(id));
    values.insert("mediaType".into(), json!(media));
    values.insert("hasMd".into(), json!(has_md));
    values.insert("mdTries".into(), json!(0));
    vec![
        json!({ "op": "create", "ref": local, "room": WORK_ROOM, "types": { RENDER_RECORD: values } }),
        json!({ "op": "link", "reference": LINK_RENDER_RECORD, "from": local, "to": id }),
    ]
}

/// The operations that create an unpacking record for archive `id` in the work room, linked to
/// it, with `unpackState` as given, named [`unpack_ref`] in the order.
pub fn new_unpack_record(id: &str, state: Option<&str>, input: Option<&str>) -> Vec<Value> {
    let local = unpack_ref(id);
    let mut values = Map::new();
    if let Some(s) = input {
        values.insert("inputSha256".into(), json!(s));
    }
    values.insert("documentId".into(), json!(id));
    if let Some(s) = state {
        values.insert("unpackState".into(), json!(s));
    }
    values.insert("unpackParts".into(), json!(0));
    values.insert("unpackBytes".into(), json!(0));
    values.insert("unpackTries".into(), json!(0));
    vec![
        json!({ "op": "create", "ref": local, "room": WORK_ROOM, "types": { UNPACK_RECORD: values } }),
        json!({ "op": "link", "reference": LINK_UNPACK_RECORD, "from": local, "to": id }),
    ]
}

/// Whether the document is an archive the unpackers take: it gets an unpacking record.
pub fn unpackable(media: Option<&str>) -> bool {
    is_archive(media)
}

/// What the carrier read about a document and its record of one kind; written nothing.
#[derive(Debug)]
pub struct RecordState {
    /// The id of the document.
    pub id: String,
    /// The record type read.
    pub type_: &'static str,
    /// The records found, the one kept first.
    pub records: Vec<(String, Value)>,
    /// The document; `None` when it is gone (`object.not_found` for the carrier).
    pub document: Option<Value>,
}

impl RecordState {
    /// The record kept, with its view.
    pub fn record(&self) -> Option<&(String, Value)> {
        self.records.first()
    }
    /// The version of the kept record as read.
    pub fn version(&self) -> Option<Value> {
        self.record()?.1.get("_version").filter(|v| !v.is_null()).cloned()
    }
    pub fn gone(&self) -> bool {
        self.document.is_none()
    }
    /// Whether the document has `md`.
    pub fn has_md(&self) -> bool {
        self.document.as_ref().is_some_and(|d| has_text(d, TEXT_MD))
    }
    /// What the record says about `md` (`hasMd`).
    pub fn said_md(&self) -> Option<bool> {
        self.attribute("hasMd").and_then(Value::as_bool)
    }
    pub fn frozen(&self) -> bool {
        self.document.as_ref().is_some_and(is_frozen)
    }
    /// An attribute of the kept record.
    pub fn attribute(&self, name: &str) -> Option<&Value> {
        attribute(&self.record()?.1, self.type_, name)
    }
    /// Whether docling after an earlier stage is due for the kept rendering record
    /// ([`docling_after`]), read with its copies corrected from the document.
    pub fn docling_after(&self) -> Option<Queue> {
        if self.type_ != RENDER_RECORD {
            return None;
        }
        let copies = self.copies();
        docling_after(|name| copies.get(name).or_else(|| self.attribute(name)))
    }
    /// The copies of a rendering record that differ from the document (`hasMd`, `mediaType`), with
    /// the values of the document; empty for unpacking records and in-step copies.
    pub fn copies(&self) -> Map<String, Value> {
        let mut copies = Map::new();
        let (Some(_), Some(document)) = (self.record(), &self.document) else {
            return copies;
        };
        if self.type_ != RENDER_RECORD {
            return copies;
        }
        let md = self.has_md();
        if self.said_md() != Some(md) {
            copies.insert("hasMd".into(), json!(md));
        }
        if let Some(m) = record_media_type(document)
            && self.attribute("mediaType").and_then(Value::as_str) != Some(m.as_str())
        {
            copies.insert("mediaType".into(), json!(m));
        }
        copies
    }
    /// Brings the task of the kept record in step from a fresh read, in an order of its own
    /// ([`crate::task::sync`]); call it after the last order that changed the record. Nothing to do
    /// without a record.
    pub fn sync_task(&self, system: &dyn Host) -> Result<crate::task::Outcome, String> {
        let Some((record, _)) = self.record() else {
            return Ok(crate::task::Outcome::None);
        };
        let kind = if self.type_ == RENDER_RECORD {
            crate::task::Kind::Render
        } else {
            crate::task::Kind::Unpack
        };
        crate::task::sync(system, kind, record)
    }
    /// The first write of `render`, `addParts` and `finishUnpack`: one update of the kept record with
    /// the corrected copies and the attempt (and `dismissed` emptied where set), expecting the
    /// version read at the start. `None` without a record.
    pub fn first_update(&self, attempt: Map<String, Value>) -> Option<Value> {
        let (record, _) = self.record()?;
        let mut values = self.copies();
        values.extend(attempt);
        // a new result is no dismissal any more: no `dismissed` beside `ok` or `failed`
        if self.attribute("dismissed").is_some_and(|v| !v.is_null()) {
            values.insert("dismissed".into(), Value::Null);
        }
        // the content the work is on: the document's as read, which the record's version binds
        // (new content resets the record and so changes its version)
        if let Some(sha) = self.document.as_ref().and_then(crate::view::content_sha)
            && self.attribute("inputSha256").and_then(Value::as_str) != Some(sha)
        {
            values.insert("inputSha256".into(), json!(sha));
        }
        let ops = json!([{ "op": "update", "id": record, "types": { self.type_: values } }]);
        Some(match self.version() {
            Some(v) => json!({ "ops": ops, "expectVersions": { record.as_str(): v } }),
            None => ops,
        })
    }
}

/// Step 1: reads the records of `type_` for document `id` and the document, as `system`.
pub fn read_record_state(system: &dyn Host, type_: &'static str, id: &str) -> Result<RecordState, String> {
    let records = find_records(system, type_, id)?;
    let document = match system.get(id) {
        Ok(d) => Some(d),
        Err(e) if is_not_found(&e) => None,
        Err(e) => return Err(e),
    };
    Ok(RecordState {
        id: id.into(),
        type_,
        records,
        document,
    })
}

/// Step 2: the caller reads the document (unless it is gone), may write every record found and
/// has the right `derive` on the document. A gone document without a record leaves nothing to do
/// for anyone: `object.not_found`.
pub fn guard(caller: &dyn Host, state: &RecordState) -> Result<(), String> {
    if state.gone() && state.records.is_empty() {
        return Err(error(
            "object.not_found",
            "no document under this id",
            json!({ "id": state.id, "hint": "check the id" }),
        ));
    }
    if !state.gone() {
        caller.get(&state.id)?;
    }
    for (r, _) in &state.records {
        if !caller.may(r, "write")? {
            return Err(error(
                "rights.denied",
                "the work needs the right to write the document's record",
                json!({ "id": state.id, "record": r, "hint": "use the account of a drone with the profile for this work" }),
            ));
        }
    }
    if !state.gone() && !caller.may(&state.id, "derive")? {
        return Err(error(
            "rights.denied",
            "the work needs the right derive on the document",
            json!({ "id": state.id, "hint": "use the account of a drone with the profile dms:renderer or dms:unpacker" }),
        ));
    }
    Ok(())
}

/// Why the work is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Healing {
    DocumentGone,
    MdPresent,
}

/// Step 3: the decision of one operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Heal and answer with `done`.
    Done(Healing),
    /// Go on with the work.
    Proceed,
}

/// `render`: a gone document or `md` present at a record that said otherwise are done; `md`
/// present at a record in step is the error `dms.md_present`, except for a call of the family
/// docling (`docling`) at a record that [`docling_after`] offers: that call may replace `md`. When
/// another renderer was faster, the record is no longer offered and the call gets the error.
pub fn render_start(state: &RecordState, docling: bool) -> Result<Decision, String> {
    if state.gone() {
        return Ok(Decision::Done(Healing::DocumentGone));
    }
    if state.record().is_none() {
        return Err(error(
            "dms.not_renderable",
            "the document has no rendering record: no tool family handles its media type, or it has none yet",
            json!({ "id": state.id, "hint": "only documents in the work lists of the renderers are rendered; a clerk gives a document without a record yet one with dms:retry (what render)" }),
        ));
    }
    if state.has_md() {
        if state.said_md() != Some(true) {
            return Ok(Decision::Done(Healing::MdPresent));
        }
        if docling && state.docling_after().is_some() {
            return Ok(Decision::Proceed);
        }
        let hint = if docling {
            "docling is not due for this document (any more): another renderer was faster, or its md is final; release the lock (to render it again, a clerk calls dms:retry with what render)"
        } else {
            "to render it again, call dms:retry with what render"
        };
        return Err(error(
            "dms.md_present",
            "the document has md already",
            json!({ "id": state.id, "hint": hint }),
        ));
    }
    Ok(Decision::Proceed)
}

/// `addParts` and `finishUnpack`: a gone document is done. A frozen archive is unpacked like any
/// other, into loose parts.
pub fn unpack_start(state: &RecordState) -> Result<Decision, String> {
    if state.gone() {
        return Ok(Decision::Done(Healing::DocumentGone));
    }
    if state.record().is_none() {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive that is unpacked",
            json!({ "id": state.id, "hint": "only documents in the unpackers' work list are unpacked" }),
        ));
    }
    Ok(Decision::Proceed)
}

/// `retry`: only a gone document is done; otherwise `retry` resets the record (and creates a
/// missing one), it never heals `md_present`.
pub fn retry_start(state: &RecordState) -> Decision {
    if state.gone() {
        Decision::Done(Healing::DocumentGone)
    } else {
        Decision::Proceed
    }
}

/// Heals as `system` (one order) and returns the answer with `done`. Call only after [`guard`].
pub fn heal(system: &dyn Host, state: &RecordState, healing: Healing) -> Result<Value, String> {
    match healing {
        Healing::DocumentGone => heal_gone(system, &state.id),
        Healing::MdPresent => {
            let mut ops = extra_record_ops(state);
            if let Some((record, _)) = state.record() {
                let copies = state.copies();
                if !copies.is_empty() {
                    ops.push(json!({ "op": "update", "id": record, "types": { state.type_: copies } }));
                }
            }
            order(system, ops)?;
            // `md` is there: a task of a rendering given up goes
            let task = state.sync_task(system)?;
            let mut out = done(&state.id, DONE_MD_PRESENT);
            crate::task::answer(&mut out, task);
            Ok(out)
        }
    }
}

/// The document is gone: deletes its records of both kinds as `system` and answers `done`.
pub fn heal_gone(system: &dyn Host, id: &str) -> Result<Value, String> {
    let mut ops = vec![];
    for type_ in [RENDER_RECORD, UNPACK_RECORD] {
        for r in find_record_ids(system, type_, id)? {
            ops.push(json!({ "op": "delete", "id": r }));
        }
    }
    order(system, ops)?;
    Ok(done(id, DONE_DOCUMENT_GONE))
}

/// Deletions of the records beyond the one kept.
pub fn extra_record_ops(state: &RecordState) -> Vec<Value> {
    state
        .records
        .iter()
        .skip(1)
        .map(|(r, _)| json!({ "op": "delete", "id": r }))
        .collect()
}

/// Deletes the records beyond the one kept as `system`, for an operation that proceeds. Call only
/// after [`guard`].
pub fn drop_extra_records(system: &dyn Host, state: &RecordState) -> Result<(), String> {
    order(system, extra_record_ops(state))
}

fn order(system: &dyn Host, ops: Vec<Value>) -> Result<(), String> {
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(())
}

/// What the start of an operation gives.
#[derive(Debug)]
pub enum Start {
    /// The work is done and healed: answer with this.
    Answer(Value),
    /// Go on; extra records are deleted already.
    Proceed(RecordState),
}

/// The start of `render` (`RENDER_RECORD`) in its order: read, guard, decide, heal.
pub fn start_render(caller: &dyn Host, system: &dyn Host, id: &str, docling: bool) -> Result<Start, String> {
    let state = read_record_state(system, RENDER_RECORD, id)?;
    guard(caller, &state)?;
    let decision = render_start(&state, docling)?;
    finish(system, state, decision)
}

/// The start of `render` bound to the content the renderer worked on (`contentHash`,
/// `sha256:<hex>`): read, guard, then a gone document is healed, other content refuses the call
/// with `dms.content_changed` (nothing written, nothing to heal), and only then the decision.
pub fn start_render_on(caller: &dyn Host, system: &dyn Host, id: &str, docling: bool, content_hash: &str) -> Result<Start, String> {
    let state = read_record_state(system, RENDER_RECORD, id)?;
    guard(caller, &state)?;
    if let Some(d) = state.document.as_ref().filter(|d| d.get("content").is_some_and(Value::is_object)) {
        check_content(d, id, content_hash)?;
    }
    let decision = render_start(&state, docling)?;
    finish(system, state, decision)
}

/// The content of the document must still be the one named (`sha256:<hex>`, as `get` reports
/// `content.sha256`); else `dms.content_changed`.
pub fn check_content(document: &Value, id: &str, want: &str) -> Result<(), String> {
    let have = document
        .get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .map(|h| format!("{}{h}", crate::HASH_PREFIX));
    if have.as_deref() != Some(want) {
        return Err(error(
            "dms.content_changed",
            "the document has other content than the one worked on",
            json!({ "id": id, "contentHash": have, "hint": "release the lock; the new content comes back in the work list" }),
        ));
    }
    Ok(())
}

/// The start of `addParts` and `finishUnpack` in its order: read, guard, decide, heal.
pub fn start_unpack(caller: &dyn Host, system: &dyn Host, id: &str) -> Result<Start, String> {
    let state = read_record_state(system, UNPACK_RECORD, id)?;
    guard(caller, &state)?;
    let decision = unpack_start(&state)?;
    finish(system, state, decision)
}

fn finish(system: &dyn Host, state: RecordState, decision: Decision) -> Result<Start, String> {
    match decision {
        Decision::Done(h) => heal(system, &state, h).map(Start::Answer),
        Decision::Proceed => {
            drop_extra_records(system, &state)?;
            Ok(Start::Proceed(state))
        }
    }
}
