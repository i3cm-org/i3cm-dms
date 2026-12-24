# 0012 — An interrupted unpacking is not resumed automatically

- Status: accepted
- Date: 2026-12-02

## Context

A lock on a document takes all its parts with it, and a lock on too many objects fails for the whole list. An archive that already has parts could therefore not be offered to unpackers again without failing their locks.

## Decision

1. The module keeps an `unpackState` on archives: `started` once an archive has parts, `waiting` while the archive it lies in is being unpacked.
2. `needsUnpack` never offers an archive that has parts. An interrupted attempt stays `partial` until a clerk deletes its parts and its record and ends `unpackState`, or the archive gets new content.
3. Parts repeat the archive's id in `archiveId`, because queries do not follow references.

## Alternatives considered

- **Offer interrupted archives again:** their locks would take every part and fail beyond the lock limit.

## Consequences

A failed run needs a person to restart it. With kernel 0.12 locks act on records, `started` goes away and a state `stale` marks archives whose old parts are still being removed (see [../planned.md](../planned.md)).

## Update for 0.5.0-alpha.2

Point 1 is superseded by [0017](0017-records-are-objects-of-their-own.md): the state lives on the
unpacking record (`waiting`, and `stale` for leftover parts of earlier content); `started` goes
away, because an archive with parts has a `partial` record, which the list leaves out. Point 2
holds: an interrupted attempt is not resumed; a clerk starts it again with `retry`, which deletes
the parts in batches. Agents lock records now, so a lock no longer takes the archive's parts.

## Update for 0.7.0

Superseded by [0020](0020-unpacking-state-at-the-archive.md): the state of the unpacking lies at the
archive (`dms:UnpackPending`, `dms:UnpackLog`), the kernel counts failed attempts, and an archive
whose work type is still attached is simply offered again: an interrupted unpacking is picked up by
the next lock, and its parts are kept or replaced by their `archiveSha256`.
