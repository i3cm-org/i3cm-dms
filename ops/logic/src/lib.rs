//! Operations and hooks of the dms module, written against a small `Host` trait so that they can be
//! tested without the kernel. The component (`dms-ops`) implements `Host` on the kernel's
//! connection.
//!
//! * `onContent` (hook after new content of a document): keeps `contentHash` in step with the
//!   content and, when the content was replaced, discards what was derived from the old one
//!   (`md`, `mdplain`, images, rendition record), so that the document is rendered again.

pub mod content;

use serde_json::{Value, json};

pub use content::on_content;

/// The module's carrier as the catalog names it (qualified with the module).
pub const CARRIER_SYSTEM: &str = "dms:system";

pub const DOCUMENT: &str = "dms:Document";
pub const RENDITION: &str = "dms:Rendition";

pub const END_IMAGES: &str = "images";

pub const TEXT_MD: &str = "dms:md";
pub const TEXT_MDPLAIN: &str = "dms:mdplain";

/// Prefix of `contentHash` for file content; other prefixes belong to other modules (mails).
pub const HASH_PREFIX: &str = "sha256:";

/// What the operations need from the kernel, acting in one identity (the caller's, or a carrier's
/// when the component hands in an impersonated handle).
pub trait Host {
    /// One object as the kernel's object view (`types`, `parts` with attributes per type,
    /// `content`, `texts`, `references`, `referencesTruncated`).
    fn get(&self, id: &str) -> Result<Value, String>;
    /// Ids at a reference end of an object, from `offset`, at most `limit`.
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String>;
    /// Apply operations in the open order; returns `{local name: id}`.
    fn order(&self, ops: &Value) -> Result<Value, String>;
}

/// A module error as the kernel expects it: JSON with `error_id`, `description`, `params`.
/// `params.hint` names the next step.
pub fn error(id: &str, description: &str, params: Value) -> String {
    json!({ "error_id": id, "description": description, "params": params }).to_string()
}

#[cfg(test)]
mod tests;
