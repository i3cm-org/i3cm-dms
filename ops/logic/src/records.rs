//! Records of rendering and unpacking as objects of their own (`dms:RenderRecord`,
//! `dms:UnpackRecord` in the work room), found by `documentId`. Since 0.7.0 the module creates no
//! unpacking records (an archive carries `dms:UnpackPending` and `dms:UnpackLog`, see
//! [`crate::archives`]); those of earlier versions are only read, settled and deleted here, and
//! brought over by `upgradeStock`.
//!
//! A record carries copies of its document (`hasMd`, `mediaType`) that can drift apart from it
//! (redacting and restoring run no hooks). An operation goes in three steps:
//!
//! 1. **read** as the carrier ([`read_record_state`]): records, document, copies; writes nothing;
//! 2. **guard** in the caller's identity ([`guard`]): read right on the document (unless it is
//!    gone), write right on the record and the right `derive` on the document (writing its
//!    derived texts, also when it is frozen); nothing is written for a caller who fails it;
//! 3. **decide** per operation ([`render_start`], [`retry_start`]) and, when the
//!    work turns out to be done, **heal** as the carrier ([`heal`]) and answer with success and a
//!    marker `done`. An error would take back the whole order, the correction too (no savepoints).
//!
//! | situation | heals | answer |
//! |---|---|---|
//! | the document is gone | deletes its records of both kinds | `{"id", "done": "document_gone"}` |
//! | `md` is there, the record said `hasMd = false` | corrects the copies | `{"id", "done": "md_present"}` |
//! | `render`, `retry`: the document has no content any more | deletes its rendering record | `{"id", "done": "no_content"}` |
//!
//! [`reset_render_values`] and [`reset_unpack_values`] put a record back to "not tried yet"; the
//! hooks and `retry` share them, so that every way of starting again clears the same fields.
//!
//! **Stale records.** New content never writes an existing record (a drone may hold its lock):
//! the content hook marks the document (`contentPending`). A record whose `inputSha256` differs
//! from the document's content, or whose document carries the mark, is stale ([`is_stale`]). Step 1
//! reads it as reset ([`catch_up_values`]); the first write of the operation writes that reset with
//! its result, and [`settle`] then deletes the records of a kind the media type no longer has and
//! empties the mark once every record caught up.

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

/// The records of `type_` for document `id` past the first [`RECORDS_PER_DOCUMENT`], up to `max`
/// more, frozen ones left out (as the query answers them): those the hook on deleted documents
/// does not delete, only unlinks.
pub fn record_ids_beyond(system: &dyn Host, type_: &str, id: &str, max: usize) -> Result<Vec<String>, String> {
    let found = system.query(
        type_,
        &json!({ "where": format!("documentId = {}", quote(id)), "limit": RECORDS_PER_DOCUMENT as usize + max }),
    )?;
    let mut ids: Vec<(String, bool)> = found
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            v.get("id")
                .and_then(Value::as_str)
                .map(|i| (i.to_string(), crate::view::is_frozen(v)))
        })
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids
        .into_iter()
        .skip(RECORDS_PER_DOCUMENT as usize)
        .filter(|(_, frozen)| !frozen)
        .map(|(i, _)| i)
        .take(max)
        .collect())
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
pub const RECORDS_PER_DOCUMENT: u32 = 20;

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
    /// record caught up with new content, [`settle`] as the carrier.
    ///
    /// What [`settle_ops`] writes at the record itself (`caughtUp`) goes into the first write: the
    /// caller holds the record's lock, which a write of the carrier would meet.
    pub fn write_first(&self, caller: &dyn Host, system: &dyn Host, attempt: Map<String, Value>) -> Result<(), String> {
        let (record, _) = self.record().expect("a record to proceed with");
        let (mut ops, done) = if self.document.is_some() {
            settle_ops(system, &self.id, &[record.as_str()])?
        } else {
            (vec![], Settled::default())
        };
        let mut attempt = attempt;
        ops.retain(|o| {
            if o["id"] != record.as_str() {
                return true;
            }
            if let Some(m) = o["types"][self.type_].as_object() {
                attempt.extend(m.clone());
            }
            false
        });
        caller.order(&self.first_update(attempt).expect("a record to proceed with"))?;
        if !ops.is_empty() {
            system
                .order(&settle_order(ops, &[(self.id.as_str(), &done)]))
                .map_err(|e| crate::with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
        }
        Ok(())
    }

    /// A stale record taken by the mark of new content for work the current content does not
    /// take (a tool family that does not handle its media type): the record is caught up as the
    /// caller, with nothing of the call stored, the mark settled, and the call answered
    /// `done: "content_changed"`, so that the drone drops the work without stopping. `None` when
    /// the record is not stale (a real mismatch of the drone).
    pub fn catch_up_instead(&self, caller: &dyn Host, system: &dyn Host) -> Result<Option<Value>, String> {
        if self.reset.is_empty() || self.document.as_ref().is_none_or(|d| pending_media(d).is_none()) {
            return Ok(None);
        }
        self.write_first(caller, system, Map::new())?;
        Ok(Some(done(&self.id, DONE_CONTENT_CHANGED)))
    }
}

/// The answer to work taken by the mark of new content that the current content does not take.
pub const DONE_CONTENT_CHANGED: &str = "content_changed";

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
        reset = catch_up_values(view, type_, doc, false);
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
/// counted up, so that the parts of earlier content are reconciled by this unpacking, and
/// `unpackState = waiting` when `waiting`: the archive lies in one that is not finished); empty for
/// a record in step.
pub fn catch_up_values(record: &Value, type_: &str, document: &Value, waiting: bool) -> Map<String, Value> {
    if !is_stale(record, type_, document) {
        return Map::new();
    }
    let hash = compared_hash(document);
    if type_ == RENDER_RECORD {
        reset_render_values(record_media_type(document).as_deref().unwrap_or(""), hash)
    } else {
        let mut v = reset_unpack_values(waiting.then_some("waiting"), hash);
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

/// What [`settle`] did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settled {
    /// Records deleted: of a kind the current media type no longer has.
    pub removed: u64,
    /// Records set `stale` (an unpacking record whose archive is none any more and has parts).
    pub staled: u64,
    /// The mark `contentPending` was emptied.
    pub cleared: bool,
    /// The document's version as read, when the operations write the document.
    pub version: Option<Value>,
    /// Records of a kind the media type no longer has that stay because live references point at
    /// them (see [`crate::blocked`]); the mark stays with them.
    pub referenced: crate::blocked::Blocked,
}

/// Whether a record of a marked document caught up with its current content: it is one this call
/// has just brought onto the current content (`caught`), or it says `caughtUp` and its
/// `inputSha256` is the current content's (a `caughtUp` of earlier content counts for nothing).
fn caught_up(record: &str, view: &Value, type_: &str, caught: &[&str], document: &Value) -> bool {
    caught.contains(&record)
        || (attribute(view, type_, CAUGHT_UP).and_then(Value::as_bool) == Some(true) && judge(view, type_, document) == Input::Same)
}

/// The operations that settle a marked document (`contentPending`), from a fresh read of it and
/// its records; empty without the mark:
///
/// * a record of a kind the current media type no longer has goes (an unpacking record whose
///   archive still has parts is set `stale` instead, for a clerk's `retry`, and caught up); an
///   unpacking record goes as well once the archive carries the unpacking types of 0.7.0
///   (`dms:UnpackPending`, its failure, or `dms:UnpackLog`);
/// * once every record left caught up (`caughtUp`, or in `caught`), the mark is emptied and so is
///   `caughtUp` at the records; at a frozen document, which cannot be written, the records say
///   `caughtUp` instead;
/// * while a record is still on earlier content, the mark stays, and the records in `caught` say
///   `caughtUp`, so that the work lists go by their own fields again;
/// * a record that would go but a live reference points at stays ([`crate::blocked`], in
///   `referenced`), and the mark stays with it, so that a later settling tries it again.
///
/// Every write meets a lock someone holds on that record (`lock.held`, the whole call fails); the
/// kernel offers no write that passes a locked object by.
pub fn settle_ops(system: &dyn Host, id: &str, caught: &[&str]) -> Result<(Vec<Value>, Settled), String> {
    let mut done = Settled::default();
    let document = match system.get(id) {
        Ok(d) => d,
        Err(e) if is_not_found(&e) => return Ok((vec![], done)),
        Err(e) => return Err(e),
    };
    if pending_media(&document).is_none() {
        return Ok((vec![], done));
    }
    let media = record_media_type(&document);
    let hash = compared_hash(&document);
    let has_parts =
        !crate::view::listed(&document, crate::END_PARTS).is_empty() || !crate::view::listed(&document, crate::END_LOOSE_PARTS).is_empty();
    let frozen = is_frozen(&document);
    // an archive whose unpacking the types of 0.7.0 carry has no use for a record any more
    let since_types =
        crate::archives::is_pending(&document) || crate::archives::has_failure(&document) || crate::archives::log_sha(&document).is_some();
    let mut ops = vec![];
    let mut kept: Vec<(String, &'static str, bool)> = vec![];
    let mut deletes: Vec<(String, Value)> = vec![];
    let mut in_step = true;
    for (kind, wanted) in [
        (RENDER_RECORD, renderable(media.as_deref())),
        (UNPACK_RECORD, unpackable(media.as_deref()) && !since_types),
    ] {
        for (r, rv) in find_records(system, kind, id)? {
            if kind == UNPACK_RECORD && since_types && !caught.contains(&r.as_str()) {
                deletes.push((r, rv));
            } else if wanted {
                let up = caught_up(&r, &rv, kind, caught, &document);
                in_step &= up;
                let flagged = attribute(&rv, kind, CAUGHT_UP).and_then(Value::as_bool) == Some(true);
                kept.push((r, kind, if up { flagged } else { true }));
            } else if kind == UNPACK_RECORD && has_parts {
                let already = attribute(&rv, UNPACK_RECORD, "unpackState").and_then(Value::as_str) == Some("stale");
                if already && !caught_up(&r, &rv, kind, caught, &document) {
                    // set `stale` for this content already (by the content hook): only caught up
                    ops.push(json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: { CAUGHT_UP: true } } }));
                    kept.push((r, kind, true));
                } else if !caught_up(&r, &rv, kind, caught, &document) {
                    let mut v = reset_unpack_values(Some("stale"), hash);
                    let run = attribute(&rv, UNPACK_RECORD, "unpackRun").and_then(Value::as_i64).unwrap_or(0);
                    v.insert("unpackRun".into(), json!(run + 1));
                    v.insert(CAUGHT_UP.into(), json!(true));
                    ops.push(json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: v } }));
                    done.staled += 1;
                    kept.push((r, kind, true));
                } else {
                    let flagged = attribute(&rv, kind, CAUGHT_UP).and_then(Value::as_bool) == Some(true);
                    kept.push((r, kind, flagged));
                }
            } else if caught.contains(&r.as_str()) {
                // the caller's own record, whose lock it holds: caught up (reset, `caughtUp`), and
                // the mark stays until a carrier without that lock removes it
                in_step = false;
                if attribute(&rv, kind, CAUGHT_UP).and_then(Value::as_bool) != Some(true) {
                    ops.push(json!({ "op": "update", "id": r, "types": { kind: { CAUGHT_UP: true } } }));
                }
            } else {
                deletes.push((r, rv));
            }
        }
    }
    // a record a live reference points at stays, and so does the mark
    let ids: Vec<String> = deletes.iter().map(|(r, _)| r.clone()).collect();
    done.referenced = crate::blocked::among(system, &ids);
    for (r, rv) in &deletes {
        if done.referenced.contains(r) {
            in_step = false;
        } else {
            ops.extend(crate::task::delete_ops(r, rv));
            done.removed += 1;
        }
    }
    // `kept`: the records left, with whether they say `caughtUp` (or will, by the ops above); a
    // record still on earlier content is listed as flagged, so it is never written here
    if in_step && !frozen {
        for (r, kind, flagged) in &kept {
            if *flagged {
                // an update of the record just reset above carries `caughtUp` itself: take it out
                if let Some(op) = ops.iter_mut().find(|o| o["id"] == r.as_str() && o["op"] == "update") {
                    op["types"][*kind][CAUGHT_UP] = Value::Null;
                } else {
                    ops.push(json!({ "op": "update", "id": r, "types": { *kind: { CAUGHT_UP: null } } }));
                }
            }
        }
        ops.push(json!({ "op": "update", "id": id, "types": { crate::DOCUMENT: { CONTENT_PENDING: null } } }));
        done.cleared = true;
    } else {
        for (r, kind, flagged) in &kept {
            if !flagged {
                ops.push(json!({ "op": "update", "id": r, "types": { *kind: { CAUGHT_UP: true } } }));
            }
        }
    }
    // bound to the document as read here, also with deletes only: new content since makes the
    // kernel refuse the order (`version.changed`) instead of settling by content no record is on
    if !ops.is_empty() {
        done.version = document.get("_version").filter(|v| !v.is_null()).cloned();
    }
    Ok((ops, done))
}

/// One order of the operations of [`settle_ops`] for one or more documents, bound to the
/// versions of the documents it writes.
pub fn settle_order(ops: Vec<Value>, bound: &[(&str, &Settled)]) -> Value {
    let versions: Map<String, Value> = bound
        .iter()
        .filter_map(|(id, s)| s.version.clone().map(|v| (id.to_string(), v)))
        .collect();
    if versions.is_empty() {
        Value::Array(ops)
    } else {
        json!({ "ops": ops, "expectVersions": versions })
    }
}

/// [`settle_ops`] in one order as the carrier.
pub fn settle(system: &dyn Host, id: &str, caught: &[&str]) -> Result<Settled, String> {
    let (ops, done) = settle_ops(system, id, caught)?;
    if !ops.is_empty() {
        system
            .order(&settle_order(ops, &[(id, &done)]))
            .map_err(|e| crate::with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
    }
    Ok(done)
}

/// Whether a record is stale and of a kind its document's current media type no longer has: no
/// drone will take it; [`settle`] removes it (in `sweepRecords` and `upgradeStock`), and its task
/// is not wanted any more. `false` when the document is gone or cannot be read.
pub fn unwanted(system: &dyn Host, type_: &str, record: &Value) -> bool {
    let Some(doc) = attribute(record, type_, "documentId").and_then(Value::as_str) else {
        return false;
    };
    let Ok(document) = system.get(doc) else {
        return false;
    };
    let media = record_media_type(&document);
    let wanted = if type_ == RENDER_RECORD {
        renderable(media.as_deref())
    } else {
        unpackable(media.as_deref())
    };
    !wanted && is_stale(record, type_, &document)
}

/// Step 2: the caller reads the document (unless it is gone), may write the record type's part of
/// every record found (`write@<record type>`: a task part on a given-up record, which a drone may
/// not write, does not refuse the work) and has the right `derive` on the document. A gone document without a record leaves nothing to do
/// for anyone: `object.not_found`.
pub fn guard(caller: &dyn Host, state: &RecordState) -> Result<(), String> {
    if state.gone() && state.records.is_empty() {
        return Err(crate::not_found(&state.id));
    }
    if !state.gone() {
        crate::read_as_caller(caller, &state.id)?;
    }
    for (r, _) in &state.records {
        if !caller.may(r, &format!("write@{}", state.type_))? {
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
            if state.document.is_some() {
                let caught: Vec<&str> = state.record().map(|(r, _)| r.as_str()).into_iter().collect();
                settle(system, &state.id, &caught)?;
            }
            // `md` is there: a task of a rendering given up goes
            let task = state.sync_task(system)?;
            let mut out = done(&state.id, DONE_MD_PRESENT);
            crate::task::answer(&mut out, task);
            Ok(out)
        }
    }
}

/// The document is gone: deletes its records of both kinds as `system` and answers `done`. A
/// record a live reference points at stays: counted in `referenced` (the count only, as the
/// caller reads no record of a gone document by its id here).
pub fn heal_gone(system: &dyn Host, id: &str) -> Result<Value, String> {
    let mut ops = vec![];
    for type_ in [RENDER_RECORD, UNPACK_RECORD] {
        for r in find_record_ids(system, type_, id)? {
            ops.extend(crate::task::read_delete_ops(system, &r)?);
        }
    }
    let referenced = order(system, ops)?;
    let mut out = done(id, DONE_DOCUMENT_GONE);
    referenced.answer(&mut out, crate::blocked::Reader::None);
    Ok(out)
}

/// Deletions of the records beyond the one kept.
pub fn extra_record_ops(state: &RecordState) -> Vec<Value> {
    state
        .records
        .iter()
        .skip(1)
        .flat_map(|(r, rv)| crate::task::delete_ops(r, rv))
        .collect()
}

/// Deletes the records beyond the one kept as `system`, for an operation that proceeds. Call only
/// after [`guard`]. An extra record a live reference points at stays, for a later call.
pub fn drop_extra_records(system: &dyn Host, state: &RecordState) -> Result<(), String> {
    order(system, extra_record_ops(state)).map(|_| ())
}

/// `ops` in one order as `system`, without the deletions live references stand in the way of
/// ([`crate::blocked::guard`]), which it returns.
fn order(system: &dyn Host, ops: Vec<Value>) -> Result<crate::blocked::Blocked, String> {
    let (ops, referenced) = crate::blocked::guard(system, ops);
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(referenced)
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
    if let Some(answer) = unseen(caller, system, &state)? {
        return Ok(Start::Answer(answer));
    }
    guard(caller, &state)?;
    let decision = render_start(&state, docling)?;
    finish(system, state, decision)
}

/// The start of `render` bound to the content the renderer worked on (`contentHash`,
/// `sha256:<hex>`): read, guard, then a gone document is healed, other content refuses the call
/// with `dms.content_changed` (nothing written, nothing to heal), and only then the decision.
pub fn start_render_on(caller: &dyn Host, system: &dyn Host, id: &str, docling: bool, content_hash: &str) -> Result<Start, String> {
    let state = read_record_state(system, RENDER_RECORD, id)?;
    if let Some(answer) = unseen(caller, system, &state)? {
        return Ok(Start::Answer(answer));
    }
    guard(caller, &state)?;
    if let Some(d) = state.document.as_ref().filter(|d| d.get("content").is_some_and(Value::is_object)) {
        check_content(d, id, content_hash)?;
    }
    let decision = render_start(&state, docling)?;
    finish(system, state, decision)
}

/// A document the caller cannot read: unknown, deleted, or not readable for it. The answer depends
/// only on what the caller sees, so it never tells an existing document from an unknown id: a
/// caller with a record of the id that it reads and whose record part it may write (its own work
/// item; a task part on the record does not count) gets
/// `done: "document_gone"`, any other caller [`crate::not_found`]. The records are deleted only
/// when the carrier does not see the document either (it is really gone); otherwise nothing is
/// written. `None`: the caller reads the document.
fn unseen(caller: &dyn Host, system: &dyn Host, state: &RecordState) -> Result<Option<Value>, String> {
    match caller.get(&state.id) {
        Ok(_) => return Ok(None),
        Err(e) if !crate::is_not_found(&e) => return Err(e),
        Err(_) => {}
    }
    let mine = match find_record_ids(caller, state.type_, &state.id) {
        Ok(m) => m,
        Err(e) if crate::is_not_found(&e) => vec![],
        Err(e) => return Err(e),
    };
    let own = mine
        .iter()
        .any(|r| caller.may(r, &format!("write@{}", state.type_)).unwrap_or(false));
    if !own {
        return Err(crate::not_found(&state.id));
    }
    if state.gone() {
        heal_gone(system, &state.id).map(Some)
    } else {
        Ok(Some(done(&state.id, DONE_DOCUMENT_GONE)))
    }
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

fn finish(system: &dyn Host, state: RecordState, decision: Decision) -> Result<Start, String> {
    match decision {
        Decision::Done(h) => heal(system, &state, h).map(Start::Answer),
        Decision::Proceed => {
            drop_extra_records(system, &state)?;
            Ok(Start::Proceed(state))
        }
    }
}
