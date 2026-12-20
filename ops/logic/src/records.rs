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
//!
//! **Stale records.** New content never writes an existing record (a drone may hold its lock):
//! the content hook marks the document (`contentPending`). A record whose `inputSha256` differs
//! from the document's content, or whose document carries the mark, is stale ([`is_stale`]). Step 1
//! reads it as reset ([`catch_up_values`]); the first write of the operation writes that reset with
//! its result, and [`catch_up`] then deletes the record of the other kind and empties the mark.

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
    /// The values that catch the kept record up with new content ([`catch_up_values`]): empty
    /// when it is in step. Already applied to the record's view in `records`, so every read sees
    /// the record as reset; the first write writes them.
    pub reset: Map<String, Value>,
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
        let mut values = self.reset.clone();
        values.extend(self.copies());
        values.extend(attempt);
        // a frozen document keeps its mark `contentPending`: the record says it caught up
        if self.document.as_ref().is_some_and(|d| is_frozen(d) && pending_media(d).is_some())
            && self.attribute(CAUGHT_UP).and_then(Value::as_bool) != Some(true)
        {
            values.insert(CAUGHT_UP.into(), json!(true));
        }
        // a new result is no dismissal any more: no `dismissed` beside `ok` or `failed`
        if self.attribute("dismissed").is_some_and(|v| !v.is_null()) {
            values.insert("dismissed".into(), Value::Null);
        }
        // the content the work is on: the document's as read; the record's version binds the
        // record, the check of `contentHash` the document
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

impl RecordState {
    /// The first write ([`RecordState::first_update`]) in the caller's identity, then, when the
    /// record caught up with new content, [`catch_up`] as the carrier.
    pub fn write_first(&self, caller: &dyn Host, system: &dyn Host, attempt: Map<String, Value>) -> Result<(), String> {
        caller.order(&self.first_update(attempt).expect("a record to proceed with"))?;
        if let Some(d) = &self.document {
            catch_up(system, &self.id, d, self.type_, None)?;
        }
        Ok(())
    }
}

/// Step 1: reads the records of `type_` for document `id` and the document, as `system`; a stale
/// kept record is read as reset ([`catch_up_values`]).
pub fn read_record_state(system: &dyn Host, type_: &'static str, id: &str) -> Result<RecordState, String> {
    let records = find_records(system, type_, id)?;
    let document = match system.get(id) {
        Ok(d) => Some(d),
        Err(e) if is_not_found(&e) => None,
        Err(e) => return Err(e),
    };
    let mut records = records;
    let mut reset = Map::new();
    if let (Some(doc), Some((_, view))) = (&document, records.first_mut()) {
        reset = catch_up_values(view, type_, doc);
        apply(view, type_, &reset);
    }
    Ok(RecordState {
        id: id.into(),
        type_,
        records,
        document,
        reset,
    })
}

/// Attribute of a record: it caught up with new content of a document that was frozen before
/// its mark `contentPending` could be emptied (a frozen document cannot be written).
pub const CAUGHT_UP: &str = "caughtUp";
/// Attribute of a document: the media type of new content its records have not caught up with.
pub const CONTENT_PENDING: &str = "contentPending";

/// The mark `contentPending` of a document, if set.
pub fn pending_media(document: &Value) -> Option<&str> {
    attribute(document, crate::DOCUMENT, CONTENT_PENDING)
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
}

/// What a record says about the content its work is on, compared with the document's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// The same content.
    Same,
    /// No hash to compare with: a record of an earlier version, a document without content or a
    /// hash, a mail, a deprecated `contentHash` of another method.
    Unknown,
    /// Other content: the record is stale.
    Other,
}

/// The hash the records of a document compare with: the content's (`_content.sha256`), not at a
/// mail, not when the deprecated `contentHash` has another method than `sha256:` (an object whose
/// module keeps its own key).
pub fn compared_hash(document: &Value) -> Option<&str> {
    if crate::view::is_mail(document) {
        return None;
    }
    let other_method = attribute(document, crate::DOCUMENT, "contentHash")
        .and_then(Value::as_str)
        .is_some_and(|h| !h.is_empty() && !h.starts_with(crate::HASH_PREFIX));
    crate::view::content_sha(document).filter(|_| !other_method)
}

/// Compares the content a record's work is on (`inputSha256`) with the document's. A record
/// without `inputSha256` (made before 0.6.0-alpha.3 and not yet filled by `dms:upgradeStock`):
/// the document's deprecated `contentHash` (`sha256:…`), which earlier versions wrote with the
/// work, stands in for it; different from the current hash is other content.
pub fn judge(record: &Value, type_: &str, document: &Value) -> Input {
    let Some(hash) = compared_hash(document) else {
        return Input::Unknown;
    };
    match attribute(record, type_, "inputSha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        Some(h) if h.eq_ignore_ascii_case(hash) => Input::Same,
        Some(_) => Input::Other,
        None => match attribute(document, crate::DOCUMENT, "contentHash")
            .and_then(Value::as_str)
            .and_then(|h| h.strip_prefix(crate::HASH_PREFIX))
            .filter(|h| !h.is_empty())
        {
            Some(l) if !l.eq_ignore_ascii_case(hash) => Input::Other,
            _ => Input::Unknown,
        },
    }
}

/// Whether a record is stale: its work is on other content than the document's, or the document
/// carries the mark `contentPending` (new content, or the same bytes under another media type)
/// that the record has not caught up with.
pub fn is_stale(record: &Value, type_: &str, document: &Value) -> bool {
    if compared_hash(document).is_none() {
        return false;
    }
    judge(record, type_, document) == Input::Other
        || (pending_media(document).is_some() && attribute(record, type_, CAUGHT_UP).and_then(Value::as_bool) != Some(true))
}

/// The values that put a stale record back to "not tried yet" for the document's current content
/// ([`reset_render_values`] with the current media type; [`reset_unpack_values`] with `unpackRun`
/// counted up, so that the parts of earlier content are reconciled by this unpacking); empty for a
/// record in step.
pub fn catch_up_values(record: &Value, type_: &str, document: &Value) -> Map<String, Value> {
    if !is_stale(record, type_, document) {
        return Map::new();
    }
    let hash = compared_hash(document);
    if type_ == RENDER_RECORD {
        reset_render_values(record_media_type(document).as_deref().unwrap_or(""), hash)
    } else {
        let mut v = reset_unpack_values(None, hash);
        let run = attribute(record, type_, "unpackRun").and_then(Value::as_i64).unwrap_or(0);
        v.insert("unpackRun".into(), json!(run + 1));
        v
    }
}

/// Writes `values` into the attributes of the part `type_` of a view (in memory).
fn apply(view: &mut Value, type_: &str, values: &Map<String, Value>) {
    if values.is_empty() {
        return;
    }
    let Some(parts) = view.get_mut("parts").and_then(Value::as_array_mut) else {
        return;
    };
    if let Some(attrs) = parts
        .iter_mut()
        .find(|p| p.get("type").and_then(Value::as_str) == Some(type_))
        .and_then(|p| p.get_mut("attributes"))
        .and_then(Value::as_object_mut)
    {
        for (k, v) in values {
            attrs.insert(k.clone(), v.clone());
        }
    }
}

/// After a record of `kind` caught up with the document's content (the first write of an
/// operation, or a clerk's `retry`), as the carrier in one order: the records of the other kind
/// that the current media type no longer has are deleted (an unpacking record whose archive still
/// has parts is set `stale` instead, for a clerk's `retry`), and the mark `contentPending` is
/// emptied once no record the document keeps is on other content (at a frozen document the record
/// says `caughtUp` instead). Nothing to do without the mark. `record`, when given, is the record
/// that caught up, written `caughtUp` here at a frozen document (the first write of a drone's
/// operation writes it itself).
pub fn catch_up(system: &dyn Host, id: &str, document: &Value, kind: &str, record: Option<&str>) -> Result<(), String> {
    if pending_media(document).is_none() {
        return Ok(());
    }
    let mut in_step = true;
    let media = record_media_type(document);
    let hash = compared_hash(document);
    let mut ops = vec![];
    let other = if kind == RENDER_RECORD { UNPACK_RECORD } else { RENDER_RECORD };
    let wanted = if other == RENDER_RECORD {
        renderable(media.as_deref())
    } else {
        unpackable(media.as_deref())
    };
    if !wanted {
        let has_parts = !crate::view::listed(document, crate::END_PARTS).is_empty()
            || !crate::view::listed(document, crate::END_LOOSE_PARTS).is_empty();
        for (r, rv) in find_records(system, other, id)? {
            if other == UNPACK_RECORD && has_parts {
                if attribute(&rv, UNPACK_RECORD, "unpackState").and_then(Value::as_str) != Some("stale") {
                    let mut v = reset_unpack_values(Some("stale"), hash);
                    let run = attribute(&rv, UNPACK_RECORD, "unpackRun").and_then(Value::as_i64).unwrap_or(0);
                    v.insert("unpackRun".into(), json!(run + 1));
                    ops.push(json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: v } }));
                }
            } else {
                ops.push(json!({ "op": "delete", "id": r }));
            }
        }
    } else {
        // a record of the other kind that is still on earlier content keeps the mark: the work
        // lists offer it by the mark until it catches up too
        in_step = find_records(system, other, id)?.iter().all(|(_, rv)| {
            judge(rv, other, document) == Input::Same
                && (other != RENDER_RECORD || attribute(rv, other, "mediaType").and_then(Value::as_str) == media.as_deref())
        });
    }
    if !in_step {
    } else if is_frozen(document) {
        if let Some(r) = record {
            ops.push(json!({ "op": "update", "id": r, "types": { kind: { CAUGHT_UP: true } } }));
        }
    } else {
        ops.push(json!({ "op": "update", "id": id, "types": { crate::DOCUMENT: { CONTENT_PENDING: null } } }));
    }
    if !ops.is_empty() {
        system
            .order(&Value::Array(ops))
            .map_err(|e| crate::with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
    }
    Ok(())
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
                let mut values = state.reset.clone();
                values.extend(state.copies());
                if !values.is_empty() {
                    ops.push(json!({ "op": "update", "id": record, "types": { state.type_: values } }));
                }
            }
            order(system, ops)?;
            if let Some(d) = &state.document {
                catch_up(system, &state.id, d, state.type_, state.record().map(|(r, _)| r.as_str()))?;
            }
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
