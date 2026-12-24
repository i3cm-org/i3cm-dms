# Decisions

Decisions that shape the module, in the format of MADR (Markdown Architectural Decision
Records). Each record states its context, the decision, the alternatives considered and the
consequences. A record is never rewritten in substance: a later decision supersedes it and the
old record points to its successor.

New records start from [the template](0000-template.md).

| Record | Decision | Status |
|---|---|---|
| [0001](0001-mails-and-attachments-are-documents.md) | Mail attachments are documents | accepted |
| [0002](0002-search-reads-a-plain-text.md) | Search reads one plain text per document, and images are linked, never embedded | accepted |
| [0003](0003-content-work-by-external-agents.md) | External agents render and unpack, working from lists | accepted |
| [0004](0004-callers-checked-first-carriers-write.md) | Operations check the caller first and write the rest as the module's carrier | accepted |
| [0005](0005-duplicates-by-content-hash.md) | Duplicates are found by a content hash that names its method | accepted; superseded in part by 0021 |
| [0006](0006-archive-files-are-parts.md) | Files taken out of an archive are parts of the archive, with limits on the tree | accepted |
| [0007](0007-scan-sources-with-own-room.md) | Each scan source has its own room | accepted |
| [0008](0008-rights-at-rooms-for-kernel-0-12.md) | With kernel 0.12, rights act at rooms and records become objects | proposed |
| [0009](0009-renderings-per-tool-family-and-a-ladder.md) | Renderings are recorded per tool family, and a PDF climbs a ladder | accepted |
| [0010](0010-new-content-discards-derived-results.md) | New content discards what was derived from the old content | accepted |
| [0011](0011-importer-creates-but-does-not-read.md) | The importer may create documents but reads nothing | accepted |
| [0012](0012-unpacking-is-not-resumed.md) | An interrupted unpacking is not resumed automatically | accepted; superseded in part by 0020 |
| [0013](0013-frozen-documents-keep-their-references.md) | Frozen documents keep their references; later links are held by the linking side | proposed |
| [0014](0014-derive-for-renderers-and-unpackers.md) | Renderers and unpackers get the right `derive`, not write rights | accepted |
| [0015](0015-images-and-parts-of-frozen-documents.md) | Images and parts of frozen documents are objects of their own | accepted |
| [0016](0016-docling-after-the-first-text.md) | docling runs after the first text and replaces it | accepted |
| [0017](0017-records-are-objects-of-their-own.md) | Records of rendering and unpacking are objects of their own | accepted |
| [0018](0018-the-stock-moves-in-one-repeatable-hook.md) | The stock of earlier versions moves through one repeatable, budgeted operation that leaves frozen objects alone | proposed |
| [0019](0019-inbound-channels.md) | Documents arrive through inbound channels, of which scan sources are one kind | proposed |
| [0020](0020-unpacking-state-at-the-archive.md) | The unpacking of an archive is a state of the archive itself | proposed |
| [0021](0021-every-duplicate-is-stored.md) | Every duplicate is stored, and imports into one channel are held one after the other | accepted |
| [0022](0022-scan-sources-become-channels.md) | Scan sources become channels, and their profiles leave in two steps | accepted |
