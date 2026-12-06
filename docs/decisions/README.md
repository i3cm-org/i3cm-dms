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
| [0005](0005-duplicates-by-content-hash.md) | Duplicates are found by a content hash that names its method | accepted |
| [0006](0006-archive-files-are-parts.md) | Files taken out of an archive are parts of the archive, with limits on the tree | accepted |
| [0007](0007-scan-sources-with-own-room.md) | Each scan source has its own room | accepted |
| [0008](0008-rights-at-rooms-for-kernel-0-12.md) | With kernel 0.12, rights act at rooms and records become objects | proposed |
