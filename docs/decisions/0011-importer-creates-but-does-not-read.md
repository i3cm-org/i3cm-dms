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
