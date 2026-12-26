//! Hook `onCloned`: runs after the kernel created a `dms:Document` (also of a subtype) or a
//! `dms:Image`, as the module's carrier, and acts only on a clone (the kernel passes `clonedFrom`,
//! the id of the object's own source; for a part cloned along with its whole, the source part).
//! The kernel takes the content (by its hash), the values, the texts, the links the source holds
//! and the parts over, but runs no content, text or link hook for what it takes over. So a clone
//! gets here what the content hook gives a new document:
//!
//! 1. **A part is cloned with its whole only.** The kernel hangs the clone of a part at the same
//!    whole: a file of an archive cloned alone would be a second part at the same path, an image
//!    cloned alone a second image of the same name, which `md` cannot tell apart. Such a clone
//!    (its whole is the whole of its source) is refused with `dms.part_clone`, and so is the clone
//!    of a loose image (it belongs to its frozen document, which a clone does not take along). The
//!    clone of a loose part (`containerOf` and `looseOf` are not taken over) is a document of its
//!    own.
//! 2. **The archive's id at its parts.** `archiveId` repeats the id of the whole: a part cloned with
//!    its archive gets the id of the clone of the archive. A clone that lies in no archive (the
//!    clone of a loose part) loses `archiveId`, `archiveSha256` and `archivePath`.
//! 3. **Records and work** as for new content ([`crate::content::on_content_at`]): a rendering
//!    record (`hasMd` as the clone has `md`), `dms:UnpackPending` for an archive without a log of
//!    its content (a clone leaves the work type and its failure out), `dms:EInvoicePending` in a
//!    channel's room whose switch is on. The records of the source stay with the source.
//!
//! What a clone leaves out by the types' marks (`@noClone`, `@notClonable`, and the kernel's
//! default for work types) is listed in the module's developer documentation.

use serde_json::{Value, json};

use crate::content::on_content_at;
use crate::view::{attribute, has_type, listed};
use crate::{DOCUMENT, END_CONTAINER, END_CONTAINER_OF, END_DOCUMENT, Host, IMAGE, error, is_not_found};

/// Attributes that tie a document to its archive.
const ARCHIVE_ATTRIBUTES: [&str; 3] = ["archiveId", "archiveSha256", "archivePath"];

/// The hook after a create of a document or an image; nothing to do for an object that is no
/// clone. `now` (RFC 3339) is the time a log written instead of the work bears, as in the content
/// hook.
pub fn on_cloned_at(host: &dyn Host, params: &Value, now: Option<&str>) -> Result<Value, String> {
    let Some(from) = params.get("clonedFrom").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Ok(json!({ "cloned": false }));
    };
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the object",
            json!({ "hint": "called by the kernel with {\"id\": …, \"clonedFrom\": …}" }),
        )
    })?;
    let view = host.get(id)?;
    // the source is held by the kernel for the order; one the carrier cannot read is not judged
    let source = match host.get(from) {
        Ok(v) => Some(v),
        Err(e) if is_not_found(&e) => None,
        Err(e) => return Err(e),
    };
    let whole_of_source = |end: &str| source.as_ref().and_then(|s| listed(s, end).into_iter().next());

    if has_type(&view, IMAGE) {
        let whole = listed(&view, END_DOCUMENT).into_iter().next();
        if whole.is_none() || whole == whole_of_source(END_DOCUMENT) {
            return Err(part_clone("an image is cloned with its document"));
        }
        return Ok(json!({ "cloned": true }));
    }

    let container = listed(&view, END_CONTAINER).into_iter().next();
    if container.is_some() && container == whole_of_source(END_CONTAINER) {
        return Err(part_clone("a file of an archive is cloned with its archive"));
    }
    let mut out = json!({ "cloned": true });
    let mut values = serde_json::Map::new();
    match &container {
        Some(c) if attribute(&view, DOCUMENT, "archiveId").and_then(Value::as_str) != Some(c.as_str()) => {
            values.insert("archiveId".into(), json!(c));
            out["archiveId"] = json!("set");
        }
        None if listed(&view, END_CONTAINER_OF).is_empty() => {
            for a in ARCHIVE_ATTRIBUTES {
                if attribute(&view, DOCUMENT, a).is_some() {
                    values.insert(a.into(), Value::Null);
                }
            }
            if !values.is_empty() {
                out["archiveId"] = json!("cleared");
            }
        }
        _ => {}
    }
    if !values.is_empty() {
        host.order(&json!([{ "op": "update", "id": id, "types": { DOCUMENT: values } }]))?;
    }
    out["content"] = on_content_at(host, &json!({ "id": id }), now)?;
    Ok(out)
}

/// The hook without the current time, as [`crate::content::on_content`].
pub fn on_cloned(host: &dyn Host, params: &Value) -> Result<Value, String> {
    on_cloned_at(host, params, None)
}

fn part_clone(description: &str) -> String {
    error(
        "dms.part_clone",
        description,
        json!({ "hint": "clone the whole (the archive, the document of the image); a clone of a part would hang at the same whole as a second copy" }),
    )
}
