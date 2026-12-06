# 0005 — Duplicates are found by a content hash that names its method

- Status: accepted
- Date: 2026-11-28

## Context

The same file arrives many times: scanned twice, mailed to several people, inside several archives. Duplicates should be visible without losing either copy.

## Decision

1. A hook keeps `contentHash` in step with the content, with the method as prefix (`sha256:<hex>`).
2. `import` refuses a file already imported from the same scan source (`dms.duplicate`).
3. Otherwise the new document points to the oldest original with `duplicateOf`. Ids are reported only where the caller may read them.

## Alternatives considered

- **Refuse every duplicate:** a mail attachment is a separate fact even if the file is known.
- **Hash without a method:** a later change of method would mix incomparable values.

## Consequences

A scanner that resends a batch creates nothing twice. Other duplicates stay findable. Hashes of other methods are left alone by the module.
