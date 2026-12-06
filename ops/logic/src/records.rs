//! Records of rendering and unpacking as objects of their own (`dms:RenderRecord`,
//! `dms:UnpackRecord` in the work room), found by `documentId`.
//!
//! A record carries copies of its document (`hasMd`, `mediaType`) that can drift apart from it
//! (redacting and restoring run no hooks). An operation goes in three steps:
//!
//! 1. **read** as the carrier ([`read_record_state`]): records, document, copies; writes nothing;
//! 2. **guard** in the caller's identity ([`guard`]): read right on the document (unless it is
//!    gone) and write right on the record; nothing is written for a caller who fails it;
//! 3. **decide** per operation ([`render_start`], [`unpack_start`], [`retry_start`]) and, when the
//!    work turns out to be done, **heal** as the carrier ([`heal`]) and answer with success and a
//!    marker `done`. An error would take back the whole order, the correction too (no savepoints).
//!
//! | situation | heals | answer |
//! |---|---|---|
//! | the document is gone | deletes its records of both kinds | `{"id", "done": "document_gone"}` |
//! | `md` is there, the record said `hasMd = false` | corrects the copies | `{"id", "done": "md_present"}` |
//! | the archive is frozen | closes the record with `skipped` | `{"id", "done": "frozen_archive"}` |

use serde_json::{Map, Value, json};

use crate::view::{attribute, has_text, is_frozen, media_type};
use crate::{Host, RENDER_RECORD, TEXT_MD, UNPACK_RECORD, error, is_not_found, normalize_media_type};

pub const DONE_DOCUMENT_GONE: &str = "document_gone";
pub const DONE_MD_PRESENT: &str = "md_present";
pub const DONE_FROZEN_ARCHIVE: &str = "frozen_archive";

/// `unpackNote` of a record closed because its archive is frozen.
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

/// The ids of the records of `type_` for document `id`, ordered by id.
pub fn find_record_ids(system: &dyn Host, type_: &str, id: &str) -> Result<Vec<String>, String> {
    let found = system.query(type_, &json!({ "equals": { "documentId": id } }))?;
    let mut ids: Vec<String> = found
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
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
    /// The first write of `render`: one update of the kept record with the corrected copies and the
    /// attempt, expecting the version read at the start. `None` without a record.
    pub fn first_update(&self, attempt: Map<String, Value>) -> Option<Value> {
        let (record, _) = self.record()?;
        let mut values = self.copies();
        values.extend(attempt);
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

/// Step 2: the caller reads the document (unless it is gone) and may write every record found.
/// A gone document without a record leaves nothing to do for anyone: `object.not_found`.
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
    Ok(())
}

/// Why the work is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Healing {
    DocumentGone,
    MdPresent,
    FrozenArchive,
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
/// present at a record in step is the error `dms.md_present`. `replaces_md` lets a call that may
/// replace `md` (docling after OCR) proceed with `md` present.
pub fn render_start(state: &RecordState, replaces_md: bool) -> Result<Decision, String> {
    if state.gone() {
        return Ok(Decision::Done(Healing::DocumentGone));
    }
    if state.record().is_none() {
        return Err(error(
            "dms.not_renderable",
            "the document has no rendering record: no tool family handles its media type",
            json!({ "id": state.id, "hint": "only documents in the work lists of the renderers are rendered" }),
        ));
    }
    if state.has_md() && !replaces_md {
        if state.said_md() == Some(true) {
            return Err(error(
                "dms.md_present",
                "the document has md already",
                json!({ "id": state.id, "hint": "to render it again, call dms:retry with what render" }),
            ));
        }
        return Ok(Decision::Done(Healing::MdPresent));
    }
    Ok(Decision::Proceed)
}

/// `addParts` and `finishUnpack`: a gone document and, as long as frozen archives are not
/// unpacked into loose parts, a frozen archive are done.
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
    // until frozen archives are unpacked into loose parts
    if state.frozen() {
        return Ok(Decision::Done(Healing::FrozenArchive));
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
            Ok(done(&state.id, DONE_MD_PRESENT))
        }
        Healing::FrozenArchive => {
            let mut ops = extra_record_ops(state);
            let closed = state.attribute("unpackOutcome").and_then(Value::as_str) == Some("skipped")
                && state.attribute("unpackState").is_none()
                && state.attribute("unpackNote").and_then(Value::as_str) == Some(NOTE_FROZEN);
            if let (Some((record, _)), false) = (state.record(), closed) {
                let values = json!({ "unpackOutcome": "skipped", "unpackState": null, "unpackNote": NOTE_FROZEN });
                ops.push(json!({ "op": "update", "id": record, "types": { state.type_: values } }));
            }
            order(system, ops)?;
            Ok(done(&state.id, DONE_FROZEN_ARCHIVE))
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
pub fn start_render(caller: &dyn Host, system: &dyn Host, id: &str, replaces_md: bool) -> Result<Start, String> {
    let state = read_record_state(system, RENDER_RECORD, id)?;
    guard(caller, &state)?;
    let decision = render_start(&state, replaces_md)?;
    finish(system, state, decision)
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
