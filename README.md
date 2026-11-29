# i3cm-dms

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
  the object history, and five texts. `txt` and `html` are the verbatim parts
  of a mail (empty for scans and files); `md` is the best Markdown of the
  content, with images only as links to its parts (`images/<name>/<name>`),
  never embedded; `mdplain` is `md` without images and the only searched text;
  `vision` is Markdown describing what the pages or the image show, written by
  a vision model after `md` and not searched.
  Attributes: `title`, `documentDate`, `sender`, `contentHash` (the duplicate
  key with its method as prefix, `sha256:<hex>` for files). References:
  `concerns` (any objects; each shows its documents at the end `documents`),
  `source` (the scan source it was imported from), `duplicateOf` (the original
  with the same content).
- `dms:Rendition`: record of the last attempt to render a document to `md`,
  attached to the document. `mdStage` is the tool family (`docling`, `ocr`,
  `convert`, `text`), `mdOutcome` the result (`ok`, `poor`, `empty`,
  `skipped`, `failed`), `mdTries` the tries of that family, `mdTriedAt` the
  time. `mdTool`, `mdToolVersion`, `mdPages`, `mdChars`, `mdTables` and
  `mdNote` describe the tool and its result.
- `dms:VisionAttempt`: record of the jobs of a vision model for a document,
  attached to it. `visionOutcome` is `done` (the text `vision` is stored),
  `retry` (a passing fault, the document stays in `needsVision`) or `failed`
  (given up: reported so, or the third job); `visionTries` counts the jobs,
  `visionTriedAt` is the time of the last. `visionToolVersion`, `visionPages`,
  `visionChars`, `visionErrorId` and `visionNote` describe the tool, the
  result or the last fault.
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
| `reader` | reads documents, rendering and vision records, images, scan sources and binders |
| `clerk` | `reader`, plus: writes, creates and deletes documents, images and binders, and moves them between rooms (`place`, `remove`, also on the attached rendering and vision records, since a move checks every part of the object); writes and deletes rendering and vision records |
| `sourceReader` | reads documents, rendering and vision records and images of the scan sources that name the account or one of its groups in `readers`, in every room (the right follows the source, also after a document was filed elsewhere); reads those scan sources in the module room |
| `renderer` | reads documents and images, creates and writes rendering records, creates images; cannot change a document's attributes, content or texts (results go through `render`) |
| `visionRenderer` | reads documents, creates and writes vision records (and so locks documents of `needsVision`); cannot change a document (results go through `storeVision` and `failVision`) |
| `importer` | creates documents in the module room (so in the scan sources); reads nothing |
| `sourceAdmin` | reads, writes, creates and deletes scan sources in the module room and names their readers; reads accounts and groups. The readers read the source's documents in every room; only `import` and accounts that may write a document (`clerk`) tie a document to a source |

A move checks place and remove for every part of the object: moving a
rendered document needs these rights also on its rendering and vision records,
which `clerk` has in every room.

`keeper` and `roomMaker` belong to the module's own identities, the carriers
`system` and `rooms`, which act only inside the operations below. They are not
meant for accounts.

## Named filters

Work lists for renderers, one per tool family. A renderer locks documents by
its filter (`POST /v1/locks {"filter": "@dms:needsMdDocling", "limit": 5}`).

| Filter | Documents |
|---|---|
| `needsMdDocling` | PDF, DOCX, PPTX, XLSX |
| `needsMdOcr` | images (TIFF, JPEG, PNG, WebP, BMP, GIF), and PDFs that docling judged `poor` or `empty` |
| `needsMdConvert` | OpenDocument (ODT, ODS, ODP), legacy Office (DOC, XLS, PPT), RTF |
| `needsMdText` | plain text, HTML, CSV, Markdown |
| `needsMdOcrFirst` | `needsMdOcr` plus PDFs not tried yet: for an OCR renderer where no docling renderer runs |
| `needsMd` | all of the first four; for overview and figures, not for locking |
| `needsMdplain` | documents with `md` but without `mdplain` (see `setMdplain`) |
| `needsVision` | PDFs and images (PNG, JPEG, TIFF) with `md` but without `vision`, with no vision record or one to `retry`: the work list of the vision drone |

A document is in a family's list while it has content but no `md`, and either
has no rendering record yet or the same family failed fewer than three times.
All other outcomes take it off the lists, except that a PDF goes on from
docling to OCR after `poor` or `empty`. Media types are compared as stored;
`import` stores them in lower case without parameters. Mails get their `md`
from the mail module and never match.

## Views

| View | Shows |
|---|---|
| `filing` | documents by document date: year, then month; undated ones in their own group |
| `senders` | documents by sender |
| `inbox` | documents without a document date, still to be filed |
| `binders` | binders by first letter with their documents; a file copied into a binder's folder becomes a document concerning it |
| `sources` | scan sources by first letter with location, last import and their imported documents |
| `rendering` | rendering records by outcome, then tool family, with tool, tries and figures |
| `untextured` | documents still without `md` that some renderer can handle (filter `needsMd`) |

A document appears in every view except `rendering` (which lists only
rendering records) with title, date, sender, file name and the number of
objects it concerns, and as files: the content under its file name,
`text.md` (`md`), `text.plain.md` (`mdplain`), `text.vision.md` (`vision`) and a folder `images` with one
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
room and the texts `md` and `mdplain`. `pages`, `chars`, `tables` and the
`page` of an image are whole numbers of at least 0; anything else is refused
with `dms.bad_params`.

`images` is a list of up to 500 `{upload, mediaType, name, page?, caption?}`.
A name is a plain file name of at most 200 bytes: no leading dot, no
surrounding spaces, no control characters and none of
``/ \ ( ) [ ] < > " ' ` * : ? | # %``. Names must be unique within one call,
compared without regard to case. `md` links to an image as
`images/<name>/<name>`.

The renderer's order is bound to the version of the document read at the start,
so two renderers without a lock cannot both write: the second gets
`version.changed`. Then, with `ok`, the module's carrier deletes the images the
document still has from an earlier `md` (at most 500; more are refused with
`dms.too_many_images`) and writes the texts; other outcomes leave the images.
A failing step cancels the whole call. A document that has `md` is refused
(`dms.md_present`). To render a document again, end `md` and `mdplain` and
remove its rendering record (detach `dms:Rendition`), or give it new content.

Also refused: `ok` without both texts (report an empty result as `empty`),
texts or images with another outcome, `data:` URIs in the texts, mails,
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

### `visionJob`, `storeVision`, `failVision`

The job contract of the vision drone for the work list `needsVision`; the drone
locks the document (its account needs `visionRenderer`) and passes the lock to
`storeVision` and `failVision`, releasing it there.

- `visionJob {id}` → `{worker: "vision", task: {mediaType}, inputs: [{name:
  "content", object, sha256}]}`: the input of the job, the same for the same
  job. Writes nothing.
- `storeVision {id, status: "done", texts: {vision}, metrics?: {pages?,
  chars?}, toolVersion?}` → `{id, tries}`: records the job as `done` and
  stores the text `vision`. Other figures in `metrics` are ignored; other
  texts and other statuses are refused.
- `failVision {id, status: "failed" | "retry", errorId, description, hint?}` →
  `{id, tries, outcome}`: records the fault. `retry` keeps the document in the
  work list up to the third job, which is recorded as `failed`; `failed` gives
  it up at once.

The record is written in the caller's identity and bound to the version of the
document read at the start; the text is written as the module's carrier. All
three refuse a document outside the work list (`dms.not_for_vision`) and a
closed job: `dms.vision_present` or `dms.vision_failed`, both 409, so that a
drone may take a 409 of `failVision` as reported already. To have a document
described again, a `clerk` ends `vision` and removes its vision record.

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
sets the hash. When the content was replaced, it also ends `md`, `mdplain` and
`vision`, deletes the images, detaches the rendering and vision records and
ends the link
`duplicateOf`, so that the document falls into its renderer's filter again.
Documents without content, content for which the core reports no hash, mails
and hashes of other methods (another prefix than `sha256:`) are left alone.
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
| `dms.render_ok_without_texts` | 400 | `render`: outcome `ok` without `md` and `mdplain` |
| `dms.render_payload_without_ok` | 400 | `render`: texts or images with another outcome than `ok` |
| `dms.md_inline_image` | 400 | `render`, `setMdplain`, `storeVision`: a text embeds an image as a `data:` URI |
| `dms.no_hash` | 400 | `import`: the core reported no hash for the content |
| `dms.order_result` | 400 | the core did not report a created object or the document's room |
| `dms.unknown_operation` | 400 | the component has no operation of that name |
| `dms.image_name_taken` | 400 | `render`: two images of the call have the same name (`params.name`) |
| `dms.bad_source` | 404 | `import`: no scan source with its own room under this id |
| `dms.no_module_room` | 404 | the module room `dms` is missing in this tenant |
| `rights.denied` | 404 | `setMdplain`: the caller may neither record renderings for the document nor write it; hook `checkSourceLink`: linking a document to a scan source without the right to write the document |
| `dms.duplicate` | 409 | `import`: the file was already imported from this scan source (`params.existing`, if readable) |
| `dms.md_present` | 409 | `render`: the document has `md` already |
| `dms.mdplain_present` | 409 | `setMdplain`: the document has `mdplain` already |
| `dms.vision_present` | 409 | `visionJob`, `storeVision`, `failVision`: the document has `vision` already |
| `dms.vision_failed` | 409 | `visionJob`, `storeVision`, `failVision`: the vision model gave up on the document |
| `dms.render_mail` | 422 | `render`: mails are not rendered |
| `dms.no_content` | 422 | `render`: the document has no content |
| `dms.too_many_images` | 422 | `render`: more than 500 images of an earlier `md` to replace |
| `dms.no_md` | 422 | `setMdplain`: the document has no `md` |
| `dms.not_for_vision` | 422 | `visionJob`, `storeVision`, `failVision`: not a PDF or image with content and `md` |
| `dms.concern_not_readable` | 422 | `import`: the caller cannot read an object named in `concerns` (`params.concern`) |
| `dms.too_many_duplicates` | 422 | `import`: more than 10,000 documents have the same content |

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
