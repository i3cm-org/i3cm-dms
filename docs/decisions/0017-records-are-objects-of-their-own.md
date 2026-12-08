# 0017 — Records of rendering and unpacking are objects of their own

- Status: accepted
- Date: 2026-12-08

## Context

Up to 0.5.0-alpha.1 the records of rendering (`dms:Rendition`) and unpacking (`dms:UnpackAttempt`)
were types attached to their document. With kernel 0.12 a frozen document keeps all its types
unchanged, so a frozen mail attachment could no longer record its rendering. A lock on a document
also takes all its parts, so agents that locked archives locked every file in them. And the kernel
has no savepoints: an operation that answers with an error takes back everything it wrote, also a
correction of the record.

## Decision

1. Each document whose media type a tool family handles has one rendering record
   (`dms:RenderRecord`), each archive one unpacking record (`dms:UnpackRecord`). They are objects
   of their own in the work room, found by `documentId` and linked to the document, and never
   frozen (`@noFreeze`).
2. The records are the agents' work items: the named filters select records, and agents lock
   records, not documents. Records carry copies of the document (`mediaType`, `hasMd`), because the
   kernel's filters do not follow references. The filters name no `_frozen`: frozen documents are
   rendered like any other, their texts written through `derive`.
3. The module keeps the records: the content hook creates and resets them, the text hook keeps
   `hasMd` in step and cuts `mdplain`, a filter hook deletes them with their document, and
   `sweepRecords` clears records left by ways without hooks. Clerks start work again with `retry`;
   they do not write records.
4. `render`, `addParts` and `finishUnpack` read the record and the document first, check the
   caller (read, write on the record, `derive` on the document), and answer a settled matter (a
   deleted document, `md` already present, a frozen archive) with success and a marker `done`
   after correcting the record, because an error would take the correction back.
5. Leftover parts of earlier content mark the unpacking record `stale`; the state `started` at the
   document goes away.
6. The work room is named `dms-work` and lies below the root room while the kernel has no room
   paths; with room paths it would be `dms/work` below `dms`.

## Alternatives considered

- **Keep attached records:** a frozen document could not record its rendering, and locks would
  keep taking whole archives.
- **Filters on documents, with the state on the document:** a frozen document's attributes cannot
  change, so its state could not be kept there.
- **Errors for settled matters:** the record could not be corrected in the same call; the same
  document would come back to the list again and again.

## Consequences

Agents read the document through `documentId` after locking a record, and send the document's id
to the operations. The copies on the record can drift when a document is redacted or restored
(no hooks run); the operations correct them at their start, and a clerk calls `retry` after a
redaction. A clerk assigned at a room other than the root room does not reach the records in
`dms-work`. Deleting a document fails with `lock.held` while an agent holds its record's lock.
Until the kernel can make `documentId` unique, a second record is possible and is deleted when an
operation or hook meets it. Records of earlier versions are moved by the operation `upgradeStock` (see
[0018](0018-the-stock-moves-in-one-repeatable-hook.md)); at documents frozen before the upgrade
they stay attached and are only read.
