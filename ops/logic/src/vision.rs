//! The job contract of the drones for the work list `needsVision`: a vision model describes what
//! the pages of a PDF or an image show, as the text `vision`.
//!
//! * `visionJob {id} -> {worker: "vision", task: {mediaType}, inputs: [{name: "content", object,
//!   sha256}]}`: the input of the job, the same for the same job;
//! * `storeVision {id, status: "done", texts: {vision}, metrics?: {pages?, chars?}, toolVersion?}
//!   -> {id, tries}`: the result;
//! * `failVision {id, status: "failed" | "retry", errorId, description, hint?} -> {id, tries,
//!   outcome}`: a fault of the job; `retry` keeps the document in the work list up to the third
//!   job, `failed` gives it up.
//!
//! All three refuse a document that is not one for the work list (`dms.not_for_vision`) and a
//! closed job (`dms.vision_present`, `dms.vision_failed`, both 409: the drone takes a 409 of the
//! fault operation as "reported already"). The record `dms:VisionAttempt` is written in the
//! caller's identity, bound to the version of the document read before, so that the drone's lock
//! covers it; the text is written as the carrier `system`, in the same call.

use serde_json::{Map, Value, json};

use crate::render::has_data_uri;
use crate::view::{attribute, has_text, has_type, is_mail, media_type};
use crate::{Host, TEXT_MD, TEXT_VISION, VISION, bad_param, error, opt_str, opt_text, required};

/// Media types the work list holds (as stored, without parameters).
pub const VISION_MEDIA_TYPES: [&str; 4] = ["application/pdf", "image/png", "image/jpeg", "image/tiff"];
/// The worker the drone runs for these jobs.
pub const VISION_WORKER: &str = "vision";
/// At the third job reported as `retry`, the document is given up.
pub const MAX_VISION_TRIES: i64 = 3;

pub fn vision_job(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the document")?;
    let view = open_job(caller, system, id)?;
    let mut input = json!({ "name": "content", "object": id });
    if let Some(sha) = view
        .get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        input["sha256"] = json!(sha);
    }
    Ok(json!({
        "worker": VISION_WORKER,
        "task": { "mediaType": media_type(&view).map(crate::normalize_media_type) },
        "inputs": [input],
    }))
}

pub fn store_vision(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the document")?;
    let status = required(params, "status", "report the result with status done")?;
    if status != "done" {
        return Err(bad_param(
            "status",
            "storeVision takes the status done",
            "report faults with failVision",
        ));
    }
    let texts = params
        .get("texts")
        .and_then(Value::as_object)
        .ok_or_else(|| bad_param("texts", "texts is missing", "give {\"vision\": \"…\"}"))?;
    if let Some(other) = texts.keys().find(|k| *k != "vision") {
        return Err(error(
            "dms.bad_params",
            "storeVision stores only the text vision",
            json!({ "param": "texts", "text": other, "hint": "send only {\"vision\": \"…\"}" }),
        ));
    }
    let vision = opt_text(&params["texts"], "vision")?
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| {
            bad_param(
                "texts.vision",
                "the text vision is missing or empty",
                "report an empty result with failVision",
            )
        })?;
    if has_data_uri(vision) {
        return Err(error(
            "dms.md_inline_image",
            "the text vision embeds an image as a data: URI",
            json!({ "hint": "describe the pages in words; leave images out" }),
        ));
    }
    let (pages, chars) = metrics(params)?;
    let tool_version = opt_str(params, "toolVersion")?;

    let view = open_job(caller, system, id)?;
    let tries = tries(&view) + 1;
    let mut values = Map::new();
    values.insert("visionOutcome".into(), json!("done"));
    values.insert("visionTries".into(), json!(tries));
    values.insert("visionTriedAt".into(), json!(now));
    values.insert("visionToolVersion".into(), opt(tool_version));
    values.insert("visionPages".into(), pages.map_or(Value::Null, |n| json!(n)));
    values.insert("visionChars".into(), chars.map_or(Value::Null, |n| json!(n)));
    values.insert("visionErrorId".into(), Value::Null);
    values.insert("visionNote".into(), Value::Null);
    caller.order(&record(id, &view, values))?;
    system.order(&json!([{ "op": "text", "id": id, "textType": TEXT_VISION, "content": vision }]))?;
    Ok(json!({ "id": id, "tries": tries }))
}

pub fn fail_vision(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the document")?;
    let status = required(params, "status", "give the status failed or retry")?;
    if status != "failed" && status != "retry" {
        return Err(bad_param(
            "status",
            "failVision takes the status failed or retry",
            "report a result with storeVision",
        ));
    }
    let error_id = required(params, "errorId", "give the error id of the fault")?;
    let description = required(params, "description", "describe the fault")?;
    let hint = opt_str(params, "hint")?;

    let view = open_job(caller, system, id)?;
    let tries = tries(&view) + 1;
    let outcome = if status == "failed" || tries >= MAX_VISION_TRIES {
        "failed"
    } else {
        "retry"
    };
    let note = match hint {
        Some(h) => format!("{description} (hint: {h})"),
        None => description.to_string(),
    };
    let mut values = Map::new();
    values.insert("visionOutcome".into(), json!(outcome));
    values.insert("visionTries".into(), json!(tries));
    values.insert("visionTriedAt".into(), json!(now));
    values.insert("visionErrorId".into(), json!(error_id));
    values.insert("visionNote".into(), json!(note));
    caller.order(&record(id, &view, values))?;
    Ok(json!({ "id": id, "tries": tries, "outcome": outcome }))
}

/// The document of an open job, read as the carrier after the caller showed it can read it.
fn open_job(caller: &dyn Host, system: &dyn Host, id: &str) -> Result<Value, String> {
    caller.get(id)?;
    let view = system.get(id)?;
    let fits = !is_mail(&view)
        && view.get("content").is_some_and(Value::is_object)
        && media_type(&view).is_some_and(|m| VISION_MEDIA_TYPES.contains(&crate::normalize_media_type(m).as_str()))
        && has_text(&view, TEXT_MD);
    if !fits {
        return Err(error(
            "dms.not_for_vision",
            "the document is not one for the vision model",
            json!({ "id": id, "hint": "describe PDFs and images (PNG, JPEG, TIFF) that have md; take them from the filter needsVision" }),
        ));
    }
    if has_text(&view, TEXT_VISION) {
        return Err(error(
            "dms.vision_present",
            "the document has vision already",
            json!({ "id": id, "hint": "nothing to do; to describe it again, end vision and remove its record (dms:VisionAttempt)" }),
        ));
    }
    if attached(&view) && attribute(&view, VISION, "visionOutcome").and_then(Value::as_str) == Some("failed") {
        return Err(error(
            "dms.vision_failed",
            "the vision model gave up on the document",
            json!({ "id": id, "hint": "nothing to do; to try again, remove its record (dms:VisionAttempt)" }),
        ));
    }
    Ok(view)
}

fn attached(view: &Value) -> bool {
    has_type(view, VISION)
}

/// Jobs reported so far for the document.
fn tries(view: &Value) -> i64 {
    if !attached(view) {
        return 0;
    }
    attribute(view, VISION, "visionTries").and_then(Value::as_i64).unwrap_or(0)
}

/// The order that writes the record, bound to the version read.
fn record(id: &str, view: &Value, mut values: Map<String, Value>) -> Value {
    let op = if attached(view) {
        json!({ "op": "update", "id": id, "types": { VISION: values } })
    } else {
        values.retain(|_, v| !v.is_null());
        json!({ "op": "attach", "id": id, "type": VISION, "values": values })
    };
    match view.get("_version").filter(|v| !v.is_null()) {
        Some(v) => json!({ "ops": [op], "expectVersions": { id: v } }),
        None => json!([op]),
    }
}

fn opt(v: Option<&str>) -> Value {
    v.map_or(Value::Null, |s| json!(s))
}

/// `pages` and `chars` from `metrics`, if given; other figures are the drone's own and ignored.
fn metrics(params: &Value) -> Result<(Option<i64>, Option<i64>), String> {
    let Some(m) = params.get("metrics").filter(|v| !v.is_null()) else {
        return Ok((None, None));
    };
    if !m.is_object() {
        return Err(bad_param("metrics", "expected an object", "give {\"pages\": 2} or leave it out"));
    }
    let count = |name: &str| match m.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().filter(|n| *n >= 0).map(Some).ok_or_else(|| {
            bad_param(
                &format!("metrics.{name}"),
                "expected a whole number of at least 0",
                "leave it out if unknown",
            )
        }),
    };
    Ok((count("pages")?, count("chars")?))
}
