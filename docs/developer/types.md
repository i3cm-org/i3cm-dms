# Types, named filters and views

> Describes module 0.5.4 (requires kernel 0.12.4 or later); not every later change is worked
> in (some are marked "since" with their version); all are listed in [../../CHANGELOG.md](../../CHANGELOG.md). The current version is
> 0.8.0-alpha.2 (requires kernel 0.13.0-beta.5 or later); where this page and its code differ, the
> code decides. The plan for 0.5 and 0.6 (historical) is in [../planned.md](../planned.md).

The declarative part of the module lies in `i3cm/`: types in `i3cm/types/documents.ts`, profiles, filters, operations and hooks in `i3cm/module.ts`, views in `i3cm/aspects/documents.ts`, texts in `i3cm/i18n/`, the UI template in `i3cm/ui/dms.html`.

## Types

- `dms:Document`: binary content with media type and file name, versions from
  the object history, and four texts. `txt` and `html` are the verbatim parts of
  a mail (empty for scans and files); `md` is the best Markdown of the content,
  with images only as links to its parts (`images/<name>/<name>`), never
  embedded; `mdplain` is cut from `md` by the module whenever `md` is written,
  on every way (without images, HTML comments and raw HTML; links keep their
  text), and is the text searched in place of `md` (`md` carries `@noSearch`
  and `@noGrep`; the mail texts `txt` and `html` stay in the full-text search). `md` and `mdplain` are **derived texts**
  (`@derivedTexts`): they stay writable with the right `derive` when the
  document is frozen; `txt` and `html` are content and freeze with it.
  Attributes: `title`, `documentDate`, `sender`, `contentHash` (**deprecated**
  since 0.6.0-alpha.3: the duplicate key of earlier versions, `sha256:<hex>`
  for files; the module no longer writes it and finds duplicates by the
  kernel's `_content.sha256`, which a redaction rewrites; the step
  `contentHash` of `upgradeStock` removes it from the current version of
  documents that are not frozen, earlier versions keep it; it goes in a later
  version; a value with another prefix belongs to the module that wrote it).
  References:
  `concerns` (any objects; each shows its documents at the end `documents`;
  weak since 0.7.0-alpha.20: it protects nothing, and deleting the target ends the link),
  `source` (deprecated since 0.7.0-alpha.3, only read: the scan source a
  document stored before 0.6.0 was imported from, the same object as its
  channel; frozen documents keep only this, no operation sets it any more;
  since 0.7.0-alpha.30 only the module's carriers link or unlink it, hook
  `guardChannel`),
  `duplicateOf` (the original
  with the same content). These three are data of the document: linking and
  unlinking need the right to write it (and `source` the module's own code), and on a frozen
  document they are fixed.
  The binders holding a document show at its end `binders`. A file taken out of
  an archive is a part of it: `container` points to the archive (`@partOf` with
  `@inheritsRights`: it lies in the rooms of the archive, is read and written
  with the rights on the archive, moves with it and is deleted with it; the
  archive shows its parts at the end `parts`), `archivePath` is its path in the
  archive, `archiveId` repeats the archive's id so that its parts can be
  searched (queries do not follow references). A file taken out of a **frozen**
  archive is a **loose part** instead: `containerOf` points to the archive (a
  plain reference, weak since 0.7.0-alpha.20; the archive shows its loose parts at the end `looseParts`),
  and `looseOf` holds the archive's id, set by the module and never to be
  changed. The module places a loose part in all rooms of the archive and
  deletes it with the archive; it is read with the rights on documents in those
  rooms and is not frozen with the archive. Since 0.7.0-alpha.3 the files of an
  archive at the fourth level below the outermost archive (the kernel nests
  parts at most four levels deep; the level counts `container` up to the first
  `containerOf`) are loose parts too, placed in all rooms of the outermost
  archive; a loose part is a whole of its own, so the files of an archive among
  them are parts again. A document carries at most one of
  `container` and `containerOf`. `addParts` finds duplicate paths and
  `finishUnpack` the archives inside through `archiveId`: a clerk who changes it
  hides a part from both. The `md` of an archive is its table of contents.
  `unpackState` at the document is kept from earlier versions only; the module
  ends it and no longer writes it. `archiveSha256` (since 0.7.0-alpha.1) at a
  part is the hash of the archive's content it was stored or confirmed for:
  parts of earlier content are reconciled by the next unpacking (a query of
  `addParts` confirms one too). `archiveRun` (0.6.0-alpha.3 to 0.6.0-alpha.5,
  deprecated) was the `unpackRun` of the archive's record; `upgradeStock` ends
  it. `contentPending` (since 0.6.0-alpha.5), set by the module,
  is the media type of new content the document's records have not caught up
  with (since 0.7.0-alpha.1 for renderings only: an archive's work type follows
  new content at once): the content hook sets it instead of writing a record, the work lists
  offer the records by it, and the module empties it once no record is left
  on earlier content (after the next operation on a record, `retry`,
  `sweepRecords` or the step `contentPending` of `upgradeStock`). Only the
  module's carriers set or empty it (hook `guardDocument`,
  `dms.document_managed`).
- `dms:RenderRecord`: the rendering record of a document, an object of its own
  in the work room `dms-work` (see [Records](#records)). `documentId` and the
  end `document` name the document (`document` is weak since 0.7.0-alpha.20: the
  record never holds up its document, and deleting the document ends the link); `mediaType` (lower case, without
  parameters) and `hasMd` are copies of the document's, kept by the module.
  `mdStage` is the tool family of the last attempt (`docling`, `convert`,
  `text`; `ocr` only in records of earlier versions), `mdOutcome` its result
  (`ok`, `poor`, `empty`, `skipped`, `failed`), `mdTries` the tries of that family (0 before the first),
  `mdTriedAt` the time. `mdTool`, `mdToolVersion`, `mdPages`, `mdChars`,
  `mdTables` and `mdNote` describe the tool and its result. `imagesPending`
  says that `md` was stored for a frozen document without its images, by
  0.5.0-alpha.2 to alpha.4; `retry` renders it again with loose images, and
  every call of `render` that stores `md` empties it.
  `doclingOutcome` and `doclingTries` record docling after an earlier stage
  (see [Named filters](#named-filters)): the outcome of its last try and the
  tries, counted by the module, empty before the first. `ok` replaced `md`
  (`mdStage` is then `docling`); any other outcome left `md`, `mdStage` and
  `mdOutcome` as the earlier stage did, and `doclingNote` keeps tool, version
  and note of that try (`<tool> <toolVersion>: <note>`; `ok` empties it).
  `doclingBacklog` marks a record of the backlog (a document that already had
  `md` when the tenant was upgraded); it is `true` or empty. Every way of
  starting again (`retry`, new content, `md` ended) empties these four fields
  with the rest of the attempt. `inputSha256` (since 0.6.0-alpha.3) is the
  kernel's hash of the content the record's work is on, written at create,
  reset and with each result; `onContent` compares it to tell the same bytes
  from new content (empty: unknown, filled by the next result or
  `upgradeStock`). A record on other content than its document's is stale
  and is reset by the next operation on it (since 0.6.0-alpha.5). `caughtUp`
  (since 0.6.0-alpha.5, `true` or empty, on both record types) says that the
  record caught up with new content while its document still carries the mark
  `contentPending` (another record is still on earlier content, or the
  document was frozen before the mark could be emptied); the work lists then
  go by its own fields. Emptying the mark empties it too.
- `dms:UnpackPending` (since 0.7.0): attached to an archive that is to be
  unpacked; `sha256` (indexed) names the content to unpack. A work type that
  holds the archive open for freezing (`@noFreeze`), moves with it (an
  attached type; until 0.7.0-alpha.22 marked `@movesWithHost`, which kernel
  0.13.0-beta.3 no longer needs) and is a processing type of the kernel (`@retries(3)`,
  `@failureContext("unpack")`): the kernel generates
  `dms:UnpackPendingFailure`, attaches it after the last failed attempt and
  alone writes it. Attached with new content, by `retry` and by
  `upgradeStock`, detached by `finishUnpack` (and with the failure by the
  kernel's `discard`). Because of `@noFreeze` an order that creates an archive
  with content and freezes it at once is refused (`object.no_freeze`). A
  failure for good stays when the archive gets new content: only the kernel
  writes the failure type, so the archive is unpacked again only after the
  failure is resolved in the failure list. Because the unpacker's lock on the
  work type lies on the archive, new content of an archive that is being
  unpacked is refused with `lock.held` until the unpacking ends or the lock
  expires (before 0.7.0 the lock lay on a record, and new content did not
  wait).
- `dms:UnpackLog` (since 0.7.0): attached to an archive, the last unpacking
  that came through: `sha256`, `tool`, `toolVersion`, `at`, `partCount`,
  `byteCount`, `total`, `notes` (a list of `{code, path?, id?, count?}`;
  `count` is a non-negative integer, such as the entries a summary note
  stands for), and since 0.7.0-alpha.25 `unpackKept` (the ids of the parts
  of earlier content `finishUnpack` left in place: an open task, a live
  reference, not proven free, frozen parts inside; at most 200) and
  `unpackKeptMore` (`true` when there are more, or not all were read); the hook `checkArchives` lets these parts pass. Moves with
  the archive. Written by `finishUnpack`, by `upgradeStock` from an unpacking
  record of an earlier version (its free-text note becomes the code
  `archive.encrypted` or `archive.limit` when it named one of them, else
  `legacy.note`; the text is not kept, since 0.7.0-alpha.2), and by the hook `onUnpackDetached`
  with the note `discarded` (tool `unknown`) when the work type leaves the
  archive without `finishUnpack`, as at a discard in the failure list. A discard
  deletes nothing: the parts stay until a clerk's `retry` or until the archive is
  deleted. A clerk who detaches `dms:UnpackPending` directly (clerks may delete
  it) discards the unpacking the same way; nothing appears in the failure list.

  **Rights on the facets (for other modules too).** Deleting, freezing and
  moving an archive need `delete`, `freeze` or `place`/`remove` on `*` or on a
  type the document has carried since its creation (`dms:Document` for a plain
  document). Types attached later, such as the work type, the log and the
  failure type, count for none of these and go along with their host
  (deleting and freezing since kernel 0.13.0-beta.1, moving since
  0.13.0-beta.3). A right only on such an attached type deletes, freezes or
  moves nothing.
- `dms:EInvoicePending` (since 0.7.0-alpha.15, first form): attached to a
  document, `einvoiceSha256`: work to do, read the e-invoice in the content with this
  hash. `@noFreeze`, `@retries(3)`, failure context
  `dms:einvoice` (failure type `dms:EInvoicePendingFailure`). Attached by the
  content hook in a channel whose `einvoiceDetection` is `true`, to documents
  of `application/xml`, `text/xml` and `application/pdf`, and by `retry` with
  `what: "einvoice"`; detached by `finishEInvoice`. A drone locks documents by
  the named filter `einvoice`.
- `dms:EInvoiceLog` (since 0.7.0-alpha.15, first form): attached to a document,
  the last reading that came through: `einvoiceSha256`, `einvoiceOutcome`
  (`found`, `none`, `failed`; indexed), `einvoiceAt`, `einvoiceTool`,
  `einvoiceToolVersion`, `einvoiceNotes` (as `notes` in `dms:UnpackLog`). Moves and freezes with the document. The invoice data is
  no type of `dms`. As for unpacking, deleting a document needs `delete` on
  each of these types it carries (clerks and the carrier have it), freezing one
  `freeze` on `dms:EInvoiceLog` (and the failure type), moving one
  `place`/`remove` on the failure type.
- `einvoiceDetection` (since 0.7.0-alpha.15) at `dms:Channel`: boolean, off when
  absent; the switch for the reading of e-invoices in the channel's documents.
  Changed only by a channel admin at a channel `dms` made, or by the owning
  module's carrier at an adopted channel (`guardChannel`).
- `archiveSha256` (since 0.7.0, indexed) at a part: the hash of the archive's
  content the part was stored or confirmed for; replaces `archiveRun`, which
  `upgradeStock` ends (deprecated).
- `dms:UnpackRecord` (deprecated since 0.7.0: `upgradeStock` turns the records
  of documents that are not frozen into `dms:UnpackPending` and
  `dms:UnpackLog`; those of frozen documents stay, only read): the unpacking record of an archive, in the work room.
  `documentId` and `document` as above (`document` weak as well). Before 0.7.0-alpha.1: `unpackState` was
  `waiting` while the archive lay in another that was not finished, and `stale`
  while parts of earlier content were still to be cleared (`retry`); since then
  only records of frozen archives remain, read only. `unpackOutcome` is
  `partial` while parts are being added, then `ok`, `empty` (no files),
  `skipped` (reason in `unpackNote`, e.g. `archive.encrypted`, `archive.limit`,
  or `frozen` for a frozen archive that 0.5.0-alpha.2 to alpha.4 did not unpack,
  which `retry` unpacks now) or `failed`. `unpackParts` and `unpackBytes` count
  the archive's parts and their unpacked size; only at the record of an
  outermost archive, `unpackTreeParts` and `unpackTreeBytes` count the whole
  tree of archives inside it. `unpackTries` counts finished attempts;
  `unpackTriedAt`, `unpackTool`, `unpackToolVersion`, `unpackTotal` (entries the
  archive lists) describe the last one. `inputSha256` as at the rendering
  record; `unpackRun` (0.6.0-alpha.3 to 0.6.0-alpha.5) counted the contents of
  the archive that replaced parts were stored for.
  Both records carry `dismissed` (since 0.6.0-alpha.4): true when `dismiss`
  closed the work given up as `skipped`; only `dismiss` sets it, and every
  reset of the record and every later result empties it. Who and when is in
  the record's version list (`history`).
- `dms:UpgradeFailure`: the mark of an object whose writing failed in
  `upgradeStock` for a reason other than a lock or a version conflict, in the
  work room (`objectId`, `step` (indexed since 0.8.0-alpha.4), `cause`, the kernel's `error_id`, and `tries`,
  the real failures counted); written and deleted by the module's carrier, read
  by clerks. Below 3 the object is tried again in the next pass and the mark
  goes when it comes through; at 3 the mark is final, and every step passes the
  object over until a run with `retryFailed` deletes the marks, or the document
  is deleted (hook `onGone`). `acceptedAt` (since 0.6.0-alpha.4) says when a final
  mark was accepted with `acceptFailure` (named filter `acceptedFailures`; who
  accepted it is in the mark's version list): the mark stays and the
  object is still passed over, but the mark carries no task. A mark of 0.5.1 has no `tries` and counts none (see
  [operations.md](operations.md#upgradestock)).
- `dms:Rendition` and `dms:UnpackAttempt`: the records of versions before
  0.5.0-alpha.2, attached to documents. **Read only**: no filter reads them, no
  code writes them; `retry` and new content detach them from documents that
  are not frozen.
- `dms:Image`: an image of a document's `md`; part of the document
  (`document`) and deleted with it. Has content, a `name` (`md` links to it by
  that name), and optionally `page` and `caption`. The images of a document
  belong to its `md`: a new rendering replaces them, new content deletes them.
  An image of a **frozen** document is a **loose image** instead: `of` points
  to the document (a plain reference, weak since 0.7.0-alpha.20; the document shows its loose images at
  the end `looseImages`), and `looseOf` holds the document's id, set by the
  module and never to be changed. `md` links it as
  `loose-images/<name>/<name>`. The module places a loose image in all rooms of
  the document and deletes it with the document; it is read with the rights on
  images in those rooms and is not frozen with the document. An image carries
  `document` or `of`, not both.
- `dms:Channel` (since 0.6.0-alpha.1, `@noFreeze`): one inbound stream with
  its own room (`channelRoom`): directly below the module room for a channel
  made by `createChannel`, wherever it lies for a channel adopted from another
  module. `name`, `kind` (searchable, free: `scanner`, `folder`, `upload`,
  `mailbox`, `phone`, …), `description`, `location`, `channelReaders` (weak
  since 0.7.0-alpha.20: deleting a reader ends the link),
  `state` (`active`, `paused`, `retired`), and
  `ingestTypes`/`ingestRooms` (what an ingester must be allowed to create
  where). No times: since 0.7.0-alpha.1 `lastImportAt` and `lastSeenAt` are no
  longer declared; the last delivery is the newest document at `arrivals`. A
  fault of the stream and the items refused for good lie in types
  of their own on the channel, `dms:ChannelFault` and `dms:RejectedCases`
  (below). A document points to its channel at `channel` (opposite end
  `arrivals`). The module writes `channelRoom`, `kind`, `ingestTypes` and
  `ingestRooms` as its carrier only (see
  [operations.md](operations.md#channels-since-060-alpha1)). The ends carry
  the prefix `channel` because one object carries `dms:Channel` together with
  a facet type (a scan source, another module's mailbox) that has ends of its
  own named `room` or `readers`; a facet type must not reuse `channelRoom` or
  `channelReaders`.
  Since 0.6.0-alpha.2 each reader in `channelReaders` holds an assignment of
  `dms:channelReader` at `channelRoom` (since 0.7.0-alpha.3 at a scan source
  too; before, `dms:sourceReader` there), made by the module, and a document
  with `channel` lies in the channel's room
  by the placement rule `documentsAtChannel`.
  A channel whose room the module made carries a task (`tasks:Task`, role
  `dms:intakeResponsible`) while it is `active` and its fault counts three
  errors in a row or more (see [Tasks](#tasks-since-060-alpha3)).
  **Deprecated since 0.7.0-alpha.1:** the state `failing` and the fields
  `failingSince`, `lastErrorAt`, `lastError`, `lastErrorText`, `lastErrorBy`,
  `errorRun`, `rejectedCases`, `rejectedOpen`, `lastRejectedAt`, in which
  versions up to 0.6.0-alpha.5 kept faults and refused items. The module no
  longer writes them; the step `channelFaults` of `upgradeStock` moves them
  into the two types, turns `failing` into `active` and empties them, and
  `reportChannel`, `setChannelState`, `resolveChannel` and `import` do the same
  for a channel the step has not reached yet. They stay declared (read only)
  so that the step can read them, and `failing` stays a value of the
  enumeration because the step's named filter compares with it (the kernel
  refuses a literal that is no value of the enumeration). Both go in a later
  version, once the stock is through.
- `dms:ChannelFault` (since 0.7.0-alpha.1, requires `dms:Channel`): the run of
  errors ingesters report. `code` (searchable), `text`, `reportedBy`: the last
  error; `since`: the first error of the run, `lastAt` the last one; `run`:
  the error reports in a row. `reportChannel` attaches it at the first error
  and counts it on; a report `ok`, an `import` into the channel that comes
  through, and `resolveChannel` take it off. Written by the module's carrier
  only; channel readers, channel admins and `dms:intakeResponsible` read it.
- `dms:RejectedCases` (since 0.7.0-alpha.1, requires `dms:Channel`): the items
  ingesters reported as refused for good (`reportChannel` with `rejected`).
  `cases` (`code`, the sender's key `ref`, never content; `at` and `ingester`
  if reported; merged by `code` and `ref`, at most 1,000), `open` (counts on
  beyond the cases kept), `reportedAt`. It stays when the stream works again
  (unlike the fault): `dms:intakeResponsible` and channel admins clear it by
  detaching the type or emptying `cases` and setting `open` to 0.
- `dms:ScanSource` (**deprecated since 0.7.0-alpha.3, only read**): a scanner
  or watched folder of a version before 0.6.0 with its own room (`room`),
  directly below the module room. Since 0.6.0-alpha.1 a facet that requires
  `dms:Channel`: every scan source is a channel of kind `scanner` with the
  same id, and the channel's attributes count. No operation creates one any
  more (`createScanSource` is gone: a scanner is a channel of kind `scanner`,
  made by `createChannel`), the view `sources` is gone, and the type has no
  default view (its objects are found as channels). It stays declared so that
  the lifecycle hook `upgradeChannels` can make the scan sources of a tenant
  from before 0.6.0 channels, and so that frozen documents still show where
  they came from (`source`, end `imports`); a scan source frozen before 0.6.0
  never became a channel and is read by `dms:reader`. `name`, `location`
  (shown only, never credentials), `description`; `readers` (weak since
  0.7.0-alpha.20), the former list of its readers, is moved to the channel's `channelReaders` by the step
  `readers` of `upgradeStock`. It goes in a later version, with
  `dms:Document.source`.
- `dms:Binder`: a file folder collecting documents (`name`, `description`,
  `items`). `items` (`Ref<Document, "binders">[]`) is a datum of the binder:
  filing a document into a binder is a `link` at `dms:Binder.items` and needs
  the right to write the binder and to read the document, also when the
  document is frozen; the binder gets a new version, the document does not.
  Binders are `@noFreeze`: a frozen binder would fix `items` and keep every
  document in it from being deleted.
  A binder that a document names in `concerns` is not one of its binders;
  earlier versions filed that way, and the operation `upgradeStock` (see
  [operations.md](operations.md#upgradestock)) moves such links to `items`,
  except at a binder frozen under 0.4.3.

**Attribute names of attachable types (since 0.7.0-alpha.15).** A new type
of `dms` that attaches to documents (`@requires(Document)`) names its
attributes with a prefix of its own, such as `einvoice` in
`dms:EInvoicePending` and `dms:EInvoiceLog`, so that every name is unique
across the system. Such a type attaches to other modules' subtypes of
`dms:Document` too (mails and their attachments, for example), and the
kernel resolves an attribute named without its type in a filter, view or
query at such a type through its own attributes first and then through all
attachable types; two attachable types with the same name make the
condition `path.ambiguous`, and the filter language cannot name the type.
A name another module uses there (such as `outcome`, `lane`, `importedAt`,
`failedAt` of the module mail) would break that module's check. The older
attachable types `dms:UnpackPending` (`sha256`) and `dms:UnpackLog` (`sha256`,
`tool`, `toolVersion`, `at`, `partCount`, `byteCount`, `total`, `notes`) keep
their names; no other module's condition names them at a document today. The
attributes `dms:UnpackLog` gained in 0.7.0-alpha.25 carry the prefix:
`unpackKept`, `unpackKeptMore`.

## Cloning (since 0.7.0-alpha.16)

Kernel 0.13.0-beta.1 clones objects (`{"op": "clone"}`, see the kernel's API
reference, "Cloning"): the clone takes over the types, the values, the content
(by its hash, no copy), the texts, the links the source holds and its parts
(`@partOf`), and links to its source over `clonedFrom`. The kernel runs the
`create` hooks for every object of a clone, but no content, text or link hook
for what it takes over. The module marks its types with `@notClonable` (an
object carrying the type cannot be cloned, `409 object.no_clone`; a part of
such a type is left out of the clone of its whole) and `@noClone` (a facet, an
attribute or a reference is not taken over); the kernel's default leaves out
every facet marked `@noFreeze` (work still to do and its failures). The CI asks
the kernel's model for each rule below (`tools/catalog-check`).

**A clone is a new document: it is rendered, unpacked and read anew.** Its
images, the logs of unpacking and of e-invoices and the work of its source are
not taken over; the hook `onCloned` gives it what new content gets (below).
Work the source gave up (a failure, a dismissed rendering) is tried again on
the clone.

| Type | A clone | Why |
|---|---|---|
| `dms:Document` (and other modules' subtypes) | clonable; takes over title, date, sender, `concerns`, `duplicateOf`, `contentHash`, the content by its hash, the texts, and its parts (the files of an archive, nested archives too) | a copy of a document is a document of its own; the binders hold their documents, so the clone is in no binder |
| `md` and `mdplain` of a clone that gets a rendering record | ended by the hook | `md` links the images of the source, which are not cloned; the clone is rendered anew (its record says `hasMd = false`). A mail's texts, and the table of contents of an archive until its unpacking replaces it, stay |
| `dms:Document.channel`, `.source` | `@noClone` | the clone did not arrive through the channel: the link decides the document's room (the filing rule) and is made by the module only, and the channel's last delivery is the newest document at `arrivals`. A clone lies where it is cloned to. `releasedFrom` is held by the channel and is not taken over either |
| `dms:Document.contentPending` | `@noClone` | the mark of records on earlier content belongs to the source's records; the clone gets records of its own. Given in the clone's `types`, the hook `guardDocument` refuses it for anyone but the module (`dms.document_managed`) |
| `dms:Document.containerOf`, `.looseOf` | `@noClone` | a loose part of a frozen archive is no part, so it is not cloned with the archive; cloned alone it is a document of its own, which the module neither moves nor deletes with the archive |
| `dms:Document.unpackState`, `.archiveRun` | `@noClone` | deprecated state of an earlier unpacking; the clone of an archive gets its own unpacking |
| `dms:Document.contentHash` | taken over | deprecated for files (the module no longer reads it for a document without records, and `upgradeStock` removes it); a value with another prefix is another module's key (a mail's duplicate key), which that module decides about |
| `dms:Document.archiveId` | taken over, then set by the hook `onCloned` | a part cloned with its archive gets the id of the clone of the archive; a clone that lies in no archive loses `archiveId`, `archiveSha256` and `archivePath` |
| `dms:Document.archiveSha256`, `.archivePath` | taken over | the clone of the archive has the same content, so the parts that came along are parts of its current content: its unpacking keeps them (a query of the same bytes is `kept`, an upload of a path there is `dms.duplicate_part`, which the drone leaves out), stores the paths not there yet and makes no second part of a path. An unpacker that uploads without querying first gets `dms.duplicate_part` for every path that came along: query first |
| a file of an archive (a part), cloned alone | refused, `409 dms.part_clone` | the kernel hangs the clone of a part at the same whole: a second part at the same path. `_may.clone` still says `true` for a part (the kernel's answer knows no module hook). Clone the archive, or copy the one file by downloading and importing it |
| `dms:Image` | `@notClonable` | left out of the clone of its document, which is rendered anew; cloned alone it would be a second image of the same name at the same document. A clerk holds no `create` on images |
| `dms:Binder` | clonable; takes over name, description and `items` | a binder of the same documents, as filing does it (`items` is a datum of the binder); the kernel leaves out links to documents the caller cannot read |
| `dms:Channel` (and its facets `dms:ScanSource`, `dms:ChannelFault`, `dms:RejectedCases`, other modules' facets such as a mailbox) | `@notClonable` | a copy cannot work: its room takes one channel (`channelRoom`, at most one link) and each released document one channel (`channelReleased`), so the clone would fail on the end state; its readers would be named without their rights (the module makes the assignments in a link hook, which a clone does not run); the room, the kind and the ingest lists are the module's. Make a new channel with `createChannel` |
| `dms:RenderRecord`, `dms:UnpackRecord` | `@notClonable` | a second work item for the same document (the link to it takes one record); the hook gives a clone its own record |
| `dms:UpgradeFailure` | `@notClonable` | a failure mark is about one object in one run of `upgradeStock` |
| `dms:UnpackPending`, `dms:EInvoicePending` and their failure types | left out (kernel default: `@noFreeze` facets) | work still to do belongs to the source; the hook attaches the work the clone's content needs |
| `dms:UnpackLog` | `@noClone` | the clone is unpacked anew (`checkArchives` then finds its work); a clerk holds no `create` on the log |
| `dms:EInvoiceLog` | `@noClone` | the data the drone read lies in another module, for the source; a log at the clone would claim a reading whose result is not there |
| `dms:Rendition`, `dms:UnpackAttempt` | `@noClone` | deprecated state of versions before 0.5.0-alpha.2; the clone gets its own record |

**Who may clone.** The kernel checks the right `create` in the target room, as
the caller, for every explicit type of every object of the clone, its parts
included. A clone of a document or a binder carries no type of this module but
its main type (`dms:Document`, `dms:Binder`; the CI checks that every facet of
the module is left out, except those of the channel, which cannot be cloned),
so a clerk (`dms:clerk`: `create` on both at the root room) clones documents,
archives with nested archives, and binders. Readers and the channel profiles
hold no `create` on documents; the importer reads nothing. Types of other
modules on a document count as well, a task attached to it in particular:

- with tasks up to 0.8.0-alpha.3 a task on a document is taken over when the
  caller can read it (a caller who cannot read it clones the document without
  the task, as the kernel leaves out what the caller cannot read): the
  caller needs `create` on `tasks:Task` and `tasks:Deadline` too, the clone
  carries the open task with its assignees a second time, and a document whose
  task is escalated (`tasks:Escalation`, which only the carrier of tasks
  creates) cannot be cloned by any clerk;
- from tasks 0.8.0-alpha.4, `tasks:Task`, `tasks:Open`, `tasks:Escalation` and
  `tasks:Tray` are marked `@noClone`: the task stays with the original.

With an earlier tasks, take the task off the document before cloning it.
Another module's subtype of `dms:Document` needs `create` on that subtype.

**What the hook `onCloned` does** (after `create` of `dms:Document`; other
creates pass at once; one order per object): it refuses the clone of a file of
an archive without its archive (a document with `container` that the clone
operation names itself: the kernel gives the operation's `ref` to that object
only, not to the parts cloned along; the source is not read), corrects
`archiveId`, and
gives the clone what the hook `onContent` gives new content, without looking
for records: a rendering record with `hasMd = false` (the texts taken over
ended, see above), `dms:UnpackPending` for an archive, and
`dms:EInvoicePending` when the clone lies in the room of a channel whose switch
`einvoiceDetection` is on. Nothing is written at the source. A clone of a
frozen document is open and carries the state of the moment it was frozen.
A clone is one order: a very large archive runs the hook once per part in the
order under the kernel's time budget: measured on kernel 0.13.0-beta.1 at about 45 to 50 ms per part, an archive of up to about 200 parts clones (200 parts in 9.5 s), and from about 300 parts the order fails with `module.timeout` and writes nothing.

**No collision in the same room.** No type of the module has a value unique
per room or tenant (`@unique`, `@uniqueIn`): every duplicate of a content is
stored, also a clone into the room of its source. The clone is not linked as a
duplicate of its source (`duplicateOf` is taken over as the source holds it);
`clonedFrom` names the source.

**A clone protects its source.** While a live clone holds `clonedFrom`, the
source cannot be deleted (`object.referenced`; a clone the caller cannot read
counts, without being named): delete the clone first, or end its link
(`{"op": "unlink", "id": "<clone>", "end": "clonedFrom"}`). Only the clone
itself holds the link, not its cloned parts. A loose part's clone is a document
of its own and protects the loose part it was cloned from in the same way.

## Records

The records of rendering and unpacking are objects of their own, one per
document and kind, in the work room `dms-work` (a second room of the module
below the root room; the kernel has no room paths yet). They are marked
`@noFreeze`: a frozen document keeps its record, and the record can still be
written, so frozen documents are rendered like any other. The module keeps
them: the hook `onContent` creates them with the content (a rendering record
for every media type a tool family handles, an unpacking record for every
archive; mails get none) and, for new content, marks the document with
`contentPending` (the new media type) instead of writing a record a drone may
hold the lock on; the next operation on a record catches it up and empties the
mark. `onText` keeps `hasMd` in step, `onGone` deletes them
with their document, and `sweepRecords` clears records left by ways without
hooks. A clerk reads them; the agents write them only through `render`,
`addParts` and `finishUnpack`, and a clerk resets them through `retry`.

Records carry copies of their document (`hasMd`, `mediaType`), because the
kernel's filters do not follow references. Redacting or restoring a document
runs no hooks, so the copies can drift; the operations correct them at their
start (see [operations.md](operations.md#records-and-done)).

## Named filters

The work lists of renderers, one per tool family, and of unpackers, on the
records. A renderer locks **records** by its filter
(`POST /v1/locks {"filter": "@dms:needsMdDocling", "limit": 5}`) and reads the
document through `documentId` (or the end `document`). Frozen documents are in
the lists like any other.

| Filter | Type | Records |
|---|---|---|
| `needsMdTextLayer` | `dms:RenderRecord` | PDFs not tried yet: their text layer, recorded as family `text` |
| `needsMdDocling` | `dms:RenderRecord` | DOCX, PPTX, XLSX and images (TIFF, JPEG, PNG, WebP, BMP, GIF) not tried yet; PDFs whose text layer left no `md` (any outcome but a failure below three tries); records of the former family `ocr` without `md` (any outcome); docling `failed` fewer than three times |
| `needsMdConvert` | `dms:RenderRecord` | OpenDocument (ODT, ODS, ODP), legacy Office (DOC, XLS, PPT), RTF |
| `needsMdText` | `dms:RenderRecord` | plain text, HTML, CSV, Markdown, and text parts of mails (`message/delivery-status`, `text/rfc822-headers`, `text/calendar`, `application/ics`, `text/x-amp-html`) |
| `needsMd` | `dms:RenderRecord` | the records of the first four lists, in one condition; for overview and figures, not for locking |
| `needsMdDoclingAfter` | `dms:RenderRecord` | docling after an earlier stage, current work: PDFs with `md` from their text layer (judged `ok` or `poor`), and PDFs and images with `md` from OCR of an earlier version judged `ok` or `poor`; not tried by docling yet or `failed` fewer than three times; no record of the backlog |
| `needsMdDoclingBacklog` | `dms:RenderRecord` | docling after an earlier stage, backlog: PDFs and images with `md` whose record is marked `doclingBacklog`, whatever their stage; not tried by docling yet or `failed` fewer than three times |
| `unpack` | `dms:UnpackPending` | archives (ZIP, tar, gzip, 7z: `application/zip`, `application/x-zip-compressed`, `application/x-tar`, `application/gzip`, `application/x-gzip`, `application/x-gtar`, `application/x-compressed-tar`, `application/x-7z-compressed`) to be unpacked; the kernel leaves out those with an open failure or in their waiting time; for unpackers (since 0.7.0; replaces `needsUnpack`) |
| `einvoice` | `dms:EInvoicePending` | documents to be read for an e-invoice (`application/xml`, `text/xml`, `application/pdf` in a channel whose switch `einvoiceDetection` is on, or started by `retry`); the kernel leaves out those with an open failure or in their waiting time; for drones on the seat `einvoiceProcessor` or with `dms:readsEInvoices` (since 0.7.0-alpha.15; up to 0.8.0 `dms:einvoiceReader`) |
| `stored` | `dms:Document` | every document with content; only for the hook `onGone` |
| `needsMdTextLayerEvents`, `needsMdDoclingEvents`, `needsMdConvertEvents`, `needsMdTextEvents`, `needsMdDoclingAfterEvents`, `needsMdDoclingBacklogEvents`, `needsMdEvents` | `dms:RenderRecord` | since 0.7.0-alpha.20: the work list of the same name without the branches of the mark of new content (the record's own fields only), so that the kernel carries events for them (`GET /v1/filters/{name}/events`); for following, not for locking ([drone contract, Taking work](../drones/contract.md#taking-work)) |
| `contentPendingEvents` | `dms:Document` | since 0.7.0-alpha.20: documents with the mark of new content (`contentPending`); events for renderers, beside the lists above |

A record is in a family's list while its document has no `md`
(`hasMd = false`), and either was not tried yet or the same family failed
fewer than three times. All other outcomes take it off the lists, except that
a PDF climbs a ladder: its text layer first, then docling, whatever the text
layer's outcome. docling renders every PDF and image and does its own OCR;
there is no OCR list. The text layer gives only a provisional text: `ok` and
`poor` with `md` store it, and the PDF then waits in `needsMdDoclingAfter`; a
PDF whose text layer left no `md` goes to `needsMdDocling`. A failure moves no
document up the ladder: a failure of the text layer below three tries brings
the PDF back to it, after the third it goes on to docling; after three failed
tries of any other family a record leaves the lists. To have a document
rendered again, a clerk calls `retry`. Media types are compared as the record
copies them, in lower case without parameters. Mails get their `md` from the
mail module and have no record.

Images (TIFF, JPEG, PNG, WebP, BMP, GIF) go to docling at once, which is their
only stage: `poor` with `md` is stored, `poor` without `md` is booked as
`empty` (with `poor without md` in `mdNote`) and leaves the lists, as at every
last stage. Records of earlier versions that name the stage `ocr` go to
docling: without `md` through `needsMdDocling`, whatever their outcome, with
`md` judged `ok` or `poor` through `needsMdDoclingAfter`.

**docling after an earlier stage.** The ladder gives a document its first,
searchable text quickly. docling then renders PDFs once more, and PDFs and
images whose `md` came from OCR of an earlier version: `needsMdDoclingAfter`
holds PDFs with `md` from their text layer (judged `ok` or `poor`) and records
of the former OCR with `md` judged `ok` or `poor`;
`needsMdDoclingBacklog` holds the records marked `doclingBacklog`. Both hold a
record until docling has tried it, or until docling failed three times
(`doclingOutcome`, `doclingTries`); no record is in both. `render` with
`stage: "docling"` and `ok` replaces `md`; any other outcome leaves it. A
docling renderer takes from the backlog only while `needsMdDoclingAfter` is
empty (see
[renderers-and-unpackers.md](renderers-and-unpackers.md#docling-after-an-earlier-stage)).

An unpacker locks archives by `unpack` (since 0.7.0). An archive leaves the list
when `finishUnpack` detaches its work type, or when the kernel attaches its
failure; an interrupted unpacking is offered again once the lock expires (the
kernel counts that as an attempt).

**Tasks of the module** (since 0.6.0-alpha.3): the open tasks the module
attached, per responsible role: `role = 'dms:…' and @tasks:open`, the named
filter of `tasks` for tasks neither `done` nor `cancelled`.
The views "Open" and "By role" of the module `tasks` list them as well.

| Filter | Type | Tasks |
|---|---|---|
| `intakeTasks` | `tasks:Task` | role `dms:intakeResponsible`: channels made by `dms` with a fault of three errors or more |
| `preparationTasks` | `tasks:Task` | role `dms:preparationResponsible`: rendering and unpacking records given up |
| `stockTasks` | `tasks:Task` | role `dms:stockResponsible`: final failure marks of `upgradeStock` |

The filters `upgrade*` serve the steps of `upgradeStock` only
([operations.md](operations.md#upgradestock)).

## Tasks (since 0.6.0-alpha.3)

The module requires `tasks` (0.7.0-alpha.11 or later since 0.6.0-alpha.4) and attaches its type
`tasks:Task` as a part to objects of its own that need a person, with
`subject` (one line, at most 200 characters, ids but no titles or file names),
`status: "open"` and `role` (a profile of `dms`); never `assignees`, `due`, a
recurrence or a parent. The writer is the carrier `system`, which reads the
`dms` type of each object, as `tasks` asks of whoever names a `role`.

| Object | Open while | Role |
|---|---|---|
| `dms:Channel` whose room lies directly under the module room | `state` is `active` and its `dms:ChannelFault` has `run` 3 or more (or `state` is `failing` of an earlier version not yet brought over) | `dms:intakeResponsible` |
| `dms:RenderRecord` | `hasMd` false, `mdOutcome` `failed` with `mdTries` 3 or more at the last stage of its media type (`docling`, `convert` or `text`; not a PDF's text layer, which hands on to docling); a failure of docling after an earlier stage leaves the earlier `md` and gives nothing up | `dms:preparationResponsible` |
| `dms:UnpackRecord` | no `unpackState`, `unpackOutcome` `failed` with `unpackTries` 3 or more | `dms:preparationResponsible` |
| `dms:UpgradeFailure` | `tries` 3 or more (final), no `acceptedAt` | `dms:stockResponsible` |

After each write of the object the module brings its task in step, in an
order of its own computed from the object as it is then: an attach when it is
open and has no task part, the subject updated while it stays open, a `detach`
when it is no longer open. A task with a role is never closed by anyone
(`tasks` 0.7.0-alpha.8 refuses `done` and `cancelled` on it); it ends only by
the detach, and a later problem gets a fresh task. A task closed under an
earlier `tasks` is opened again while the object is open (since 0.6.0-alpha.4)
and is detached when it is settled; `in_progress` and `waiting` are left.
`dismiss` closes a record given up as `skipped`, and `acceptFailure` gives a
final mark `acceptedAt`: both settle the object, so its task comes off. Only the role
of the object's kind is the module's: a task part with another role, or a task
of the module with a parent, subtasks or a recurrence, is never written,
detached or doubled. A write the carrier may not make (`may` refuses
`create`, `write` or `delete` on `tasks:Task`) is skipped; the object's own
write stands. An object deleted takes its task part with it: since
0.7.0-alpha.14 the module orders the `detach` of `tasks:Task` alone (the kernel
ends the task's links with it; an unlink by end name would be ambiguous where
another type has an end of the same name, such as `concerns` of documents)
right before the delete, in the same order, from the object as read
immediately before; from `tasks` 0.8 an open task carries the marks
`tasks:Open` and `tasks:Escalation`, which the kernel would ask `delete` on and
which go with the detach. A task with the role of another module is left to
the delete alone (only that module's carrier may detach it), and `dms` leaves
a task with a parent, subtasks or a recurrence alone. The carrier holds
`delete` on `tasks:Task` only in `dms` and `dms-work`; elsewhere the delete of
an object with an open task stays refused. The document itself never carries a task of
`dms`: it may be frozen, the records are `@noFreeze`.

The attach writes `tasks:Task` with its `role` in one operation (`tasks`
checks right after each operation, and only the carrier of the module whose
type the object carries may write `role`), and names every other attribute of
the type empty (`due` and `dueDate` both empty): up to kernel 0.12.8 a type attached again brings back the
values of its earlier part (a detached type has no links: see the detach). The
detach first ends every link of the task part, with a target-less `unlink` of
each end of `tasks:Task` (`assignees`, `escalateTo`, `concerns`, `editor`,
`parent`, `subtasks`, `series`, `occurrences`, `current`, `currentOf`): up to
kernel 0.12.8 the kernel refuses to detach a type that still has links
(`reference.type_lost`); from 0.12.9 a detach ends them itself. The module
writes no `status` but `open` (`done` and `cancelled` on a task with a role are
`tasks.status_reserved` since `tasks` 0.7.0-alpha.8). An update writes
only `subject`, never `role`. A write `tasks` refuses after these checks fails
the whole call, the module's own write included (the kernel has no sub-order a
module could catch).

## Default views

The kernel's default search (`GET /v1/search`, the UI's search field) counts only types with a
default view. `dms:Document`, `dms:Binder` and `dms:Channel` have one (`dms:ScanSource` had one
up to 0.7.0-alpha.2, with the view `sources`):

| Type | Icon | Views offered | Description (en) |
|---|---|---|---|
| `dms:Document` | `document.svg` | `filing`, `senders`, `unfiled` | sender and document date |
| `dms:Binder` | `binder.svg` | `binders` | the binder's description |
| `dms:Channel` | `channel.svg` | `channels` | the channel's kind and state |

The icons lie in `i3cm/ui/icons/` (plain SVG in `currentColor`). The display name is the type's
`-name` message; the description is `dms-<Type>--view-description` in `en.ftl` and `de.ftl`, with
the attributes as plain values outside any emphasis, so an empty value leaves no stray mark-up.
None of them has an `iconRule`, an `@iconWeight` or a view provider. `dms:Image` (a part of its
document), the records, `dms:UpgradeFailure`, `dms:Rendition`, `dms:UnpackAttempt` and the
deprecated `dms:ScanSource` have no
default view: they are left out of the default search and found with `all=true` only.

## Views

| View | Shows |
|---|---|
| `filing` | documents by document date: year, then month; undated ones in their own group |
| `senders` | documents by sender |
| `unfiled` | documents without a document date, still to be filed; parts of archives are left out |
| `binders` | binders by first letter with their documents (`items`: count, folder `documents` and tab `documents`); a file copied into a binder's folder becomes a document in it, linked at `items`: the drop needs the right to write the binder and to create documents (up to 0.4.3 it linked at the document's `concerns`, and reading the binder was enough) |
| `channels` | channels by kind with state, location and their documents (`arrivals`; the column `arrived` of their tab shows when each came, the newest is the last delivery; up to 0.6.0-alpha.5 also the last import and the last report); up to 0.6.0-alpha.5 also the last error, errors in a row and refused items, now in the two views below |
| `channelFaults` | channels with a fault (`dms:ChannelFault`) by kind: name, state, last error with its text, since, last at, errors in a row, reporting ingester (since 0.7.0-alpha.1) |
| `rejectedCases` | channels with items refused for good (`dms:RejectedCases`) by kind: name, state, items open, last reported (since 0.7.0-alpha.1) |
| `rendering` | rendering records by outcome, then tool family, with tool, tries, figures, `imagesPending` and docling after an earlier stage (`doclingOutcome`, `doclingTries`, `doclingBacklog`, `doclingNote`); each with its document |
| `untextured` | rendering records of documents still without `md` that some renderer can handle (filter `needsMd`), each with its document |

A document appears in every view (in `rendering` and `untextured` below its
record) with title, date, sender, file name and the number of
objects it concerns, with the tabs `concerns` and `binders` (the binders
holding it), and as files: the content under its file name,
`text.md` (`md`), `text.plain.md` (`mdplain`) and a folder `images` with one
folder per image holding the image file (hence the link
`images/<name>/<name>`); a frozen document has its loose images in a folder
`loose-images` beside it (hence the link `loose-images/<name>/<name>`).
