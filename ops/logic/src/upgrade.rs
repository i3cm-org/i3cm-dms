//! Operation `upgradeStock {next?}`: brings the stock of a tenant from versions before 0.5 to the
//! records as objects of their own, one budgeted call at a time, as the carrier `system`.
//!
//! Why an operation and not the kernel's upgrade hook: a lifecycle hook runs in the one order that
//! brings the new version into the tenant, under the order's time limit. On a large tenant the
//! work would exceed it, the kernel would take back the whole order with the recorded version, and
//! the module would answer `module.upgrade_pending` in that tenant at every start again. Each call
//! of this operation is an order of its own instead, within a budget, and goes on from `next`.
//! Until the stock is through, old documents work as before: a document without a record is in no
//! work list, and `retry` gives it one.
//!
//! The steps, in this order:
//!
//! 1. **Rendering records** ([`Step::RenderRecords`]): each document with an attached
//!    `dms:Rendition` gets a `dms:RenderRecord` in the work room with the fields of the old record,
//!    `documentId`, `mediaType` and `hasMd` from the document; the old record is detached in the
//!    same order. A record that docling after an earlier stage would take as current work
//!    ([`docling_after`]: a PDF with `md` from its text layer, or a PDF or an image with `md` from
//!    OCR judged `ok` or `poor`) is marked `doclingBacklog = true`: it belongs to the backlog. A mail, or a
//!    media type no tool family handles, gets no record: the old one is only detached.
//! 2. **Unpacking records** ([`Step::UnpackAttempts`], [`Step::UnpackStates`]): each document with
//!    an attached `dms:UnpackAttempt` or with `unpackState` gets a `dms:UnpackRecord` with the
//!    fields of the old attempt. `unpackState = waiting` stays `waiting`; `started` with an attached
//!    attempt gives no state; `started` without one (leftover parts after new content) gives
//!    `stale`. The old attempt is detached and `unpackState` ended.
//! 3. **Missing records** ([`Step::MissingRecords`]): each document with content whose media type
//!    a tool family handles, without `md` and without a record, gets one as with new content
//!    (`onContent`), frozen documents too; each archive without an unpacking record gets one. A PDF
//!    or image with `md` but without a record gets one with `hasMd = true`, `mdNote = "stage
//!    unknown"` and `doclingBacklog = true`. Other documents with `md` get none.
//! 4. **`mdplain`** ([`Step::Mdplain`]): each document with `md` gets `mdplain` cut again and
//!    written where it differs or is missing (also at frozen documents: a derived text).
//! 5. **Binders** ([`Step::Binders`]): each link `concerns` from a document to a `dms:Binder`
//!    becomes a link `Binder.items`; the link `concerns` is then ended, except at a frozen
//!    document, where it cannot be ended and stays.
//!
//! Steps 1 and 2 find only unfinished work (objects carrying the old types, documents with
//! `unpackState`); steps 3 and 4 go through every document, steps 5 through every binder.
//!
//! **Repeatable.** Every step checks the target state before it writes: a document with a record
//! of its own is passed over, a link in `items` is not made twice, `mdplain` in step is not
//! written. Running it again from the start writes nothing.
//!
//! **Frozen objects are skipped and counted.** At a frozen document `detach`, `update` and
//! `unlink` at its own ends fail with `object.frozen`, and a failing write takes back the whole
//! order. The steps therefore ask for `frozen` first: the new record is created all the same (it
//! is an object of its own), the old record, `unpackState` and the link `concerns` stay at the
//! frozen document for good, and no work list reads them. A binder frozen under an earlier version
//! stays frozen: its links in `concerns` are left as they are and counted.
//!
//! **Budget.** A call handles at most [`DOCUMENTS_PER_SECTION`] objects (documents, binders, and
//! documents of a binder) and stops before reading the next document once [`MD_BYTES_PER_SECTION`]
//! of `md` and `mdplain` are read; a [`Cursor`] says where the next call goes on, also within the
//! documents of one binder.
//!
//! **A failing object does not block the stock behind it.** The kernel has no savepoints: a write
//! that fails aborts the whole order at its end, also when the module catches the error, so the
//! module cannot write the other objects of the call and report the failing one in the same order.
//! What can be asked first is asked first (frozen objects and binders, above). When a write fails
//! anyway (a lock someone holds on a document, a refusal the module cannot foresee), the call
//! answers the error `dms.upgrade_object_failed` with the failing object (`id`, `step`, the
//! kernel's error in `cause`) and a `next` that starts from the same position as the failed call
//! and names the object with its step in `skip`. Nothing of the failed call was written. The call
//! with that `next` handles the same objects again, passes the named object over and marks it: a
//! `dms:UpgradeFailure` in the work room (`objectId`, `step`, the kernel's `error_id` as `cause`),
//! written in the order of that call, which ends right after it (`more`, `next` after the
//! object): the mark and the work before it are written even if a later object fails too, and
//! `next` never collects the failures of one section. Every step asks for the marks of its page of objects before
//! it touches one (one query per page), and passes a marked object over, counted in `failed`; so
//! do later runs. `next` thus carries only the objects of the failed call before, and a run ends
//! however many objects fail. Each object passed over counts towards the budget. An entry of
//! `skip` names its step (a call may fail in a later step than the one it began in) and ends with
//! that step. An object passed over keeps its old state. A run started with `retryFailed` first
//! deletes the marks ([`Step::ClearFailures`]) and tries those objects again.
//!
//! **Whom a failure names.** The holder of the failed write: in the step for binders the link at
//! the binder's `items` and the end of the document's `concerns` go in orders of their own, so a
//! failed link names the binder (a lock on the document does not stop linking to it; the kernel
//! locks the holder) and a failed unlink the document. A binder named so is passed over as a whole.
//!
//! **A failing mark.** When writing the mark fails too, the call answers
//! `dms.upgrade_mark_failed` with a `next` from where it began whose entry is `unmarked`; the call
//! after it passes the object over without a mark (`failures.unmarked`, `unmarkedIds`) and goes on.
//! So no failure sends the caller back to the same `next` twice.
//!
//! **The report.** The last answer of a run lists every marked object. A last step
//! ([`Step::Report`]) counts the marks; it only reads, in a call of its own after the call that
//! handled the last objects (a slow report never takes that call's work back with it), at most
//! [`MARKS_PER_REPORT_CALL`] marks per call, with the count carried in `next`. The kernel offers no
//! count query.
//!
//! **Why marks and not a list in `next`.** Each further failure would have to travel in every
//! `next` until the run ends, and an object marked in one step would fail again in each later
//! step and in every run. The marks are objects of their own in the work room, written by the
//! call after the failure, which is the first call that can write anything about it.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::content::waits;
use crate::docling::{DOCLING_AFTER_TYPES, Queue, docling_after};
use crate::mdplain::{Current, MAX_MD_BYTES, mdplain_ops};
use crate::records::{
    find_record_ids, find_records, new_render_record, new_unpack_record, record_media_type, render_ref, renderable, unpack_ref, unpackable,
};
use crate::view::{all_ends, attribute, has_text, has_type, is_frozen, is_mail, strings};
use crate::{
    BINDER, DOCUMENT, END_CONCERNS, END_DOCUMENTS, END_ITEMS, Host, LINK_BINDER_ITEMS, LINK_RENDER_RECORD, LINK_UNPACK_RECORD,
    RENDER_RECORD, RENDITION, TEXT_MD, TEXT_MDPLAIN, UNPACK, UNPACK_RECORD, UPGRADE_FAILURE, WORK_ROOM, bad_param, error, is_clerk_in,
    is_not_found, module_room,
};

/// Objects handled per section.
pub const DOCUMENTS_PER_SECTION: usize = 50;

/// `md` read per section in the step for `mdplain`, in bytes (8 MiB); a section handles at least
/// one document.
pub const MD_BYTES_PER_SECTION: usize = 8 * 1024 * 1024;

/// Ids listed in `failedIds` of one answer; `failed` counts them all.
pub const MAX_FAILED_IDS: usize = 50;

/// Failure marks read per call in the step that reports them ([`Step::Report`]).
pub const MARKS_PER_REPORT_CALL: usize = 1000;

/// Failure marks read per query.
const FAILURES_PER_PAGE: usize = 500;

/// `mdNote` of a rendering record created for a document that had `md` before it had a record.
pub const NOTE_STAGE_UNKNOWN: &str = "stage unknown";

/// The fields of an attached `dms:Rendition` that the rendering record takes over.
const RENDITION_FIELDS: [&str; 10] = [
    "mdStage",
    "mdOutcome",
    "mdTries",
    "mdTriedAt",
    "mdTool",
    "mdToolVersion",
    "mdPages",
    "mdChars",
    "mdTables",
    "mdNote",
];

/// The fields of an attached `dms:UnpackAttempt` that the unpacking record takes over.
const ATTEMPT_FIELDS: [&str; 11] = [
    "unpackOutcome",
    "unpackParts",
    "unpackBytes",
    "unpackTreeParts",
    "unpackTreeBytes",
    "unpackTries",
    "unpackTriedAt",
    "unpackTool",
    "unpackToolVersion",
    "unpackTotal",
    "unpackNote",
];

/// The steps, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    ClearFailures,
    RenderRecords,
    UnpackAttempts,
    UnpackStates,
    MissingRecords,
    Mdplain,
    Binders,
    Report,
}

impl Step {
    pub const ALL: [Step; 8] = [
        Step::ClearFailures,
        Step::RenderRecords,
        Step::UnpackAttempts,
        Step::UnpackStates,
        Step::MissingRecords,
        Step::Mdplain,
        Step::Binders,
        Step::Report,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Step::ClearFailures => "clearFailures",
            Step::RenderRecords => "renderRecords",
            Step::UnpackAttempts => "unpackAttempts",
            Step::UnpackStates => "unpackStates",
            Step::MissingRecords => "missingRecords",
            Step::Mdplain => "mdplain",
            Step::Binders => "binders",
            Step::Report => "report",
        }
    }

    pub fn from_name(name: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.name() == name)
    }

    /// The step after this one.
    pub fn next(self) -> Option<Step> {
        let i = Step::ALL.iter().position(|s| *s == self)?;
        Step::ALL.get(i + 1).copied()
    }

    /// The objects the step goes through: their type and a filter expression.
    fn query(self) -> (&'static str, Option<&'static str>) {
        match self {
            Step::ClearFailures | Step::Report => (UPGRADE_FAILURE, None),
            Step::RenderRecords => (RENDITION, None),
            Step::UnpackAttempts => (UNPACK, None),
            Step::UnpackStates => (DOCUMENT, Some("unpackState.exists()")),
            Step::MissingRecords | Step::Mdplain => (DOCUMENT, None),
            Step::Binders => (BINDER, None),
        }
    }
}

/// Where a call goes on: the step and the last object handled in it (objects come ordered by id),
/// in the step for binders the binder begun and the position in its end `documents`, and the
/// objects to pass over, each in its step, because writing them failed (`skip`); in the step that
/// reports the marks, what the calls before counted (`tally`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub step: Step,
    pub after: Option<String>,
    pub within: Option<(String, usize)>,
    pub skip: Vec<Skip>,
    pub tally: Option<Tally>,
}

/// An object to pass over in a step because writing it failed in the call before, with the
/// kernel's `error_id` of that failure (empty when unknown). `unmarked`: writing its mark failed
/// too, so it is passed over without one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub step: Step,
    pub id: String,
    pub cause: String,
    pub unmarked: bool,
}

/// The failure marks counted so far in the step that reports them: their number, and the objects
/// of the first [`MAX_FAILED_IDS`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tally {
    pub failed: u64,
    pub ids: Vec<String>,
}

impl Cursor {
    /// The start of a run: the first step that brings the stock over. A run with `retryFailed`
    /// starts at [`Step::ClearFailures`] instead.
    pub fn first() -> Cursor {
        Cursor::start(Step::RenderRecords)
    }

    pub fn start(step: Step) -> Cursor {
        Cursor {
            step,
            after: None,
            within: None,
            skip: vec![],
            tally: None,
        }
    }

    /// As a JSON object `{"step", "after", "binder"?, "at"?, "skip"?: [{"step", "id", "cause"?,
    /// "unmarked"?}], "failed"?, "failedIds"?}`: `next` of the answer.
    pub fn to_state(&self) -> Value {
        let mut v = json!({ "step": self.step.name(), "after": self.after });
        if let Some((b, at)) = &self.within {
            v["binder"] = json!(b);
            v["at"] = json!(at);
        }
        if !self.skip.is_empty() {
            v["skip"] = self
                .skip
                .iter()
                .map(|k| {
                    let mut e = json!({ "step": k.step.name(), "id": k.id });
                    if !k.cause.is_empty() {
                        e["cause"] = json!(k.cause);
                    }
                    if k.unmarked {
                        e["unmarked"] = json!(true);
                    }
                    e
                })
                .collect();
        }
        if let Some(t) = &self.tally {
            v["failed"] = json!(t.failed);
            v["failedIds"] = json!(t.ids);
        }
        v
    }

    /// Takes `id` out of `skip` if it names it in the current step.
    fn take_skip(&mut self, id: &str) -> Option<Skip> {
        take_skip(&mut self.skip, self.step, id)
    }

    /// The start of step `next`, keeping the entries of `skip` for later steps.
    fn advance(&self, next: Step) -> Cursor {
        let mut c = Cursor::start(next);
        c.skip = self.skip.iter().filter(|k| k.step != self.step).cloned().collect();
        c
    }

    /// From [`Cursor::to_state`]; `None` for anything else.
    pub fn from_state(state: &Value) -> Option<Cursor> {
        let step = Step::from_name(state.get("step")?.as_str()?)?;
        let after = match state.get("after") {
            None | Some(Value::Null) => None,
            Some(a) => Some(a.as_str()?.to_string()),
        };
        let within = match (state.get("binder"), state.get("at")) {
            (None | Some(Value::Null), None | Some(Value::Null)) => None,
            (Some(b), Some(at)) if step == Step::Binders => Some((b.as_str()?.to_string(), usize::try_from(at.as_u64()?).ok()?)),
            _ => return None,
        };
        let skip = match state.get("skip") {
            None | Some(Value::Null) => vec![],
            Some(Value::Array(list)) if list.len() <= DOCUMENTS_PER_SECTION => list
                .iter()
                .map(|x| {
                    Some(Skip {
                        step: Step::from_name(x.get("step")?.as_str()?)?,
                        id: x.get("id")?.as_str()?.to_string(),
                        cause: match x.get("cause") {
                            None | Some(Value::Null) => String::new(),
                            Some(c) => c.as_str()?.to_string(),
                        },
                        unmarked: match x.get("unmarked") {
                            None | Some(Value::Null) => false,
                            Some(u) => u.as_bool()?,
                        },
                    })
                })
                .collect::<Option<Vec<_>>>()?,
            _ => return None,
        };
        let tally = match (state.get("failed"), state.get("failedIds")) {
            (None, None) => None,
            (Some(n), Some(Value::Array(ids))) if step == Step::Report && ids.len() <= MAX_FAILED_IDS => Some(Tally {
                failed: n.as_u64()?,
                ids: ids.iter().map(|i| i.as_str().map(String::from)).collect::<Option<Vec<_>>>()?,
            }),
            _ => return None,
        };
        Some(Cursor {
            step,
            after,
            within,
            skip,
            tally,
        })
    }
}

/// What the steps did and what they left.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// Rendering records created from attached `dms:Rendition`.
    pub render_created: u64,
    /// Documents with an attached `dms:Rendition` that had a rendering record already.
    pub render_existing: u64,
    /// Documents with an attached `dms:Rendition` whose media type gets no record (a mail, no
    /// tool family): the old record is only detached.
    pub render_without_record: u64,
    /// `dms:Rendition` detached.
    pub render_detached: u64,
    /// `dms:Rendition` left at frozen documents.
    pub render_frozen: u64,
    /// Rendering records created with `doclingBacklog = true`.
    pub render_backlog: u64,
    /// Unpacking records created from attached `dms:UnpackAttempt` or `unpackState`.
    pub unpack_created: u64,
    /// Documents with an old attempt or state that had an unpacking record already.
    pub unpack_existing: u64,
    /// Documents with an old attempt or state that get no unpacking record (not an archive).
    pub unpack_without_record: u64,
    /// `dms:UnpackAttempt` detached.
    pub unpack_detached: u64,
    /// `unpackState` ended.
    pub unpack_state_ended: u64,
    /// Documents whose `dms:UnpackAttempt` or `unpackState` stays because they are frozen.
    pub unpack_frozen: u64,
    /// Unpacking records created with `unpackState = waiting`.
    pub unpack_waiting: u64,
    /// Unpacking records created with `unpackState = stale`.
    pub unpack_stale: u64,
    /// Rendering records created for documents without `md` and without a record.
    pub missing_render: u64,
    /// Unpacking records created for archives without one.
    pub missing_unpack: u64,
    /// Rendering records created for PDFs and images with `md` but without a record
    /// (`mdNote = "stage unknown"`, `doclingBacklog = true`).
    pub missing_stage_unknown: u64,
    /// Documents with `md` looked at in the step for `mdplain`.
    pub mdplain_checked: u64,
    /// Of these, the documents whose `mdplain` was written or ended.
    pub mdplain_written: u64,
    /// Links `Binder.items` made.
    pub binders_linked: u64,
    /// Documents in `items` already.
    pub binders_present: u64,
    /// Links `concerns` to a binder ended.
    pub binders_unlinked: u64,
    /// Links `concerns` that stay because the document is frozen (the document is in `items`).
    pub binders_frozen_documents: u64,
    /// Frozen binders with documents linked by `concerns`: nothing transferred.
    pub binders_frozen: u64,
    /// The links `concerns` to frozen binders, left as they are.
    pub binders_frozen_links: u64,
    /// Objects passed over in this call: writing them failed in the call before (`skip`), or a
    /// failure mark of an earlier call names them.
    pub failed: u64,
    /// Failure marks written in this call (objects passed over for the first time).
    pub failures_marked: u64,
    /// Failure marks deleted in this call (a run with `retryFailed`).
    pub failures_cleared: u64,
    /// Objects passed over without a mark in this call: writing the mark failed in the call before.
    pub failures_unmarked: u64,
    /// The first [`MAX_FAILED_IDS`] of them.
    pub unmarked_ids: Vec<String>,
    /// The first [`MAX_FAILED_IDS`] objects counted in `failed`, each once.
    pub failed_ids: Vec<String>,
}

impl Report {
    /// Everything left at frozen objects: old records and states at frozen documents, links
    /// `concerns` at frozen documents and to frozen binders.
    pub fn frozen_skipped(&self) -> u64 {
        self.render_frozen + self.unpack_frozen + self.binders_frozen_documents + self.binders_frozen_links
    }

    /// Counts an object passed over (in each step that passes it; listed once).
    pub fn fail(&mut self, id: &str) {
        self.failed += 1;
        if self.failed_ids.len() < MAX_FAILED_IDS && !self.failed_ids.iter().any(|i| i == id) {
            self.failed_ids.push(id.to_string());
        }
    }

    /// Rendering records marked for the backlog of docling in this run.
    pub fn docling_backlog(&self) -> u64 {
        self.render_backlog + self.missing_stage_unknown
    }

    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "renderRecords": {
                "created": self.render_created, "existing": self.render_existing, "withoutRecord": self.render_without_record,
                "detached": self.render_detached, "frozen": self.render_frozen, "doclingBacklog": self.render_backlog,
            },
            "unpackRecords": {
                "created": self.unpack_created, "existing": self.unpack_existing, "withoutRecord": self.unpack_without_record,
                "detached": self.unpack_detached, "stateEnded": self.unpack_state_ended, "frozen": self.unpack_frozen,
                "waiting": self.unpack_waiting, "stale": self.unpack_stale,
            },
            "missingRecords": {
                "render": self.missing_render, "unpack": self.missing_unpack, "stageUnknown": self.missing_stage_unknown,
            },
            "mdplain": { "checked": self.mdplain_checked, "written": self.mdplain_written },
            "binders": {
                "linked": self.binders_linked, "present": self.binders_present, "unlinked": self.binders_unlinked,
                "frozenDocuments": self.binders_frozen_documents, "frozenBinders": self.binders_frozen,
                "frozenBinderLinks": self.binders_frozen_links,
            },
            "frozenSkipped": self.frozen_skipped(),
            "doclingBacklog": self.docling_backlog(),
            "failed": self.failed,
            "failures": { "marked": self.failures_marked, "cleared": self.failures_cleared, "unmarked": self.failures_unmarked },
        });
        if !self.failed_ids.is_empty() {
            v["failedIds"] = json!(self.failed_ids);
        }
        if !self.unmarked_ids.is_empty() {
            v["unmarkedIds"] = json!(self.unmarked_ids);
        }
        v
    }
}

/// One call: the report, and the documents that got a record in it (so that a later step does not
/// create a second one, whatever the kernel's queries see of the open order).
#[derive(Debug, Default)]
pub struct Run {
    pub report: Report,
    rendered: HashSet<String>,
    unpacked: HashSet<String>,
    /// Objects marked as failed in this call.
    marked: HashSet<String>,
    /// Objects whose marks were deleted in this call (the kernel's queries may still see them).
    cleared: HashSet<String>,
    /// The marks counted when the step that reports them ended in this call.
    tally: Option<Tally>,
}

/// `upgradeStock {next?, retryFailed?} -> {renderRecords, unpackRecords, missingRecords, mdplain, binders,
/// frozenSkipped, doclingBacklog, failed, failedIds?, failures, unmarkedIds?, more?: true, next?}`: one budgeted
/// section of the steps (`retryFailed` counts only without `next`), from the
/// start or from `next` of the previous answer, as the carrier `system`. For a clerk in the module
/// room (or above): the work covers the whole tenant, as `sweepRecords`. The counters are those of
/// this call. Call it again with `next` while the answer says `more`.
pub fn upgrade_stock(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let room = module_room(caller)?;
    if !is_clerk_in(caller, &room)? {
        return Err(error(
            "rights.denied",
            "bringing the stock over needs the profile dms:clerk in the module room",
            json!({ "hint": "use an account with the profile dms:clerk in the module room or above" }),
        ));
    }
    let retry_failed = match params.get("retryFailed") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                "retryFailed",
                "not a boolean",
                "give true to clear the failure marks first and try those objects again, or leave it out",
            ));
        }
    };
    let cursor = match params.get("next") {
        None | Some(Value::Null) if retry_failed => Cursor::start(Step::ClearFailures),
        None | Some(Value::Null) => Cursor::first(),
        Some(v) => Cursor::from_state(v).ok_or_else(|| {
            bad_param(
                "next",
                "not a position of this operation",
                "pass next of the previous answer unchanged, or leave it out to start from the beginning",
            )
        })?,
    };
    let mut run = Run::default();
    let next = section(system, &mut run, cursor)?;
    let mut out = run.report.to_json();
    match next {
        Some(c) => {
            out["more"] = json!(true);
            out["next"] = c.to_state();
        }
        // the last answer of a run: every object marked as failed, counted by the step that
        // reports them, not only those of this call
        None => {
            let t = run.tally.take().unwrap_or_default();
            out["failed"] = json!(t.failed);
            if t.ids.is_empty() {
                if let Some(o) = out.as_object_mut() {
                    o.remove("failedIds");
                }
            } else {
                out["failedIds"] = json!(t.ids);
            }
        }
    }
    Ok(out)
}

/// The step that reports the marks: reads at most [`MARKS_PER_REPORT_CALL`] of them in this call,
/// adds them to what the calls before counted, and goes on in the next call while there are more.
/// It only reads: the last section's work is written in a call of its own before it.
fn report(system: &dyn Host, run: &mut Run, mut cursor: Cursor) -> Result<Option<Cursor>, String> {
    let mut tally = cursor.tally.take().unwrap_or_default();
    let mut read = 0usize;
    loop {
        let mut q = json!({ "limit": FAILURES_PER_PAGE });
        if let Some(a) = &cursor.after {
            q["after"] = json!(a);
        }
        let page = system.query(UPGRADE_FAILURE, &q)?;
        let items = page.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        for v in &items {
            if let Some(o) = attribute(v, UPGRADE_FAILURE, "objectId").and_then(Value::as_str) {
                tally.failed += 1;
                if tally.ids.len() < MAX_FAILED_IDS && !tally.ids.iter().any(|i| i == o) {
                    tally.ids.push(o.to_string());
                }
            }
            if let Some(id) = v.get("id").and_then(Value::as_str) {
                cursor.after = Some(id.to_string());
            }
        }
        read += items.len();
        match page.get("next").and_then(Value::as_str) {
            None => {
                run.tally = Some(tally);
                return Ok(None);
            }
            Some(n) => {
                cursor.after = Some(n.to_string());
                if read >= MARKS_PER_REPORT_CALL {
                    cursor.tally = Some(tally);
                    return Ok(Some(cursor));
                }
            }
        }
    }
}

/// The ids among `ids` that a failure mark names.
fn marked_among(system: &dyn Host, ids: &[String]) -> Result<HashSet<String>, String> {
    // object ids are UUIDs; anything with a quote is never marked and stays out of the filter
    let quoted: Vec<String> = ids.iter().filter(|i| !i.contains('\'')).map(|i| format!("'{i}'")).collect();
    if quoted.is_empty() {
        return Ok(HashSet::new());
    }
    let q = json!({ "where": format!("objectId in ({})", quoted.join(", ")), "limit": FAILURES_PER_PAGE });
    let page = system.query(UPGRADE_FAILURE, &q)?;
    Ok(page
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| attribute(v, UPGRADE_FAILURE, "objectId").and_then(Value::as_str).map(String::from))
        .filter(|o| ids.contains(o))
        .collect())
}

/// Passes the object of `skip` over in `step` because writing it failed in the call before:
/// counted as failed and marked in the work room, unless a mark names it already. In the step that
/// clears the marks nothing is marked. When writing the mark fails, the error
/// `dms.upgrade_mark_failed` sends the caller back to `start` with the entry `unmarked`. Returns
/// whether a mark was written (the call then ends).
fn pass_failed(system: &dyn Host, run: &mut Run, start: &Cursor, step: Step, skip: &Skip, marked: bool) -> Result<bool, String> {
    let id = skip.id.as_str();
    run.report.fail(id);
    if skip.unmarked {
        run.report.failures_unmarked += 1;
        if run.report.unmarked_ids.len() < MAX_FAILED_IDS {
            run.report.unmarked_ids.push(id.to_string());
        }
        return Ok(false);
    }
    if step == Step::ClearFailures || marked || run.marked.contains(id) {
        return Ok(false);
    }
    let local = format!("dms-uf-{id}");
    let mut values = Map::new();
    values.insert("objectId".into(), json!(id));
    values.insert("step".into(), json!(step.name()));
    if !skip.cause.is_empty() {
        values.insert("cause".into(), json!(skip.cause));
    }
    system
        .order(&json!([{ "op": "create", "ref": local, "room": WORK_ROOM, "types": { UPGRADE_FAILURE: values } }]))
        .map_err(|e| mark_failed(start, step, id, e))?;
    run.marked.insert(id.to_string());
    run.report.failures_marked += 1;
    Ok(true)
}

/// The error of a call in which writing the mark of `id` failed: nothing of the call is written,
/// and `next` starts from where the call began, with the entry of `id` in `skip` marked
/// `unmarked`, so that the next call passes the object over without a mark.
fn mark_failed(start: &Cursor, step: Step, id: &str, cause: String) -> String {
    let mut retry = start.clone();
    for k in retry.skip.iter_mut().filter(|k| k.step == step && k.id == id) {
        k.unmarked = true;
    }
    let cause = serde_json::from_str::<Value>(&cause).unwrap_or(Value::String(cause));
    error(
        "dms.upgrade_mark_failed",
        "writing the failure mark of an object failed; nothing of this call was written",
        json!({ "id": id, "step": step.name(), "cause": cause, "next": retry.to_state(),
                "hint": "call upgradeStock again with this next: it passes the object over without a mark and lists it in unmarkedIds" }),
    )
}

/// What went wrong in a binder: a write at an object (the binder, or one of its documents), or an
/// error that is the call's answer as it is.
enum BinderFail {
    At(String, String),
    Done(String),
}

/// One section from `cursor`: at most [`DOCUMENTS_PER_SECTION`] objects, step after step, stopping
/// before the next document once [`MD_BYTES_PER_SECTION`] of texts are read. Returns where the next
/// section goes on, `None` when every step is done.
pub fn section(system: &dyn Host, run: &mut Run, cursor: Cursor) -> Result<Option<Cursor>, String> {
    // where the call began: a failing object sends the caller back here, with the object in `skip`
    let start = cursor.clone();
    let failed = |step: Step, id: &str, cause: String| object_failed(&start, step, id, cause);
    let mut cursor = cursor;
    let mut used = 0usize;
    let mut md_bytes = 0usize;
    loop {
        if cursor.step == Step::Report {
            return report(system, run, cursor);
        }
        if used >= DOCUMENTS_PER_SECTION || md_bytes >= MD_BYTES_PER_SECTION {
            return Ok(Some(cursor));
        }
        // a binder begun: its documents from the position reached
        if let Some((b, at)) = cursor.within.take() {
            let marked =
                run.marked.contains(&b) || (!run.cleared.contains(&b) && !marked_among(system, std::slice::from_ref(&b))?.is_empty());
            if let Some(k) = cursor.take_skip(&b) {
                // the binder is passed over as a whole
                let ended = pass_failed(system, run, &start, Step::Binders, &k, marked)?;
                used += 1;
                cursor.after = Some(b);
                if ended {
                    return Ok(Some(cursor));
                }
                continue;
            }
            if marked {
                run.report.fail(&b);
                used += 1;
                cursor.after = Some(b);
                continue;
            }
            let (n, rest, stopped) =
                binder(system, run, &start, &mut cursor.skip, &b, at, DOCUMENTS_PER_SECTION - used).map_err(|f| match f {
                    BinderFail::At(id, e) => failed(Step::Binders, &id, e),
                    BinderFail::Done(e) => e,
                })?;
            used += n;
            match rest {
                Some(at) => cursor.within = Some((b, at)),
                None => cursor.after = Some(b),
            }
            if stopped {
                return Ok(Some(cursor));
            }
            continue;
        }
        let binders = cursor.step == Step::Binders;
        let (type_, filter) = cursor.step.query();
        // binders one at a time: each is handled through `within`
        let limit = if binders { 1 } else { DOCUMENTS_PER_SECTION - used };
        let mut q = json!({ "limit": limit });
        if let Some(w) = filter {
            q["where"] = json!(w);
        }
        if let Some(a) = &cursor.after {
            q["after"] = json!(a);
        }
        let page = system.query(type_, &q)?;
        let ids: Vec<String> = page
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
            .collect();
        let next = page.get("next").and_then(Value::as_str).map(String::from);
        if binders && let Some(b) = ids.first() {
            cursor.within = Some((b.clone(), 0));
            continue;
        }
        // the marks of earlier failures: an object marked is passed over in every step, unless
        // its mark was deleted in this call
        let marked: HashSet<String> = if cursor.step == Step::ClearFailures {
            for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
                if let Some(o) = attribute(v, UPGRADE_FAILURE, "objectId").and_then(Value::as_str) {
                    run.cleared.insert(o.to_string());
                }
            }
            HashSet::new()
        } else {
            marked_among(system, &ids)?
                .into_iter()
                .filter(|i| !run.cleared.contains(i))
                .collect()
        };
        for id in &ids {
            if used >= DOCUMENTS_PER_SECTION || (used > 0 && md_bytes >= MD_BYTES_PER_SECTION) {
                return Ok(Some(cursor));
            }
            let is_marked = marked.contains(id) || run.marked.contains(id);
            if let Some(k) = cursor.take_skip(id) {
                // a mark written ends the call: the mark and the work before it are written, and
                // the next call goes on after the object
                if pass_failed(system, run, &start, cursor.step, &k, is_marked)? {
                    cursor.after = Some(id.clone());
                    return Ok(Some(cursor));
                }
            } else if is_marked {
                run.report.fail(id);
            } else {
                md_bytes += handle(system, run, cursor.step, id).map_err(|e| failed(cursor.step, id, e))?;
            }
            used += 1;
            cursor.after = Some(id.clone());
        }
        match next {
            Some(n) if ids.is_empty() => cursor.after = Some(n),
            Some(_) => {}
            // the entries of `skip` for this step end with it
            None => match cursor.step.next() {
                // the report reads in a call of its own, after a call that handled objects
                Some(Step::Report) if used > 0 => return Ok(Some(cursor.advance(Step::Report))),
                Some(s) => cursor = cursor.advance(s),
                None => return Ok(None),
            },
        }
    }
}

/// Takes `id` out of `skip` if it names it in `step`.
fn take_skip(skip: &mut Vec<Skip>, step: Step, id: &str) -> Option<Skip> {
    let i = skip.iter().position(|k| k.step == step && k.id == id)?;
    Some(skip.remove(i))
}

/// The error of a call in which handling the object `id` failed: nothing of the call is written
/// (the kernel aborts the whole order), and `next` starts from where the call began, with `id` in
/// `skip`.
fn object_failed(start: &Cursor, step: Step, id: &str, cause: String) -> String {
    let mut retry = start.clone();
    let cause = serde_json::from_str::<Value>(&cause).unwrap_or(Value::String(cause));
    if !retry.skip.iter().any(|k| k.step == step && k.id == id) {
        retry.skip.push(Skip {
            step,
            id: id.to_string(),
            cause: cause.get("error_id").and_then(Value::as_str).unwrap_or("").to_string(),
            unmarked: false,
        });
    }
    error(
        "dms.upgrade_object_failed",
        "bringing one object over failed; nothing of this call was written",
        json!({ "id": id, "step": step.name(), "cause": cause, "next": retry.to_state(),
                "hint": "call upgradeStock again with this next: it passes the object over, marks it as failed and goes on; a run with retryFailed tries it again" }),
    )
}

/// One document of a step; returns the bytes of texts read.
fn handle(system: &dyn Host, run: &mut Run, step: Step, id: &str) -> Result<usize, String> {
    if step == Step::ClearFailures {
        system.order(&json!([{ "op": "delete", "id": id }]))?;
        run.report.failures_cleared += 1;
        return Ok(0);
    }
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Ok(0),
        Err(e) => return Err(e),
    };
    match step {
        Step::RenderRecords => render_record(system, run, id, &view).map(|_| 0),
        Step::UnpackAttempts => unpack_record(system, run, id, &view, true).map(|_| 0),
        Step::UnpackStates => unpack_record(system, run, id, &view, false).map(|_| 0),
        Step::MissingRecords => missing_records(system, run, id, &view).map(|_| 0),
        Step::Mdplain => mdplain(system, run, id, &view),
        Step::Binders | Step::ClearFailures | Step::Report => Ok(0),
    }
}

/// The operations that create a record of `type_` for document `id` in the work room with
/// `values`, linked to it by `link`; named by the document, as the other new records.
fn create_record(type_: &str, link: &str, id: &str, values: Map<String, Value>) -> Vec<Value> {
    let local = if type_ == RENDER_RECORD { render_ref(id) } else { unpack_ref(id) };
    vec![
        json!({ "op": "create", "ref": local, "room": WORK_ROOM, "types": { type_: values } }),
        json!({ "op": "link", "reference": link, "from": local, "to": id }),
    ]
}

fn order(system: &dyn Host, ops: Vec<Value>) -> Result<(), String> {
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(())
}

/// The values of the rendering record for a document with an attached `dms:Rendition`: the fields
/// of the old record, `documentId`, `mediaType`, `hasMd`, and `doclingBacklog = true` when the
/// record belongs to the backlog of docling.
pub fn carried_render_values(view: &Value, id: &str, media: &str) -> Map<String, Value> {
    let mut values = Map::new();
    for f in RENDITION_FIELDS {
        if let Some(v) = attribute(view, RENDITION, f) {
            values.insert(f.into(), v.clone());
        }
    }
    values.entry("mdTries").or_insert(json!(0));
    values.insert("documentId".into(), json!(id));
    values.insert("mediaType".into(), json!(media));
    values.insert("hasMd".into(), json!(has_text(view, TEXT_MD)));
    let backlog = docling_after(|name| values.get(name).filter(|v| !v.is_null())) == Some(Queue::Current);
    if backlog {
        values.insert("doclingBacklog".into(), json!(true));
    }
    values
}

/// Step 1 for one document.
fn render_record(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<(), String> {
    if !has_type(view, RENDITION) {
        return Ok(());
    }
    let r = &mut run.report;
    let mut ops = vec![];
    let media = if is_mail(view) { None } else { record_media_type(view) };
    if run.rendered.contains(id) || !find_record_ids(system, RENDER_RECORD, id)?.is_empty() {
        r.render_existing += 1;
    } else if let Some(m) = media.as_deref().filter(|m| renderable(Some(*m))) {
        let values = carried_render_values(view, id, m);
        if values.get("doclingBacklog") == Some(&json!(true)) {
            r.render_backlog += 1;
        }
        ops.extend(create_record(RENDER_RECORD, LINK_RENDER_RECORD, id, values));
        run.rendered.insert(id.to_string());
        r.render_created += 1;
    } else {
        r.render_without_record += 1;
    }
    if is_frozen(view) {
        r.render_frozen += 1;
    } else {
        ops.push(json!({ "op": "detach", "id": id, "type": RENDITION }));
        r.render_detached += 1;
    }
    order(system, ops)
}

/// The state of the unpacking record for an old `unpackState` (`waiting`, `started`) and whether an
/// old attempt is attached: `waiting` stays, `started` with an attempt gives none, `started`
/// without one (leftover parts after new content) gives `stale`.
pub fn carried_unpack_state(old: Option<&str>, attempt: bool) -> Option<&'static str> {
    match (old, attempt) {
        (Some("waiting"), _) => Some("waiting"),
        (Some("started"), false) => Some("stale"),
        _ => None,
    }
}

/// The values of the unpacking record for a document with an old attempt or state.
pub fn carried_unpack_values(view: &Value, id: &str, state: Option<&str>) -> Map<String, Value> {
    let mut values = Map::new();
    if has_type(view, UNPACK) {
        for f in ATTEMPT_FIELDS {
            if let Some(v) = attribute(view, UNPACK, f) {
                values.insert(f.into(), v.clone());
            }
        }
    }
    for f in ["unpackParts", "unpackBytes", "unpackTries"] {
        values.entry(f).or_insert(json!(0));
    }
    values.insert("documentId".into(), json!(id));
    if let Some(s) = state {
        values.insert("unpackState".into(), json!(s));
    }
    values
}

/// Step 2 for one document: from the query of old attempts (`attempts`) or of old states. A
/// document with an old attempt is handled with its attempt, state included.
fn unpack_record(system: &dyn Host, run: &mut Run, id: &str, view: &Value, attempts: bool) -> Result<(), String> {
    let attempt = has_type(view, UNPACK);
    let old = attribute(view, DOCUMENT, "unpackState").and_then(Value::as_str);
    if (!attempts && attempt) || (!attempt && old.is_none()) {
        return Ok(());
    }
    let state = carried_unpack_state(old, attempt);
    let r = &mut run.report;
    let mut ops = vec![];
    if run.unpacked.contains(id) || !find_record_ids(system, UNPACK_RECORD, id)?.is_empty() {
        r.unpack_existing += 1;
    } else if unpackable(record_media_type(view).as_deref()) || state == Some("stale") {
        ops.extend(create_record(
            UNPACK_RECORD,
            LINK_UNPACK_RECORD,
            id,
            carried_unpack_values(view, id, state),
        ));
        run.unpacked.insert(id.to_string());
        r.unpack_created += 1;
        match state {
            Some("waiting") => r.unpack_waiting += 1,
            Some("stale") => r.unpack_stale += 1,
            _ => {}
        }
    } else {
        r.unpack_without_record += 1;
    }
    if is_frozen(view) {
        r.unpack_frozen += 1;
    } else {
        if attempt {
            ops.push(json!({ "op": "detach", "id": id, "type": UNPACK }));
            r.unpack_detached += 1;
        }
        if old.is_some() {
            ops.push(json!({ "op": "update", "id": id, "types": { DOCUMENT: { "unpackState": null } } }));
            r.unpack_state_ended += 1;
        }
    }
    order(system, ops)
}

/// Step 3 for one document.
fn missing_records(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<(), String> {
    if is_mail(view) || !view.get("content").is_some_and(Value::is_object) {
        return Ok(());
    }
    let Some(media) = record_media_type(view) else {
        return Ok(());
    };
    let mut ops = vec![];
    if renderable(Some(media.as_str())) && !run.rendered.contains(id) && find_record_ids(system, RENDER_RECORD, id)?.is_empty() {
        if !has_text(view, TEXT_MD) {
            ops.extend(new_render_record(id, &media, false));
            run.rendered.insert(id.to_string());
            run.report.missing_render += 1;
        } else if DOCLING_AFTER_TYPES.contains(&media.as_str()) {
            let mut values = Map::new();
            values.insert("documentId".into(), json!(id));
            values.insert("mediaType".into(), json!(media));
            values.insert("hasMd".into(), json!(true));
            values.insert("mdTries".into(), json!(0));
            values.insert("mdNote".into(), json!(NOTE_STAGE_UNKNOWN));
            values.insert("doclingBacklog".into(), json!(true));
            ops.extend(create_record(RENDER_RECORD, LINK_RENDER_RECORD, id, values));
            run.rendered.insert(id.to_string());
            run.report.missing_stage_unknown += 1;
        }
    }
    if unpackable(Some(media.as_str())) && !run.unpacked.contains(id) && find_record_ids(system, UNPACK_RECORD, id)?.is_empty() {
        let state = if waits(system, view)? { Some("waiting") } else { None };
        ops.extend(new_unpack_record(id, state));
        run.unpacked.insert(id.to_string());
        run.report.missing_unpack += 1;
    }
    order(system, ops)
}

/// Step 4 for one document; returns the bytes of `md` and `mdplain` read.
fn mdplain(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<usize, String> {
    if !has_text(view, TEXT_MD) {
        return Ok(0);
    }
    let md = system.text(id, TEXT_MD)?;
    let plain = if has_text(view, TEXT_MDPLAIN) {
        Some(system.text(id, TEXT_MDPLAIN)?)
    } else {
        None
    };
    let current = match &plain {
        Some(t) => Current::Text(t),
        None => Current::Absent,
    };
    // the note of a record only matters for `md` too large to cut
    let record = if md.len() > MAX_MD_BYTES {
        find_records(system, RENDER_RECORD, id)?.into_iter().next().map(|(r, v)| {
            let note = attribute(&v, RENDER_RECORD, "mdNote").and_then(Value::as_str).map(String::from);
            (r, note)
        })
    } else {
        None
    };
    let ops = mdplain_ops(
        id,
        Some(md.as_str()),
        current,
        record.as_ref().map(|(r, n)| (r.as_str(), n.as_deref())),
    );
    run.report.mdplain_checked += 1;
    if !ops.is_empty() {
        run.report.mdplain_written += 1;
        order(system, ops)?;
    }
    Ok(md.len() + plain.as_ref().map_or(0, String::len))
}

/// Step 5 for one binder, from position `at` of its end `documents` (the documents that link it by
/// `concerns`), at most `budget` documents. Returns the objects handled (at least 1, the binder),
/// the position to go on from (`None` when the binder is done), and whether the call ends here
/// because a document named in `skip` was passed over and marked. A document whose link `concerns` is
/// ended leaves the end; the others (frozen ones, objects gone or of another type) stay before the
/// position, so the next call starts after them; so do documents named in `skip`, which are passed
/// over and counted as failed. An error names the object it stems from by the holder of the failed
/// write: the binder for a link at its `items` (a lock on a document does not stop linking to it),
/// the document for its link `concerns`.
fn binder(
    system: &dyn Host,
    run: &mut Run,
    start: &Cursor,
    skip: &mut Vec<Skip>,
    id: &str,
    at: usize,
    budget: usize,
) -> Result<(usize, Option<usize>, bool), BinderFail> {
    let at_binder = |e: String| BinderFail::At(id.to_string(), e);
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Ok((1, None, false)),
        Err(e) => return Err(at_binder(e)),
    };
    if is_frozen(&view) {
        let documents = all_ends(system, id, &view, END_DOCUMENTS).map_err(at_binder)?;
        if !documents.is_empty() {
            run.report.binders_frozen += 1;
            run.report.binders_frozen_links += documents.len() as u64;
        }
        return Ok((1, None, false));
    }
    let page = strings(Some(&system.ends(id, END_DOCUMENTS, at as u32, budget as u32).map_err(at_binder)?));
    if page.is_empty() {
        return Ok((1, None, false));
    }
    let items: HashSet<String> = all_ends(system, id, &view, END_ITEMS).map_err(at_binder)?.into_iter().collect();
    let marked: HashSet<String> = marked_among(system, &page)
        .map_err(at_binder)?
        .into_iter()
        .filter(|i| !run.cleared.contains(i))
        .collect();
    let mut kept = 0;
    for (done, d) in page.iter().enumerate() {
        let at_document = |e: String| BinderFail::At(d.clone(), e);
        let is_marked = marked.contains(d) || run.marked.contains(d);
        if let Some(k) = take_skip(skip, Step::Binders, d) {
            // a mark written ends the call (see `section`); the next call goes on from the
            // position after the document
            let ended = pass_failed(system, run, start, Step::Binders, &k, is_marked).map_err(BinderFail::Done)?;
            kept += 1;
            if ended {
                return Ok((done + 1, Some(at + kept), true));
            }
            continue;
        }
        if is_marked {
            run.report.fail(d);
            kept += 1;
            continue;
        }
        let dv = match system.get(d) {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => {
                kept += 1;
                continue;
            }
            Err(e) => return Err(at_document(e)),
        };
        if !crate::view::is_document(&dv) {
            kept += 1;
            continue;
        }
        // each write in an order of its own, so that a failure names the holder of the link
        let r = &mut run.report;
        if items.contains(d) {
            r.binders_present += 1;
        } else {
            r.binders_linked += 1;
            order(
                system,
                vec![json!({ "op": "link", "reference": LINK_BINDER_ITEMS, "from": id, "to": d })],
            )
            .map_err(at_binder)?;
        }
        let r = &mut run.report;
        if is_frozen(&dv) {
            r.binders_frozen_documents += 1;
            kept += 1;
        } else {
            r.binders_unlinked += 1;
            order(system, vec![json!({ "op": "unlink", "id": d, "end": END_CONCERNS, "target": id })]).map_err(at_document)?;
        }
    }
    let rest = (page.len() >= budget).then_some(at + kept);
    Ok((page.len(), rest, false))
}
