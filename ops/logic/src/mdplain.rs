//! `mdplain` is cut from `md` by the module, with the kernel's own cut (`i3cm_text::to_mdplain`):
//! without images, image placeholders, HTML comments and raw HTML; links keep their text; control
//! characters other than newline and tab go.
//!
//! * An empty cut ends `mdplain` instead of writing an empty text (an empty text counts as present).
//! * `md` over [`MAX_MD_BYTES`] is not cut: `mdplain` is ended and the rendering record notes it in
//!   `mdNote` ([`NOTE_TOO_LARGE`]), unless the record carries another note (a renderer's), which
//!   stays. The note goes again once `md` is small enough.
//! * Nothing is written where nothing changes.
//!
//! `render` writes its record once per call: it puts the note from [`note_change`] into that one
//! update itself, and the text hook then finds nothing to change at the record.

use serde_json::{Value, json};

use crate::{RENDER_RECORD, TEXT_MD, TEXT_MDPLAIN};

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

/// The current `mdplain` of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Current<'a> {
    Absent,
    /// Present, text not known: a new cut is written.
    Present,
    Text(&'a str),
}

/// The change of `mdNote` for this `md` (`None`: `md` ended), given the current note:
/// `None` leaves it, `Some(Value::Null)` clears the too-large note, `Some(text)` sets it.
pub fn note_change(md: Option<&str>, note: Option<&str>) -> Option<Value> {
    let too_large = md.is_some_and(|m| m.len() > MAX_MD_BYTES);
    match (too_large, note) {
        (true, None) => Some(json!(NOTE_TOO_LARGE)),
        (false, Some(n)) if n == NOTE_TOO_LARGE => Some(Value::Null),
        _ => None,
    }
}

/// The operations that end the texts `md` and `mdplain` of document `id` (as `view` shows them).
/// Ending `md` runs the hook on `md` within the same order, and the hook ends `mdplain`; ending
/// it again would fail (`text.none`). So `mdplain` is ended here only when there is no `md`.
pub fn end_md_texts(id: &str, view: &Value) -> Vec<Value> {
    let text = if crate::view::has_text(view, TEXT_MD) {
        TEXT_MD
    } else if crate::view::has_text(view, TEXT_MDPLAIN) {
        TEXT_MDPLAIN
    } else {
        return vec![];
    };
    vec![json!({ "op": "text", "id": id, "textType": text, "content": null })]
}

/// The operations that bring `mdplain` of document `id` in step with its `md` (`None`: `md` was
/// ended), and the note of the rendering record `record` (if any) with it; empty when nothing
/// changes.
pub fn mdplain_ops(id: &str, md: Option<&str>, current: Current<'_>, record: Option<(&str, Option<&str>)>) -> Vec<Value> {
    let mut ops = vec![];
    match md.map(cut) {
        Some(Plain::Text(t)) => {
            if current != Current::Text(&t) {
                ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": t }));
            }
        }
        Some(Plain::Empty | Plain::TooLarge) | None => {
            if current != Current::Absent {
                ops.push(json!({ "op": "text", "id": id, "textType": TEXT_MDPLAIN, "content": null }));
            }
        }
    }
    if let Some((r, note)) = record
        && let Some(change) = note_change(md, note)
    {
        ops.push(json!({ "op": "update", "id": r, "types": { RENDER_RECORD: { "mdNote": change } } }));
    }
    ops
}
