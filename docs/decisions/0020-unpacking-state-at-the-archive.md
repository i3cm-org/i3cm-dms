# 0020 — The unpacking of an archive is a state of the archive itself

- Status: proposed
- Date: 2026-12-24

## Context

Up to 0.6, the work of unpacking lived on an unpacking record (`dms:UnpackRecord`) in the work room:
outcome, tries, runs (`unpackRun`, `archiveRun` at the parts), a state for archives inside
unfinished ones (`waiting`) and for leftover parts (`stale`), and the counts of a tree of archives
(`unpackTreeParts`, `unpackTreeBytes`) against limits of the module. Kernel 0.13 offers what this
machinery stood in for: work types that hold an object open for freezing (`@noFreeze`), processing
types whose failed attempts the kernel counts and turns into a failure after the last one
(`@retries`, `@failureContext`, `POST /v1/objects/{id}/fail`, the failure list), facets that move
with their host (`@movesWithHost`) and transaction hooks that check a rule once at the end of an
order.

## Decision

1. An archive that is not frozen and has content carries `dms:UnpackPending {sha256}` until it is
   unpacked: attached with new content, by `retry` and by the stock upgrade; detached by
   `finishUnpack`. Unpackers lock archives by it (`@dms:unpack`). It is a processing type: a failed
   attempt is reported to the kernel, which counts three and then attaches
   `dms:UnpackPendingFailure`; the module no longer counts tries and `dismiss` no longer applies to
   unpacking.
2. `finishUnpack` writes `dms:UnpackLog` at the archive: the hash, the tool, the time, the parts and
   bytes counted by the module, and notes.
3. Each part carries `archiveSha256`, the archive's content it belongs to. A part of other content
   (or of none) is earlier content: kept and confirmed when its bytes are unchanged, replaced by an
   upload, deleted by `finishUnpack`. Runs are no longer counted.
4. An archive inside another gets its own work type at once; nothing waits for the outer archive.
5. The module sets no limit on the parts of an archive or of a tree of archives. The drones keep
   their own limits and report an archive beyond them as a final failure; the kernel's limits of an
   order apply.
6. A transaction hook `checkArchives` refuses an order that leaves an archive with content without
   its unpacking (the work type, its failure, or a log of its current content), or without the work
   type but with parts of earlier content.
7. Frozen archives are not unpacked. Archives frozen before 0.7.0 keep their records, read only.
8. When the work type leaves an archive without `finishUnpack` (the kernel's `discard` of a failure
   detaches the failure type and the work type in one order), a hook after the detach writes
   `dms:UnpackLog` of the current content with the note `discarded`; such a log is not held to the
   rule on parts of earlier content.
9. The drone checks the whole package before its first `addParts` and reports every business error
   as a final failure before anything is stored; after that only transient failures, and a retry
   queries first and uploads only what is missing.

## Alternatives considered

- **Keep the records and only use the kernel's failures:** the record would stay a second state
  beside the archive's, and every rule (waiting, runs, tree limits) would stay the module's.
- **Unpack in one transaction:** the kernel lets only orders join an explicit transaction, not
  module operations; `addParts` and `finishUnpack` stay orders of their own, bound by the drone's
  lock and `contentHash`, and are written so that they work inside a transaction once it is offered.

## Consequences

Drones and the module switch together (the work list `needsUnpack` is gone). The stock is brought
over by `upgradeStock` (steps `archiveHashes`, `openRuns`, `unpackPending`, `unpackLogs`), with the
drones paused; leftover parts of earlier content are deleted by the upgrade. A failure for good
stays when the archive gets new content, because the module cannot detach a type the kernel alone
writes; it is resolved in the failure list.

**Known limit until module operations can join transactions:** an unpacking is not atomic. The
parts of a failed attempt stay stored and visible until a retry of the drone completes the
unpacking. A discard deletes nothing: the parts of a failed attempt stay, under the log with the note `discarded`; only a clerk's `retry` (which starts the unpacking again) or deleting the archive removes them. A clerk who detaches the work type directly discards the unpacking the
same way (accepted: clerks may discard failures anyway). Point 9 keeps this to transient failures after the first `addParts`.

Deleting an archive needs `delete` on every explicit type it carries, freezing it `freeze` on every
one: clerks get `delete` on the work type, the log and the failure type (which also lets them
resolve such failures), and a module that freezes documents of `dms` needs `freeze` on the log and
the failure type. An order that creates an archive and freezes it at once is refused
(`object.no_freeze`). This supersedes
points 1 and 2 of [0012](0012-unpacking-is-not-resumed.md) and the limits on the tree of
[0006](0006-archive-files-are-parts.md).
