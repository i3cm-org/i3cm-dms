# 0004 — Operations check the caller first and write the rest as the module's carrier

- Status: accepted
- Date: 2026-11-28 (extended 2026-12-02 for unpackers)

## Context

Agents should be able to store their results without rights to change documents directly: a renderer must not change a document's title or content. Some writes (duplicate links, hashes, parts of archives) must happen whatever the caller may do.

## Decision

1. Every operation checks first, in the caller's identity, what the caller may do.
2. Steps the caller may not do itself are done as one of the module's carriers (`system`, `rooms`), inside the same order.
3. Carrier profiles are not meant for people or agents.

## Alternatives considered

- **Rights per text type, so that renderers write `md` themselves:** the kernel offers no such rights; an operation that acts as a carrier does the same with the checks in one place.

## Consequences

With kernel 0.12 a right `derive` for derived texts exists. The operations keep checking everything and still write the texts as the carrier (see [0014](0014-derive-for-renderers-and-unpackers.md)).

Rights stay narrow and results stay consistent. The module's code is the place where it is decided what a caller may cause; reviews look there first.
