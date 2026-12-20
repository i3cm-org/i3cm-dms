//! Hook `onText`: runs after `dms:md` of a document was written or ended, on every way (the
//! operations of this module, the kernel's `text` operation, `PUT …/texts/…`, views), as the
//! module's carrier `system`:
//!
//! * `md` written: `mdplain` is cut from it ([`mdplain`](crate::mdplain)) and written when it
//!   differs; the rendering record says `hasMd = true`, and notes in `mdNote` when `md` is too
//!   large to cut.
//! * `md` ended: `mdplain` is ended; the rendering record is reset ([`reset_render_values`]), so
//!   that the document is back in its work list, whoever ended `md`. A document without a record
//!   whose media type a tool family handles gets one.
//!
//! It writes only what differs, which ends the hook chain. While a drone holds the lock on the
//! record, writing it fails with the kernel's `lock.held`; the module adds a hint.

use serde_json::{Map, Value, json};

use crate::mdplain::{Current, mdplain_ops, note_change};
use crate::records::{find_records, new_render_record, record_media_type, renderable, reset_render_values};
use crate::view::{attribute, has_text, is_mail};
use crate::{Host, RENDER_RECORD, TEXT_MD, TEXT_MDPLAIN, error, is_not_found, with_hint};

/// The hint for a write that meets a drone's lock on the record.
pub const HINT_RENDERING: &str = "the document is being rendered; try again when the renderer's lock is released";

pub fn on_text(system: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Ok(json!({ "changed": false, "reason": "gone" })),
        Err(e) => return Err(e),
    };
    let md = if has_text(&view, TEXT_MD) {
        Some(system.text(id, TEXT_MD)?)
    } else {
        None
    };
    let current_text = if has_text(&view, TEXT_MDPLAIN) {
        Some(system.text(id, TEXT_MDPLAIN)?)
    } else {
        None
    };
    let current = match &current_text {
        Some(t) => Current::Text(t),
        None => Current::Absent,
    };
    let mut ops = mdplain_ops(id, md.as_deref(), current, None);

    let records = find_records(system, RENDER_RECORD, id)?;
    let media = if is_mail(&view) { None } else { record_media_type(&view) };
    match (records.first(), &md) {
        (Some((r, rv)), Some(md)) => {
            let mut values = Map::new();
            if attribute(rv, RENDER_RECORD, "hasMd").and_then(Value::as_bool) != Some(true) {
                values.insert("hasMd".into(), json!(true));
            }
            let note = attribute(rv, RENDER_RECORD, "mdNote").and_then(Value::as_str);
            if let Some(change) = note_change(Some(md.as_str()), note) {
                values.insert("mdNote".into(), change);
            }
            // `md` written on any way: a rendering given up is no longer, and its task goes
            let task = crate::task::record_task_ops(RENDER_RECORD, r, rv, &values, Some(&view));
            if !values.is_empty() {
                ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: values } }));
            }
            ops.extend(task);
        }
        (Some((r, rv)), None) => {
            let m = media
                .clone()
                .or_else(|| attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str).map(String::from))
                .unwrap_or_default();
            let reset = reset_render_values(&m);
            let differs = reset
                .iter()
                .any(|(k, want)| attribute(rv, RENDER_RECORD, k).unwrap_or(&Value::Null) != want);
            let task = crate::task::record_task_ops(RENDER_RECORD, r, rv, &reset, Some(&view));
            if differs {
                ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: reset } }));
            }
            ops.extend(task);
        }
        (None, md) if renderable(media.as_deref()) => {
            ops.extend(new_render_record(id, media.as_deref().unwrap_or(""), md.is_some()));
        }
        (None, _) => {}
    }
    if ops.is_empty() {
        return Ok(json!({ "changed": false }));
    }
    system
        .order(&Value::Array(ops))
        .map_err(|e| with_hint(e, "lock.held", HINT_RENDERING))?;
    Ok(json!({ "changed": true, "md": md.is_some() }))
}
