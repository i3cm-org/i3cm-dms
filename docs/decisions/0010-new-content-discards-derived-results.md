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
