# 0010 — New content discards what was derived from the old content

- Status: accepted
- Date: 2026-11-28

## Context

Texts, images, rendering records and archive parts are derived from a document's content. After the content is replaced they would be wrong, but still found by search.

## Decision

1. A hook on new content keeps `contentHash` in step and, when content was replaced, ends `md` and `mdplain`, deletes the images, detaches the rendering record and ends `duplicateOf`.
2. For an archive it also deletes the parts and detaches the unpacking record.
3. The module's carrier may delete documents only while they are parts, so the hook cannot be used to delete unrelated documents.

## Alternatives considered

- None recorded.

## Consequences

The document falls back into its work list without anyone acting. Replacing the content of an archive with thousands of parts happens in one order and may exceed its time limit. A part the carrier may not delete refuses the new content as a whole.

## Update for 0.5.0-alpha.2

Point 1 and 2 change with [0017](0017-records-are-objects-of-their-own.md): new content resets the
records (or deletes a record of a kind the new media type no longer has) instead of detaching
them, so that a renderer still working on the old content fails at the record's version. The
parts of an archive are deleted at most 50 per order; leftovers mark the unpacking record `stale`.
A clerk discards the same results by hand with `retry`.
