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

## Update for 0.5.0-alpha.1 (kernel 0.12)

- **Images of renderers are written by the carrier.** With kernel 0.12, linking a part to its
  whole (`@partOf`) needs the right to write the whole. `render` checks the renderer first and then
  creates the images as the carrier `system`; the renderer only writes its rendering record, and
  the profile `renderer` no longer creates images.
- **Placing and moving documents is done by the carrier.** Profiles for people carry no `place` or
  `remove`. The operation `file` checks the caller and then places or moves the document as the
  carrier. It asks whether the caller is a clerk in a room as `create@dms:Binder` at that room: at a
  room the kernel answers only rights to create, and of the module's profiles only `clerk` may
  create binders (importers may create documents too). A profile that may create documents but not
  binders therefore cannot use `file`.
- **Deleting parts is checked in code.** The carrier's right to delete documents no longer carries
  a condition. The module deletes only documents bound to the archive it works on, at most 50 per
  order, the innermost first, and refuses any other target (`dms.not_a_part`).
