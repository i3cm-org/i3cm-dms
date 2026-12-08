//! docling after an earlier stage: a document whose `md` came from its text layer or from OCR gets
//! a second, better rendering by docling, which replaces `md` when it succeeds.
//!
//! One condition, three places: [`docling_after`] decides for a rendering record, and the named
//! filters `needsMdDoclingAfter` and `needsMdDoclingBacklog` of `module.ts` say the same in the
//! kernel's filter language ([`DOCLING_AFTER_WHERE`], [`DOCLING_BACKLOG_WHERE`]; a unit test
//! compares them with `module.ts` and runs a table of cases against all three).
//!
//! * Common part: the record says `hasMd = true`, its media type is a PDF or an image
//!   ([`DOCLING_AFTER_TYPES`]), and docling after has not run yet or failed fewer than three times
//!   (`doclingOutcome`, `doclingTries`).
//! * **Backlog** (`doclingBacklog = true`): records of documents that had `md` before this step,
//!   whatever their stage. The docling renderer takes them only while the current work list is
//!   empty, so that new documents always come first.
//! * **Current** (`doclingBacklog` empty): `md` from the text layer or OCR judged `ok`, and for
//!   images also OCR judged `poor` (an image keeps a poor OCR text as `md` until docling replaces
//!   it). A PDF judged `poor` or `empty` has no `md` and climbs the ladder to docling instead
//!   (`needsMdDocling`); so does an image whose OCR was `empty`.
//!
//! The module never writes `doclingBacklog = false`: a reset empties the field. A record with
//! `false` is in neither list, as in the filters.

use serde_json::Value;

/// The images the OCR family handles; docling takes them after OCR too.
pub const IMAGE_TYPES: [&str; 6] = ["image/tiff", "image/jpeg", "image/png", "image/webp", "image/bmp", "image/gif"];

/// The media types docling takes after an earlier stage: PDFs and images.
pub const DOCLING_AFTER_TYPES: [&str; 7] = [
    "application/pdf",
    "image/tiff",
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/bmp",
    "image/gif",
];

/// Tries of docling after an earlier stage before a record leaves both lists.
pub const MAX_DOCLING_TRIES: i64 = 3;

/// The condition of the named filter `needsMdDoclingAfter` (current work), white space aside.
pub const DOCLING_AFTER_WHERE: &str = "hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and ((mdStage in ('text', 'ocr') and mdOutcome = 'ok')
      or (mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr' and mdOutcome = 'poor'))
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))
    and doclingBacklog.empty()";

/// The condition of the named filter `needsMdDoclingBacklog` (backlog), white space aside.
pub const DOCLING_BACKLOG_WHERE: &str = "hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and doclingBacklog = true
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))";

/// Which list of docling after a record belongs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Queue {
    /// `needsMdDoclingAfter`: current work, taken first.
    Current,
    /// `needsMdDoclingBacklog`: documents that had `md` before; taken while the current list is
    /// empty.
    Backlog,
}

/// Whether docling after an earlier stage is due for a rendering record, and in which list; `attr`
/// reads an attribute of the record (`None` for an empty one).
pub fn docling_after<'a>(attr: impl Fn(&str) -> Option<&'a Value>) -> Option<Queue> {
    let text = |name: &str| attr(name).and_then(Value::as_str);
    let media = text("mediaType")?;
    if attr("hasMd").and_then(Value::as_bool) != Some(true) || !DOCLING_AFTER_TYPES.contains(&media) {
        return None;
    }
    let open = match text("doclingOutcome") {
        None => attr("doclingOutcome").is_none(),
        Some("failed") => attr("doclingTries").and_then(Value::as_i64).is_some_and(|t| t < MAX_DOCLING_TRIES),
        Some(_) => false,
    };
    if !open {
        return None;
    }
    match attr("doclingBacklog").map(Value::as_bool) {
        Some(Some(true)) => return Some(Queue::Backlog),
        Some(_) => return None,
        None => {}
    }
    let stage = text("mdStage");
    let outcome = text("mdOutcome");
    let after_ok = matches!(stage, Some("text" | "ocr")) && outcome == Some("ok");
    let image_poor = IMAGE_TYPES.contains(&media) && stage == Some("ocr") && outcome == Some("poor");
    (after_ok || image_poor).then_some(Queue::Current)
}
