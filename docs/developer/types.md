# Types, named filters and views

> Describes module 0.5.0-alpha.1 (unreleased, requires kernel 0.12) as built on this branch. What
> is still to come for kernel 0.12 is in [../planned.md](../planned.md).

The declarative part of the module lies in `i3cm/`: types in `i3cm/types/documents.ts`, profiles, filters, operations and hooks in `i3cm/module.ts`, views in `i3cm/aspects/documents.ts`, texts in `i3cm/i18n/`, the UI template in `i3cm/ui/dms.html`.

## Types

- `dms:Document`: binary content with media type and file name, versions from
  the object history, and four texts. `txt` and `html` are the verbatim parts
  of a mail (empty for scans and files); `md` is the best Markdown of the
  content, with images only as links to its parts (`images/<name>/<name>`),
  never embedded; `mdplain` is `md` without images and the only searched text.
  Attributes: `title`, `documentDate`, `sender`, `contentHash` (the duplicate
  key with its method as prefix, `sha256:<hex>` for files). References:
  `concerns` (any objects; each shows its documents at the end `documents`),
  `source` (the scan source it was imported from), `duplicateOf` (the original
  with the same content). A file taken out of an archive is a part of it:
  `container` points to the archive (`@partOf` with `@inheritsRights`: it lies
  in the rooms of the archive, is read and written with the rights on the archive,
  moves with it and is deleted with it; the archive shows its parts at the end
  `parts`), `archivePath` is its path in the archive, `archiveId` repeats the
  archive's id so that its parts can be searched (queries do not follow
  references). `addParts` finds duplicate paths and `finishUnpack` the
  archives inside through `archiveId`: a clerk who changes it hides a part
  from both. The `md` of an archive is its table of contents; its
  `unpackState` (kept by the module) is `started` once it has parts and
  `waiting` while the archive it is a part of is being unpacked.
- `dms:Rendition`: record of the last attempt to render a document to `md`,
  attached to the document. `mdStage` is the tool family (`docling`, `ocr`,
  `convert`, `text`), `mdOutcome` the result (`ok`, `poor`, `empty`,
  `skipped`, `failed`), `mdTries` the tries of that family, `mdTriedAt` the
  time. `mdTool`, `mdToolVersion`, `mdPages`, `mdChars`, `mdTables` and
  `mdNote` describe the tool and its result.
- `dms:UnpackAttempt`: record of unpacking an archive, attached to it.
  `unpackOutcome` is `partial` while parts are being added, then `ok`, `empty`
  (no files), `skipped` (reason in `unpackNote`, e.g. `archive.encrypted`,
  `archive.limit`) or `failed`. `unpackParts` and `unpackBytes` count the
  archive's parts and their unpacked size; on an outermost archive
  `unpackTreeParts` and `unpackTreeBytes` count the whole tree of archives
  inside it. `unpackTries` counts finished attempts; `unpackTriedAt`,
  `unpackTool`, `unpackToolVersion`, `unpackTotal` (entries the archive lists)
  describe the last one.
- `dms:Image`: an image of a document's `md`; part of the document
  (`document`) and deleted with it. Has content, a `name` (`md` links to it by
  that name), and optionally `page` and `caption`. The images of a document
  belong to its `md`: a new rendering replaces them, new content deletes them.
- `dms:ScanSource`: a scanner or watched folder with its own room (`room`),
  directly below the module room. `name`, `location` (shown only, never
  credentials), `description`, `lastImportAt`; `readers` names the accounts and
  groups meant to read its documents. In this version `readers` gives no right
  by itself: they read through an assignment of `sourceReader` at the source's
  room (see [../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)).
- `dms:Binder`: a file folder collecting documents (`name`, `description`); its
  documents are those that name it in `concerns`.

## Named filters

Work lists for renderers, one per tool family, and for unpackers. A renderer locks documents by
its filter (`POST /v1/locks {"filter": "@dms:needsMdDocling", "limit": 5}`).

| Filter | Documents |
|---|---|
| `needsMdTextLayer` | PDFs not tried yet: their text layer, recorded as family `text` |
| `needsMdOcr` | images (TIFF, JPEG, PNG, WebP, BMP, GIF), and PDFs whose text layer was judged `poor` or `empty` |
| `needsMdDocling` | DOCX, PPTX, XLSX, and PDFs that OCR judged `poor` or `empty` |
| `needsMdConvert` | OpenDocument (ODT, ODS, ODP), legacy Office (DOC, XLS, PPT), RTF |
| `needsMdText` | plain text, HTML, CSV, Markdown, and text parts of mails (`message/delivery-status`, `text/rfc822-headers`, `text/calendar`, `application/ics`, `text/x-amp-html`) |
| `needsMdOcrFirst` | `needsMdOcr` plus PDFs not tried yet: for an OCR renderer where no text layer renderer runs |
| `needsMd` | the documents of the first five lists, in one condition; for overview and figures, not for locking |
| `needsMdplain` | documents with `md` but without `mdplain` (see `setMdplain`) |
| `needsUnpack` | archives (ZIP, tar, gzip: `application/zip`, `application/x-zip-compressed`, `application/x-tar`, `application/gzip`, `application/x-gzip`, `application/x-gtar`, `application/x-compressed-tar`) with content and no `unpackState`, not unpacked yet or `failed` fewer than three times; for unpackers |

A document is in a family's list while it has content but no `md`, and either
has no rendering record yet or the same family failed fewer than three times.
All other outcomes take it off the lists, except that a PDF climbs a ladder:
its text layer first, OCR after the text layer was judged `poor` or `empty`,
docling after OCR was judged `poor` or `empty`. A scan has no text layer, so
it reaches OCR at once; a PDF with a usable text layer ends there. A failure
moves no document up the ladder: after three failed tries of a family it
leaves the lists. A PDF that an OCR renderer took through `needsMdOcrFirst`
skips the text layer. A PDF that docling judged `poor` or `empty` under an
earlier version, when docling came first, stays off the lists; a clerk
removes its rendering record to have it rendered again. Media types
are compared as stored; `import` stores them in lower case without parameters.
Mails get their `md` from the mail module and never match.

**Planned for 0.5.** The ladder stays as the quick first text. On kernel 0.12, docling will also run after the text layer or OCR on every PDF and scan, and its `md` replaces the first one when it succeeds (see [../planned.md](../planned.md#texts)).

A lock takes an object with all its parts (and theirs, images included), and
a lock on more objects than an account may hold fails for the whole list.
`needsUnpack` therefore never offers an archive that has parts
(`unpackState` `started`): an interrupted attempt stays `partial`, and a
clerk has it unpacked again by deleting its parts and its unpacking record
and ending `unpackState`, or the archive gets new content. An archive inside
another is created `waiting` and joins the list when the outer one is
finished.

## Views

| View | Shows |
|---|---|
| `filing` | documents by document date: year, then month; undated ones in their own group |
| `senders` | documents by sender |
| `inbox` | documents without a document date, still to be filed; parts of archives are left out |
| `binders` | binders by first letter with their documents; a file copied into a binder's folder becomes a document concerning it |
| `sources` | scan sources by first letter with location, last import and their imported documents |
| `rendering` | rendering records by outcome, then tool family, with tool, tries and figures |
| `untextured` | documents still without `md` that some renderer can handle (filter `needsMd`) |

A document appears in every view except `rendering` (which lists only
rendering records) with title, date, sender, file name and the number of
objects it concerns, and as files: the content under its file name,
`text.md` (`md`), `text.plain.md` (`mdplain`) and a folder `images` with one
folder per image holding the image file (hence the link
`images/<name>/<name>`).
