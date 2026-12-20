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
//! A document with the mark `contentPending` (new content its records have not caught up with):
//! a record still on earlier content is left alone, `md` ended or not; the operation that next
//! works on the record resets it ([`catch_up_values`](crate::records::catch_up_values)). The
//! content hook ends `md` so, and never meets a drone's lock. A record that caught up
//! (`caughtUp = true`, as at a frozen document that keeps the mark) is kept in step as without the
//! mark when `md` is written; when `md` is ended under the mark (a rewrite of the content, whose
//! derived texts end), the hook writes no record either: a drone may be working on it under its
//! lock, and an upload never waits for one. Such a record claims an `md` the document no longer
//! has, which makes it stale ([`is_stale`](crate::records::is_stale)): the drone's next write or
//! [`settle`](crate::records::settle) resets it.
//!
//! It writes only what differs, which ends the hook chain. While a drone holds the lock on the
//! record, writing it fails with the kernel's `lock.held`; the module adds a hint.

use serde_json::{Map, Value, json};

use crate::mdplain::{Current, mdplain_ops, note_change};
use crate::records::{CAUGHT_UP, find_records, new_render_record, pending_media, record_media_type, renderable, reset_render_values};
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

    // a marked document: a record that caught up (`caughtUp`, as the work lists read it) is kept
    // in step as any other; one still on earlier content is left alone
    let pending = pending_media(&view).is_some();
    let mut records = find_records(system, RENDER_RECORD, id)?;
    if pending {
        // only a record on the current content: one of earlier content may be under a drone's
        // lock, and an upload never waits for one
        records.retain(|(_, rv)| {
            attribute(rv, RENDER_RECORD, CAUGHT_UP).and_then(Value::as_bool) == Some(true)
                && crate::records::judge(rv, RENDER_RECORD, &view) == crate::records::Input::Same
        });
    }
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
            if !values.is_empty() {
                ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: values } }));
            }
        }
        // under the mark nothing is reset here (see above)
        (Some(_), None) if pending => {}
        (Some((r, rv)), None) => {
            let m = media
                .clone()
                .or_else(|| attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str).map(String::from))
                .unwrap_or_default();
            let reset = reset_render_values(&m, crate::view::content_sha(&view));
            // the hash alone is no reason to write: it follows with the next reset or result
            let differs = reset
                .iter()
                .filter(|(k, _)| k.as_str() != "inputSha256")
                .any(|(k, want)| attribute(rv, RENDER_RECORD, k).unwrap_or(&Value::Null) != want);
            if differs {
                ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: reset } }));
            }
        }
        (None, md) if !pending && renderable(media.as_deref()) => {
            ops.extend(new_render_record(
                id,
                media.as_deref().unwrap_or(""),
                md.is_some(),
                crate::view::content_sha(&view),
            ));
        }
        (None, _) => {}
    }
    // `md` written on any way: a rendering given up is no longer, and its task goes; this hook
    // owns that write for every way `md` is stored. From a fresh read, in an order of its own
    let record = records.first().map(|(r, _)| r.clone());
    let sync = |out: &mut Value| -> Result<(), String> {
        if let Some(r) = &record {
            crate::task::answer(out, crate::task::sync(system, crate::task::Kind::Render, r)?);
        }
        Ok(())
    };
    if ops.is_empty() {
        let mut out = json!({ "changed": false });
        sync(&mut out)?;
        return Ok(out);
    }
    system
        .order(&Value::Array(ops))
        .map_err(|e| with_hint(e, "lock.held", HINT_RENDERING))?;
    let mut out = json!({ "changed": true, "md": md.is_some() });
    sync(&mut out)?;
    Ok(out)
}
