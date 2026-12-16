# 0018 — The stock of earlier versions moves through one repeatable, budgeted operation that leaves frozen objects alone

> The file name still says "hook" from the first draft; the stock moves through the operation
> `upgradeStock`, not through a lifecycle hook (item 1).

- Status: proposed
- Date: 2026-12-08

## Context

Up to 0.4.3 the records of rendering and unpacking were types attached to their documents, the
state of an archive stood in `unpackState`, documents were filed into binders through their own
`concerns`, and `mdplain` was written by the renderers. From 0.5 on the records are objects of
their own (see [0017](0017-records-are-objects-of-their-own.md)), binders hold their documents in
`items`, and the module cuts `mdplain` itself. A tenant that ran an earlier version has to be
brought over once, without an operator's hand per document.

The kernel offers lifecycle hooks: `upgrade` runs when a new module version comes into a tenant,
`activate` when the module is activated there (also in a tenant that ran it before versions were
recorded). In kernel 0.12 such a hook runs in one order, all or nothing, as the module's first
carrier; the module's operations answer `module.upgrade_pending` until it has run. The kernel
does not pass the hook's answer on. A frozen object refuses `detach`, `update` and `unlink` at
its own ends with `object.frozen`, and one failing write takes back the whole order. Binders
frozen under 0.4.3 stay frozen, although binders are `@noFreeze` from now on.

## Decision

1. **An operation, not a lifecycle hook.** `upgradeStock {next?}` runs as the carrier `system` in
   fixed steps: rendering records from `dms:Rendition`; unpacking records from `dms:UnpackAttempt`
   and `unpackState`; missing records; `mdplain` cut again; binder links from `concerns` to
   `items`. The module declares no lifecycle hook, so nothing holds the new version back and the
   module's operations stay open while the stock comes over.
2. **Each call is one order with a budget**: at most 50 objects, and no further document read
   once 8 MiB of `md` and `mdplain` are read (at least one per call). The answer carries the
   counters of the call and, while work is left, `more: true` and `next` (step, last id, and in
   the step for binders the binder begun and the position in its end `documents`). A large binder
   is handled over several calls; the position counts only the documents that stay at the end,
   since the others leave it when their `concerns` is ended.
3. **For a clerk in the module room**, as `sweepRecords`: the work covers the whole tenant and
   writes records in the work room, which only the module's carrier may; a clerk at the module
   room is the account that already cares for the module's records. Root only would leave the
   module's own operators without a way; any reader would let anyone start writes across the
   tenant.
4. **Every step checks the target state before it writes**: a document with a record of its own
   is passed over, a document in `items` is not linked again, `mdplain` in step is not written. A
   run from the beginning over a stock brought over writes nothing. Steps 1 and 2 find their work
   by queries for what is left; steps 3 to 5 go through every document or binder with a cursor,
   since no query tells which of them still need work. *Superseded by the addendum for 0.5.2:*
   every step finds its work through a named filter; only the step for `mdplain` still reads every
   document with `md`.
5. **Frozen objects are asked first and left alone.** At a frozen document the new record is
   created all the same (an object of its own); the old record, `unpackState` and the link
   `concerns` stay, and no work list reads them. A frozen document is put into its binders'
   `items`. **A frozen binder is not transferred**: nothing can be linked at its `items`, so its
   documents stay at `concerns`, reachable at its end `documents`. Everything left is counted
   (`frozenSkipped`).
6. **A mail, or a document whose media type no tool family handles, only loses its old record.**
   Such documents get no rendering record from 0.5 on (no work list would take one); the old
   `dms:Rendition` is detached and counted in `withoutRecord`. Its fields are lost; they described
   work no renderer of this version does.
7. **The stock fills the backlog of docling.** A record of a PDF whose `md` came from its text
   layer (any outcome), of a PDF or an image whose `md` came from OCR judged `ok` or `poor`, or of
   a PDF or an image that had `md` without a record, is marked `doclingBacklog`. Nothing of the stock is excluded from docling; new documents come
   first.

8. **A failing object is passed over in the next call** (0.5.0-rc.1). The kernel has no
   savepoints: a failing write aborts the whole order even when the module catches the error. So
   the module asks first what it can (frozen objects and binders); when a write fails anyway, the
   call answers `dms.upgrade_object_failed` with a `next` from the same position that names the
   object in `skip`. The call with that `next` passes the object over, counts it (`failed`,
   `failedIds`) and goes on, so the stock after it is brought over. A later run from the
   beginning tries it again.

   **Addendum for 0.5.1: marks replace the list in `skip`.** In 0.5.0 every object passed over
   stayed in `skip` until its step ended, and an object that failed in one step failed again in
   each later step and in every run, each time at the cost of a failed call. Since 0.5.1 the call
   that passes an object over writes a mark, `dms:UpgradeFailure` in the work room (`objectId`,
   `step`, `cause`), and ends there. Every step passes marked objects over, in this run and in
   later ones; `skip` carries only the objects of the one failed call before. A run with
   `retryFailed` deletes the marks first and tries those objects again. A failure is named by the
   holder of the failed write: a link at a binder's `items` names the binder, which is then
   passed over as a whole. When writing the mark fails too, the call answers
   `dms.upgrade_mark_failed`, and its `next` passes the object over without a mark. The marks are
   reported in a step of its own at the end of the run (`report`), which only reads, at most
   1000 marks per call.

   **Addendum for 0.5.2: work is found by a search; only real failures are marked.** A lock is no
   failure of the object, and 0.5.1 marked every object a lock stopped. Since 0.5.2 each step
   finds what is not brought over yet through a named filter of the catalog (an object brought
   over drops out), and a run goes in passes until a pass brings nothing more over. A failed
   call's `next` starts where the call began and names the object to stop at: the next call
   redoes the work the abort took back, passes the object over as open and ends, the call after
   it goes on after the object. A lock or a version conflict leaves the object open for the next
   pass, unmarked. Any other error counts at the object's mark (`tries`, carried through the
   aborted order in `next`); the third makes the mark final. The run ends because a new pass
   needs progress in the one before (a write that brings an object over, or a mark below the
   final count; rewriting `mdplain` does not count), and after ten passes at the latest; a pass
   after the first runs only the steps that left objects open. The report lists the final marks,
   what the last pass left open, and what a step finds but cannot bring over (`unmigratable`).

   **Addendum for 0.5.3: `mdplain` apart, smaller sections, a time budget.** On a large stock of
   mails the step for `mdplain` took a median of 10.6 s per call with 50 documents and 8 MiB, and
   calls ran into the kernel's limit of 10 s: rewriting `mdplain` updates the kernel's text and
   search indexes. Since 0.5.3 that step handles at most 10 documents and 2 MiB of `md` and
   `mdplain` per call (50 objects and 8 MiB elsewhere), and every call that has handled an object
   ends with `more` after 4 s of wall time. A stored `mdplain` that differs from the new cut only
   in a byte order mark, line endings, white space at line ends or blank lines is not written
   again. Two options split the run: `skipMdplain: true` leaves the step for `mdplain` out of
   every pass, and `only: "mdplain"` runs it alone to catch up later; both travel in `next` and
   may be given with a `next` to switch a paused run. A `next` of 0.5.2 is taken as it is. With
   `skipMdplain`, a paused run on that stock finished in one call; on a test tenant, calls of 50
   objects took about 0.3 to 0.7 s.

## Alternatives considered

- **A lifecycle hook** (`upgrade`, `activate`): runs in the one order that records the new version,
  under its time limit. A stock that does not fit would roll the version back at every start, and
  the module would answer `module.upgrade_pending` in that tenant for good. A cheap hook that only
  marks the work as due was weighed too, but the kernel discards a hook's answer and offers no
  way for a hook to hand work on to later orders, so it would add nothing.
- **A schedule** running the steps every few minutes: without a lasting mark of "done", every run
  would go through every document again (steps 3 to 5), for good.
- **Let the kernel skip frozen objects:** the kernel refuses the write and takes back the whole
  order; asking first is the only way to go on.
- **Mark the stock `skipped` for docling:** documents already in a tenant would never get the better
  text; the backlog with its lower priority serves them without delaying new ones.
- **Catch a failing write and go on in the same call:** the kernel aborts the whole order at its
  end anyway, so the call would report work that is never committed.
- **Retry the failing object alone, in a call with a budget of 1:** it isolates the object no
  better than passing it over (the objects before it wrote without error in the failed call),
  and it costs an extra call each time.
- **Detach the old records only:** frozen documents keep theirs anyway, and the information in
  them (tries, tool, outcome) would be lost for the others.

## Consequences

Upgrading never blocks the module, and an interrupted or repeated run does no harm. Someone has to
call `upgradeStock` until it is done; until then a document not reached yet is in no work list
(a clerk's `retry` gives it a record at once), and documents filed through `concerns` show in the
view `binders` only once their binder is reached. Each call runs under the kernel's limit of 10 s
for an order of module code (`ORDER_TIMEOUT`), and a call that exceeds it meets the same work
again from the same `next`. Measured, calls of 50 objects took about 0.3 to 0.7 s on a test tenant
(at most 0.72 s over 600 documents in 30 calls); on a large stock of mails the step for `mdplain`
before 0.5.3 took a median of 10.6 s per call and timed out, which the addendum for 0.5.3
answers. Frozen documents keep the old records and links for
good: queries for `dms:Rendition` and `dms:UnpackAttempt` keep finding them. Documents of a
frozen binder do not show in the view `binders`. The readers of scan sources and the documents in
source rooms are a later step.
