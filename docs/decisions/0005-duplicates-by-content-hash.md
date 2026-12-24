# 0005 — Duplicates are found by a content hash that names its method

- Status: accepted; superseded in part by `0021`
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

## Update for 0.7.0-alpha.1

Point 2 is superseded by [0021](0021-every-duplicate-is-stored.md): `import` stores every
duplicate, also one from the same channel or scan source, and points it to the original; repeats
of one call are left to the `Idempotency-Key`. Point 1 was already replaced in 0.6.0-alpha.3 by the
kernel's own content hash (`_content.sha256`).
