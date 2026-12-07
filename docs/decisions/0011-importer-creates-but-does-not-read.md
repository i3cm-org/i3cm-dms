# 0011 — The importer may create documents but reads nothing

- Status: accepted
- Date: 2026-11-28

## Context

A scan importer runs unattended next to a scanner or a watched folder. It needs to store files, but it should not be able to read what is already stored.

## Decision

1. The profile `importer` only creates documents in the module room, and so in the rooms of all scan sources below it.
2. Duplicate search, the link to the scan source, `lastImportAt` and `contentHash` are written by the module's carrier inside `import`.
3. Ids of other documents are reported only where the caller may read them.

## Alternatives considered

- **Separate importers per source within one tenant:** kernel 0.11 has no rights per room created at run time; who needs a hard separation of importers uses separate tenants.

## Consequences

A leaked importer token can add documents but not read any. With kernel 0.12 `import` checks the right to create per source (see [../planned.md](../planned.md)).

## Update for 0.5.0-alpha.1 (kernel 0.12)

Unchanged in substance. `import` takes a pickup ticket (`ticket`) instead of an upload handle. It
refuses the module's reserved rooms as `room` (`dms.reserved_room`), among them the empty
placeholder room `dms-nobody`: an importer has no right there, but a clerk importing with its
rights at the root room would otherwise be able to fill it. The check of the right to create per
source comes with the filing rule (see [0008](0008-rights-at-rooms-for-kernel-0-12.md)); until then
`importer` creates in the module room and in the rooms of all scan sources below it.
