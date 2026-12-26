//! Hook `onCloned`: runs after the kernel created a `dms:Document` (also of a subtype), as the
//! module's carrier, and acts only on a clone (the kernel passes `clonedFrom`, the id of the
//! object's own source; for a part cloned along with its whole, the source part). The kernel takes
//! the content (by its hash), the values, the texts, the links the source holds and the parts over,
//! but runs no content, text or link hook for what it takes over. So a clone gets here what the
//! content hook gives a new document, in one order:
//!
//! 1. **A part is cloned with its whole only.** The kernel hangs the clone of a part at the same
//!    whole: a file of an archive cloned alone would be a second part at the same path. A part
//!    cloned with its archive hangs at the clone of the archive while its `archiveId` still names
//!    the source's archive; a part whose `container` is the archive its `archiveId` names was cloned
//!    alone and is refused with `dms.part_clone`. Only a part without `archiveId` (stored before
//!    the module kept it) needs the source read to tell. The clone of a loose part (`containerOf`
//!    and `looseOf` are not taken over) is a document of its own. Images are `@notClonable`: left
//!    out of a clone of their document, and refused by the kernel when cloned alone.
//! 2. **The archive's id at its parts.** `archiveId` repeats the id of the whole: a part cloned with
//!    its archive gets the id of the clone of the archive. A clone that lies in no archive (the
//!    clone of a loose part) loses `archiveId`, `archiveSha256` and `archivePath`.
//! 3. **Records and work** as for new content ([`crate::content::work`]), without looking for
//!    records (a clone has none): a rendering record with `hasMd = false`, and the taken-over `md`
//!    and `mdplain` ended in the same order (its images were not cloned, so a clone is rendered
//!    anew); `dms:UnpackPending` for an archive (a clone leaves the log and the work type out; the
//!    unpacker keeps the parts that came along, which belong to the current content);
//!    `dms:EInvoicePending` in a channel's room whose switch is on. Nothing is written at the
//!    source.
//!
//! What a clone leaves out by the types' marks (`@noClone`, `@notClonable`, and the kernel's
//! default for work types) is listed in the module's developer documentation.

use serde_json::{Value, json};

use crate::view::{attribute, listed};
use crate::{DOCUMENT, END_CONTAINER, END_CONTAINER_OF, Host, error, is_not_found};

/// Attributes that tie a document to its archive.
const ARCHIVE_ATTRIBUTES: [&str; 3] = ["archiveId", "archiveSha256", "archivePath"];

/// The hook after a create of a document; nothing to do for an object that is no clone. `now`
/// (RFC 3339) is the time a log written instead of the work bears, as in the content hook.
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
    let container = listed(&view, END_CONTAINER).into_iter().next();
    let archive_id = attribute(&view, DOCUMENT, "archiveId").and_then(Value::as_str);
    let mut out = json!({ "cloned": true });
    let mut values = serde_json::Map::new();
    match &container {
        Some(c) => {
            let alone = match archive_id {
                Some(a) => a == c,
                // a part without `archiveId`: its source tells; a source the carrier cannot read
                // is not judged
                None => match host.get(from) {
                    Ok(s) => listed(&s, END_CONTAINER).first() == Some(c),
                    Err(e) if is_not_found(&e) => false,
                    Err(e) => return Err(e),
                },
            };
            if alone {
                return Err(error(
                    "dms.part_clone",
                    "a file of an archive is cloned with its archive",
                    json!({ "hint": "clone the archive; a clone of a part would hang at the same archive as a second part at the same path. To copy one file, download it and import it" }),
                ));
            }
            if archive_id != Some(c.as_str()) {
                values.insert("archiveId".into(), json!(c));
                out["archiveId"] = json!("set");
            }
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
        None => {}
    }
    let first = if values.is_empty() {
        vec![]
    } else {
        vec![json!({ "op": "update", "id": id, "types": { DOCUMENT: values } })]
    };
    out["content"] = crate::content::work(host, id, &view, now, Some(first))?;
    Ok(out)
}

/// The hook without the current time, as [`crate::content::on_content`].
pub fn on_cloned(host: &dyn Host, params: &Value) -> Result<Value, String> {
    on_cloned_at(host, params, None)
}
