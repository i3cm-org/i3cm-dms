//! Hook `onContent`: runs after new content of a `dms:Document` (also of subtypes), on every way of
//! writing content, as the module's carrier.
//!
//! * No content, a mail (`message/rfc822`), or a `contentHash` with another prefix than `sha256:`:
//!   nothing to do, the owning module keeps that hash.
//! * `contentHash` equal to the content's hash: nothing to do (this also ends the hook chain).
//! * No `contentHash` yet (first content): set it.
//! * Another `sha256:` hash (content replaced): set the new hash, end `md` and `mdplain`, delete the
//!   images and detach the rendition record, all in the same order.

use serde_json::{Value, json};

use crate::{DOCUMENT, END_IMAGES, HASH_PREFIX, Host, RENDITION, TEXT_MD, TEXT_MDPLAIN, error};

/// Ids read per call of `ends` when an object has more images than `get` lists.
const PAGE: u32 = 500;

/// Media type of mails; their content is the original message and its hash is the mail's own.
const MAIL_MEDIA_TYPE: &str = "message/rfc822";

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
    if content
        .get("mediaType")
        .and_then(Value::as_str)
        .is_some_and(|m| m.eq_ignore_ascii_case(MAIL_MEDIA_TYPE))
    {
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
    let mut ops = vec![json!({ "op": "update", "id": id, "types": { DOCUMENT: { "contentHash": new_hash } } })];
    let replaced = old_hash.is_some();
    let mut images = vec![];
    if replaced {
        for text in [TEXT_MD, TEXT_MDPLAIN] {
            if has_text(&view, text) {
                ops.push(json!({ "op": "text", "id": id, "textType": text, "content": null }));
            }
        }
        images = image_ids(host, id, &view)?;
        for image in &images {
            ops.push(json!({ "op": "delete", "id": image }));
        }
        if has_type(&view, RENDITION) {
            ops.push(json!({ "op": "detach", "id": id, "type": RENDITION }));
        }
    }
    host.order(&Value::Array(ops))?;
    Ok(json!({ "changed": true, "replaced": replaced, "contentHash": new_hash, "imagesDeleted": images.len() }))
}

fn unchanged(reason: &str) -> Value {
    json!({ "changed": false, "reason": reason })
}

/// Value of an attribute in the part of `type_` of an object view.
fn attribute<'a>(view: &'a Value, type_: &str, name: &str) -> Option<&'a Value> {
    view.get("parts")?
        .as_array()?
        .iter()
        .find(|p| p.get("type").and_then(Value::as_str) == Some(type_))?
        .get("attributes")?
        .get(name)
        .filter(|v| !v.is_null())
}

fn has_text(view: &Value, text_type: &str) -> bool {
    view.get("texts")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(text_type)))
}

fn has_type(view: &Value, type_: &str) -> bool {
    view.get("types")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(type_)))
}

/// All images of the document: from the view, or page by page when the view lists only the first.
fn image_ids(host: &dyn Host, id: &str, view: &Value) -> Result<Vec<String>, String> {
    let truncated = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(END_IMAGES)));
    if !truncated {
        return Ok(strings(view.get("references").and_then(|r| r.get(END_IMAGES))));
    }
    let mut all = vec![];
    loop {
        let page = strings(Some(&host.ends(id, END_IMAGES, all.len() as u32, PAGE)?));
        let n = page.len();
        all.extend(page);
        if n < PAGE as usize {
            return Ok(all);
        }
    }
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}
