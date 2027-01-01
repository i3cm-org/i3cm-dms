//! Archives: an unpacker locks an archive that carries `dms:UnpackPending` through the named filter
//! `unpack`, stores the archive's files as parts of it with `addParts`, group by group, and closes
//! the unpacking with `finishUnpack`. A failed attempt is no call of this module: the unpacker
//! reports it to the kernel (`POST /v1/objects/{id}/fail` with `type: "dms:UnpackPending"`, `final`
//! for an archive that cannot be read), which counts the attempts and attaches
//! `dms:UnpackPendingFailure` after the last one.
//!
//! `addParts {id, parts: [{ticket?, mediaType, path, size, filename?, sha256?}], contentHash, tool?, toolVersion?} ->
//! {parts: [{path, id, kept?} | {path, needsUpload}], replaced?}` or `{id, partsDeleted, partsMore: true}`
//!
//! An entry without `ticket` is a query (`sha256` required): is a part of this path and these
//! bytes there already? It creates and deletes nothing, except that it confirms a part of earlier
//! content with these bytes for the current content (its `archiveSha256` becomes the archive's
//! hash). Answered `kept: true` with the part's id when the archive has one, else
//! `needsUpload: true`. Queries and uploads mix in one call.
//!
//! Checked in this order, before anything is written:
//!
//! 1. the parameters: at most 50 parts per call; `path` is the file's path in the archive with
//!    `/`: not empty, no leading `/`, no empty, `.` or `..` segment, no backslash, no control
//!    characters, at most 1024 bytes, unique in the call; `size` is the unpacked size in bytes;
//!    `filename` defaults to the last segment of `path`, made a plain file name; `ticket` is a
//!    pickup ticket (the former name `upload` is refused, `dms.bad_params`), absent in a query;
//! 2. the archive: gone for the carrier is answered with `done: "document_gone"`; the caller reads
//!    it; without content it is answered with `done: "no_content"` (its `dms:UnpackPending` is
//!    detached, nothing of the call is stored); content of an archive media type ([`ARCHIVES`]),
//!    else `dms.not_an_archive`; it carries `dms:UnpackPending`, else `dms.unpack_closed` (it was
//!    unpacked, or it is not up for unpacking); no open failure of the kernel (`dms.failure_open`);
//!    the caller may write `dms:UnpackPending` there and has `derive` on it (`rights.denied`);
//! 3. an empty list of parts is `dms.bad_params`;
//! 4. `contentHash` is required (`dms.bad_params`) and must be the archive's current content, which
//!    is the content `dms:UnpackPending` names, else `dms.content_changed`;
//! 5. the chain of archives above runs in no circle (`dms.container_chain`, `params.note:
//!    "archive.recursive"`: the archive contains itself) and holds fewer than 32 archives
//!    (`dms.nesting_limit`, a technical limit of replacing and deleting parts, not one of the
//!    business). The content hook gives such an archive no `dms:UnpackPending` but a log with the
//!    note `archive.recursive` or `archive.nesting_limit`, so these answers meet only work armed
//!    otherwise (a clerk's `dms:retry`, links changed after the content);
//! 6. a path the archive has a part for already: a part of the current content (`archiveSha256`
//!    the archive's hash) refuses an upload and a query with other bytes (`dms.duplicate_part`,
//!    with `params.existing: [{path, id}]`), a query with the same bytes is answered `kept`; a part
//!    of earlier content (another `archiveSha256`, or none) that is not frozen is kept and
//!    confirmed when `sha256` (the hex hash the upload answered) equals its `_content.sha256`, and
//!    otherwise left to an upload, which deletes it with its own parts and replaces it (`replaced`
//!    counts them); a frozen part with the same bytes is answered `kept` (a query and an upload
//!    alike), with other bytes it refuses as a duplicate. More than 50 to delete (parts inside replaced archives count): the
//!    call deletes 50 as the carrier and answers `{id, partsDeleted, partsMore: true}`, nothing else
//!    written; the same call again goes on. `sha256` is the unpacker's word.
//!
//! Then, as the carrier `system`, in one order: the confirmations and the new parts (documents in
//! the archive's first room that is not protected (since 0.8.0-alpha.6), with `archivePath`, `archiveId` and `archiveSha256`, linked to the
//! archive before their content from the caller's tickets). The content hook gives an archive
//! among them its own `dms:UnpackPending` at once, unless its content is that of the archive or of
//! an archive above it (an archive that contains itself is not unpacked again; `finishUnpack`
//! notes it) or 32 archives lie above it. A part of earlier content that is kept and confirmed
//! for the current content and carries such a log has it judged again: when nothing stands in the
//! way any more, the log is detached and `dms:UnpackPending` attached; another note replaces it. At an archive that is not frozen the parts are linked as `container`: the kernel
//! lists them in all rooms of the archive, they inherit its rights and go with it. The kernel nests
//! parts of one type at most four levels below the outermost whole: the files of an archive at the
//! fourth level (counted along `container` up to the first `containerOf` or the top) are loose
//! parts (`containerOf`, [`loose`](crate::loose)), created in the first room of the outermost
//! archive of the chain and placed in its other rooms; a loose part is a whole of its own, so the
//! files of an archive among them are parts again. Should the kernel still refuse a part as too
//! deep (`partOf.too_deep`), that is answered as `dms.too_deep`, a final failure. A frozen archive
//! carries no `dms:UnpackPending`; the loose form stays for the parts that versions before 0.7.0
//! created at frozen archives. A call of queries that confirms and replaces nothing writes nothing.
//!
//! `finishUnpack {id, outcome, contentHash, tool?, toolVersion?, total?, note?, notes?, md?} ->
//! {id, parts, bytes, partsDeleted?, partsKept?}` or `{id, partsDeleted, partsMore: true}`
//!
//! * `outcome`: `ok` (every file is a part) or `empty` (no files; refused when the archive has
//!   parts of its current content, `dms.unpack_outcome`). `failed` and `skipped` of versions
//!   before 0.7.0 are refused (`dms.unpack_outcome`): a failed attempt goes to the kernel;
//! * `md` (the table of contents) only with `ok`; `mdplain` is cut by the module and refused as a
//!   parameter; an earlier table of contents is replaced; no `data:` URI;
//! * `notes`: at most 100 notes `{code, path?, id?, count?}` for the log (`code` 1 to 100
//!   characters, such as `link.skipped` or `name.shortened`; `count` a non-negative integer, such
//!   as the entries a summary note stands for); `note`, the deprecated free text of versions before
//!   0.7.0, is kept as one note whose code is a known earlier reason (`archive.encrypted`,
//!   `archive.limit`) when its text starts with one, else `legacy.note`; the text is not kept;
//! * the same checks 2, 4 and 5 as `addParts`;
//! * the parts and loose parts of earlier content (another `archiveSha256`, or none) are deleted
//!   first, frozen ones stay (`partsKept`), at most 50 per call: an answer `{id, partsDeleted,
//!   partsMore: true}` wrote nothing else and asks for the same call again;
//! * then, as the carrier, in one order: `dms:UnpackLog` written (attached or replaced) with the
//!   hash, the tool, the time, the parts and bytes of the current content counted by the module,
//!   `total` and the notes, to which the module adds `{code: "archive.recursive", path}` for each
//!   part whose content is that of the archive or of an archive above it, and `unpackKept` (since
//!   0.7.0-alpha.25): the ids of the parts of earlier content left in place (an open task, a live
//!   reference, not proven free, frozen parts inside), at most 200, with `unpackKeptMore: true`
//!   when there are more or not all were read; `md`; `dms:UnpackPending` detached.
//!
//! The chain of archives and the check of paths follow both bindings of a part, `container` and
//! `containerOf`. dms sets no limit of its own on the parts of an archive or a tree of archives:
//! the unpacker's limits and the kernel's limits of an order or a transaction decide.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::archives::{ARCHIVE_SHA, detach_pending, has_failure, is_pending, part_sha, pending_sha};
use crate::blocked::Reader;
use crate::loose::{LOOSE_OF, MAX_PART_LEVEL, is_loose_of, part_form, place_in_rest};
use crate::records::{DONE_NO_CONTENT, check_content, done};
use crate::render::{has_data_uri, is_plain_name};
use crate::view::{attribute, container_of, content_sha, has_type, is_frozen, listed, media_type, rooms_of};
use crate::{
    DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_LOOSE_PARTS, END_PARTS, Host, TEXT_MD, UNPACK_LOG, UNPACK_PENDING, bad_param, created,
    error, is_not_found, media_type_param, opt_str, opt_text, quote, required, ticket, with_hint,
};

/// The media types the unpackers take.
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
/// Longest path in bytes.
const MAX_PATH_BYTES: usize = 1024;
/// Pages of the duplicate search and of the count of parts.
const PAGE: u32 = 500;
const PAGES: usize = 20;
/// Notes kept in the log, and the longest code of a note.
pub const MAX_NOTES: usize = 100;
const MAX_NOTE_CODE: usize = 100;
/// Longest path or id of a note.
const MAX_NOTE_FIELD: usize = 1024;
/// The tool named in the log when the unpacker names none.
pub const UNKNOWN_TOOL: &str = "unknown";
/// The code of a note when the parts could not all be counted.
/// Written by `finishUnpack` up to 0.7.0-alpha.10 (it counted at most 10,000 parts; since
/// 0.7.0-alpha.11 it counts all of them over several calls), and by the hook `onUnpackDetached`,
/// which counts at most 1,000 (2,000 up to 0.7.0-alpha.27, 5,000 up to 0.7.0-alpha.25) in its one
/// call.
pub const NOTE_COUNT_PARTIAL: &str = "count.partial";
/// The code of a note for a part whose content is that of the archive or of an archive above it:
/// it is not unpacked again.
pub const NOTE_RECURSIVE: &str = "archive.recursive";
/// The code of the note in the log of an archive with 32 archives or more above it: it is not
/// unpacked, its unpacking would be refused with `dms.nesting_limit`.
pub const NOTE_NESTING_LIMIT: &str = "archive.nesting_limit";

const OUTCOMES: [&str; 2] = ["ok", "empty"];

struct NewPart<'a> {
    /// The pickup ticket of the uploaded file; `None` for a query: is a part of this path and
    /// these bytes there already, or is the file to be uploaded?
    ticket: Option<&'a str>,
    media_type: String,
    path: &'a str,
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
    /// The archive content the part belongs to (`archiveSha256`).
    archive_sha: Option<String>,
    frozen: bool,
    /// The part is an archive that may carry a log written instead of the work: an archive media
    /// type, and `dms:UnpackLog` among its types when the query item lists them.
    may_skip: bool,
}

/// An archive up for unpacking, as the carrier read it.
struct Archive {
    id: String,
    view: Value,
    /// The hex hash of its current content.
    sha: String,
}

enum Start {
    Answer(Value),
    Proceed(Archive),
}

/// Check 2 of `addParts` and `finishUnpack`.
///
/// The archive is read as the caller first: an id the caller cannot read (unknown, deleted, or not
/// readable for it) is [`crate::not_found`], the same answer for all three, and for every caller.
/// Nothing of a deleted archive is left to tell it by (its work type and log were parts of it), so
/// a gone archive is always `object.not_found`, never `done: "document_gone"`. The caller's rights
/// come before the archive's state: `derive` first; `write` on `dms:UnpackPending` as soon as the
/// carrier's view shows the type attached (the kernel answers a right on one type `false` for an
/// object that does not carry it, so it is not asked of a closed archive).
fn start(caller: &dyn Host, system: &dyn Host, id: &str) -> Result<Start, String> {
    crate::read_as_caller(caller, id)?;
    let denied = || {
        error(
            "rights.denied",
            "unpacking needs the right to write dms:UnpackPending and derive on the archive",
            json!({ "id": id, "hint": "use the account of a drone with the profile dms:unpacker" }),
        )
    };
    // `derive` stays granted in a protected room: a refusal is a real one
    if !caller.may(id, "derive")? {
        return Err(denied());
    }
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(crate::not_found(id)),
        Err(e) => return Err(e),
    };
    // a refused write of the work type when every room of the archive is protected is the
    // kernel's `room.protected` ([`crate::protection`]), so that an unpacker lays the archive
    // aside instead of giving up for want of a right it holds
    if is_pending(&view) && !caller.may(id, &format!("write@{UNPACK_PENDING}"))? {
        return Err(crate::protection::or_all_protected(
            &[caller, system],
            &rooms_of(&view),
            "write",
            denied(),
        ));
    }
    let Some(sha) = content_sha(&view).map(String::from) else {
        // content removed since the work was attached: nothing to unpack
        if is_pending(&view) && !has_failure(&view) {
            system
                .order(&json!([detach_pending(id)]))
                .map_err(|e| with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
        }
        return Ok(Start::Answer(done(id, DONE_NO_CONTENT)));
    };
    if !is_archive(media_type(&view)) {
        return Err(error(
            "dms.not_an_archive",
            "the document is not an archive the module unpacks",
            json!({ "id": id, "mediaType": media_type(&view), "hint": "take archives from the filter unpack" }),
        ));
    }
    if !is_pending(&view) {
        return Err(error(
            "dms.unpack_closed",
            "the archive is not up for unpacking",
            json!({ "id": id, "hint": "release the lock; to unpack it again, a clerk calls dms:retry with what unpack" }),
        ));
    }
    if has_failure(&view) {
        return Err(failure_open(id));
    }
    Ok(Start::Proceed(Archive {
        id: id.to_string(),
        view,
        sha,
    }))
}

/// The unpacking failed for good: the kernel's failure stands until it is resolved.
pub fn failure_open(id: &str) -> String {
    error(
        "dms.failure_open",
        "the unpacking of the archive failed for good",
        json!({ "id": id, "hint": "resolve the failure in the kernel's failure list first: POST /v1/failures/{id}/dms:UnpackPending/retry or …/discard" }),
    )
}

/// Check 4: `contentHash` (`sha256:…`, as read when the archive was taken) is required, and the
/// content must still be that one, also the one the work names: parts of an old and a new archive
/// never mix.
fn content_check(a: &Archive, params: &Value) -> Result<(), String> {
    let Some(want) = opt_str(params, "contentHash")? else {
        return Err(bad_param(
            "contentHash",
            "the hash of the content unpacked",
            "send contentHash: sha256:<hex> of the archive as read when it was taken",
        ));
    };
    check_content(&a.view, &a.id, want)?;
    if pending_sha(&a.view).is_some_and(|p| !p.eq_ignore_ascii_case(&a.sha)) {
        return Err(error(
            "dms.content_changed",
            "the archive's unpacking work is on other content than the one unpacked",
            json!({ "id": a.id, "hint": "release the lock; a clerk calls dms:retry with what unpack" }),
        ));
    }
    Ok(())
}

pub fn add_parts(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the archive")?;
    // named for the log at `finishUnpack`; checked here as there
    opt_str(params, "tool")?;
    opt_str(params, "toolVersion")?;
    let parts = parts(params)?;

    let a = match start(caller, system, id)? {
        Start::Answer(a) => return Ok(a),
        Start::Proceed(a) => a,
    };
    if parts.is_empty() {
        return Err(bad_param(
            "parts",
            "expected a list of parts",
            "give a JSON array of {ticket, mediaType, path, size}",
        ));
    }
    content_check(&a, params)?;
    let chain = chain(system, id, &a.view)?;
    // parts are created in the archive's first free room and listed by the kernel in all of its rooms;
    // loose parts of a frozen archive are placed in the others by the module, loose parts below
    // the fourth level in all rooms of the outermost archive
    let form = part_form(is_frozen(&a.view), chain.level);
    let rooms = if chain.level >= MAX_PART_LEVEL && !chain.top_rooms.is_empty() {
        chain.top_rooms.clone()
    } else {
        rooms_of(&a.view)
    };
    let room = rooms.first().cloned().ok_or_else(|| {
        error(
            "dms.order_result",
            "the kernel reported no room for the archive",
            json!({ "id": id }),
        )
    })?;

    // paths the archive has parts for already: a part of earlier content with the same bytes is
    // kept and confirmed for the current content, one with other bytes is replaced by an upload; a
    // part of the current content refuses an upload. A query creates and deletes nothing: `kept`
    // when a part of these bytes is there, else `needsUpload`
    let existing = existing(system, id, &a.view, &parts)?;
    let mut kept: HashMap<&str, &Existing> = HashMap::new();
    let mut replaced: HashSet<String> = HashSet::new();
    let mut conflicts = vec![];
    for e in &existing {
        let Some(p) = parts.iter().find(|p| p.path == e.path) else {
            continue;
        };
        let earlier = e.archive_sha.as_deref() != Some(a.sha.as_str());
        let same = p.sha256.is_some() && p.sha256 == e.sha256;
        match (p.ticket.is_some(), earlier, e.frozen, same) {
            // a part of earlier content with the same bytes is kept and confirmed
            (_, true, false, true) => {
                kept.insert(p.path, e);
            }
            // a query keeps what is there with the same bytes: a part of the current content; a
            // frozen part with the same bytes is kept for a query and an upload alike (it cannot be
            // confirmed or replaced, and stays anyway)
            (false, false, _, true) | (_, _, true, true) => {
                kept.insert(p.path, e);
            }
            // other bytes: a query leaves the part of earlier content to an upload or to
            // `finishUnpack`; an upload replaces it
            (false, true, false, false) => {}
            (true, true, false, false) => {
                replaced.insert(e.id.clone());
            }
            // a part of the current content, or a frozen part, with other bytes (or, for an upload,
            // with any bytes): it is there already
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
        // the replaced parts only, read one by one: never all parts of a large archive
        let mut ids: Vec<String> = replaced.iter().cloned().collect();
        ids.sort();
        let mut p = crate::parts::plan_delete_listed(system, id, &ids, crate::parts::PARTS_PER_CALL)?;
        // a replaced part with an open task stays, named with the referenced ones
        p.open_as_referenced();
        if p.more {
            // more than one call deletes (parts inside replaced archives count): this call only
            // deletes, as the carrier; the same call again goes on
            system.order(&Value::Array(p.ops.clone()))?;
            let mut out = json!({ "id": id, "partsDeleted": p.deleted, "partsMore": true,
                "hint": "parts of earlier content are being deleted: send the same call again (a new idempotency key)" });
            p.referenced.answer(&mut out, Reader::Caller(caller));
            return Ok(out);
        }
        p
    };

    // a part to create is created in the first room that is not protected (a part of the whole,
    // not loose, lies in every room of it through the kernel; a loose part needs every room free).
    // Asked only when a part is created: queries, kept parts and the deleting step answer as
    // before in a protected room
    let creates = parts.iter().any(|p| p.ticket.is_some() && !kept.contains_key(p.path));
    let (room, rooms) = if creates {
        let rooms = crate::protection::creation_rooms(&[system], &rooms, form.loose)?;
        (rooms.first().cloned().unwrap_or(room), rooms)
    } else {
        (room, rooms)
    };

    // the parts, as the carrier; the link before the content, so that the content hook finds an
    // archive among them inside this one
    let mut ops = replacing.ops.clone();
    for (i, p) in parts.iter().enumerate() {
        if let Some(e) = kept.get(p.path) {
            if !e.frozen && e.archive_sha.as_deref() != Some(a.sha.as_str()) {
                ops.push(json!({ "op": "update", "id": e.id, "types": { DOCUMENT: { ARCHIVE_SHA: a.sha, "archiveRun": null } } }));
                // a part that carries a log instead of the work (it contained itself, or lay too
                // deep) is judged again: the archive's content above it is another now
                if e.may_skip {
                    match system.get(&e.id) {
                        Ok(pv) => ops.extend(crate::archives::rejudge(system, &e.id, &pv, Some(now))?),
                        Err(err) if is_not_found(&err) => {}
                        Err(err) => return Err(err),
                    }
                }
            }
            continue;
        }
        let Some(ticket) = p.ticket else {
            continue;
        };
        let r = part_ref(id, i);
        let mut attrs = json!({ "title": p.filename, "archivePath": p.path, "archiveId": id, ARCHIVE_SHA: a.sha });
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
    let result = if ops.is_empty() {
        json!({})
    } else {
        system.order(&Value::Array(ops)).map_err(|e| too_deep(e, id))?
    };
    let out = parts
        .iter()
        .enumerate()
        .map(|(i, p)| match (kept.get(p.path), p.ticket) {
            (Some(e), _) => Ok(json!({ "path": p.path, "id": e.id, "kept": true })),
            (None, Some(_)) => Ok(json!({ "path": p.path, "id": created(&result, &part_ref(id, i))? })),
            (None, None) => Ok(json!({ "path": p.path, "needsUpload": true })),
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut out = json!({ "parts": out });
    if replacing.deleted > 0 {
        out["replaced"] = json!(replacing.deleted);
    }
    replacing.referenced.answer(&mut out, Reader::Caller(caller));
    Ok(out)
}

/// The kernel's refusal of parts nested too deep (`partOf.too_deep`: parts of the same type nest at
/// most four levels below the topmost whole) as `dms.too_deep`, which the unpacker reports to the
/// kernel as a final failure; any other error as it is. Should not occur: below the fourth level
/// the module stores loose parts.
fn too_deep(e: String, id: &str) -> String {
    if crate::error_id(&e).as_deref() != Some("partOf.too_deep") {
        return e;
    }
    error(
        "dms.too_deep",
        "the archive lies too deep in other archives for its files to be stored as parts",
        json!({ "id": id, "hint": "parts nest at most four levels below the outermost archive: report the attempt with POST /v1/objects/{id}/fail, type dms:UnpackPending, final: true" }),
    )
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
    let outcome = required(params, "outcome", "give the outcome: ok or empty")?;
    if matches!(outcome, "failed" | "skipped") {
        return Err(error(
            "dms.unpack_outcome",
            "a failed or skipped unpacking is reported to the kernel, not closed here",
            json!({ "id": id, "outcome": outcome,
                    "hint": "release the lock and report POST /v1/objects/{id}/fail with type dms:UnpackPending (final: true for an archive that cannot be read)" }),
        ));
    }
    if !OUTCOMES.contains(&outcome) {
        return Err(bad_param("outcome", "unknown outcome", "use ok or empty"));
    }
    let tool = opt_str(params, "tool")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let total = match params.get("total") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .filter(|n| *n >= 0)
                .ok_or_else(|| bad_param("total", "expected a whole number of at least 0", "leave it out if unknown"))?,
        ),
    };
    let mut notes = notes(params)?;
    let md = opt_text(params, "md")?.filter(|t| !t.trim().is_empty());
    if md.is_some() && outcome != "ok" {
        return Err(error(
            "dms.unpack_payload",
            "only the outcome ok carries a table of contents",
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

    let a = match start(caller, system, id)? {
        Start::Answer(a) => return Ok(a),
        Start::Proceed(a) => a,
    };
    content_check(&a, params)?;
    let chain = chain(system, id, &a.view)?;

    let cursor = cursor_of(params, &a.sha)?;
    if cursor.close {
        return close(system, id, &a, &cursor);
    }

    // the parts of earlier content go first, in batches: an answer with `partsMore` asks for the
    // same call again. They are found by a query, never by reading every part of the archive, and
    // looked for in every call (also one with `next`: after the first call there are none, and a
    // `next` handed in at the start skips nothing)
    let leftovers = leftovers(system, id, Some(&a.sha), &HashSet::new())?;
    if leftovers.more {
        system.order(&Value::Array(leftovers.ops.clone()))?;
        let mut out = json!({ "id": id, "partsDeleted": leftovers.deleted, "partsMore": true,
                              "hint": "parts of earlier content are being deleted; call finishUnpack again with the same parameters" });
        leftovers.referenced.answer(&mut out, Reader::Caller(caller));
        return Ok(out);
    }
    // the archive's own content and that of the archives above it: a part with one of them is not
    // unpacked again, and the log says so
    let mut loops = chain.shas.clone();
    loops.push(a.sha.to_ascii_lowercase());
    // the parts of the current content, counted over several calls: an answer with `more` and
    // `next` asks for the same call again with that `next`; only the last call writes the log
    // `empty`: no part of the current content at all, asked of the kernel, whatever `next` says
    if outcome == "empty" {
        let filter = format!("archiveId = {} and {ARCHIVE_SHA} = {}", quote(id), quote(&a.sha));
        let page = system.query(DOCUMENT, &json!({ "where": filter, "limit": 10 }))?;
        let any = page
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|v| part_sha(v) == Some(a.sha.as_str()));
        if any {
            return Err(error(
                "dms.unpack_outcome",
                "an archive with parts is not empty",
                json!({ "id": id, "hint": "report ok" }),
            ));
        }
    }
    let deleted_before = cursor.deleted;
    let (through, kept_before, count_before) = (cursor.through, cursor.kept, cursor.count);
    let counted = if through {
        // the call before ended the count: this one writes the log of it and counts nothing
        CountStep {
            count: cursor.count,
            bytes: cursor.bytes,
            recursive: cursor.recursive,
            limited: cursor.limited,
            next: None,
        }
    } else {
        count_some(system, id, &a.sha, &loops, cursor, COUNT_PAGES_PER_CALL)?
    };
    // the parts of earlier content deleted by the calls with `next` so far and by this one
    let deleted = deleted_before.saturating_add(leftovers.deleted as i64);
    if counted.next.is_none() && !through && counted.count > CLOSE_APART && counted.count > count_before {
        // a large archive: the call that ends the count writes no log (the deletions of this call
        // only), the next call writes it with nothing else to do, the one after it detaches. A call
        // whose count found nothing new (the last page was full, the one after it empty) writes the
        // log itself: it did no work, and its answer then shows progress by `close`
        if !leftovers.ops.is_empty() {
            system.order(&Value::Array(leftovers.ops.clone()))?;
        }
        let kept = kept_frozen(system, id, &a.sha)?;
        let mut next = json!({ "sha256": a.sha, "counted": true, "parts": counted.count, "bytes": counted.bytes });
        if !counted.recursive.is_empty() {
            next["recursive"] = json!(counted.recursive);
        }
        if !counted.limited.is_empty() {
            next["limited"] = json!(counted.limited);
        }
        if deleted > 0 {
            next["deleted"] = json!(deleted);
        }
        if kept > 0 {
            next["kept"] = json!(kept);
        }
        let mut out = json!({ "id": id, "more": true, "next": next, "counted": counted.count,
                              "hint": "the parts are counted; call finishUnpack again with the same parameters and this next to write the log" });
        if deleted > 0 {
            out["partsDeleted"] = json!(deleted);
        }
        leftovers.referenced.answer(&mut out, Reader::Caller(caller));
        return Ok(out);
    }
    if let Some(mut next) = counted.next {
        // deletions of this call are written now: the count goes on in the next call
        if !leftovers.ops.is_empty() {
            system.order(&Value::Array(leftovers.ops.clone()))?;
        }
        if deleted > 0 {
            next["deleted"] = json!(deleted);
        }
        let mut out = json!({ "id": id, "more": true, "next": next, "counted": counted.count,
                              "hint": "the parts are being counted; call finishUnpack again with the same parameters and this next" });
        if deleted > 0 {
            out["partsDeleted"] = json!(deleted);
        }
        leftovers.referenced.answer(&mut out, Reader::Caller(caller));
        return Ok(out);
    }
    let (count, bytes) = (counted.count, counted.bytes);
    let skipped = counted
        .recursive
        .iter()
        .map(|p| (NOTE_RECURSIVE, p))
        .chain(counted.limited.iter().map(|p| (NOTE_NESTING_LIMIT, p)));
    for (code, path) in skipped {
        if notes.len() >= MAX_NOTES {
            break;
        }
        if !notes.iter().any(|n| n["code"] == code && n["path"] == path.as_str()) {
            notes.push(json!({ "code": code, "path": path }));
        }
    }

    let mut values = Map::new();
    values.insert("sha256".into(), json!(a.sha));
    values.insert("tool".into(), json!(tool.unwrap_or(UNKNOWN_TOOL)));
    values.insert("toolVersion".into(), tool_version.map_or(Value::Null, |v| json!(v)));
    values.insert("at".into(), json!(now));
    values.insert("partCount".into(), json!(count));
    values.insert("byteCount".into(), json!(bytes));
    values.insert("total".into(), total.map_or(Value::Null, |v| json!(v)));
    values.insert("notes".into(), if notes.is_empty() { Value::Null } else { Value::Array(notes) });
    // the parts of earlier content this unpacking leaves in place, for `checkArchives`
    let (kept_ids, kept_more) = crate::archives::kept_values(&leftovers.remaining, leftovers.unread);
    values.insert(crate::archives::KEPT.into(), kept_ids);
    values.insert(crate::archives::KEPT_MORE.into(), kept_more);
    let mut ops = leftovers.ops.clone();
    if has_type(&a.view, UNPACK_LOG) {
        ops.push(json!({ "op": "update", "id": id, "types": { UNPACK_LOG: values } }));
    } else {
        // every optional attribute named, `null` where not set: the kernel may revive the values of
        // an earlier log that was detached (see `declared`)
        ops.push(crate::declared::attach(id, UNPACK_LOG, Value::Object(values)));
    }
    if let Some(md) = md {
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MD, "content": md }));
    }
    if count > CLOSE_APART {
        // a large archive: this call writes the log, the next one only detaches the work type, so
        // that the kernel's checks after the detach have the next call's time to themselves; the
        // frozen parts that stay were looked for by the call that ended the count
        system.order(&Value::Array(ops))?;
        let kept = if through {
            kept_before
        } else {
            kept_frozen(system, id, &a.sha)? as i64
        };
        let mut next = json!({ "sha256": a.sha, "close": true, "parts": count, "bytes": bytes, "at": now });
        if deleted > 0 {
            next["deleted"] = json!(deleted);
        }
        if kept > 0 {
            next["kept"] = json!(kept);
        }
        let mut out = json!({ "id": id, "more": true, "next": next, "counted": count,
                              "hint": "the log is written; call finishUnpack again with the same parameters and this next to end the work" });
        if deleted > 0 {
            out["partsDeleted"] = json!(deleted);
        }
        leftovers.referenced.answer(&mut out, Reader::Caller(caller));
        return Ok(out);
    }
    ops.push(detach_pending(id));
    system.order(&Value::Array(ops))?;
    let mut out = json!({ "id": id, "parts": count, "bytes": bytes });
    if deleted > 0 {
        out["partsDeleted"] = json!(deleted);
    }
    let kept = kept_frozen(system, id, &a.sha)?;
    if kept > 0 {
        out["partsKept"] = json!(kept);
    }
    leftovers.referenced.answer(&mut out, Reader::Caller(caller));
    Ok(out)
}

/// The last call of the unpacking of a large archive (a `next` with `close`): the call before wrote
/// the log of the current content, this one only detaches `dms:UnpackPending` and answers the
/// count that `next` carries. Nothing is counted or looked for again: the deletion of the parts of
/// earlier content ran in the calls before, and the end of the order (`checkArchives`) still holds
/// the parts against the log. The close is bound to the log of this run: the archive must carry a
/// log of its current content whose `partCount`, `byteCount` and `at` are those of `next`
/// (`parts`, `bytes`, `at`); otherwise the `next` is not of this unpacking (`dms.bad_params`).
fn close(system: &dyn Host, id: &str, a: &Archive, cursor: &Counted) -> Result<Value, String> {
    let log = |k: &str| crate::view::attribute(&a.view, UNPACK_LOG, k);
    let ours = crate::archives::log_sha(&a.view) == Some(a.sha.as_str())
        && log("partCount").and_then(Value::as_i64) == Some(cursor.count)
        && log("byteCount").and_then(Value::as_i64) == Some(cursor.bytes)
        && match (log("at").and_then(Value::as_str), cursor.at.as_deref()) {
            (Some(logged), Some(at)) => same_instant(logged, at),
            _ => false,
        };
    if !ours {
        return Err(bad_next());
    }
    system.order(&json!([detach_pending(id)]))?;
    let mut out = json!({ "id": id, "parts": cursor.count, "bytes": cursor.bytes });
    if cursor.deleted > 0 {
        out["partsDeleted"] = json!(cursor.deleted);
    }
    if cursor.kept > 0 {
        out["partsKept"] = json!(cursor.kept);
    }
    Ok(out)
}

/// The notes for the log: `notes` (`{code, path?, id?, count?}`, at most [`MAX_NOTES`]) and `note`, the
/// deprecated free text of versions before 0.7.0, as one more note whose code is a known earlier
/// reason when the text starts with one, else `legacy.note` ([`crate::upgrade::legacy_note_code`]);
/// the text itself is not kept.
fn notes(params: &Value) -> Result<Vec<Value>, String> {
    let mut out = note_list(params)?;
    // the deprecated free text: a known earlier reason, else `legacy.note`; the text is not kept;
    // not added beyond the limit or when its code is already among the notes
    if let Some(code) = opt_str(params, "note")?.and_then(crate::upgrade::legacy_note_code)
        && out.len() < MAX_NOTES
        && !out.iter().any(|n| n["code"] == code)
    {
        out.push(json!({ "code": code }));
    }
    Ok(out)
}

/// The parameter `notes`: at most [`MAX_NOTES`] notes `{code, path?, id?, count?}` (also for
/// `finishEInvoice`).
pub(crate) fn note_list(params: &Value) -> Result<Vec<Value>, String> {
    let bad = || {
        bad_param(
            "notes",
            "notes are a list of {code, path?, id?, count?}",
            "give at most 100 notes, each with a code of 1 to 100 characters and, if any, a count of 0 or more",
        )
    };
    let mut out = vec![];
    match params.get("notes") {
        None | Some(Value::Null) => {}
        Some(Value::Array(list)) if list.len() <= MAX_NOTES => {
            for n in list {
                let o = n.as_object().ok_or_else(bad)?;
                if o.keys().any(|k| !matches!(k.as_str(), "code" | "path" | "id" | "count")) {
                    return Err(bad());
                }
                let code = o
                    .get("code")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty() && c.chars().count() <= MAX_NOTE_CODE && !c.chars().any(char::is_control))
                    .ok_or_else(bad)?;
                let mut note = json!({ "code": code });
                for k in ["path", "id"] {
                    match o.get(k) {
                        None | Some(Value::Null) => {}
                        Some(Value::String(v)) if v.len() <= MAX_NOTE_FIELD && !v.chars().any(char::is_control) => {
                            note[k] = json!(v);
                        }
                        Some(_) => return Err(bad()),
                    }
                }
                match o.get("count") {
                    None | Some(Value::Null) => {}
                    Some(c) => {
                        let c = c.as_i64().filter(|c| *c >= 0).ok_or_else(bad)?;
                        note["count"] = json!(c);
                    }
                }
                out.push(note);
            }
        }
        Some(_) => return Err(bad()),
    }
    Ok(out)
}

/// Pages of [`PAGE`] parts `finishUnpack` counts per call (1,000 parts; 2,000 up to
/// 0.7.0-alpha.27, which took up to 14 s on a busy host, 5,000 up to 0.7.0-alpha.25): one call
/// stays well within the kernel's limit for module code (10 s, `module.timeout`), whatever the
/// size of the archive.
pub const COUNT_PAGES_PER_CALL: usize = 2;

/// Pages of [`PAGE`] parts the hook `onUnpackDetached` counts in its one call (1,000 parts since
/// 0.7.0-alpha.28, 2,000 before, for the same reason as [`COUNT_PAGES_PER_CALL`]).
pub const DETACHED_COUNT_PAGES: usize = 2;

/// Parts of the current content above which `finishUnpack` writes the log in one call and detaches
/// `dms:UnpackPending` in the next (since 0.7.0-alpha.26): the kernel's checks after the detach
/// grow with the parts of the archive, and the last call then does nothing else. Since
/// 0.7.0-alpha.28 the call that ends the count does not write the log either: it answers a `next`
/// with `counted`, and the call with that `next` writes the log (with the Markdown, whose text hook
/// runs in the same order) and counts nothing.
pub const CLOSE_APART: i64 = PAGE as i64;

/// The parts of an archive of its current content, as counted for the log.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Counted {
    pub count: i64,
    pub bytes: i64,
    /// The paths of the parts whose content is one of the hashes asked for, or that carry a log
    /// with `archive.recursive` written instead of the work (a circle of archives); at most
    /// [`MAX_NOTES`].
    pub recursive: Vec<String>,
    /// The paths of the parts that carry a log with `archive.nesting_limit` written instead of the
    /// work; at most [`MAX_NOTES`].
    pub limited: Vec<String>,
    /// The count goes on after this part (ordered by id); `None` at the start.
    pub after: Option<String>,
    /// Parts of earlier content deleted by the calls so far (`deleted` of `next`).
    pub deleted: i64,
    /// The log is written: the call only detaches the work type (`close` of `next`).
    pub close: bool,
    /// The count is through: the call writes the log of `count` and `bytes` without counting again
    /// (`counted` of `next`, since 0.7.0-alpha.28).
    pub through: bool,
    /// Frozen parts of earlier content that stay, as the call that ended the count found them
    /// (`kept` of `next`).
    pub kept: i64,
    /// The time of the log the call before wrote (`at` of a `next` with `close`).
    pub at: Option<String>,
}

/// Whether two RFC 3339 times name the same instant. The kernel stores a `DateTime` and gives it
/// back in its own spelling (`+00:00` for `Z`, fractions of a second with trailing zeros), so the
/// time the module wrote is compared as a time and not as text; what does not read as a time is
/// compared as text.
fn same_instant(a: &str, b: &str) -> bool {
    match (crate::time::parse_rfc3339(a), crate::time::parse_rfc3339(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// The refusal of a `next` that is not of this unpacking.
fn bad_next() -> String {
    bad_param(
        "next",
        "not a next of an answer of finishUnpack for this content",
        "pass next of the previous answer unchanged, or leave it out to start the count",
    )
}

/// Where a count of `finishUnpack` stands between its calls (the [`Counted`] of the answer's `next`):
/// `{sha256, after, parts, bytes, recursive?, limited?, deleted?}` while counting,
/// `{sha256, counted: true, parts, bytes, recursive?, limited?, deleted?, kept?}` when the count is
/// through and the log is still to be written, `{sha256, close: true, parts, bytes, at, deleted?,
/// kept?}` when the log is written; exactly one of `after`, `counted` and `close`. It is the call's
/// own state, handed back unchanged by the drone: a call with `next` writes nothing but deletions
/// of earlier parts until the count is through, so the same call with the same `next` (a repeat
/// after a lost answer) counts the same pages again.
/// The `next` of the call (see [`Counted`]), for the archive's content `sha`; the start without one.
pub(crate) fn cursor_of(params: &Value, sha: &str) -> Result<Counted, String> {
    {
        let bad = bad_next;
        let n = match params.get("next") {
            None | Some(Value::Null) => return Ok(Counted::default()),
            Some(Value::Object(n)) => n,
            Some(_) => return Err(bad()),
        };
        if n.get("sha256").and_then(Value::as_str) != Some(sha) {
            return Err(bad());
        }
        let num = |k: &str| n.get(k).and_then(Value::as_i64).filter(|v| *v >= 0).ok_or_else(bad);
        let paths = |k: &str| -> Result<Vec<String>, String> {
            match n.get(k) {
                None | Some(Value::Null) => Ok(vec![]),
                Some(Value::Array(a)) if a.len() <= MAX_NOTES => a
                    .iter()
                    .map(|p| p.as_str().filter(|p| is_archive_path(p)).map(String::from).ok_or_else(bad))
                    .collect(),
                Some(_) => Err(bad()),
            }
        };
        let close = match n.get("close") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err(bad()),
        };
        let through = match n.get("counted") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err(bad()),
        };
        let after = n.get("after").and_then(Value::as_str).filter(|a| !a.is_empty());
        // exactly one of: a count to go on after `after`, a count through, a close
        if [after.is_some(), through, close].iter().filter(|x| **x).count() != 1 {
            return Err(bad());
        }
        let optional = |k: &str| match n.get(k) {
            None | Some(Value::Null) => Ok(0),
            Some(_) => num(k),
        };
        let count = num("parts")?;
        // a count through is only ever answered for an archive of more than CLOSE_APART parts
        if through && count <= CLOSE_APART {
            return Err(bad());
        }
        Ok(Counted {
            count,
            bytes: num("bytes")?,
            recursive: paths("recursive")?,
            limited: paths("limited")?,
            after: after.map(String::from),
            deleted: optional("deleted")?,
            close,
            through,
            kept: optional("kept")?,
            at: match n.get("at") {
                None | Some(Value::Null) => None,
                Some(Value::String(t)) if !t.is_empty() => Some(t.clone()),
                Some(_) => return Err(bad()),
            },
        })
    }
}

/// The result of [`count_some`]: the count so far, and the `next` of the answer when parts are left.
pub(crate) struct CountStep {
    pub count: i64,
    pub bytes: i64,
    pub recursive: Vec<String>,
    pub limited: Vec<String>,
    pub next: Option<Value>,
}

/// Counts the parts (also loose parts) of archive `id` of content `sha` from `from` on, at most
/// `pages` pages of [`PAGE`], with the paths of those whose content is one of `loops` (lowercase
/// hex) or that carry a log written instead of the work. `next` is set when parts are left.
pub(crate) fn count_some(
    system: &dyn Host,
    id: &str,
    sha: &str,
    loops: &[String],
    from: Counted,
    pages: usize,
) -> Result<CountStep, String> {
    let filter = format!("archiveId = {} and {ARCHIVE_SHA} = {}", quote(id), quote(sha));
    let Counted {
        mut count,
        mut bytes,
        mut recursive,
        mut limited,
        mut after,
        ..
    } = from;
    for _ in 0..pages.max(1) {
        let mut q = json!({ "where": filter, "limit": PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(DOCUMENT, &q)?;
        for item in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            if item.get("id").and_then(Value::as_str).is_none() || part_sha(item) != Some(sha) {
                continue;
            }
            count = count.saturating_add(1);
            bytes = bytes.saturating_add(item.get("content").and_then(|c| c.get("size")).and_then(Value::as_i64).unwrap_or(0));
            let Some(p) = attribute(item, DOCUMENT, "archivePath").and_then(Value::as_str) else {
                continue;
            };
            // the log a part carries instead of the work, when the query item shows its types
            let skip = content_sha(item).and_then(|s| crate::archives::skip_note(item, s));
            if content_sha(item).is_some_and(|s| loops.iter().any(|l| l.eq_ignore_ascii_case(s))) || skip == Some(NOTE_RECURSIVE) {
                if recursive.len() < MAX_NOTES {
                    recursive.push(p.to_string());
                }
            } else if skip == Some(NOTE_NESTING_LIMIT) && limited.len() < MAX_NOTES {
                limited.push(p.to_string());
            }
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => {
                return Ok(CountStep {
                    count,
                    bytes,
                    recursive,
                    limited,
                    next: None,
                });
            }
        }
    }
    let mut next = json!({ "sha256": sha, "after": after, "parts": count, "bytes": bytes });
    if !recursive.is_empty() {
        next["recursive"] = json!(recursive);
    }
    if !limited.is_empty() {
        next["limited"] = json!(limited);
    }
    Ok(CountStep {
        count,
        bytes,
        recursive,
        limited,
        next: Some(next),
    })
}

/// The parts of archive `id` of content `sha`, counted in one call over at most
/// [`DETACHED_COUNT_PAGES`] pages (1,000 parts; the hook `onUnpackDetached`, which cannot ask for
/// another call); `complete` is false when parts were left.
pub(crate) fn count_parts(system: &dyn Host, id: &str, sha: &str, loops: &[String]) -> Result<(CountStep, bool), String> {
    let step = count_some(system, id, sha, loops, Counted::default(), DETACHED_COUNT_PAGES)?;
    let complete = step.next.is_none();
    Ok((step, complete))
}

/// One batch of the deletion of the parts of archive `id` of earlier content that are not frozen,
/// as `system`: with `keep` the current content, the parts with another `archiveSha256` or none;
/// without it every part. Frozen parts stay. The parts are found by query on `archiveId`, a page
/// of [`crate::parts::PARTS_PER_CALL`] at a time, and only they are read: the cost does not grow
/// with the parts of the current content. Hits that give no deletion (not bound to the archive, or
/// holding frozen parts) are paged past, at most [`PAGES`] pages per call; `skip` names parts this
/// call has deleted already.
pub(crate) fn leftovers(system: &dyn Host, id: &str, keep: Option<&str>, skip: &HashSet<String>) -> Result<crate::parts::Parts, String> {
    let limit = crate::parts::PARTS_PER_CALL;
    let filters: Vec<String> = match keep {
        Some(sha) => vec![
            format!(
                "archiveId = {} and not({ARCHIVE_SHA} = {}) and not(_frozen = true)",
                quote(id),
                quote(sha)
            ),
            format!("archiveId = {} and {ARCHIVE_SHA}.empty() and not(_frozen = true)", quote(id)),
        ],
        None => vec![format!("archiveId = {} and not(_frozen = true)", quote(id))],
    };
    // per filter: `Some(after)` while pages are left to read
    let mut cursors: Vec<Option<Option<String>>> = filters.iter().map(|_| Some(None)).collect();
    // parts left out for live references, over the pages
    let mut referenced = crate::blocked::Blocked::default();
    // every candidate found over the pages, in order: what is not deleted stays
    let mut found: Vec<String> = vec![];
    for _ in 0..PAGES {
        let mut ids: Vec<String> = vec![];
        for (filter, cursor) in filters.iter().zip(cursors.iter_mut()) {
            let Some(after) = cursor.clone() else {
                continue;
            };
            let mut q = json!({ "where": filter, "limit": limit });
            if let Some(a) = &after {
                q["after"] = json!(a);
            }
            let page = system.query(DOCUMENT, &q)?;
            *cursor = page.get("next").and_then(Value::as_str).map(|n| Some(n.to_string()));
            for item in page.get("items").and_then(Value::as_array).into_iter().flatten() {
                let Some(pid) = item.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let earlier = keep.is_none_or(|sha| part_sha(item) != Some(sha));
                if is_frozen(item)
                    || !earlier
                    || skip.contains(pid)
                    || attribute(item, DOCUMENT, "archiveId").and_then(Value::as_str) != Some(id)
                {
                    continue;
                }
                if !ids.iter().any(|i| i == pid) {
                    ids.push(pid.to_string());
                }
                if !found.iter().any(|i| i == pid) {
                    found.push(pid.to_string());
                }
            }
        }
        let left = cursors.iter().any(Option::is_some);
        let mut p = crate::parts::plan_delete_listed(system, id, &ids, limit)?;
        // a part with an open task stays, as a frozen one, named with the referenced ones
        p.open_as_referenced();
        referenced.extend(std::mem::take(&mut p.referenced));
        if !p.ops.is_empty() || !left {
            // a full page may hide more: another batch, as this one deletes something
            if left {
                p.more = true;
            }
            p.referenced = referenced;
            let deleted = crate::blocked::deleted_ids(&p.ops);
            p.remaining = found.into_iter().filter(|i| !deleted.contains(i)).collect();
            p.unread = left;
            return Ok(p);
        }
        // nothing deletable among these hits: page on past them
    }
    // more hits than one call pages through, none of them deletable: they stay
    Ok(crate::parts::Parts {
        referenced,
        remaining: found,
        unread: cursors.iter().any(Option::is_some),
        ..Default::default()
    })
}

/// The frozen parts of archive `id` of earlier content, which stay (at most a page of [`PAGE`]).
fn kept_frozen(system: &dyn Host, id: &str, sha: &str) -> Result<usize, String> {
    let frozen = format!("archiveId = {} and _frozen = true", quote(id));
    let page = system.query(DOCUMENT, &json!({ "where": frozen, "limit": PAGE }))?;
    Ok(page
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| is_frozen(v) && part_sha(v) != Some(sha) && attribute(v, DOCUMENT, "archiveId").and_then(Value::as_str) == Some(id))
        .count())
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
        p.get("size").and_then(Value::as_i64).filter(|n| *n >= 0).ok_or_else(|| {
            bad_param(
                "parts.size",
                "a part needs its size in bytes",
                "give the unpacked size as a whole number of at least 0",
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
            filename,
            sha256,
        });
    }
    Ok(out)
}

/// The archives above an archive, as check 5 read them.
struct Chain {
    /// The level of the archive below the outermost whole of its parts: the `container` links
    /// above it, up to the first `containerOf` (a loose part is a whole of its own) or the top.
    level: usize,
    /// The rooms of the outermost archive of the chain (empty when none is above).
    top_rooms: Vec<String>,
    /// The content hashes of the archives above, lowercase hex.
    shas: Vec<String>,
}

/// Check 5: the archives above `id` run in no circle (an id met twice is `dms.container_chain`
/// with the note `archive.recursive`: the archive contains itself, as the content hook judges it,
/// see [`above`]),
/// and fewer than [`MAX_DEPTH`](crate::parts::MAX_DEPTH) of them lie above it
/// (`dms.nesting_limit`). That is no depth limit of the business but a technical one: the parts of
/// an archive are deleted (when replaced, retried or cleared) by a walk of the tree that follows at
/// most that many levels, and every loose part on the way costs the kernel a round of hooks when the
/// outermost archive is deleted.
fn chain(system: &dyn Host, id: &str, view: &Value) -> Result<Chain, String> {
    let mut out = Chain {
        level: 0,
        top_rooms: vec![],
        shas: vec![],
    };
    let mut seen: HashSet<String> = HashSet::from([id.to_string()]);
    let mut counting = true;
    let mut current = view.clone();
    while let Some(c) = container_of(&current) {
        if !seen.insert(c.clone()) {
            return Err(error(
                "dms.container_chain",
                "the archive contains itself: the chain of archives above it runs in a circle",
                json!({ "id": id, "at": c, "note": NOTE_RECURSIVE,
                        "hint": "report the attempt to the kernel as final; the archive is not unpacked, a clerk unlinks the circle" }),
            ));
        }
        let length = seen.len() - 1;
        if length >= crate::parts::MAX_DEPTH {
            return Err(nesting_limit(id, length));
        }
        if counting && listed(&current, END_CONTAINER).contains(&c) {
            out.level += 1;
        } else {
            counting = false;
        }
        current = system.get(&c)?;
        if let Some(s) = content_sha(&current) {
            out.shas.push(s.to_ascii_lowercase());
        }
    }
    if seen.len() > 1 {
        out.top_rooms = rooms_of(&current);
    }
    Ok(out)
}

/// More archives above `id` than the module nests: `dms.nesting_limit` (final).
fn nesting_limit(id: &str, length: usize) -> String {
    error(
        "dms.nesting_limit",
        "the archive lies too deep in other archives for its parts to be cleared again",
        json!({ "id": id, "length": length, "max": crate::parts::MAX_DEPTH,
                "hint": "a technical limit of replacing and deleting parts: report the attempt to the kernel as final" }),
    )
}

/// What the archives above a document say about unpacking new content of it: see [`above`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Above {
    /// Nothing stands in the way: the archive is unpacked.
    Free,
    /// The archive contains itself: its content is that of an archive above it, or the chain of
    /// archives above meets an archive twice. It is not unpacked (it would be without end).
    Recursive,
    /// [`MAX_DEPTH`](crate::parts::MAX_DEPTH) archives or more lie above it: its unpacking would
    /// be refused with `dms.nesting_limit`.
    TooDeep,
}

impl Above {
    /// The note of the log written instead of the work: [`NOTE_RECURSIVE`] or
    /// [`NOTE_NESTING_LIMIT`]; `None` when the archive is unpacked.
    pub(crate) fn note(self) -> Option<&'static str> {
        match self {
            Above::Free => None,
            Above::Recursive => Some(NOTE_RECURSIVE),
            Above::TooDeep => Some(NOTE_NESTING_LIMIT),
        }
    }
}

/// The archives above document `id` with new content `sha` (followed along `container` and
/// `containerOf`, read as `host`), as check 5 reads them: an archive whose content is `sha`, or an
/// archive met twice, is [`Above::Recursive`]; [`MAX_DEPTH`](crate::parts::MAX_DEPTH) archives or
/// more above it are [`Above::TooDeep`]. An archive that cannot be read ends the search.
pub(crate) fn above(host: &dyn Host, id: &str, view: &Value, sha: &str) -> Result<Above, String> {
    let mut seen: HashSet<String> = HashSet::from([id.to_string()]);
    let mut next = container_of(view);
    while let Some(c) = next {
        if !seen.insert(c.clone()) {
            return Ok(Above::Recursive);
        }
        // the archives above: all met but `id`
        if seen.len() > crate::parts::MAX_DEPTH {
            return Ok(Above::TooDeep);
        }
        let v = match host.get(&c) {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => return Ok(Above::Free),
            Err(e) => return Err(e),
        };
        if content_sha(&v).is_some_and(|s| s.eq_ignore_ascii_case(sha)) {
            return Ok(Above::Recursive);
        }
        next = container_of(&v);
    }
    Ok(Above::Free)
}

/// Parts the archive has for paths of the call. A query does not follow references, so the parts
/// carry the archive's id in `archiveId`; the link `container` (or `containerOf`) decides.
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
                    sha256: content_sha(item).map(String::from),
                    archive_sha: part_sha(item).map(String::from),
                    frozen: is_frozen(item),
                    may_skip: is_archive(media_type(item))
                        && item
                            .get("types")
                            .and_then(Value::as_array)
                            .is_none_or(|_| has_type(item, UNPACK_LOG)),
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
