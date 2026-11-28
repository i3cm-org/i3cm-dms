//! Operations and hooks of the dms module, written against a small `Host` trait so that they can be
//! tested without the kernel. The component (`dms-ops`) implements `Host` on the kernel's
//! connection and hands in one host per identity: the caller, and the module's carriers `system`
//! and `rooms`.
//!
//! * `import` stores a file as a document, in a scan source or a room, with its duplicate key;
//!   a file already imported from the same source is refused.
//! * `render` stores the result of a renderer: the rendering record, images and, when the
//!   rendering succeeded, `md` and `mdplain`.
//! * `createScanSource` creates a scan source with its own room and its readers.
//! * `onContent` (hook after new content of a document): keeps `contentHash` in step with the
//!   content and, when the content was replaced, discards what was derived from the old one
//!   (`md`, `mdplain`, images, rendition record), so that the document is rendered again.

pub mod content;
pub mod import;
pub mod render;
pub mod source;
pub mod time;
pub mod view;

use serde_json::{Value, json};

pub use content::on_content;
pub use import::import;
pub use render::render;
pub use source::create_scan_source;

/// The module's carriers as the catalog names them (qualified with the module).
pub const CARRIER_SYSTEM: &str = "dms:system";
pub const CARRIER_ROOMS: &str = "dms:rooms";

pub const DOCUMENT: &str = "dms:Document";
pub const RENDITION: &str = "dms:Rendition";
pub const IMAGE: &str = "dms:Image";
pub const SCAN_SOURCE: &str = "dms:ScanSource";
pub const ROOM: &str = "base:Room";

pub const LINK_CONCERNS: &str = "dms:Document.concerns";
pub const LINK_SOURCE: &str = "dms:Document.source";
pub const LINK_DUPLICATE: &str = "dms:Document.duplicateOf";
pub const LINK_IMAGE: &str = "dms:Image.document";
pub const LINK_SOURCE_ROOM: &str = "dms:ScanSource.room";
pub const LINK_READERS: &str = "dms:ScanSource.readers";
pub const LINK_PARENT: &str = "base:Room.parent";

pub const END_IMAGES: &str = "images";
pub const END_SOURCE: &str = "source";
pub const END_DUPLICATE: &str = "duplicateOf";
pub const END_ROOM: &str = "room";

pub const TEXT_MD: &str = "dms:md";
pub const TEXT_MDPLAIN: &str = "dms:mdplain";

/// Prefix of `contentHash` for file content; other prefixes belong to other modules (mails).
pub const HASH_PREFIX: &str = "sha256:";

/// Media type of mails; their content is the original message and its `md` comes from `mail`.
pub const MAIL_MEDIA_TYPE: &str = "message/rfc822";

/// What the operations need from the kernel, acting in one identity (the caller's, or a carrier's
/// when the component hands in an impersonated handle).
pub trait Host {
    /// One object as the kernel's object view (`room`, `types`, `parts` with attributes per type,
    /// `content`, `texts`, `references`, `referencesTruncated`). An error if it cannot be read.
    fn get(&self, id: &str) -> Result<Value, String>;
    /// Ids at a reference end of an object, from `offset`, at most `limit`.
    fn ends(&self, _id: &str, _end: &str, _offset: u32, _limit: u32) -> Result<Value, String> {
        Ok(json!([]))
    }
    /// Objects of a type; `filter` as in the kernel's `query`.
    fn query(&self, _type_: &str, _filter: &Value) -> Result<Value, String> {
        Ok(json!({ "items": [], "next": null }))
    }
    /// Apply operations in the open order; returns `{local name: id}`.
    fn order(&self, ops: &Value) -> Result<Value, String>;
}

/// A module error as the kernel expects it: JSON with `error_id`, `description`, `params`.
/// `params.hint` names the next step.
pub fn error(id: &str, description: &str, params: Value) -> String {
    json!({ "error_id": id, "description": description, "params": params }).to_string()
}

/// A parameter error naming the parameter and the next step.
pub(crate) fn bad_param(param: &str, description: &str, hint: &str) -> String {
    error("dms.bad_params", description, json!({ "param": param, "hint": hint }))
}

/// A non-empty, trimmed string parameter.
pub(crate) fn str_param<'a>(params: &'a Value, name: &str) -> Option<&'a str> {
    params.get(name).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn required<'a>(params: &'a Value, name: &str, hint: &str) -> Result<&'a str, String> {
    str_param(params, name).ok_or_else(|| bad_param(name, "a required parameter is missing", hint))
}

/// The id the kernel reported for a local name of an order.
pub(crate) fn created(result: &Value, local: &str) -> Result<String, String> {
    result.get(local).and_then(Value::as_str).map(String::from).ok_or_else(|| {
        error(
            "dms.order_result",
            "the kernel did not report a created object",
            json!({ "ref": local }),
        )
    })
}

#[cfg(test)]
mod tests;
