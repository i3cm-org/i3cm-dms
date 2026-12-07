//! Archives: an unpacker takes an archive from the named filter `needsUnpack`, stores its files as
//! parts of it with `addParts`, group by group, and closes the attempt with `finishUnpack`.
//!
//! `addParts {id, parts: [{ticket, mediaType, path, size, filename?}], contentHash?, tool?, toolVersion?} ->
//! {parts: [{path, id}]}`
//!
//! * at most 50 parts per call; `path` is the file's path in the archive with `/`: not empty, no
//!   leading `/`, no empty, `.` or `..` segment, no backslash, no control characters, at most 1024
//!   bytes, unique in the call; `size` is the unpacked size in bytes; `filename` defaults to the
//!   last segment of `path`, made a plain file name; `ticket` is a pickup ticket (the former name
//!   `upload` is refused, `dms.bad_params`);
//! * the archive (`id`) must have content of an archive media type ([`ARCHIVES`]) and no closed
//!   attempt (`ok`, `empty`, `skipped`: `dms.unpack_closed`); a path the archive already has a part
//!   for refuses the call (`dms.duplicate_part`, 409, with `params.existing: [{path, id}]`); an
//!   archive inside another waits until the outermost one has an unpacking record
//!   (`dms.outermost_not_unpacked`) that is not `partial` (`dms.outermost_in_progress`, 409), and
//!   until every archive between is finished (`dms.container_in_progress`, 409); an archive with
//!   `unpackState` `waiting` is refused (`dms.archive_waiting`, 409); with `contentHash` the content
//!   must still be that one (`dms.content_changed`, 409); all before anything is written;
//! * the whole tree of an outermost archive (its parts, the parts of archives among them, and so
//!   on) holds at most 10 000 parts and 4 GiB (`dms.too_many_parts`, 422);
//! * then, in the caller's identity and bound to the version of the archive read before, the
//!   unpacking record `dms:UnpackAttempt` with `partial` and the counts; as the carrier `system`:
//!   the parts (documents in the archive's first room, listed by the kernel in all its rooms, with
//!   `archivePath` and `archiveId`, content from the caller's pickup tickets, linked to the archive as
//!   `container`) and the counts of the tree on the outermost archive. Parts inherit the rights of
//!   their archive and go with it. The archive gets `unpackState` `started`, which keeps it off the
//!   work list for good (a lock would take all its parts); a part that is an archive itself gets
//!   `waiting` until this archive is finished.
//!
//! `finishUnpack {id, outcome, contentHash?, tool?, toolVersion?, total?, note?, md?, mdplain?} -> {id, tries}`
//!
//! * `outcome`: `ok` (every readable file is a part), `empty` (no files; refused when parts were
//!   stored, `dms.unpack_outcome`), `skipped` (not unpacked
//!   or not completely; the reason in `note`), `failed` (a broken archive; the filter offers an
//!   archive without parts again until the third try);
//! * `md` (the table of contents) only with `ok` or `skipped`; `mdplain` defaults to `md`; an
//!   earlier table of contents is replaced; no `data:` URI;
//! * refused on a closed attempt (`dms.unpack_closed`), on a `waiting` archive and on other content
//!   than `contentHash` names, as `addParts`; writes the record in the caller's identity
//!   (bound to the version read), the texts as the carrier, and ends `waiting` on the archives
//!   inside, which then go to the work list.

use serde_json::{Map, Value, json};

use crate::render::{has_data_uri, is_plain_name};
use crate::view::{attribute, has_type, listed, media_type, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_PARTS, HASH_PREFIX, Host, LINK_CONTAINER, TEXT_MD, TEXT_MDPLAIN, UNPACK, bad_param, created, error,
    media_type_param, opt_str, opt_text, quote, required, ticket,
};

/// The media types the unpackers take, as in the named filter `needsUnpack` of `module.ts`.
pub const ARCHIVES: [&str; 7] = [
    "application/zip",
    "application/x-zip-compressed",
    "application/x-tar",
    "application/gzip",
    "application/x-gzip",
    "application/x-gtar",
    "application/x-compressed-tar",
];
/// Parts per call of `addParts`.
pub const MAX_PARTS_PER_CALL: usize = 50;
/// Parts of the whole tree of an outermost archive.
pub const MAX_TREE_PARTS: i64 = 10_000;
/// Unpacked bytes of the whole tree of an outermost archive (4 GiB).
pub const MAX_TREE_BYTES: i64 = 4 << 30;
/// Longest path in bytes.
const MAX_PATH_BYTES: usize = 1024;
/// Levels followed up the `container` chain (a guard; unpackers stop far earlier).
const MAX_DEPTH: usize = 16;
/// Pages of the duplicate search.
const PAGE: u32 = 500;
const PAGES: usize = 20;
/// Longest note kept.
const MAX_NOTE_CHARS: usize = 2000;

const OUTCOMES: [&str; 4] = ["ok", "empty", "skipped", "failed"];

struct NewPart<'a> {
    ticket: &'a str,
    media_type: String,
    path: &'a str,
    size: i64,
    filename: String,
}

pub fn add_parts(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the archive")?;
    let tool = opt_str(params, "tool")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let parts = parts(params)?;

    caller.get(id)?;
    let view = system.get(id)?;
    archive_check(&view, id)?;
    content_check(&view, id, params)?;
    // parts follow their whole: created in its first room, the kernel lists them in all of them
    let room = rooms_of(&view).into_iter().next().ok_or_else(|| {
        error(
            "dms.order_result",
            "the kernel reported no room for the archive",
            json!({ "id": id }),
        )
    })?;

    open_check(&view, id)?;
    waiting_check(&view, id)?;

    // the tree: the archive and the archives above it, up to the outermost
    let chain = chain(system, id, &view)?;
    let (top_id, top_view) = chain.last().map(|(i, v)| (i.as_str(), v)).unwrap_or((id, &view));
    if top_id != id {
        match attribute(top_view, UNPACK, "unpackOutcome").and_then(Value::as_str) {
            None => {
                return Err(error(
                    "dms.outermost_not_unpacked",
                    "the outermost archive has no unpacking record to count the tree on",
                    json!({ "id": id, "outermost": top_id, "hint": "unpack the outermost archive first; this archive waits" }),
                ));
            }
            Some("partial") => {
                return Err(error(
                    "dms.outermost_in_progress",
                    "the outermost archive is still being unpacked",
                    json!({ "id": id, "outermost": top_id, "hint": "release the lock without a report; the archive comes back when the outermost one is finished" }),
                ));
            }
            Some(_) => {}
        }
    }
    // the archives between this one and the outermost are finished as well
    for (c, v) in chain.iter().take(chain.len().saturating_sub(1)) {
        if matches!(
            attribute(v, UNPACK, "unpackOutcome").and_then(Value::as_str),
            None | Some("partial")
        ) {
            return Err(error(
                "dms.container_in_progress",
                "an archive this one is a part of is not finished",
                json!({ "id": id, "container": c, "hint": "release the lock without a report; the archive comes back when that one is finished" }),
            ));
        }
    }
    let new_parts = parts.len() as i64;
    // each size is at most MAX_TREE_BYTES and there are at most 50: no overflow
    let new_bytes: i64 = parts.iter().map(|p| p.size).sum();
    let tree_parts = count(top_view, "unpackTreeParts") + new_parts;
    let tree_bytes = count(top_view, "unpackTreeBytes").saturating_add(new_bytes);
    if tree_parts > MAX_TREE_PARTS || tree_bytes > MAX_TREE_BYTES {
        return Err(error(
            "dms.too_many_parts",
            "the archive and the archives around it would hold too many parts or bytes",
            json!({ "id": id, "outermost": top_id, "parts": tree_parts, "bytes": tree_bytes,
                    "maxParts": MAX_TREE_PARTS, "maxBytes": MAX_TREE_BYTES,
                    "hint": "close the archive with finishUnpack, outcome skipped and note archive.limit" }),
        ));
    }

    // paths the archive has parts for already
    let existing = existing(system, id, &view, &parts)?;
    if !existing.is_empty() {
        return Err(error(
            "dms.duplicate_part",
            "the archive has parts for some of these paths already",
            json!({ "id": id, "existing": existing.iter().map(|(p, i)| json!({ "path": p, "id": i })).collect::<Vec<_>>(),
                    "hint": "leave these parts out and send the rest again" }),
        ));
    }

    // the record in the caller's identity, bound to the version read
    let attached = has_type(&view, UNPACK);
    let mut values = Map::new();
    values.insert("unpackOutcome".into(), json!("partial"));
    values.insert("unpackParts".into(), json!(count(&view, "unpackParts") + new_parts));
    values.insert("unpackBytes".into(), json!(count(&view, "unpackBytes").saturating_add(new_bytes)));
    values.insert("unpackTriedAt".into(), json!(now));
    if let Some(t) = tool {
        values.insert("unpackTool".into(), json!(t));
    }
    if let Some(v) = tool_version {
        values.insert("unpackToolVersion".into(), json!(v));
    }
    if top_id == id {
        values.insert("unpackTreeParts".into(), json!(tree_parts));
        values.insert("unpackTreeBytes".into(), json!(tree_bytes));
    }
    let record = if attached {
        json!({ "op": "update", "id": id, "types": { UNPACK: values } })
    } else {
        values.insert("unpackTries".into(), json!(0));
        json!({ "op": "attach", "id": id, "type": UNPACK, "values": values })
    };
    caller.order(&bound(vec![record], id, &view)?)?;

    // the parts and the counts of the tree, as the carrier
    let mut ops = vec![];
    for (i, p) in parts.iter().enumerate() {
        let r = format!("p{i}");
        let mut attrs = json!({ "title": p.filename, "archivePath": p.path, "archiveId": id });
        if is_archive(Some(&p.media_type)) {
            // an archive inside waits until this one is finished
            attrs["unpackState"] = json!("waiting");
        }
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { DOCUMENT: attrs } }));
        ops.push(json!({ "op": "content", "id": r, "mediaType": p.media_type, "filename": p.filename, "ticket": p.ticket }));
        ops.push(json!({ "op": "link", "reference": LINK_CONTAINER, "from": r, "to": id }));
    }
    // an archive with parts leaves the work list for good: a lock would take all its parts
    if attribute(&view, DOCUMENT, "unpackState").and_then(Value::as_str) != Some("started") {
        ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": "started" } } }));
    }
    let order = if top_id == id {
        Value::Array(ops)
    } else {
        ops.push(
            json!({ "op": "update", "id": top_id, "types": { UNPACK: { "unpackTreeParts": tree_parts, "unpackTreeBytes": tree_bytes } } }),
        );
        bound(ops, top_id, top_view)?
    };
    let result = system.order(&order)?;
    let out = parts
        .iter()
        .enumerate()
        .map(|(i, p)| Ok(json!({ "path": p.path, "id": created(&result, &format!("p{i}"))? })))
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({ "parts": out }))
}

pub fn finish_unpack(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the archive")?;
    let outcome = required(params, "outcome", "give the outcome: ok, empty, skipped or failed")?;
    if !OUTCOMES.contains(&outcome) {
        return Err(bad_param("outcome", "unknown outcome", "use ok, empty, skipped or failed"));
    }
    let tool = opt_str(params, "tool")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let note = opt_str(params, "note")?;
    let total = match params.get("total") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .filter(|n| *n >= 0)
                .ok_or_else(|| bad_param("total", "expected a whole number of at least 0", "leave it out if unknown"))?,
        ),
    };
    let md = opt_text(params, "md")?.filter(|t| !t.trim().is_empty());
    let mdplain = opt_text(params, "mdplain")?.filter(|t| !t.trim().is_empty());
    if mdplain.is_some() && md.is_none() {
        return Err(bad_param("md", "mdplain needs md", "send the table of contents as md"));
    }
    if md.is_some() && !matches!(outcome, "ok" | "skipped") {
        return Err(error(
            "dms.unpack_payload",
            "only the outcomes ok and skipped carry a table of contents",
            json!({ "outcome": outcome, "hint": "leave md out" }),
        ));
    }
    if md.is_some_and(has_data_uri) || mdplain.is_some_and(has_data_uri) {
        return Err(error(
            "dms.md_inline_image",
            "the Markdown embeds an image as a data: URI",
            json!({ "hint": "the table of contents links the parts; it embeds nothing" }),
        ));
    }

    caller.get(id)?;
    let view = system.get(id)?;
    archive_check(&view, id)?;
    content_check(&view, id, params)?;
    open_check(&view, id)?;
    waiting_check(&view, id)?;

    if outcome == "empty" && count(&view, "unpackParts") > 0 {
        return Err(error(
            "dms.unpack_outcome",
            "an archive with parts is not empty",
            json!({ "id": id, "parts": count(&view, "unpackParts"), "hint": "report ok, or skipped with the reason in note" }),
        ));
    }
    let attached = has_type(&view, UNPACK);
    let tries = if attached { count(&view, "unpackTries") + 1 } else { 1 };
    let mut values = Map::new();
    values.insert("unpackOutcome".into(), json!(outcome));
    values.insert("unpackTries".into(), json!(tries));
    values.insert("unpackTriedAt".into(), json!(now));
    // optional values of an earlier attempt do not survive the new one
    values.insert("unpackToolVersion".into(), tool_version.map_or(Value::Null, |v| json!(v)));
    values.insert(
        "unpackNote".into(),
        note.map_or(Value::Null, |v| json!(v.chars().take(MAX_NOTE_CHARS).collect::<String>())),
    );
    values.insert("unpackTotal".into(), total.map_or(Value::Null, |v| json!(v)));
    values.insert("unpackTool".into(), tool.map_or(Value::Null, |v| json!(v)));
    let record = if attached {
        json!({ "op": "update", "id": id, "types": { UNPACK: values } })
    } else {
        values.retain(|_, v| !v.is_null());
        values.insert("unpackParts".into(), json!(0));
        values.insert("unpackBytes".into(), json!(0));
        json!({ "op": "attach", "id": id, "type": UNPACK, "values": values })
    };
    caller.order(&bound(vec![record], id, &view)?)?;

    // as the carrier: the table of contents, and the archives inside go to the work list
    let mut ops = vec![];
    if let Some(md) = md {
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MD, "content": md }));
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": mdplain.unwrap_or(md) }));
    }
    for inner in waiting(system, id)? {
        ops.push(json!({ "op": "update", "id": inner, "types": { DOCUMENT: { "unpackState": null } } }));
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(json!({ "id": id, "tries": tries }))
}

/// Whether the media type is one the unpackers take (parameters after `;` and case ignored).
pub fn is_archive(media_type: Option<&str>) -> bool {
    media_type
        .map(|m| m.split(';').next().unwrap_or("").trim())
        .is_some_and(|m| ARCHIVES.iter().any(|a| a.eq_ignore_ascii_case(m)))
}

/// A path as the unpackers send it: relative, `/` between segments, nothing that climbs or hides.
pub fn is_archive_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// The last segment of a path as a plain file name: characters that are not allowed become `_`,
/// leading dots and surrounding spaces go, at most 200 bytes.
pub fn file_name(path: &str) -> String {
    let last = path.rsplit('/').next().unwrap_or(path);
    let mut name: String = last
        .chars()
        .map(|c| {
            if c.is_control() || "/\\()[]<>\"'`*:?|#%".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    name = name.trim().trim_start_matches('.').trim().to_string();
    while name.len() > 200 {
        name.pop();
    }
    let name = name.trim_end().to_string();
    if name.is_empty() || !is_plain_name(&name) {
        "part".to_string()
    } else {
        name
    }
}

fn archive_check(view: &Value, id: &str) -> Result<(), String> {
    if !view.get("content").is_some_and(Value::is_object) {
        return Err(error(
            "dms.no_content",
            "the document has no content to unpack",
            json!({ "id": id, "hint": "unpack documents with content only" }),
        ));
    }
    if !is_archive(media_type(view)) {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive the module unpacks",
            json!({ "id": id, "mediaType": media_type(view), "hint": "take archives from the filter needsUnpack" }),
        ));
    }
    Ok(())
}

/// With `contentHash` (`sha256:…`, as read when the archive was taken), the content must still be
/// that one: parts of an old and a new archive never mix.
fn content_check(view: &Value, id: &str, params: &Value) -> Result<(), String> {
    let Some(want) = opt_str(params, "contentHash")? else {
        return Ok(());
    };
    let have = view
        .get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .map(|h| format!("{HASH_PREFIX}{h}"));
    if have.as_deref() != Some(want) {
        return Err(error(
            "dms.content_changed",
            "the archive has other content than the one taken",
            json!({ "id": id, "contentHash": have, "hint": "release the lock; the new content is unpacked from the start" }),
        ));
    }
    Ok(())
}

/// An archive inside another waits until that one is finished; once unlinked from it, it waits
/// no more.
fn waiting_check(view: &Value, id: &str) -> Result<(), String> {
    if attribute(view, DOCUMENT, "unpackState").and_then(Value::as_str) == Some("waiting") && !listed(view, END_CONTAINER).is_empty() {
        return Err(error(
            "dms.archive_waiting",
            "the archive waits until the archive it is a part of is finished",
            json!({ "id": id, "hint": "release the lock without a report; if the outer archive is abandoned, a clerk finishes it or ends unpackState" }),
        ));
    }
    Ok(())
}

/// An attempt closed with `ok`, `empty` or `skipped` takes no more parts and no second end.
fn open_check(view: &Value, id: &str) -> Result<(), String> {
    match attribute(view, UNPACK, "unpackOutcome").and_then(Value::as_str) {
        Some(o @ ("ok" | "empty" | "skipped")) => Err(error(
            "dms.unpack_closed",
            "the archive was unpacked already",
            json!({ "id": id, "outcome": o, "hint": "to unpack it again, a clerk deletes its parts and its unpacking record and ends unpackState" }),
        )),
        _ => Ok(()),
    }
}

fn parts(params: &Value) -> Result<Vec<NewPart<'_>>, String> {
    let list = params
        .get("parts")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
        .ok_or_else(|| {
            bad_param(
                "parts",
                "expected a list of parts",
                "give a JSON array of {ticket, mediaType, path, size}",
            )
        })?;
    if list.len() > MAX_PARTS_PER_CALL {
        return Err(bad_param("parts", "too many parts in one call", "send at most 50 parts per call"));
    }
    let mut out: Vec<NewPart> = vec![];
    for p in list {
        if !p.is_object() {
            return Err(bad_param(
                "parts",
                "every part is an object",
                "give {ticket, mediaType, path, size, filename?}",
            ));
        }
        let path = p
            .get("path")
            .and_then(Value::as_str)
            .filter(|s| is_archive_path(s))
            .ok_or_else(|| {
                bad_param(
                    "parts.path",
                    "a part needs its path in the archive",
                    "relative, / between segments, no empty, . or .. segment, no backslash, no control characters, at most 1024 bytes",
                )
            })?;
        if out.iter().any(|o| o.path == path) {
            return Err(bad_param(
                "parts.path",
                "two parts have the same path",
                "give every part of the call its own path",
            ));
        }
        let size = p
            .get("size")
            .and_then(Value::as_i64)
            .filter(|n| (0..=MAX_TREE_BYTES).contains(n))
            .ok_or_else(|| {
                bad_param(
                    "parts.size",
                    "a part needs its size in bytes",
                    "give the unpacked size as a whole number, at most 4 GiB",
                )
            })?;
        let filename = match opt_str(p, "filename")? {
            Some(f) if is_plain_name(f) => f.to_string(),
            Some(_) => {
                return Err(bad_param(
                    "parts.filename",
                    "a file name is a plain file name",
                    "leave it out; the module takes the last segment of the path",
                ));
            }
            None => file_name(path),
        };
        out.push(NewPart {
            ticket: ticket(p, "ticket", "upload the file (POST /v1/upload-tokens, then POST to the upload url with Authorization: Upload <token>) and pass the pickup ticket it answers")?,
            media_type: media_type_param(p, "mediaType")?,
            path,
            size,
            filename,
        });
    }
    Ok(out)
}

/// The archives above `id`, nearest first, each with its view; at most [`MAX_DEPTH`].
fn chain(system: &dyn Host, id: &str, view: &Value) -> Result<Vec<(String, Value)>, String> {
    let mut out: Vec<(String, Value)> = vec![];
    let mut next = listed(view, END_CONTAINER).into_iter().next();
    while let Some(c) = next {
        if c == id || out.iter().any(|(i, _)| *i == c) || out.len() >= MAX_DEPTH {
            return Err(error(
                "dms.container_chain",
                "the chain of archives is too deep or runs in a circle",
                json!({ "id": id, "hint": "close the archive with finishUnpack, outcome skipped and note archive.too_deep; a circle is unlinked by a clerk" }),
            ));
        }
        let v = system.get(&c)?;
        next = listed(&v, END_CONTAINER).into_iter().next();
        out.push((c, v));
    }
    Ok(out)
}

/// Parts the archive has for paths of the call, as `(path, id)`. A query does not follow
/// references, so the parts carry the archive's id in `archiveId`; the link `container` decides.
fn existing(system: &dyn Host, id: &str, view: &Value, parts: &[NewPart]) -> Result<Vec<(String, String)>, String> {
    // an archive whose view lists no parts (and is not cut short there) has none
    let truncated = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(END_PARTS)));
    if listed(view, END_PARTS).is_empty() && !truncated {
        return Ok(vec![]);
    }
    let list = parts.iter().map(|p| quote(p.path)).collect::<Vec<_>>().join(", ");
    let filter = format!("archiveId = {} and archivePath in ({list})", quote(id));
    let mut found = vec![];
    let mut after: Option<String> = None;
    for _ in 0..PAGES {
        let mut q = json!({ "where": filter, "limit": PAGE, "references": true });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &q)?;
        for item in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            if listed(item, END_CONTAINER).iter().any(|c| c == id)
                && let (Some(p), Some(i)) = (
                    attribute(item, DOCUMENT, "archivePath").and_then(Value::as_str),
                    item.get("id").and_then(Value::as_str),
                )
            {
                found.push((p.to_string(), i.to_string()));
            }
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => return Ok(found),
        }
    }
    Err(error(
        "dms.too_many_duplicates",
        "too many documents with these paths to check",
        json!({ "id": id, "hint": "send fewer parts per call" }),
    ))
}

/// The archives inside `id` that wait for it to be finished, page by page.
fn waiting(system: &dyn Host, id: &str) -> Result<Vec<String>, String> {
    let filter = format!("archiveId = {} and unpackState = 'waiting'", quote(id));
    let mut out = vec![];
    let mut after: Option<String> = None;
    for _ in 0..PAGES {
        let mut q = json!({ "where": filter, "limit": PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &q)?;
        out.extend(
            page.get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from)),
        );
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => return Ok(out),
        }
    }
    Err(error(
        "dms.too_many_parts",
        "too many archives inside to release",
        json!({ "id": id, "hint": "a clerk ends unpackState of the archives inside" }),
    ))
}

/// A whole-number attribute of the unpacking record; 0 when absent.
fn count(view: &Value, name: &str) -> i64 {
    attribute(view, UNPACK, name).and_then(Value::as_i64).unwrap_or(0)
}

/// Operations bound to the version of `id` read before (two writers without a lock cannot both
/// write); a view without a version is refused rather than written unbound.
fn bound(ops: Vec<Value>, id: &str, view: &Value) -> Result<Value, String> {
    match view.get("_version").filter(|v| !v.is_null()) {
        Some(v) => Ok(json!({ "ops": ops, "expectVersions": { id: v } })),
        None => Err(error(
            "dms.order_result",
            "the kernel reported no version for the archive",
            json!({ "id": id, "hint": "the version binds the counts; try again" }),
        )),
    }
}
