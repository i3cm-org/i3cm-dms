# 0007 — Each scan source has its own room

- Status: accepted; superseded in part by [0019](0019-inbound-channels.md) (planned)
- Date: 2026-11-28

## Context

Documents from a scanner or a watched folder should be readable by the people responsible for that source, also after they were filed elsewhere, and by nobody else by default.

## Decision

1. A scan source is an object with its own room below the module room.
2. Its `readers` name the accounts and groups that read its documents (profile `sourceReader`).
3. Only `import` and accounts that may write a document tie a document to a source.

## Alternatives considered

- **Rights assigned per room of a source:** rooms created at run time cannot carry assignments in kernel 0.11, so readers are an attribute of the source and the profile follows that path.

## Consequences

Readers follow the source, not the room. With kernel 0.12 rights no longer take conditions; the readers then become assignments at the source's room (see [0008](0008-rights-at-rooms-for-kernel-0-12.md)).

## Update for 0.5.0-alpha.1 (kernel 0.12)

Point 2 no longer holds as written. Kernel 0.12 refuses conditions in rights, so `readers` gives
no right by itself. Readers read through an assignment of `sourceReader` at the source's room,
which an administrator makes by hand until the module can make it from `readers` (see
[0008](0008-rights-at-rooms-for-kernel-0-12.md)). The fixed room of `sourceReader` is the empty
placeholder room `dms-nobody`, so that an assignment without a room reads nothing. Readers follow
the room, not the source: a document moved out of the source's room is no longer read by them. A
source's room always lies directly below the module room (`dms.bad_parent` otherwise), since rights
act downwards.
