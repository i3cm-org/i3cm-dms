//! `render {id, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?, mdplain?,
//! images?: [{ticket, mediaType, name, page?, caption?}]} -> {id, tries}`
//!
//! Stores the result of a renderer. Renderers have no write right on documents; this operation is
//! the only way to their texts. Checked before anything is written:
//!
//! * `ok` needs `md` and `mdplain`, both not empty; an empty result is reported as `empty`;
//! * `poor` may carry them (and images) too, with the same check, but only at the last stage of the
//!   document's media type: a PDF's text layer and OCR are followed by the next stage, which needs
//!   the document without `md` (`dms.poor_not_final`); without texts `poor` hands it on;
//! * any other outcome carries no texts and no images;
//! * neither text embeds a `data:` URI; image names are unique in the call, compared without regard
//!   to case;
//! * a mail, a document without content and a document with `md` are refused;
//! * the stage must be a tool family that handles the document's media type, for every outcome
//!   (`dms.stage_mismatch`): docling for PDF and the Office Open XML formats, OCR for images and
//!   PDF, convert for OpenDocument, the older Office formats and RTF, text for PDF (its text
//!   layer), plain text, HTML, CSV, Markdown and the text parts of mails; other media types are
//!   handled by none.
//!
//! Then, in the renderer's identity, the rendering record (tries counted per tool family), bound to
//! the version of the document read before (two renderers without a lock cannot both write); then,
//! as the carrier `system`, with texts: deleting the images the document still has, the new images
//! (created in the document's first room, the kernel lists them in all its rooms; content from the
//! renderer's pickup tickets; linked to the document, which needs the right to write the document
//! that renderers do not have), and `md` and `mdplain`. The images of a document belong to its
//! `md`: they are replaced with it (here) and deleted with new content (`onContent`). The
//! renderer's lock on the document belongs to the order and covers all of it; a failing step
//! cancels the whole call. The former image parameter `upload` is refused (`dms.bad_params`).

use serde_json::{Map, Value, json};

use crate::view::{all_ends, attribute, has_text, has_type, is_mail, media_type, rooms_of};
use crate::{
    END_IMAGES, Host, IMAGE, LINK_IMAGE, RENDITION, TEXT_MD, TEXT_MDPLAIN, bad_param, error, media_type_param, opt_str, opt_text, required,
    ticket,
};

const STAGES: [&str; 4] = ["docling", "ocr", "convert", "text"];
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
    let stage = required(params, "stage", "give the tool family: docling, ocr, convert or text")?;
    if !STAGES.contains(&stage) {
        return Err(bad_param("stage", "unknown tool family", "use docling, ocr, convert or text"));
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
    let mdplain = opt_text(params, "mdplain")?;
    let tool_version = opt_str(params, "toolVersion")?;
    let note = opt_str(params, "note")?;
    let images = images(params)?;

    // `ok` always stores its texts; `poor` may, at the last stage of the document's media type
    let carries = md.is_some() || mdplain.is_some() || !images.is_empty();
    let stores = outcome == "ok" || (outcome == "poor" && carries);
    if stores {
        if md.is_none_or(|t| t.trim().is_empty()) || mdplain.is_none_or(|t| t.trim().is_empty()) {
            return Err(error(
                "dms.render_ok_without_texts",
                &format!("the outcome {outcome} with texts needs md and mdplain"),
                json!({ "outcome": outcome, "hint": "send both texts, or report an empty result as empty" }),
            ));
        }
    } else if carries {
        return Err(error(
            "dms.render_payload_without_ok",
            "only the outcomes ok and poor carry texts and images",
            json!({ "outcome": outcome, "hint": "send texts and images only with ok, or with poor at the last stage" }),
        ));
    }
    if md.is_some_and(has_data_uri) || mdplain.is_some_and(has_data_uri) {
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

    // the caller must be able to read the document; the state is read as the carrier, which also
    // sees the rendering record
    caller.get(id)?;
    let view = system.get(id)?;
    if is_mail(&view) {
        return Err(error(
            "dms.render_mail",
            "mails are not rendered",
            json!({ "id": id, "hint": "the mail module writes the Markdown of a mail when importing it" }),
        ));
    }
    if !view.get("content").is_some_and(Value::is_object) {
        return Err(error(
            "dms.no_content",
            "the document has no content to render",
            json!({ "id": id, "hint": "render documents with content only" }),
        ));
    }
    let media = media_type(&view);
    if !handles(stage, media) {
        return Err(error(
            "dms.stage_mismatch",
            "the tool family does not handle the document's media type",
            json!({ "id": id, "stage": stage, "mediaType": media, "hint": "report with the tool family that handles the media type; the work lists name it" }),
        ));
    }
    if has_text(&view, TEXT_MD) {
        return Err(error(
            "dms.md_present",
            "the document has md already",
            json!({ "id": id, "hint": "to render it again, end md and mdplain and remove its rendering record (dms:Rendition), or give it new content" }),
        ));
    }
    if outcome == "poor" && stores && !is_last_stage(media, stage) {
        return Err(error(
            "dms.poor_not_final",
            "a poor result keeps its texts only at the last stage",
            json!({ "id": id, "stage": stage, "hint": "report poor without texts and images; the next stage takes the document" }),
        ));
    }
    // images of an earlier md: replaced by those of the new one
    let stale = if stores { all_ends(system, id, &view, END_IMAGES)? } else { vec![] };
    if stale.len() > MAX_IMAGES {
        return Err(error(
            "dms.too_many_images",
            "the document has too many images of an earlier md to replace in one call",
            json!({ "id": id, "count": stale.len(), "hint": "delete the document's images first (dms:clerk), then render again" }),
        ));
    }
    // parts follow their whole: created in its first room, the kernel lists them in all of them
    let room = rooms_of(&view).into_iter().next().ok_or_else(|| {
        error(
            "dms.order_result",
            "the kernel reported no room for the document",
            json!({ "id": id }),
        )
    })?;

    // the record in the renderer's identity
    let attached = has_type(&view, RENDITION);
    let tries = match attribute(&view, RENDITION, "mdStage").and_then(Value::as_str) {
        Some(s) if attached && s == stage => attribute(&view, RENDITION, "mdTries").and_then(Value::as_i64).unwrap_or(0) + 1,
        _ => 1,
    };
    let mut values = Map::new();
    values.insert("mdStage".into(), json!(stage));
    values.insert("mdOutcome".into(), json!(outcome));
    values.insert("mdTries".into(), json!(tries));
    values.insert("mdTriedAt".into(), json!(now));
    values.insert("mdTool".into(), json!(tool));
    // optional values of an earlier attempt do not survive the new one
    values.insert("mdToolVersion".into(), tool_version.map_or(Value::Null, |v| json!(v)));
    values.insert("mdNote".into(), note.map_or(Value::Null, |v| json!(v)));
    for (a, v) in figures {
        values.insert(a.into(), v.map_or(Value::Null, |n| json!(n)));
    }
    let ops = vec![if attached {
        json!({ "op": "update", "id": id, "types": { RENDITION: values } })
    } else {
        values.retain(|_, v| !v.is_null());
        json!({ "op": "attach", "id": id, "type": RENDITION, "values": values })
    }];
    let order = match view.get("_version").filter(|v| !v.is_null()) {
        Some(v) => json!({ "ops": ops, "expectVersions": { id: v } }),
        None => Value::Array(ops),
    };
    caller.order(&order)?;

    // as the carrier: the images of the earlier md, the new images, then the texts
    let mut ops: Vec<Value> = stale.iter().map(|i| json!({ "op": "delete", "id": i })).collect();
    for (i, img) in images.iter().enumerate() {
        let r = format!("img{i}");
        let mut attrs = Map::new();
        attrs.insert("name".into(), json!(img.name));
        if let Some(p) = img.page {
            attrs.insert("page".into(), json!(p));
        }
        if let Some(c) = img.caption {
            attrs.insert("caption".into(), json!(c));
        }
        ops.push(json!({ "op": "create", "ref": r, "room": room, "types": { IMAGE: attrs } }));
        ops.push(json!({ "op": "content", "id": r, "mediaType": img.media_type, "filename": img.name, "ticket": img.ticket }));
        ops.push(json!({ "op": "link", "reference": LINK_IMAGE, "from": r, "to": id }));
    }
    if let (Some(md), Some(mdplain)) = (md, mdplain) {
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MD, "content": md }));
        ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": mdplain }));
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(json!({ "id": id, "tries": tries }))
}

/// The media types each tool family handles, as in the named filters of `module.ts`.
pub const FAMILIES: [(&str, &[&str]); 4] = [
    ("docling", &[PDF, DOCX, PPTX, XLSX]),
    (
        "ocr",
        &["image/tiff", "image/jpeg", "image/png", "image/webp", "image/bmp", "image/gif", PDF],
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
/// its text layer (`text`) and OCR are followed by the next stage when judged poor (see the named
/// filters in `module.ts`).
pub fn is_last_stage(media_type: Option<&str>, stage: &str) -> bool {
    let pdf = media_type.is_some_and(|m| m.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case(PDF));
    !(pdf && (stage == "text" || stage == "ocr"))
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
