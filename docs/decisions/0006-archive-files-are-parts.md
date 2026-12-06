# 0006 — Files taken out of an archive are parts of the archive, with limits on the tree

- Status: accepted
- Date: 2026-12-02

## Context

Archives hold files that must be searched like any document, but they belong to the archive: where it lies, who may read it, and when it is deleted.

## Decision

1. Each file is a document and a part of its archive (`container`): it lies in the archive's rooms, is read and written with the rights on the archive, and is deleted with it.
2. Unpackers store files in groups through `addParts` and close the attempt with `finishUnpack`.
3. The tree of an outermost archive holds at most 10,000 parts and 4 GiB. An archive inside another waits until the outer one is closed.

## Alternatives considered

- **A limit per archive instead of per tree:** an archive full of archives could grow without bound; the limit covers the whole tree of the outermost archive.

## Consequences

Archives become searchable without new rights. New content of an archive deletes its parts in the same order, which can take long for large archives. The sizes are the unpacker's word, so the profile is for trusted agents.
