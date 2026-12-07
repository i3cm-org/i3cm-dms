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
