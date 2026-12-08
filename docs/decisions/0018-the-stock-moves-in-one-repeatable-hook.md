# 0018 — The stock of earlier versions moves in one repeatable hook that leaves frozen objects alone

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

1. One hook, `onUpgrade`, runs on `activate` and on `upgrade`, as the carrier `system`, in fixed
   steps: rendering records from `dms:Rendition`; unpacking records from `dms:UnpackAttempt` and
   `unpackState`; missing records; `mdplain` cut again; binder links from `concerns` to `items`.
2. **Every step checks the target state before it writes**: a document with a record of its own
   is passed over, a document in `items` is not linked again, `mdplain` in step is not written. A
   second run writes nothing, so the hook may run on every later version and on activation.
3. **Frozen objects are asked first and left alone.** At a frozen document the new record is
   created all the same (an object of its own); the old record, `unpackState` and the link
   `concerns` stay, and no work list reads them. A frozen document is put into its binders'
   `items`. A frozen binder is not transferred: its documents stay at `concerns`. Everything left
   is counted.
4. **The stock fills the backlog of docling.** A record of a PDF or image whose `md` came from its
   text layer or OCR judged `ok` (an image also `poor`), or that had `md` without a record, is
   marked `doclingBacklog`. Nothing of the stock is excluded from docling; new documents come
   first.
5. **Sections.** The work is cut into sections of at most 50 objects (and 8 MiB of `md` read for
   `mdplain`), each ending with a cursor (step and last id). While the kernel runs the hook in one
   order, the hook runs all sections in it; a binder is handled whole within one section.
6. The answer counts per step and in total what was left at frozen objects (`frozenSkipped`) and
   what went to the backlog (`doclingBacklog`), for the time the kernel passes it on.

## Alternatives considered

- **Let the kernel skip frozen objects:** the kernel refuses the write and takes back the whole
  order; asking first is the only way to go on.
- **One hook per step, or an operation a clerk calls:** the steps depend on each other (missing
  records only after the old ones came over), and an operation would leave the module's work lists
  half filled until someone calls it.
- **Mark the stock `skipped` for docling:** documents already in a tenant would never get the better
  text; the backlog with its lower priority serves them without delaying new ones.
- **Detach the old records only:** frozen documents keep theirs anyway, and the information in
  them (tries, tool, outcome) would be lost for the others.

## Consequences

A tenant comes over in one step, and an interrupted or repeated run does no harm. On a large tenant
the single order may exceed its time limit; the hook can only be run in separate sections once the
kernel offers that, and its duration is still to be measured. Frozen documents keep the old
records and links for good: queries for `dms:Rendition` and `dms:UnpackAttempt` keep finding
them. Documents of a frozen binder do not show in the view `binders`. The readers of scan sources
and the documents in source rooms are a later step of the same hook. The kernel records the run,
not its counts: operators check the result with queries.
