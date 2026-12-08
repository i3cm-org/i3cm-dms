# 0014 — Renderers and unpackers get the right `derive`, not write rights

- Status: accepted
- Date: 2026-12-06

## Context

Kernel 0.12 introduces a right `derive` for texts derived from an object, also when the object is frozen. Renderers must add `md` and `mdplain` to frozen documents.

## Decision

1. The operations keep checking everything and write the texts as the module's carrier.
2. The profiles `renderer` and `unpacker` hold `derive` on documents, as the kernel intends for worker profiles.
3. Agents lock records, not documents.

## Alternatives considered

- **`derive` only for the module's carrier:** agents could then not write `md` around the module or lock documents; the checks of the operations would be the only gate.

## Consequences

An agent with `derive` can write `md` and `mdplain` directly and could lock a document for a while; ending `md` puts the document back into its list. This follows the kernel's intent for worker profiles.

## Update for 0.5.0-alpha.2

Built: `renderer`, `unpacker` and the carrier's `keeper` hold `derive` on documents, and `render`,
`addParts` and `finishUnpack` check `derive` on the document besides the write right on its record.
Agents lock records (see [0017](0017-records-are-objects-of-their-own.md)). An agent that writes
`md` directly gets `mdplain` cut and its record marked by the module's text hook, but no checks and
no counted try.
