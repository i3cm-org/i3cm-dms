//! docling after an earlier stage: a PDF whose `md` came from its text layer, or a PDF or an image
//! whose `md` came from OCR of an earlier version, gets a second, better rendering by docling,
//! which replaces `md` when it succeeds. docling renders every PDF and image and does its own OCR;
//! the text layer of a PDF gives only a provisional text, whatever its outcome.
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
//! * **Current** (`doclingBacklog` empty): a PDF with `md` from its text layer, whatever the
//!   outcome that left it (`ok` or `poor`), and a PDF or an image with `md` from OCR of an earlier
//!   version judged `ok` or `poor`. A PDF whose text layer left no `md`, a fresh image and a record
//!   of OCR without `md` go to docling through the ladder instead (`needsMdDocling`).
//!
//! The module never writes `doclingBacklog = false`: a reset empties the field. A record with
//! `false` is in neither list, as in the filters.

use serde_json::Value;

/// The images docling renders (formerly also the family OCR).
pub const IMAGE_TYPES: [&str; 6] = ["image/tiff", "image/jpeg", "image/png", "image/webp", "image/bmp", "image/gif"];

/// The media types docling takes after an earlier stage: PDFs and images (images only with `md`
/// from OCR of an earlier version).
pub const DOCLING_AFTER_TYPES: [&str; 7] = [
    "application/pdf",
    "image/tiff",
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/bmp",
    "image/gif",
];

const PDF: &str = "application/pdf";

/// Tries of docling after an earlier stage before a record leaves both lists.
pub const MAX_DOCLING_TRIES: i64 = 3;

/// The condition of the named filter `needsMdDoclingAfter` (current work), white space aside.
pub const DOCLING_AFTER_WHERE: &str = "hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and ((mediaType = 'application/pdf' and mdStage = 'text')
      or (mdStage = 'ocr' and mdOutcome in ('ok', 'poor')))
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))
    and doclingBacklog.empty()
    and (document.contentPending.empty() or caughtUp = true)";

/// The condition of the named filter `needsMdDoclingBacklog` (backlog), white space aside.
pub const DOCLING_BACKLOG_WHERE: &str = "hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and doclingBacklog = true
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))
    and (document.contentPending.empty() or caughtUp = true)";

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
    // the text layer of a PDF: provisional, whatever the outcome that left `md`
    let text_layer = media == PDF && stage == Some("text");
    // OCR of an earlier version, of a PDF or an image
    let old_ocr = stage == Some("ocr") && matches!(outcome, Some("ok" | "poor"));
    (text_layer || old_ocr).then_some(Queue::Current)
}
