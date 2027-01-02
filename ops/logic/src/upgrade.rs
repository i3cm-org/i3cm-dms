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
//!    an attached `dms:UnpackAttempt` or with `unpackState` gets, since 0.7.0, the types of its
//!    state when it is not frozen (`dms:UnpackLog` for an attempt closed with a result, else
//!    `dms:UnpackPending`), and a frozen one a `dms:UnpackRecord` with the
//!    fields of the old attempt, as before. `unpackState = waiting` stays `waiting`; `started` with an attached
//!    attempt gives no state; `started` without one (leftover parts after new content) gives
//!    `stale`. The old attempt is detached and `unpackState` ended.
//! 3. **Missing records** ([`Step::MissingRecords`]): each document with content whose media type
//!    a tool family handles, without `md` and without a record, gets one as with new content
//!    (`onContent`), frozen documents too; each archive that is not frozen and has no unpacking
//!    state at all (no record, no `dms:UnpackPending`, no `dms:UnpackLog`) gets `dms:UnpackPending`
//!    (since 0.7.0; earlier versions created an unpacking record). A PDF
//!    or image with `md` but without a record gets one with `hasMd = true`, `mdNote = "stage
//!    unknown"` and `doclingBacklog = true`. Other documents with `md` get none. Since
//!    0.8.0-alpha.2 the step's search finds every document with content, with their views and
//!    references in the page, and the step decides per document ([`missing_records`]), asking for
//!    records by `documentId` only where the view leaves the question open: a search for what is
//!    missing finds few documents, and the kernel reads the whole type to find them. So each run
//!    reads every document with content once in this step.
//! 4. **`mdplain`** ([`Step::Mdplain`]): each document with `md` gets `mdplain` cut again and
//!    written where it differs or is missing (also at frozen documents: a derived text).
//!
//!    Between steps 4 and 5 (since 0.8.0-alpha.4, only with the carrier `readers`), the update is
//!    caught up ([`Step::CatchUpChannels`], [`Step::CatchUpSeats`], [`Step::CatchUpReaders`]):
//!    what the update hook passed over in protected rooms, once the protection is lifted. Scan
//!    sources become channels, the holders of the seats renamed in 0.8.0-alpha.5 move to the new
//!    seats (since 0.8.0-alpha.5), and the reader assignments
//!    of earlier versions are converted as the hook converts them (see
//!    [`crate::channel::upgrade_channels`]); answered in `caughtUp` as counts.
//! 5. **Channels** ([`Step::Channels`], since 0.6.0): each document with `source` and without
//!    `channel` that is not frozen gets `channel` set to its source, which is the same object since
//!    the module's lifecycle hook made every scan source a channel. A source that is no channel (a
//!    scan source frozen before 0.6.0, which took no new type) leaves the document as it is; it
//!    counts as unmigratable. Frozen documents are not in the step's search: they keep only
//!    `source`, which already points to their channel.
//! 6. **Rooms** ([`Step::Rooms`], since 0.6.0): each document with `channel` that lies in no
//!    channel's room and is not frozen is placed into its channel's room; the module's filing rule
//!    then holds it there and takes it out of the module room. A channel without a room leaves the
//!    document where it is (counted as `withoutRoom`, not as a failure).
//!
//! 6a. **Moved channels** ([`Step::MovedDocuments`], the step `movedDocuments`, since
//!    0.7.0-alpha.6): each document of a channel that keeps rooms of earlier moves (`formerRooms`,
//!    written by `adoptChannel` when it moved the channel and did not get through its documents in
//!    the same call) loses its own placements in those rooms: it is placed in the channel's room
//!    first where it has no placement of its own there, then taken out (frozen documents too;
//!    `place` and `remove` stay free at a frozen object), and its parts, images and loose objects
//!    at every level leave those rooms in the same order (since 0.7.0-alpha.19; `looseLeft` stays
//!    0). The followers of one document stop with the section's budget; the document then stays
//!    open and a later pass walks them again. A part, a document with a type of another module, a
//!    view without placements and a document with a follower the module cannot move are left
//!    (`skipped`, counted in the first pass) and stay open as well (since 0.7.0-alpha.19; before,
//!    they counted as unmigratable and the old rooms were dropped in step 6b).
//!
//! 6b. **Moved channels done** ([`Step::MovedChannels`], the step `movedChannels`): `formerRooms`
//!    is emptied, unless step 6a left documents open in this pass (then every moved channel keeps
//!    its old rooms and stays open: the rooms of a document left stay known, for a later pass, a
//!    later run or `adoptChannel` with the channel's room). Counted together as `movedChannels`
//!    (`documents`, `skipped`, `looseLeft`, `channels`).
//!
//! 7. **Input hash** (the step `inputSha256`, since 0.6.0-alpha.3, in two parts:
//!    [`Step::InputRenderRecords`], [`Step::InputUnpackRecords`]), before the step `contentHash`
//!    removes what it reads: each rendering and unpacking record without `inputSha256` gets the
//!    hash of the content its work is on. That is the document's deprecated `contentHash`
//!    (`sha256:…`), which earlier versions wrote with the work, where the document has one, else
//!    the current content. Where `contentHash` differs from the current content, the content was
//!    replaced before this version and the records never heard of it: the step does what the
//!    content hook does for new content ([`crate::content::on_content`]: the document marked
//!    `contentPending`, `md` ended, images deleted) and fills the record with `contentHash`, the
//!    content its work is on, so that it is stale and catches up with the next operation on it
//!    (counted as `replaced`). A frozen document's records are filled. The fill is bound to the
//!    record's version. Records whose document is gone or has no hash are
//!    left and counted (`withoutContent`), not as unmigratable.
//! 8. **Content hash** ([`Step::ContentHash`], since 0.6.0-alpha.3): `contentHash` (`sha256:…`)
//!    is removed from documents that are not frozen; duplicates are found by the kernel's
//!    `_content.sha256`. Only the current version changes. A hash of another method is left and
//!    counted (`otherMethod`), not as unmigratable.
//! 9. **New content settled** ([`Step::ContentPending`], since 0.6.0-alpha.5): each document with
//!    the mark `contentPending` is settled as `dms:sweepRecords` does it: records of a kind the
//!    current media type no longer has are deleted (an unpacking record whose archive has parts
//!    is set `stale`), and the mark is emptied once no record is left on earlier content. A
//!    document whose records still wait for a drone writes nothing. Counted as `contentPending`
//!    (`documents`, `removed`, `staled`, `cleared`). Before the step `tasks`, so that a record
//!    removed takes its task along.
//! 10. **Channel faults** ([`Step::ChannelFaults`], since 0.7.0-alpha.1): each channel with the
//!     state `failing` or a fault field of an earlier version (`lastError`, `errorRun`,
//!     `rejectedCases`, ...) gets its fault as `dms:ChannelFault` and its refused items as
//!     `dms:RejectedCases`; the fields are emptied and `failing` becomes `active` (a channel that was
//!     `failing` keeps at least three errors, so its task stays). Counted as `channelFaults`
//!     (`channels`, `faults`, `rejectedCases`, `activated`). Before the step `tasks`.
//! 11. **Tasks** (the step `tasks`, since 0.6.0-alpha.3, in four parts: [`Step::TaskChannels`],
//!     [`Step::TaskRenderRecords`], [`Step::TaskUnpackRecords`], [`Step::TaskMarks`]): each channel
//!     with a fault of three errors or more whose room the module made, each rendering or unpacking record whose work is given
//!     up and each final failure mark gets the task (`tasks:Task`) of its responsible role, or its
//!     subject brought up to date (see [`crate::task`]). Parts of someone else (`foreign`), parts of the module
//!     with a parent, subtasks or a recurrence (`blocked`), writes the carrier may not make
//!     (`denied`) are left and counted. A task of the module closed under an earlier version of
//!     `tasks` is opened again (`updated`). Objects stay in the step's search while they are open; those whose task is in step write nothing.
//!
//! 11a.–11d. run between [`Step::TaskRenderRecords`] and [`Step::TaskUnpackRecords`], after every
//!     step that reads unpacking records; since 0.8.0-alpha.3 [`Step::TaskUnpackRecords`] follows
//!     them, so that only the unpacking records they leave (of frozen documents, or referenced) get
//!     a task (before, records the next steps deleted got one first).
//! 11a. **Archive hashes** ([`Step::ArchiveHashes`], since 0.7.0): each part that is not frozen gets
//!     `archiveSha256`, the hash of the archive's content it belongs to, where the archive's
//!     record tells it (see [`archive_hash`]); `archiveRun` is ended.
//! 11b. **Open runs** ([`Step::OpenRuns`], since 0.7.0): unpacking records of a run that was open,
//!     of an archive that waited, or of leftover parts become `dms:UnpackPending` at the archive
//!     (leftover parts of earlier content deleted first, budgeted); the record goes.
//! 11c. **Unpacking to do** ([`Step::UnpackPending`], since 0.7.0): records not tried yet or failed
//!     become `dms:UnpackPending`; the record goes.
//! 11d. **Unpacking logs** ([`Step::UnpackLogs`], since 0.7.0): records closed with `ok`, `empty` or
//!     `skipped` become `dms:UnpackLog`; the record goes. The free text of a record's note is not
//!     carried over: a known earlier reason (`archive.encrypted`, `archive.limit`) becomes a note's
//!     code, any other note the code `legacy.note`. Records of frozen documents stay in steps
//!     11b to 11d, only read (counted as `frozen` and as unmigratable). Operators pause the unpacking
//!     drones (`paused` at their drone configuration) before the run: the steps delete records a
//!     drone of an earlier version may hold a lock on.
//!
//! Since 0.8.0 the steps for binders (`binders`), for the readers of channels (`readers`) and for
//! the assignments of the deprecated profiles `dms:sourceReader` and `dms:sourceAdmin`
//! (`sourceAssignments`) are gone, and so is the report's count of those assignments: the kernel's
//! folders and rooms with seats took over what they brought over, and a stock of an earlier
//! version runs them under that version before the update. A `next` of an earlier version that
//! names one of them goes on with the next step that remains (see [`Cursor::from_state`]).
//!
//! **Work is found by a search.** Each step queries a named filter of the catalog
//! ([`Step::query`]) that finds what is not brought over yet; an object brought over drops out of
//! it. Only the step for `mdplain` cannot say "differs" in a filter: it finds every document with
//! `md` and compares. A frozen document drops out of steps 1 and 2 once it has its new record.
//!
//! **Repeatable.** Every step checks the target state before it writes as well: a document with a record
//! of its own is passed over, a link in `channel` is not made twice, `mdplain` in step is not
//! written. Running it again from the start writes nothing.
//!
//! **Frozen objects are skipped and counted.** At a frozen document `detach`, `update` and
//! `unlink` at its own ends fail with `object.frozen`, and a failing write takes back the whole
//! order. The steps therefore ask for `frozen` first: the new record is created all the same (it
//! is an object of its own), the old record and `unpackState` stay at the frozen document for
//! good, and no work list reads them.
//!
//! **Budget.** A call handles at most [`DOCUMENTS_PER_SECTION`] objects (documents, records,
//! channels, marks), in the step `missingRecords` [`SCAN_DOCUMENTS_PER_SECTION`], in the steps
//! `channels`, `inputSha256`, `contentHash` and `archiveHashes` [`TIMED_OBJECTS_PER_SECTION`] in
//! pages of [`TIMED_OBJECTS_PER_SECTION`] ([`TIMED_STEPS`]; up to 0.8.0-alpha.2 of
//! [`DOCUMENTS_PER_SECTION`]), in the step for
//! `mdplain` at most [`MDPLAIN_DOCUMENTS_PER_SECTION`]
//! documents and [`MDPLAIN_BYTES_PER_SECTION`] of `md` and `mdplain` (it stops before reading the
//! next document), and never more than the caller's `limit`; and where the host has a clock, a
//! call that has handled an object or read a page ends after [`SECTION_MILLIS`] (in the steps that
//! page on with the time and `missingRecords` after [`PAGING_MILLIS`] of time after their pages
//! arrived, and after [`CALL_MILLIS`] in all, pages included; also when its pages found nothing
//! to do, and before the report reads on). The steps `channels` and `rooms`
//! move a document with its parts and images ([`followers`]): one with more than [`PARTS_ALONE`]
//! goes in a call of its own, one with more than [`MAX_PARTS_PLACED`] is left; the followers' own
//! placements in the module room end in the same order ([`fits`]). They write a page
//! in orders of [`OBJECTS_PER_ORDER`] documents (fewer once their followers reach
//! [`PARTS_ALONE`]; [`flush`]), check the time between them, and read each channel once per call.
//! A [`Cursor`] says where the next call goes on. The object view names the
//! texts of a document but gives neither their size nor a hash, so the step for `mdplain` reads
//! `md` and the stored `mdplain` (each once) to compare.
//!
//! **Options.** `skip` leaves steps out of the run, in every pass; `only` runs steps alone (after
//! `clearFailures` with `retryFailed`), ending with the usual report: a step name or a list, also
//! a group ([`option_steps`]); `skipMdplain` is `skip: "mdplain"`. They are carried in `next`. A
//! run takes a step only with the steps it needs ([`NEEDS`]), and `only` given with `next` names
//! only steps at or after its position. `limit` (1 to [`MAX_LIMIT`]) caps the objects of the call it is
//! given with; it is not carried. `stepOver` with `next` passes the next object of the step (at a
//! step's end: of the steps after it) over
//! (counted as unmigratable; in `movedDocuments` as open) and does nothing else: the way past an
//! object on which the kernel ended a call with `module.timeout`, which takes back the whole call,
//! so the module cannot note the object itself. `limit: 1` finds that object: the call that ends
//! with `module.timeout` started from the position before it. A position written by hand (`next`
//! not taken from an answer) cannot be told from one the module wrote: what it leaves out is not
//! checked against [`NEEDS`]; `skip` is the checked way to leave steps out.
//!
//! **Passes.** A run goes through the steps in passes. When a pass reaches the end of its last
//! step, another one starts if the pass left objects open and made progress (below), and fewer
//! than [`MAX_PASSES`] passes ran; otherwise the run ends with the report. A pass after the first
//! only retries open objects: it runs only the steps that left objects open in the pass before
//! (`steps` and `openSteps` in `next`), so `mdplain` is not read again unless its step left
//! objects open. The objects a pass left open are carried in `next` (`open`: a count and the first
//! [`MAX_FAILED_IDS`]; an object left open in two steps counts twice beyond the listed ids, so the
//! count is an upper bound) and reported at the end with the number of passes.
//!
//! **What cannot be brought over.** Some objects stay in a step's search although the step has
//! nothing to write: a frozen document with an old record or state whose media type gets no new
//! record, a document whose new record exists but is not linked to it (found by `documentId`) and
//! a document whose source is no channel. They are neither open nor marked; the first pass counts
//! them in steps 1 to 3 and 5 (and the others that say so), and the last answer reports them as
//! `unmigratable` (a count and the first [`MAX_FAILED_IDS`]).
//!
//! **A failing write.** The kernel has no savepoints: a write that fails aborts the whole order at
//! its end, also when the module catches the error, and the module cannot ask for locks
//! beforehand. What can be asked first is asked first (frozen objects, above). When a
//! write fails anyway, the call answers `dms.upgrade_object_failed` with the object (`id`, `step`,
//! the kernel's error in `cause`) and a `next` that starts from where the call began and names the
//! object to stop at (`until`). The next call handles again what lies before it (the abort took
//! those writes back), passes the object over, counts it as open in this pass and ends; the call
//! after it goes on after the object.
//!
//! **Locks are no failures.** A lock, a version changed meanwhile or a repeat the kernel asks for
//! ([`PASSING`]) may succeed when tried again: the object stays open, the next pass tries it again,
//! nothing is marked. A lock held through a whole pass that moved nothing else ends the run with
//! the object open; a later run takes it up.
//!
//! **Real failures are marked.** Any other error counts as a failure of the object. The count
//! survives the aborted order in `next` (`failure`: the object, its step, the cause and the count
//! so far, one entry since a call fails on one object at most). The next call writes only the mark
//! (`dms:UpgradeFailure` with `tries`, created or updated) and ends, so that it is written whatever
//! fails next. Below [`MAX_TRIES`] the object is tried again in the next pass, and its mark goes
//! when it comes through in that step; at [`MAX_TRIES`] the mark is final: every step passes the
//! object over, in this run and in later ones, until a run with `retryFailed` deletes the marks
//! ([`Step::ClearFailures`]). When writing the mark fails too, the call answers
//! `dms.upgrade_mark_failed`, and its `next` goes on without it (`unmarked`); the object stays
//! open. A mark that cannot be deleted in a run with `retryFailed` is not marked in turn: it
//! stays, and its id counts as open.
//!
//! **It ends.** Within a pass every successful call moves the position on, and a failed call is
//! followed by one that stops before the failing object or an earlier one, so a pass ends. A new
//! pass needs progress in the pass before: an order of a step that wrote (each such write happens
//! once for an object: it brings it over), or a mark below the final count (which raises the count
//! of an object). Writing `mdplain` is no progress: a text that does not read back as written would
//! be written in every pass. An object a failed call was bound to
//! stop at but that the redo never reached (deleted meanwhile, or no longer found) is forgotten at
//! the end of the pass. And whatever happens, the run ends after [`MAX_PASSES`] passes.
//!
//! **The report.** The last answer of a run lists the objects marked for good and what the last
//! pass left open. A last step ([`Step::Report`]) counts the final marks; it only reads, in a call
//! of its own after the call that handled the last objects (a slow report never takes that call's
//! work back with it), at most [`MARKS_PER_REPORT_CALL`] marks per call, with the count carried in
//! `next`. The kernel offers no count query.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::archives::{ARCHIVE_SHA, attach_pending, has_failure, is_pending, log_sha, part_sha, pending_for, pending_sha, update_pending};
use crate::docling::{DOCLING_AFTER_TYPES, Queue, docling_after};
use crate::mdplain::{Current, MAX_MD_BYTES, Plain, cut, mdplain_ops};
use crate::records::{find_record_ids, find_records, new_render_record, record_media_type, render_ref, renderable, unpack_ref, unpackable};
use crate::task;
use crate::view::{attribute, has_text, has_type, is_frozen, is_mail, listed};
use crate::{
    CHANNEL, DOCUMENT, END_CHANNEL, END_SOURCE, Host, LINK_CHANNEL, LINK_RENDER_RECORD, LINK_UNPACK_RECORD, RENDER_RECORD, RENDITION,
    TEXT_MD, TEXT_MDPLAIN, UNPACK, UNPACK_LOG, UNPACK_RECORD, UPGRADE_FAILURE, WORK_ROOM, bad_param, error, is_clerk_in, is_not_found,
    module_room,
};

/// Objects handled per section.
pub const DOCUMENTS_PER_SECTION: usize = 50;

/// Documents read per section in the step `missingRecords`, which goes through every document
/// with content (most of them need nothing and write nothing); the time budget ends it earlier.
pub const SCAN_DOCUMENTS_PER_SECTION: usize = 500;

/// A document with more parts and images than this is not moved by the steps `channels` and
/// `rooms` (the kernel moves them along, outside the module's clock): it is left and counted
/// (`channels.tooManyParts`, `rooms.tooManyParts`, and as unmigratable); `adoptChannel` or a
/// clerk's `file` moves it. See [`followers`] for how they are counted.
pub const MAX_PARTS_PLACED: u64 = 250;

/// A document with more parts and images than this is moved by the steps `channels` and `rooms`
/// in a call of its own; an order of these steps carries at most this many of them (below).
pub const PARTS_ALONE: u64 = 100;

/// Documents per order in the steps `channels` and `rooms`: the call writes a page in orders of
/// this many (fewer once their parts and images reach [`PARTS_ALONE`]), and checks its time
/// between them.
pub const OBJECTS_PER_ORDER: usize = 25;

/// Objects per call in the steps that write little per object and go on page after page of
/// [`DOCUMENTS_PER_SECTION`] until the time budget is used ([`TIMED_STEPS`]).
pub const TIMED_OBJECTS_PER_SECTION: usize = 500;

/// The steps whose calls go on page after page until their time is used, up to
/// [`TIMED_OBJECTS_PER_SECTION`] objects: each object takes a few reads and one small write.
pub const TIMED_STEPS: [Step; 5] = [
    Step::Channels,
    Step::InputRenderRecords,
    Step::InputUnpackRecords,
    Step::ContentHash,
    Step::ArchiveHashes,
];

/// The most objects a caller may ask a call to handle (`limit`).
pub const MAX_LIMIT: usize = DOCUMENTS_PER_SECTION;

/// Texts read per section in the other steps, in bytes (8 MiB); a section handles at least one
/// document.
pub const MD_BYTES_PER_SECTION: usize = 8 * 1024 * 1024;

/// Ids listed in `failedIds` of one answer; `failed` counts them all.
pub const MAX_FAILED_IDS: usize = 50;

/// Documents handled per section in the step for `mdplain`, which reads two texts per document.
pub const MDPLAIN_DOCUMENTS_PER_SECTION: usize = 10;

/// `md` and `mdplain` read per section in the step for `mdplain`, in bytes (2 MiB).
pub const MDPLAIN_BYTES_PER_SECTION: usize = 2 * 1024 * 1024;

/// Wall time of a section, in milliseconds, where the host has a clock: a section that has handled
/// at least one object ends with `more` once this much time has passed.
pub const SECTION_MILLIS: u64 = 4000;

/// Wall time of a section in the steps that page on with the time ([`TIMED_STEPS`] and
/// `missingRecords`), in milliseconds: less than [`SECTION_MILLIS`], as a call may overshoot by the
/// object in hand, and the kernel's own work on the order (the filing rule after `channels`) comes
/// after the module's clock.
pub const PAGING_MILLIS: u64 = 3000;

/// Wall time a call of the steps that page on with the time may take in all, page reads included,
/// in milliseconds: no write starts after it, and no further page is read when the last one would
/// take it past this. [`PAGING_MILLIS`] counts the time after the pages arrived (since
/// 0.8.0-alpha.3): on a large stock a page of a step's search alone may take 3 s, which used to
/// leave a call a handful of objects.
pub const CALL_MILLIS: u64 = 6500;

/// The span, in milliseconds, that the module's reading and writing of a call of a paging step
/// share with the kernel's work after the module returns, within the kernel's deadline of 10 s for
/// the call: the filing rule places each linked document (and the kernel its parts and images),
/// and the transaction hooks (`checkArchives`) run over the order. The write window is
/// `min(PAGING_MILLIS, (AFTER_WORK_SPAN - read time) / 2)`: the slower the pages were to read,
/// the shorter the writes, so that about as much time as the writes took is left for the kernel's
/// work on them. With a search of 3 s: writes up to 2.5 s, the module returns at about 5.5 s, and
/// some 4.5 s remain for the kernel.
pub const AFTER_WORK_SPAN: u64 = 8000;

/// The shortest write window of a paging step, in milliseconds, however slow its pages were.
pub const MIN_WRITE_MILLIS: u64 = 500;

/// Movements (a document placed or linked, and each part or image moved along) the steps
/// `channels` and `rooms` start per call: the kernel carries them out after the module returns,
/// beside the filing rule. A document whose followers would pass it waits for the next call (one
/// alone always goes, up to [`MAX_PARTS_PLACED`]).
pub const MOVES_PER_CALL: u64 = 500;

/// Documents the step `channels` links per call once its search took [`SLOW_READ_MILLIS`] or more:
/// each link starts the filing rule after the module returns.
pub const LINKS_PER_SLOW_CALL: u64 = 75;

/// The read time from which a call of `channels` counts as slow ([`LINKS_PER_SLOW_CALL`]).
pub const SLOW_READ_MILLIS: u64 = 2000;

/// Failure marks read per call in the step that reports them ([`Step::Report`]).
pub const MARKS_PER_REPORT_CALL: usize = 1000;

/// Failure marks read per query.
const FAILURES_PER_PAGE: usize = 500;

/// The most passes of a run: at the end of this pass the run ends and reports what is still open,
/// whatever the pass moved over.
pub const MAX_PASSES: u32 = 10;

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

/// The steps of earlier versions that are gone since 0.8.0, each with the step that followed it:
/// binders, the readers of channels and the assignments of the deprecated profiles.
pub const REMOVED_STEPS: [(&str, Step); 3] = [
    ("binders", Step::Channels),
    ("readers", Step::Rooms),
    ("sourceAssignments", Step::Rooms),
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
    CatchUpChannels,
    CatchUpSeats,
    CatchUpReaders,
    Channels,
    Rooms,
    MovedDocuments,
    MovedChannels,
    InputRenderRecords,
    InputUnpackRecords,
    ContentHash,
    ContentPending,
    ChannelFaults,
    TaskChannels,
    TaskRenderRecords,
    ArchiveHashes,
    OpenRuns,
    UnpackPending,
    UnpackLogs,
    TaskUnpackRecords,
    TaskMarks,
    Report,
}

impl Step {
    pub const ALL: [Step; 27] = [
        Step::ClearFailures,
        Step::RenderRecords,
        Step::UnpackAttempts,
        Step::UnpackStates,
        Step::MissingRecords,
        Step::Mdplain,
        Step::CatchUpChannels,
        Step::CatchUpSeats,
        Step::CatchUpReaders,
        Step::Channels,
        Step::Rooms,
        Step::MovedDocuments,
        Step::MovedChannels,
        Step::InputRenderRecords,
        Step::InputUnpackRecords,
        Step::ContentHash,
        Step::ContentPending,
        Step::ChannelFaults,
        Step::TaskChannels,
        Step::TaskRenderRecords,
        Step::ArchiveHashes,
        Step::OpenRuns,
        Step::UnpackPending,
        Step::UnpackLogs,
        Step::TaskUnpackRecords,
        Step::TaskMarks,
        Step::Report,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Step::ClearFailures => "clearFailures",
            Step::RenderRecords => "renderRecords",
            Step::UnpackAttempts => "unpackAttempts",
            Step::UnpackStates => "unpackStates",
            Step::MissingRecords => "missingRecords",
            Step::ArchiveHashes => "archiveHashes",
            Step::OpenRuns => "openRuns",
            Step::UnpackPending => "unpackPending",
            Step::UnpackLogs => "unpackLogs",
            Step::Mdplain => "mdplain",
            Step::CatchUpChannels => "catchUpChannels",
            Step::CatchUpSeats => "catchUpSeats",
            Step::CatchUpReaders => "catchUpReaders",
            Step::Channels => "channels",
            Step::Rooms => "rooms",
            Step::MovedDocuments => "movedDocuments",
            Step::MovedChannels => "movedChannels",
            Step::ContentHash => "contentHash",
            Step::ContentPending => "contentPending",
            Step::ChannelFaults => "channelFaults",
            Step::InputRenderRecords => "inputRenderRecords",
            Step::InputUnpackRecords => "inputUnpackRecords",
            Step::TaskChannels => "taskChannels",
            Step::TaskRenderRecords => "taskRenderRecords",
            Step::TaskUnpackRecords => "taskUnpackRecords",
            Step::TaskMarks => "taskMarks",
            Step::Report => "report",
        }
    }

    pub fn from_name(name: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.name() == name)
    }

    /// For the name of a step of an earlier version that is gone ([`REMOVED_STEPS`]): the step
    /// that followed it, where a position at it goes on.
    pub fn after_removed(name: &str) -> Option<Step> {
        REMOVED_STEPS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
    }

    /// The step after this one.
    pub fn next(self) -> Option<Step> {
        let i = Step::ALL.iter().position(|s| *s == self)?;
        Step::ALL.get(i + 1).copied()
    }

    /// The objects the step goes through: their type and a named filter of the catalog that finds
    /// what is not brought over yet (a query may follow reference ends only through a named filter
    /// alone). Objects brought over drop out; the step for `mdplain` finds every document with `md`
    /// and compares.
    pub fn query(self) -> (&'static str, Option<&'static str>) {
        match self {
            Step::ClearFailures | Step::Report => (UPGRADE_FAILURE, None),
            Step::RenderRecords => (DOCUMENT, Some("@dms:upgradeRendition")),
            Step::UnpackAttempts => (DOCUMENT, Some("@dms:upgradeUnpackAttempt")),
            Step::UnpackStates => (DOCUMENT, Some("@dms:upgradeUnpackState")),
            Step::MissingRecords => (DOCUMENT, Some("@dms:upgradeMissingRecord")),
            Step::ArchiveHashes => (DOCUMENT, Some("@dms:upgradeArchiveHashes")),
            Step::OpenRuns => (UNPACK_RECORD, Some("@dms:upgradeOpenRuns")),
            Step::UnpackPending => (UNPACK_RECORD, Some("@dms:upgradeUnpackPending")),
            Step::UnpackLogs => (UNPACK_RECORD, Some("@dms:upgradeUnpackLogs")),
            Step::Mdplain => (DOCUMENT, Some("@dms:upgradeMdplain")),
            // every scan source: the step passes over those that are channels
            Step::CatchUpChannels => (crate::SCAN_SOURCE, None),
            Step::CatchUpSeats => (CHANNEL, None),
            // the reader assignments of earlier versions, read as the carrier `readers`
            Step::CatchUpReaders => (crate::seats::ASSIGNMENT, Some(crate::seats::WHERE_READER_ASSIGNMENTS)),
            Step::Channels => (DOCUMENT, Some("@dms:upgradeChannel")),
            Step::Rooms => (DOCUMENT, Some("@dms:upgradeRoom")),
            Step::MovedDocuments => (DOCUMENT, Some("@dms:upgradeMovedDocuments")),
            Step::MovedChannels => (CHANNEL, Some("@dms:upgradeMovedChannels")),
            Step::ContentHash => (DOCUMENT, Some("@dms:upgradeContentHash")),
            Step::ContentPending => (DOCUMENT, Some("@dms:upgradeContentPending")),
            Step::ChannelFaults => (CHANNEL, Some("@dms:upgradeChannelFaults")),
            Step::InputRenderRecords => (RENDER_RECORD, Some("@dms:upgradeInputRender")),
            Step::InputUnpackRecords => (UNPACK_RECORD, Some("@dms:upgradeInputUnpack")),
            Step::TaskChannels => (CHANNEL, Some("@dms:upgradeTaskChannels")),
            Step::TaskRenderRecords => (RENDER_RECORD, Some("@dms:upgradeTaskRenderRecords")),
            Step::TaskUnpackRecords => (UNPACK_RECORD, Some("@dms:upgradeTaskUnpackRecords")),
            Step::TaskMarks => (UPGRADE_FAILURE, Some("@dms:upgradeTaskMarks")),
        }
    }
}

/// Where a call goes on: the step and the last object handled in it (objects come ordered by id);
/// the pass (`pass`, from 1), whether it moved anything over so far (`progress`) and the objects it left
/// open (`open`); after a failed call the object to stop at (`until`) and, for a real failure, the
/// mark to write first (`failure`); in the step that reports the marks, what the calls before
/// counted (`tally`). A pass after the first runs only the steps that left objects open in the pass
/// before (`steps`; `None`: every step); `open_steps` are the steps that left objects open in this
/// pass so far. `unmigratable`: objects the first pass found in steps 1 to 3 that the step cannot
/// bring over (see [`Cursor::unmigratable`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub step: Step,
    pub after: Option<String>,
    pub pass: u32,
    pub progress: bool,
    pub open: Tally,
    pub until: Option<Until>,
    pub failure: Option<Failure>,
    pub tally: Option<Tally>,
    pub steps: Option<Vec<Step>>,
    pub open_steps: Vec<Step>,
    /// Whether the call has the carrier `readers` (not part of `next`: each call says it; true
    /// unless the call says otherwise, as the module's component always has it): the steps that
    /// catch up the update ([`Step::CatchUpChannels`], [`Step::CatchUpReaders`]) run only then.
    pub readers: bool,
    pub unmigratable: Tally,
    /// The steps the run leaves out, in every pass (`skip`; `skipMdplain` is `skip: ["mdplain"]`).
    pub skip: Vec<Step>,
    /// The steps the run is of alone (`only`; empty: every step).
    pub only: Vec<Step>,
    /// The run gives the channel rooms the update hook left without their kind that kind now
    /// (`roomKindLater`, for a kernel with the feature `room-kind-later`; since 0.8.0-alpha.7).
    pub kind_later: bool,
}

/// The object a failed call failed on: the next call handles again what lies before it (the
/// kernel took back the failed call's writes), passes it over, counts it as open in this pass and
/// ends there; the call after it goes on after the object. `unmarked`: its real failure could not
/// be marked; `marked`: its real failure was counted at its mark below the final count, which is
/// progress of the pass; `is_final`: its mark is final now, so it counts as failed, not as open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Until {
    pub pass: u32,
    pub step: Step,
    pub id: String,
    pub marked: bool,
    pub unmarked: bool,
    pub is_final: bool,
}

/// A real failure of an object (not a lock or a version conflict) to mark first: the step, the
/// kernel's `error_id` and the number of real failures of the object so far, this one included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub step: Step,
    pub id: String,
    pub cause: String,
    pub tries: u64,
}

/// A count of objects with the first [`MAX_FAILED_IDS`] of them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tally {
    pub count: u64,
    pub ids: Vec<String>,
}

impl Tally {
    /// Counts `id`: once as long as the list is not full, beyond it each time (an object counted
    /// in two steps of a pass then counts twice), so `count` is an upper bound.
    pub fn add(&mut self, id: &str) {
        if self.ids.iter().any(|i| i == id) {
            return;
        }
        self.count += 1;
        if self.ids.len() < MAX_FAILED_IDS {
            self.ids.push(id.to_string());
        }
    }

    fn to_json(&self) -> Value {
        json!({ "count": self.count, "ids": self.ids })
    }

    fn from_json(v: &Value) -> Option<Tally> {
        let o = v.as_object()?;
        if o.keys().any(|k| k != "count" && k != "ids") {
            return None;
        }
        let ids = o.get("ids")?.as_array()?;
        if ids.len() > MAX_FAILED_IDS {
            return None;
        }
        Some(Tally {
            count: o.get("count")?.as_u64()?,
            ids: ids.iter().map(|i| i.as_str().map(String::from)).collect::<Option<Vec<_>>>()?,
        })
    }
}

/// The keys a position may have; anything else is refused, and so is `skip` of 0.5.1 (a list of
/// objects to stop at, not of steps).
/// `binder` and `at` (the position within a binder) and `deprecated` (the count of the
/// assignments of the deprecated profiles) are accepted from earlier versions and passed over.
const CURSOR_KEYS: [&str; 19] = [
    "step",
    "after",
    "binder",
    "at",
    "pass",
    "progress",
    "open",
    "until",
    "failure",
    "tally",
    "steps",
    "openSteps",
    "unmigratable",
    "skipMdplain",
    "skip",
    "only",
    "deprecated",
    "unpackTasksLast",
    "roomKindLater",
];

/// Step names as JSON.
fn step_names(steps: &[Step]) -> Value {
    json!(steps.iter().map(|s| s.name()).collect::<Vec<_>>())
}

/// Steps from their names, each once, without [`Step::Report`]; `None` for anything else. A step
/// of an earlier version that is gone ([`REMOVED_STEPS`]) leaves the list.
fn steps_of(v: &Value) -> Option<Vec<Step>> {
    let mut out: Vec<Step> = vec![];
    for n in v.as_array()? {
        let n = n.as_str()?;
        if Step::after_removed(n).is_some() {
            continue;
        }
        let s = Step::from_name(n)?;
        if s == Step::Report || out.contains(&s) {
            return None;
        }
        out.push(s);
    }
    Some(out)
}

impl Cursor {
    /// The start of a run: the first pass at the first step that brings the stock over. A run
    /// with `retryFailed` starts at [`Step::ClearFailures`] instead.
    pub fn first() -> Cursor {
        Cursor::start(Step::RenderRecords)
    }

    pub fn start(step: Step) -> Cursor {
        Cursor {
            step,
            after: None,
            pass: 1,
            progress: false,
            open: Tally::default(),
            until: None,
            failure: None,
            tally: None,
            steps: None,
            open_steps: vec![],
            unmigratable: Tally::default(),
            skip: vec![],
            only: vec![],
            readers: true,
            kind_later: false,
        }
    }

    /// The start of a run with its options: `retryFailed` (deleting the marks first), `skip`
    /// (`skipMdplain`) and `only`.
    pub fn begin(retry_failed: bool, skip: Vec<Step>, only: Vec<Step>) -> Cursor {
        let mut c = Cursor {
            skip,
            only,
            ..Cursor::start(Step::ClearFailures)
        };
        if !retry_failed {
            c.step = c.next_step().unwrap_or(Step::Report);
        }
        c
    }

    /// Whether this pass runs `step` (the report always runs): not a step the run leaves out, and
    /// in a pass after the first one of its steps.
    fn runs(&self, step: Step) -> bool {
        step == Step::Report || (self.takes(step) && self.steps.as_ref().is_none_or(|s| s.contains(&step)))
    }

    /// Whether the run's options take `step` at all (`skip`, `only`); deleting the marks
    /// (`retryFailed`) and the report always run.
    fn takes(&self, step: Step) -> bool {
        if step == Step::ClearFailures || step == Step::Report {
            return true;
        }
        if matches!(step, Step::CatchUpChannels | Step::CatchUpSeats | Step::CatchUpReaders) && !self.readers {
            return false;
        }
        (self.only.is_empty() || self.only.contains(&step)) && !self.skip.contains(&step)
    }

    /// The steps of the next pass: those that left objects open in this one and the run takes.
    fn next_steps(&self) -> Vec<Step> {
        Step::ALL
            .into_iter()
            .filter(|s| self.open_steps.contains(s) && self.takes(*s))
            .collect()
    }

    /// The step after this one in this pass.
    fn next_step(&self) -> Option<Step> {
        let mut s = self.step.next();
        while let Some(x) = s {
            if self.runs(x) {
                return Some(x);
            }
            s = x.next();
        }
        None
    }

    /// The start of the next pass: only the steps that left objects open in this one, in their
    /// order; the object a failed call stops at is kept only when it lies in a later pass (a call
    /// may cross into the next pass before it fails). An object this pass was bound to stop at but
    /// never reached (deleted, or no longer found) is forgotten here.
    fn next_pass(&self) -> Cursor {
        let steps = self.next_steps();
        let pass = self.pass;
        Cursor {
            pass: pass + 1,
            steps: Some(steps.clone()),
            until: self.until.clone().filter(|u| u.pass > pass),
            unmigratable: self.unmigratable.clone(),
            skip: self.skip.clone(),
            only: self.only.clone(),
            readers: self.readers,
            kind_later: self.kind_later,
            ..Cursor::start(steps[0])
        }
    }

    /// As a JSON object `{"step", "after", "pass", "progress"?, "open"?,
    /// "until"?: {"step", "id", "unmarked"?}, "failure"?: {"step", "id", "cause"?, "tries"},
    /// "tally"?}`: `next` of the answer.
    pub fn to_state(&self) -> Value {
        let mut v = json!({ "step": self.step.name(), "after": self.after, "pass": self.pass });
        if self.progress {
            v["progress"] = json!(true);
        }
        if self.open.count > 0 {
            v["open"] = self.open.to_json();
        }
        if let Some(u) = &self.until {
            v["until"] = json!({ "pass": u.pass, "step": u.step.name(), "id": u.id });
            if u.marked {
                v["until"]["marked"] = json!(true);
            }
            if u.unmarked {
                v["until"]["unmarked"] = json!(true);
            }
            if u.is_final {
                v["until"]["final"] = json!(true);
            }
        }
        if let Some(f) = &self.failure {
            v["failure"] = json!({ "step": f.step.name(), "id": f.id, "tries": f.tries });
            if !f.cause.is_empty() {
                v["failure"]["cause"] = json!(f.cause);
            }
        }
        if let Some(t) = &self.tally {
            v["tally"] = t.to_json();
        }
        if let Some(st) = &self.steps {
            v["steps"] = step_names(st);
        }
        // since 0.8.0-alpha.3 `taskUnpackRecords` follows `unpackLogs`: a position there says so,
        // so that one of an earlier version (before `archiveHashes`) is told apart
        if self.step == Step::TaskUnpackRecords {
            v["unpackTasksLast"] = json!(true);
        }
        if !self.open_steps.is_empty() {
            v["openSteps"] = step_names(&self.open_steps);
        }
        if self.unmigratable.count > 0 {
            v["unmigratable"] = self.unmigratable.to_json();
        }
        // `skipMdplain` as before for the step for `mdplain`, `skip` for the others
        if self.skip.contains(&Step::Mdplain) {
            v["skipMdplain"] = json!(true);
        }
        let others: Vec<Step> = self.skip.iter().copied().filter(|s| *s != Step::Mdplain).collect();
        if !others.is_empty() {
            v["skip"] = step_names(&others);
        }
        match self.only.as_slice() {
            [] => {}
            [one] => v["only"] = json!(one.name()),
            many => v["only"] = step_names(many),
        }
        if self.kind_later {
            v["roomKindLater"] = json!(true);
        }
        v
    }

    /// The start of step `next` in the same pass, still bound to stop at the object of a failed
    /// call; the report keeps only the pass, what it left open and what cannot be brought over.
    fn advance(&self, next: Step) -> Cursor {
        let report = next == Step::Report;
        Cursor {
            pass: self.pass,
            progress: self.progress && !report,
            open: self.open.clone(),
            until: self.until.clone().filter(|_| !report),
            steps: self.steps.clone().filter(|_| !report),
            open_steps: if report { vec![] } else { self.open_steps.clone() },
            unmigratable: self.unmigratable.clone(),
            skip: self.skip.clone(),
            only: self.only.clone(),
            readers: self.readers,
            kind_later: self.kind_later,
            ..Cursor::start(next)
        }
    }

    /// From [`Cursor::to_state`]; `None` for anything else. A position of an earlier version at a
    /// step that is gone since 0.8.0 ([`REMOVED_STEPS`]) goes on at the start of the step that
    /// followed it, or of the next step after it that the pass runs (the report when none is left);
    /// an object to stop at or a failure to mark in such a step is dropped, and so is such a step
    /// in the lists `steps` and `openSteps`.
    pub fn from_state(state: &Value) -> Option<Cursor> {
        let o = state.as_object()?;
        if o.keys().any(|k| !CURSOR_KEYS.contains(&k.as_str())) {
            return None;
        }
        let name = o.get("step")?.as_str()?;
        let removed = Step::after_removed(name);
        let step = match removed {
            Some(s) => s,
            None => Step::from_name(name)?,
        };
        let after = match o.get("after") {
            None | Some(Value::Null) => None,
            Some(a) => Some(a.as_str()?.to_string()),
        };
        // the last object of a step that is gone says nothing about the step that followed it
        let after = after.filter(|_| removed.is_none());
        // the position within a binder (step `binders`, gone): checked and passed over
        match (o.get("binder"), o.get("at")) {
            (None | Some(Value::Null), None | Some(Value::Null)) => {}
            (Some(b), Some(at)) if name == "binders" => {
                b.as_str()?;
                at.as_u64()?;
            }
            _ => return None,
        }
        let pass = u32::try_from(o.get("pass")?.as_u64()?).ok().filter(|p| *p >= 1)?;
        let progress = match o.get("progress") {
            None => false,
            Some(p) => p.as_bool()?,
        };
        let open = match o.get("open") {
            None => Tally::default(),
            Some(t) => Tally::from_json(t)?,
        };
        let until = match o.get("until") {
            None => None,
            Some(u) => {
                let u = u.as_object()?;
                if u.keys()
                    .any(|k| !["pass", "step", "id", "marked", "unmarked", "final"].contains(&k.as_str()))
                {
                    return None;
                }
                let flag = |k: &str| match u.get(k) {
                    None => Some(false),
                    Some(x) => x.as_bool(),
                };
                let until = Until {
                    pass: u32::try_from(u.get("pass")?.as_u64()?).ok().filter(|p| *p >= pass)?,
                    step: Step::ClearFailures,
                    id: u.get("id")?.as_str()?.to_string(),
                    marked: flag("marked")?,
                    unmarked: flag("unmarked")?,
                    is_final: flag("final")?,
                };
                let name = u.get("step")?.as_str()?;
                match Step::from_name(name) {
                    Some(step) => Some(Until { step, ..until }),
                    // an object of a step that is gone is not stopped at
                    None if Step::after_removed(name).is_some() => None,
                    None => return None,
                }
            }
        };
        let failure = match o.get("failure") {
            None => None,
            Some(f) => {
                let f = f.as_object()?;
                if f.keys().any(|k| !["step", "id", "cause", "tries"].contains(&k.as_str())) {
                    return None;
                }
                let failure = Failure {
                    step: Step::ClearFailures,
                    id: f.get("id")?.as_str()?.to_string(),
                    cause: match f.get("cause") {
                        None => String::new(),
                        Some(c) => c.as_str()?.to_string(),
                    },
                    tries: f.get("tries")?.as_u64().filter(|t| (1..=MAX_TRIES).contains(t))?,
                };
                let name = f.get("step")?.as_str()?;
                match Step::from_name(name) {
                    Some(step) => Some(Failure { step, ..failure }),
                    // the failure of an object in a step that is gone is not marked
                    None if Step::after_removed(name).is_some() => None,
                    None => return None,
                }
            }
        };
        // a failure always comes with the object to stop at
        if failure.as_ref().is_some_and(|f| until.as_ref().is_none_or(|u| u.id != f.id)) {
            return None;
        }
        let tally = match o.get("tally") {
            None => None,
            Some(t) if step == Step::Report => Some(Tally::from_json(t)?),
            Some(_) => return None,
        };
        // only a pass after the first names its steps, and its step is one of them (a step that
        // is gone left the list: the pass goes on with what is left, below)
        let steps = match o.get("steps") {
            None => None,
            Some(v) if pass >= 2 && step != Step::Report => {
                Some(steps_of(v)?).filter(|s| removed.is_some() || (!s.is_empty() && s.contains(&step)))
            }
            Some(_) => return None,
        };
        if pass >= 2 && step != Step::Report && steps.is_none() {
            return None;
        }
        let open_steps = match o.get("openSteps") {
            None => vec![],
            Some(v) => steps_of(v)?,
        };
        let unmigratable = match o.get("unmigratable") {
            None => Tally::default(),
            Some(t) => Tally::from_json(t)?,
        };
        let skip_mdplain = match o.get("skipMdplain") {
            None => false,
            Some(b) => b.as_bool()?,
        };
        let mut skip = match o.get("skip") {
            None => vec![],
            Some(v) => option_steps(v)?,
        };
        if skip_mdplain && !skip.contains(&Step::Mdplain) {
            skip.insert(0, Step::Mdplain);
        }
        let only = match o.get("only") {
            None => vec![],
            Some(v) => option_steps(v)?,
        };
        // no step both left out and run alone, and the step is one the run takes (below)
        if only.iter().any(|s| skip.contains(s)) {
            return None;
        }
        let kind_later = match o.get("roomKindLater") {
            None => false,
            Some(b) => b.as_bool()?,
        };
        // the count of the assignments of the deprecated profiles (gone): passed over
        match o.get("deprecated") {
            None => {}
            Some(d) if step == Step::Report && d.is_object() => {}
            Some(_) => return None,
        }
        let mut c = Cursor {
            step,
            after,
            pass,
            progress,
            open,
            until,
            failure,
            tally,
            steps,
            open_steps,
            unmigratable,
            skip,
            only,
            readers: true,
            kind_later,
        };
        // a position of 0.8.0-alpha.2 or earlier at `taskUnpackRecords` lies before `archiveHashes`,
        // `openRuns`, `unpackPending` and `unpackLogs`, which follow it since 0.8.0-alpha.3: the run
        // goes on at the start of `archiveHashes` (or the next step after it the pass runs), so
        // that none of them is passed over; `taskUnpackRecords` comes after them
        match o.get("unpackTasksLast") {
            None if c.step == Step::TaskUnpackRecords && removed.is_none() => {
                c.step = Step::ArchiveHashes;
                c.after = None;
                if !c.runs(c.step) {
                    let failure = c.failure.take();
                    let next = c.next_step().unwrap_or(Step::Report);
                    c = c.advance(next);
                    c.failure = failure.filter(|f| c.until.as_ref().is_some_and(|u| u.id == f.id));
                }
                return Some(c);
            }
            None => {}
            Some(Value::Bool(true)) if c.step == Step::TaskUnpackRecords => {}
            Some(_) => return None,
        }
        if removed.is_some() {
            // a pass left without steps goes to the report; a step the pass does not run to the
            // next one it runs, with the mark of a real failure still to write while the object
            // to stop at goes along
            if c.steps.as_ref().is_some_and(Vec::is_empty) {
                c.steps = None;
                return Some(c.advance(Step::Report));
            }
            if !c.runs(c.step) {
                let failure = c.failure.take();
                let next = c.next_step().unwrap_or(Step::Report);
                c = c.advance(next);
                c.failure = failure.filter(|f| c.until.as_ref().is_some_and(|u| u.id == f.id));
            }
            return Some(c);
        }
        c.runs(c.step).then_some(c)
    }
}

/// `skip` (`skipMdplain`) or `only` given together with `next` (a run of an earlier version
/// paused, for example): added to what `next` carries (`only` replaces it). Where the run does not
/// take the step of `next`, it goes on at the start of the next step it takes.
fn with_options(mut c: Cursor, skip: Vec<Step>, only: Vec<Step>) -> Result<Cursor, String> {
    for s in skip {
        if !c.skip.contains(&s) {
            c.skip.push(s);
        }
    }
    if !only.is_empty() {
        c.only = only;
    }
    if c.only.iter().any(|s| c.skip.contains(s)) {
        return Err(both_options());
    }
    // the steps of this pass and those that left objects open, as far as the run takes them; a
    // pass left without steps goes to the report
    let takes = |s: &Step| c.takes(*s);
    let open_steps: Vec<Step> = c.open_steps.iter().copied().filter(takes).collect();
    let steps: Option<Vec<Step>> = c.steps.as_ref().map(|st| st.iter().copied().filter(takes).collect());
    c.open_steps = open_steps;
    let empty = steps.as_ref().is_some_and(Vec::is_empty);
    c.steps = steps;
    if empty {
        c.steps = None;
        return Ok(c.advance(Step::Report));
    }
    if !c.runs(c.step) {
        // the mark of a real failure still to write goes along while the object to stop at does
        let failure = c.failure.take();
        let next = c.next_step().unwrap_or(Step::Report);
        c = c.advance(next);
        c.failure = failure.filter(|f| c.until.as_ref().is_some_and(|u| u.id == f.id));
    }
    Ok(c)
}

/// The place of a step in the run.
fn step_index(step: Step) -> usize {
    Step::ALL.iter().position(|s| *s == step).unwrap_or(0)
}

/// Steps that a run may take only together with others: each step with those that must run before
/// it in the same run, as the step reads what they leave or keeps what they would lose.
/// `movedChannels` empties `formerRooms`, which `movedDocuments` needs to bring documents out of
/// the old rooms; `contentHash` removes the deprecated `contentHash`, which `inputSha256` reads;
/// `archiveHashes` reads the content an unpacking record's work is on from its `inputSha256`,
/// which `inputSha256` fills; `openRuns`, `unpackPending` and `unpackLogs` delete the unpacking
/// records `archiveHashes` reads.
pub const NEEDS: [(Step, &[Step]); 7] = [
    (Step::MovedChannels, &[Step::MovedDocuments]),
    // a source reader at the room of a scan source becomes a reader of the whole room unless the
    // scan source is a channel by then
    (Step::CatchUpReaders, &[Step::CatchUpChannels]),
    (Step::ContentHash, &[Step::InputRenderRecords, Step::InputUnpackRecords]),
    (Step::ArchiveHashes, &[Step::InputRenderRecords, Step::InputUnpackRecords]),
    (Step::OpenRuns, &[Step::ArchiveHashes]),
    (Step::UnpackPending, &[Step::ArchiveHashes]),
    (Step::UnpackLogs, &[Step::ArchiveHashes]),
];

/// `dms.bad_params` for a run whose `skip` or `only` (given or carried in `next`) takes a step
/// without a step it needs ([`NEEDS`]).
fn dependencies(c: &Cursor) -> Result<(), String> {
    for (step, needs) in NEEDS {
        if !c.takes(step) {
            continue;
        }
        if let Some(n) = needs.iter().find(|n| !c.takes(**n)) {
            let param = if c.only.is_empty() { "skip" } else { "only" };
            return Err(error(
                "dms.bad_params",
                &format!("the step {} needs the step {} in the same run", step.name(), n.name()),
                json!({ "param": param, "step": step.name(), "needs": n.name(),
                        "hint": format!("take {} into the run as well, or leave {} out too", n.name(), step.name()) }),
            ));
        }
    }
    Ok(())
}

/// `stepOver`: the first object of the step of `cursor` after its position is passed over: the
/// position moves on to it, and it counts as unmigratable (in the step `movedDocuments` as open,
/// so that the step `movedChannels` keeps the old rooms of its channel). At the end of a step it
/// walks on to the first object of the steps the pass runs after it; once that walk used
/// [`PAGING_MILLIS`], it answers the position reached without an object (`None`), and `stepOver`
/// with that `next` goes on. The walk takes every step with a search, also those without a named
/// filter (`catchUpChannels`: every scan source) and the reader assignments of `catchUpReaders`
/// (searched as the carrier `readers`; without it, a run has no such steps). Refused where nothing can be
/// passed over: at a step without a search (deleting the marks, the report), with a mark still to
/// write (`failure`), before the object a failed call stops at (`until`) and when no step after
/// the position has an object.
fn step_over_next(system: &dyn Host, readers: Option<&dyn Host>, mut cursor: Cursor) -> Result<(Cursor, Option<String>), String> {
    let refuse = |why: &str, hint: &str| bad_param("stepOver", why, hint);
    // every step but deleting the marks and the report has a search, with a named filter or (the
    // step `catchUpChannels`: every scan source) without one
    let searches = |s: Step| !matches!(s, Step::ClearFailures | Step::Report);
    if !searches(cursor.step) {
        return Err(refuse(
            "the step of next has no object to pass over",
            "call upgradeStock with next and without stepOver",
        ));
    }
    let (type_, filter) = cursor.step.query();
    if cursor.failure.is_some() {
        return Err(refuse(
            "next carries a failure mark still to write",
            "call upgradeStock with this next once without stepOver: it writes the mark and goes on",
        ));
    }
    // the first object after the position, in this step or (at a step's end) in the steps the
    // pass runs after it
    let (mut type_, mut filter) = (type_, filter);
    let began = system.millis();
    let late = || began.is_some_and(|b| system.millis().is_some_and(|n| n.saturating_sub(b) >= PAGING_MILLIS));
    let id = loop {
        let mut q = json!({ "limit": 1 });
        if let Some(f) = filter {
            q["where"] = json!(f);
        }
        if let Some(a) = &cursor.after {
            q["after"] = json!(a);
        }
        let page = step_host(system, readers, cursor.step).query(type_, &q)?;
        if let Some(id) = page
            .get("items")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|v| v.get("id"))
            .and_then(Value::as_str)
        {
            break id.to_string();
        }
        match cursor.next_step() {
            Some(s) if searches(s) => {
                cursor = cursor.advance(s);
                (type_, filter) = s.query();
                // searches of empty steps take their time: the next call goes on from here
                if late() {
                    return Ok((cursor, None));
                }
            }
            _ => {
                return Err(refuse(
                    "no object after the position in the step of next or a later step",
                    "skip the step that the call ended in (skip with next), and run it later with only",
                ));
            }
        }
    };
    // the object a failed call stops at comes first: it is passed over there
    if cursor
        .until
        .as_ref()
        .is_some_and(|u| u.pass == cursor.pass && u.step == cursor.step && u.id.as_str() <= id.as_str())
    {
        return Err(refuse(
            "next stops at an object of a failed call first",
            "call upgradeStock with this next without stepOver: it passes that object over",
        ));
    }
    cursor.after = Some(id.clone());
    if cursor.step == Step::MovedDocuments {
        cursor.open.add(&id);
        if !cursor.open_steps.contains(&Step::MovedDocuments) {
            cursor.open_steps.push(Step::MovedDocuments);
        }
    } else {
        cursor.unmigratable.add(&id);
    }
    Ok((cursor, Some(id)))
}

fn both_options() -> String {
    bad_param(
        "skip",
        "a step both left out and run alone",
        "give a step either in skip (skipMdplain for mdplain) or in only",
    )
}

/// The groups of steps an option may name by the name the report and the documentation use.
const STEP_GROUPS: [(&str, &[Step]); 3] = [
    ("inputSha256", &[Step::InputRenderRecords, Step::InputUnpackRecords]),
    (
        "tasks",
        &[
            Step::TaskChannels,
            Step::TaskRenderRecords,
            Step::TaskUnpackRecords,
            Step::TaskMarks,
        ],
    ),
    ("unpackRecords", &[Step::UnpackAttempts, Step::UnpackStates]),
];

/// The steps one name of `skip` or `only` stands for: a step (not `clearFailures`, which
/// `retryFailed` asks for, nor `report`) or a group ([`STEP_GROUPS`]).
pub fn option_step(name: &str) -> Option<Vec<Step>> {
    if let Some((_, g)) = STEP_GROUPS.iter().find(|(n, _)| *n == name) {
        return Some(g.to_vec());
    }
    Step::from_name(name)
        .filter(|s| *s != Step::ClearFailures && *s != Step::Report)
        .map(|s| vec![s])
}

/// The steps of `skip` or `only`: one name or a list of names, each step once, in the order of
/// the run; `None` for anything else (an empty list included).
pub fn option_steps(v: &Value) -> Option<Vec<Step>> {
    let names: Vec<&str> = match v {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) if !a.is_empty() => a.iter().map(Value::as_str).collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    let mut got: Vec<Step> = vec![];
    for n in names {
        for s in option_step(n)? {
            if !got.contains(&s) {
                got.push(s);
            }
        }
    }
    Some(Step::ALL.into_iter().filter(|s| got.contains(s)).collect())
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
    /// Unpacking states taken from attached `dms:UnpackAttempt` or `unpackState`: since 0.7.0 as
    /// `dms:UnpackPending` or `dms:UnpackLog` at a document that is not frozen (counted in
    /// `unpackTypes` as well), as a record at a frozen one.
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
    /// Archives without any unpacking state that got `dms:UnpackPending` (since 0.7.0; earlier
    /// versions created an unpacking record).
    pub missing_unpack: u64,
    /// Parts given `archiveSha256` (step `archiveHashes`), and parts whose content of the archive
    /// cannot be told: left without, for the next unpacking to reconcile.
    pub hashes_set: u64,
    pub hashes_unknown: u64,
    /// Unpacking records looked at in the steps `openRuns`, `unpackPending` and `unpackLogs`.
    pub types_records: u64,
    /// `dms:UnpackPending` attached or moved to the current content, `dms:UnpackLog` attached.
    pub types_pending: u64,
    pub types_logs: u64,
    /// Parts of earlier content deleted for records with leftover parts (`stale`).
    pub types_parts_deleted: u64,
    /// Unpacking records deleted once brought over (also those of documents gone or no archive).
    pub types_deleted: u64,
    /// Unpacking records of frozen documents: left, only read.
    pub types_frozen: u64,
    /// Rendering records created for PDFs and images with `md` but without a record
    /// (`mdNote = "stage unknown"`, `doclingBacklog = true`).
    pub missing_stage_unknown: u64,
    /// Documents with `md` looked at in the step for `mdplain`.
    pub mdplain_checked: u64,
    /// Of these, the documents whose `mdplain` was written or ended.
    pub mdplain_written: u64,
    /// Documents that got `channel` from `source`.
    pub channels_linked: u64,
    /// Documents whose source is no channel (a scan source frozen before 0.6.0): left as they are.
    pub channels_source_not_channel: u64,
    /// Documents whose channel has no room: left with `source` only (the filing rule needs a room).
    pub channels_without_room: u64,
    /// Documents the step `channels` left because they have more than [`MAX_PARTS_PLACED`] parts
    /// and images (the link would make the filing rule move them all).
    pub channels_too_many_parts: u64,
    /// Parts, images and loose objects the step `channels` left in the module room because the
    /// module cannot move them (a type of another module, a type it cannot read), with the first
    /// [`MAX_FAILED_IDS`] of them.
    pub channels_followers_left: Tally,
    /// Documents placed into their channel's room.
    pub rooms_placed: u64,
    /// Documents whose channel has no room: left where they are.
    pub rooms_without_room: u64,
    /// Documents the step `rooms` left because they have more than [`MAX_PARTS_PLACED`] parts and
    /// images.
    pub rooms_too_many_parts: u64,
    /// As [`Report::channels_followers_left`], for the step `rooms`.
    pub rooms_followers_left: Tally,
    /// Documents brought out of the rooms of their channel's earlier moves (step `movedDocuments`),
    /// each once its followers are through.
    pub moved_documents: u64,
    /// Documents with own placements there left as they are (a part, a type of another module, a
    /// view without placements, a follower the module cannot move), counted in the first pass.
    pub moved_skipped: u64,
    /// Moved documents whose loose images and parts were not all aligned in the same call (0 since
    /// 0.7.0-alpha.19: they follow in the same order, or the document is left).
    pub moved_loose_left: u64,
    /// Channels whose `formerRooms` was emptied (step `movedChannels`).
    pub moved_channels: u64,
    /// Documents whose `contentHash` (`sha256:…`, written by earlier versions) was removed.
    pub content_hash_cleared: u64,
    /// Documents whose `contentHash` has another method (kept by the module that owns them): left.
    pub content_hash_other_method: u64,
    /// Documents with the mark `contentPending` looked at in the step `contentPending`.
    pub pending_documents: u64,
    /// Records deleted there: of a kind the document's current media type no longer has.
    pub pending_removed: u64,
    /// Unpacking records set `stale` there (the archive is none any more and has parts).
    pub pending_staled: u64,
    /// Marks emptied there.
    pub pending_cleared: u64,
    /// Rendering and unpacking records looked at in the step `inputSha256`.
    pub input_render_records: u64,
    pub input_unpack_records: u64,
    /// Records given the hash of their document's current content.
    pub input_filled: u64,
    /// Records whose document's `contentHash` showed content replaced before this version.
    pub input_replaced: u64,
    /// Records whose document is gone or has no content hash: left.
    pub input_without_content: u64,
    /// Channels looked at in the step `channelFaults`: with the fields of an earlier version.
    pub faults_channels: u64,
    /// Of these, the faults (`dms:ChannelFault`) and refused items (`dms:RejectedCases`) attached,
    /// and the channels turned from `failing` to `active`.
    pub faults_attached: u64,
    pub faults_rejected: u64,
    pub faults_activated: u64,
    /// Objects looked at in the step `tasks`: channels with a fault, records given up, final marks.
    pub tasks_channels: u64,
    pub tasks_render_records: u64,
    pub tasks_unpack_records: u64,
    pub tasks_marks: u64,
    /// Tasks attached, subjects brought up to date, tasks detached (in the step `tasks` and with
    /// the marks this call wrote).
    pub tasks_attached: u64,
    pub tasks_updated: u64,
    pub tasks_detached: u64,
    /// Objects of the step whose task part belongs to someone else (a role outside `dms:`): left
    /// as they are, without a task of the module.
    pub tasks_foreign: u64,
    /// The module's task parts with a `parent`, subtasks or a `recurrence`: left as they are.
    pub tasks_blocked: u64,
    /// Task writes the carrier may not make (no right, no module `tasks`): skipped.
    pub tasks_denied: u64,
    /// Objects passed over in this call because their mark is final (three real failures), in
    /// each step that passes them.
    pub failed: u64,
    /// Failure marks written (created or updated) in this call.
    pub failures_marked: u64,
    /// Failure marks deleted in this call (a run with `retryFailed`, or an object that came through
    /// in the step its mark names).
    pub failures_cleared: u64,
    /// Objects passed over without a mark in this call: writing the mark of their real failure
    /// failed.
    pub failures_unmarked: u64,
    /// The first [`MAX_FAILED_IDS`] of them.
    pub unmarked_ids: Vec<String>,
    /// The first [`MAX_FAILED_IDS`] objects counted in `failed`, each once.
    pub failed_ids: Vec<String>,
    /// Objects the steps left in place, in this call, because live references point at them
    /// (parts, records, marks; see [`crate::blocked`]): answered as `referenced`.
    pub referenced: crate::blocked::Blocked,
    /// Scan sources the step `catchUpChannels` made channels in this call.
    pub caught_channels: u64,
    /// Scan sources it passed over because they still lie in a protected room.
    pub caught_protected: u64,
    /// What the step `catchUpReaders` did in this call (answered as counts only: the ids of
    /// accounts and assignments are not the caller's to read).
    pub caught_readers: crate::seats::Former,
    /// Marks of the update it deleted: of assignments converted, kept for their holder, or gone.
    pub caught_marks: u64,
    /// What the step `catchUpSeats` did in this call (since 0.8.0-alpha.5).
    pub caught_seats: crate::seats::SeatMoves,
    /// What it did about the kinds of channel rooms, in a run with `roomKindLater` (since
    /// 0.8.0-alpha.7).
    pub caught_kinds: KindsCaught,
}

impl Report {
    /// Everything left at frozen objects: old records and states at frozen documents.
    pub fn frozen_skipped(&self) -> u64 {
        self.render_frozen + self.unpack_frozen + self.types_frozen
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
            "unpackTypes": {
                "hashesSet": self.hashes_set, "hashesUnknown": self.hashes_unknown, "records": self.types_records,
                "pending": self.types_pending, "logs": self.types_logs, "partsDeleted": self.types_parts_deleted,
                "deleted": self.types_deleted, "frozen": self.types_frozen,
            },
            "mdplain": { "checked": self.mdplain_checked, "written": self.mdplain_written },
            "channels": { "linked": self.channels_linked, "sourceNotChannel": self.channels_source_not_channel, "withoutRoom": self.channels_without_room, "tooManyParts": self.channels_too_many_parts, "followersLeft": self.channels_followers_left.count },
            "rooms": { "placed": self.rooms_placed, "withoutRoom": self.rooms_without_room, "tooManyParts": self.rooms_too_many_parts, "followersLeft": self.rooms_followers_left.count },
            "movedChannels": { "documents": self.moved_documents, "skipped": self.moved_skipped, "looseLeft": self.moved_loose_left, "channels": self.moved_channels },
            "contentHash": { "cleared": self.content_hash_cleared, "otherMethod": self.content_hash_other_method },
            "inputSha256": { "renderRecords": self.input_render_records, "unpackRecords": self.input_unpack_records,
                             "filled": self.input_filled, "replaced": self.input_replaced, "withoutContent": self.input_without_content },
            "contentPending": { "documents": self.pending_documents, "removed": self.pending_removed,
                                "staled": self.pending_staled, "cleared": self.pending_cleared },
            "channelFaults": {
                "channels": self.faults_channels, "faults": self.faults_attached,
                "rejectedCases": self.faults_rejected, "activated": self.faults_activated,
            },
            "tasks": {
                "channels": self.tasks_channels, "renderRecords": self.tasks_render_records,
                "unpackRecords": self.tasks_unpack_records, "marks": self.tasks_marks,
                "attached": self.tasks_attached, "updated": self.tasks_updated, "detached": self.tasks_detached,
                "foreign": self.tasks_foreign, "blocked": self.tasks_blocked, "denied": self.tasks_denied,
            },
            "frozenSkipped": self.frozen_skipped(),
            "doclingBacklog": self.docling_backlog(),
            "failed": self.failed,
            "failures": { "marked": self.failures_marked, "cleared": self.failures_cleared, "unmarked": self.failures_unmarked },
        });
        // named when the steps that catch up the update changed something or found work still
        // pending (a protection, a room waiting for its kind, a mark that stays; since
        // 0.8.0-alpha.4), as counts: a tenant whose assignments are only left for good does not
        // get it on every run
        let r = &self.caught_readers;
        let k = &self.caught_kinds;
        let changed = self.caught_channels + self.caught_marks + self.caught_seats.moved + k.set + r.seated + r.ended + r.converted;
        let pending = self.caught_protected
            + self.caught_seats.protected
            + k.pending()
            + r.protected
            + r.protected_unrecorded
            + r.waiting
            + r.marks_referenced;
        if changed + pending > 0 {
            v["caughtUp"] = json!({
                "channels": self.caught_channels, "protected": self.caught_protected,
                "readers": r.counts_json(), "marks": self.caught_marks, "seats": self.caught_seats.to_json(),
            });
            // the kinds only in a run that gives them (`roomKindLater`)
            if *k != KindsCaught::default() {
                v["caughtUp"]["kinds"] = k.to_json();
            }
        }
        if !self.failed_ids.is_empty() {
            v["failedIds"] = json!(self.failed_ids);
        }
        if !self.unmarked_ids.is_empty() {
            v["unmarkedIds"] = json!(self.unmarked_ids);
        }
        // the followers left by `channels` and `rooms`, as the caller may read them
        let mut left: Vec<&String> = self.channels_followers_left.ids.iter().collect();
        left.extend(
            self.rooms_followers_left
                .ids
                .iter()
                .filter(|i| !self.channels_followers_left.ids.contains(i)),
        );
        if !left.is_empty() {
            v["followersLeftIds"] = json!(left);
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
    /// Orders of the steps that wrote something in this call (marks not counted).
    moved: u64,
    /// Objects whose marks were deleted in this call (the kernel's queries may still see them).
    cleared: HashSet<String>,
    /// When the step that reports the marks ended in this call: what the run ends with.
    end: Option<End>,
    /// The time of the call (RFC 3339), which a log the content hook writes bears.
    now: Option<String>,
    /// When the current section began, where the host has a clock (the step `movedDocuments`
    /// checks it within a document's followers too).
    section_began: Option<u64>,
    /// The pass of the current section.
    pass: u32,
    /// The object the step just handled stays open for the next pass, whatever it wrote (the
    /// step `movedDocuments`: a document left, or followers not all brought over in the call);
    /// the section takes it after each object.
    left_open: bool,
    /// Objects the current section handled before the one in hand.
    section_used: usize,
    /// The object in hand is to be taken up by a call of its own ([`room_step`]: a document with
    /// many parts); the section ends before it.
    defer: bool,
    /// The object in hand goes alone or last: the section ends after it.
    close: bool,
    /// The step and the real failures counted at the mark of the object in hand.
    current: Option<(Step, u64)>,
    /// Writes of the steps `channels` and `rooms` queued for one order ([`flush`]).
    batch: Vec<Batched>,
    /// Channels read in this call, by id: whether the object is a channel, and its room.
    channels: HashMap<String, (bool, Option<String>)>,
    /// The most objects the caller lets this call handle (`limit`).
    limit: Option<usize>,
    /// Documents of the pages of the step `missingRecords` with a rendering record, and with an
    /// unpacking record, found by `documentId` for the whole page ([`missing_page`]).
    with_render: HashSet<String>,
    with_unpack: HashSet<String>,
    /// Unpacking records the steps `openRuns`, `unpackPending` and `unpackLogs` deleted in this
    /// call: the step `taskUnpackRecords` after them passes them over.
    deleted: HashSet<String>,
    /// The id of the module room, once read in this call (`Some(None)`: the module has none).
    module_room: Option<Option<String>>,
    /// Movements the steps `channels` and `rooms` started in this call ([`MOVES_PER_CALL`]).
    call_moves: u64,
    /// The marks of the reader assignments of the page the step `catchUpReaders` handles that the
    /// update passed over ([`crate::seats::deferred_marks_among`]): assignment → mark.
    deferred_marks: HashMap<String, String>,
    /// The rooms of scan sources that are no channels yet, read once per call by the step
    /// `catchUpReaders` ([`crate::seats::pending_source_rooms`]).
    source_rooms: Option<HashSet<String>>,
}

/// The writes of one object queued for the order of a page.
#[derive(Debug, Clone)]
struct Batched {
    id: String,
    pass: u32,
    step: Step,
    tries: u64,
    ops: Vec<Value>,
    /// The parts and images the kernel moves along with the object ([`followers`]).
    followers: u64,
}

/// Queues the writes of the object in hand for an order with others of the page (steps
/// `channels` and `rooms`: the kernel moves each document, and an order per document took most
/// of a call). Counts as moved at once: the order goes through with the call, or the call fails.
fn queue(run: &mut Run, id: &str, ops: Vec<Value>, followers: u64) {
    if ops.is_empty() {
        return;
    }
    let (step, tries) = run.current.unwrap_or((Step::Channels, 0));
    run.batch.push(Batched {
        id: id.to_string(),
        pass: run.pass,
        step,
        tries,
        ops,
        followers,
    });
    run.moved += 1;
}

/// Whether the queued writes make an order now: [`OBJECTS_PER_ORDER`] objects, or parts and images
/// moved along that reach [`PARTS_ALONE`].
fn batch_full(run: &Run) -> bool {
    run.batch.len() >= OBJECTS_PER_ORDER || run.batch.iter().map(|b| b.followers).sum::<u64>() >= PARTS_ALONE
}

/// Writes the queued writes in one order as `system`. A refusal is the failure of the object whose
/// operation the kernel names (`op_index`; without it, the first object queued), as a failed
/// write of that object alone would be.
fn flush(system: &dyn Host, run: &mut Run, start: &Cursor) -> Result<(), String> {
    let batch = std::mem::take(&mut run.batch);
    if batch.is_empty() {
        return Ok(());
    }
    let mut ops = vec![];
    let mut owner = vec![];
    for (i, b) in batch.iter().enumerate() {
        for op in &b.ops {
            ops.push(op.clone());
            owner.push(i);
        }
    }
    system.order(&Value::Array(ops)).map_err(|e| {
        let at = serde_json::from_str::<Value>(&e)
            .ok()
            .and_then(|v| v.get("params").and_then(|p| p.get("op_index")).and_then(Value::as_u64))
            .and_then(|i| owner.get(i as usize).copied())
            .unwrap_or(0);
        let b = &batch[at];
        object_failed(start, b.pass, b.step, &b.id, b.tries, e)
    })?;
    Ok(())
}

/// A channel as read once per call: whether `id` is a channel, and its room. Only an answer is
/// kept (an object that is gone is no channel); a read that fails is the failure of the object in
/// hand, and the next one reads again.
fn channel_read(system: &dyn Host, run: &mut Run, id: &str) -> Result<(bool, Option<String>), String> {
    if let Some(c) = run.channels.get(id) {
        return Ok(c.clone());
    }
    let c = match system.get(id) {
        Ok(v) if has_type(&v, CHANNEL) => (true, crate::channel::Channel::of(&v).and_then(|c| c.room)),
        Ok(_) => (false, None),
        Err(e) if is_not_found(&e) => (false, None),
        Err(e) => return Err(e),
    };
    run.channels.insert(id.to_string(), c.clone());
    Ok(c)
}

/// The parts and images the kernel moves along with a document when it is linked to its channel
/// or placed: those its view lists at the ends `parts` and `images` (at most 100 each); where the
/// view cuts an end, more than [`PARTS_ALONE`], and as many as the archive's `dms:UnpackLog`
/// counts (`partCount`), or for a stock of an earlier version its unpacking record
/// (`unpackTreeParts`, `unpackParts`). The higher count holds.
pub fn followers(system: &dyn Host, id: &str, view: &Value) -> Result<u64, String> {
    let ends = [crate::END_PARTS, crate::END_IMAGES];
    let mut n: u64 = ends.iter().map(|e| listed(view, e).len() as u64).sum();
    let cut = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str().is_some_and(|e| ends.contains(&e))));
    let log = attribute(view, UNPACK_LOG, "partCount").and_then(Value::as_u64);
    n = n.max(log.unwrap_or(0));
    if cut {
        n = n.max(PARTS_ALONE + 1);
        if log.is_none() {
            for (_, rv) in find_records(system, UNPACK_RECORD, id)? {
                for f in ["unpackTreeParts", "unpackParts"] {
                    n = n.max(attribute(&rv, UNPACK_RECORD, f).and_then(Value::as_u64).unwrap_or(0));
                }
            }
        }
    }
    Ok(n)
}

/// Whether a document the steps `channels` and `rooms` would move into `room` fits this call, and
/// the movements of its followers. `None` when it is left for good (more than
/// [`MAX_PARTS_PLACED`] followers, or a walk over them that does not get through in a call of its
/// own) or waits for a call of its own (more than [`PARTS_ALONE`] followers, or a walk that does
/// not get through, and the call handled an object before it: the section ends before it); else
/// its followers and their movements, and a document with many goes last (the section ends after
/// it).
///
/// The kernel moves the document out of the module room (the filing rule, once it lies in its
/// channel's room), and its parts and images lie in the channel's room through it; but each of
/// them keeps the placement of its own it was created with in the module room. So the followers'
/// own placements in the module room end in the same order, as `alignRooms` with `from` ends them
/// ([`crate::follow`]: a placement of its own in the channel's room first, then the remove; loose
/// objects are placed in the channel's room and leave the module room). A follower the module
/// cannot move (a type of another module) is passed over.
fn fits(system: &dyn Host, run: &mut Run, id: &str, view: &Value, room: &str) -> Result<Option<(u64, Vec<Value>)>, String> {
    let n = followers(system, id, view)?;
    if n > MAX_PARTS_PLACED {
        return Ok(None);
    }
    if n > PARTS_ALONE && run.section_used > 0 {
        run.defer = true;
        return Ok(None);
    }
    // the movements of the call: one that would pass [`MOVES_PER_CALL`] waits for the next call
    if run.call_moves + 1 + n > MOVES_PER_CALL && run.section_used > 0 {
        run.defer = true;
        return Ok(None);
    }
    // the module room, read once per call
    if run.module_room.is_none() {
        run.module_room = Some(system.rooms()?.get(crate::MODULE_ROOM).and_then(Value::as_str).map(String::from));
    }
    let module = run.module_room.clone().flatten();
    let mut ops = vec![];
    if let Some(module) = module.filter(|m| crate::follow::has_followers(view) && crate::view::rooms_of(view).contains(m)) {
        let began = system.millis();
        // the movements the kernel carries out after the module's clock: a place and a remove
        // for each of up to [`MAX_PARTS_PLACED`] followers (measured: 150 parts in about 2.5 s)
        let moves = usize::try_from(2 * MAX_PARTS_PLACED + 10).unwrap_or(usize::MAX);
        let mut budget = crate::follow::Budget::new(
            system,
            began,
            crate::follow::FOLLOW_MILLIS,
            crate::follow::FOLLOW_READS.max(2 * moves),
            moves,
        );
        let skipped = std::cell::RefCell::new(vec![]);
        let target = [room.to_string()];
        let vacated = [module];
        let rooms = crate::follow::Rooms {
            room,
            target: &target,
            vacated: &vacated,
            loose_at_document: true,
            skip: Some(&skipped),
            owner: None,
        };
        match crate::follow::follow(system, &mut budget, &mut HashSet::new(), &rooms, id, view, None)? {
            crate::follow::Follow::Done { ops: o } => {
                ops = o;
                // followers the module cannot move stay where they are: counted and named
                let left = if run.current.is_some_and(|(s, _)| s == Step::Rooms) {
                    &mut run.report.rooms_followers_left
                } else {
                    &mut run.report.channels_followers_left
                };
                for f in skipped.into_inner() {
                    left.add(&f);
                }
            }
            // the walk did not get through: in a call of its own, or left when it was alone
            _ if run.section_used > 0 => {
                run.defer = true;
                return Ok(None);
            }
            _ => return Ok(None),
        }
    }
    run.close = n > PARTS_ALONE;
    let n = n.max(ops.len() as u64 / 2);
    run.call_moves += 1 + n;
    Ok(Some((n, ops)))
}

/// What the last answer of a run reports: the final marks counted, what the last pass left open,
/// what the first pass found but cannot bring over, and the number of passes.
#[derive(Debug, Default)]
struct End {
    failed: Tally,
    open: Tally,
    unmigratable: Tally,
    passes: u32,
}

/// `upgradeStock {next?, retryFailed?, skipMdplain?, skip?, only?, limit?, stepOver?} -> {renderRecords, unpackRecords,
/// missingRecords, mdplain, channels, rooms, ..., frozenSkipped, doclingBacklog, failed, failedIds?, failures,
/// unmarkedIds?, open?, openIds?, unmigratable?, unmigratableIds?, passes?, steppedOver?, followersLeftIds?, more?: true, next?}`:
/// one budgeted section of the steps (`retryFailed` counts only without `next`; `skip`,
/// `skipMdplain` and `only` are carried in `next` and added to it; `limit` caps this call;
/// `stepOver` only passes an object over), from the start or from `next` of the previous answer, as the carrier `system`.
/// For a clerk in the module room (or above): the work covers the whole tenant, as
/// `sweepRecords`. The counters are those of this call. Call it again with `next` while the answer
/// says `more`.
/// Whether the caller holds the role responsible for the stock upgrade: it may create failure
/// marks in the work room (`create@dms:UpgradeFailure`), a right of `dms:stockResponsible` only
/// among the profiles shipped (besides the module's carrier and administrators). At a room the
/// kernel answers only `create@…`, so the marker is a create right; granting the profile grants
/// `upgradeStock`.
pub fn is_stock_responsible(caller: &dyn Host) -> bool {
    let work = caller
        .rooms()
        .ok()
        .and_then(|r| r.get(WORK_ROOM).and_then(Value::as_str).map(String::from));
    work.is_some_and(|w| caller.may(&w, &format!("create@{UPGRADE_FAILURE}")).unwrap_or(false))
}

/// `acceptFailure {id} -> {id, accepted: true, task?}`: accepts a final failure mark (`tries` of
/// three or more) without trying the object again, for the callers of `upgradeStock` (a clerk in
/// the module room, or the role responsible for the stock). As the carrier `system` the mark gets
/// `acceptedAt` (once; who accepted it is in the mark's version list, which names the calling
/// account of a module operation; a mark accepted already is not written again), and its task comes off,
/// from a fresh read. The mark stays: the upgrade passes the object over as before and counts it
/// in `failed`, until a run with `retryFailed` deletes the marks, accepted ones included. A mark
/// below three tries is `dms.not_final` (the upgrade tries the object again); an id that is no
/// failure mark is `dms.bad_params`.
pub fn accept_failure(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = crate::required(params, "id", "give the id of the failure mark")?;
    let room = module_room(caller)?;
    if !is_clerk_in(caller, &room)? && !is_stock_responsible(caller) {
        return Err(error(
            "rights.denied",
            "accepting a failure of the stock upgrade needs the profile dms:clerk or dms:stockResponsible in the module room",
            json!({ "hint": "use an account with the profile dms:clerk or dms:stockResponsible in the module room or above" }),
        ));
    }
    let not_a_mark = || {
        bad_param(
            "id",
            "not a failure mark of the stock upgrade",
            "give the id of a dms:UpgradeFailure",
        )
    };
    // a mark the caller cannot read is answered as an id that is no mark
    match caller.get(id) {
        Ok(_) => {}
        Err(e) if is_not_found(&e) => return Err(not_a_mark()),
        Err(e) => return Err(e),
    }
    let mark = match system.get(id) {
        Ok(v) if has_type(&v, UPGRADE_FAILURE) => v,
        Ok(_) => return Err(not_a_mark()),
        Err(e) if is_not_found(&e) => return Err(not_a_mark()),
        Err(e) => return Err(e),
    };
    // the mark of a reader assignment the update passed over in a protected room: no failure
    if attribute(&mark, UPGRADE_FAILURE, "step").and_then(Value::as_str) == Some(crate::seats::DEFERRED_STEP) {
        return Err(error(
            "dms.not_final",
            "the mark is no failure: the update passed the assignment over because a room was protected",
            json!({ "id": id, "hint": "lift the protection, then run upgradeStock: it converts the assignment and deletes the mark" }),
        ));
    }
    let tries = mark_tries(&mark);
    if tries < MAX_TRIES {
        return Err(error(
            "dms.not_final",
            "the failure mark is not final: the stock upgrade tries the object again",
            json!({ "id": id, "tries": tries, "hint": "accept a mark once it counts three failures; run upgradeStock until then" }),
        ));
    }
    if attribute(&mark, UPGRADE_FAILURE, "acceptedAt").is_none_or(Value::is_null) {
        system.order(&json!([{ "op": "update", "id": id, "types": { UPGRADE_FAILURE: { "acceptedAt": now } } }]))?;
    }
    let mut out = json!({ "id": id, "accepted": true });
    task::answer(&mut out, task::sync(system, task::Kind::Mark, id)?);
    Ok(out)
}

pub fn upgrade_stock(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    upgrade_stock_at(caller, system, params, None)
}

/// [`upgrade_stock`] at the time `now` (RFC 3339): the content hook it runs for a document whose
/// content was replaced before this version writes a log (of an archive that is not unpacked) at
/// that time, else at the document's creation.
pub fn upgrade_stock_at(caller: &dyn Host, system: &dyn Host, params: &Value, now: Option<&str>) -> Result<Value, String> {
    upgrade_stock_with(caller, system, None, params, now)
}

/// [`upgrade_stock_at`] with the carrier `readers`, which reads and ends the reader assignments of
/// earlier versions: the start of a run catches up what the lifecycle hook passed over because a
/// protection stood in the way ([`crate::channel::catch_up`]); without it, only the scan sources.
pub fn upgrade_stock_with(
    caller: &dyn Host,
    system: &dyn Host,
    readers: Option<&dyn Host>,
    params: &Value,
    now: Option<&str>,
) -> Result<Value, String> {
    upgrade_stock_carriers(caller, system, readers, None, params, now)
}

/// [`upgrade_stock_with`] with the carrier `rooms` as well, which created the channels' rooms: in
/// a run with `roomKindLater` (a kernel with the feature `room-kind-later`, since 0.8.0-alpha.7)
/// the step [`Step::CatchUpSeats`] gives a channel room the update hook left without its kind
/// that kind now, as the hook would have ([`catch_up_kind`]). Without it, or without
/// `roomKindLater`, such a room waits for the next activation or update of the module.
pub fn upgrade_stock_carriers(
    caller: &dyn Host,
    system: &dyn Host,
    readers: Option<&dyn Host>,
    rooms: Option<&dyn Host>,
    params: &Value,
    now: Option<&str>,
) -> Result<Value, String> {
    let room = module_room(caller)?;
    if !is_clerk_in(caller, &room)? && !is_stock_responsible(caller) {
        return Err(error(
            "rights.denied",
            "bringing the stock over needs the profile dms:clerk or dms:stockResponsible in the module room",
            json!({ "hint": "use an account with the profile dms:clerk or dms:stockResponsible in the module room or above" }),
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
    let skip_mdplain = match params.get("skipMdplain") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                "skipMdplain",
                "not a boolean",
                "give true to leave out the step for mdplain, or leave it out",
            ));
        }
    };
    let steps_hint = "give a step name or a list of them (renderRecords, unpackRecords, missingRecords, mdplain, catchUpChannels, catchUpSeats, catchUpReaders, channels, rooms, movedDocuments, movedChannels, inputSha256, contentHash, contentPending, channelFaults, tasks, archiveHashes, openRuns, unpackPending, unpackLogs, or a single step of a group), or leave it out";
    let mut skip = match params.get("skip") {
        None | Some(Value::Null) => vec![],
        Some(v) => option_steps(v).ok_or_else(|| bad_param("skip", "not a step or a list of steps", steps_hint))?,
    };
    if skip_mdplain && !skip.contains(&Step::Mdplain) {
        skip.push(Step::Mdplain);
    }
    let only = match params.get("only") {
        None | Some(Value::Null) => vec![],
        Some(v) => option_steps(v).ok_or_else(|| bad_param("only", "not a step or a list of steps", steps_hint))?,
    };
    if only.iter().any(|s| skip.contains(s)) {
        return Err(both_options());
    }
    let limit = match params.get("limit") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (1..=MAX_LIMIT).contains(n))
                .ok_or_else(|| {
                    bad_param(
                        "limit",
                        "not a whole number from 1 to 50",
                        "give the most objects this call may handle (1 to find the object a call ends on), or leave it out",
                    )
                })?,
        ),
    };
    let kind_later = match params.get("roomKindLater") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => {
            return Err(bad_param(
                "roomKindLater",
                "not a boolean",
                "give true where GET /v1/version lists the feature room-kind-later, or leave it out",
            ));
        }
    };
    let only_given = !only.is_empty();
    let cursor = match params.get("next") {
        None | Some(Value::Null) => Cursor::begin(retry_failed, skip, only),
        Some(v) => {
            let c = Cursor::from_state(v).ok_or_else(|| {
                bad_param(
                    "next",
                    "not a position of this version",
                    "pass next of the previous answer unchanged, or leave it out to start from the beginning",
                )
            })?;
            // `only` that names steps before the position would leave them out unseen
            let at = step_index(c.step);
            let behind: Vec<&str> = only.iter().filter(|s| step_index(**s) < at).map(|s| s.name()).collect();
            if only_given && !behind.is_empty() {
                return Err(error(
                    "dms.bad_params",
                    "steps named in only lie before the position of next",
                    json!({ "param": "only", "behind": behind,
                            "hint": "name only steps at or after the step of next (next carries the only of its run), or start a new run without next" }),
                ));
            }
            with_options(c, skip, only)?
        }
    };
    dependencies(&cursor)?;
    // without the carrier `readers` the steps that catch up the update are left out
    let mut cursor = cursor;
    // an option of the run, carried in `next`; given again, it counts from this call on
    if let Some(k) = kind_later {
        cursor.kind_later = k;
    }
    cursor.readers = readers.is_some();
    if !cursor.readers && matches!(cursor.step, Step::CatchUpChannels | Step::CatchUpSeats | Step::CatchUpReaders) {
        // a mark still to write goes along while the object to stop at does
        let failure = cursor.failure.take();
        cursor = cursor.advance(cursor.next_step().unwrap_or(Step::Report));
        cursor.failure = failure.filter(|f| cursor.until.as_ref().is_some_and(|u| u.id == f.id));
    }
    // `stepOver` with `next`: the first object of the step after the position is passed over,
    // for a call that ends with `module.timeout` on it (the kernel takes back the whole call, so
    // the module cannot note the object itself); the call does nothing else
    let step_over = match params.get("stepOver") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(bad_param(
                "stepOver",
                "not a boolean",
                "give true to pass over the next object of the step, or leave it out",
            ));
        }
    };
    let mut run = Run {
        now: now.map(String::from),
        limit,
        ..Run::default()
    };
    if step_over {
        if params.get("next").is_none_or(Value::is_null) {
            return Err(bad_param(
                "stepOver",
                "stepOver needs next",
                "pass next of the last answer that came back, together with stepOver",
            ));
        }
        let (cursor, id) = step_over_next(system, readers, cursor)?;
        let mut out = run.report.to_json();
        // without an object when the walk over empty steps used the call's time: stepOver again
        // with this next
        // named where the caller reads it (the step `catchUpReaders` passes over reader
        // assignments, which the caller does not read): else `null`, still present, so that it
        // is not taken for a walk that used the call's time
        if let Some(id) = id {
            out["steppedOver"] = if caller.get(&id).is_ok() { json!(id) } else { Value::Null };
        }
        out["more"] = json!(true);
        out["next"] = cursor.to_state();
        list_readable(caller, &mut out);
        return Ok(out);
    }
    // the kinds are given only in a run that says the kernel lets the carrier do it
    let rooms = rooms.filter(|_| cursor.kind_later);
    let next = section_carriers(system, readers, rooms, &mut run, cursor)?;
    let mut out = run.report.to_json();
    match next {
        Some(c) => {
            out["more"] = json!(true);
            out["next"] = c.to_state();
        }
        // the last answer of a run: every object marked as failed for good, counted by the step
        // that reports them, and what the last pass left open
        None => {
            let End {
                failed: t,
                open,
                unmigratable,
                passes,
            } = run.end.take().unwrap_or_default();
            out["failed"] = json!(t.count);
            if let Some(o) = out.as_object_mut() {
                o.remove("failedIds");
            }
            if !t.ids.is_empty() {
                out["failedIds"] = json!(t.ids);
            }
            out["open"] = json!(open.count);
            if !open.ids.is_empty() {
                out["openIds"] = json!(open.ids);
            }
            out["unmigratable"] = json!(unmigratable.count);
            if !unmigratable.ids.is_empty() {
                out["unmigratableIds"] = json!(unmigratable.ids);
            }
            out["passes"] = json!(passes);
        }
    }
    list_readable(caller, &mut out);
    run.report.referenced.answer(&mut out, crate::blocked::Reader::Caller(caller));
    Ok(out)
}

/// Reads of the caller per call that decide which ids an answer lists ([`list_readable`]).
pub const MAX_CALLER_READS: usize = 200;

/// The id lists of an answer (`failedIds`, `unmarkedIds`, `openIds`, `unmigratableIds`,
/// `followersLeftIds`) keep only
/// the ids the caller reads (`get`, any type; a failed read lists nothing). The steps find the
/// objects as the carrier `system`, tenant-wide, and the counts stay theirs: an object the caller
/// cannot read is counted, not listed. Each list holds the first [`MAX_FAILED_IDS`] found, so it
/// names the first ones the caller reads among those. At most [`MAX_CALLER_READS`] reads per call
/// (an id in two lists is read once); an id beyond them is not listed.
pub(crate) fn list_readable(caller: &dyn Host, out: &mut Value) {
    let mut seen: HashMap<String, bool> = HashMap::new();
    for key in ["failedIds", "unmarkedIds", "openIds", "unmigratableIds", "followersLeftIds"] {
        let Some(ids) = out.get(key).and_then(Value::as_array).cloned() else {
            continue;
        };
        let mut kept: Vec<Value> = vec![];
        for id in ids.iter().filter_map(Value::as_str) {
            let readable = match seen.get(id) {
                Some(r) => *r,
                None if seen.len() < MAX_CALLER_READS => {
                    let r = caller.get(id).is_ok();
                    seen.insert(id.to_string(), r);
                    r
                }
                None => false,
            };
            if readable {
                kept.push(json!(id));
            }
        }
        if let Some(o) = out.as_object_mut() {
            if kept.is_empty() {
                o.remove(key);
            } else {
                o.insert(key.to_string(), Value::Array(kept));
            }
        }
    }
}

/// The number of real failures after which an object's mark is final: every later step and run
/// passes the object over until a run with `retryFailed`.
pub const MAX_TRIES: u64 = 3;

/// The error ids of a write that may succeed when tried again, unchanged: a lock someone holds, a
/// version changed meanwhile, a repeat the kernel asks for. Such a write is no failure of the
/// object: it stays open in the pass and the next pass tries it again.
pub const PASSING: [&str; 5] = ["lock.held", "lock.expired", "version.changed", "order.retry", "tenant.busy"];

/// The step that reports the marks: reads at most [`MARKS_PER_REPORT_CALL`] of them in this call
/// (fewer once the call's time is up),
/// counts the final ones (`tries` of at least [`MAX_TRIES`]) to what the calls before counted, and
/// goes on in the next call while there are more. It only reads: the last section's work is
/// written in a call of its own before it.
fn report(system: &dyn Host, run: &mut Run, mut cursor: Cursor, began: Option<u64>) -> Result<Option<Cursor>, String> {
    let mut tally = cursor.tally.take().unwrap_or_default();
    let mut read = 0usize;
    let late = || began.is_some_and(|b| system.millis().is_some_and(|n| n.saturating_sub(b) >= SECTION_MILLIS));
    loop {
        let mut q = json!({ "limit": FAILURES_PER_PAGE });
        if let Some(a) = &cursor.after {
            q["after"] = json!(a);
        }
        let page = system.query(UPGRADE_FAILURE, &q)?;
        let items = page.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        for v in &items {
            if let Some(o) = attribute(v, UPGRADE_FAILURE, "objectId").and_then(Value::as_str)
                && mark_tries(v) >= MAX_TRIES
            {
                tally.add(o);
            }
            if let Some(id) = v.get("id").and_then(Value::as_str) {
                cursor.after = Some(id.to_string());
            }
        }
        read += items.len();
        match page.get("next").and_then(Value::as_str) {
            // the marks are through
            None => break,
            Some(n) => cursor.after = Some(n.to_string()),
        }
        // the rest in the next call, also once the time is up
        if read >= MARKS_PER_REPORT_CALL || late() {
            cursor.tally = Some(tally);
            return Ok(Some(cursor));
        }
    }
    run.end = Some(End {
        failed: tally,
        open: cursor.open.clone(),
        unmigratable: cursor.unmigratable.clone(),
        passes: cursor.pass,
    });
    Ok(None)
}

/// The real failures a mark counts (`tries`; a mark of 0.5.1, without it, counts none).
fn mark_tries(mark: &Value) -> u64 {
    attribute(mark, UPGRADE_FAILURE, "tries").and_then(Value::as_u64).unwrap_or(0)
}

/// A failure mark as read: its id, the step it names and the real failures it counts.
#[derive(Debug, Clone)]
struct Mark {
    id: String,
    step: String,
    tries: u64,
}

/// The marks of the objects among `ids`, by object.
fn marks_among(system: &dyn Host, ids: &[String]) -> Result<HashMap<String, Mark>, String> {
    // object ids are UUIDs; anything with a quote is never marked and stays out of the filter
    let quoted: Vec<String> = ids.iter().filter(|i| !i.contains('\'')).map(|i| format!("'{i}'")).collect();
    if quoted.is_empty() {
        return Ok(HashMap::new());
    }
    let q = json!({ "where": format!("objectId in ({})", quoted.join(", ")), "limit": FAILURES_PER_PAGE });
    let page = system.query(UPGRADE_FAILURE, &q)?;
    let mut out = HashMap::new();
    for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
        let (Some(o), Some(id)) = (
            attribute(v, UPGRADE_FAILURE, "objectId").and_then(Value::as_str),
            v.get("id").and_then(Value::as_str),
        ) else {
            continue;
        };
        if !ids.iter().any(|i| i == o) {
            continue;
        }
        let m = Mark {
            id: id.to_string(),
            step: attribute(v, UPGRADE_FAILURE, "step")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            tries: mark_tries(v),
        };
        // the mark of the update for a reader assignment it passed over is no failure mark: a
        // failure of the assignment gets a mark of its own, so that the update's mark (and with it
        // the conversion it stands for) is never written over
        if m.step == crate::seats::DEFERRED_STEP {
            continue;
        }
        // two marks of one object (from runs side by side): the higher count holds
        if out.get(o).is_none_or(|x: &Mark| x.tries < m.tries) {
            out.insert(o.to_string(), m);
        }
    }
    Ok(out)
}

/// The call that follows a real failure writes only its mark (`tries`, `step`, `cause`): a new one,
/// or the object's mark updated. It ends then, so that the mark is written whatever fails next.
/// When writing it fails, the error `dms.upgrade_mark_failed` sends the caller on without it.
fn write_mark(system: &dyn Host, run: &mut Run, cursor: &mut Cursor, f: &Failure) -> Result<(), String> {
    let mut values = Map::new();
    values.insert("objectId".into(), json!(f.id));
    values.insert("step".into(), json!(f.step.name()));
    values.insert("tries".into(), json!(f.tries));
    values.insert("cause".into(), if f.cause.is_empty() { Value::Null } else { json!(f.cause) });
    let existing = marks_among(system, std::slice::from_ref(&f.id))?;
    let mark = match existing.get(&f.id) {
        Some(m) => {
            system
                .order(&json!([{ "op": "update", "id": m.id, "types": { UPGRADE_FAILURE: values } }]))
                .map_err(|e| mark_failed(cursor, f, e))?;
            m.id.clone()
        }
        None => {
            values.retain(|_, v| !v.is_null());
            let local = format!("dms-uf-{}", f.id);
            let result = system
                .order(&json!([{ "op": "create", "ref": local, "room": WORK_ROOM, "types": { UPGRADE_FAILURE: values } }]))
                .map_err(|e| mark_failed(cursor, f, e))?;
            // the mark is written; without its id the step `tasks` gives it its task later
            crate::created(&result, &local).unwrap_or_default()
        }
    };
    // a final mark carries the task of the role responsible for the stock upgrade: from a fresh
    // read of the mark, in an order of its own (a read that fails fails the mark's call, counted
    // as a mark not written, never passed over in silence)
    let outcome = if mark.is_empty() {
        task::Outcome::None
    } else {
        task::sync(system, task::Kind::Mark, &mark).map_err(|e| mark_failed(cursor, f, e))?
    };
    count_task(run, outcome);
    run.report.failures_marked += 1;
    // a mark below the final count is progress of the pass that reaches the object: it gets
    // another pass
    if let Some(u) = cursor.until.as_mut() {
        u.marked = f.tries < MAX_TRIES;
    }
    Ok(())
}

/// The error of a call in which writing the mark of a real failure failed: nothing was written,
/// and `next` goes on without the mark (`unmarked` at the object to stop at).
fn mark_failed(cursor: &Cursor, f: &Failure, cause: String) -> String {
    let mut retry = cursor.clone();
    retry.failure = None;
    if let Some(u) = retry.until.as_mut() {
        u.unmarked = true;
        u.marked = false;
        u.is_final = false;
    }
    let cause = serde_json::from_str::<Value>(&cause).unwrap_or(Value::String(cause));
    error(
        "dms.upgrade_mark_failed",
        "writing the failure mark of an object failed; nothing of this call was written",
        json!({ "id": f.id, "step": f.step.name(), "cause": cause, "next": retry.to_state(),
                "hint": "call upgradeStock again with this next: it goes on without the mark and lists the object in unmarkedIds" }),
    )
}

/// One section from `cursor`: at most [`DOCUMENTS_PER_SECTION`] objects, step after step and pass
/// after pass, stopping before the next document once [`MD_BYTES_PER_SECTION`] of texts are read.
/// Returns where the next section goes on, `None` when the run is done.
pub fn section(system: &dyn Host, run: &mut Run, cursor: Cursor) -> Result<Option<Cursor>, String> {
    section_with(system, None, run, cursor)
}

/// [`section`] with the carrier `readers`, which reads the reader assignments in the step
/// [`Step::CatchUpReaders`] and ends them.
pub fn section_with(system: &dyn Host, readers: Option<&dyn Host>, run: &mut Run, cursor: Cursor) -> Result<Option<Cursor>, String> {
    section_carriers(system, readers, None, run, cursor)
}

/// [`section_with`] with the carrier `rooms`, which gives channel rooms without a kind their kind
/// in the step [`Step::CatchUpSeats`] ([`catch_up_kind`]); `None` leaves them waiting.
fn section_carriers(
    system: &dyn Host,
    readers: Option<&dyn Host>,
    rooms: Option<&dyn Host>,
    run: &mut Run,
    cursor: Cursor,
) -> Result<Option<Cursor>, String> {
    let mut start = cursor.clone();
    start.failure = None;
    let next = section_inner(system, readers, rooms, run, cursor)?;
    flush(system, run, &start)?;
    Ok(next)
}

/// The identity that searches the objects of `step`: the carrier `readers` for the reader
/// assignments, else `system`.
fn step_host<'a>(system: &'a dyn Host, readers: Option<&'a dyn Host>, step: Step) -> &'a dyn Host {
    match (step, readers) {
        (Step::CatchUpReaders, Some(r)) => r,
        _ => system,
    }
}

fn section_inner(
    system: &dyn Host,
    readers: Option<&dyn Host>,
    rooms: Option<&dyn Host>,
    run: &mut Run,
    cursor: Cursor,
) -> Result<Option<Cursor>, String> {
    let mut cursor = cursor;
    if let Some(f) = cursor.failure.take() {
        write_mark(system, run, &mut cursor, &f)?;
        return Ok(Some(cursor));
    }
    // where the call began: a failing object sends the caller back here, to stop at the object
    let start = cursor.clone();
    let failed = |pass: u32, step: Step, id: &str, tries: u64, cause: String| object_failed(&start, pass, step, id, tries, cause);
    let mut used = 0usize;
    let mut md_bytes = 0usize;
    // the time budget, where the host has a clock; a section always handles one object
    let began = system.millis();
    run.section_began = began;
    // the step `movedDocuments` stops earlier: its orders move wholes, whose parts the kernel moves
    // along outside the module's clock
    // the time the pages took to read (the query, the marks, the records of `missingRecords`), and
    // the last page's: in the steps that page on with the time it does not count against
    // [`PAGING_MILLIS`], only against [`CALL_MILLIS`]
    let reading = std::cell::Cell::new(0u64);
    let last_page = std::cell::Cell::new(0u64);
    let paging = |step: Step| step == Step::MissingRecords || TIMED_STEPS.contains(&step);
    let late = |step: Step| {
        let Some(elapsed) = began.and_then(|b| system.millis().map(|n| n.saturating_sub(b))) else {
            return false;
        };
        if step == Step::MovedDocuments {
            elapsed >= crate::follow::FOLLOW_MILLIS
        } else if paging(step) {
            let window = PAGING_MILLIS
                .min(AFTER_WORK_SPAN.saturating_sub(reading.get()) / 2)
                .max(MIN_WRITE_MILLIS);
            elapsed.saturating_sub(reading.get()) >= window || elapsed >= CALL_MILLIS
        } else {
            elapsed >= SECTION_MILLIS
        }
    };
    // the step of the last page read: the read time of a page says nothing about another step's
    let page_step: std::cell::Cell<Option<Step>> = std::cell::Cell::new(None);
    // before a page of a paging step: the first page of a step is read only while the call is
    // within [`PAGING_MILLIS`] (its search may take seconds, whatever the last step's took); a
    // further page of the same step only when it would not take the call past [`CALL_MILLIS`],
    // as long as the last one took
    let no_room = |step: Step| {
        paging(step)
            && began.is_some_and(|b| {
                system.millis().is_some_and(|n| {
                    let elapsed = n.saturating_sub(b);
                    if page_step.get() == Some(step) {
                        elapsed + last_page.get() >= CALL_MILLIS
                    } else {
                        elapsed >= PAGING_MILLIS
                    }
                })
            })
    };
    // pages read in this call: a call that read a page ends once its time is up, also when the
    // pages found nothing to do (a step whose search passes over many objects, or empty steps)
    let mut pages = 0usize;
    loop {
        // the report too waits for a call of its own once the time is up
        if cursor.step == Step::Report {
            if (used > 0 || pages > 0) && late(cursor.step) {
                return Ok(Some(cursor));
            }
            return report(system, run, cursor, began);
        }
        let (docs, bytes) = budget(cursor.step);
        let docs = run.limit.map_or(docs, |l| docs.min(l));
        if used >= docs || md_bytes >= bytes || ((used > 0 || pages > 0) && (late(cursor.step) || no_room(cursor.step))) {
            return Ok(Some(cursor));
        }
        pages += 1;
        // the clock only where the reading counts apart
        let page_began = if paging(cursor.step) { system.millis() } else { None };
        let (type_, filter) = cursor.step.query();
        let mut q = json!({ "limit": (docs - used).min(page_size(cursor.step)) });
        if let Some(w) = filter {
            q["where"] = json!(w);
        }
        if let Some(a) = &cursor.after {
            q["after"] = json!(a);
        }
        // the step `missingRecords` reads the documents of its page from the page itself, not one
        // by one, and without their references: the kernel reads every end of every document for
        // them (with read checks of their targets), which on documents with many references took
        // longer than the call's time for one page
        let views = cursor.step == Step::MissingRecords;
        let page = step_host(system, readers, cursor.step).query(type_, &q)?;
        let ids: Vec<String> = page
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
            .collect();
        let read: HashMap<String, Value> = if views {
            page.get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.get("id").and_then(Value::as_str).map(|i| (i.to_string(), v.clone())))
                .collect()
        } else {
            HashMap::new()
        };
        let next = page.get("next").and_then(Value::as_str).map(String::from);
        // objects of the page the step knows to write nothing: handled whatever the time, so that
        // a call that took its time to read the page still gets through the page
        let free: HashSet<String> = if views { missing_page(system, run, &read)? } else { HashSet::new() };
        // the marks: a final one passes its object over in every step, a lower one counts the
        // real failures so far; a mark deleted in this call counts no more
        // the marks of reader assignments the update passed over in a protected room are no
        // failures: `retryFailed` leaves them, the catch-up at the start of a run deletes them
        // (every mark with the update's step and cause, whoever made it: a mark that only converts
        // when the carrier made it stays too, safe rather than tidy; one with another cause is no
        // record of the update, and `retryFailed` deletes it as any other)
        let mut deferred: HashSet<String> = HashSet::new();
        let marks: HashMap<String, Mark> = if cursor.step == Step::ClearFailures {
            for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
                if attribute(v, UPGRADE_FAILURE, "step").and_then(Value::as_str) == Some(crate::seats::DEFERRED_STEP)
                    && attribute(v, UPGRADE_FAILURE, "cause").and_then(Value::as_str) == Some(crate::protection::PROTECTED)
                    && let Some(m) = v.get("id").and_then(Value::as_str)
                {
                    deferred.insert(m.to_string());
                    continue;
                }
                if let Some(o) = attribute(v, UPGRADE_FAILURE, "objectId").and_then(Value::as_str) {
                    run.cleared.insert(o.to_string());
                }
            }
            HashMap::new()
        } else {
            marks_among(system, &ids)?
                .into_iter()
                .filter(|(i, _)| !run.cleared.contains(i))
                .collect()
        };
        // the marks of the update among the page's assignments, read here: an error reading them
        // fails the call as itself, not one of the assignments
        if cursor.step == Step::CatchUpReaders {
            run.deferred_marks = crate::seats::deferred_marks_among(system, &ids)?;
            // likewise the rooms of scan sources that are no channels yet, once per call
            if run.source_rooms.is_none() && !ids.is_empty() {
                run.source_rooms = Some(crate::seats::pending_source_rooms(system)?);
            }
        }
        if let Some(a) = page_began
            && let Some(b) = system.millis()
        {
            let took = b.saturating_sub(a);
            reading.set(reading.get() + took);
            last_page.set(took);
        }
        page_step.set(Some(cursor.step));
        for id in &ids {
            if used >= docs || (used > 0 && (md_bytes >= bytes || (!free.contains(id) && late(cursor.step)))) {
                return Ok(Some(cursor));
            }
            // a slow search leaves the kernel less time for the filing rule of the links
            if cursor.step == Step::Channels && reading.get() >= SLOW_READ_MILLIS && run.report.channels_linked >= LINKS_PER_SLOW_CALL {
                return Ok(Some(cursor));
            }
            if deferred.contains(id) {
                cursor.after = Some(id.clone());
                continue;
            }
            let mark = marks.get(id);
            let step = cursor.step;
            if stop_at(&mut cursor, run, step, id) {
                cursor.after = Some(id.clone());
                return Ok(Some(cursor));
            }
            if mark.is_some_and(|m| m.tries >= MAX_TRIES) {
                run.report.fail(id);
            } else if cursor.step == Step::MovedChannels && cursor.open_steps.contains(&Step::MovedDocuments) {
                // documents of moved channels left open in this pass: the rooms stay recorded,
                // and the channel stays open for the next pass
                cursor.open.add(id);
                if !cursor.open_steps.contains(&Step::MovedChannels) {
                    cursor.open_steps.push(Step::MovedChannels);
                }
            } else {
                let moved = run.moved;
                run.pass = cursor.pass;
                run.section_used = used;
                run.current = Some((cursor.step, mark.map_or(0, |m| m.tries)));
                let (bytes, stuck) = handle(system, readers, rooms, run, cursor.step, id, read.get(id))
                    .map_err(|e| failed(cursor.pass, cursor.step, id, mark.map_or(0, |m| m.tries), e))?;
                // to be taken up by a call of its own: the section ends before it
                if std::mem::take(&mut run.defer) {
                    return Ok(Some(cursor));
                }
                md_bytes += bytes;
                if run.moved > moved {
                    cursor.progress = true;
                }
                // counted in the first pass only, which runs every step once
                if stuck && cursor.pass == 1 {
                    cursor.unmigratable.add(id);
                }
                // left open for the next pass: its step runs again there, and a later step that
                // waits for it (`movedChannels`) passes its objects over in this pass
                if std::mem::take(&mut run.left_open) {
                    cursor.open.add(id);
                    if !cursor.open_steps.contains(&cursor.step) {
                        cursor.open_steps.push(cursor.step);
                    }
                }
                // done in the step that failed before: the mark goes
                if let Some(m) = mark.filter(|m| m.step == cursor.step.name()) {
                    clear_mark(system, run, &m.id)?;
                }
                // the queued writes go once an order is full; the time is checked before the
                // next object
                if batch_full(run) {
                    flush(system, run, &start)?;
                }
            }
            used += 1;
            cursor.after = Some(id.clone());
            if std::mem::take(&mut run.close) {
                return Ok(Some(cursor));
            }
        }
        match next {
            Some(n) if ids.is_empty() => cursor.after = Some(n),
            Some(_) => {}
            // the step's writes go before the next step searches
            None => match flush(system, run, &start)
                .and_then(|_| settle_gone(system, readers, run, cursor.step))
                .and(Ok(cursor.next_step()))?
            {
                // the end of a pass: another one, over the steps that left objects open, when this
                // one left objects open and moved something over (or counted a real failure below
                // the final count), up to [`MAX_PASSES`]; else the report, which reads in a call of
                // its own after a call that handled objects
                Some(Step::Report)
                    if cursor.open.count > 0 && cursor.progress && !cursor.next_steps().is_empty() && cursor.pass < MAX_PASSES =>
                {
                    cursor = cursor.next_pass();
                }
                Some(Step::Report) if used > 0 => return Ok(Some(cursor.advance(Step::Report))),
                Some(Step::Report) => cursor = cursor.advance(Step::Report),
                Some(s) => cursor = cursor.advance(s),
                None => return Ok(None),
            },
        }
    }
}

/// The objects and bytes of texts a section handles in `step`.
fn budget(step: Step) -> (usize, usize) {
    match step {
        Step::Mdplain => (MDPLAIN_DOCUMENTS_PER_SECTION, MDPLAIN_BYTES_PER_SECTION),
        Step::MissingRecords => (SCAN_DOCUMENTS_PER_SECTION, MD_BYTES_PER_SECTION),
        s if TIMED_STEPS.contains(&s) => (TIMED_OBJECTS_PER_SECTION, MD_BYTES_PER_SECTION),
        _ => (DOCUMENTS_PER_SECTION, MD_BYTES_PER_SECTION),
    }
}

/// The objects one query of `step` asks for: a call's whole budget (since 0.8.0-alpha.3 also in
/// the steps that page on with the time, [`TIMED_STEPS`], up to 0.8.0-alpha.2 pages of
/// [`DOCUMENTS_PER_SECTION`]): on a large stock a query costs about as much for 500 objects as for
/// 50, and a call goes on after the last object it handled.
fn page_size(step: Step) -> usize {
    budget(step).0
}

/// Deletes a mark whose object came through in the step the mark names, read first: its task part
/// is detached in the same order before the delete.
/// A mark a live reference points at stays, counted in `referenced`.
fn clear_mark(system: &dyn Host, run: &mut Run, mark: &str) -> Result<(), String> {
    if !delete_unreferenced(system, run, task::read_delete_ops(system, mark)?)? {
        return Ok(());
    }
    run.report.failures_cleared += 1;
    Ok(())
}

/// The step `clearFailures` (`retryFailed`) at one mark: a final mark carries the task of its
/// role, detached first, in the same order; a mark a live reference points at stays.
///
/// The questions about references are budgeted per call ([`crate::blocked::QUESTIONS`]), one or
/// more per mark. A mark the budget does not reach, or leaves not proven free, waits for the next
/// call: the section ends before it (`defer`), so the position stays in front of it and the next
/// call of the same run clears it. Up to 0.8.0-alpha.3 such a mark stayed while the position moved
/// past the whole page, and only a new run with `retryFailed` found it again.
fn clear_failure(system: &dyn Host, run: &mut Run, id: &str) -> Result<(), String> {
    if crate::blocked::left() == Some(0) && run.section_used > 0 {
        run.defer = true;
        return Ok(());
    }
    let (ops, referenced) = crate::blocked::guard(system, task::read_delete_ops(system, id)?)?;
    if referenced.items.is_empty() && !referenced.unsure.is_empty() && run.section_used > 0 {
        run.defer = true;
        return Ok(());
    }
    run.report.referenced.extend(referenced);
    let deletes = task::deletions(&ops) > 0;
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    if deletes {
        run.report.failures_cleared += 1;
    }
    Ok(())
}

/// `ops` in one order as `system`, without the deletions live references stand in the way of
/// ([`crate::blocked::guard`]; counted in `referenced`); whether anything was deleted.
fn delete_unreferenced(system: &dyn Host, run: &mut Run, ops: Vec<Value>) -> Result<bool, String> {
    let (ops, referenced) = crate::blocked::guard(system, ops)?;
    run.report.referenced.extend(referenced);
    let deletes = task::deletions(&ops) > 0;
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(deletes)
}

/// Whether `id` in `step` is the object a failed call failed on: then it is passed over and
/// counted as open in this pass, and the call ends after it.
fn stop_at(cursor: &mut Cursor, run: &mut Run, step: Step, id: &str) -> bool {
    let pass = cursor.pass;
    let Some(u) = cursor.until.take_if(|u| u.pass == pass && u.step == step && u.id == id) else {
        return false;
    };
    if u.unmarked {
        run.report.failures_unmarked += 1;
        if run.report.unmarked_ids.len() < MAX_FAILED_IDS {
            run.report.unmarked_ids.push(id.to_string());
        }
    }
    // a final mark counts the object as failed (the report reads it), not as open; the step
    // runs again in the next pass
    if !u.is_final {
        cursor.open.add(id);
        if !cursor.open_steps.contains(&step) {
            cursor.open_steps.push(step);
        }
    }
    if u.marked {
        cursor.progress = true;
    }
    true
}

/// The error of a call in which handling the object `id` failed: nothing of the call is written
/// (the kernel aborts the whole order), and `next` starts from where the call began and stops at
/// `id`. A lock or a version conflict ([`PASSING`]) is no failure of the object; any other error is
/// a real failure, and `next` carries it with the count so far (`tries` of its mark plus one), so
/// that the next call marks it.
fn object_failed(start: &Cursor, pass: u32, step: Step, id: &str, tries: u64, cause: String) -> String {
    let mut retry = start.clone();
    let cause = serde_json::from_str::<Value>(&cause).unwrap_or(Value::String(cause));
    let error_id = cause.get("error_id").and_then(Value::as_str).unwrap_or("").to_string();
    // `roomKindLater` refused with `room.kind_fixed`: likely a kernel without the feature
    // `room-kind-later`, or one that did not take the room as created by the carrier `rooms` (the
    // module checked the room's creator and that it has no kind before). No failure of the
    // channel: `next` goes on from where the call began without the option, as a run without it,
    // and no mark is written
    if step == Step::CatchUpSeats && start.kind_later && error_id == "room.kind_fixed" {
        retry.kind_later = false;
        return error(
            "dms.upgrade_object_failed",
            "the kernel refused a channel room its kind outside a lifecycle hook; nothing of this call was written",
            json!({ "id": id, "step": step.name(), "cause": cause, "next": retry.to_state(), "roomKindLater": false,
                    "hint": "likely the kernel lacks the feature room-kind-later (GET /v1/version lists it from kernel 0.13.0-beta.7 on), or it did not take the room as created by the carrier rooms; the run goes on without the option: call upgradeStock again with this next, without giving roomKindLater again; such rooms get their kind at the module's next activation or update" }),
        );
    }
    // a mark that could not be deleted is not marked in turn: it stays, and stays open
    let passing = PASSING.contains(&error_id.as_str()) || step == Step::ClearFailures;
    let tries = (tries + 1).min(MAX_TRIES);
    retry.until = Some(Until {
        pass,
        step,
        id: id.to_string(),
        marked: false,
        unmarked: false,
        is_final: !passing && tries >= MAX_TRIES,
    });
    retry.failure = (!passing).then(|| Failure {
        step,
        id: id.to_string(),
        cause: error_id,
        tries,
    });
    let hint = if passing {
        "call upgradeStock again with this next: it goes on after the object, and a later pass tries it again"
    } else {
        "call upgradeStock again with this next: it counts the failure at the object's mark and goes on after it; after three failures the object is passed over until a run with retryFailed"
    };
    let mut params = json!({ "id": id, "step": step.name(), "cause": cause, "next": retry.to_state(), "hint": hint });
    if let Some(f) = &retry.failure {
        params["tries"] = json!(f.tries);
    }
    error(
        "dms.upgrade_object_failed",
        "bringing one object over failed; nothing of this call was written",
        params,
    )
}

/// The reference ends the steps `channels` and `rooms` read of a document: its channel, source and
/// release, and the ends its followers are at.
const PLACE_ENDS: [&str; 7] = [
    END_CHANNEL,
    END_SOURCE,
    crate::END_RELEASED_FROM,
    crate::END_PARTS,
    crate::END_IMAGES,
    crate::END_LOOSE_IMAGES,
    crate::END_LOOSE_PARTS,
];

/// One document of a step (its view as the step's page brought it, if it did); returns the bytes of
/// texts read and whether the step found the object but cannot bring it over (it wrote nothing,
/// and the object stays in the step's search).
fn handle(
    system: &dyn Host,
    readers: Option<&dyn Host>,
    rooms: Option<&dyn Host>,
    run: &mut Run,
    step: Step,
    id: &str,
    read: Option<&Value>,
) -> Result<(usize, bool), String> {
    if step == Step::ClearFailures {
        return clear_failure(system, run, id).map(|_| (0, false));
    }
    // the assignments are read as `readers`, not as `system`
    if step == Step::CatchUpReaders {
        return match readers {
            Some(r) => catch_up_reader(system, r, run, id).map(|_| (0, false)),
            None => Ok((0, false)),
        };
    }
    // the view as the step's page brought it, else read now: for the steps `channels` and `rooms`
    // with the ends they look at only (a mail has many more, each costs its targets' read checks)
    let view = match read {
        Some(v) => v.clone(),
        None => match if matches!(step, Step::Channels | Step::Rooms) {
            system.get_with(id, &PLACE_ENDS)
        } else {
            system.get(id)
        } {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => return Ok((0, false)),
            Err(e) => return Err(e),
        },
    };
    match step {
        Step::RenderRecords => render_record(system, run, id, &view).map(|s| (0, s)),
        Step::UnpackAttempts => unpack_record(system, run, id, &view, true).map(|s| (0, s)),
        Step::UnpackStates => unpack_record(system, run, id, &view, false).map(|s| (0, s)),
        Step::MissingRecords => missing_records(system, run, id, &view).map(|s| (0, s)),
        Step::ArchiveHashes => archive_hash(system, run, id, &view).map(|s| (0, s)),
        Step::OpenRuns | Step::UnpackPending | Step::UnpackLogs => unpack_types(system, run, step, id, &view).map(|s| (0, s)),
        Step::Mdplain => mdplain(system, run, id, &view).map(|b| (b, false)),
        Step::CatchUpChannels => catch_up_channel(system, run, id, &view).map(|_| (0, false)),
        Step::CatchUpSeats => catch_up_seats(system, readers.unwrap_or(system), rooms, run, id, &view).map(|_| (0, false)),
        Step::Channels => channel_link(system, run, id, &view).map(|s| (0, s)),
        Step::Rooms => room_step(system, run, id, &view).map(|s| (0, s)),
        Step::MovedDocuments => moved_document_step(system, run, id, &view).map(|s| (0, s)),
        Step::MovedChannels => moved_channel_step(system, run, id).map(|s| (0, s)),
        Step::ContentHash => content_hash_step(system, run, id, &view).map(|s| (0, s)),
        Step::ContentPending => pending_step(system, run, id).map(|s| (0, s)),
        Step::ChannelFaults => fault_step(system, run, id, &view).map(|s| (0, s)),
        Step::InputRenderRecords => input_step(system, run, RENDER_RECORD, id, &view).map(|s| (0, s)),
        Step::InputUnpackRecords => input_step(system, run, UNPACK_RECORD, id, &view).map(|s| (0, s)),
        Step::TaskChannels | Step::TaskRenderRecords | Step::TaskUnpackRecords | Step::TaskMarks => {
            task_step(system, run, step, id, &view).map(|s| (0, s))
        }
        Step::ClearFailures | Step::CatchUpReaders | Step::Report => Ok((0, false)),
    }
}

/// The step `catchUpSeats` (since 0.8.0-alpha.5): at the room of a channel the module made that has
/// the kind, the holders of the renamed seats move to the new ones, as the update hook moves them
/// ([`crate::seats::move_seats`]): what the hook passed over in a protected room, once the
/// protection is lifted. A room still protected is counted (`caughtUp.seats.protected`). A write
/// that fails anyway fails the channel as in every step. A room without a kind gets it first where
/// the run has the carrier `rooms` (`roomKindLater`, since 0.8.0-alpha.7: [`catch_up_kind`]).
fn catch_up_seats(
    system: &dyn Host,
    accounts: &dyn Host,
    rooms: Option<&dyn Host>,
    run: &mut Run,
    id: &str,
    view: &Value,
) -> Result<(), String> {
    let Some(room) = crate::channel::Channel::of(view).and_then(|c| c.room) else {
        return Ok(());
    };
    if !crate::channel::is_dms_room(system, &room) {
        return Ok(());
    }
    let rv = match system.get(&room) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    match (
        attribute(&rv, crate::ROOM, "kind")
            .and_then(Value::as_str)
            .filter(|k| !k.is_empty()),
        rooms,
    ) {
        (Some(crate::KIND_CHANNEL), _) => {}
        (None, Some(rooms)) => return catch_up_kind(system, accounts, rooms, run, id, view, &room, &rv),
        // a kind of another module: the kind of a room is fixed once set (the kernel would answer
        // `room.kind_fixed`), so it is left, and counted where the run gives kinds
        (Some(_), Some(_)) => {
            run.report.caught_kinds.foreign += 1;
            return Ok(());
        }
        _ => return Ok(()),
    }
    let before = run.report.caught_seats.moved;
    crate::seats::move_seats(system, accounts, &room, &mut run.report.caught_seats)?;
    if run.report.caught_seats.moved > before {
        run.moved += 1;
    }
    Ok(())
}

/// What the step `catchUpSeats` did about the kinds of channel rooms in a run with
/// `roomKindLater` (since 0.8.0-alpha.7): rooms that got the kind `dms:channel`, rooms still
/// protected (the room or a room of the channel), rooms with a kind of another module, and rooms
/// the carrier `rooms` did not create (the kernel lets only the creator give the kind outside a
/// lifecycle hook, and a room keeps a kind once set: `room.kind_fixed` for both; the latter wait
/// for the next activation or update). Counts only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KindsCaught {
    pub set: u64,
    pub protected: u64,
    pub foreign: u64,
    pub not_own: u64,
}

impl KindsCaught {
    pub fn to_json(&self) -> Value {
        json!({ "set": self.set, "protected": self.protected, "foreign": self.foreign, "notOwn": self.not_own })
    }

    /// Rooms still without the kind `dms:channel`: work the run shows as pending.
    fn pending(&self) -> u64 {
        self.protected + self.foreign + self.not_own
    }
}

/// A channel room the update hook left without its kind (it was protected then), in a run with
/// `roomKindLater`: once no protection stands in the way, the carrier `rooms`, which created the
/// room, gives it the kind `dms:channel` as the hook does (the same `update`, kernel feature
/// `room-kind-later`). As in the hook, the readers the channel named are read first (the kernel
/// then writes `channelReaders` from the seat), those without an assignment counted as named (an
/// assignment of `dms:sourceReader` the update marked for conversion counts, as in the hook), and
/// the former list of a scan source is unlinked after the kind is set; the holders of reader
/// assignments take the seat in the step `catchUpReaders`, which follows. Checked before anything
/// is written, as a refusal of the kernel would undo the whole call: a frozen room keeps its data;
/// a room or a room of the channel still protected is counted as `protected`; a room another
/// identity created is counted as `notOwn` and waits for the next activation or update.
#[allow(clippy::too_many_arguments)]
fn catch_up_kind(
    system: &dyn Host,
    accounts: &dyn Host,
    rooms: &dyn Host,
    run: &mut Run,
    id: &str,
    view: &Value,
    room: &str,
    rv: &Value,
) -> Result<(), String> {
    if is_frozen(rv) {
        return Ok(());
    }
    let kinds = &mut run.report.caught_kinds;
    if crate::protection::protected_by(&[rooms, system], room)?.is_some()
        || crate::protection::first_protected(&[system, rooms], &crate::view::rooms_of(view))?.is_some()
    {
        kinds.protected += 1;
        return Ok(());
    }
    if !crate::loose::is_carriers(rv, &rooms.me()?) {
        kinds.not_own += 1;
        return Ok(());
    }
    let list = crate::seats::former_list(system, id, view)?;
    let named = crate::seats::named_readers(system, id, view, &list)?;
    crate::seats::note_named_deferred(system, accounts, room, &named, &mut run.report.caught_readers)?;
    rooms.order(&json!([{ "op": "update", "id": room, "types": { crate::ROOM: { "kind": crate::KIND_CHANNEL } } }]))?;
    run.report.caught_kinds.set += 1;
    run.moved += 1;
    crate::channel::unlink_former_list(system, id, room, &list)?;
    Ok(())
}

/// The step `catchUpChannels` (since 0.8.0-alpha.4): a scan source the update hook passed over
/// (it lay in a protected room) becomes a channel, as the hook makes one; a scan source that is a
/// channel already, a frozen one and one still in a protected room are passed over (the last
/// counted as `protected` in `caughtUp`, which shows it as work still pending; any protected room
/// counts, as in the hook). A write that fails
/// anyway fails the object as in every step (its mark, three tries).
fn catch_up_channel(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<(), String> {
    if !has_type(view, crate::SCAN_SOURCE) || has_type(view, CHANNEL) || is_frozen(view) {
        return Ok(());
    }
    if crate::protection::first_protected(&[system], &crate::view::rooms_of(view))?.is_some() {
        run.report.caught_protected += 1;
        return Ok(());
    }
    let (ops, _) = crate::channel::scan_source_ops(system, id, view)?;
    system.order(&json!(ops))?;
    run.report.caught_channels += 1;
    run.moved += 1;
    Ok(())
}

/// The step `catchUpReaders` (since 0.8.0-alpha.4) at one reader assignment of an earlier
/// version, as the readers phase of the update hook handles it ([`crate::seats::former_page`]): at
/// a channel's room with the kind its holder takes the seat (checked first), then the assignment
/// ends; an assignment of `dms:sourceReader` the hook marked ([`crate::seats::Deferred`]) is
/// converted as on an update from before 0.7.0-alpha.12, and its mark goes. One still in a
/// protected room, at a channel's room without its kind, or at the room of a scan source that is
/// no channel yet, is passed over. The marks are read per page of assignments (in
/// [`section_inner`], so that an error reading them fails the call, not the assignment); those of
/// assignments gone go at the end of the step ([`settle_gone`]). Like every run of the hook, this also
/// converts an assignment of `dms:channelReader` made by hand since the update: the seat keeps who
/// reads. A write that fails fails the object as in every step.
fn catch_up_reader(system: &dyn Host, readers: &dyn Host, run: &mut Run, id: &str) -> Result<(), String> {
    let marks: HashMap<String, String> = run
        .deferred_marks
        .get_key_value(id)
        .map(|(a, m)| (a.clone(), m.clone()))
        .into_iter()
        .collect();
    let mut deferred = crate::seats::Deferred {
        marked: marks.keys().cloned().collect(),
        marks: marks.clone(),
        source_rooms: run.source_rooms.take(),
        ..crate::seats::Deferred::default()
    };
    let r = &mut run.report.caught_readers;
    let before = (r.seated, r.ended, r.converted);
    let done = crate::seats::former_page(system, readers, &[id.to_string()], &|| false, false, r, &mut deferred);
    run.source_rooms = deferred.source_rooms.take();
    done?;
    if (r.seated, r.ended, r.converted) != before {
        run.moved += 1;
    }
    let settled = crate::seats::settle_deferred(system, &marks, &deferred.settled)?;
    run.report.caught_marks += settled.deleted;
    run.report.caught_readers.marks_referenced += settled.left;
    if settled.deleted > 0 {
        run.deferred_marks.remove(id);
    }
    Ok(())
}

/// At the end of the step `catchUpReaders`: the marks of the update whose assignments are gone go
/// ([`crate::seats::settle_gone_deferred`]), also when the step found no assignment to handle.
fn settle_gone(system: &dyn Host, readers: Option<&dyn Host>, run: &mut Run, step: Step) -> Result<(), String> {
    if step != Step::CatchUpReaders {
        return Ok(());
    }
    let Some(readers) = readers else { return Ok(()) };
    let began = run.section_began;
    let late = || began.is_some_and(|b| system.millis().is_some_and(|n| n.saturating_sub(b) >= SECTION_MILLIS));
    let settled = crate::seats::settle_gone_deferred(system, readers, &late)?;
    run.report.caught_marks += settled.deleted;
    run.report.caught_readers.marks_referenced += settled.left;
    Ok(())
}

/// Step 5: `channel` from `source` at a document that is not frozen and was not released from a
/// channel (`releasedFrom`); returns whether the step cannot bring it over (its source is no
/// channel, it lists more than one source, or it is frozen after all).
fn channel_link(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    if is_frozen(view) || !listed(view, END_CHANNEL).is_empty() {
        return Ok(is_frozen(view));
    }
    // a document released from its channel left it on purpose: it is not filed back by its source
    if !listed(view, crate::END_RELEASED_FROM).is_empty() {
        return Ok(false);
    }
    let sources = listed(view, END_SOURCE);
    let Some(source) = crate::view::sole(view, END_SOURCE) else {
        // more than one source (a second link standing inside an order) is brought over by no one
        if sources.len() > 1 {
            run.report.channels_source_not_channel += 1;
        }
        return Ok(sources.len() > 1);
    };
    // a document with a type of another module cannot be told by its view here (the carrier reads
    // only the module's own types); since 0.7.0-alpha.17 the carrier may place every type, so it
    // is linked and the filing rule places it like any document of the channel (the rule is the
    // kernel's and may move such documents)
    let (is_channel, room) = channel_read(system, run, &source)?;
    if !is_channel {
        run.report.channels_source_not_channel += 1;
        return Ok(true);
    }
    // the filing rule places a document of a channel into the channel's room and refuses the
    // order when the channel has none (`placement.no_target`): such a document keeps only `source`
    if room.is_none() {
        run.report.channels_without_room += 1;
        return Ok(true);
    }
    // the link makes the filing rule place the document into the channel's room and take it out
    // of the module room; its parts and images lie in the channel's room through it but keep their
    // own placements in the module room, which end in the same order ([`fits`])
    let room = room.unwrap_or_default();
    let Some((n, follow)) = fits(system, run, id, view, &room)? else {
        if run.defer {
            return Ok(false);
        }
        run.report.channels_too_many_parts += 1;
        return Ok(true);
    };
    let mut ops = vec![json!({ "op": "link", "reference": LINK_CHANNEL, "from": id, "to": source })];
    ops.extend(follow);
    queue(run, id, ops, n);
    run.report.channels_linked += 1;
    Ok(false)
}

/// Step 6: a document of a channel outside its channel's room is placed there; returns whether
/// the step cannot bring it over (frozen after all). A channel without a room leaves it in place.
fn room_step(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    // frozen documents are left; a document with a type of another module (not in the carrier's
    // view) is placed too since 0.7.0-alpha.17, as the filing rule would place it: the carrier may
    // place every type
    if is_frozen(view) {
        return Ok(true);
    }
    let Some(channel) = crate::view::sole(view, END_CHANNEL) else {
        return Ok(false);
    };
    let (_, room) = channel_read(system, run, &channel)?;
    // a channel without a room keeps its documents in the module room: nothing to bring over
    let Some(room) = room else {
        run.report.rooms_without_room += 1;
        return Ok(false);
    };
    if crate::view::rooms_of(view).contains(&room) {
        return Ok(false);
    }
    // the kernel moves the parts and images along with the document, outside the module's clock,
    // and their own placements in the module room end in the same order ([`fits`]): a document
    // with many goes in a call of its own, one with very many is left for `adoptChannel` or `file`
    let Some((n, follow)) = fits(system, run, id, view, &room)? else {
        if run.defer {
            return Ok(false);
        }
        run.report.rooms_too_many_parts += 1;
        return Ok(true);
    };
    let mut ops = vec![json!({ "op": "place", "id": id, "room": room })];
    ops.extend(follow);
    queue(run, id, ops, n);
    run.report.rooms_placed += 1;
    Ok(false)
}

/// Step 6a, `movedDocuments` (since 0.7.0-alpha.6): a document of a channel that keeps rooms of
/// earlier moves (`formerRooms`) loses its own placements there, as `adoptChannel` ends them
/// ([`crate::channel::end_former`]); since 0.7.0-alpha.19 its parts, images and loose objects at
/// every level leave those rooms in the same order ([`crate::follow`]; before, only its loose
/// objects were aligned, up to 50 movements, the rest counted as `looseLeft`, which stays 0 now).
/// The followers of one document take at most [`crate::follow::FOLLOW_READS`] reads and
/// [`crate::follow::FOLLOW_MOVES`] movements, and stop once the section's time is up: what is
/// planned goes, and the document stays open for the next pass (each pass starts its walk from the
/// document again). A document left (a part, a type of another module, a view without placements,
/// a follower the module cannot move, also after earlier passes moved some of its followers)
/// stays open as well. While a document of the pass is open, step 6b keeps `formerRooms` of every
/// moved channel, so the old rooms stay known for a later pass, a later run or `adoptChannel` with
/// the channel's room. Frozen documents too. `documents` counts a document once its move is
/// through, `skipped` the documents left in the first pass. Returns `false`: what is left is open,
/// not unmigratable.
fn moved_document_step(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    let Some(channel) = crate::view::sole(view, END_CHANNEL) else {
        return Ok(false);
    };
    let Some((cv, ch)) = crate::channel::read_channel(system, &channel) else {
        return Ok(false);
    };
    let Some(room) = ch.room else {
        return Ok(false);
    };
    let former = crate::channel::former_rooms(&cv);
    let began = run.section_began.or_else(|| system.millis());
    let budget = std::cell::RefCell::new(crate::follow::Budget::new(
        system,
        began,
        crate::follow::FOLLOW_MILLIS,
        crate::follow::FOLLOW_READS,
        crate::follow::FOLLOW_MOVES,
    ));
    let seen = std::cell::RefCell::new(HashSet::new());
    let following = crate::channel::Following {
        budget: &budget,
        seen: &seen,
        resume: None,
        filed_at: &room,
    };
    let (outcome, rest) = crate::channel::end_former(system, id, Some(view), &room, &former, Some(following))?;
    let partial = rest.is_some();
    match outcome {
        crate::channel::Former::Nothing => {}
        crate::channel::Former::Skipped => {
            // counted in the first pass only: a later pass meets the same document again
            if run.pass == 1 {
                run.report.moved_skipped += 1;
            }
            run.left_open = true;
        }
        crate::channel::Former::Moved { ops, .. } => {
            order(system, run, ops)?;
            // counted once, when its move is through (a walk cut short goes on in a later pass)
            if !partial {
                run.report.moved_documents += 1;
            }
        }
    }
    // a document left, or followers not all brought over: open, so the channel keeps the old
    // rooms in `formerRooms` in this pass, and a later pass (or a repeat of `adoptChannel`)
    // goes on
    if partial {
        run.left_open = true;
    }
    Ok(false)
}

/// Step 6b, `movedChannels` (since 0.7.0-alpha.6): `formerRooms` of a channel is emptied, once
/// step 6a left no document open in this pass (the section passes the channel over otherwise and
/// leaves it open).
fn moved_channel_step(system: &dyn Host, run: &mut Run, id: &str) -> Result<bool, String> {
    order(
        system,
        run,
        vec![json!({ "op": "update", "id": id, "types": { CHANNEL: { crate::channel::FORMER_ROOMS: null } } })],
    )?;
    run.report.moved_channels += 1;
    Ok(false)
}

/// The step `contentHash` (since 0.6.0-alpha.3): removes `contentHash` (`sha256:…`) from a
/// document that is not frozen. Earlier versions kept the duplicate key there, a copy of the
/// kernel's content hash that a redaction does not rewrite; duplicates are now found by the
/// kernel's `_content.sha256`. Only the current version changes: earlier versions keep the value
/// until a redaction. A frozen document keeps it (returns that the step cannot bring it over).
/// Since 0.8.0-alpha.7 the step's filter (`upgradeContentHash`) finds only values with the prefix
/// [`crate::HASH_PREFIX`]; a hash of another method belongs to the module that wrote it and is no
/// longer found. The branch for it stays as a guard (counted as `otherMethod`; it writes nothing
/// and so never starts another pass). It is 0 unless another module wrote a value that starts with
/// the prefix in another case: the kernel's `startsWith` ignores case, this check does not.
fn content_hash_step(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    if is_frozen(view) {
        return Ok(true);
    }
    match attribute(view, DOCUMENT, "contentHash").and_then(Value::as_str) {
        Some(h) if h.starts_with(crate::HASH_PREFIX) => {
            order(
                system,
                run,
                vec![json!({ "op": "update", "id": id, "types": { DOCUMENT: { "contentHash": null } } })],
            )?;
            run.report.content_hash_cleared += 1;
        }
        // left: no write, so no progress that would start another pass; it stays in the step's
        // search and counts as found but not brought over
        Some(h) if !h.is_empty() => {
            run.report.content_hash_other_method += 1;
        }
        _ => {}
    }
    Ok(false)
}

/// The step `contentPending` (since 0.6.0-alpha.5): a document with the mark of new content is
/// settled ([`crate::records::settle`]): records of a kind its current media type no longer has
/// are deleted (an unpacking record whose archive has parts is set `stale`), and the mark is
/// emptied once no record is left on earlier content. A document whose records still wait for a
/// drone writes nothing and stays in the step's search, not as unmigratable.
fn pending_step(system: &dyn Host, run: &mut Run, id: &str) -> Result<bool, String> {
    run.report.pending_documents += 1;
    let (ops, done) = crate::records::settle_ops(system, id, &[])?;
    if !ops.is_empty() {
        system.order(&crate::records::settle_order(ops, &[(id, &done)]))?;
        run.moved += 1;
    }
    run.report.referenced.extend(done.referenced.clone());
    run.report.pending_removed += done.removed;
    run.report.pending_staled += done.staled;
    run.report.pending_cleared += u64::from(done.cleared);
    Ok(false)
}

/// The step `inputSha256` (since 0.6.0-alpha.3): a rendering or unpacking record without
/// `inputSha256` gets the hash of the content its work is on: the document's deprecated
/// `contentHash` when it has one (earlier versions wrote it with the work), else the current
/// content. When `contentHash` differs from the current content, the content was replaced before
/// this version: the content hook's work for new content is done now (it reads the record as
/// unknown and the `contentHash` as the earlier content), and the record is filled with
/// `contentHash`, so that it is stale. Bound to the record's version. A record
/// whose document is gone or has no hash is left and counted, not as unmigratable.
fn input_step(system: &dyn Host, run: &mut Run, type_: &str, id: &str, view: &Value) -> Result<bool, String> {
    if type_ == RENDER_RECORD {
        run.report.input_render_records += 1;
    } else {
        run.report.input_unpack_records += 1;
    }
    if attribute(view, type_, "inputSha256")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
    {
        return Ok(false);
    }
    let Some(doc) = attribute(view, type_, "documentId").and_then(Value::as_str) else {
        run.report.input_without_content += 1;
        return Ok(false);
    };
    let document = match system.get(doc) {
        Ok(d) => d,
        Err(e) if is_not_found(&e) => {
            run.report.input_without_content += 1;
            return Ok(false);
        }
        Err(e) => return Err(e),
    };
    let Some(sha) = crate::view::content_sha(&document) else {
        run.report.input_without_content += 1;
        return Ok(false);
    };
    let legacy = attribute(&document, DOCUMENT, "contentHash")
        .and_then(Value::as_str)
        .and_then(|h| h.strip_prefix(crate::HASH_PREFIX))
        .filter(|h| !h.is_empty());
    // a mail's content is the mail module's: its records are filled, never replaced here (the
    // content hook leaves mails alone and would fill nothing, so the record would come back)
    let mut fill = sha;
    if let Some(l) = legacy.filter(|l| !l.eq_ignore_ascii_case(sha))
        && !is_frozen(&document)
        && !crate::view::is_mail(&document)
    {
        // the content hook's work for new content on the document (the mark, `md` ended), and the
        // record names the content its work is on: stale, it catches up with the next operation
        crate::content::on_content_at(system, &json!({ "id": doc }), run.now.as_deref())?;
        fill = l;
    }
    let ops = json!([{ "op": "update", "id": id, "types": { type_: { "inputSha256": fill } } }]);
    let body = match view.get("_version") {
        Some(v) => json!({ "ops": ops, "expectVersions": { id: v } }),
        None => ops,
    };
    system.order(&body)?;
    run.moved += 1;
    if fill == sha {
        run.report.input_filled += 1;
    } else {
        run.report.input_replaced += 1;
    }
    Ok(false)
}

/// The step `channelFaults` (since 0.7.0-alpha.1): a channel with the state `failing` or a fault
/// field of an earlier version gets its fault (`dms:ChannelFault`, from `lastError`, `errorRun` and
/// the times; a `failing` channel keeps at least three errors, so its task stays) and its refused
/// items (`dms:RejectedCases`) attached; the fields are emptied and `failing` becomes `active`, in
/// one order ([`crate::fault::legacy_ops`]). The channel then drops out of the step's search. A
/// fault without any time of its own takes the channel's creation (the time of the last report is
/// no longer declared since 0.7.0-alpha.1, so the kernel does not read it).
fn fault_step(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    run.report.faults_channels += 1;
    let fallback = view.get("created_at").and_then(Value::as_str).unwrap_or(FALLBACK_TIME).to_string();
    let (ops, done) = crate::fault::legacy_ops(id, view, &fallback, true);
    // bound to the version read: a report or an import that brought the channel over meanwhile
    // makes the order fail (`version.changed`), the call ends and the next pass finds the channel
    // in step or passes over it, as for any failing write
    if !ops.is_empty() {
        system.order(&crate::channel::at_version(view, Value::Array(ops)))?;
        run.moved += 1;
    }
    run.report.faults_attached += u64::from(done.fault);
    run.report.faults_rejected += u64::from(done.rejected);
    run.report.faults_activated += u64::from(done.activated);
    Ok(false)
}

/// The time of a fault of an earlier version that names none, on a channel without a report and
/// without a creation time in its view.
const FALLBACK_TIME: &str = "1970-01-01T00:00:00Z";

/// Counts what a task operation did.
fn count_task(run: &mut Run, outcome: task::Outcome) {
    use task::Outcome as O;
    match outcome {
        O::Attached => run.report.tasks_attached += 1,
        O::Updated => run.report.tasks_updated += 1,
        O::Detached => run.report.tasks_detached += 1,
        O::Foreign => run.report.tasks_foreign += 1,
        O::Blocked => run.report.tasks_blocked += 1,
        O::Denied => run.report.tasks_denied += 1,
        O::None => {}
    }
}

/// The step `tasks` (since 0.6.0-alpha.3), in four parts: channels with a fault whose room the
/// module made, rendering and unpacking records given up, and final failure marks get the task of their
/// role, or their subject brought up to date; nothing is written where the task is in step. A task
/// part of someone else is left and counted (`foreign`). Returns whether the step cannot bring the
/// object over (never: an object without a task of its own is no failure).
fn task_step(system: &dyn Host, run: &mut Run, step: Step, id: &str, view: &Value) -> Result<bool, String> {
    if run.deleted.contains(id) {
        return Ok(false);
    }
    let kind = match step {
        Step::TaskChannels => {
            run.report.tasks_channels += 1;
            task::Kind::Channel
        }
        Step::TaskRenderRecords => {
            run.report.tasks_render_records += 1;
            task::Kind::Render
        }
        Step::TaskUnpackRecords => {
            run.report.tasks_unpack_records += 1;
            task::Kind::Unpack
        }
        Step::TaskMarks => {
            run.report.tasks_marks += 1;
            task::Kind::Mark
        }
        _ => return Ok(false),
    };
    let (ops, outcome) = task::plan(system, kind, id, view);
    order(system, run, ops)?;
    count_task(run, outcome);
    Ok(false)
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

/// Writes the operations of a step, if any, and counts the order as moved over. Returns whether
/// it wrote nothing. Only steps whose writes take an object out of their search, for good, write
/// through it: steps 1, 2, 3, 5 and the others that bring an object over once; `mdplain` writes
/// on its own, and is no progress of a pass.
fn order(system: &dyn Host, run: &mut Run, ops: Vec<Value>) -> Result<bool, String> {
    if ops.is_empty() {
        return Ok(true);
    }
    system.order(&Value::Array(ops))?;
    run.moved += 1;
    Ok(false)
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
    // the content as read: existing records are taken to be on the current content
    if let Some(sha) = crate::view::content_sha(view) {
        values.insert("inputSha256".into(), json!(sha));
    }
    values.insert("mediaType".into(), json!(media));
    values.insert("hasMd".into(), json!(has_text(view, TEXT_MD)));
    let backlog = docling_after(|name| values.get(name).filter(|v| !v.is_null())) == Some(Queue::Current);
    if backlog {
        values.insert("doclingBacklog".into(), json!(true));
    }
    values
}

/// Step 1 for one document; returns whether it wrote nothing: a frozen document whose media type
/// gets no record, or whose record exists but is not linked to it.
fn render_record(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    if !has_type(view, RENDITION) {
        return Ok(false);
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
    order(system, run, ops)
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
    if let Some(sha) = crate::view::content_sha(view) {
        values.insert("inputSha256".into(), json!(sha));
    }
    if let Some(s) = state {
        values.insert("unpackState".into(), json!(s));
    }
    values
}

/// Step 2 for one document: from the query of old attempts (`attempts`) or of old states. A
/// document with an old attempt is handled with its attempt, state included. Returns whether it
/// wrote nothing (a frozen document that gets no record or has one not linked to it).
fn unpack_record(system: &dyn Host, run: &mut Run, id: &str, view: &Value, attempts: bool) -> Result<bool, String> {
    let attempt = has_type(view, UNPACK);
    let old = attribute(view, DOCUMENT, "unpackState").and_then(Value::as_str);
    if (!attempts && attempt) || (!attempt && old.is_none()) {
        return Ok(false);
    }
    let state = carried_unpack_state(old, attempt);
    let r = &mut run.report;
    let mut ops = vec![];
    if run.unpacked.contains(id) || !find_record_ids(system, UNPACK_RECORD, id)?.is_empty() {
        r.unpack_existing += 1;
    } else if (unpackable(record_media_type(view).as_deref()) || state == Some("stale")) && !is_frozen(view) {
        // since 0.7.0 a document that is not frozen gets the types of its state at once, in the
        // order that detaches the old attempt: no record in between
        let values = carried_unpack_values(view, id, state);
        let record = json!({ "parts": [{ "type": UNPACK_RECORD, "attributes": values }] });
        let current = crate::view::content_sha(view).filter(|_| !is_mail(view));
        if let Some(sha) = current.filter(|_| unpackable(record_media_type(view).as_deref())) {
            let at = |n: &str| attribute(&record, UNPACK_RECORD, n).and_then(Value::as_str);
            let closed = state.is_none() && matches!(at("unpackOutcome"), Some("ok" | "empty" | "skipped"));
            if closed && !has_type(view, UNPACK_LOG) {
                ops.push(crate::declared::attach(id, UNPACK_LOG, log_values(&record, sha)));
                r.types_logs += 1;
            } else if !closed
                && !has_failure(view)
                && let Some(op) = pending_for(id, view, sha)
            {
                ops.push(op);
                r.types_pending += 1;
            }
        }
        run.unpacked.insert(id.to_string());
        r.unpack_created += 1;
        match state {
            Some("waiting") => r.unpack_waiting += 1,
            Some("stale") => r.unpack_stale += 1,
            _ => {}
        }
    } else if unpackable(record_media_type(view).as_deref()) || state == Some("stale") {
        // a frozen document keeps its state, only read: the record of earlier versions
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
    order(system, run, ops)
}

/// The end of a document at its rendering record, and at its unpacking record (the ends of the
/// records' `document`).
const END_RENDER_RECORD: &str = "renderRecord";
const END_UNPACK_RECORD: &str = "unpackRecord";

/// What step 3 may want for a document by its view: its media type, whether a rendering record
/// (a renderable type without `md`, or a PDF or image) and whether unpacking work (an archive that
/// is not frozen and has no state of 0.7.0); `None` for a document that needs nothing (a mail, no
/// content, no media type a tool family handles, a record made in this call).
struct Wants {
    media: String,
    render: bool,
    unpack: bool,
}

fn record_wants(run: &Run, id: &str, view: &Value) -> Option<Wants> {
    if is_mail(view) || !view.get("content").is_some_and(Value::is_object) {
        return None;
    }
    let media = record_media_type(view)?;
    if run.rendered.contains(id) || run.unpacked.contains(id) {
        return None;
    }
    let render = renderable(Some(media.as_str())) && (!has_text(view, TEXT_MD) || DOCLING_AFTER_TYPES.contains(&media.as_str()));
    let unpack = unpackable(Some(media.as_str()))
        && !is_frozen(view)
        && !has_type(view, crate::UNPACK_PENDING)
        && !has_type(view, UNPACK_LOG)
        && !has_type(view, crate::UNPACK_FAILURE);
    (render || unpack).then_some(Wants { media, render, unpack })
}

/// Documents of the step's search a query asks for by `documentId` at once.
const RECORDS_PER_QUERY: usize = 200;

/// The documents among `ids` that have a record of `type_`, found by `documentId` in queries of
/// [`RECORDS_PER_QUERY`] documents (each paged to its end).
fn with_records(system: &dyn Host, type_: &str, ids: &[&String]) -> Result<HashSet<String>, String> {
    let mut out = HashSet::new();
    for chunk in ids.chunks(RECORDS_PER_QUERY) {
        // object ids are UUIDs; the literal is escaped all the same
        let quoted: Vec<String> = chunk.iter().map(|i| crate::quote(i)).collect();
        if quoted.is_empty() {
            continue;
        }
        let mut after: Option<String> = None;
        loop {
            let mut q = json!({ "where": format!("documentId in ({})", quoted.join(", ")), "limit": 500 });
            if let Some(a) = &after {
                q["after"] = json!(a);
            }
            let page = system.query(type_, &q)?;
            for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
                if let Some(d) = attribute(v, type_, "documentId").and_then(Value::as_str) {
                    out.insert(d.to_string());
                }
            }
            match page.get("next").and_then(Value::as_str) {
                Some(n) => after = Some(n.to_string()),
                None => break,
            }
        }
    }
    Ok(out)
}

/// Step 3 for a page: the records of its documents that may want one, in a few queries by
/// `documentId` ([`with_records`]) instead of two per document; returns the documents that need
/// nothing (no time check before them: they write nothing and read nothing more).
fn missing_page(system: &dyn Host, run: &mut Run, read: &HashMap<String, Value>) -> Result<HashSet<String>, String> {
    let mut free = HashSet::new();
    let (mut render, mut unpack) = (vec![], vec![]);
    let wants: HashMap<&String, Wants> = read
        .iter()
        .filter_map(|(id, v)| record_wants(run, id, v).map(|w| (id, w)))
        .collect();
    for id in read.keys() {
        match wants.get(id) {
            None => {
                free.insert(id.clone());
            }
            Some(w) => {
                if w.render {
                    render.push(id);
                }
                if w.unpack {
                    unpack.push(id);
                }
            }
        }
    }
    render.sort();
    unpack.sort();
    run.with_render.extend(with_records(system, RENDER_RECORD, &render)?);
    run.with_unpack.extend(with_records(system, UNPACK_RECORD, &unpack)?);
    for (id, w) in &wants {
        if !(w.render && !run.with_render.contains(*id)) && !(w.unpack && !run.with_unpack.contains(*id)) {
            free.insert((*id).clone());
        }
    }
    Ok(free)
}

/// Step 3 for one document, from its view as the step's page brought it (without references).
/// The step's search finds every document with content since 0.8.0-alpha.2, so most documents
/// need nothing: the view decides first (media type, `md`, frozen, the types of the unpacking
/// state; [`record_wants`]), then the records of the page found by `documentId`
/// ([`missing_page`]); only a document still without a record is asked for at its end
/// `renderRecord` or `unpackRecord` (a record of an earlier version may lack `documentId`). A
/// document whose old record or state is still attached gets its record from step 1 or 2 (it was
/// left open there), not a fresh one here. Returns `false`: a document that needs nothing stays in
/// the search, and is no unmigratable object.
fn missing_records(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    let Some(Wants { media, render, unpack }) = record_wants(run, id, view) else {
        return Ok(false);
    };
    // a record found for the page by `documentId`, else one linked at the document's end (a
    // record of an earlier version may lack `documentId`): asked only where the step would write
    let has = |end: &str| -> Result<bool, String> { Ok(system.ends(id, end, 0, 1)?.as_array().is_some_and(|a| !a.is_empty())) };
    let wants_render = render && !run.with_render.contains(id);
    let wants_unpack = unpack && !run.with_unpack.contains(id);
    if !wants_render && !wants_unpack {
        return Ok(false);
    }
    let mut ops = vec![];
    if wants_render && !has(END_RENDER_RECORD)? {
        if has_type(view, RENDITION) {
            // step 1 brings it over
        } else if !has_text(view, TEXT_MD) {
            ops.extend(new_render_record(id, &media, false, crate::view::content_sha(view)));
            run.rendered.insert(id.to_string());
            run.report.missing_render += 1;
        } else if DOCLING_AFTER_TYPES.contains(&media.as_str()) {
            let mut values = Map::new();
            values.insert("documentId".into(), json!(id));
            if let Some(sha) = crate::view::content_sha(view) {
                values.insert("inputSha256".into(), json!(sha));
            }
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
    // an archive without any unpacking state gets the work of 0.7.0 (a frozen one stays as it is)
    if wants_unpack && !has(END_UNPACK_RECORD)? {
        if has_type(view, UNPACK) || attribute(view, DOCUMENT, "unpackState").is_some_and(|v| !v.is_null()) {
            // step 2 brings it over
        } else if let Some(sha) = crate::view::content_sha(view)
            && !has_failure(view)
            && let Some(op) = pending_for(id, view, sha)
        {
            ops.push(op);
            run.unpacked.insert(id.to_string());
            run.report.missing_unpack += 1;
        }
    }
    // a document that needs nothing (or waits for steps 1 and 2) stays in the search: not
    // unmigratable
    order(system, run, ops)?;
    Ok(false)
}

/// Step `archiveHashes` (since 0.7.0) for one part (or loose part) without `archiveSha256` that is not
/// frozen: it gets the hash of the archive's content it belongs to, and `archiveRun` is ended, bound
/// to the part's version. The archive's unpacking record says which: its work on the current
/// content (`inputSha256`, else the deprecated `contentHash`, else the current content) and the
/// part made in its run (`archiveRun` equal to the record's `unpackRun`, or the record counts no
/// runs), unless the record says its parts are left over from earlier content (`stale`). Without a record, an archive whose `dms:UnpackLog` is of its current content takes a part
/// made before runs were counted. Otherwise the part is left as it is (counted as `hashesUnknown`,
/// and as unmigratable): the next unpacking of the archive reconciles it like a part of earlier
/// content. Returns whether the step cannot bring it over.
fn archive_hash(system: &dyn Host, run: &mut Run, id: &str, view: &Value) -> Result<bool, String> {
    if is_frozen(view) || part_sha(view).is_some() {
        return Ok(is_frozen(view));
    }
    let Some(archive) = attribute(view, DOCUMENT, "archiveId").and_then(Value::as_str) else {
        return Ok(false);
    };
    let av = match system.get(archive) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => {
            run.report.hashes_unknown += 1;
            return Ok(true);
        }
        Err(e) => return Err(e),
    };
    let Some(current) = crate::view::content_sha(&av).map(String::from) else {
        run.report.hashes_unknown += 1;
        return Ok(true);
    };
    let part_run = attribute(view, DOCUMENT, "archiveRun").and_then(Value::as_i64);
    let records = find_records(system, UNPACK_RECORD, archive)?;
    let known = match records.first() {
        Some((_, rv)) => {
            let input = attribute(rv, UNPACK_RECORD, "inputSha256")
                .and_then(Value::as_str)
                .filter(|h| !h.is_empty())
                .map(String::from)
                .or_else(|| {
                    attribute(&av, DOCUMENT, "contentHash")
                        .and_then(Value::as_str)
                        .and_then(|h| h.strip_prefix(crate::HASH_PREFIX))
                        .map(String::from)
                })
                .unwrap_or_else(|| current.clone());
            let record_run = attribute(rv, UNPACK_RECORD, "unpackRun").and_then(Value::as_i64).filter(|r| *r > 0);
            // leftover parts (`stale`) are of earlier content, whatever the record's input says
            let stale = attribute(rv, UNPACK_RECORD, "unpackState").and_then(Value::as_str) == Some("stale");
            !stale && input.eq_ignore_ascii_case(&current) && record_run.is_none_or(|r| part_run == Some(r))
        }
        None => log_sha(&av).is_some_and(|l| l.eq_ignore_ascii_case(&current)) && part_run.is_none(),
    };
    if !known {
        run.report.hashes_unknown += 1;
        return Ok(true);
    }
    let ops = json!([{ "op": "update", "id": id, "types": { DOCUMENT: { ARCHIVE_SHA: current, "archiveRun": null } } }]);
    system.order(&crate::channel::at_version(view, ops))?;
    run.moved += 1;
    run.report.hashes_set += 1;
    Ok(false)
}

/// Orders of 50 deletions the step `openRuns` makes for the leftover parts of one record in a call
/// (1000 parts); a record with more is finished by the next run.
pub const STALE_BATCHES: usize = 20;

/// Steps `openRuns`, `unpackPending` and `unpackLogs` (since 0.7.0) for one unpacking record: the
/// record becomes the types at its archive and goes, in one order bound to the versions of the
/// record and the archive as read.
///
/// * `openRuns`: a run that was open (`partial`) or an archive that waited (`waiting`) gets
///   `dms:UnpackPending` for its current content; the parts of the run stay and are reconciled by
///   the next unpacking (those the step `archiveHashes` gave the current hash are kept). Leftover
///   parts of earlier content (`stale`) are deleted first, 50 to an order and at most
///   [`STALE_BATCHES`] orders per record in a call, those of the current content kept; then the archive gets `dms:UnpackPending` when it is still an archive.
/// * `unpackPending`: a record not tried yet or failed: `dms:UnpackPending` for the current content.
///   A failure count of the record is not carried over: the kernel counts again.
/// * `unpackLogs`: a record closed with `ok`, `empty` or `skipped`: `dms:UnpackLog` with the fields
///   of the record (the tool, or `unknown`; the time of the last try, else the record's creation;
///   `partCount`, `byteCount`, `total`; the note as a note's code ([`record_note_codes`]: a known
///   earlier reason, else `legacy.note`; a note of `dismiss` gives `dismissed` and the known reason
///   of its earlier note), `skipped` and `dismissed` as notes). A record on content other than the current gets `dms:UnpackPending` instead.
///
/// A record whose document is gone, has no content or is no archive goes without more. A record of
/// a frozen document stays (only read): counted as `frozen` and unmigratable. Returns whether the
/// step cannot bring it over.
fn unpack_types(system: &dyn Host, run: &mut Run, step: Step, record: &str, rv: &Value) -> Result<bool, String> {
    run.report.types_records += 1;
    let at = |name: &str| attribute(rv, UNPACK_RECORD, name);
    let Some(doc) = at("documentId").and_then(Value::as_str) else {
        return Ok(true);
    };
    // a record a live reference points at stays, counted in `referenced`: it is not brought
    // over (the types at the archive would go with a record that stays)
    // the questions about references are budgeted per call: a record the budget does not reach
    // waits for the next call (the section ends before it) instead of counting as referenced
    if crate::blocked::left() == Some(0) && run.section_used > 0 {
        run.report.types_records -= 1;
        run.defer = true;
        return Ok(false);
    }
    let held = crate::blocked::among(system, &[record.to_string()])?;
    if held.items.is_empty() && !held.unsure.is_empty() && run.section_used > 0 {
        run.report.types_records -= 1;
        run.defer = true;
        return Ok(false);
    }
    if !held.is_empty() {
        run.report.referenced.extend(held);
        return Ok(true);
    }
    // a task part on the record is detached first, in the same order
    let delete = task::delete_ops(record, rv);
    let mut versions = Map::new();
    if let Some(v) = rv.get("_version").filter(|v| v.is_number()) {
        versions.insert(record.to_string(), v.clone());
    }
    let dv = match system.get(doc) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => {
            system.order(&json!({ "ops": delete, "expectVersions": versions }))?;
            run.moved += 1;
            run.report.types_deleted += 1;
            run.deleted.insert(record.to_string());
            return Ok(false);
        }
        Err(e) => return Err(e),
    };
    if is_frozen(&dv) {
        run.report.types_frozen += 1;
        return Ok(true);
    }
    if let Some(v) = dv.get("_version").filter(|v| v.is_number()) {
        versions.insert(doc.to_string(), v.clone());
    }
    let current = crate::view::content_sha(&dv).filter(|_| !is_mail(&dv)).map(String::from);
    let archive = current.is_some() && unpackable(record_media_type(&dv).as_deref());
    let mut ops = vec![];
    if step == Step::OpenRuns && at("unpackState").and_then(Value::as_str) == Some("stale") {
        // the parts of other content (all of them without content), found by query on
        // `archiveId` and read one by one only themselves; parts ordered deleted in an earlier
        // batch of this call are not planned again
        let mut gone: HashSet<String> = HashSet::new();
        // the parts go first, 50 to an order, at most [`STALE_BATCHES`] orders for one record in a
        // call; a record with more stays for the next run
        let mut batches = 0;
        loop {
            let mut parts = crate::unpack::leftovers(system, doc, current.as_deref(), &gone)?;
            run.report.types_parts_deleted += parts.deleted as u64;
            // a part a live reference points at stays, as a frozen one, and is not planned again
            gone.extend(parts.referenced.ids().map(String::from));
            run.report.referenced.extend(std::mem::take(&mut parts.referenced));
            if !parts.more {
                ops.extend(parts.ops);
                break;
            }
            system.order(&Value::Array(parts.ops.clone()))?;
            gone.extend(parts.ops.iter().filter_map(|o| o["id"].as_str().map(String::from)));
            run.moved += 1;
            batches += 1;
            if batches >= STALE_BATCHES {
                return Ok(false);
            }
        }
    }
    let pending = |ops: &mut Vec<Value>, run: &mut Run, sha: &str| {
        if has_failure(&dv) {
            return;
        }
        if is_pending(&dv) {
            if pending_sha(&dv) != Some(sha) {
                ops.push(update_pending(doc, sha));
                run.report.types_pending += 1;
            }
        } else {
            ops.push(attach_pending(doc, sha));
            run.report.types_pending += 1;
        }
    };
    if let (true, Some(sha)) = (archive, current.as_deref()) {
        let input = at("inputSha256").and_then(Value::as_str).filter(|h| !h.is_empty()).unwrap_or(sha);
        match step {
            Step::UnpackLogs if input.eq_ignore_ascii_case(sha) => {
                if !has_type(&dv, UNPACK_LOG) {
                    ops.push(crate::declared::attach(doc, UNPACK_LOG, log_values(rv, sha)));
                    run.report.types_logs += 1;
                }
            }
            _ => pending(&mut ops, run, sha),
        }
    }
    ops.extend(delete);
    run.report.types_deleted += 1;
    system.order(&json!({ "ops": ops, "expectVersions": versions }))?;
    run.moved += 1;
    run.deleted.insert(record.to_string());
    Ok(false)
}

/// The values of `dms:UnpackLog` from an unpacking record closed with a result.
pub fn log_values(rv: &Value, sha: &str) -> Value {
    let at = |name: &str| attribute(rv, UNPACK_RECORD, name).filter(|v| !v.is_null());
    let mut v = Map::new();
    v.insert("sha256".into(), json!(sha));
    v.insert(
        "tool".into(),
        at("unpackTool")
            .cloned()
            .filter(|t| t.as_str().is_some_and(|s| !s.is_empty()))
            .unwrap_or(json!(crate::unpack::UNKNOWN_TOOL)),
    );
    if let Some(t) = at("unpackToolVersion") {
        v.insert("toolVersion".into(), t.clone());
    }
    let when = at("unpackTriedAt")
        .cloned()
        .or_else(|| rv.get("created_at").filter(|c| c.is_string()).cloned())
        .unwrap_or(json!("1970-01-01T00:00:00Z"));
    v.insert("at".into(), when);
    v.insert("partCount".into(), at("unpackParts").cloned().unwrap_or(json!(0)));
    v.insert("byteCount".into(), at("unpackBytes").cloned().unwrap_or(json!(0)));
    if let Some(t) = at("unpackTotal") {
        v.insert("total".into(), t.clone());
    }
    let mut notes = vec![];
    let codes = at("unpackNote").and_then(Value::as_str).map(record_note_codes).unwrap_or_default();
    let dismissed = codes.contains(&"dismissed") || at("dismissed").and_then(Value::as_bool) == Some(true);
    for code in codes.into_iter().filter(|c| *c != "dismissed") {
        notes.push(json!({ "code": code }));
    }
    if at("unpackOutcome").and_then(Value::as_str) == Some("skipped") && !notes.iter().any(|n| n["code"] == "skipped") {
        notes.push(json!({ "code": "skipped" }));
    }
    if dismissed && !notes.iter().any(|n| n["code"] == "dismissed") {
        notes.push(json!({ "code": "dismissed" }));
    }
    if !notes.is_empty() {
        v.insert("notes".into(), Value::Array(notes));
    }
    Value::Object(v)
}

/// The code of a migrated note that carries no known reason: the free text of an earlier unpacking
/// note is no code and is not carried over.
pub const LEGACY_NOTE: &str = "legacy.note";

/// The reasons that unpacking notes of versions before 0.7.0 carried as their leading word.
const LEGACY_REASONS: [&str; 2] = ["archive.encrypted", "archive.limit"];

/// The code a free-text `unpackNote` of versions before 0.7.0 becomes in `dms:UnpackLog.notes`:
/// one of the known earlier reasons when the note starts with it (up to the first `:`, `;` or white
/// space), else [`LEGACY_NOTE`]; `None` for an empty note. Anything else of the text is dropped.
pub fn legacy_note_code(note: &str) -> Option<&'static str> {
    let note = note.trim();
    if note.is_empty() {
        return None;
    }
    let lead = lead_word(note);
    Some(LEGACY_REASONS.into_iter().find(|r| *r == lead).unwrap_or(LEGACY_NOTE))
}

/// The leading word of a note: up to the first `:`, `;` or white space.
fn lead_word(note: &str) -> &str {
    note.trim().split([':', ';', ' ', '\t', '\n', '\r']).next().unwrap_or("")
}

/// The note codes an `unpackNote` of an unpacking record of versions before 0.7.0 gives in
/// `dms:UnpackLog.notes`. A note written by `dismiss` (`dismissed[: <text>][; earlier: <note>]`)
/// gives `dismissed`, and the reason of the oldest earlier note (the last `; earlier: `, so a
/// dismissal after another keeps it) when that is a known earlier reason; its texts are dropped,
/// and no `legacy.note`. Any other note gives [`legacy_note_code`].
pub fn record_note_codes(note: &str) -> Vec<&'static str> {
    let t = note.trim();
    if !(t == "dismissed" || t.starts_with("dismissed:") || t.starts_with("dismissed;")) {
        return legacy_note_code(note).into_iter().collect();
    }
    let mut codes = vec![];
    if let Some((_, earlier)) = t.rsplit_once("; earlier: ")
        && let Some(reason) = legacy_note_code(earlier).filter(|c| *c != LEGACY_NOTE)
    {
        codes.push(reason);
    }
    codes.push("dismissed");
    codes
}

/// Whether two `mdplain` texts are the same but for a byte order mark, line endings (`\r\n`, `\r`),
/// white space at the end of lines, runs of blank lines and blank lines at the start and end.
pub fn same_plain(a: &str, b: &str) -> bool {
    fn norm(t: &str) -> Vec<String> {
        let t = t.strip_prefix('\u{feff}').unwrap_or(t).replace("\r\n", "\n");
        let mut out: Vec<String> = vec![];
        for l in t.split(['\n', '\r']).map(str::trim_end) {
            // no blank line at the start, none after another
            if l.is_empty() && out.last().is_none_or(|p| p.is_empty()) {
                continue;
            }
            out.push(l.to_string());
        }
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        out
    }
    norm(a) == norm(b)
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
    // a stored text that differs from the new cut only in line endings, a byte order mark or
    // white space at line ends and blank lines counts as in step: it is not written again
    let fresh = match cut(&md) {
        Plain::Text(t) => Some(t),
        _ => None,
    };
    let current = match (&plain, &fresh) {
        (Some(p), Some(f)) if same_plain(p, f) => Current::Text(f),
        (Some(t), _) => Current::Text(t),
        (None, _) => Current::Absent,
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
        // no progress of the pass: a text that does not read back as written would be written
        // in every pass
        system.order(&Value::Array(ops))?;
    }
    Ok(md.len() + plain.as_ref().map_or(0, String::len))
}
