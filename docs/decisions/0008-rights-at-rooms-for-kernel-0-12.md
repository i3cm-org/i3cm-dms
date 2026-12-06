# 0008 — With kernel 0.12, rights act at rooms and records become objects

- Status: proposed
- Date: 2026-12-06

## Context

Kernel 0.12 removes conditions from rights and freezes objects with all their types. The module's profiles use conditions for the readers of scan sources, and its rendering and unpacking records are types attached to documents, which a frozen document could no longer change.

## Decision

1. Readers of a scan source become assignments of `sourceReader` at the source's room. A filing rule moves documents with a `source` into that room.
2. Rendering and unpacking records become objects of their own in a work room `dms/work`.
3. Moving documents between rooms goes through an operation `file`, which acts as the module's carrier.

## Alternatives considered

- **Keep records as attached types:** a frozen document could no longer record its rendering.
- **Give clerks the kernel's place and remove rights:** profiles of people should not carry them, and placing an object in a room gives it all rights that hold in that room; an operation of the module checks first who may file where.

## Consequences

See [../planned.md](../planned.md). Existing tenants move in one step through the module's upgrade hook. Until 0.5.0 is released this record is proposed.
