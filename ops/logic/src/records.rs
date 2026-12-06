//! Records of rendering and unpacking as objects of their own (`dms:RenderRecord`,
//! `dms:UnpackRecord` in the work room), found by `documentId`.
//!
//! A record carries copies of its document (`hasMd`, `mediaType`) that can drift apart from it
//! (redacting and restoring run no hooks). The operations reconcile them first, as the carrier.
//! When the work turns out to be done, they write the correction and answer with success and a
//! marker `done`: an error would take back the whole order, the correction too (no savepoints).
//!
//! | situation | writes | answer |
//! |---|---|---|
//! | the document is gone | deletes the record | `{"id", "done": "document_gone"}` |
//! | `md` is there, the record said `hasMd = false` | `hasMd = true` | `{"id", "done": "md_present"}` |
//! | the archive is frozen | closes the record with `skipped` | `{"id", "done": "frozen_archive"}` |

use serde_json::{Map, Value, json};

use crate::view::{attribute, has_text, is_frozen, media_type};
use crate::{Host, RENDER_RECORD, TEXT_MD, UNPACK_RECORD, error, is_not_found, normalize_media_type, quote};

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

/// The record of `type_` for document `id` with its view, as `system` reads it; `None` if there is
/// none.
pub fn find_record(system: &dyn Host, type_: &str, id: &str) -> Result<Option<(String, Value)>, String> {
    let page = system.query(type_, &json!({ "where": format!("documentId = {}", quote(id)), "limit": 1 }))?;
    let found = page
        .get("items")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|v| v.get("id"))
        .and_then(Value::as_str)
        .map(String::from);
    match found {
        Some(r) => Ok(Some((r.clone(), system.get(&r)?))),
        None => Ok(None),
    }
}

/// What the start of `render` found, as the carrier.
#[derive(Debug)]
pub enum RenderStart {
    /// The work is done; the correction is written, answer with this.
    Done(Value),
    /// Go on with this state.
    Proceed(RenderState),
}

/// The state `render` goes on with: its record, the version read, the document and the corrected
/// copies (to be written with the first update of the record).
#[derive(Debug)]
pub struct RenderState {
    pub record: String,
    pub version: Option<Value>,
    pub document: Value,
    pub copies: Map<String, Value>,
}

impl RenderState {
    /// The first write of `render`: one update of the record with the attempt and the corrected
    /// copies, expecting the version read at the start.
    pub fn first_update(&self, attempt: Map<String, Value>) -> Value {
        let mut values = self.copies.clone();
        values.extend(attempt);
        let ops = json!([{ "op": "update", "id": self.record, "types": { RENDER_RECORD: values } }]);
        match &self.version {
            Some(v) => json!({ "ops": ops, "expectVersions": { self.record.as_str(): v } }),
            None => ops,
        }
    }
}

/// Finds and reconciles the rendering record of document `id` as `system`; writes the correction
/// when the work is done (see the table above).
pub fn reconcile_render(system: &dyn Host, id: &str) -> Result<RenderStart, String> {
    let record = find_record(system, RENDER_RECORD, id)?;
    let document = match system.get(id) {
        Ok(d) => d,
        Err(e) if is_not_found(&e) => return gone(system, id, record.map(|r| r.0), e).map(RenderStart::Done),
        Err(e) => return Err(e),
    };
    let Some((record, view)) = record else {
        return Err(error(
            "dms.not_renderable",
            "the document has no rendering record: no tool family handles its media type",
            json!({ "id": id, "hint": "only documents in the work lists of the renderers are rendered" }),
        ));
    };
    let md = has_text(&document, TEXT_MD);
    let said_md = attribute(&view, RENDER_RECORD, "hasMd").and_then(Value::as_bool);
    let mut copies = Map::new();
    if said_md != Some(md) {
        copies.insert("hasMd".into(), json!(md));
    }
    if let Some(m) = record_media_type(&document)
        && attribute(&view, RENDER_RECORD, "mediaType").and_then(Value::as_str) != Some(m.as_str())
    {
        copies.insert("mediaType".into(), json!(m));
    }
    if md {
        if said_md == Some(true) {
            return Err(error(
                "dms.md_present",
                "the document has md already",
                json!({ "id": id, "hint": "to render it again, call dms:retry with what render" }),
            ));
        }
        system.order(&json!([{ "op": "update", "id": record, "types": { RENDER_RECORD: copies } }]))?;
        return Ok(RenderStart::Done(done(id, DONE_MD_PRESENT)));
    }
    let version = view.get("_version").filter(|v| !v.is_null()).cloned();
    Ok(RenderStart::Proceed(RenderState {
        record,
        version,
        document,
        copies,
    }))
}

/// What the start of `addParts` and `finishUnpack` found, as the carrier.
#[derive(Debug)]
pub enum UnpackStart {
    Done(Value),
    Proceed(UnpackState),
}

#[derive(Debug)]
pub struct UnpackState {
    pub record: String,
    pub version: Option<Value>,
    pub document: Value,
}

/// Finds the unpacking record of archive `id` as `system`; a gone document deletes it, a frozen
/// archive closes it (`skipped`, note `frozen`), both answered with `done`.
pub fn reconcile_unpack(system: &dyn Host, id: &str) -> Result<UnpackStart, String> {
    let record = find_record(system, UNPACK_RECORD, id)?;
    let document = match system.get(id) {
        Ok(d) => d,
        Err(e) if is_not_found(&e) => return gone(system, id, record.map(|r| r.0), e).map(UnpackStart::Done),
        Err(e) => return Err(e),
    };
    let Some((record, view)) = record else {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive that is unpacked",
            json!({ "id": id, "hint": "only documents in the unpackers' work list are unpacked" }),
        ));
    };
    if is_frozen(&document) {
        let closed = attribute(&view, UNPACK_RECORD, "unpackOutcome").and_then(Value::as_str) == Some("skipped")
            && attribute(&view, UNPACK_RECORD, "unpackState").is_none()
            && attribute(&view, UNPACK_RECORD, "unpackNote").and_then(Value::as_str) == Some(NOTE_FROZEN);
        if !closed {
            let values = json!({ "unpackOutcome": "skipped", "unpackState": null, "unpackNote": NOTE_FROZEN });
            system.order(&json!([{ "op": "update", "id": record, "types": { UNPACK_RECORD: values } }]))?;
        }
        return Ok(UnpackStart::Done(done(id, DONE_FROZEN_ARCHIVE)));
    }
    let version = view.get("_version").filter(|v| !v.is_null()).cloned();
    Ok(UnpackStart::Proceed(UnpackState { record, version, document }))
}

/// The document is gone: delete its record (if any) and answer `done`; without a record the
/// error of reading the document stands.
fn gone(system: &dyn Host, id: &str, record: Option<String>, e: String) -> Result<Value, String> {
    let record = record.ok_or(e)?;
    system.order(&json!([{ "op": "delete", "id": record }]))?;
    Ok(done(id, DONE_DOCUMENT_GONE))
}
