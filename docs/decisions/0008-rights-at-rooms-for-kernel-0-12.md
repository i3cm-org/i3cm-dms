# 0008 — With kernel 0.12, rights act at rooms and records become objects

- Status: proposed
- Date: 2026-12-06

## Context

Kernel 0.12 removes conditions from rights and freezes objects with all their types. The module's profiles use conditions for the readers of scan sources, and its rendering and unpacking records are types attached to documents, which a frozen document could no longer change.

## Decision

1. Readers of a scan source become assignments of `sourceReader` at the source's room. A filing rule moves documents with a `source` into that room.
2. Rendering and unpacking records become objects of their own in a work room `dms/work`.
3. Moving documents between rooms goes through an operation `file`, which acts as the module's carrier; for a document that is not frozen it also requires write access to the document.
4. Rooms of scan sources lie directly below `dms`, and `dms` is the fallback room when `source` is removed. A scan source is removed in stages by an operation `deleteScanSource`; a source with frozen documents cannot be removed, and `sourceAdmin` no longer deletes sources directly.
5. A record is the work mark: it is created with the content and carries the media type and whether `md` exists. Work lists and locks act on records, not on documents. An operation that finds a case already settled answers with success and a mark `done`.
6. The module cuts `mdplain` from `md` itself; `render` and `finishUnpack` refuse a `mdplain` parameter instead of ignoring it.

## Alternatives considered

- **Keep records as attached types:** a frozen document could no longer record its rendering.
- **Give clerks the kernel's place and remove rights:** profiles of people should not carry them, and placing an object in a room gives it all rights that hold in that room; an operation of the module checks first who may file where.

## Consequences

See [../planned.md](../planned.md). Existing tenants move in one step; their stock is brought over by the operation `upgradeStock`. Until 0.5.0 is released this record is proposed.

## Open questions

- The filing rule needs a kernel feature that is not available yet; the step is split, and the parts that need it come later.
- The order of the modules' upgrade hooks is open and affects how many leftovers stay on frozen documents.

## Update for 0.5.0-alpha.1

The step is split because the kernel's filing rules and assignments made from module code are not
available yet. Built in 0.5.0-alpha.1:

- profiles without conditions; `sourceReader` with one right at the new, empty placeholder room
  `dms-nobody`, assigned by hand at the room of each scan source (point 1 without the filing rule);
- point 3: `file`, with the clerk asked as `create@dms:Binder` at the room; it refuses
  `dms-nobody` and the rooms of scan sources (the work room once it exists);
- from point 4: scan-source rooms directly below `dms`.

Still to come: the filing rule and the assignments from `readers` (point 1), the work room and the
records as objects (points 2 and 5), `mdplain` cut by the module (point 6), and `deleteScanSource`
(point 4).

## Update for 0.5.0-alpha.2

Built: points 2, 5 and 6 (see [0017](0017-records-are-objects-of-their-own.md)). The work room is
named `dms-work` and lies below the root room, because the kernel has no room paths yet.
