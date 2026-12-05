# i3cm-dms

**i3cm brings agentic work to systems of record.** AI agents are fast, flexible and productive. Business software has to be traceable, true to its data and reliable. i3cm joins the two. Every change is a transaction and creates a new version, nothing is overwritten, and every state can be traced and restored. That makes it safe to let agents work directly on the data a business depends on. The same base scales from one person's knowledge store to replacing an ERP.

**Agents work the way they already do.** Today's agents are at home with Unix tools and file systems: `ls`, `cat`, `grep`, `find`, editors and pipes. i3cm meets them there instead of inventing a protocol of their own. The data appears as a file system, and Unix tools read and write it, with the same rights and the same versioning as the API. Agents need no adapter and no training on a new interface, so they work at full speed; our current tests confirm this.

**From notes to an application — if you want one.** Agents like to work in plain Markdown files: notes, decisions, task lists. In i3cm such a working folder is data from the first line — every file is an object with a type and a history — and it can stay that way: flexible, changed by agents and people as the work requires. When a way of working has proven itself, it can be turned into an application with rights, checks and a user interface, while the files remain the same objects. An existing wiki is brought in with one tool, and a mere pile of documents is first turned into such a wiki the way agents already do well.

**Quickstart.** One command starts i3cm on your machine: `podman run --rm -it -v $XDG_RUNTIME_DIR/podman/podman.sock:/run/podman.sock ghcr.io/i3cm-org/i3cm-start:<version> up single`. Details, Docker, macOS and Windows, and the start prompts for agents are in [i3cm-start](https://github.com/i3cm-org/i3cm-start) ([start prompts](https://github.com/i3cm-org/i3cm-start/tree/main/prompts)).

**Under heavy development.** i3cm is young and moves fast. Interfaces, data formats and module contracts are not stable yet, and by design they will change until 1.0. Pin exact versions and expect breaking changes.

**Built with agentic software engineering.** Agents write most of the code, tests and documentation. People set the direction, make the decisions and are responsible for the result. Agents built on other models than the one that wrote a change review it, and every design decision is recorded.

**Free as a base, open for business.** We believe that base software like this should be free: it opens up many possibilities and leaves users in control of their own systems. That is why i3cm is open source under Apache-2.0. We invite everyone to contribute general-purpose modules as open source too, and we also want specialised software on top of i3cm to be offered under commercial licenses. Apache-2.0 allows both, and its explicit patent grant protects everyone who uses or contributes to i3cm.

**Contributions welcome.** Ideas, questions, bug reports and code are all welcome. Topics where help is especially wanted are collected in the [Discussions](https://github.com/i3cm-org/i3cm-base/discussions). The [documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs) explains the concepts.

**This repository** is the `dms` module of [i3cm](https://github.com/i3cm-org/i3cm-base). Modules bring the business functions, such as tasks, documents and mail. The kernel provides objects, versions, rights and the interfaces for people and agents.

## Overview

Document management module for i3cm (namespace `dms:`): documents with content,
media type, versions and texts, filing in rooms and views, search and preview.
It is the common base of the import chain: scans, files, mails and mail
attachments are all documents.

This repository holds the declarative part of the module (`i3cm/`: types,
profiles, named filters, views, translations in German and English, UI
templates) and its operations as a WebAssembly component (`ops/`). It builds on
the storage, full-text search and file-system functions of the i3cm core. The
module requires `base`, is mandatory (every tenant has it) and owns one room,
the module room `dms`.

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
  in the archive's room, is read and written with the rights on the archive,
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
- `dms:ScanSource`: a scanner or watched folder with its own room (`room`).
  `name`, `location` (shown only, never credentials), `description`,
  `lastImportAt`; `readers` are the accounts and groups that may read its
  documents (profile `sourceReader`).
- `dms:Binder`: a file folder collecting documents (`name`, `description`); its
  documents are those that name it in `concerns`.

## Profiles

Rights apply everywhere unless a profile is limited to the module room `dms`
(with the rooms below it, such as the rooms of scan sources).

| Profile | Rights |
|---|---|
| `reader` | reads documents, rendering and unpacking records, images, scan sources and binders |
| `clerk` | `reader`, plus: writes, creates and deletes documents, images and binders, and moves them between rooms (`place`, `remove`, also on the attached rendering and unpacking records, since a move checks every part of the object); writes and deletes rendering and unpacking records (to have a document rendered again; to have an archive unpacked again, also delete its parts and end its `unpackState`) |
| `sourceReader` | reads documents, rendering and unpacking records and images of the scan sources that name the account or one of its groups in `readers`, in every room (the right follows the source, also after a document was filed elsewhere); reads those scan sources in the module room. Parts of an archive from a source are read through the archive; their images, rendering and unpacking records are not (a path from them to the source would take more steps than a right may follow) |
| `renderer` | reads documents and images, creates and writes rendering records, creates images; cannot change a document's attributes, content or texts (results go through `render`) |
| `unpacker` | reads documents, creates and writes unpacking records; cannot create or change documents (parts go through `addParts`); it writes unpacking records, the counts of the limits included, so give it only to trusted unpackers |
| `importer` | creates documents in the module room (so in the scan sources); reads nothing |
| `sourceAdmin` | reads, writes, creates and deletes scan sources in the module room and names their readers; reads accounts and groups. The readers read the source's documents in every room; only `import` and accounts that may write a document (`clerk`) tie a document to a source |

A move checks place and remove for every part of the object: moving a
rendered document needs these rights also on its rendering record, which
`clerk` has in every room.

`keeper` and `roomMaker` belong to the module's own identities, the carriers
`system` and `rooms`, which act only inside the operations below. They are not
meant for accounts.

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

## Operations

`ops/` holds the module's code as a WebAssembly component (`wasm32-wasip2`): the
logic in `ops/logic` with unit tests, a thin component in `ops/component`.
Operations are called with `POST /v1/modules/dms/ops/<name>` and a JSON object
of parameters; files are uploaded first (`POST /v1/uploads`) and passed by
their handle. Each call is one order: if any step fails, nothing is written.
The caller's rights are checked first; what callers may not do themselves the
operations do as the carriers `system` (profile `keeper`) and `rooms` (profile
`roomMaker`).

### `import`

`{upload, mediaType, filename?, source? | room?, title?, documentDate?,
sender?, concerns?}` → `{id, duplicateOf?}`

Stores a file as a document: in the room of the scan source `source` (its id),
else in `room`, else in the module room `dms`. Giving both `source` and `room`
is refused. `source` must be an object id (a UUID): a malformed one gives
`dms.bad_params`, one that names no scan source with its own room gives
`dms.bad_source`. `title` defaults to the file name, else to `Document <date>`;
`documentDate` is `YYYY-MM-DD`; `concerns` lists up to 100 object ids, each of
which the caller must be able to read.

The document is created in the caller's identity, so the caller needs the
right to create documents in that room. With a source, the document is linked
to it and `lastImportAt` is set; imports into one source run one after the
other. `contentHash` is set from the content's SHA-256.

Duplicates are found by `contentHash`. A file already imported from the same
source is refused with `dms.duplicate` (the upload stays unused). Otherwise
the new document points to the original with `duplicateOf`: the oldest
document with that content that is not itself a duplicate. Ids of other
documents (`duplicateOf` in the result, `params.existing` in the error) are
reported only when the caller may read them.

### `render`

`{id, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?,
mdplain?, images?}` → `{id, tries}`

Stores a renderer's result for document `id`; `stage` and `outcome` take the
values of `mdStage` and `mdOutcome`. It writes the rendering record (in the
caller's identity; `tries` continues the count when the last attempt was of the
same family and starts at 1 otherwise; `toolVersion`, `note` and the figures of
an earlier attempt are cleared) and, for `ok`, the images in the document's
room and the texts `md` and `mdplain`. `poor` may carry them too, but only at
the last stage of the document's media type: OCR and the text layer of a PDF
are followed by the next stage, which needs the document without `md`, so
there `poor` with texts is refused (`dms.poor_not_final`); a weak text found at
the end of the ladder is kept for search, and the record still says `poor`. `pages`, `chars`, `tables` and the
`page` of an image are whole numbers of at least 0; anything else is refused
with `dms.bad_params`.

`stage` must name a tool family that handles the document's media type, for
every outcome: `docling` for PDF and the Office Open XML formats, `ocr` for
images and PDF, `convert` for OpenDocument, the older Office formats and RTF,
`text` for PDF (its text layer), plain text, HTML, CSV, Markdown and the text
parts of mails, exactly as in the work lists; media type parameters and case do
not matter. Any other combination, and any media type no family handles, is
refused with `dms.stage_mismatch` before anything is written.

`images` is a list of up to 500 `{upload, mediaType, name, page?, caption?}`.
A name is a plain file name of at most 200 bytes: no leading dot, no
surrounding spaces, no control characters and none of
``/ \ ( ) [ ] < > " ' ` * : ? | # %``. Names must be unique within one call,
compared without regard to case. `md` links to an image as
`images/<name>/<name>`.

The renderer's order is bound to the version of the document read at the start,
so two renderers without a lock cannot both write: the second gets
`version.changed`. Then, with texts, the module's carrier deletes the images the
document still has from an earlier `md` (at most 500; more are refused with
`dms.too_many_images`) and writes the texts; results without texts leave the
images.
A failing step cancels the whole call. A document that has `md` is refused
(`dms.md_present`). To render a document again, end `md` and `mdplain` and
remove its rendering record (detach `dms:Rendition`), or give it new content.

Also refused: `ok`, or `poor` with texts, without both texts (report an empty
result as `empty`), texts or images with another outcome than `ok` or `poor`, `data:` URIs in the texts, mails,
documents without content, documents the caller cannot read.

A renderer's lock on the document covers the whole operation: pass it in the
header `I3cm-Lock`.

### `setMdplain`

`{id, mdplain}` → `{id}`

Stores `mdplain` for a document that has `md` but no `mdplain` (filter
`needsMdplain`), for example when `md` was written through a view. The caller
must be able to read the document and to record renderings for it (write the
attached rendering record, or attach one) or to write the document: in
practice a `renderer` or a `clerk`. Attaching is asked as
`create@dms:Rendition`; a core that does not answer that question lets
renderers store `mdplain` only where a rendering record is attached. Refused:
an empty text, a `data:` URI, a document without `md` or with `mdplain`.

### `addParts`

`{id, parts: [{upload, mediaType, path, size, filename?}], contentHash?, tool?, toolVersion?}`
→ `{parts: [{path, id}]}`

Stores up to 50 files an unpacker took out of the archive `id` (filter
`needsUnpack`, profile `unpacker`) as its parts. `path` is the file's path in
the archive with `/` between segments: not empty, no leading `/`, no empty,
`.` or `..` segment, no backslash, no control characters, at most 1024 bytes,
unique in the call. `size` is the unpacked size in bytes. `filename` (a plain
file name, as for images) defaults to the last segment of `path` with
characters that are not allowed replaced by `_`; it is also the title.

Before anything is written: the archive must have content of a media type of
`needsUnpack` (`dms.not_an_archive`) and no closed attempt (`ok`, `empty`,
`skipped`: `dms.unpack_closed`); an archive inside another needs an unpacking
record on the outermost archive, which holds the counts of the tree
(`dms.outermost_not_unpacked`: unpack the outermost archive first) that is
not `partial` (`dms.outermost_in_progress`, 409), and every archive between
must be finished too (`dms.container_in_progress`, 409): release the lock
without a report, the archive comes back when they are; an archive that is
`waiting` inside another is refused (`dms.archive_waiting`, 409; if the
outer archive is abandoned, a clerk finishes it or ends `unpackState`); with
`contentHash` (`sha256:` and the `content.sha256` of the object view, read
when the archive was taken) the archive must still have that content
(`dms.content_changed`, 409). Unpackers send it with every call: content
replaced between two calls deletes the parts and the record, and a call
without the hash would take the new archive for a fresh one. A path the archive has a part for
already refuses the call with `dms.duplicate_part` (409) and lists those parts
in `params.existing` (`[{path, id}]`): leave them out and send the rest again;
the whole tree of an outermost archive (its parts, the parts of archives among
them, and so on) holds at most 10,000 parts and 4 GiB (`dms.too_many_parts`):
close the archive with `skipped` and the note `archive.limit`. Then, in the
caller's identity and bound to the version of the archive read before, the
unpacking record (`partial`, counts added); as the module's carrier, the parts
(documents in the archive's room with `title`, `archivePath` and `archiveId`, their
content from the caller's uploads, which this uses up, linked to the archive
as `container`) and the counts of the tree on the outermost archive. Parts are
documents like any other and go through the renderers' lists. The room, the
type and the attributes of a part are the module's; other fields of the call
are ignored.

An unpacker can thereby place up to 10,000 documents (4 GiB) per outermost archive in
every room in which it can read an archive that is not closed; that is what
the profile is for. Give it to trusted unpackers only.

For an archive inside another, this also writes the outermost archive, bound
to the version read: while another archive of the tree adds parts, the core
may answer `version.changed`; repeat the call under the same lock (after the
first group the archive is `started` and does not come back to the list).
Archives inside stay `waiting` while the outer archive is open; under an
abandoned one they go when a clerk deletes its parts. The sizes are the unpacker's word: the limits
hold for unpackers that report them truly, and the counts of the tree only
grow (parts deleted later are not subtracted). To unpack an archive again, a
clerk deletes its parts and its unpacking record and ends `unpackState`, or the archive gets new
content (see `onContent`). The archive gets `unpackState` `started`; a part
that is an archive itself gets `waiting`.

### `finishUnpack`

`{id, outcome, contentHash?, tool?, toolVersion?, total?, note?, md?, mdplain?}` →
`{id, tries}`

Closes an attempt: `ok` (every readable file is a part), `empty` (the archive
holds no files), `skipped` (not unpacked, or not completely; the reason in
`note`; parts already stored stay), `failed` (a broken archive; the filter
offers an archive without parts again until the third try). `empty` is
refused for an archive with parts (`dms.unpack_outcome`), a closed attempt
as well (`dms.unpack_closed`), a `waiting` archive and other content than
`contentHash` names as with `addParts`. Every outcome ends `waiting` on the archives
inside, which then join the list. `md`, the table of contents, comes only
with `ok` or `skipped`; `mdplain` defaults to it; an earlier table of contents
is replaced; no `data:` URI. The record is written in the caller's identity,
bound to the version read (`unpackTries` counts the call; `tool`,
`toolVersion`, `note` and `total` of an earlier attempt are cleared), the texts as the
carrier. An unpacker's lock on the archive covers both operations: pass it in
the header `I3cm-Lock`.

### `createScanSource`

`{name, parent?, location?, description?, readers?}` → `{id, room}`

Creates a scan source, in the caller's identity, with its own room named like
it under the room `parent` (by default the module room `dms`). The rights of
`sourceAdmin` and of the module's carrier cover the module room and the rooms
below it, so `parent` has to lie there. `readers` lists up to 50 ids of
accounts or groups the caller can read; name a group instead of many accounts.
A `location` with credentials (`user@host`, `scheme://user:password@host`) is
refused: credentials belong to the importer's configuration.

### Hook `onContent`

Runs after new content of a document (also of subtypes), on every way of
writing content, and keeps `contentHash` in step with it. On first content it
sets the hash. When the content was replaced, it also ends `md` and `mdplain`,
deletes the images, detaches the rendering record and ends the link
`duplicateOf`, so that the document falls into its renderer's filter again;
of an archive it also deletes the parts (and theirs) and detaches the
unpacking record and ends its `unpackState`, so that the new archive is
unpacked again. All in the
order that wrote the content: replacing the content of an archive with
thousands of parts may exceed the time of one order. A part the carrier may
not delete refuses the new content as a whole: a part under someone else's
lock, opened in an online office, or carrying a type of another module
(deleting needs the right for every type). Release it, or a clerk unlinks it
from the archive, then write the content again. The hook deletes the parts of
any document with new content; its carrier may delete documents only while
they are parts (`container`), so a module that grants writing documents
without deleting them still cannot have unrelated documents deleted.
Documents without content, content for which the core reports no hash, mails
and hashes of other methods (another prefix than `sha256:`) are left alone;
for those the owning module also keeps the parts of an archive.
Needs a core that ends a text with `"content": null`.

### Hook `checkSourceLink`

Runs before a link at the end `source` of a document is made, from either
side, in the identity of the order. The readers of a scan source read its
documents in every room, so tying a document to a source needs the right to
write the document (`write@dms:Document`), not only the source: `import` links
as the module's carrier, a `clerk` files documents. Refused otherwise with
`rights.denied`.

## Errors

Errors are JSON objects with `error_id`, `description`, `params`, `hint` (the
next step) and `status` (the HTTP status).

| Error id | Status | Meaning |
|---|---|---|
| `dms.bad_params` | 400 | a parameter is missing or malformed; `params.param` names it |
| `dms.render_ok_without_texts` | 400 | `render`: outcome `ok`, or `poor` with texts, without both `md` and `mdplain` |
| `dms.render_payload_without_ok` | 400 | `render`: texts or images with another outcome than `ok` or `poor` |
| `dms.md_inline_image` | 400 | `render`, `setMdplain`, `finishUnpack`: a text embeds an image as a `data:` URI |
| `dms.no_hash` | 400 | `import`: the core reported no hash for the content |
| `dms.order_result` | 400 | the core did not report a created object, the document's room, or the archive's version |
| `dms.unknown_operation` | 400 | the component has no operation of that name |
| `dms.image_name_taken` | 400 | `render`: two images of the call have the same name (`params.name`) |
| `dms.bad_source` | 404 | `import`: no scan source with its own room under this id |
| `dms.no_module_room` | 404 | the module room `dms` is missing in this tenant |
| `rights.denied` | 404 | `setMdplain`: the caller may neither record renderings for the document nor write it; hook `checkSourceLink`: linking a document to a scan source without the right to write the document |
| `dms.duplicate` | 409 | `import`: the file was already imported from this scan source (`params.existing`, if readable) |
| `dms.duplicate_part` | 409 | `addParts`: the archive has parts for some of the paths already (`params.existing`) |
| `dms.unpack_closed` | 409 | `addParts`, `finishUnpack`: the archive's attempt is closed (`ok`, `empty`, `skipped`); to unpack it again a clerk deletes its parts and its record and ends `unpackState` |
| `dms.outermost_in_progress` | 409 | `addParts`: the outermost archive of the tree is still being unpacked |
| `dms.container_in_progress` | 409 | `addParts`: an archive between this one and the outermost is not finished |
| `dms.archive_waiting` | 409 | `addParts`, `finishUnpack`: the archive waits for the archive it is a part of (abandoned: a clerk finishes that one or ends `unpackState`) |
| `dms.content_changed` | 409 | `addParts`, `finishUnpack`: the archive has other content than `contentHash` names |
| `dms.md_present` | 409 | `render`: the document has `md` already |
| `dms.mdplain_present` | 409 | `setMdplain`: the document has `mdplain` already |
| `dms.render_mail` | 422 | `render`: mails are not rendered |
| `dms.poor_not_final` | 422 | `render`: `poor` with texts on a stage that another follows (text layer or OCR of a PDF) |
| `dms.stage_mismatch` | 422 | `render`: the tool family `stage` does not handle the document's media type |
| `dms.no_content` | 422 | `render`, `addParts`, `finishUnpack`: the document has no content |
| `dms.too_many_images` | 422 | `render`: more than 500 images of an earlier `md` to replace |
| `dms.no_md` | 422 | `setMdplain`: the document has no `md` |
| `dms.concern_not_readable` | 422 | `import`: the caller cannot read an object named in `concerns` (`params.concern`) |
| `dms.too_many_duplicates` | 422 | `import`: more than 10,000 documents have the same content; `addParts`: too many documents with the paths of the call to check |
| `dms.not_an_archive` | 422 | `addParts`, `finishUnpack`: the document is not an archive of `needsUnpack` |
| `dms.too_many_parts` | 422 | `addParts`: the tree of the outermost archive would exceed 10,000 parts or 4 GiB |
| `dms.outermost_not_unpacked` | 422 | `addParts`: an archive inside another whose outermost archive has no unpacking record |
| `dms.container_chain` | 422 | `addParts`: the chain of archives is deeper than 16 or runs in a circle |
| `dms.unpack_outcome` | 422 | `finishUnpack`: `empty` for an archive with parts |
| `dms.unpack_payload` | 422 | `finishUnpack`: a table of contents with another outcome than `ok` or `skipped` |

Errors of the core (missing rights, a held lock, an object not found) are
passed through with their own id and status.

## Build and test

```sh
cd ops && cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

Status: declarative part checked with the core's `typecat check`; code checked
with unit tests. Built against the module interface `i3cm:module@0.6.6`.

## License

Apache License 2.0, see [LICENSE](LICENSE).
