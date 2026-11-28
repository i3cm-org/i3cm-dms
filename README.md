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
- `dms:Image`: an image taken from a document, part of it.
- `dms:ScanSource`: a scanner or watched folder with its own room; `readers`
  name who may read its documents.
- `dms:Binder`: a file folder collecting documents.

## Profiles

`reader`, `clerk`, `sourceReader` (documents of the scan sources that name the
account in `readers`), `importer` (creates documents in scan sources, reads
nothing), `sourceAdmin`.

Status: declarative part checked with the core's `typecat check`. Operations
(`import`, `render`, `createScanSource`), named filters for converters and the
rendition record follow.

## License

Apache License 2.0, see [LICENSE](LICENSE).
