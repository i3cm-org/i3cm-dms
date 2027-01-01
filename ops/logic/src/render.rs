//! `render {id, contentHash, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?,
//! images?: [{ticket, mediaType, name, page?, caption?}]} -> {id, tries, imagesKept?, referenced?}`
//!
//! Stores the result of a renderer. `id` is the document; its rendering record
//! (`dms:RenderRecord`, found by `documentId`) is the renderer's work item and lock. Renderers
//! have no write right on documents; this operation is the only way to their texts. Checked before
//! anything is written:
//!
//! * `contentHash` (`sha256:<hex>` of the content the renderer worked on) is required; other
//!   content of the document refuses the call (`dms.content_changed`); a record on earlier content
//!   (stale: new content arrived, see [`catch_up_values`](crate::records::catch_up_values)) is read
//!   as reset, and the first write catches it up;
//! * `ok` needs `md`, not empty; an empty result is reported as `empty`; `mdplain` is cut by the
//!   module and refused as a parameter (`dms.bad_params`);
//! * `poor` may carry `md` (and images) too: at the last stage of the document's media type it is
//!   the document's text, at a PDF's text layer a provisional text that docling replaces later;
//!   without texts `poor` hands a PDF's text layer on to docling;
//! * any other outcome carries no texts and no images;
//! * `md` embeds no `data:` URI; image names are unique in the call, compared without regard to
//!   case;
//! * the caller reads the document, may write its record and has `derive` on the document;
//! * a document without a record (no tool family handles its media type) is refused
//!   (`dms.not_renderable`); a document that is gone, or that has `md` while its record said
//!   otherwise, is answered with success and `done` after the record is corrected
//!   ([`records`](crate::records)); `md` present at a record in step is `dms.md_present`,
//!   except for docling after an earlier stage (below);
//! * the stage must be a tool family that handles the document's media type, for every outcome
//!   (`dms.stage_mismatch`). A stale record of a document with the mark `contentPending`, taken
//!   by the mark while the media type changed, is caught up instead, as the carrier, and the call
//!   is answered with success and `done: "content_changed"`, nothing of it stored; the former
//!   family `ocr` is refused (`dms.bad_stage`): docling renders
//!   every PDF and image and does its own OCR. Records of that family stay readable; a clerk's
//!   `retry` resets them, and the document runs through docling.
//!
//! Then the first write of the order: one update of the record in the renderer's identity, with
//! the attempt (tries counted per tool family), `hasMd` as it will be and the copies corrected,
//! bound to the record's version read at the start (`version.changed` if someone wrote it since).
//! After that, as the carrier `system`, with texts: deleting the images the document still has,
//! the new images (created in the document's first room that is not protected, the kernel lists them in all its rooms;
//! linked to the document, which renderers may not write), and `md`; the text hook cuts `mdplain`
//! from it. A frozen image of the earlier `md` is kept, not deleted, and counted in `imagesKept`.
//! An image of the earlier `md` that a live reference points at (a task that concerns it) stays as
//! well, named in `referenced` ([`crate::blocked`]); the others go. Since 0.7.0-alpha.21 an image
//! of the earlier `md` that carries an open task ([`crate::task::open_task`]) stays as well and is
//! named in `referenced` too: the renderer cannot close the task, and a refusal would only count
//! as a failed try.
//! More than 500 images of an earlier `md` to delete (frozen ones not counted) are refused
//! (`dms.too_many_images`, no try counted); the module creates at most 500 per call, so only
//! images from elsewhere reach that limit, and a clerk clears them with `retry`.
//!
//! **Frozen document.** It gets `md` (a derived text) and its images in the loose form
//! ([`loose`](crate::loose)): each image an object of its own with `of` and `looseOf`, created in
//! the document's first room and placed in all its other rooms; the image links of `md` are
//! rewritten to `loose-images/<name>/<name>` ([`relink_images`]). The loose images of an earlier
//! `md` are replaced (a frozen one is kept and counted in `imagesKept`); the images the document
//! had as parts when it froze stay. A call that stores `md` empties `imagesPending`, the mark of
//! records from before the loose form; a call that stores none leaves it.
//! A document whose content was removed since its record was made answers `done: "no_content"`
//! and loses its record.
//! The former image parameter `upload` is refused (`dms.bad_params`).
//!
//! **docling after an earlier stage.** A call of the family docling at a document with `md` is
//! taken exactly when [`docling_after`](crate::docling::docling_after) offers its record (a PDF
//! whose `md` came from its text layer, a PDF or an image whose `md` came from OCR of an earlier
//! version, or a record of the backlog); else it is
//! `dms.md_present`, also when another renderer was faster. Its tries are counted in
//! `doclingTries`, its outcome in `doclingOutcome`. `ok` replaces `md` (and so `mdplain`) and the
//! images as a new rendering does and sets `mdStage = docling`, `mdOutcome = ok`; any other outcome
//! leaves `md`, `mdStage` and `mdOutcome` as they are, carries no texts and no images
//! (`dms.render_payload_without_ok`, also for `poor`) and writes only `doclingOutcome`,
//! `doclingTries` and `doclingNote`, which keeps tool and note of the try (`<tool> <toolVersion>:
//! <note>`) and which `ok` empties. The answer's `tries` is then `doclingTries`.
//!
//! **`poor` without `md` at the last stage** of the media type (docling of a PDF or an image, the
//! only family of other types) is booked as `empty`, with `poor without md` in `mdNote`: no list
//! takes the record, it stays closed as it did with `poor`. At a PDF's text layer `poor` without
//! texts hands the document on to docling, and in docling after an earlier stage it stays `poor`.

use serde_json::{Map, Value, json};

use crate::loose::{LOOSE_OF, check_binding, image_form, is_loose_of, place_in_rest, relink_images};
use crate::mdplain::{MAX_MD_BYTES, NOTE_TOO_LARGE};
use crate::records::{DONE_NO_CONTENT, Start, done, start_render_on};
use crate::view::{all_ends, is_frozen, is_mail, media_type, rooms_of};
use crate::{
    END_IMAGES, END_LOOSE_IMAGES, Host, IMAGE, TEXT_MD, bad_param, error, media_type_param, opt_str, opt_text, required, ticket, with_hint,
};

const STAGES: [&str; 3] = ["docling", "convert", "text"];
/// The former tool family OCR: refused as a stage, still read in records.
const STAGE_OCR: &str = "ocr";
const OUTCOMES: [&str; 5] = ["ok", "poor", "empty", "skipped", "failed"];
/// At most this many images per call.
pub const MAX_IMAGES: usize = 500;
/// Longest image name in bytes (file systems allow 255).
const MAX_NAME_BYTES: usize = 200;

struct NewImage<'a> {
    ticket: &'a str,
    media_type: String,
    name: &'a str,
    page: Option<i64>,
    caption: Option<&'a str>,
}

pub fn render(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the document")?;
    if params.get("mdplain").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "mdplain",
            "mdplain is cut by the module",
            "send md only; the module cuts mdplain from it",
        ));
    }
    let content_hash = required(
        params,
        "contentHash",
        "give the hash of the content you rendered as sha256:<hex> (content.sha256 of the document)",
    )?;
    let stage = required(params, "stage", "give the tool family: docling, convert or text")?;
    if stage == STAGE_OCR {
        return Err(error(
            "dms.bad_stage",
            "the tool family ocr is no longer taken",
            json!({ "stage": stage, "hint": "docling renders every PDF and image and does its own OCR: take documents from needsMdDocling or needsMdDoclingAfter and report with stage docling" }),
        ));
    }
    if !STAGES.contains(&stage) {
        return Err(bad_param("stage", "unknown tool family", "use docling, convert or text"));
    }
    let outcome = required(params, "outcome", "give the outcome: ok, poor, empty, skipped or failed")?;
    if !OUTCOMES.contains(&outcome) {
        return Err(bad_param("outcome", "unknown outcome", "use ok, poor, empty, skipped or failed"));
    }
    let tool = required(params, "tool", "give the name of the tool")?;
    let figures = [("pages", "mdPages"), ("chars", "mdChars"), ("tables", "mdTables")]
        .into_iter()
        .map(|(p, a)| count(params, p).map(|v| (a, v)))
        .collect::<Result<Vec<_>, _>>()?;
    let md = opt_text(params, "md")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let note = opt_str(params, "note")?;
    let images = images(params)?;

    // `ok` always stores its text; `poor` may: as the document's text at the last stage, as a
    // provisional text at a PDF's text layer
    let carries = md.is_some() || !images.is_empty();
    let stores = outcome == "ok" || (outcome == "poor" && carries);
    if stores {
        if md.is_none_or(|t| t.trim().is_empty()) {
            return Err(error(
                "dms.render_ok_without_texts",
                &format!("the outcome {outcome} with texts needs md"),
                json!({ "outcome": outcome, "hint": "send md, or report an empty result as empty" }),
            ));
        }
    } else if carries {
        return Err(error(
            "dms.render_payload_without_ok",
            "only the outcomes ok and poor carry texts and images",
            json!({ "outcome": outcome, "hint": "send md and images only with ok or poor" }),
        ));
    }
    if md.is_some_and(has_data_uri) {
        return Err(error(
            "dms.md_inline_image",
            "the Markdown embeds an image as a data: URI",
            json!({ "hint": "send images in images and link them as images/<name>/<name>" }),
        ));
    }
    for (i, img) in images.iter().enumerate() {
        if images[..i].iter().any(|o| same_name(o.name, img.name)) {
            return Err(error(
                "dms.image_name_taken",
                "two images have the same name",
                json!({ "name": img.name, "hint": "give every image of the call its own name" }),
            ));
        }
    }

    // the record: read as the carrier, the caller guarded, a settled matter healed
    let state = match start_render_on(caller, system, id, stage == "docling", content_hash)? {
        Start::Answer(a) => return Ok(a),
        Start::Proceed(state) => state,
    };
    // docling after an earlier stage: the document keeps its md unless docling succeeds
    let after = state.has_md();
    if after && carries && outcome != "ok" {
        return Err(error(
            "dms.render_payload_without_ok",
            "after an earlier stage, only the outcome ok carries texts and images",
            json!({ "id": id, "outcome": outcome, "hint": "report the outcome without texts and images; the md of the earlier stage stays" }),
        ));
    }
    let view = state.document.as_ref().expect("a document that is not gone");
    if is_mail(view) {
        return Err(error(
            "dms.render_mail",
            "mails are not rendered",
            json!({ "id": id, "hint": "the mail module writes the Markdown of a mail when importing it" }),
        ));
    }
    // content removed since the record was made: nothing to render; the record goes, so that the
    // document leaves the work list instead of coming back without a try counted
    if !view.get("content").is_some_and(Value::is_object) {
        // a second record was deleted on the way (`Start::Proceed`); the one kept goes now
        let ops: Vec<Value> = state.record().iter().flat_map(|(r, rv)| crate::task::delete_ops(r, rv)).collect();
        // a record a live reference points at stays, named in `referenced`
        let (ops, referenced) = crate::blocked::guard(system, ops)?;
        if !ops.is_empty() {
            system
                .order(&Value::Array(ops))
                .map_err(|e| with_hint(e, "lock.held", crate::gone::HINT_LOCKED))?;
        }
        let mut out = done(id, DONE_NO_CONTENT);
        referenced.answer(&mut out, crate::blocked::Reader::Caller(caller));
        return Ok(out);
    }
    let media = media_type(view);
    if !handles(stage, media) {
        // taken by the mark of new content of another media type: the record catches up, and the
        // drone drops the work
        if let Some(a) = state.catch_up_instead(caller, system)? {
            return Ok(a);
        }
        return Err(error(
            "dms.stage_mismatch",
            "the tool family does not handle the document's media type",
            json!({ "id": id, "stage": stage, "mediaType": media, "hint": "report with the tool family that handles the media type; the work lists name it" }),
        ));
    }
    let frozen = is_frozen(view);
    let form = image_form(frozen);
    // images of an earlier md: replaced by those of the new one; at a frozen document only its
    // loose images (the parts it had when it froze are frozen with it)
    let stale = if stores {
        all_ends(system, id, view, if form.loose { END_LOOSE_IMAGES } else { END_IMAGES })?
    } else {
        vec![]
    };
    // a frozen image of an earlier md is kept (it cannot be deleted) and counted, as in `retry`
    let mut kept = 0;
    let mut deletable = Vec::with_capacity(stale.len());
    // an image with an open task stays, named with the referenced ones (since 0.7.0-alpha.21)
    let mut open = vec![];
    let me = if form.loose { system.me()? } else { String::new() };
    for image in stale {
        let iv = system.get(&image)?;
        // at the end of loose images only those of this document are replaced; anything else
        // linked there by someone else stays, however it is bound
        if form.loose && !is_loose_of(&iv, id, &me) {
            continue;
        }
        check_binding(&iv, &image)?;
        if is_frozen(&iv) {
            kept += 1;
        } else if crate::task::open_task(&iv) {
            open.push(image);
        } else {
            deletable.push((image, iv));
        }
    }
    let stale = deletable;
    // the limit counts only the images to delete; frozen ones stay and cost nothing
    if stale.len() > MAX_IMAGES {
        return Err(error(
            "dms.too_many_images",
            "the document has too many images of an earlier md to replace in one call",
            json!({ "id": id, "count": stale.len(), "hint": "a clerk starts the rendering again with dms:retry (what render), then render again" }),
        ));
    }
    // created in the whole's first room: parts are listed by the kernel in all of its rooms,
    // loose images are placed in the others by the module
    let rooms = rooms_of(view);
    if stores && !images.is_empty() && rooms.is_empty() {
        return Err(error(
            "dms.order_result",
            "the kernel reported no room for the document",
            json!({ "id": id }),
        ));
    }

    // the images are created in the first room that is not protected (a loose image needs every
    // room free), asked before anything is written
    let rooms = if stores && !images.is_empty() {
        crate::protection::creation_rooms(&[system], &rooms, form.loose)?
    } else {
        rooms
    };

    // docling after an earlier stage: its tries are counted apart from those of the earlier stage
    let docling_tries = state.attribute("doclingTries").and_then(Value::as_i64).unwrap_or(0) + 1;
    if after && outcome != "ok" {
        // md, mdStage and mdOutcome stay as the earlier stage left them; only the attempt is kept
        let mut values = Map::new();
        values.insert("doclingOutcome".into(), json!(outcome));
        values.insert("doclingTries".into(), json!(docling_tries));
        // tool and note of the try, which mdTool and mdNote (of the earlier stage) do not take
        values.insert("doclingNote".into(), json!(docling_note(tool, tool_version, note)));
        state.write_first(caller, system, values)?;
        return Ok(json!({ "id": id, "tries": docling_tries }));
    }
    // first write: the record in the renderer's identity, bound to the version read
    let tries = match state.attribute("mdStage").and_then(Value::as_str) {
        Some(s) if s == stage => state.attribute("mdTries").and_then(Value::as_i64).unwrap_or(0) + 1,
        _ => 1,
    };
    // `poor` without md at the last stage would leave the record in no list: booked as `empty`
    let poor_without_md = outcome == "poor" && !stores && !after && is_last_stage(media, stage);
    let outcome = if poor_without_md { "empty" } else { outcome };
    let mut notes: Vec<&str> = note.into_iter().collect();
    if poor_without_md {
        notes.push(NOTE_POOR_WITHOUT_MD);
    }
    if stores && md.is_some_and(|m| m.len() > MAX_MD_BYTES) {
        notes.push(NOTE_TOO_LARGE);
    }
    let mut values = Map::new();
    values.insert("mdStage".into(), json!(stage));
    values.insert("mdOutcome".into(), json!(outcome));
    values.insert("mdTries".into(), json!(tries));
    values.insert("mdTriedAt".into(), json!(now));
    values.insert("mdTool".into(), json!(tool));
    values.insert("hasMd".into(), json!(stores));
    // optional values of an earlier attempt do not survive the new one
    values.insert("mdToolVersion".into(), tool_version.map_or(Value::Null, |v| json!(v)));
    values.insert(
        "mdNote".into(),
        if notes.is_empty() { Value::Null } else { json!(notes.join("; ")) },
    );
    // a call that stores md stores its images too: the mark of records from before the loose
    // form goes; one that stores nothing leaves it as it is
    if stores {
        values.insert("imagesPending".into(), Value::Null);
    }
    for (a, v) in figures {
        values.insert(a.into(), v.map_or(Value::Null, |n| json!(n)));
    }
    if after {
        values.insert("doclingOutcome".into(), json!(outcome));
        values.insert("doclingTries".into(), json!(docling_tries));
        values.insert("doclingNote".into(), Value::Null);
    }
    state.write_first(caller, system, values)?;

    // as the carrier: the images of the earlier md, the new images, then md
    // a task part someone attached to an image is detached first, in the same order
    let mut ops: Vec<Value> = stale.iter().flat_map(|(i, iv)| crate::task::delete_ops(i, iv)).collect();
    if stores && !images.is_empty() {
        let room = &rooms[0];
        for (i, img) in images.iter().enumerate() {
            let r = format!("dms-img-{id}-{i}");
            let mut attrs = Map::new();
            attrs.insert("name".into(), json!(img.name));
            if form.loose {
                attrs.insert(LOOSE_OF.into(), json!(id));
            }
            if let Some(p) = img.page {
                attrs.insert("page".into(), json!(p));
            }
            if let Some(c) = img.caption {
                attrs.insert("caption".into(), json!(c));
            }
            ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { IMAGE: attrs } }));
            ops.push(json!({ "op": "content", "id": r, "mediaType": img.media_type, "filename": img.name, "ticket": img.ticket }));
            ops.push(json!({ "op": "link", "reference": form.link, "from": r, "to": id }));
            if form.loose {
                ops.extend(place_in_rest(&r, &rooms));
            }
        }
    }
    if let (true, Some(md)) = (stores, md) {
        let md = if form.loose {
            relink_images(md, &images.iter().map(|i| i.name).collect::<Vec<_>>())
        } else {
            md.to_string()
        };
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MD, "content": md }));
    }
    // an image of the earlier md that a live reference points at stays, named in `referenced`
    let (ops, mut referenced) = crate::blocked::guard(system, ops)?;
    referenced.extend(crate::blocked::Blocked {
        items: open,
        ..Default::default()
    });
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    let mut out = json!({ "id": id, "tries": if after { docling_tries } else { tries } });
    referenced.answer(&mut out, crate::blocked::Reader::Caller(caller));
    if kept > 0 {
        out["imagesKept"] = json!(kept);
    }
    // the task of the role responsible for the preparation, from a fresh read after the writes and
    // the hooks they ran: attached when this try gives the work up; detached when a try succeeds
    // after it was given up, unless the hook on `md` took it off already (then nothing is left)
    let task = state.sync_task(system)?;
    crate::task::answer(&mut out, task);
    Ok(out)
}

/// `mdNote` addition when `poor` without `md` at the last stage was booked as `empty`.
pub const NOTE_POOR_WITHOUT_MD: &str = "poor without md";

/// `doclingNote` of a try of docling after an earlier stage without `ok`:
/// `<tool> <toolVersion>: <note>`, without the parts not given.
pub fn docling_note(tool: &str, tool_version: Option<&str>, note: Option<&str>) -> String {
    let mut text = tool.to_string();
    if let Some(v) = tool_version {
        text.push(' ');
        text.push_str(v);
    }
    if let Some(n) = note {
        text.push_str(": ");
        text.push_str(n);
    }
    text
}

/// The media types each tool family handles, as in the named filters of `module.ts`. docling takes
/// every PDF and image: a fresh image at once, a PDF after its text layer (through the ladder when
/// the text layer left no `md`, else as docling after an earlier stage, [`docling`](crate::docling)).
pub const FAMILIES: [(&str, &[&str]); 3] = [
    (
        "docling",
        &[
            PDF,
            DOCX,
            PPTX,
            XLSX,
            "image/tiff",
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/bmp",
            "image/gif",
        ],
    ),
    (
        "convert",
        &[
            "application/vnd.oasis.opendocument.text",
            "application/vnd.oasis.opendocument.spreadsheet",
            "application/vnd.oasis.opendocument.presentation",
            "application/msword",
            "application/vnd.ms-excel",
            "application/vnd.ms-powerpoint",
            "application/rtf",
            "text/rtf",
        ],
    ),
    (
        "text",
        &[
            PDF,
            "text/plain",
            "text/html",
            "text/csv",
            "text/markdown",
            "message/delivery-status",
            "text/rfc822-headers",
            "text/calendar",
            "application/ics",
            "text/x-amp-html",
        ],
    ),
];
const PDF: &str = "application/pdf";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Whether the tool family `stage` handles a document of this media type (parameters after `;` and
/// case ignored).
pub fn handles(stage: &str, media_type: Option<&str>) -> bool {
    let Some(m) = media_type.map(|m| m.split(';').next().unwrap_or("").trim()) else {
        return false;
    };
    FAMILIES
        .iter()
        .any(|(family, types)| *family == stage && types.iter().any(|t| t.eq_ignore_ascii_case(m)))
}

/// Whether no stage follows `stage` for a document of this media type. Only a PDF climbs a ladder:
/// docling always follows its text layer (`text`), whatever the text layer's outcome; the text
/// layer's `md`, if any, is a provisional text (see the named filters in `module.ts`). For every
/// other media type, images included, the one family that handles it is the last stage.
pub fn is_last_stage(media_type: Option<&str>, stage: &str) -> bool {
    let pdf = media_type.is_some_and(|m| m.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case(PDF));
    !(pdf && stage == "text")
}

/// A non-negative whole number, if given.
fn count(params: &Value, name: &str) -> Result<Option<i64>, String> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .filter(|n| *n >= 0)
            .map(Some)
            .ok_or_else(|| bad_param(name, "expected a whole number of at least 0", "leave it out if unknown")),
    }
}

fn images(params: &Value) -> Result<Vec<NewImage<'_>>, String> {
    let Some(v) = params.get("images").filter(|v| !v.is_null()) else {
        return Ok(vec![]);
    };
    let list = v
        .as_array()
        .ok_or_else(|| bad_param("images", "expected a list of images", "give a JSON array"))?;
    if list.len() > MAX_IMAGES {
        return Err(bad_param(
            "images",
            "too many images",
            "keep the most relevant images of the document",
        ));
    }
    list.iter()
        .map(|i| {
            if !i.is_object() {
                return Err(bad_param(
                    "images",
                    "every image is an object",
                    "give {ticket, mediaType, name, page?, caption?}",
                ));
            }
            let name = required(i, "name", "give every image a file name, e.g. img-001.png")?;
            if !is_plain_name(name) {
                return Err(bad_param(
                    "images.name",
                    "an image name is a plain file name",
                    "no folders, no leading dot, no spaces at the ends, no control characters, none of / \\ ( ) [ ] < > \" ' ` * : ? | # %, at most 200 bytes, e.g. img-001.png",
                ));
            }
            Ok(NewImage {
                ticket: ticket(i, "ticket", "upload the image (POST /v1/upload-tokens, then POST to the upload url with Authorization: Upload <token>) and pass the pickup ticket it answers")?,
                media_type: media_type_param(i, "mediaType")?,
                name,
                page: count(i, "page")?,
                caption: opt_str(i, "caption")?,
            })
        })
        .collect()
}

/// Image names compare without regard to case: clients and file systems may not tell them apart.
fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

/// A file name that is safe in paths and in Markdown links: no folders, no leading dot, no control
/// characters, no characters that end a Markdown link or need escaping, at most 200 bytes.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_BYTES
        && !name.starts_with('.')
        && name.trim() == name
        && !name.chars().any(|c| c.is_control() || "/\\()[]<>\"'`*:?|#%".contains(c))
}

/// Whether the text contains a `data:` URI (RFC 2397): `data:` not inside a word, then optional
/// spaces and either `,` or `;` (no media type) or a media type `type/subtype` followed by `;` or
/// `,`.
pub fn has_data_uri(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(i) = rest.find("data:") {
        let after = &rest[i + 5..];
        let preceded = rest[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
        if preceded && is_data_body(after.trim_start()) {
            return true;
        }
        rest = after;
    }
    false
}

fn is_data_body(s: &str) -> bool {
    if s.starts_with([',', ';']) {
        return true;
    }
    let token = |c: char| c.is_ascii_alphanumeric() || "+-.!#$&^_".contains(c);
    let Some((t, rest)) = s.split_once('/') else { return false };
    if t.is_empty() || !t.chars().all(token) {
        return false;
    }
    let end = rest.find([';', ',']).unwrap_or(rest.len());
    let sub = &rest[..end];
    end < rest.len() && !sub.is_empty() && sub.chars().all(token)
}
