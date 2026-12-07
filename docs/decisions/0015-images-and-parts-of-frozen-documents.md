# 0015 — Images and parts of frozen documents are objects of their own

- Status: accepted
- Date: 2026-12-07

## Context

A frozen document's content and its parts are fixed. Images of `md` and the files of an archive would be new parts of it, yet a frozen mail attachment must still be rendered and unpacked.

## Decision

1. Texts are added to a frozen document through the right `derive`.
2. Page images, archive files and other results that arise after freezing become objects of their own with an ordinary reference to the frozen document, not parts of it.
3. The module places each such object in every room of the document, so the document's readers read it too. `file` keeps them in step when it moves the document; a module that moves frozen documents by its own rules calls `alignRooms`.

## Alternatives considered

- **Leave images and parts out on frozen documents:** frozen mail attachments would stay unrendered and archives unpacked, less than before.

## Consequences

Rights follow the rooms, not a reference, so moving a frozen document must align its loose objects. Whether `alignRooms` is called per attachment or per mail is agreed with the mail module.
