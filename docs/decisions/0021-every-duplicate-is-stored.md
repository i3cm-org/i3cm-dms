# 0021 — Every duplicate is stored, and imports into one channel are held one after the other

- Status: proposed
- Date: 2026-12-24

## Context

Up to 0.6, `import` refused a file whose content was already stored through the same channel or
scan source (`dms.duplicate`), and stored it with `duplicateOf` otherwise. To make the refusal
reliable, the import wrote `lastImportAt` at the channel, which locked the channel until the call
ended, so that two imports of the same file into one channel could not both pass the check.

A document management system lets a person store the same file as often as they like: a second
scan of a page, a file delivered again on purpose, a form returned twice. Refusing it in one
channel and storing it in another was a rule users could not see. Repeats of the same call (a
lost answer, a client that resumes) are already caught by the kernel's replay of the
`Idempotency-Key`. Kernel 0.13.0 offers `hold`, which locks an object until the order ends without
writing it.

## Decision

1. `import` stores every duplicate, also one from the same channel or scan source; the document
   points to the oldest original with `duplicateOf`. `dms.duplicate` is no longer answered.
2. Repeats of one call are left to the `Idempotency-Key` (24 hours).
3. An import into a channel holds the channel with the kernel's `hold` before it writes anything,
   so that imports into one channel run one after the other and the choice of the original does
   not depend on which of two parallel imports comes first.
4. The channel keeps no times: `lastImportAt` and `lastSeenAt` (and `lastImportAt` of the scan
   source) are no longer declared. The last delivery is the newest document of the channel, shown
   in the views.

This supersedes point 2 of [0005](0005-duplicates-by-content-hash.md).

## Alternatives considered

- **Keep the refusal in the same channel:** a rule users cannot see, and a second copy is often
  wanted.
- **Keep `lastImportAt` as the lock:** it writes a version of the channel on every import and
  needs a write that has nothing to say once the time is computed.
- **No serialisation at all:** two parallel imports of the same file could each point to an
  original chosen without seeing the other, so the star of duplicates around one original could
  break.

## Consequences

Ingesters that relied on the refusal to drop repeats now store them, unless the same
`Idempotency-Key` is sent within 24 hours; the client contract describes the change and the
transition. A report or an import waits while another import into the same channel runs (at most
the kernel's order limit). A view computes the last delivery instead of reading an attribute.
