//! Archives: an unpacker takes the unpacking record (`dms:UnpackRecord`) of an archive from the
//! named filter `needsUnpack`, stores the archive's files as parts of it with `addParts`, group by
//! group, and closes the attempt with `finishUnpack`. `id` is the archive; its record is found by
//! `documentId`.
//!
//! `addParts {id, parts: [{ticket?, mediaType, path, size, filename?, sha256?}], contentHash, tool?, toolVersion?} ->
//! {parts: [{path, id, kept?} | {path, needsUpload}], replaced?}` or `{id, partsDeleted, partsMore: true}`
//!
//! An entry without `ticket` is a query (`sha256` required): is a part of this path and these
//! bytes there already? It creates and deletes nothing. Answered `kept: true` with the part's id
//! when the archive has one (a part of an earlier run, not frozen, is confirmed for this run: its
//! `archiveRun` becomes the record's `unpackRun`, and it counts; a part of this run, or a frozen
//! one, is only reported), else `needsUpload: true`. A part of this run, or a frozen part of an
//! earlier one, with other bytes refuses the call as for an upload (`dms.duplicate_part`). Queries
//! and uploads mix in one call.
//!
//! Checked in this order, before anything is written:
//!
//! 1. the parameters: at most 50 parts per call; `path` is the file's path in the archive with
//!    `/`: not empty, no leading `/`, no empty, `.` or `..` segment, no backslash, no control
//!    characters, at most 1024 bytes, unique in the call; `size` is the unpacked size in bytes;
//!    `filename` defaults to the last segment of `path`, made a plain file name; `ticket` is a
//!    pickup ticket (the former name `upload` is refused, `dms.bad_params`), absent in a query;
//! 2. the caller reads the archive, may write its record and has `derive` on it; a gone archive
//!    is answered with `done: "document_gone"` (its records deleted), an archive without a record
//!    is `dms.not_an_archive`;
//! 3. an empty list of parts is `dms.bad_params`, at every archive, frozen or not;
//! 4. an archive whose content was removed since its record was made is answered with
//!    `done: "no_content"`: the operation deletes the archive's unpacking records (never a
//!    rendering record), so that it leaves the work list; its parts and texts stay, and none of the call's parts is stored;
//! 5. content of an archive media type ([`ARCHIVES`]); `contentHash` is required (`dms.bad_params`)
//!    and must be the archive's current content, else `dms.content_changed`; a record on earlier
//!    content (stale, see [`catch_up_values`](crate::records::catch_up_values)) is read as reset,
//!    with `unpackRun` counted up, and the first write catches it up; a record with `unpackState` `stale` (leftover parts of
//!    earlier content wait to be cleared) refuses the call (`dms.unpack_stale`); a closed attempt
//!    (`ok`, `empty`, `skipped`) is `dms.unpack_closed`; an archive inside another waits
//!    (`unpackState` `waiting`: `dms.archive_waiting`) until the outermost archive has a record
//!    (`dms.outermost_not_unpacked`) that is not `partial` (`dms.outermost_in_progress`) and every
//!    archive between is finished (`dms.container_in_progress`);
//! 6. the whole tree of an outermost archive holds at most 10 000 parts and 4 GiB
//!    (`dms.too_many_parts`); a path the archive has a part for already refuses the call
//!    (`dms.duplicate_part`, with `params.existing: [{path, id}]`), except a part of earlier
//!    content: after new content of the archive the record counts `unpackRun` up, and a part of an
//!    earlier run (`archiveRun`) at the same path is kept and confirmed for this run when `sha256`
//!    (the hex hash the upload answered) equals its `_content.sha256` (answered with `kept: true`,
//!    no new part), and otherwise deleted with its own parts and replaced (`replaced` counts them).
//!    More than 50 to delete (parts inside replaced archives count): the call deletes 50 as the
//!    carrier and answers `{id, partsDeleted, partsMore: true}`, nothing else written; the same
//!    call again goes on. A frozen part of an earlier run refuses as a duplicate, also with the
//!    same bytes (it cannot be confirmed for this run). `sha256` is the unpacker's word: an
//!    unpacker can store any parts anyway.
//!
//! Then the first write: one update of the record in the caller's identity (`partial`, the
//! counts; on an outermost archive also the counts of the tree), bound to the record's version
//! read at the start. As the carrier `system`: the parts (documents in the archive's first room,
//! with `archivePath` and `archiveId`, linked to the archive before their content from the
//! caller's tickets, so that the content hook gives an archive among them a record with
//! `waiting`), and on an inner archive the counts of the tree at the outermost archive's record,
//! bound to its version. `partial` keeps the record off the work list. At an archive that is not
//! frozen the parts are linked as `container`: the kernel lists them in all rooms of the archive,
//! they inherit its rights and go with it. At a frozen archive they are created in the loose form
//! ([`loose`](crate::loose)): linked as `containerOf`, marked with `looseOf`, and placed by the
//! module in every room of the archive.
//!
//! `finishUnpack {id, outcome, contentHash, tool?, toolVersion?, total?, note?, md?} -> {id, tries}`
//!
//! * `outcome`: `ok` (every readable file is a part), `empty` (no files; refused when parts were
//!   stored, `dms.unpack_outcome`), `skipped` (not unpacked or not completely; the reason in
//!   `note`), `failed` (a broken archive; the filter offers a record without parts again until the
//!   third try);
//! * `md` (the table of contents) only with `ok` or `skipped`; `mdplain` is cut by the module and
//!   refused as a parameter; an earlier table of contents is replaced; no `data:` URI;
//! * after new content of the archive (`unpackRun`), the parts of earlier content this run neither
//!   kept nor replaced are deleted before the attempt closes, except with `failed` and with
//!   `skipped` noted `archive.limit` (the note's id before the first `:` or `;`; an attempt that
//!   stopped at the limit never asked for the later parts), at most 50 per call: an answer
//!   `{id, partsDeleted, partsMore: true}` wrote nothing else and asks for the same call again;
//!   frozen ones stay (`partsKept`);
//! * the same checks 2, 4 and 5 as `addParts`, at frozen archives as at others (without content:
//!   `done: "no_content"`, deletes the archive's unpacking records (never a rendering record), no
//!   try counted, nothing else written); writes the record in
//!   the caller's identity (bound to its version), `md` as the carrier (a derived text, also at a
//!   frozen archive), and ends `waiting` at the records of the archives inside, which then go to
//!   the work list.
//!
//! The chain of archives, the counts of the tree and the check of paths follow both bindings of a
//! part, `container` and `containerOf`.
//!
//! The counts of the tree (`unpackTreeParts`, `unpackTreeBytes`) stand only at the record of the
//! outermost archive; the records of archives inside carry `unpackParts` and `unpackBytes` only.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::loose::{LOOSE_OF, is_loose_of, part_form, place_in_rest};
use crate::records::{DONE_NO_CONTENT, RecordState, Start, check_content, done, find_records, start_unpack};
use crate::render::{has_data_uri, is_plain_name};
use crate::view::{attribute, container_of, is_frozen, listed, media_type, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_LOOSE_PARTS, END_PARTS, Host, TEXT_MD, UNPACK_RECORD, bad_param, created, error,
    media_type_param, opt_str, opt_text, quote, required, ticket, with_hint,
};

/// The media types the unpackers take, as in the named filter `needsUnpack` of `module.ts`.
pub const ARCHIVES: [&str; 8] = [
    "application/zip",
    "application/x-zip-compressed",
    "application/x-tar",
    "application/gzip",
    "application/x-gzip",
    "application/x-gtar",
    "application/x-compressed-tar",
    "application/x-7z-compressed",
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
    /// The pickup ticket of the uploaded file; `None` for a query: is a part of this path and
    /// these bytes there already, or is the file to be uploaded?
    ticket: Option<&'a str>,
    media_type: String,
    path: &'a str,
    size: i64,
    filename: String,
    /// The hex SHA-256 of the file, as the upload answered it (required for a query); lets a part
    /// of earlier content with the same path and bytes be kept.
    sha256: Option<String>,
}

/// A part the archive has for a path already.
struct Existing {
    path: String,
    id: String,
    sha256: Option<String>,
    run: Option<i64>,
    frozen: bool,
    /// The stored size of the part's content.
    size: Option<i64>,
}

pub fn add_parts(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the archive")?;
    let tool = opt_str(params, "tool")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let parts = parts(params)?;

    let state = match start_unpack(caller, system, id)? {
        Start::Answer(a) => return Ok(a),
        Start::Proceed(state) => state,
    };
    if parts.is_empty() {
        return Err(bad_param(
            "parts",
            "expected a list of parts",
            "give a JSON array of {ticket, mediaType, path, size}",
        ));
    }
    let view = state.document.as_ref().expect("an archive that is not gone");
    if let Some(a) = no_content(system, &state, view)? {
        return Ok(a);
    }
    archive_check(view, id)?;
    content_check(&state, view, id, params)?;
    if let Some(a) = caught_up_waiting(caller, system, &state)? {
        return Ok(a);
    }
    stale_check(&state)?;
    open_check(&state)?;
    waiting_check(&state, view)?;
    // created in the archive's first room: parts are listed by the kernel in all of its rooms,
    // loose parts are placed in the others by the module
    let form = part_form(is_frozen(view));
    let rooms = rooms_of(view);
    let room = rooms.first().cloned().ok_or_else(|| {
        error(
            "dms.order_result",
            "the kernel reported no room for the archive",
            json!({ "id": id }),
        )
    })?;

    // the tree: the archive and the archives above it, up to the outermost, with their records
    let chain = chain(system, id, view)?;
    let top = chain.last();
    let top_record = top.map(|(_, r)| r.as_ref());
    if let Some((top_id, record)) = top {
        match record
            .as_ref()
            .and_then(|r| attribute(&r.1, UNPACK_RECORD, "unpackOutcome"))
            .and_then(Value::as_str)
        {
            None => {
                return Err(error(
                    "dms.outermost_not_unpacked",
                    "the outermost archive has no unpacking attempt to count the tree on",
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
    for (c, r) in chain.iter().take(chain.len().saturating_sub(1)) {
        if matches!(
            r.as_ref()
                .and_then(|r| attribute(&r.1, UNPACK_RECORD, "unpackOutcome"))
                .and_then(Value::as_str),
            None | Some("partial")
        ) {
            return Err(error(
                "dms.container_in_progress",
                "an archive this one is a part of is not finished",
                json!({ "id": id, "container": c, "hint": "release the lock without a report; the archive comes back when that one is finished" }),
            ));
        }
    }
    let top_view = match top_record {
        Some(r) => r.map(|(_, v)| v),
        None => state.record().map(|(_, v)| v),
    };
    // the parts this call adds to this run: the uploads, and the parts of earlier content a query
    // confirms; a query answered `needsUpload` adds nothing, nor one that finds a part of this run
    // (or a frozen one) already counted
    let run = state.attribute("unpackRun").and_then(Value::as_i64);
    let existing = existing(system, id, view, &parts)?;
    let confirmed = |p: &NewPart| {
        existing
            .iter()
            .find(|e| e.path == p.path && run.is_some() && e.run != run && !e.frozen && p.sha256.is_some() && p.sha256 == e.sha256)
    };
    // an upload counts with the size it gives, a confirmed part with its stored size (the query's
    // `size` is checked, not compared)
    let counted: Vec<i64> = parts
        .iter()
        .filter_map(|p| {
            if p.ticket.is_some() {
                Some(p.size)
            } else {
                confirmed(p).map(|e| e.size.unwrap_or(p.size).clamp(0, MAX_TREE_BYTES))
            }
        })
        .collect();
    let new_parts = counted.len() as i64;
    // each size is at most MAX_TREE_BYTES and there are at most 50: no overflow
    let new_bytes: i64 = counted.iter().sum();
    let tree_parts = top_view.map_or(0, |v| count(v, "unpackTreeParts")) + new_parts;
    let tree_bytes = top_view.map_or(0, |v| count(v, "unpackTreeBytes")).saturating_add(new_bytes);
    let top_id = top.map(|(i, _)| i.as_str()).unwrap_or(id);
    if tree_parts > MAX_TREE_PARTS || tree_bytes > MAX_TREE_BYTES {
        return Err(error(
            "dms.too_many_parts",
            "the archive and the archives around it would hold too many parts or bytes",
            json!({ "id": id, "outermost": top_id, "parts": tree_parts, "bytes": tree_bytes,
                    "maxParts": MAX_TREE_PARTS, "maxBytes": MAX_TREE_BYTES,
                    "hint": "close the archive with finishUnpack, outcome skipped and note archive.limit" }),
        ));
    }

    // paths the archive has parts for already: a part of an earlier run (new content of the
    // archive) with the same bytes is kept and confirmed for this run, one with other bytes is
    // replaced; a part of this run (or of an archive whose content never changed) refuses the call.
    // A query (no ticket) creates and deletes nothing: `kept` when a part of these bytes is there
    // (confirmed for this run when it is of an earlier one), else `needsUpload`
    let mut kept: HashMap<&str, &Existing> = HashMap::new();
    let mut replaced: HashSet<String> = HashSet::new();
    let mut conflicts = vec![];
    for e in &existing {
        let Some(p) = parts.iter().find(|p| p.path == e.path) else {
            continue;
        };
        let earlier = run.is_some() && e.run != run;
        let same = p.sha256.is_some() && p.sha256 == e.sha256;
        match (p.ticket.is_some(), earlier, e.frozen, same) {
            // a part of earlier content with the same bytes is kept and confirmed for this run
            (_, true, false, true) => {
                kept.insert(p.path, e);
            }
            // a query keeps what is there with the same bytes: a part of this run, or a frozen one
            // (which cannot be confirmed, its `archiveRun` stays, and stays anyway)
            (false, false, _, true) | (false, true, true, true) => {
                kept.insert(p.path, e);
            }
            // other bytes: a query leaves the part of earlier content to the upload or to
            // `finishUnpack`; an upload replaces it
            (false, true, false, false) => {}
            (true, true, false, false) => {
                replaced.insert(e.id.clone());
            }
            // a part of this run, or a frozen part of an earlier one, with other bytes (or, for
            // an upload, with any bytes): it is there already
            _ => conflicts.push(json!({ "path": e.path, "id": e.id })),
        }
    }
    if !conflicts.is_empty() {
        return Err(error(
            "dms.duplicate_part",
            "the archive has parts for some of these paths already",
            json!({ "id": id, "existing": conflicts, "hint": "leave these parts out and send the rest again" }),
        ));
    }
    let replacing = if replaced.is_empty() {
        crate::parts::Parts::default()
    } else {
        let p = crate::parts::plan_delete_some(system, id, crate::parts::PARTS_PER_CALL, &|i, _| replaced.contains(i))?;
        if p.more {
            // more than one call deletes (parts inside replaced archives count): this call only
            // deletes, as the carrier; the same call again goes on
            system.order(&Value::Array(p.ops.clone()))?;
            return Ok(json!({ "id": id, "partsDeleted": p.deleted, "partsMore": true,
                "hint": "parts of earlier content are being deleted: send the same call again (a new idempotency key)" }));
        }
        p
    };

    // first write: the record in the caller's identity, bound to the version read
    let record_view = &state.record().expect("a record to proceed with").1;
    let mut values = Map::new();
    values.insert("unpackOutcome".into(), json!("partial"));
    values.insert("unpackParts".into(), json!(count(record_view, "unpackParts") + new_parts));
    values.insert(
        "unpackBytes".into(),
        json!(count(record_view, "unpackBytes").saturating_add(new_bytes)),
    );
    values.insert("unpackTriedAt".into(), json!(now));
    if let Some(t) = tool {
        values.insert("unpackTool".into(), json!(t));
    }
    if let Some(v) = tool_version {
        values.insert("unpackToolVersion".into(), json!(v));
    }
    if top.is_none() {
        values.insert("unpackTreeParts".into(), json!(tree_parts));
        values.insert("unpackTreeBytes".into(), json!(tree_bytes));
    }
    // a call of queries that changes nothing (no confirmation, nothing to delete, the record in
    // step and its attempt open already) writes nothing: no new version of the record, so a drone
    // that repeats its queries meets no `version.changed`
    let idle = parts.iter().all(|p| p.ticket.is_none())
        && new_parts == 0
        && replacing.ops.is_empty()
        && state.reset.is_empty()
        && state.attribute("unpackOutcome").and_then(Value::as_str) == Some("partial");
    if !idle {
        state.write_first(caller, system, values)?;
    }

    // the parts and the counts of the tree, as the carrier; the link before the content, so that
    // the content hook finds an archive among them inside this one and lets it wait
    let mut ops = replacing.ops.clone();
    for (i, p) in parts.iter().enumerate() {
        if let Some(e) = kept.get(p.path) {
            if e.run != run && !e.frozen {
                ops.push(json!({ "op": "update", "id": e.id, "types": { DOCUMENT: { "archiveRun": run } } }));
            }
            continue;
        }
        let Some(ticket) = p.ticket else {
            continue;
        };
        let r = part_ref(id, i);
        let mut attrs = json!({ "title": p.filename, "archivePath": p.path, "archiveId": id });
        if let Some(n) = run {
            attrs["archiveRun"] = json!(n);
        }
        if form.loose {
            attrs[LOOSE_OF] = json!(id);
        }
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { DOCUMENT: attrs } }));
        ops.push(json!({ "op": "link", "reference": form.link, "from": r, "to": id }));
        if form.loose {
            ops.extend(place_in_rest(&r, &rooms));
        }
        ops.push(json!({ "op": "content", "id": r, "mediaType": p.media_type, "filename": p.filename, "ticket": ticket }));
    }
    let order = match top_record.flatten() {
        Some((record, record_view)) => {
            ops.push(json!({ "op": "update", "id": record, "types": { UNPACK_RECORD: { "unpackTreeParts": tree_parts, "unpackTreeBytes": tree_bytes } } }));
            bound(ops, record, record_view)?
        }
        None => Value::Array(ops),
    };
    let result = if idle { json!({}) } else { system.order(&order)? };
    let out = parts
        .iter()
        .enumerate()
        .map(|(i, p)| match (kept.get(p.path), p.ticket) {
            (Some(e), _) => Ok(json!({ "path": p.path, "id": e.id, "kept": true })),
            (None, Some(_)) => Ok(json!({ "path": p.path, "id": created(&result, &part_ref(id, i))? })),
            (None, None) => Ok(json!({ "path": p.path, "needsUpload": true })),
        })
        .collect::<Result<Vec<_>, String>>()?;
    // a record given up that gets parts after all is no longer given up: its task goes (from a
    // fresh read, in an order of its own)
    let task = state.sync_task(system)?;
    let mut out = json!({ "parts": out });
    if replacing.deleted > 0 {
        out["replaced"] = json!(replacing.deleted);
    }
    crate::task::answer(&mut out, task);
    Ok(out)
}

/// The local name of the `i`-th new part of archive `id`: unique in the call, whose orders and
/// hooks share one namespace of local names.
fn part_ref(id: &str, i: usize) -> String {
    format!("dms-part-{id}-{i}")
}

pub fn finish_unpack(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the archive")?;
    if params.get("mdplain").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "mdplain",
            "mdplain is cut by the module",
            "send the table of contents as md only; the module cuts mdplain from it",
        ));
    }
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
    if md.is_some() && !matches!(outcome, "ok" | "skipped") {
        return Err(error(
            "dms.unpack_payload",
            "only the outcomes ok and skipped carry a table of contents",
            json!({ "outcome": outcome, "hint": "leave md out" }),
        ));
    }
    if md.is_some_and(has_data_uri) {
        return Err(error(
            "dms.md_inline_image",
            "the Markdown embeds an image as a data: URI",
            json!({ "hint": "the table of contents links the parts; it embeds nothing" }),
        ));
    }

    let state = match start_unpack(caller, system, id)? {
        Start::Answer(a) => return Ok(a),
        Start::Proceed(state) => state,
    };
    let view = state.document.as_ref().expect("an archive that is not gone");
    if let Some(a) = no_content(system, &state, view)? {
        return Ok(a);
    }
    archive_check(view, id)?;
    content_check(&state, view, id, params)?;
    if let Some(a) = caught_up_waiting(caller, system, &state)? {
        return Ok(a);
    }
    stale_check(&state)?;
    open_check(&state)?;
    waiting_check(&state, view)?;

    // parts of earlier content this run neither kept nor replaced go before the attempt closes,
    // in batches: an answer with `partsMore` asks for the same call again. An attempt that stopped
    // at the limit (`skipped`, `archive.limit`) never asked for the later parts, so it keeps them
    // like `failed`
    // the note starts with the reason id, followed by `:` or `;` and free text
    let stopped_at_limit = outcome == "skipped" && note.is_some_and(|n| n.split([':', ';']).next().map(str::trim) == Some("archive.limit"));
    let mut leftovers = crate::parts::Parts::default();
    if outcome != "failed"
        && !stopped_at_limit
        && let Some(n) = state.attribute("unpackRun").and_then(Value::as_i64)
    {
        let select = |_: &str, pv: &Value| attribute(pv, DOCUMENT, "archiveRun").and_then(Value::as_i64) != Some(n);
        leftovers = crate::parts::plan_delete_some(system, id, crate::parts::PARTS_PER_CALL, &select)?;
        if !leftovers.ops.is_empty() {
            system.order(&Value::Array(leftovers.ops.clone()))?;
        }
        if leftovers.more {
            return Ok(json!({ "id": id, "partsDeleted": leftovers.deleted, "partsMore": true,
                              "hint": "parts of earlier content are being deleted; call finishUnpack again with the same parameters" }));
        }
    }
    let record_view = &state.record().expect("a record to proceed with").1;
    if outcome == "empty" && count(record_view, "unpackParts") > 0 {
        return Err(error(
            "dms.unpack_outcome",
            "an archive with parts is not empty",
            json!({ "id": id, "parts": count(record_view, "unpackParts"), "hint": "report ok, or skipped with the reason in note" }),
        ));
    }
    let tries = count(record_view, "unpackTries") + 1;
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
    state.write_first(caller, system, values)?;

    // as the carrier: the table of contents, and the archives inside go to the work list
    let mut ops = vec![];
    if let Some(md) = md {
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MD, "content": md }));
    }
    for record in waiting(system, id)? {
        ops.push(json!({ "op": "update", "id": record, "types": { UNPACK_RECORD: { "unpackState": null } } }));
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    // the task of the role responsible for the preparation, from a fresh read after the writes
    // and their hooks: attached when this try gives the work up (the third failure), detached
    // when a try succeeds after it was given up
    let task = state.sync_task(system)?;
    let mut out = json!({ "id": id, "tries": tries });
    if leftovers.deleted > 0 {
        out["partsDeleted"] = json!(leftovers.deleted);
    }
    if leftovers.kept > 0 {
        out["partsKept"] = json!(leftovers.kept);
    }
    crate::task::answer(&mut out, task);
    Ok(out)
}

/// A stale record (new content) of an archive inside one that is not finished: read as reset with
/// `waiting`, it is caught up as such (the reset written alone, nothing of the call stored) and
/// answered `done: "archive_waiting"`: the archive comes back when the archive around it is
/// finished, which ends `waiting`.
fn caught_up_waiting(caller: &dyn Host, system: &dyn Host, state: &RecordState) -> Result<Option<Value>, String> {
    if state.reset.get("unpackState").and_then(Value::as_str) != Some("waiting") {
        return Ok(None);
    }
    state.write_first(caller, system, Map::new())?;
    Ok(Some(done(&state.id, DONE_ARCHIVE_WAITING)))
}

/// The answer of `addParts` and `finishUnpack` for a stale record that is caught up as `waiting`.
pub const DONE_ARCHIVE_WAITING: &str = "archive_waiting";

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

/// Content removed since the record was made: nothing to unpack. Deletes the archive's unpacking
/// records (never a rendering record): the one kept here, a second one was deleted on the way
/// (`Start::Proceed`), so that the archive leaves the work
/// list instead of coming back without a try counted; its parts and texts stay, nothing of the
/// call is stored. `None` for an archive with content.
fn no_content(system: &dyn Host, state: &RecordState, view: &Value) -> Result<Option<Value>, String> {
    if view.get("content").is_some_and(Value::is_object) {
        return Ok(None);
    }
    let ops: Vec<Value> = state.record().iter().map(|(r, _)| json!({ "op": "delete", "id": r })).collect();
    system
        .order(&Value::Array(ops))
        .map_err(|e| with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
    Ok(Some(done(&state.id, DONE_NO_CONTENT)))
}

fn archive_check(view: &Value, id: &str) -> Result<(), String> {
    if !is_archive(media_type(view)) {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive the module unpacks",
            json!({ "id": id, "mediaType": media_type(view), "hint": "take archives from the filter needsUnpack" }),
        ));
    }
    Ok(())
}

/// `contentHash` (`sha256:…`, as read when the archive was taken) is required, and the content
/// must still be that one, also the one the record's work is on (`inputSha256`): parts of an old
/// and a new archive never mix.
fn content_check(state: &RecordState, view: &Value, id: &str, params: &Value) -> Result<(), String> {
    let Some(want) = opt_str(params, "contentHash")? else {
        return Err(bad_param(
            "contentHash",
            "the hash of the content unpacked",
            "send contentHash: sha256:<hex> of the archive as read when it was taken",
        ));
    };
    check_content(view, id, want)?;
    let input = state.attribute("inputSha256").and_then(Value::as_str).filter(|h| !h.is_empty());
    if let Some(input) = input
        && !want.strip_prefix(crate::HASH_PREFIX).is_some_and(|w| w.eq_ignore_ascii_case(input))
    {
        return Err(error(
            "dms.content_changed",
            "the archive's record is on other content than the one unpacked",
            json!({ "id": id, "contentHash": format!("{}{input}", crate::HASH_PREFIX), "hint": "release the lock; the new content comes back in the work list" }),
        ));
    }
    Ok(())
}

/// Leftover parts of earlier content wait to be cleared (`stale`): no new parts until then.
fn stale_check(state: &RecordState) -> Result<(), String> {
    if state.attribute("unpackState").and_then(Value::as_str) == Some("stale") {
        return Err(error(
            "dms.unpack_stale",
            "parts of the archive's earlier content are still to be cleared",
            json!({ "id": state.id, "hint": "release the lock; a clerk clears the archive with dms:retry (what unpack), then it comes back" }),
        ));
    }
    Ok(())
}

/// An archive inside another waits until that one is finished; once unlinked from it, it waits
/// no more.
fn waiting_check(state: &RecordState, view: &Value) -> Result<(), String> {
    if state.attribute("unpackState").and_then(Value::as_str) == Some("waiting") && container_of(view).is_some() {
        return Err(error(
            "dms.archive_waiting",
            "the archive waits until the archive it is a part of is finished",
            json!({ "id": state.id, "hint": "release the lock without a report; if the outer archive is abandoned, a clerk starts it again with dms:retry (what unpack)" }),
        ));
    }
    Ok(())
}

/// An attempt closed with `ok`, `empty` or `skipped` takes no more parts and no second end.
fn open_check(state: &RecordState) -> Result<(), String> {
    match state.attribute("unpackOutcome").and_then(Value::as_str) {
        Some(o @ ("ok" | "empty" | "skipped")) => Err(error(
            "dms.unpack_closed",
            "the archive was unpacked already",
            json!({ "id": state.id, "outcome": o, "hint": "to unpack it again, a clerk calls dms:retry with what unpack" }),
        )),
        _ => Ok(()),
    }
}

fn parts(params: &Value) -> Result<Vec<NewPart<'_>>, String> {
    let list = params.get("parts").and_then(Value::as_array).ok_or_else(|| {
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
        let sha256 = match p.get("sha256") {
            None | Some(Value::Null) => None,
            Some(v) => Some(
                v.as_str()
                    .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_ascii_lowercase)
                    .ok_or_else(|| {
                        bad_param(
                            "parts.sha256",
                            "a part's sha256 is the hex SHA-256 of its file",
                            "give the sha256 the upload answered, or leave it out",
                        )
                    })?,
            ),
        };
        // without a ticket the part is a query; the former name `upload` is refused all the same
        let ticket = if p.get("ticket").is_none_or(Value::is_null) && p.get("upload").is_none_or(Value::is_null) {
            if sha256.is_none() {
                return Err(bad_param(
                    "parts.sha256",
                    "a part without a ticket asks whether it is there already and needs its sha256",
                    "give the hex sha256 of the file, or upload the file and pass its pickup ticket",
                ));
            }
            None
        } else {
            Some(ticket(
                p,
                "ticket",
                "upload the file (POST /v1/upload-tokens, then POST to the upload url with Authorization: Upload <token>) and pass the pickup ticket it answers",
            )?)
        };
        out.push(NewPart {
            ticket,
            media_type: media_type_param(p, "mediaType")?,
            path,
            size,
            filename,
            sha256,
        });
    }
    Ok(out)
}

/// The archives above `id`, nearest first, each with its unpacking record (if any); at most
/// [`MAX_DEPTH`].
type Chain = Vec<(String, Option<(String, Value)>)>;

fn chain(system: &dyn Host, id: &str, view: &Value) -> Result<Chain, String> {
    let mut out: Chain = vec![];
    let mut next = container_of(view);
    while let Some(c) = next {
        if c == id || out.iter().any(|(i, _)| *i == c) || out.len() >= MAX_DEPTH {
            return Err(error(
                "dms.container_chain",
                "the chain of archives is too deep or runs in a circle",
                json!({ "id": id, "hint": "close the archive with finishUnpack, outcome skipped and note archive.too_deep; a circle is unlinked by a clerk" }),
            ));
        }
        let v = system.get(&c)?;
        next = container_of(&v);
        let record = find_records(system, UNPACK_RECORD, &c)?.into_iter().next();
        out.push((c, record));
    }
    Ok(out)
}

/// Parts the archive has for paths of the call, as `(path, id)`. A query does not follow
/// references, so the parts carry the archive's id in `archiveId`; the link `container` decides.
fn existing(system: &dyn Host, id: &str, view: &Value, parts: &[NewPart]) -> Result<Vec<Existing>, String> {
    // an archive whose view lists no parts and no loose parts (and is not cut short there) has none
    let truncated = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| matches!(x.as_str(), Some(END_PARTS | END_LOOSE_PARTS))));
    if listed(view, END_PARTS).is_empty() && listed(view, END_LOOSE_PARTS).is_empty() && !truncated {
        return Ok(vec![]);
    }
    let list = parts.iter().map(|p| quote(p.path)).collect::<Vec<_>>().join(", ");
    let filter = format!("archiveId = {} and archivePath in ({list})", quote(id));
    // a loose part counts only if it is one of this archive (see `is_loose_of`)
    let me = system.me()?;
    let mut found = vec![];
    let mut after: Option<String> = None;
    for _ in 0..PAGES {
        let mut q = json!({ "where": filter, "limit": PAGE, "references": true });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &q)?;
        for item in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            if (listed(item, END_CONTAINER).iter().any(|c| c == id)
                || (listed(item, END_CONTAINER_OF).iter().any(|c| c == id) && is_loose_of(item, id, &me)))
                && let (Some(p), Some(i)) = (
                    attribute(item, DOCUMENT, "archivePath").and_then(Value::as_str),
                    item.get("id").and_then(Value::as_str),
                )
            {
                found.push(Existing {
                    path: p.to_string(),
                    id: i.to_string(),
                    sha256: crate::view::content_sha(item).map(String::from),
                    run: attribute(item, DOCUMENT, "archiveRun").and_then(Value::as_i64),
                    frozen: is_frozen(item),
                    size: item.get("content").and_then(|c| c.get("size")).and_then(Value::as_i64),
                });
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

/// The records with `waiting` of the archives inside `id`: the archives among its parts (found by
/// `archiveId` and media type, page by page), then their records in groups.
fn waiting(system: &dyn Host, id: &str) -> Result<Vec<String>, String> {
    let types = ARCHIVES.iter().map(|a| quote(a)).collect::<Vec<_>>().join(", ");
    let filter = format!("archiveId = {} and _content.mediaType in ({types})", quote(id));
    let mut inner = vec![];
    let mut after: Option<String> = None;
    let mut complete = false;
    for _ in 0..PAGES {
        let mut q = json!({ "where": filter, "limit": PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &q)?;
        inner.extend(
            page.get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from)),
        );
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => {
                complete = true;
                break;
            }
        }
    }
    if !complete {
        return Err(error(
            "dms.too_many_parts",
            "too many archives inside to release",
            json!({ "id": id, "hint": "a clerk starts the archives inside with dms:retry (what unpack)" }),
        ));
    }
    let mut out = vec![];
    for group in inner.chunks(WAITING_GROUP) {
        let ids = group.iter().map(|i| quote(i)).collect::<Vec<_>>().join(", ");
        let q = json!({ "where": format!("unpackState = 'waiting' and documentId in ({ids})"), "limit": PAGE });
        let page = system.query(UNPACK_RECORD, &q)?;
        out.extend(
            page.get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from)),
        );
    }
    Ok(out)
}

/// Archives inside asked for their records at once.
const WAITING_GROUP: usize = 50;

/// A whole-number attribute of an unpacking record's view; 0 when absent.
fn count(view: &Value, name: &str) -> i64 {
    attribute(view, UNPACK_RECORD, name).and_then(Value::as_i64).unwrap_or(0)
}

/// Operations bound to the version of record `id` read before (two writers without a lock cannot
/// both write); a view without a version is refused rather than written unbound.
fn bound(ops: Vec<Value>, id: &str, view: &Value) -> Result<Value, String> {
    match view.get("_version").filter(|v| !v.is_null()) {
        Some(v) => Ok(json!({ "ops": ops, "expectVersions": { id: v } })),
        None => Err(error(
            "dms.order_result",
            "the kernel reported no version for the record",
            json!({ "id": id, "hint": "the version binds the counts; try again" }),
        )),
    }
}
