//! Hook `onContent`: runs after new content of a `dms:Document` (also of subtypes), on every way of
//! writing content, as the module's carrier. In this order, and writing only what changes:
//!
//! 1. **Records first**, before any early exit: a document whose media type a tool family handles
//!    has exactly one rendering record (`dms:RenderRecord` in the work room: `documentId`,
//!    `mediaType` normalized, `hasMd` as the document has `md`, `mdTries = 0`); an archive has
//!    exactly one unpacking record (`dms:UnpackRecord`), with `unpackState = waiting` when it lies
//!    in an archive (as a part or a loose part) whose own record is not finished (no attempt yet,
//!    or `partial`). Mails (`message/rfc822`) get none. A second record of a kind is deleted. A new
//!    record carries `inputSha256`, the kernel's hash of the content (`_content.sha256`).
//! 2. **Same or new content?** The kernel runs the hook on every content write, also of the same
//!    bytes, and reports only the current hash. Each record keeps the hash of the content its work
//!    is on (`inputSha256`, written when the record is created, reset, and with each result), and
//!    the hook compares:
//!    * equal at every record: the same content written again; nothing is started again. Only a
//!      rendering record whose media type changed is reset, and `md` and `mdplain` are ended (they
//!      were made for the other media type);
//!    * a record without `inputSha256` (made before 0.6.0-alpha.3 and not yet filled by
//!      `dms:upgradeStock`): the document's deprecated `contentHash` (`sha256:…`), which earlier
//!      versions wrote with the work, stands in for it: different from the current hash is new
//!      content. Without `contentHash` (or equal): its `inputSha256` is filled, nothing else;
//!    * different at a record: new content. A document without any record is unknown and keeps
//!      its `md`: until the kernel passes the earlier hash to the hook, a document without a
//!      record keeps its old `md` when its content is replaced.
//!
//!    Without a hash, at a mail, or with a `contentHash` of another method than `sha256:` (an
//!    object whose module keeps its own key): nothing more to do.
//! 3. **New content:** end `md` and `mdplain`, delete the images of the earlier `md` (derived from
//!    the earlier content; a frozen one is kept and counted in `imagesKept`), end the link `duplicateOf` (the content differs), detach what earlier
//!    versions attached (`dms:Rendition`, `dms:UnpackAttempt`) and end their `unpackState`; reset
//!    the records ([`reset_render_values`], [`reset_unpack_values`]) with the new media type and
//!    hash, or delete a record whose kind the new media type no longer has. The reset always
//!    writes, so that a renderer still working on the old content fails at the record's version.
//!    Parts are not deleted here: they are reconciled by the next unpacking (`dms:addParts`,
//!    `dms:finishUnpack`: a part whose path and content are unchanged is kept, the others go), and
//!    stay readable until then. For that the reset counts `unpackRun` up; parts stored in a run
//!    carry it as `archiveRun`. An archive with parts whose new content is no archive keeps its
//!    record with `unpackState = stale` (one is created when it has none and the content was
//!    replaced): a clerk clears the
//!    parts with `dms:retry` (`what: "unpack"`).
//!
//! All in one order. A frozen document gets no new content, so step 3 meets no frozen document.
//! A renderer or unpacker that holds the lock on a record makes the order fail with the kernel's
//! `lock.held` (the new content is refused); the module adds a hint. One without a lock fails
//! later at the record's version.

use serde_json::{Map, Value, json};

use crate::records::{
    find_records, new_render_record, new_unpack_record, record_media_type, renderable, reset_render_values, reset_unpack_values, unpackable,
};
use crate::view::{all_ends, attribute, container_of, content_sha, has_text, has_type, is_frozen, is_mail, listed};
use crate::{
    DOCUMENT, END_DUPLICATE, END_IMAGES, END_LOOSE_PARTS, END_PARTS, HASH_PREFIX, Host, RENDER_RECORD, RENDITION, TEXT_MD, UNPACK,
    UNPACK_RECORD, error, with_hint,
};

/// What a record says about the content its work is on, compared with the document's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Same,
    Unknown,
    Other,
}

fn input(record: &Value, type_: &str, hash: &str) -> Input {
    match attribute(record, type_, "inputSha256")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        Some(h) if h == hash => Input::Same,
        Some(_) => Input::Other,
        None => Input::Unknown,
    }
}

/// Known limit: the hook writes (resets) the document's records in the order of the new content.
/// While a drone holds the lock on one of them, the kernel refuses that whole order with
/// `lock.held`, so new content cannot be stored until the drone finishes or its lock expires (and
/// drones rarely meet `dms.content_changed`). Planned: pass a locked record by here and let
/// `render` and `addParts` heal a record whose `inputSha256` differs from the current content.
pub fn on_content(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    let view = host.get(id)?;
    if !view.get("content").is_some_and(Value::is_object) {
        return Ok(unchanged("no content"));
    }
    let media = if is_mail(&view) { None } else { record_media_type(&view) };
    let wants_render = renderable(media.as_deref());
    let wants_unpack = unpackable(media.as_deref());
    let renders = find_records(host, RENDER_RECORD, id)?;
    let unpacks = find_records(host, UNPACK_RECORD, id)?;

    let new_hash = content_sha(&view).filter(|_| !is_mail(&view));
    let other_method = attribute(&view, DOCUMENT, "contentHash")
        .and_then(Value::as_str)
        .is_some_and(|h| !h.is_empty() && !h.starts_with(HASH_PREFIX));
    // the hash the records' work is on, compared with the content's
    let hash = new_hash.filter(|_| !other_method);
    // a record of an earlier version has no `inputSha256`: the deprecated `contentHash` the
    // document still carries is the hash of the content that version worked on
    let legacy = attribute(&view, DOCUMENT, "contentHash")
        .and_then(Value::as_str)
        .and_then(|h| h.strip_prefix(HASH_PREFIX))
        .filter(|h| !h.is_empty());
    let judge = |record: &Value, type_: &str, h: &str| match (input(record, type_, h), legacy) {
        (Input::Unknown, Some(l)) if !l.eq_ignore_ascii_case(h) => Input::Other,
        (i, _) => i,
    };
    let render_input = hash.zip(renders.first()).map(|(h, (_, rv))| judge(rv, RENDER_RECORD, h));
    let unpack_input = hash.zip(unpacks.first()).map(|(h, (_, uv))| judge(uv, UNPACK_RECORD, h));
    let replaced = render_input == Some(Input::Other) || unpack_input == Some(Input::Other);
    // the same content under another media type: the rendering starts again
    let media_changed = !replaced
        && render_input.is_some()
        && renders.first().is_some_and(|(_, rv)| {
            attribute(rv, RENDER_RECORD, "mediaType").and_then(Value::as_str) != Some(media.as_deref().unwrap_or(""))
        });

    let mut ops = vec![];
    let fill = |values: &mut Map<String, Value>| {
        if let Some(h) = new_hash {
            values.insert("inputSha256".into(), json!(h));
        }
    };

    // the rendering record, before `md` is ended: ending `md` runs the hook on `md` within this
    // order, and the hook creates a missing record of a renderable document itself; created here
    // first, the hook finds it
    let has_md = has_text(&view, TEXT_MD) && !replaced && !media_changed;
    let mut created = vec![];
    match (renders.first(), wants_render) {
        (None, true) => {
            ops.extend(new_render_record(id, media.as_deref().unwrap_or(""), has_md, new_hash));
            created.push("render");
        }
        (Some((r, _)), true) if replaced || media_changed => {
            let reset = reset_render_values(media.as_deref().unwrap_or(""), new_hash);
            ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: reset } }));
        }
        (Some((r, _)), false) if replaced || media_changed => ops.push(json!({ "op": "delete", "id": r })),
        (Some((r, _)), _) if render_input == Some(Input::Unknown) => {
            let mut v = Map::new();
            fill(&mut v);
            ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: v } }));
        }
        _ => {}
    }
    for (r, _) in renders.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }

    if replaced || media_changed {
        ops.extend(crate::mdplain::end_md_texts(id, &view));
    }
    // the images of the earlier `md` are derived from the earlier content: they go with it
    // a frozen image cannot be deleted: kept and counted, as in `render`, so that it never stops
    // the content write
    let mut images = vec![];
    let mut images_kept = 0;
    if replaced {
        for image in all_ends(host, id, &view, END_IMAGES)? {
            match host.get(&image) {
                Ok(iv) if is_frozen(&iv) => images_kept += 1,
                Err(e) if crate::is_not_found(&e) => {}
                Ok(_) => images.push(image),
                Err(e) => return Err(e),
            }
        }
        for image in &images {
            ops.push(json!({ "op": "delete", "id": image }));
        }
    }
    let has_parts = !listed(&view, END_PARTS).is_empty() || !listed(&view, END_LOOSE_PARTS).is_empty();
    if replaced {
        if !listed(&view, END_DUPLICATE).is_empty() {
            ops.push(json!({ "op": "unlink", "id": id, "end": END_DUPLICATE }));
        }
        // what earlier versions attached to the document
        for t in [RENDITION, UNPACK] {
            if has_type(&view, t) {
                ops.push(json!({ "op": "detach", "id": id, "type": t }));
            }
        }
        if attribute(&view, DOCUMENT, "unpackState").is_some() {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": null } } }));
        }
    }

    // the unpacking record
    let waiting = waits(host, &view)?;
    let mut stale = false;
    match (unpacks.first(), wants_unpack) {
        (None, true) => {
            let mut new = new_unpack_record(id, waiting.then_some("waiting"), new_hash);
            // parts without a record (it was deleted with the content): of an earlier run, which
            // the next unpacking reconciles
            if has_parts {
                new[0]["types"][UNPACK_RECORD]["unpackRun"] = json!(1);
            }
            ops.extend(new);
            created.push("unpack");
        }
        (None, false) if has_parts && replaced => {
            // parts without a record, and content that is no archive: the parts are of earlier
            // content and wait for a clerk
            stale = true;
            let mut new = new_unpack_record(id, Some("stale"), new_hash);
            new[0]["types"][UNPACK_RECORD]["unpackRun"] = json!(1);
            ops.extend(new);
            created.push("unpack");
        }
        (Some((r, uv)), _) if replaced && (wants_unpack || has_parts) => {
            // new content: parts of the earlier one are reconciled by the next unpacking, or, when
            // the new content is no archive, wait for a clerk (`stale`)
            stale = !wants_unpack;
            let state = if stale { Some("stale") } else { waiting.then_some("waiting") };
            let mut reset = reset_unpack_values(state, new_hash);
            let run = attribute(uv, UNPACK_RECORD, "unpackRun").and_then(Value::as_i64).unwrap_or(0);
            reset.insert("unpackRun".into(), json!(run + 1));
            ops.push(json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: reset } }));
        }
        (Some((r, _)), false) if replaced => ops.push(json!({ "op": "delete", "id": r })),
        (Some((r, _)), _) if unpack_input == Some(Input::Unknown) => {
            let mut v = Map::new();
            fill(&mut v);
            ops.push(json!({ "op": "update", "id": r, "types": { UNPACK_RECORD: v } }));
        }
        _ => {}
    }
    for (r, _) in unpacks.iter().skip(1) {
        ops.push(json!({ "op": "delete", "id": r }));
    }

    if ops.is_empty() {
        return Ok(unchanged(if new_hash.is_none() {
            if is_mail(&view) { "mail" } else { "no hash" }
        } else if other_method {
            "hash of another method"
        } else {
            "in step"
        }));
    }
    host.order(&Value::Array(ops))
        .map_err(|e| with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
    let mut out = json!({ "changed": true, "replaced": replaced, "records": created });
    if !images.is_empty() {
        out["imagesDeleted"] = json!(images.len());
    }
    if images_kept > 0 {
        out["imagesKept"] = json!(images_kept);
    }
    if media_changed {
        out["mediaTypeChanged"] = json!(true);
    }
    if (replaced || stale) && has_parts {
        out["parts"] = json!(if stale { "stale" } else { "reconciledByUnpacking" });
    }
    Ok(out)
}

/// Whether a new archive waits for the archive it lies in: that one's record has no attempt yet
/// or is `partial`.
pub(crate) fn waits(host: &dyn Host, view: &Value) -> Result<bool, String> {
    let Some(container) = container_of(view) else {
        return Ok(false);
    };
    let outer = find_records(host, UNPACK_RECORD, &container)?;
    Ok(match outer.first() {
        Some((_, r)) => matches!(
            attribute(r, UNPACK_RECORD, "unpackOutcome").and_then(Value::as_str),
            None | Some("partial")
        ),
        None => false,
    })
}

fn unchanged(reason: &str) -> Value {
    json!({ "changed": false, "reason": reason })
}
