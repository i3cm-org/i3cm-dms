//! `import {ticket, mediaType, filename?, channel? | room?, source?, title?, documentDate?, sender?,
//! concerns?: [id]} -> {id, duplicateOf?}`
//!
//! Stores a file as a document in one order:
//!
//! 1. Room: the channel's room (read as the carrier), else `room`, else the module room `dms`.
//!    `source` is the former name of `channel` (a scan source is a channel with the same id);
//!    `source` and `channel` with different ids are refused. A channel that does not exist, is no
//!    channel or has no room is `dms.bad_channel`; a paused one `dms.channel_paused`, a retired one
//!    `dms.channel_retired` (an `active` channel takes documents, also one with a fault, and so does
//!    one `failing` under an earlier version). The module's reserved
//!    rooms (the placeholder room `dms-nobody`, the work room) and the rooms of channels (and scan
//!    sources) are refused as `room` (`dms.reserved_room`; a channel's documents come with
//!    `channel`). Objects named in `concerns` that the caller cannot read refuse the import before
//!    anything is written (`dms.concern_not_readable`). The former parameter `upload` is refused
//!    (`dms.bad_params`).
//! 2. In the caller's identity first, so that the kernel checks the caller's rights before the
//!    module touches anything: the document with its attributes, its content from the pickup
//!    ticket and its links to `concerns`.
//! 3. As the carrier: `lastImportAt` of the channel (the kernel holds the channel until the order
//!    ends, so imports into one channel run one after the other and the duplicate check below sees
//!    every import committed before) and the link `channel`. An import that comes through ends the
//!    channel's fault: `dms:ChannelFault` is taken off in the same order, and its task in an order
//!    of its own (refused items, `dms:RejectedCases`, stay). The module writes no `contentHash` any
//!    more (since 0.6.0-alpha.3).
//! 4. Duplicates by the kernel's content hash (`_content.sha256`, hex; the content of every
//!    document, mails left out), searched as the carrier page by page: one in the same channel
//!    (by `channel`, or by `source` for documents stored before 0.6.0) refuses the import
//!    (`dms.duplicate`, the order is rolled back and the ticket stays valid); otherwise the document
//!    points to the original with `duplicateOf`. Ids of other documents are reported only when the
//!    caller may read them. Beyond [`DUPLICATE_PAGES`] pages of documents with the same content the
//!    search stops: the document is stored without `duplicateOf` (a limit of the module never
//!    refuses an item), and only the pages read are checked for the same channel.

use serde_json::{Map, Value, json};

use crate::channel::{bad_channel, closed, may_deliver, not_for_documents, read_channel};
use crate::time::{is_date, parse_rfc3339};
use crate::view::{has_type, listed, strings};
use crate::{
    CHANNEL, CHANNEL_FAULT, DOCUMENT, END_CHANNEL, END_DUPLICATE, END_SOURCE, Host, LINK_CHANNEL, LINK_CONCERNS, LINK_DUPLICATE,
    MAIL_MEDIA_TYPE, bad_param, channel_room, created, error, id_list, is_channel_room, media_type_param, module_room, opt_str,
    reserved_room, reserved_rooms, ticket,
};

/// Documents with the same content read per page and at most this many pages.
const DUPLICATE_PAGE: u32 = 100;
pub const DUPLICATE_PAGES: usize = 100;
/// At most this many objects named in `concerns`.
pub const MAX_CONCERNS: usize = 100;

/// The prefix of the new document's local name: the orders and hooks of a whole order share one
/// namespace of local names, and another module may import twice in one order, so the name is
/// made unique (`local_ref`).
const DOC_REF_PREFIX: &str = "dms-import";

pub fn import(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    // documents of other modules' types never come through a channel: the module's filing rule
    // could not place them; their module imports them and puts them where they belong
    if params.get("types").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "types",
            "import stores documents of dms only",
            "leave out types; a module with types of its own imports its objects itself and records where they arrived",
        ));
    }
    let ticket = ticket(
        params,
        "ticket",
        "upload the file (POST /v1/upload-tokens, then POST to the upload url with Authorization: Upload <token>) and pass the pickup ticket it answers",
    )?;
    let media_type = media_type_param(params, "mediaType")?;
    let filename = opt_str(params, "filename")?;
    let source = opt_str(params, "source")?;
    let channel_param = opt_str(params, "channel")?;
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
    if let (Some(s), Some(c)) = (source, channel_param)
        && s != c
    {
        return Err(bad_param(
            "source",
            "source and channel name different channels",
            "give channel only; source is its former name",
        ));
    }
    let (param, channel) = match (channel_param, source) {
        (Some(c), _) => ("channel", Some(c)),
        (None, Some(s)) => ("source", Some(s)),
        (None, None) => ("channel", None),
    };
    if channel.is_some() && room_param.is_some() {
        return Err(bad_param(
            "room",
            "give either a channel or a room",
            "leave out room; documents of a channel go to its room",
        ));
    }
    if let Some(c) = channel
        && !is_uuid(c)
    {
        return Err(bad_param(param, "not an object id", "give the id of a channel"));
    }

    // 1: the room; one answer for a channel that does not exist and one without a room
    let mut channel_view: Option<Value> = None;
    let room = match channel {
        Some(c) => {
            let (view, ch) = read_channel(system, c).ok_or_else(|| bad_channel(c))?;
            let room = ch.room.clone().ok_or_else(|| bad_channel(c))?;
            // a channel of another module whose import creates other types takes no documents
            // of `dms:import` (mayIngest and myChannels would not offer it for them either)
            if !ch.takes_documents() {
                return Err(not_for_documents(c));
            }
            // the caller's right before the channel's state: who may not deliver learns nothing
            // more than the import itself would tell
            if !may_deliver(caller, &ch) {
                return Err(error(
                    "rights.denied",
                    "importing into the channel needs the right to deliver into it",
                    json!({ "channel": c, "hint": "use the importing account: dms:importer at the channel's room; dms:myChannels lists the channels you may deliver into" }),
                ));
            }
            if let Some(e) = closed(&ch) {
                return Err(e);
            }
            channel_view = Some(view);
            room
        }
        None => match room_param {
            Some(r) => {
                // the reserved rooms, and the room of a channel or a scan source: documents come
                // into it only through `channel`, else its readers would read what does not stem
                // from it. The carrier reads the room for every caller, as an importer does not
                // read it. This tells a caller only whether an id is the room of a channel.
                if system.get(r).is_ok_and(|v| is_channel_room(system, r, &v)) {
                    return Err(channel_room("room", r));
                }
                if reserved_rooms(system)?.iter().any(|x| x == r) {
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
    let doc_ref = crate::local_ref(caller, DOC_REF_PREFIX, &[ticket]);
    let doc_ref = doc_ref.as_str();
    let mut content = json!({ "op": "content", "id": doc_ref, "mediaType": media_type, "ticket": ticket });
    if let Some(f) = filename {
        content["filename"] = json!(f);
    }
    let mut ops = vec![
        json!({ "op": "create", "ref": doc_ref, "room": room, "types": { DOCUMENT: attrs } }),
        content,
    ];
    for c in &concerns {
        ops.push(json!({ "op": "link", "reference": LINK_CONCERNS, "from": doc_ref, "to": c }));
    }
    let doc = created(&caller.order(&Value::Array(ops))?, doc_ref)?;

    // 3: serialize per channel, link it, and take the channel's fault off, as the carrier
    if let (Some(c), Some(cv)) = (channel, &channel_view) {
        // the fields of an earlier version: their fault ends with this import, the refused items
        // are kept
        let (mut ops, legacy) = crate::fault::legacy_ops(c, cv, now, false);
        let faulted = has_type(cv, CHANNEL_FAULT);
        ops.push(json!({ "op": "update", "id": c, "types": { CHANNEL: { "lastImportAt": now } } }));
        ops.push(json!({ "op": "link", "reference": LINK_CHANNEL, "from": doc, "to": c }));
        if faulted {
            ops.push(crate::fault::detach_fault(c));
        }
        system.order(&Value::Array(ops))?;
        // the task goes with the fault, in an order of its own from a fresh read
        if faulted || legacy.activated {
            crate::task::sync(system, crate::task::Kind::Channel, c)?;
        }
    }
    let view = system.get(&doc)?;
    let sha = view
        .get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| error("dms.no_hash", "the kernel reported no hash for the content", json!({ "id": doc })))?;

    // 4: duplicates
    let (others, complete) = duplicates(system, sha, &doc)?;
    if let Some(c) = channel
        && let Some(same) = others
            .iter()
            .find(|v| [END_CHANNEL, END_SOURCE].iter().any(|e| listed(v, e).iter().any(|s| s == c)))
    {
        let mut p = json!({ "hint": "the document was already imported into this channel; nothing to do" });
        if let Some(id) = same.get("id").and_then(Value::as_str).filter(|id| caller.get(id).is_ok()) {
            p["existing"] = json!(id);
        }
        return Err(error("dms.duplicate", "the file was already imported into this channel", p));
    }
    let mut out = json!({ "id": doc });
    // beyond the limit the original is not known for sure: stored without `duplicateOf`
    if let Some(original) = original(&others).filter(|_| complete) {
        system.order(&json!([{ "op": "link", "reference": LINK_DUPLICATE, "from": doc, "to": original }]))?;
        if caller.get(&original).is_ok() {
            out["duplicateOf"] = json!(original);
        }
    }
    Ok(out)
}

/// The condition of the duplicate search: the documents whose current content has the hash `sha`
/// (hex, as the kernel reports it at `content.sha256`), mails left out (their module keeps its own
/// key). The kernel's field, not a copy in an attribute: a redaction that replaces the content
/// rewrites it.
pub fn duplicate_where(sha: &str) -> String {
    format!("_content.sha256 = '{sha}' and not(_content.mediaType = '{MAIL_MEDIA_TYPE}')")
}

/// The other documents with the content hash `sha`, page by page, and whether these are all of
/// them (at most [`DUPLICATE_PAGES`] pages are read).
fn duplicates(system: &dyn Host, sha: &str, doc: &str) -> Result<(Vec<Value>, bool), String> {
    let mut all = vec![];
    let mut after: Option<String> = None;
    for _ in 0..DUPLICATE_PAGES {
        let mut filter = json!({ "where": duplicate_where(sha), "limit": DUPLICATE_PAGE, "references": true });
        if let Some(a) = &after {
            filter["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &filter)?;
        all.extend(page.get("items").and_then(Value::as_array).into_iter().flatten().cloned());
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => return Ok((others(all, doc), true)),
        }
    }
    Ok((others(all, doc), false))
}

fn others(all: Vec<Value>, doc: &str) -> Vec<Value> {
    all.into_iter()
        .filter(|v| v.get("id").and_then(Value::as_str) != Some(doc))
        .collect()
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
