//! Hook `onContent`: runs after new content of a `dms:Document` (also of subtypes), on every way of
//! writing content, as the module's carrier.
//!
//! * No content, content without a hash, a mail (`message/rfc822`), or a `contentHash` with another
//!   prefix than `sha256:`: nothing to do, the owning module keeps that hash.
//! * `contentHash` equal to the content's hash: nothing to do (this also ends the hook chain).
//! * No `contentHash` yet (first content): set it.
//! * Another `sha256:` hash (content replaced): set the new hash, end `md` and `mdplain`, delete the
//!   images, detach the rendition record and end the link `duplicateOf` (the content differs now);
//!   of an archive also delete its parts through [`plan_delete_parts`] (at most
//!   [`PARTS_PER_CALL`] documents, leaves first, only documents bound to the archive by
//!   `container`; frozen parts are kept) and detach the unpacking record; all in the same order.
//!   Parts left over (`partsMore`, or frozen parts kept: `partsKept`) end the hook without an
//!   error; the archive then keeps (or gets) `unpackState` `started`, so it stays off the
//!   unpackers' list until a clerk has deleted the leftovers (found by `archiveId`) and ended
//!   `unpackState`. Without leftovers `started` is ended, and the new archive is unpacked again.

use serde_json::{Value, json};

use crate::parts::{PARTS_PER_CALL, plan_delete_parts};
use crate::view::{all_ends, attribute, has_text, has_type, is_mail, listed};
use crate::{DOCUMENT, END_DUPLICATE, END_IMAGES, END_PARTS, HASH_PREFIX, Host, RENDITION, TEXT_MD, TEXT_MDPLAIN, UNPACK, error};

pub fn on_content(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    let view = host.get(id)?;
    let Some(content) = view.get("content").filter(|c| c.is_object()) else {
        return Ok(unchanged("no content"));
    };
    if is_mail(&view) {
        return Ok(unchanged("mail"));
    }
    let Some(sha) = content.get("sha256").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Ok(unchanged("no hash"));
    };
    let new_hash = format!("{HASH_PREFIX}{sha}");
    let old_hash = attribute(&view, DOCUMENT, "contentHash")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    match old_hash {
        Some(h) if h == new_hash => return Ok(unchanged("same content")),
        Some(h) if !h.starts_with(HASH_PREFIX) => return Ok(unchanged("hash of another method")),
        _ => {}
    }
    let replaced = old_hash.is_some();
    let state = attribute(&view, DOCUMENT, "unpackState").and_then(Value::as_str);
    let mut ops = vec![json!({ "op": "update", "id": id, "types": { DOCUMENT: { "contentHash": new_hash } } })];
    let mut images = vec![];
    let mut parts = crate::parts::Parts::default();
    if replaced {
        for text in [TEXT_MD, TEXT_MDPLAIN] {
            if has_text(&view, text) {
                ops.push(json!({ "op": "text", "id": id, "textType": text, "content": null }));
            }
        }
        images = all_ends(host, id, &view, END_IMAGES)?;
        for image in &images {
            ops.push(json!({ "op": "delete", "id": image }));
        }
        if has_type(&view, RENDITION) {
            ops.push(json!({ "op": "detach", "id": id, "type": RENDITION }));
        }
        if !all_ends(host, id, &view, END_PARTS)?.is_empty() {
            parts = plan_delete_parts(host, id, PARTS_PER_CALL)?;
            ops.extend(parts.ops.iter().cloned());
        }
        if has_type(&view, UNPACK) {
            ops.push(json!({ "op": "detach", "id": id, "type": UNPACK }));
        }
        if !listed(&view, END_DUPLICATE).is_empty() {
            ops.push(json!({ "op": "unlink", "id": id, "end": END_DUPLICATE }));
        }
    }
    if replaced {
        let values = &mut ops[0]["types"][DOCUMENT];
        if parts.more || parts.kept > 0 {
            // parts are left over: the archive stays off the unpackers' list until a clerk has
            // cleared them and ended `unpackState`; an archive waiting for its own archive waits on
            if state.is_none() {
                values["unpackState"] = json!("started");
            }
        } else if state == Some("started") {
            // a new archive is unpacked again
            values["unpackState"] = Value::Null;
        }
    }
    host.order(&Value::Array(ops))?;
    Ok(
        json!({ "changed": true, "replaced": replaced, "contentHash": new_hash, "imagesDeleted": images.len(), "partsDeleted": parts.deleted, "partsKept": parts.kept, "partsMore": parts.more }),
    )
}

fn unchanged(reason: &str) -> Value {
    json!({ "changed": false, "reason": reason })
}
