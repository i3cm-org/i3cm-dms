//! `import {ticket, mediaType, filename?, source? | room?, title?, documentDate?, sender?,
//! concerns?: [id]} -> {id, duplicateOf?}`
//!
//! Stores a file as a document in one order:
//!
//! 1. Room: the scan source's room (read as the carrier), else `room`, else the module room `dms`.
//!    The module's reserved rooms (the placeholder room `dms-nobody`, the work room) and the rooms
//!    of scan sources are refused as `room` (`dms.reserved_room`; a source's documents come with
//!    `source`). Objects named in `concerns` that the caller cannot read refuse
//!    the import before anything is written (`dms.concern_not_readable`). The former parameter
//!    `upload` is refused (`dms.bad_params`).
//! 2. In the caller's identity first, so that the kernel checks the caller's rights before the
//!    module touches anything: the document with its attributes, its content from the pickup
//!    ticket and its links to `concerns`.
//! 3. As the carrier: `lastImportAt` of the scan source (the kernel holds the source until the order
//!    ends, so imports into one source run one after the other and the duplicate check below sees
//!    every import committed before), the link to the source, and `contentHash` from the content's
//!    hash as the kernel reports it.
//! 4. Duplicates by `contentHash`, searched as the carrier page by page: one from the same source
//!    refuses the import (`dms.duplicate`, the order is rolled back and the ticket stays valid);
//!    otherwise the document points to the original with `duplicateOf`. Ids of other documents are
//!    reported only when the caller may read them.

use serde_json::{Map, Value, json};

use crate::time::{is_date, parse_rfc3339};
use crate::view::{attribute, listed, strings};
use crate::{
    DOCUMENT, END_DUPLICATE, END_ROOM, END_SCAN_SOURCE, END_SOURCE, HASH_PREFIX, Host, LINK_CONCERNS, LINK_DUPLICATE, LINK_SOURCE,
    SCAN_SOURCE, bad_param, created, error, id_list, media_type_param, module_room, opt_str, reserved_room, reserved_rooms, ticket,
};

/// Documents with the same content read per page and at most this many pages.
const DUPLICATE_PAGE: u32 = 100;
const DUPLICATE_PAGES: usize = 100;
/// At most this many objects named in `concerns`.
pub const MAX_CONCERNS: usize = 100;

/// The local name of the new document; the orders and hooks of a call share one namespace of
/// local names, and a call imports one document.
const DOC_REF: &str = "dms-import";

pub fn import(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let ticket = ticket(
        params,
        "ticket",
        "upload the file (POST /v1/upload-tokens, then POST to the upload url with Authorization: Upload <token>) and pass the pickup ticket it answers",
    )?;
    let media_type = media_type_param(params, "mediaType")?;
    let filename = opt_str(params, "filename")?;
    let source = opt_str(params, "source")?;
    let room_param = opt_str(params, "room")?;
    let title_param = opt_str(params, "title")?;
    let sender = opt_str(params, "sender")?;
    let document_date = opt_str(params, "documentDate")?;
    let concerns = id_list(params, "concerns", MAX_CONCERNS, "link the rest in a later order")?;
    if document_date.is_some_and(|d| !is_date(d)) {
        return Err(bad_param(
            "documentDate",
            "the document date is not a day of the calendar",
            "give the date as YYYY-MM-DD",
        ));
    }
    if source.is_some() && room_param.is_some() {
        return Err(bad_param(
            "room",
            "give either a scan source or a room",
            "leave out room; documents of a source go to its room",
        ));
    }
    if let Some(src) = source
        && !is_uuid(src)
    {
        return Err(bad_param("source", "not an object id", "give the id of a scan source"));
    }

    // 1: the room; one answer for a source that does not exist and one without a room
    let room = match source {
        Some(src) => system
            .get(src)
            .ok()
            .and_then(|v| listed(&v, END_ROOM).into_iter().next())
            .ok_or_else(|| {
                error(
                    "dms.bad_source",
                    "no scan source with its own room under this id",
                    json!({ "source": src, "hint": "give the id of a scan source created with dms:createScanSource" }),
                )
            })?,
        None => match room_param {
            Some(r) => {
                // the reserved rooms, and the room of a scan source: documents come into it only
                // through `source`, else its readers would read what does not stem from it. The
                // carrier reads the room for every caller, as an importer does not read it. This
                // tells a caller only whether an id is the room of a scan source.
                let source_room = system.get(r).is_ok_and(|v| !listed(&v, END_SCAN_SOURCE).is_empty());
                if source_room || reserved_rooms(system)?.iter().any(|x| x == r) {
                    return Err(reserved_room("room", r));
                }
                r.to_string()
            }
            None => module_room(caller)?,
        },
    };

    // every object named in `concerns` must be readable for the caller (linking needs it); say so
    // before anything is written
    for c in &concerns {
        if caller.get(c).is_err() {
            return Err(error(
                "dms.concern_not_readable",
                "an object named in concerns cannot be read by the caller",
                json!({ "concern": c, "hint": "leave concerns out and link them later as a clerk, or give the importing account read on them" }),
            ));
        }
    }

    // 2: the document in the caller's identity
    let mut attrs = Map::new();
    attrs.insert("title".into(), json!(title(title_param, filename, now)));
    if let Some(d) = document_date {
        attrs.insert("documentDate".into(), json!(d));
    }
    if let Some(v) = sender {
        attrs.insert("sender".into(), json!(v));
    }
    let mut content = json!({ "op": "content", "id": DOC_REF, "mediaType": media_type, "ticket": ticket });
    if let Some(f) = filename {
        content["filename"] = json!(f);
    }
    let mut ops = vec![
        json!({ "op": "create", "ref": DOC_REF, "room": room, "types": { DOCUMENT: attrs } }),
        content,
    ];
    for c in &concerns {
        ops.push(json!({ "op": "link", "reference": LINK_CONCERNS, "from": DOC_REF, "to": c }));
    }
    let doc = created(&caller.order(&Value::Array(ops))?, DOC_REF)?;

    // 3: serialize per source, link it, and the duplicate key, as the carrier
    if let Some(src) = source {
        system.order(&json!([
            { "op": "update", "id": src, "types": { SCAN_SOURCE: { "lastImportAt": now } } },
            { "op": "link", "reference": LINK_SOURCE, "from": doc, "to": src },
        ]))?;
    }
    let view = system.get(&doc)?;
    let sha = view
        .get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| error("dms.no_hash", "the kernel reported no hash for the content", json!({ "id": doc })))?;
    let hash = format!("{HASH_PREFIX}{sha}");
    if attribute(&view, DOCUMENT, "contentHash").and_then(Value::as_str) != Some(hash.as_str()) {
        system.order(&json!([{ "op": "update", "id": doc, "types": { DOCUMENT: { "contentHash": hash } } }]))?;
    }

    // 4: duplicates
    let others = duplicates(system, &hash, &doc)?;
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

/// All other documents with this `contentHash`, page by page.
fn duplicates(system: &dyn Host, hash: &str, doc: &str) -> Result<Vec<Value>, String> {
    let mut all = vec![];
    let mut after: Option<String> = None;
    for _ in 0..DUPLICATE_PAGES {
        let mut filter = json!({ "where": format!("contentHash = '{hash}'"), "limit": DUPLICATE_PAGE, "references": true });
        if let Some(a) = &after {
            filter["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &filter)?;
        all.extend(page.get("items").and_then(Value::as_array).into_iter().flatten().cloned());
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => {
                return Ok(all
                    .into_iter()
                    .filter(|v| v.get("id").and_then(Value::as_str) != Some(doc))
                    .collect());
            }
        }
    }
    Err(error(
        "dms.too_many_duplicates",
        "too many documents with the same content to check",
        json!({ "hint": "more than 10,000 documents have this content; it is not imported again" }),
    ))
}

/// The original among documents with the same content: one without `duplicateOf`, the oldest by
/// time (not by string), on a tie the smallest id; if all point to an original, that one (a star,
/// never a chain).
fn original(others: &[Value]) -> Option<String> {
    let mut roots: Vec<((i64, u32), &str)> = others
        .iter()
        .filter(|v| listed(v, END_DUPLICATE).is_empty())
        .filter_map(|v| {
            let at = v
                .get("created_at")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339)
                .unwrap_or((i64::MAX, 0));
            Some((at, v.get("id")?.as_str()?))
        })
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
fn title(title: Option<&str>, filename: Option<&str>, now: &str) -> String {
    title
        .or(filename)
        .map(String::from)
        .unwrap_or_else(|| format!("Document {}", now.get(..10).unwrap_or(now)))
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx` in hex.
fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
