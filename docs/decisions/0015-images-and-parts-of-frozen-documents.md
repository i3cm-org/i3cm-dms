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

## Update for 0.5.0-alpha.5

The decision is built.

- **Form.** `render` and `addParts` read `frozen` of the whole: a frozen whole gets loose objects,
  any other parts as before; both forms can stand side by side at one whole. A loose image is a
  `dms:Image` with `of` (end `looseImages`) instead of `document`, a loose part a `dms:Document`
  with `containerOf` (end `looseParts`) instead of `container`. An object bound in both forms is
  refused with `dms.bad_binding`.
- **Mark.** Every loose object carries `looseOf`, the id of its whole, set by the module when it
  creates the object and never changed. The reference ends when the whole is deleted; the mark
  stays, and only by it do the hook `onGone` and `sweepRecords` delete loose objects whose whole is
  gone. An object without the mark is never deleted as loose, however unbound: a missing binding
  alone could also be a clerk's unlinking.
- **Image links.** `md` of a frozen document links its loose images as `loose-images/<name>/<name>`;
  the views show them in a folder `loose-images` beside `images`, since a sub-node shows one end.
  The module rewrites the links of the renderer's `md`, only in image links and only for names of
  the call.
- **Rooms, not rights.** A plain reference passes no rights; the module creates each loose object in
  the first room of its whole and places it in the others. Whoever reads the whole only through a
  type of another module does not read the loose objects by that; the other module's profiles give
  read on `dms:Image` and `dms:Document` in its rooms. Loose objects are not frozen, so `retry` can
  replace them, and a clerk in one of their rooms may change and delete them.
- **Moving.** `file` checks, before it moves, that the caller may write the loose objects (a clerk
  in a room the document lies in already may; otherwise `write` per object, at most 500,
  `dms.too_many_loose` above), then aligns up to 50 movements and answers `more` for the rest.
  `alignRooms {id} | {ids}` aligns for any reader of the documents, at most 50 ids and 50
  movements per call. The mail module calls it with the ids of a mail's attachments after moving
  the mail, in calls of at most 50 ids; it needs no right on the mail module's types in `dms`.
- **Deleting.** `onGone` deletes the loose objects of a deleted document, at most 50 per delete,
  frozen ones left out; `sweepRecords` clears the rest and what ways without hooks leave behind.
- **Catching up.** Records that versions 0.5.0-alpha.2 to alpha.4 marked `imagesPending`, and
  archives they closed with the note `frozen`, are rendered or unpacked again through `retry`.
