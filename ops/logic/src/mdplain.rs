//! `mdplain` is cut from `md` by the module, with the kernel's own cut (`i3cm_text::to_mdplain`):
//! without images, image placeholders, HTML comments and raw HTML; links keep their text; control
//! characters other than newline and tab go.
//!
//! * An empty cut ends `mdplain` instead of writing an empty text (an empty text counts as present).
//! * `md` over [`MAX_MD_BYTES`] is not cut: `mdplain` is ended and the rendering record notes it in
//!   `mdNote`.

use serde_json::{Value, json};

use crate::{RENDER_RECORD, TEXT_MDPLAIN};

/// Longest `md` that is cut, in bytes (4 MiB); the cut runs within the order's time limit.
pub const MAX_MD_BYTES: usize = 4 * 1024 * 1024;

/// `mdNote` of the rendering record when `md` is too large to cut.
pub const NOTE_TOO_LARGE: &str = "mdplain omitted: md too large";

/// What the cut of one `md` gives.
#[derive(Debug, PartialEq, Eq)]
pub enum Plain {
    /// The text to store as `mdplain`.
    Text(String),
    /// Nothing is left (only images, markup, blanks): `mdplain` is ended.
    Empty,
    /// `md` is over [`MAX_MD_BYTES`]: not cut, `mdplain` is ended.
    TooLarge,
}

/// Cuts `mdplain` from `md`.
pub fn cut(md: &str) -> Plain {
    if md.len() > MAX_MD_BYTES {
        return Plain::TooLarge;
    }
    let plain = i3cm_text::to_mdplain(md);
    if plain.trim().is_empty() {
        Plain::Empty
    } else {
        Plain::Text(plain)
    }
}

/// The operations that bring `mdplain` of document `id` in step with its `md` (`None`: `md` was
/// ended): write the cut, or end `mdplain` when it is there (`has_mdplain`). When `md` is too large,
/// the rendering record `record` (if any) gets the note [`NOTE_TOO_LARGE`].
pub fn mdplain_ops(id: &str, md: Option<&str>, has_mdplain: bool, record: Option<&str>) -> Vec<Value> {
    let end = || json!({ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": null });
    let mut ops = vec![];
    match md.map(cut) {
        Some(Plain::Text(t)) => ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": t })),
        Some(Plain::TooLarge) => {
            if has_mdplain {
                ops.push(end());
            }
            if let Some(r) = record {
                ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: { "mdNote": NOTE_TOO_LARGE } } }));
            }
        }
        Some(Plain::Empty) | None => {
            if has_mdplain {
                ops.push(end());
            }
        }
    }
    ops
}
