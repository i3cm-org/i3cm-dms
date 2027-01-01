# i3cm-dms

Due to limitations in my Claude plan, work on the next milestone is paused: this repo contains the current implementation plus the spec and decisions for the next milestone; its implementation will be delivered soon.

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
the storage, full-text search and file-system functions of the i3cm core.

**Version and kernel.** This branch holds module version `0.8.0-alpha.5`, a
pre-release that **requires kernel 0.13.0-beta.6 or later** (`minKernel` 0.13.0-beta.6 and the
kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype`, `query-room`, `get-with` and `host-room-protection`; an
earlier kernel refuses the package with `module.kernel_too_old`) and the module interface
`i3cm:module@0.13.0` (see [docs/operator/README.md](docs/operator/README.md)); the latest
release that is not a pre-release is 0.5.4, which requires kernel 0.12.4 or later (the versions
since, up to 0.8.0-alpha.2, are pre-releases). The release 0.4.3 runs on kernel 0.11.3
only, and 0.4.3 does not load on kernel 0.12. The plan for 0.5 and 0.6 (historical, see the CHANGELOG for what was built) is in [docs/planned.md](docs/planned.md),
the changes in [CHANGELOG.md](CHANGELOG.md).

The module requires `base`, is mandatory (every tenant has it) and owns three
rooms: the module room `dms`; the work room `dms-work`, which holds only the
records of rendering and unpacking and the failure marks of `upgradeStock` (a second room below the root room, as the
kernel has no room paths yet); and `dms-nobody`, an empty placeholder room (see
[Profiles](#profiles)). Each channel the module makes (a scanner, a watched
folder, an upload) has its own room directly below `dms`. Rights act at rooms:
the readers of a channel read what lies in the channel's room as holders of the
seat `recipients` of that room (since 0.8.0, named `readers` up to 0.8.0-alpha.4; the room has the kind `dms:channel`, and
the seat gives `dms:readsChannel` there). Up to 0.7 they held an assignment of
`dms:channelReader` at that room, which the module made from the channel's readers;
the update to 0.8 seats them and ends those assignments.

The reference documentation is in [docs/](docs/README.md):

| Page | Content |
|---|---|
| [architecture.md](docs/architecture.md) | how a document travels from import to search |
| [developer/types.md](docs/developer/types.md) | types, named filters, views |
| [developer/operations.md](docs/developer/operations.md) | operations, hooks, errors |
| [developer/renderers-and-unpackers.md](docs/developer/renderers-and-unpackers.md) | the loop of a renderer or an unpacker |
| [operator/README.md](docs/operator/README.md) | versions, installing, running |
| [tenant-admin/README.md](docs/tenant-admin/README.md) | profiles, channels and scanners, rooms |
| [decisions/](docs/decisions/README.md) | why the module is built this way |
| [planned.md](docs/planned.md) | the plan for 0.5 and 0.6 (historical) |
| [CHANGELOG.md](CHANGELOG.md) | changes per version |

## At a glance

- **Types:** `dms:Document` (content, media type, texts `txt`, `html`, `md`, `mdplain`), `dms:Image`
  (images of `md`), `dms:RenderRecord` and `dms:UnpackRecord` (records of rendering and
  unpacking, the agents' work items), `dms:UpgradeFailure` (an object that failed in `upgradeStock`),
  `dms:Channel` (an inbound stream with its own room: a scanner, folder, upload gateway or another
  module's mailbox; since 0.6.0-alpha.1), `dms:ScanSource` (a scanner or watched folder; since
  0.6.0-alpha.1 a facet of a channel of kind `scanner`; deprecated and only read since
  0.7.0-alpha.3), `dms:Binder` (a file folder holding its
  documents in `items`).
- **Operations:** `import`, `render`, `addParts`, `finishUnpack`, `createChannel` (scanners too,
  since 0.7.0-alpha.3; `createScanSource` is gone), `deleteChannel`,
  `setChannelState`, `reportChannel`, `myChannels`, `mayIngest`, `adoptChannel` (since
  0.6.0-alpha.1), `file`, `releaseFromChannel` and `returnToChannel` (since 0.7.0-alpha.4),
  `releaseChannel` (since 0.7.0-alpha.8), `alignRooms`, `retry`, `sweepRecords`, `upgradeStock` (see
  [Upgrading from 0.4](#upgrading-from-04)); hooks `onContent`, `onText`, `onGone`.
- **Profiles:** `reader`, `clerk`, `channelReader`, `renderer`, `unpacker`, `importer`,
  `channelAdmin`, `intakeResponsible`, `preparationResponsible`, `stockResponsible`; the
  deprecated `sourceReader` and `sourceAdmin` (since 0.7.0-alpha.3, not to be assigned; without
  rights since 0.7.0-alpha.12).

## Types

- `dms:Document` holds the content and four texts. `md` (the best Markdown of
  the content, left out of the full-text search) and `mdplain` (cut from `md` by
  the module, searched in its place) are **derived texts** (`@derivedTexts`): writable with the right
  `derive`, also when the document is frozen.
- `dms:RenderRecord` (one per document a tool family handles) and
  `dms:UnpackRecord` (one per archive) are objects of their own in the work
  room `dms-work`, found by `documentId`, never frozen. The module creates and
  keeps them; renderers and unpackers lock them.
- `dms:Rendition` and `dms:UnpackAttempt`, the records attached to documents by
  earlier versions, are read only.
- `dms:Binder` is a folder of the kernel (since 0.8.0, `extends base:Folder`):
  its documents are the folder's `items` (a weak reference) and its name the
  folder's `name`. Filing a document into a binder is a `link` at
  `base:Folder.items`, which needs the right to write the binder and to read
  the document, also a frozen one; the binder gets a new version, the document
  does not. Each document shows its folders at the kernel's end `_folders`. A
  right on `base:Folder` covers the binders' `items` and `name` too (refiling
  and renaming; it makes no clerk). Up to 0.7 a binder held its documents in
  `dms:Binder.items` (end `binders`), and earlier versions filed through the
  document's `concerns`, which `upgradeStock` moved to `items` up to 0.7 (see
  [Upgrading from 0.4](#upgrading-from-04)).
- `concerns`, `source` and `duplicateOf` are data of the document: linking
  needs the right to write the document, and the kernel checks it. The module
  adds no hook.
- **Loose images and parts.** A frozen document takes no new parts, so its
  images (`render`) and the files of a frozen archive (`addParts`) are
  objects of their own: a `dms:Image` with `of` (the document's end
  `looseImages`) instead of `document`, a `dms:Document` with `containerOf`
  (the archive's end `looseParts`) instead of `container`. Both carry
  `looseOf`, the id of their whole, set by the module; do not change it. The
  module moves and deletes as loose objects only those its carrier created
  with a matching `looseOf`; objects created under another account, also
  before 0.5.0-alpha.5, never count as loose. An
  image carries `document` or `of`, a part at most one of `container` and
  `containerOf`; an object bound in both forms is refused with
  `dms.bad_binding`.

Details: [docs/developer/types.md](docs/developer/types.md).

## Profiles

No profile carries a condition (kernel 0.12 refuses them). A right holds in the
room an assignment names and in the rooms below it; without a room in the
assignment, it holds in the profile's own fixed room. The records lie in
`dms-work` directly below the root room: a `clerk` assigned at a room other
than the root room (also at `dms`) does not read the records; `retry` still
works for documents in its rooms, `sweepRecords` only when assigned at `dms`
or above. The full table is in
[docs/tenant-admin/](docs/tenant-admin/README.md#profiles).

| Profile | In short |
|---|---|
| `reader` | reads documents, images, binders and the deprecated scan sources |
| `clerk` | `reader`, plus writing, creating and deleting documents and binders, writing and deleting images (it creates none); puts documents into binders (`items`), frozen ones too; files documents into rooms through `file` (no `place` or `remove` of its own); reads rooms; reads the records and failure marks in `dms-work` and starts work again through `retry`; clears orphaned records with `sweepRecords` |
| `sourceReader` | deprecated since 0.7.0-alpha.3, do not assign: no rights since 0.7.0-alpha.12 (before, those of `channelReader`); up to 0.7 `upgradeStock` replaced its assignments and counted what was left, since 0.8.0 only on an update from a version before 0.7.0-alpha.12 the update seats the holders of its assignments at channel rooms, made by the module or by hand, and otherwise leaves them |
| `renderer` | reads documents and images everywhere, reads and writes rendering records, `derive` on documents; results only through `render` |
| `unpacker` | reads documents everywhere, reads and writes unpacking records, `derive` on documents; parts only through `addParts` and `finishUnpack` |
| `importer` | creates documents in the module room and so in the rooms of the module's channels (documents come into those rooms only through `channel` in `import`); reads nothing |
| `sourceAdmin` | deprecated since 0.7.0-alpha.3, do not assign: no rights since 0.7.0-alpha.12 (before, those of `channelAdmin`); replace its assignments by `channelAdmin` by hand |
| `channelReader` | deprecated since 0.8.0 (replaced by the seat `recipients` and its profile `readsChannel`): reads the documents and images of one channel and the channel itself, when assigned at the channel's room (since 0.6.0-alpha.1) |
| `channelAdmin` | manages channels, scanners included, and names their readers (since 0.6.0-alpha.1) |
| `intakeResponsible`, `preparationResponsible`, `stockResponsible` | read what the tasks of their process will need (since 0.6.0-alpha.1; no tasks yet) |

**Readers hold the seat of the channel's room** (since 0.8.0). A channel admin
seats each account or group with `setChannelReaders`; `channelReaders` shows the
seat's holders and is read only. Up to 0.7 a channel admin linked readers at
`channelReaders`, and the module assigned `dms:channelReader` at the channel's
room and ended it when the reader was removed; the update to 0.8 seats the
holders of those assignments by itself, keeping exactly who reads (a reader
only linked, without a reader assignment of its own at the room, is not seated). Only the
module seats; an administrator who may grant memberships at the room can also
unseat, and a holder may leave on its own. Up to 0.7.0-alpha.2 the readers of
a scan source held `dms:sourceReader` there; up to 0.7 `upgradeStock` replaced
those assignments (see
[docs/operator/](docs/operator/README.md#upgrading-to-070-alpha3)).

- An assignment **without `room`** acts at the placeholder room `dms-nobody`
  and reads nothing.
- **Never put anything into `dms-nobody`.** The module keeps it empty: no code of
  the module puts anything there, and `file` and `import` refuse it. That does
  not make it impossible: the module's carrier and `clerk` hold their rights at
  the root room, which covers `dms-nobody` too, so a clerk could create a
  document there through the kernel's API. Whatever lies there would be read by
  every account with an assignment of `channelReader` without a room. `file`
  cannot take it out again: delete it, or move it with an account that holds
  `place` and `remove` on `*` or on one type the object was created with (`dms:Document`;
  since kernel 0.13.0-beta.3 attached types go along); in practice
  the tenant administrator holds them. The call is
  `POST /v1/objects/<id>/move` with `Content-Type: application/json` and
  `{"room": "<room id>", "from": "<dms-nobody id>"}`.
- **Never put anything but the records into `dms-work`.** The module keeps
  only its records there, and `file` and `import` refuse it. A `clerk` at the
  root room could still create a document there through the kernel's API;
  whatever lies there is read by every account that reads the records there
  (clerks at the root room, renderers, unpackers). Delete it, or move it out
  as described for `dms-nobody`.
- Compared with 0.4.3, readers of a scan source lose the documents of the
  source that do not lie in the channel's room (in 0.4.3 the right followed the
  source into every room). Documents are imported into the channel's room and
  stay there: `file` refuses the channel's room as `from`, so a clerk can file
  such a document into further rooms but not take it out.

## Operations

All operations take their files as pickup tickets (`ticket`, values `tk_…`,
answered by the kernel's upload: `POST /v1/upload-tokens`, then the file to the
upload URL with `Authorization: Upload <token>`, in one request up to 64 MiB,
larger files through an upload session; see the kernel's
[Uploads](https://github.com/i3cm-org/i3cm-base/blob/main/docs/developer/api.md#uploads));
the former parameter `upload` is refused with `dms.bad_params`. A ticket can be
attached once; if a call fails, its tickets stay valid. Details and an example:
[docs/developer/operations.md](docs/developer/operations.md).

- **`import`** stores a file as a document in a scan source (its room), a room,
  or the module room. The reserved rooms `dms-nobody` and the work room `dms-work`,
  and the rooms of scan sources, are refused as `room` (use `source`).
- **`render`** stores a renderer's result for a document: the record first (in
  the renderer's identity, bound to its version), then, as the module's carrier,
  the images (`images[]` with `ticket`, `mediaType`, `name`, and `page` and
  `caption` when the tool reports them) and `md`. `contentHash` (`sha256:<hex>`
  of the content rendered) is required; other content gives
  `dms.content_changed`. `mdplain` is no parameter: the module cuts it from
  `md` and refuses it. The stage `ocr` of earlier versions is refused with
  `dms.bad_stage`. **docling after an earlier stage:** at a document that
  has a provisional `md` from its text layer (or `md` from OCR of an earlier
  version), `render` with `stage: "docling"` is
  taken while the record is in `needsMdDoclingAfter` or
  `needsMdDoclingBacklog`; `ok` replaces `md`, any other outcome leaves it and
  counts the try (`doclingOutcome`, `doclingTries`, `doclingNote`). Otherwise
  such a call gets `dms.md_present`.
- **`addParts`** and **`finishUnpack`** store the files of an archive as its
  parts and close the attempt; `finishUnpack` also takes no `mdplain`. An
  empty list of `parts` is `dms.bad_params` at every archive, frozen or not.
- **At a frozen document** `render` creates loose images and links them in
  `md` as `loose-images/<name>/<name>`, and `addParts` creates loose parts
  (see [Frozen documents](#frozen-documents)). Neither answers
  `imagesOmitted` or `done: "frozen_archive"` any more.
- **Settled matters answer with success** and a marker `done` instead of an
  error: `document_gone` (the document was deleted; its records are deleted),
  `md_present` (`render`: `md` is there, the record is corrected),
  `no_content` (`render`, `retry` with `render`: the document's
  content was removed; its rendering record is deleted; since 0.5.4 also
  `addParts` and `finishUnpack` at an archive without content: its unpacking
  record is deleted). Such an answer stored
  nothing of the call.
- **`retry {id, what}`** (`what`: `render` or `unpack`), for a clerk in a room
  of the document: resets the record so the document is back in its work list,
  ends `md` and `mdplain`, deletes the images (also the loose images of a
  frozen document), or the parts of an archive (also its loose parts; 50
  per call; `more: true` means call again; frozen images and parts are kept
  and counted in `kept`). It also gives a document without a record yet one,
  such as a document stored under 0.5.0-alpha.1. It fails with `lock.held`
  (and a hint) while a renderer or unpacker holds the lock on the record.
- **`sweepRecords {after?}`**, for a clerk in the module room: deletes records
  whose document is gone, then loose images and parts whose whole is gone,
  one page of 50 per call, continued with `next`. A loose object is deleted
  only by its mark `looseOf`; an image or document without it is never
  touched. A frozen loose object whose whole is gone stays and is counted in
  `kept`. Call it after deleting documents on a way that runs no hooks
  (`purge-object`).
- **`upgradeStock {next?, retryFailed?, skipMdplain?, only?}`**, for a clerk
  in the module room: brings the stock of versions before 0.5 over, one
  budgeted part per call, continued with `next` while the answer has
  `more: true` (see [Upgrading from 0.4](#upgrading-from-04)).
- **Hooks:** `onContent` (new content: missing records created, the document
  marked `contentPending` for its records to catch up, derived results of
  replaced content discarded; never refused for a drone's lock on a record), `onText` (`md` written or
  ended: `mdplain` cut from it, the record in step), `onGone` (a deleted
  document: its records go, and its loose images and parts, at most 50;
  `sweepRecords` clears the rest of a large archive). Deleting a document fails with `lock.held` while
  a renderer or unpacker holds the lock on its record. Empty a large archive
  with `retry` (`what: "unpack"`) before deleting it: deleting thousands of
  parts in one order may exceed its time limit.
- **`file {id, room, from?}`** places a document in one more room, or moves it
  from `from` to `room`. The caller must read the document and be a clerk in
  `room` (and in `from`); for a document that is not frozen, the caller must
  also be able to write it, because placing it gives it every right that holds
  in the target room. `file` asks "is the caller a clerk here" as
  `create@dms:Binder` at the room: of the module's profiles only `clerk` may
  create binders. A profile that may create documents but not binders
  therefore cannot use `file`. Parts of archives, objects of other modules,
  `dms-nobody` and the rooms of scan sources are refused (as `room` and as
  `from`). **Loose images and parts come along:** `file` moves the document
  and aligns them with its new rooms in one order and answers `placed`,
  `removed`, `skipped` (objects passed over) and, when some are left (at most
  50 movements and 500 reads per call), `more: true` with `next`; then call
  `alignRooms` with `next`, not `file` again (with `from`, the document is no
  longer there). The caller needs the right to write each loose object, unless the
  caller is a clerk in a room the document lies in already; otherwise at most
  500 are checked one by one (`dms.too_many_loose` above). Only the module's
  own loose objects count: objects others link to the document never block
  `file`. `file` without
  `from` into a room the document lies in moves nothing and aligns all the
  same.
- **`alignRooms {id, at?} | {ids: [id, …], at?} -> {placed, removed, more?: true, next?, skipped?}`**
  puts the loose images and parts of each document named into the rooms of
  that document and takes them out of the others. Reading each document is
  enough; an id the caller or the module's carrier cannot read is not found
  (`object.not_found`), an object that is not a
  document is `dms.not_a_document`, and nothing moves. Only the module's own
  loose objects move; anything else at the ends, objects gone meanwhile and
  objects bound in both forms are passed over and named in `skipped`. At most
  50 ids, 50 movements and 500 reads per call; on `more`, call again with
  `next` as the parameters. `{id}` aligns
  only the loose objects directly at `id`, not those of its parts (they follow
  their whole through the kernel) and not those of a loose object that was
  frozen later and has loose objects of its own: align that one by its own
  id. **A module that moves frozen documents of `dms` by its own rules or
  operations** (for example mail attachments with their mail) **must call
  `alignRooms` afterwards**; otherwise loose images and parts stay readable
  in the old rooms and are missing in the new ones.
- **No moving through the kernel.** `POST /v1/objects/{id}/move` and `place`,
  `remove` or `move` in orders now give a clerk `rights.denied`: filing goes
  only through the operation `dms:file`. The UI has nothing for this yet.
- **`createScanSource`** created a scan source with its own room directly below
  `dms`; `parent` is taken only when it is the module room. (Gone since
  0.7.0-alpha.3: `createChannel` with `kind: "scanner"`.)
- **New content of an archive** deletes at most 50 of its parts per order, the
  innermost first; frozen parts are kept. If parts are left over, the
  archive's unpacking record is marked `stale` and stays off the unpackers'
  list until a clerk clears it with `retry` (`what: "unpack"`).
- **Deleting a scan source** (`sourceAdmin`) deleted only the source in 0.5.
  (Since 0.6.0-alpha.2 an operation deletes it with its room and readers; since
  0.7.0-alpha.3 that is `deleteChannel`.)

## Named filters

The work lists select **records**, not documents: `needsMdTextLayer`,
`needsMdDocling`, `needsMdConvert`, `needsMdText` and the overview `needsMd`
on `dms:RenderRecord`; renderers lock records by them and read the document
through `documentId`. Unpackers lock archives by `unpack`, on the work type
`dms:UnpackPending` at the archive (since 0.7.0; before, `needsUnpack` on
`dms:UnpackRecord`). Frozen documents are in the lists like any other. The
filter `needsMdplain` is gone with `setMdplain`; `stored` (every document with
content) serves the hook `onGone`. Details and the PDF ladder:
[docs/developer/types.md](docs/developer/types.md#named-filters).

**Every PDF and every image goes to docling,** which does its own OCR; there is
no OCR list. An image goes to docling at once (`needsMdDocling`). A PDF goes to
its text layer first, then to docling whatever the text layer's outcome:
through `needsMdDocling` when the text layer left no `md`, else as below.
Records of earlier versions that name the stage `ocr` go to docling too.

**docling after an earlier stage.** The text layer gives a PDF a first,
provisional text quickly (judged `ok` or `poor`); docling then renders the PDF
once more and replaces `md` when it succeeds (tables and structure). Two lists
on `dms:RenderRecord` hold this work:

- `needsMdDoclingAfter`, **current work:** PDFs whose `md` came from their text
  layer (judged `ok` or `poor`), and PDFs and images whose `md` came from OCR
  of an earlier version judged `ok` or `poor`; not yet tried by docling, or
  failed fewer than three times.
- `needsMdDoclingBacklog`, **backlog:** records marked `doclingBacklog`
  (documents that already had `md` when the tenant was upgraded), whatever
  their stage, on the same terms.

No record is in both. **The rule for a docling renderer: take from
`needsMdDoclingBacklog` only while `needsMdDoclingAfter` is empty,** so new
documents always come first and the backlog runs in every idle time. The
module does not limit an amount per time; the renderer limits the load through
its own parallelism. Details:
[docs/developer/renderers-and-unpackers.md](docs/developer/renderers-and-unpackers.md#docling-after-an-earlier-stage).

## Views

`filing`, `senders`, `unfiled`, `binders`, `sources` show documents, each with
its images in the folder `images` and, at a frozen document, its loose images
in the folder `loose-images` (the target of its `md` links); `binders`
lists each binder's `items` (count, folder and tab `documents`), and a file
copied into a binder's folder becomes a document in it. The drop links the new
document at `items`, so it needs the right to write the binder (and to create
documents); up to 0.4.3 it linked at the document's `concerns`, and reading
the binder was enough. Every document shows
the tabs `concerns` and `binders`. `rendering`
(by outcome and tool family) and `untextured` (still without `md`) show
rendering records, each with its document; `rendering` also shows docling
after an earlier stage (`doclingOutcome`, `doclingTries`, `doclingBacklog`,
`doclingNote`).

## Frozen documents

A frozen document keeps its content, its attributes and the references it holds
itself; what is derived from it can still change.

What still works on a frozen document:

- **Derived texts.** `md` and `mdplain` are written with the right `derive`
  (renderers have it, through `render`); `mdplain` follows `md` as always. An
  account with `derive` may also take a write lock on the document. It cannot
  change an attribute, the content or `txt` and `html`.
- **Binders.** A clerk puts a frozen document into a binder or takes it out
  (`link` or `unlink` at `dms:Binder.items`): this changes the binder, not the
  document. Binders themselves are never frozen (`@noFreeze`): a frozen binder
  would fix `items` and keep every document in it from being deleted.
- **Filing into rooms** through `dms:file`, for a caller who reads the
  document and is a clerk in the rooms.
- **Its record** (`@noFreeze`) and `retry`.

What does not:

- `concerns`, `source` and `duplicateOf` are fixed: they can be neither linked
  nor unlinked. Objects of other modules that want to relate to a frozen
  document later need a reference of their own pointing to it, or a binder.
- Every object these references point to **cannot be deleted** while the
  document exists: the objects it concerns, its scan source and its original.
- Deleting the document, changing its attributes, content, `txt` or `html`.
- New parts through `@partOf`. New images and archive files come in the loose
  form instead (below).

**Loose images and parts.** Frozen documents are rendered and unpacked like
any other; what would be a new part is an object of its own:

- `render` creates each image as a loose image (`of`, `looseOf`) and writes
  the image links of `md` as `loose-images/<name>/<name>`; the views show
  them in the folder `loose-images`. Renderers send images as for any
  document. The loose images of an earlier `md` are replaced; a frozen one is
  kept and counted in `imagesKept`. The images the document had as parts when
  it froze stay.
- `addParts` creates the files of a frozen archive as loose parts
  (`containerOf`, `looseOf`, with `archivePath` and `archiveId`); an archive
  among them is unpacked in turn, as inside any archive. So it does with the
  files of an archive at the fourth level below the outermost archive (the
  kernel nests parts at most four levels deep), placed in the rooms of the
  outermost archive.
- **Rooms, not rights.** A plain reference passes no rights: the module puts
  each loose object into every room of its whole. A loose object is read by
  whoever reads images or documents of `dms` in one of those rooms; an
  account that reads the whole only through a type of another module (a mail
  through a profile of `mail`) does not read its loose objects unless its
  profiles give `read` on `dms:Image` and `dms:Document` there.
- **Not frozen.** Loose objects do not freeze with their whole, so `retry`
  can replace them: a clerk in one of their rooms may change and delete them.
- **They follow the whole through the module only.** `file` aligns them; a
  move on any other way leaves them behind until `alignRooms` is called
  (see Operations). When the whole is deleted, `onGone` deletes its loose
  objects (at most 50; `sweepRecords` clears the rest).
- **Catching up.** Records rendered or unpacked by 0.5.0-alpha.2 to alpha.4
  at a frozen document carry `imagesPending` (`md` without its images) or
  `unpackNote = "frozen"` (an archive left unpacked). `retry` with `render` or
  `unpack` puts them back into the work lists, and the drones render or
  unpack them again, now with loose images and parts.
- `retry` works on frozen documents too; frozen images and parts are kept.
- Records are never frozen (`@noFreeze`), so a frozen document's record still
  changes.

## Redaction

Redacting the content or `md` of a document runs no hooks of the module. When
the content is redacted, name `contentHash` in the redaction as well, as it is
derived from the content. Then call `dms:retry` for the document, so that its
record, its texts and its images follow the redacted state.

## Errors

Errors are JSON objects with `error_id`, `description`, `params`, `hint` and
`status`. New in 0.5:

| Error id | Status | Meaning |
|---|---|---|
| `dms.bad_parent` | 422 | `createScanSource` (since 0.7.0-alpha.3 `createChannel`): `parent` is not the module room |
| `dms.reserved_room` | 409 | `file`, `import`: the room is `dms-nobody`, the work room `dms-work`, or the room of a scan source |
| `dms.not_renderable` | 409 | `render`: the document has no rendering record (no tool family handles its media type, or the document has no record yet: use `retry`); `retry`: no tool family handles the document's media type |
| `dms.nesting_limit` | 422 | `addParts`, `finishUnpack`: 32 archives or more lie above the archive (since 0.7.0-alpha.7 such an archive gets no work but a log with the note `archive.nesting_limit`, so only work armed otherwise meets this); deleting the parts of an archive (`addParts`, `finishUnpack`, `retry`, `upgradeStock`, since 0.7.0-alpha.7): the parts nest deeper than 32 levels; a technical limit of replacing and deleting parts; the unpacker reports a final failure |
| `dms.container_chain` | 422 | `addParts`, `finishUnpack`: the archive contains itself, the chain of archives above it runs in a circle (`params.note: "archive.recursive"`); deleting the parts of an archive: the parts nest in a circle; final |
| `dms.too_deep` | 422 | `addParts`: the kernel refused parts as nested too deep; should not occur since 0.7.0-alpha.3, which stores loose parts below the fourth level; the unpacker reports a final failure |
| `dms.part_follows_whole` | 409 | `file`: a part lies where its whole lies |
| `dms.foreign_type` | 409 | `file`: the object has a type of another module, which moves it |
| `dms.not_a_document` | 409 | `file`, `alignRooms`: only documents are filed or aligned |
| `dms.not_a_part` | 409 | new content of an archive: a document to delete is not a part of it; nothing is written, so the new content is refused. A clerk unlinks `container` at the named document, or deletes it, then writes the content again |
| `dms.bad_binding` | 409 | `render`, `retry`, deleting parts (`alignRooms` and `file` pass such an object over): an image is bound by both `document` and `of`, or a document by both `container` and `containerOf`; a clerk unlinks one |
| `dms.too_many_loose` | 409 | `file`: more than 500 of the module's own loose images and parts to check one by one for a caller who is a clerk in none of the document's rooms; file as such a clerk |

`dms.bad_params` also answers `upload` (now `ticket`) and `mdplain` in `render`
and `finishUnpack`. `dms.content_changed` now also answers `render`. Removed:
`dms.mdplain_present` and `dms.no_md` (with `setMdplain`). Settled matters are
no errors but markers `done` in success answers (`document_gone`,
`md_present`, `no_content`; `frozen_archive` only from 0.5.0-alpha.2 to
alpha.4); `render` without content no
longer answers `dms.no_content`, and since 0.5.4 neither do `addParts` and
`finishUnpack`. Passed through from the kernel:
`ticket.invalid`, `placement.owned`, `object.last_room`, `object.frozen`,
`version.changed`, `lock.held`. The full list
is in [docs/developer/operations.md](docs/developer/operations.md#errors).

## Upgrading from 0.4

The stock of an earlier version is brought over by the operation
`upgradeStock`, not by a lifecycle hook: a hook runs in the one order that
records the new version, under that order's time limit, and a large tenant
could keep the module from upgrading at all. The new version comes in at
once and the module's operations stay open. A clerk in the module room then
calls `upgradeStock` without parameters, and again with `next` of each answer
as long as the answer has `more: true`. Each call is one order of its own,
handles at most 50 objects and reads no further document after 8 MiB of `md`
and `mdplain` (in the step for `mdplain` 10 documents and 2 MiB), and ends
after 4 s once it has handled one, under the kernel's limit of 10 s for an
order of module code. Each step finds what is not brought over yet by
a search, in passes; a pass after the first retries only the steps that left
objects open, and the run ends at a pass that left objects open but made no
progress, or after ten passes. Stop renderers and
unpackers first: a lock on a document or record the call writes makes it fail
with `dms.upgrade_object_failed`; call again with `params.next` of the error,
which goes on after that object. A locked object stays open and the next pass
tries it again; the last answer lists what stayed open and what cannot be
brought over (`unmigratable`). Only real failures are
marked (`dms:UpgradeFailure` in `dms-work`, final after three); a run with
`{"retryFailed": true}` tries those again. On a large stock, run with
`{"skipMdplain": true}` first and catch up later with `{"only": "mdplain"}`;
both options travel in `next` and can switch a paused run (a `next` of 0.5.2
is taken).

Until the stock is through, a document not reached yet works as under the
earlier version, except that it is in no work list (no record yet; `retry`
gives it one), and documents filed through `concerns` show in the view
`binders` only once their binder is reached.

1. **Rendering records.** Each `dms:Rendition` attached to a document becomes
   a `dms:RenderRecord` in the work room with the same fields; the old one is
   detached. A mail, or a document whose media type no tool family handles,
   gets no record: its old one is only detached (counted in
   `withoutRecord`).
2. **Unpacking records.** Each `dms:UnpackAttempt` and each `unpackState`
   becomes a `dms:UnpackRecord` (`waiting` stays; `started` without an
   attempt becomes `stale`, cleared by a clerk's `retry`); the old ones are
   detached and ended.
3. **Missing records.** Documents without `md` whose media type a tool
   family handles, and archives, get a record if they have none, frozen ones
   too. PDFs and images with `md` but no record get one with
   `mdNote = "stage unknown"`.
4. **`mdplain`** is cut again from every `md` and written where it differs
   (a difference only in white space, line endings or a byte order mark is
   none).
5. **Binders.** Documents filed into a binder through `concerns` are linked
   at the binder's `items`, and the link `concerns` is ended. A binder with
   many documents is handled over several calls; `next` then holds the
   position within the binder.

Every step finds its work by a search for what is left; only the step for
`mdplain` reads every document that has `md`, since whether `mdplain` differs
is no search. A pass after the first runs only the steps that left objects
open.

**docling.** Records of PDFs whose `md` came from their text layer, of PDFs and
images whose `md` came from OCR (judged `ok` or `poor`), and those of step 3 with
`md`, are marked `doclingBacklog`: docling renders them once more from
`needsMdDoclingBacklog`, after all current work. No record of the stock is
excluded from docling.

**Repeatable.** Every step checks the target state before it writes; a run
from the beginning over a stock already brought over writes nothing.

**Frozen stock.** The kernel refuses to change a frozen document, so the
operation leaves the old record, `unpackState` and the link `concerns` of a
frozen document in place for good (no work list reads them); the new record
is created all the same, and the document is put into its binders' `items`.
**A binder frozen under 0.4.3 stays frozen and is not transferred:** its
documents stay at `concerns`, reachable at the binder's end `documents`, and
the view `binders` does not show them. Each answer counts what it leaves
(`frozenSkipped`).

**Time limit.** Each call is one order under the kernel's time limit for an
order (10 s); a call that exceeds it is taken back whole and the same `next`
meets the same work again. On a test tenant, calls of 50 objects took about
0.3 to 0.7 s (at most 0.72 s over 600 documents in 30 calls). On a large
stock of mails the step for `mdplain` before 0.5.3 took a median of 10.6 s
per call and timed out, because rewriting `mdplain` updates the kernel's text
and search indexes; hence the sections of 10 documents, the budget of 4 s and
`skipMdplain`. With `skipMdplain`, a paused run on that stock finished in one
call. The readers of scan sources and the
documents in source rooms are not brought over yet
([docs/planned.md](docs/planned.md)). Sequence and checks:
[docs/operator/README.md](docs/operator/README.md#upgrading-from-04).

## Build and test

```sh
cd ops && cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

Every push runs lint, the kernel's `typecat check` (against the kernel 0.12
commit named in `.github/workflows/ci.yml`), clippy, build and unit tests in
continuous integration.

## License

Apache License 2.0, see [LICENSE](LICENSE).
