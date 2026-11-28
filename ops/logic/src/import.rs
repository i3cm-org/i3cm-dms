//! `import {upload, mediaType, filename?, source?, room?, title?, documentDate?, sender?,
//! concerns?: [id]} -> {id, duplicateOf?}`
//!
//! Stores a file as a document in one order:
//!
//! 1. With `source`, first, as the carrier: `lastImportAt` of the scan source is set. The kernel
//!    holds the source until the order ends, so imports into one source run one after the other and
//!    the duplicate check below sees every import before.
//! 2. Room: the scan source's room, else `room`.
//! 3. In the caller's identity: the document with its attributes, its content from the upload and
//!    its links to `concerns`. As the carrier: the link to the source and `contentHash` from the
//!    content's hash as the kernel reports it.
//! 4. Duplicates by `contentHash`, searched as the carrier: one from the same source refuses the
//!    import (`dms.duplicate`, the order is rolled back and the upload stays unused); otherwise the
//!    document points to the original with `duplicateOf`. Ids of other documents are reported only
//!    when the caller may read them.

use serde_json::{Map, Value, json};

use crate::view::{attribute, listed, strings};
use crate::{
    DOCUMENT, END_DUPLICATE, END_ROOM, END_SOURCE, HASH_PREFIX, Host, LINK_CONCERNS, LINK_DUPLICATE, LINK_SOURCE, SCAN_SOURCE, bad_param,
    created, error, required, str_param,
};

/// Duplicates read per import; more documents with the same content are not expected.
const DUPLICATE_LIMIT: u32 = 200;
/// At most this many objects named in `concerns`.
const MAX_CONCERNS: usize = 100;

pub fn import(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let upload = required(params, "upload", "upload the file with POST /v1/uploads and pass its handle")?;
    let media_type = normalize_media_type(required(
        params,
        "mediaType",
        "give the media type of the file, e.g. application/pdf",
    )?);
    let filename = str_param(params, "filename");
    let source = str_param(params, "source");
    let concerns = id_list(params, "concerns")?;
    if let Some(d) = str_param(params, "documentDate")
        && !is_date(d)
    {
        return Err(bad_param(
            "documentDate",
            "the document date is not a date",
            "give the date as YYYY-MM-DD",
        ));
    }

    // 1 and 2: serialize per source, choose the room
    let room = match source {
        Some(src) => {
            system.order(&json!([{ "op": "update", "id": src, "types": { SCAN_SOURCE: { "lastImportAt": now } } }]))?;
            let view = system.get(src)?;
            listed(&view, END_ROOM).into_iter().next().ok_or_else(|| {
                error(
                    "dms.source_without_room",
                    "the scan source has no room",
                    json!({ "source": src, "hint": "create scan sources with dms:createScanSource" }),
                )
            })?
        }
        None => required(
            params,
            "room",
            "give a scan source or the id of the room for the document (the module room until the kernel resolves it by name)",
        )?
        .to_string(),
    };

    // 3: the document in the caller's identity
    let mut attrs = Map::new();
    attrs.insert("title".into(), json!(title(params, filename, now)));
    for name in ["documentDate", "sender"] {
        if let Some(v) = str_param(params, name) {
            attrs.insert(name.into(), json!(v));
        }
    }
    let mut content = json!({ "op": "content", "id": "d", "mediaType": media_type, "upload": upload });
    if let Some(f) = filename {
        content["filename"] = json!(f);
    }
    let mut ops = vec![
        json!({ "op": "create", "ref": "d", "room": room, "types": { DOCUMENT: attrs } }),
        content,
    ];
    for c in &concerns {
        ops.push(json!({ "op": "link", "reference": LINK_CONCERNS, "from": "d", "to": c }));
    }
    let doc = created(&caller.order(&Value::Array(ops))?, "d")?;

    // the link to the source and the duplicate key as the carrier
    if let Some(src) = source {
        system.order(&json!([{ "op": "link", "reference": LINK_SOURCE, "from": doc, "to": src }]))?;
    }
    let view = system.get(&doc)?;
    let sha = view
        .get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| error("dms.no_hash", "the kernel reported no hash for the content", json!({ "id": doc })))?;
    let hash = format!("{HASH_PREFIX}{sha}");
    if attribute(&view, DOCUMENT, "contentHash").and_then(Value::as_str) != Some(hash.as_str()) {
        system.order(&json!([{ "op": "update", "id": doc, "types": { DOCUMENT: { "contentHash": hash } } }]))?;
    }

    // 4: duplicates
    let found = system.query(
        DOCUMENT,
        &json!({ "where": format!("contentHash = '{}'", hash.replace('\'', "")), "limit": DUPLICATE_LIMIT, "references": true }),
    )?;
    let others: Vec<&Value> = found
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| v.get("id").and_then(Value::as_str) != Some(doc.as_str()))
        .collect();
    if let Some(src) = source
        && let Some(same) = others.iter().find(|v| listed(v, END_SOURCE).iter().any(|s| s == src))
    {
        let mut p = json!({ "hint": "the document was already imported from this source; nothing to do" });
        if let Some(id) = same.get("id").and_then(Value::as_str).filter(|id| caller.get(id).is_ok()) {
            p["existing"] = json!(id);
        }
        return Err(error("dms.duplicate", "the file was already imported from this scan source", p));
    }
    let mut out = json!({ "id": doc });
    if let Some(original) = original(&others) {
        system.order(&json!([{ "op": "link", "reference": LINK_DUPLICATE, "from": doc, "to": original }]))?;
        if caller.get(&original).is_ok() {
            out["duplicateOf"] = json!(original);
        }
    }
    Ok(out)
}

/// The original among documents with the same content: one without `duplicateOf`, the oldest, on a
/// tie the smallest id; if all point to an original, that one (a star, never a chain).
fn original(others: &[&Value]) -> Option<String> {
    let mut roots: Vec<(&str, &str)> = others
        .iter()
        .filter(|v| listed(v, END_DUPLICATE).is_empty())
        .filter_map(|v| Some((v.get("created_at").and_then(Value::as_str).unwrap_or(""), v.get("id")?.as_str()?)))
        .collect();
    roots.sort();
    if let Some((_, id)) = roots.first() {
        return Some(id.to_string());
    }
    others
        .iter()
        .find_map(|v| strings(v.get("references").and_then(|r| r.get(END_DUPLICATE))).into_iter().next())
}

/// `title`, else the file name, else "Document <date>".
fn title(params: &Value, filename: Option<&str>, now: &str) -> String {
    str_param(params, "title")
        .or(filename)
        .map(String::from)
        .unwrap_or_else(|| format!("Document {}", now.get(..10).unwrap_or(now)))
}

/// Lower case, without parameters (`text/plain; charset=utf-8` -> `text/plain`), as the filters
/// compare it.
pub fn normalize_media_type(m: &str) -> String {
    m.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

fn id_list(params: &Value, name: &str) -> Result<Vec<String>, String> {
    let Some(v) = params.get(name).filter(|v| !v.is_null()) else {
        return Ok(vec![]);
    };
    let a = v
        .as_array()
        .ok_or_else(|| bad_param(name, "expected a list of ids", "give a JSON array of object ids"))?;
    let mut out: Vec<String> = vec![];
    for id in a.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
        if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    }
    if out.len() > MAX_CONCERNS {
        return Err(bad_param(name, "too many ids", "link the rest in a later order"));
    }
    Ok(out)
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}
