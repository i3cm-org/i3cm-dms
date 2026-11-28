# i3cm-dms

Document management module for i3cm (namespace `dms:`): documents with content,
media type, versions and texts, filing in rooms and views, search and preview.
It is the common base of the import chain: scans, files, mails and mail
attachments are all documents.

This repository holds the declarative part of the module (types, profiles,
aspects, translations and UI templates). It builds on the storage, full-text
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
account in `readers`), `renderer` (reads documents, records rendering attempts,
cannot change documents), `importer` (creates documents in scan sources, reads
nothing), `sourceAdmin`.

## Named filters

Work lists for renderers, one per tool family: `needsMdDocling` (PDF, DOCX,
PPTX, XLSX), `needsMdOcr` (images, and PDFs that docling judged `poor` or
`empty`), `needsMdConvert` (OpenDocument, legacy Office, RTF), `needsMdText`
(plain text, HTML, CSV, Markdown), and `needsMd` for all of them. A document
matches while it has content but no `md`, its family has not tried it yet or
failed fewer than three times. Media types are compared without parameters.

## Views

`filing`, `senders`, `inbox`, `binders`, `sources`, `rendering` (records by
outcome and tool family) and `untextured` (documents still without `md`).

Status: declarative part checked with the core's `typecat check`. Operations
(`import`, `render`, `createScanSource`) and the content hook follow.

## License

Apache License 2.0, see [LICENSE](LICENSE).
