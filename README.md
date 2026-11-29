# i3cm-dms

Document management module for i3cm (namespace `dms:`): documents with content,
media type, versions and texts, filing in rooms and views, search and preview.
It is the common base of the import chain: scans, files, mails and mail
attachments are all documents.

This repository holds the declarative part of the module (types, profiles,
aspects, translations and UI templates) and its operations as a WebAssembly
component (`ops/`). It builds on the storage, full-text
search and file-system functions of the i3cm core.

## Types

- `dms:Document`: content plus four texts. `txt` and `html` are the verbatim
  parts of a mail; `md` is the best Markdown of the content, with images only as
  links to its parts (`images/<name>/<name>`); `mdplain` is `md` without images
  and the only searched text. `contentHash` is the duplicate key with its method
  as prefix (`sha256:<hex>` for files), `duplicateOf` points to the original.
- `dms:Rendition`: record of the last attempt to render a document to `md`,
  attached to it: tool family (`docling`, `ocr`, `convert`, `text`), outcome
  (`ok`, `poor`, `empty`, `skipped`, `failed`), tries, tool and figures of the
  result.
- `dms:Image`: an image taken from a document, part of it.
- `dms:ScanSource`: a scanner or watched folder with its own room; `readers`
  name who may read its documents.
- `dms:Binder`: a file folder collecting documents.

## Profiles

`reader`, `clerk`, `sourceReader` (documents of the scan sources that name the
account in `readers`, wherever they were filed), `renderer` (reads documents,
records rendering attempts, cannot change documents), `importer` (creates
documents in scan sources, reads nothing), `sourceAdmin`.

## Named filters

Work lists for renderers, one per tool family: `needsMdDocling` (PDF, DOCX,
PPTX, XLSX), `needsMdOcr` (images, and PDFs that docling judged `poor` or
`empty`), `needsMdConvert` (OpenDocument, legacy Office, RTF), `needsMdText`
(plain text, HTML, CSV, Markdown), and `needsMd` for all of them.
`needsMdOcrFirst` is `needsMdOcr` plus PDFs not tried yet, for an OCR renderer
where no docling renderer runs. `needsMdplain` holds documents with `md` but
without `mdplain`. A document
matches while it has content but no `md`, its family has not tried it yet or
failed fewer than three times. Media types are compared without parameters.

## Views

`filing`, `senders`, `inbox`, `binders`, `sources`, `rendering` (records by
outcome and tool family) and `untextured` (documents still without `md`).

## Code

`ops/` holds the module's code as a WebAssembly component (`wasm32-wasip2`): the
logic in `ops/logic` with unit tests, a thin component in `ops/component`. Its
carriers are `system` (profile `keeper`) and `rooms` (profile `roomMaker`).

- `import {upload, mediaType, filename?, source? | room?, title?, documentDate?,
  sender?, concerns?}` stores a file as a document in a scan source (in its
  room), in a room, or in the module room `dms`. The caller's rights are checked first. Imports into one source run one after the other; a file
  already imported from the same source is refused with `dms.duplicate` (the
  upload stays unused), otherwise the document points to the original with
  `duplicateOf`. Ids of other documents are only reported when the caller may
  read them.
- `render {id, stage, outcome, tool, toolVersion?, pages?, chars?, tables?,
  note?, md?, mdplain?, images?}` stores a renderer's result: the rendering
  record (tries counted per tool family), the images in the document's room and,
  for `ok`, `md` and `mdplain`. With `ok`, images the document still has from
  an earlier `md` are deleted first: to render a document again, end `md` and
  `mdplain` and remove its rendering record. Refused: `ok` without both texts,
  texts or images without `ok`, `data:` URIs in the Markdown, two images of one
  name, documents that have `md`, mails. A renderer's lock on the document
  covers the whole operation (header `I3cm-Lock`).
- `setMdplain {id, mdplain}` stores `mdplain` for a document that has `md`
  but none (filter `needsMdplain`), for accounts that may record renderings
  (write the attached rendering record or attach one) or write the document.
  Attaching is asked as `create@dms:Rendition`; a core that does not answer it
  lets renderers store `mdplain` only where a rendering record is attached.
- `createScanSource {name, parent?, location?, description?, readers?}` creates
  a scan source with its own room under `parent` (by default the module room
  `dms`); locations with credentials are refused.
- Hook `onContent`, after new content of a document (also of subtypes): keeps
  `contentHash` in step with the content; when the content was replaced, it ends
  `md` and `mdplain`, deletes the images and detaches the rendition record, so
  that the document falls into its renderer's filter again. Mails and hashes of
  other methods are left alone. Needs a core that ends a text with
  `"content": null`. It also ends the link `duplicateOf`.

```sh
cd ops && cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

Errors carry `hint` (the next step) and `status` (409 for conflicts with the
current state, 404 for objects not found, 422 for requests refused for this
object, else 400). Objects named in `concerns` must be readable for the caller.

Status: declarative part checked with the core's `typecat check`; code checked
with unit tests. Built against the module interface `i3cm:module@0.6.6`.

## License

Apache License 2.0, see [LICENSE](LICENSE).
