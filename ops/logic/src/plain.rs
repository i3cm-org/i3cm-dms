//! `setMdplain {id, mdplain} -> {id}`
//!
//! Stores `mdplain` (the searched text: `md` without images) for a document that has `md` but no
//! `mdplain`, e.g. when `md` came from a tool that does not cut it, or was written through a view.
//! The work list is the named filter `needsMdplain`.
//!
//! The caller must be able to read the document and to record renderings for it (write the
//! attached rendering record, or attach one) or to write the document itself (renderers and
//! clerks); the text is written as the carrier `system`. Refused: no `md`,
//! `mdplain` present, an empty text, a `data:` URI.

use serde_json::{Value, json};

use crate::render::has_data_uri;
use crate::view::has_text;
use crate::{DOCUMENT, Host, RENDITION, TEXT_MD, TEXT_MDPLAIN, error, opt_text, required};

pub fn set_mdplain(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the document")?;
    let mdplain = opt_text(params, "mdplain")?.filter(|t| !t.trim().is_empty()).ok_or_else(|| {
        error(
            "dms.bad_params",
            "mdplain is missing or empty",
            json!({ "param": "mdplain", "hint": "send md without images as mdplain" }),
        )
    })?;
    if has_data_uri(mdplain) {
        return Err(error(
            "dms.md_inline_image",
            "the text embeds an image as a data: URI",
            json!({ "hint": "mdplain is md without images; leave images out" }),
        ));
    }

    caller.get(id)?;
    if !may_store(caller, id)? {
        return Err(error(
            "rights.denied",
            "storing mdplain needs the right to record renderings or to write the document",
            json!({ "id": id, "hint": "use an account with the profile dms:renderer or dms:clerk" }),
        ));
    }
    let view = system.get(id)?;
    if !has_text(&view, TEXT_MD) {
        return Err(error(
            "dms.no_md",
            "the document has no md to cut mdplain from",
            json!({ "id": id, "hint": "render the document first (dms:render with outcome ok)" }),
        ));
    }
    if has_text(&view, TEXT_MDPLAIN) {
        return Err(error(
            "dms.mdplain_present",
            "the document has mdplain already",
            json!({ "id": id, "hint": "nothing to do; mdplain is renewed with new content" }),
        ));
    }
    system.order(&json!([{ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": mdplain }]))?;
    Ok(json!({ "id": id }))
}

/// Renderers and clerks: write on the attached rendering record, or the right to attach one (as for
/// locking by a renderer's filter), or write on the document.
fn may_store(caller: &dyn Host, id: &str) -> Result<bool, String> {
    if caller.may(id, &format!("write@{RENDITION}"))? || caller.may(id, &format!("write@{DOCUMENT}"))? {
        return Ok(true);
    }
    // `create@…` asks whether the type could be attached here; a kernel that does not know the form
    // refuses it, which counts as no
    match caller.may(id, &format!("create@{RENDITION}")) {
        Ok(v) => Ok(v),
        Err(e) if e.contains("module.bad_art") => Ok(false),
        Err(e) => Err(e),
    }
}
