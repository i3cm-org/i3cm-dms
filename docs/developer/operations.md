# Operations, hooks and errors

> Describes module 0.5.4 (requires kernel 0.12.4 or later). What
> is still to come for kernel 0.12 is in [../planned.md](../planned.md).

## Operations

`ops/` holds the module's code as a WebAssembly component (`wasm32-wasip2`): the
logic in `ops/logic` with unit tests, a thin component in `ops/component`.
Operations are called with `POST /v1/modules/dms/ops/<name>` and a JSON object
of parameters; files are uploaded first and passed by their pickup ticket
(see [Files and tickets](#files-and-tickets)). The module interface is
`i3cm:module@0.11.0` (kernel 0.12.4 or later). Each call is one order: if any step fails, nothing is written.
The caller's rights are checked first; what callers may not do themselves the
operations do as the carriers `system` (profile `keeper`) and `rooms` (profile
`roomMaker`). The kernel has no savepoints: an error anywhere takes back
everything the call ordered, in every identity.

### Records and `done`

Each document whose media type a tool family handles has one rendering record
(`dms:RenderRecord`), each archive one unpacking record (`dms:UnpackRecord`).
Records are objects of their own in the work room `dms-work`, found by
`documentId` (and linked to their document at the end `document`). They are
the work items of renderers and unpackers: the work lists select records, and
agents lock records, not documents (see [types.md](types.md#records)). `render`,
`addParts` and `finishUnpack` take the id of the **document**, not of the
record.

These three operations read the document and its record as the module's
carrier, then check the caller: it must read the document, may write its
record and holds the right `derive` on the document (`rights.denied`
otherwise; nothing is written). When the work turns out to be settled already,
the operation corrects the record as the carrier and answers **with success**
and a marker `done` instead of an error, because an error would take the
correction back:

| `done` | situation | what the module did |
|---|---|---|
| `document_gone` | the document was deleted | deleted its records of both kinds |
| `md_present` | `render`: the document has `md`, but its record said `hasMd = false` (for example after `md` was written another way) | set `hasMd` and `mediaType` of the record from the document |
| `no_content` | `render`, `retry` with `what: "render"`: the document's content was removed | deleted its rendering record, so that the document leaves the work lists; its texts stay |
| `no_content` | `addParts`, `finishUnpack`: the archive's content was removed (since 0.5.4; before, `dms.no_content`) | deleted the archive's unpacking records (never a rendering record), so that the archive leaves `needsUnpack`; its parts and texts stay, no try is counted and none of the call's parts is stored. When content comes back, also the same, it counts as new (since 0.6.0-alpha.3; before, the same content kept the parts and an unpacker met them as `dms.duplicate_part`): the parts stored before the removal are deleted as for any new content |

**Tasks** (since 0.6.0-alpha.3). Every write of a record by the carrier
brings the record's task in step in the same order (see
[types.md](types.md#tasks-since-060-alpha3)): the third failed try at the last
stage (`render` with `failed`, `finishUnpack` with `failed`) attaches
`tasks:Task` for `dms:preparationResponsible`, a later success, `md` written
another way (`onText`, `md_present`) or `retry` detaches it. A record deleted
(`document_gone`, `no_content`, `onGone`, `sweepRecords`) takes its task part
with it; no `detach` is ordered before the delete.

An answer with `done` stored nothing of the call: release the lock and take
the next record. Versions 0.5.0-alpha.2 to alpha.4 also answered
`frozen_archive` for a frozen archive (and closed its record with `skipped`,
note `frozen`); frozen archives are now unpacked into loose parts, and no
operation answers it any more.

### Loose images and parts

A frozen document takes no new parts: `@partOf` makes both ends data, and the
frozen end refuses the link. What would be a new part of a frozen document is
created by the module as an object of its own, with a plain reference to its
whole and a mark:

| whole frozen | image | part of an archive |
|---|---|---|
| reference | `dms:Image.of` (end `looseImages`) | `dms:Document.containerOf` (end `looseParts`) |
| mark | `dms:Image.looseOf` | `dms:Document.looseOf` |

`render` and `addParts` choose the form from `frozen` of the whole; both forms
may stand side by side at one whole. An image carries `document` or `of`, a
part at most one of `container` and `containerOf`; an object bound in both
forms is refused with `dms.bad_binding` by `render`, `retry` and the deletion
of parts; at the ends `looseImages` and `looseParts` only when it is one of the
module's own loose objects (see below). `alignRooms` and `file` pass it over
and name it in `skipped`.

- **`looseOf`** is the id of the whole, set by the module when it creates the
  object. It stays when the whole is gone and the reference ends; only by it
  do `onGone` and `sweepRecords` recognize a loose object whose whole is gone.
  **Do not change it.** A clerk could, as clerks write the type; nothing is
  gained by it (a clerk may delete the object anyway), but the object is then
  no longer cleared with its whole.
- **Only the module's own.** A plain reference can be linked by anyone who
  may write the object, and `looseOf` can be set by anyone who writes the
  type. The module therefore counts as a loose object of a whole only an
  object that **its carrier created** (the kernel's `created_by`, which no
  one can change) and whose `looseOf` names the whole. Anything else at the
  ends `looseImages` and `looseParts` is never moved or deleted as loose:
  `alignRooms` and `file` pass it over and name it in `skipped`; `render`,
  `retry`, `onGone` and `sweepRecords` leave it alone, however it is bound
  (at the ends `looseImages` and `looseParts`, `dms.bad_binding` is raised
  only for the module's own loose objects; an ordinary image or part bound
  both ways, at `images` or `parts`, is still refused). Only the module's own
  loose objects count towards the limit of `file` (below).
  Images and documents created under another account, also those created
  before 0.5.0-alpha.5 and linked or marked by hand, never count as loose.
- **Rooms.** A plain reference passes no rights and no placements. The module
  creates a loose object in the first room of its whole and places it in all
  the others. It is read by whoever reads `dms:Image` or `dms:Document` in one
  of these rooms.
- **Not frozen.** Loose objects do not freeze with their whole, so that
  `retry` can replace them; a clerk in one of their rooms may change and
  delete them.
- **Moving.** `file` aligns them with the whole. A module that moves frozen
  documents of `dms` by its own rules or operations must call
  [`alignRooms`](#alignrooms) afterwards and repeat it on `more`.
- **Deleting.** The hook `onGone` deletes the loose objects of a deleted
  document (at most 50 per delete, frozen ones left out). After deleting
  documents on a way that runs no hooks (`purge-object`), and for large
  archives, call [`sweepRecords`](#sweeprecords) until it gives no `next`. A second record of the same kind for a document (possible
until the kernel can make `documentId` unique) is deleted on the way.

### Files and tickets

Files reach the kernel before the call, through its upload (see the kernel's
[Uploads](https://github.com/i3cm-org/i3cm-base/blob/main/docs/developer/api.md#uploads)):
ask for an upload token with `POST /v1/upload-tokens` (answer `token`, `url`,
…), send the file to `url` with `Authorization: Upload <token>`, and take the
pickup ticket `tk_…` from the answer. One request (`?single=1`) takes files up
to 64 MiB; larger files go through an upload session (see the kernel's
[Uploads](https://github.com/i3cm-org/i3cm-base/blob/main/docs/developer/api.md#uploads)). Operations take it as `ticket`; the former
parameter `upload` is refused with `dms.bad_params` and a hint. A ticket can be
attached once. A ticket the kernel does not know, or one already used or
expired, gives `ticket.invalid` (409), passed through. If a call fails, its
tickets stay valid and can be sent again.

```sh
T=$(curl -s -X POST -H "Authorization: Bearer $TOKEN" "$I3CM/v1/upload-tokens")
URL=$(echo "$T" | jq -r .url); UT=$(echo "$T" | jq -r .token)
TICKET=$(curl -s -X POST -H "Authorization: Upload $UT" -H "X-Filename: scan.pdf" \
  --data-binary @scan.pdf "$URL?single=1&mediaType=application/pdf" | jq -r .ticket)
curl -s -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  "$I3CM/v1/modules/dms/ops/import" \
  -d "{\"ticket\": \"$TICKET\", \"mediaType\": \"application/pdf\", \"filename\": \"scan.pdf\", \"source\": \"<source id>\"}"
# answers {"id": "<document id>"}, with "duplicateOf": "<id>" when an earlier document
# with the same content exists and the caller may read it
```

### `import`

`{ticket, mediaType, filename?, source? | room?, title?, documentDate?,
sender?, concerns?}` → `{id, duplicateOf?}`

Stores a file as a document: in the room of the scan source `source` (its id),
else in `room`, else in the module room `dms`. Giving both `source` and `room`
is refused. `source` must be an object id (a UUID): a malformed one gives
`dms.bad_params`, one that names no scan source with its own room gives
`dms.bad_source`. The module's reserved rooms are refused as `room`
(`dms.reserved_room`, 409): the placeholder room `dms-nobody`, the work room
`dms-work`, and the room of a channel or scan source (its documents come with
`channel`; the module checks this for every caller, so the answer tells whether
an id is the room of a channel). `title` defaults to the file name, else to
`Document <date>`; `documentDate` is `YYYY-MM-DD`; `concerns` lists up to 100
object ids, each of which the caller must be able to read.

The document is created in the caller's identity, so the caller needs the
right to create documents in that room. With a source, the document is linked
to it and `lastImportAt` is set; imports into one source run one after the
other. Since 0.6.0-alpha.3 no `contentHash` is written (the attribute is
deprecated).

Duplicates are found by the kernel's content hash (`_content.sha256 = '<hex>'`,
mails left out; before 0.6.0-alpha.3 by `contentHash`). A file already imported from the same
source is refused with `dms.duplicate` (the ticket stays valid). No error of
`import` names a content hash. Otherwise
the new document points to the original with `duplicateOf`: the oldest
document with that content that is not itself a duplicate. Ids of other
documents (`duplicateOf` in the result, `params.existing` in the error) are
reported only when the caller may read them.

### `render`

`{id, contentHash, stage, outcome, tool, toolVersion?, pages?, chars?, tables?,
note?, md?, images?: [{ticket, mediaType, name, page?, caption?}]}` →
`{id, tries, imagesKept?}` or `{id, done}`

Stores a renderer's result for document `id` (the document, not its record);
`stage` and `outcome` take the values of `mdStage` and `mdOutcome`.
`contentHash` is required: `sha256:` and the `content.sha256` of the object
view, as read when the renderer took the document. If the document has other
content by now, the call is refused with `dms.content_changed` (409): release
the lock, the new content comes back in the work list. `mdplain` is no
parameter any more: the module cuts it from `md` (hook `onText`), and a call
that sends it is refused with `dms.bad_params`.

Checked before anything is written, in this order: the parameters; the caller
(reads the document, writes its record, `derive` on the document); a gone
document (`done: "document_gone"`); other content (`dms.content_changed`); no
rendering record (`dms.not_renderable`, 409: no tool family handles the media
type, or the document has no record yet: a clerk gives it one with `retry`);
`md` present (`done: "md_present"` when the record said otherwise, else
`dms.md_present`, 409, except for docling after an earlier stage, below);
texts or images with another outcome than `ok` in docling after an earlier
stage (`dms.render_payload_without_ok`); a mail (`dms.render_mail`); no content
(`done: "no_content"`, the record is deleted; formerly `dms.no_content`);
`stage` (`dms.stage_mismatch`); the stage `ocr` of earlier versions
(`dms.bad_stage`); more than 500 images of an earlier `md` to delete
(`dms.too_many_images`; frozen images, which are kept, do not count; no try is
counted, so the record stays in its list: the module creates at most 500
images per call, so this needs images from elsewhere, and a clerk clears them
with `retry`).

Then the first write: one update of the rendering record in the caller's
identity, bound to the version of the record read at the start (another
writer since gives `version.changed`, nothing written). `tries` continues the
count when the last attempt was of the same family and starts at 1 otherwise;
`toolVersion`, `note` and the figures of an earlier attempt are cleared;
`hasMd` says whether `md` is stored now. After that, as the module's carrier,
and only when the call carries `md`: the images of an earlier `md` are
deleted (a frozen one is kept and counted in `imagesKept`, as `retry` does),
the new images created in the document's first room (the kernel lists
them in all its rooms) and linked to the document, and `md` is written. The
hook `onText` then cuts `mdplain`. Results without `md` leave texts and
images as they are. `pages`, `chars`, `tables` and the `page` of an image are
whole numbers of at least 0; anything else is refused with `dms.bad_params`.

`ok` needs `md` (not empty; report an empty result as `empty`). `poor` may
carry `md` and images too. At the last stage of the document's media type
(docling of a PDF or an image, the only family of other types) a weak text is
kept for search, and the record still says `poor`. At the text layer of a PDF,
which docling always follows, `md` with `ok` or `poor` is a provisional text:
it is stored, and the record waits for docling in `needsMdDoclingAfter`. At a
last stage `poor` without `md` is booked as `empty`, with `poor without md`
added to `mdNote`; no list takes the record, it stays closed as it did with
`poor`. The answer does not report the booking; the trace is in `mdNote`. At
the text layer of a PDF `poor` without `md` stays `poor` and hands the PDF on
to docling through `needsMdDocling`. Other outcomes carry no `md` and no
images (`dms.render_payload_without_ok`).

`stage` must name a tool family that handles the document's media type, for
every outcome: `docling` for PDF, the Office Open XML formats and images,
`convert` for OpenDocument, the older Office formats and RTF, `text` for PDF
(its text layer), plain text, HTML, CSV, Markdown and the text parts of mails,
exactly as in the work lists; media type parameters and case do not matter.
Any other combination is refused with `dms.stage_mismatch`. The stage `ocr` of
earlier versions is refused with `dms.bad_stage` (422), for every outcome:
docling renders every PDF and image and does its own OCR. Records that name
`ocr` stay readable; without `md` they are in `needsMdDocling`, with `md`
judged `ok` or `poor` in `needsMdDoclingAfter`, and `retry` resets them like
any other. The order of the stages (a PDF's text layer first, docling after
it) is kept by the work lists only: `render` does not check it, and accepts
docling for a PDF without `md` whose text layer has not run.

`images` is a list of up to 500 `{ticket, mediaType, name, page?, caption?}`:
the images that `md` links, each with the page it stems from (`page`, a whole
number) and a caption (`caption`) if the tool reports them. A name is a plain
file name of at most 200 bytes: no leading dot, no surrounding spaces, no
control characters and none of ``/ \ ( ) [ ] < > " ' ` * : ? | # %``. Names
must be unique within one call, compared without regard to case. `md` links to
an image as `images/<name>/<name>`. Do not send the original of a document
that is itself an image as an entry of `images`: the content is there already.

**docling after an earlier stage.** A call with `stage: "docling"` at a
document that has `md` is taken exactly while its record is in
`needsMdDoclingAfter` or `needsMdDoclingBacklog`: `md` from the text layer of
a PDF (judged `ok` or `poor`), from OCR of an earlier version judged `ok` or
`poor` (PDFs and images), or a record marked `doclingBacklog`; not tried by docling yet, or `failed` fewer
than three times. Otherwise, also when another renderer was faster, the call
gets `dms.md_present` (409) and nothing is written. The try is counted in
`doclingTries` (empty counts as 0), and the answer's `tries` is that count.

- `ok` needs `md` and works like a new rendering: the images of the earlier
  `md` are deleted, the new ones created, `md` replaced (and `mdplain` cut from
  it); the record says `mdStage = docling`, `mdOutcome = ok`, `mdTries`
  counted as for any family, `doclingOutcome = ok`, with tool and figures of
  this call; `doclingNote` is emptied.
- `skipped`, `poor`, `empty` and `failed` leave `md`, the images, `mdStage`,
  `mdOutcome` and the other fields of the earlier stage as they are; the
  record's update writes only `doclingOutcome`, `doclingTries` and
  `doclingNote`, which keeps tool, version and note of the try
  (`<tool> <toolVersion>: <note>`, without the parts not given). Such a call
  carries no `md` and no images, also with `poor`
  (`dms.render_payload_without_ok`).
- At a frozen document `ok` replaces `md` and its loose images, as below.

**Frozen documents** are rendered like any other: their `md` is a derived text,
written with `derive`. Their images are created as **loose images** (see
[Loose images and parts](#loose-images-and-parts)): each a `dms:Image` with
`looseOf` and linked as `of`, created in the document's first room and placed
in all its other rooms. The image links in `md` are rewritten from
`images/<name>/<name>` to `loose-images/<name>/<name>`, only in image links
(`![…](…)`) and only for names of the call's `images`; the renderer writes
`md` as for any document. The loose images of an earlier `md` are deleted (a
frozen one is kept and counted in `imagesKept`); the images the document had
as parts when it froze stay. A call that stores `md` empties `imagesPending`
at the record; a call that stores none leaves it. Versions 0.5.0-alpha.2 to
alpha.4 stored `md` at a frozen document without images, set
`imagesPending` and answered `imagesOmitted`; neither is answered any more.

Also refused: texts with `data:` URIs (`dms.md_inline_image`), two images of
the same name (`dms.image_name_taken`), documents the caller cannot read. A
failing step cancels the whole call. To render a document again, a clerk calls
`retry` with `what: "render"` (or the document gets new content).

The renderer locks the rendering record, not the document. While someone else
holds a lock on the document itself, the carrier's writes fail with
`lock.held` and the whole call is taken back; release the record's lock and
try again later.

### `addParts`

`{id, parts: [{ticket?, mediaType, path, size, filename?, sha256?}], contentHash, tool?, toolVersion?}`
→ `{parts: [{path, id, kept?} | {path, needsUpload}], replaced?}` or `{id, done}`

`parts` holds 1 to 50 entries: an empty list is `dms.bad_params` at every
archive, frozen or not. **An entry without `ticket` is a query** (since
0.6.0-alpha.5; `sha256` required, else `dms.bad_params` with `parts.sha256`):
it creates and deletes nothing and is answered `kept: true` with the id of the
part the archive has at that path with those bytes (a part of an earlier run,
not frozen, is confirmed for this run: its `archiveRun` becomes the record's
`unpackRun`, and it counts in `unpackParts`), else `needsUpload: true`. A part
of this run, or a frozen part of an earlier one, with other bytes refuses the
call with `dms.duplicate_part`, as for an upload. Queries and uploads mix in
one call. Before 0.6.0-alpha.5 an entry without `ticket` is `dms.bad_params`
with `param` `ticket`; the drone contract (section 4) has the details.

Stores up to 50 files an unpacker took out of the archive `id` (the archive,
not its record; the record comes from the filter `needsUnpack`, profile
`unpacker`) as its parts. `path` is the file's path in the archive with `/`
between segments: not empty, no leading `/`, no empty, `.` or `..` segment, no
backslash, no control characters, at most 1024 bytes, unique in the call.
`size` is the unpacked size in bytes. `filename` (a plain file name, as for
images) defaults to the last segment of `path` with characters that are not
allowed replaced by `_`; it is also the title.

Checked in this order, before anything is written:

1. the parameters;
2. the caller reads the archive, may write its unpacking record and holds
   `derive` on the archive (`rights.denied`); a gone archive answers
   `done: "document_gone"`; an archive without an unpacking record is
   `dms.not_an_archive`;
3. an empty list of parts is `dms.bad_params` (a frozen archive is unpacked
   like any other, into loose parts);
4. no content (`done: "no_content"`: deletes the archive's unpacking records
   (never a rendering record), nothing
   of the call is stored, the parts stored before and the texts stay; formerly
   `dms.no_content`); content of a media type of `needsUnpack`
   (`dms.not_an_archive`); with `contentHash` (`sha256:` and the
   `content.sha256` of the object view, read when the archive was taken) the
   archive must still have that content (`dms.content_changed`, 409).
   Unpackers send it with every call: content replaced between two calls
   makes the record stale, and a call without the hash would take the new
   archive for the old one. A record still on earlier content is read as reset
   (see `onContent`) and caught up by this call's first write;
5. a record marked `stale` (parts of earlier content are still to be cleared)
   is `dms.unpack_stale` (409): release the lock; a clerk clears the archive
   with `retry`;
6. a closed attempt (`ok`, `empty`, `skipped`) is `dms.unpack_closed` (409);
7. an archive `waiting` inside another is `dms.archive_waiting` (409); an
   archive inside another needs a record on the outermost archive
   (`dms.outermost_not_unpacked`: unpack the outermost archive first) that is
   not `partial` (`dms.outermost_in_progress`, 409), and every archive between
   must be finished too (`dms.container_in_progress`, 409): release the lock
   without a report, the archive comes back when they are;
8. the whole tree of an outermost archive (its parts, the parts of archives
   among them, and so on) holds at most 10,000 parts and 4 GiB
   (`dms.too_many_parts`): close the archive with `skipped` and the note
   `archive.limit`; a path the archive has a part for already refuses the call
   with `dms.duplicate_part` (409) and lists those parts in `params.existing`
   (`[{path, id}]`): leave them out and send the rest again.

Then, in the caller's identity and bound to the version of the record read at
the start, the unpacking record (`partial`, counts added; on an outermost
archive also the counts of the tree). As the module's carrier: the parts
(documents in the archive's first room, listed by the kernel in all its rooms,
with `title`, `archivePath` and `archiveId`, linked to the archive as
`container`, then their content from the caller's tickets) and, for an archive
inside another, the counts of the tree on the outermost archive's record,
bound to its version. A part that is an archive itself gets its own unpacking
record with `waiting` from the hook `onContent`. Parts are documents like any
other and go through the renderers' lists. **At a frozen archive** the parts
are loose parts (see [Loose images and parts](#loose-images-and-parts)):
linked as `containerOf` instead of `container`, marked with `looseOf`, and
placed by the module in all rooms of the archive. The chain of archives, the
counts of the tree and the check of paths follow both bindings. The room, the type and the
attributes of a part are the module's; other fields of the call are ignored.

The counts of the tree (`unpackTreeParts`, `unpackTreeBytes`) stand only at the
record of the outermost archive; records of archives inside carry
`unpackParts` and `unpackBytes` only. While another archive of the tree adds
parts, the kernel may answer `version.changed` for the outermost record:
repeat the call under the same lock. A `partial` record is off the work list,
so an interrupted attempt does not come back by itself.

An unpacker can thereby place up to 10,000 documents (4 GiB) per outermost
archive in every room in which it can read an archive that is not closed;
that is what the profile is for. Give it to trusted unpackers only. The sizes
are the unpacker's word: the limits hold for unpackers that report them truly,
and the counts of the tree only grow (parts deleted later are not subtracted).
To unpack an archive again, a clerk calls `retry` with `what: "unpack"`, or the
archive gets new content (see `onContent`).

### `finishUnpack`

`{id, outcome, contentHash?, tool?, toolVersion?, total?, note?, md?}` →
`{id, tries}` or `{id, done}`

Closes an attempt: `ok` (every readable file is a part), `empty` (the archive
holds no files), `skipped` (not unpacked, or not completely; the reason in
`note`; parts already stored stay), `failed` (a broken archive; the filter
offers the record again until the third try). Checked as for `addParts`
(points 2 and 4 to 7, at frozen archives as at others; a `stale` record is
`dms.unpack_stale`; an archive without content answers `done: "no_content"`
and the operation deletes the archive's unpacking records (never a rendering
record), no try counted); `empty` is
refused for an archive with parts (`dms.unpack_outcome`). `md`, the table of
contents, comes only with `ok` or `skipped` (`dms.unpack_payload`); an earlier
table of contents is replaced; no `data:` URI. `mdplain` is refused as a
parameter (`dms.bad_params`): the module cuts it from `md`.

The record is written in the caller's identity, bound to the version read
(`unpackTries` counts the call; `tool`, `toolVersion`, `note` and `total` of
an earlier attempt are cleared), `md` as the carrier. Every outcome ends
`waiting` at the records of the archives inside, which then join the list.
The unpacker locks the unpacking record; refresh the lock
(`POST /v1/locks/{id}/refresh`) during a long run of `addParts`.

### `createScanSource`

`{name, parent?, location?, description?, readers?}` → `{id, room}`

Creates a scan source, in the caller's identity, with its own room named like
it directly below the module room `dms`, and answers the id of that room as
`room`. The steps, all in the one order of the call: the carrier `rooms`
creates the room below `dms` and links its parent; the caller creates the
source directly in that room, with its `readers`; the carrier `system` links
the source to its room (`dms:ScanSource.room`). The link is a datum of the
source and reads the room, so neither the caller (who need not read rooms)
nor `rooms` (which has no right on scan sources) could set it. A caller
without the right to create scan sources there gets `rights.denied`, and the
room is taken back with everything else. `parent` may be left out; given, it must be the id of the module room
(`dms.bad_parent`, 422 otherwise): rights act downwards, so the readers of a
source above another would read the documents of the one below. `readers` is
stored on the source but gives no right in this version: assign
`dms:sourceReader` at the source's room (see
[../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)). `readers` lists up to 50 ids of
accounts or groups the caller can read; name a group instead of many accounts.
A `location` with credentials (`user@host`, `scheme://user:password@host`) is
refused: credentials belong to the importer's configuration.

### Channels (since 0.6.0-alpha.1)

`createScanSource` creates one object with the types `dms:Channel` (kind
`scanner`) and `dms:ScanSource`, links the readers and the room of both
(`channelReaders` and `channelRoom` of the channel, `readers` and `room` of the
scan source, which stay one more version), and so
needs `create` on both types. The operations of channels are described with
their parameters, answers and errors in the client contract
([../clients/contract.md](../clients/contract.md#33-channels)):

- `createChannel` `{name, kind, parent?, location?, description?}` → `{id, room}`,
  as `createScanSource` without readers.
- `setChannelState` `{channel, state}` → `{channel, state, previous}`, written in
  the caller's identity (the right to write the channel).
- `reportChannel` `{channel, ok | error, imported?, ingester?, rejected?}` →
  `{channel, state, errorRun}`, written by the carrier with the version read,
  so that two reports at once lose no count. Since 0.6.0-alpha.6 the state is
  never changed by a report: an `error` attaches `dms:ChannelFault` (`run` 1)
  or counts it on (`code`, `text`, `lastAt`, `reportedBy` of the last error,
  `since` of the first), `ok` takes it off; `errorRun` in the answer is its
  `run` (0 without a fault). `rejected` merges into `dms:RejectedCases`
  (attached at the first item), which stays until a person clears it.
- `resolveChannel` `{channel}` → `{channel, resolved, task?}` (since
  0.6.0-alpha.6): for a caller who may write the channel (as
  `setChannelState`; `dms.bad_channel` for a channel the caller cannot read,
  `rights.denied` for a reader without the right to write). The carrier takes
  `dms:ChannelFault` off with the version read, and the task with it;
  `resolved` says whether there was a fault. Refused items stay.
- `myChannels` `{kind?}` → `{items, truncated?}`, `mayIngest` `{channel}` → `{ok}`.
- `adoptChannel` `{id, kind, name, room, ingestTypes?, ingestRooms?}` →
  `{id, room, adopted}`. First, before any parameter: the caller is a module
  carrier (its account is a `base:AgentAccount` with `base:Registered`, read by
  the carrier of `dms`, which reads both parts) and may write the object's
  types outside `dms` (`write@ns:Type` for each; a plain `write` would ask for
  `dms:Channel` too once the object is a channel, and a repeat would fail), else
  `rights.denied`; an object with no type outside `dms` is refused alike. Then:
  no type of `dms` at the object, `room` a room the object lies in and no other
  channel's (another `dms:Channel` at `channelRoom`; objects of other types at
  the room's end `channel` do not count). The carrier of `dms` attaches
  `dms:Channel` and links `channelRoom`. "Lies in" counts a room listed in
  the caller's view or the carrier's (each lists only rooms it may read, and
  the carrier sees no object without a type of `dms`); when neither lists it,
  the carrier attaches first, reads the object again and fails the call if
  the room is not among its rooms (since 0.6.0-alpha.3). A task part
  (`tasks:Task`) at the object is no type of an owner: it does not count
  as a type outside `dms`.
- **Tasks** (since 0.6.0-alpha.3; by the fault since 0.6.0-alpha.6). At a
  channel whose room `dms` made, the task of `dms:intakeResponsible` is
  attached once the fault counts three errors in a row and the channel is
  `active`, its subject kept current with each report, and detached with the
  fault (`reportChannel` with `ok`, `import`, `resolveChannel`), each in an
  order of the carrier's own after the write. `setChannelState` to `paused` or
  `retired` takes the task off and leaves the fault; `active` again brings the
  task back while the fault stands. Adopted channels get no task of `dms`.
- `import` takes `channel` (alias `source`): a channel whose `ingestTypes` lack
  `dms:Document` is `dms.bad_channel`; the right to deliver is checked before
  the state; it links `dms:Document.channel` and sets `lastImportAt` of the
  channel. Since 0.6.0-alpha.6 an import that stores its document (not one refused
  as `dms.duplicate`) takes the channel's fault off afterwards, in an order of the
  carrier's own from a fresh read of the channel bound to its version (the update of
  `lastImportAt` holds the channel until the call ends), and its task after it.
- **Fields of earlier versions** (since 0.6.0-alpha.6). A channel that still
  carries `failing` or a fault field of 0.6.0-alpha.5 or earlier is brought
  over (as by the step `channelFaults` of `upgradeStock`) by the carrier,
  bound to the version read, before `reportChannel`, `setChannelState` or
  `resolveChannel` write; `import` and `resolveChannel` empty the fields
  without attaching the fault they end.
- **Clearing refused items by hand.** Whoever removes `dms:RejectedCases` or
  sets its `open` to 0 writes the part directly; the subject of an open intake
  task keeps naming the refused items until the next report brings it up to
  date.
- **The channel type stays while its parts are attached.** `dms:ChannelFault`
  and `dms:RejectedCases` require `dms:Channel`: the kernel refuses to detach
  `dms:Channel` while either is attached (`integrity.violated`,
  `type.precondition`). `dms` itself never detaches `dms:Channel`. `dms` has no
  operation to give up an adopted channel. While a fault or refused items are
  attached, the kernel refuses to detach `dms:Channel`. Someone with
  `dms:intakeResponsible` (or a channel admin) first stops the ingester,
  resolves the fault (`resolveChannel`) and removes the refused items; then the
  owning module detaches `dms:Channel` or deletes its object. The ingester is
  stopped first because `reportChannel` still attaches a fault or refused items
  on a paused or retired channel.
- The hook `guardChannel` (phase `before`, on `create` and `update` of
  `dms:Channel` and on `link` and `unlink` at its end `channelRoom`) refuses
  writers other than the module's carriers that change `kind`, `ingestTypes`
  or `ingestRooms` of an existing channel (a repeat of the current value
  passes), give a new one ingest lists, other types than `dms:ScanSource` or
  the kind `mailbox` (`scanner` only with `dms:ScanSource`), attach
  `dms:Channel` to an existing object, or link or unlink `channelRoom`
  (`dms.channel_managed`, 409). A caller who may neither read nor write the
  channel (`read@dms:Channel`, `write@dms:Channel` on the object, asked for
  that one type, not for every type of the object) and may not create
  channels in any room the object lies in passes the guard: the kernel's
  rights check refuses the write and answers for an object the caller cannot
  read as for an unknown one (`object.not_found`, 404), so nothing tells that
  the id is a channel. Such a caller who may create channels there (the
  object may be the channel its own order creates, which the kernel lets its
  creator write with `create` alone) is refused every update of a managed
  attribute and every link of `channelRoom`, without comparing values, so a
  matching guess and a wrong one get the same answer. So neither a writer of
  channels nor a profile with only `create@dms:Channel` can give a new
  channel a room or ingest lists. Updates without a managed attribute always
  go on to the kernel. An attach
  compares nothing and is refused for every writer but the carriers.
- The ends of `dms:Channel` are `channelRoom` and `channelReaders`. The kernel
  names a link hook's end by its bare name and refuses a hook whose end
  several references of one object share (`path.ambiguous`); a scan source,
  carried by the same object, has ends `room` and `readers`, and another
  module's facet type may have them too. `channelReaders` has no hook: it
  names who is meant to read and grants nothing (the right comes from an
  assignment of `dms:channelReader`), and naming readers is what
  `channelAdmin` and `intakeResponsible` are for. Only `channelRoom` makes a
  room a channel's room (for `file`, `import`, `adoptChannel` and the
  upgrade); a scan source's `room` and `readers` are kept one more version and
  decide nothing.
- The lifecycle hook `upgradeChannels` (on `activate` and `upgrade`, in
  sections of 100) attaches `dms:Channel` to every scan source and copies its
  name (the id if empty), location, description, last import, room (linked
  at `channelRoom`, not when that room belongs to another channel) and readers
  (at `channelReaders`). Frozen scan sources are
  left: the kernel lists them as unmet requirements (`requiresUnmet`); the
  hook's own counts (`frozen`, `frozenIds`) are not shown to anyone. A refusal
  names the scan source in `params.id`.

### Readers, filing rule, `deleteChannel` and `deleteScanSource` (since 0.6.0-alpha.2)

- **Hook `keepReaders`** (phase `after`, on `link` and `unlink` of `dms:Channel`
  at `channelReaders`; `hookOnly`), as the carrier `readers` (profile
  `readerGrantor`: `grant` and `read` on `base:Assignment`, read on documents,
  images, channels, scan sources, accounts, groups and rooms): a reader linked
  gets an assignment of `dms:channelReader` (`dms:sourceReader` when the object
  also carries `dms:ScanSource`) at the channel's room, when that room lies
  directly under the module room (a room `dms` made); one order per assignment
  (`create` with `profile` and the holder link, under a local name of its own,
  as local names are unique in the whole order, hooks included; `import` and
  `createChannel` name their objects the same way, `local_ref`). A reader
  unlinked loses the assignments of that profile at that room whose `origin` is
  `module:dms`, and, at a scan source, leaves its former list `readers` (as
  `system`), so that the upgrade does not name it again. An existing assignment
  of the profile, holder and room (without
  `profileRooms`) is not made twice. A channel without a room grants nothing.
  Finding the module's assignments reads every assignment of the holder: the
  kernel's filters cannot name a holder or a room by id.
- **Guards** (`guardChannel`, phase `before`): links of `channelReaders` only
  by a channel admin (`create@dms:Channel` at the module room) and only at a
  channel whose room `dms` made; links of `dms:Document.channel` only by the
  module's carriers; a delete of a channel with readers only by the module's
  carriers (`deleteChannel`, `deleteScanSource`), since a hook cannot write when
  an object is deleted. A caller who can neither read nor write the object nor
  create such objects where it lies is left to the kernel's own answer.
- **The lifecycle hook `upgradeChannels`** links no readers: linking grants,
  and the upgrade grants in the step `readers` of `upgradeStock`.
- **Placement rule `documentsAtChannel`** (`module.ts`, `placements`):
  `dms:Document` on `channel`, `place` at `channel.channelRoom`, `leave` `@dms`,
  `fallback` `@dms`. Applied by the kernel as the carrier `system`, which has
  `place` and `remove` on documents everywhere, but not on other modules' types:
  documents with such a type are never linked to a channel (`import` refuses
  `types`, the step `channels` leaves them). `channelRoom` becomes a room end of
  the kernel: only the module's code links it.
- **Foreign facet types.** `guardChannel` lets another module's carrier create a
  new object of a type of its own namespace together with `dms:Channel` (plain
  attributes only); `adoptChannel` then links the room of a channel that has
  none, or moves the link to the object's new room (`rehomed: true`). The rooms
  of the object are read as `system`.
- **`deleteChannel`** and **`deleteScanSource`** `{id}` → `{id, room, readers}`,
  as the carrier `system`: the caller reads the channel (`object.not_found`
  otherwise), may write it (and the scan source) and holds
  `create@dms:Channel` at the module room (`rights.denied`); `deleteChannel`
  takes a channel that is no scan source with a room `dms` made,
  `deleteScanSource` a scan source (`dms.bad_params`); not frozen
  (`object.frozen`), without documents at `imports` or `arrivals`
  (`dms.source_in_use`, `documents`), without a task part that is not the
  module's (`dms.foreign_task`, since 0.6.0-alpha.3; the module's own task goes
  with the channel). One order: unlink every reader (the hook
  revokes), delete the channel, delete its room. `keeper` deletes channels and
  scan sources everywhere and rooms in `dms`; `channelAdmin` and `sourceAdmin`
  no longer delete either directly.

### `file`

`{id, room, from?}` → `{id, rooms, placed?, removed?, more?, next?, skipped?}`

Places the document `id` in one more room (`room`), or, with `from`, moves it
from `from` to `room`. `rooms` lists the document's rooms afterwards. Checked
in this order, before anything is written:

1. The caller and the module's carrier read the document (else
   `object.not_found`); it is a `dms:Document` or of a subtype of it
   (`dms.not_a_document` otherwise; the kernel lists a subtype in `types` and the
   part of `dms:Document` in `parts`).
2. The caller is a clerk in `room` and, with `from`, in `from`. The module asks
   `create@dms:Binder` at the room: at a room the kernel answers only
   `create@<type>`, and of the module's profiles only `clerk` may create
   binders (`create@dms:Document` would let importers through). A profile that
   may create documents but not binders therefore cannot use `file`. Both must
   be rooms (`dms.bad_params` otherwise); `from` must be a room of the
   document and differ from `room` (`dms.bad_params`). Otherwise
   `rights.denied`. A document that lies in `room` already is no error, with
   or without `from` (see below: with `from` it only leaves `from`).
3. For a document that is not frozen, the caller must also be able to write
   it as a `dms:Document` (`write@dms:Document`); rights on other types of the
   object are not asked (a mail's own type, or the `dms:Rendition` and
   `dms:UnpackAttempt` a document of 0.4 carries until `upgradeStock`
   detaches them): placing an object in a room gives it every right that holds there, so a
   mere reader could otherwise take a document into a room where they write and
   delete. For a frozen document the room rights are enough.
4. Refused: a part of an archive (`dms.part_follows_whole`: parts lie where
   their whole lies), an object with a type of another module
   (`dms.foreign_type`: its module moves it), and as `room` or `from` the
   placeholder room `dms-nobody`, the work room `dms-work` or the room of a
   channel or scan source, also a channel adopted from another module
   (`dms.reserved_room`: a channel's documents come only through `channel` in
   `import`).
5. A document with loose images or parts takes them along. The module first
   plans their alignment with the rooms the document will have (its rooms,
   plus `room`, minus `from`), as in [`alignRooms`](#alignrooms): at most 50
   movements and 500 objects read. The caller needs the right to write each
   loose object the plan takes along: otherwise a mere reader could take them
   into a room where they are a clerk and change or delete them there. **First
   the cheap question:** is the caller a clerk in a room the document lies in
   already? The loose objects lie in the same rooms, so the caller may write
   them there, and nothing more is asked. **Otherwise** `write` is asked per
   loose object, for at most 500 of them (`dms.too_many_loose`, 409, above;
   only a caller who is a clerk in none of the document's rooms meets this
   limit); a missing right is `rights.denied`. Only the module's own loose
   objects count: objects that others link to the document by `of` or
   `containerOf` never block `file`. A document with none of its own answers
   without `placed`, `removed` and `skipped`. Nothing is moved before all of
   it holds. Objects passed over (see [`alignRooms`](#alignrooms)) need no
   right: they do not move.

The module reads the document's rooms as its carrier (a clerk need not read
every room of a document) and asks the questions as the caller. Then the
carrier places (`place`) or moves (`move`) the document, with its images. A
document already in `room` without `from` is left as it is. With `from`, a
document that lies in `room` already is taken out of `from` only: this is how
a document leaves one of its rooms (the placement in `room` exists, the
kernel's `move` only removes it from `from`). The kernel's own
refusals pass through: `object.last_room` (the last room is never left),
`placement.owned` (a placement the object has through its whole, which ends
only with the whole's), `room.unknown` (a deleted room) and `lock.held` (another
account holds a lock on the document).

The move of the document and the movements of its loose objects go in **one
order**: either all of it happens or none (also when nothing was moved,
because the document lies in `room` already, the loose objects are aligned).
At a document with loose objects the answer names `placed` and `removed`,
`skipped` for objects passed over, and `more: true` with `next` when some are
left. **Align the rest with `alignRooms` and `next` as its parameters, not
with a second `file`:** with `from`, a second call fails, because the document
no longer lies in `from`. A document without loose objects answers
`{id, rooms}` as before.

A document in a scan source's room stays there in this version: the source's
room is refused as `from`, so a clerk can only file it into further rooms.

Room ids come from the kernel: `GET /v1/rooms` names the module rooms and
`root`, `GET /v1/rooms/{id}/children` lists the rooms below one. Example:

```sh
curl -s -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  "$I3CM/v1/modules/dms/ops/file" -d '{"id": "<document id>", "room": "<room id>"}'
# answers {"id": "<document id>", "rooms": ["<room id>", "<room id>"]}
```

`POST /v1/objects/{id}/move` and `place`, `remove` or `move` in orders give a
clerk `rights.denied`: no profile for people has `place` and `remove`. Filing
goes only through `dms:file`; the UI has nothing for it yet.

### `alignRooms`

`{id, at?}` or `{ids: [id, …], at?}` → `{placed, removed, more?, next?, skipped?}`

Puts the loose images and parts of each document named into the rooms of that
document (`place`, as the module's carrier) and takes them out of rooms the
document no longer lies in (`remove`, after the places, so that no object
loses its last room). `placed` and `removed` count the movements. A call with
nothing out of step changes nothing.

- **Who may call it:** whoever reads each document named; there is no other
  check. A document the caller cannot read answers `object.not_found`, and so
  does one the module's carrier cannot read; an object that is not a
  `dms:Document` (or of a subtype of it, such as a mail attachment) answers
  `dms.not_a_document`. Nothing moves then, also for
  the other ids. The call only mirrors where the whole lies;
  whoever moved the whole decided that.
- **Only loose objects of the document move** (see
  [Loose images and parts](#loose-images-and-parts)). An object at the ends
  that the module did not create for this document, an object gone
  meanwhile, and one bound in both forms (`dms.bad_binding` elsewhere) are
  passed over: the rest is aligned, and `skipped` names them (at most 50).
- **Limits:** `id` and `ids` exclude each other; `ids` takes at most 50 ids
  (`dms.bad_params` otherwise, also for none); an id named twice counts once.
  At most 50 movements and 500 loose objects read per call. When a call stops
  early it answers `more: true` and `next`: the parameters of the next call,
  `{id, at}` or `{ids, at}` with the documents not done yet. `at` is the
  position in the list of loose objects of the first of them, in the order the
  kernel lists the ends, so the next call goes on there instead of reading the
  first ones again. Pass `next` unchanged; repeat until there is no `more`.
  `at` must be a whole number (`dms.bad_params`).
- **`{id}` aligns only the loose objects directly at `id`** (`looseImages`,
  `looseParts`). It does not go to the parts of `id` (they follow their whole
  through the kernel) nor to loose objects of the loose objects: only a loose
  object that was frozen later can have loose objects of its own, and those
  are aligned by its own id.
- **Races.** Loose objects created while the whole is being moved (a renderer
  storing images at that moment) are created in the rooms the whole had when
  they were created and can stay behind; a later `alignRooms {id}` heals that.
  Two `alignRooms` calls for the same document at the same time can fail with
  the kernel's `object.not_in_room` (both remove the same placement); calling
  again heals that as well. Loose objects added while a caller goes through
  `next` may be passed over in that run; a call from the start (`{id}` without
  `at`) catches them.
- **Duty of other modules.** The kernel moves nothing along a plain reference,
  and rules run no hooks. A module that moves frozen documents of `dms` by its
  own rules or operations calls `alignRooms` afterwards, as its carrier, with
  the ids of the documents moved (a mail module: the ids of all attachments of
  the mail, also of embedded mails), in calls of at most 50 ids, and repeats
  the call with `next` while it answers `more`. Otherwise the loose images and
  parts stay readable in the old rooms and are missing in the new ones.

```sh
curl -s -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  "$I3CM/v1/modules/dms/ops/alignRooms" -d '{"ids": ["<attachment id>", "<attachment id>"]}'
# answers {"placed": 4, "removed": 4}; with "more": true, call again with "next" as the parameters
```

### `retry`

`{id, what}` → `{id, kept, more?}` or `{id, done}`

Starts rendering (`what: "render"`) or unpacking (`what: "unpack"`) of the
document `id` again: it puts the document's record back to "not tried yet", so
that the document is back in its work list, and clears what the earlier
attempt stored. The caller reads the document and is a clerk in at least one of
its rooms (asked as `create@dms:Binder`, as for `file`), or, since
0.6.0-alpha.2, holds `dms:preparationResponsible` (asked as
`history@dms:RenderRecord` or `history@dms:UnpackRecord` on the document's record
of that kind); renderers, unpackers and importers cannot call it (`rights.denied`).
Since 0.6.0-alpha.4 a caller who reads the document but is no clerk in its
rooms gets `dms.no_record` (404) when the document has no record of that kind
(the role is recognised on the record), instead of `rights.denied`. The same holds for frozen
documents. A document that is gone answers `done: "document_gone"` after its
records are deleted; that needs the right of `sweepRecords` (a clerk in the
module room). Everything as the module's carrier, in one order; since
0.6.0-alpha.3 the order also takes off the task of a rendering or unpacking
given up (`detach` of `tasks:Task` at the record, role
`dms:preparationResponsible`):

- `render`: the rendering record is reset (every field of the attempt empty,
  `mdTries = 0`, `hasMd = false`, `mediaType` from the document; also
  `doclingOutcome`, `doclingTries`, `doclingNote` and the backlog mark
  `doclingBacklog`, so the document runs like a new one), `md` and `mdplain`
  are ended, the images are deleted, at a frozen document also its loose
  images. Frozen images are kept and counted in `kept`. A record that a
  version before the loose form marked `imagesPending` is reset like any
  other, so the document is rendered again, now with loose images. A missing record is created (also for a document stored before
  records were objects, which has none); a document whose media type no tool
  family handles (and a mail) is `dms.not_renderable` (409). A document without
  content loses its rendering record and is answered `done: "no_content"`; its
  texts stay.
- `unpack`: the parts are deleted, loose parts too, at most 50 documents per
  call, the innermost first; frozen parts are kept. A frozen archive that a
  version before the loose form closed with the note `frozen` goes back to
  `needsUnpack` this way and is unpacked into loose parts. While deletable parts remain, the record is
  marked `stale` (the unpackers leave it alone) and the answer says
  `more: true`: call again. Once none remains, `md` and `mdplain` of the
  archive are ended and the record is reset; it is back in `needsUnpack`. With
  frozen parts kept, a new unpacking would meet their paths: the record is
  closed with `skipped` and the note `frozen parts kept: <n>`, and the table of
  contents stays. A document that is no archive (any more: its content was
  replaced) keeps its texts and loses its record once its leftover parts are
  gone. A document that is no archive and has no unpacking record is
  `dms.not_an_archive`.

Records attached by versions before 0.5 (`dms:Rendition`, `dms:UnpackAttempt`)
are detached from a document that is not frozen.

While a renderer or unpacker holds the lock on the record, the order fails with
the kernel's `lock.held` (nothing is written); the module adds a hint. Try again
when the lock is released.

```sh
curl -s -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  "$I3CM/v1/modules/dms/ops/retry" -d '{"id": "<archive id>", "what": "unpack"}'
# answers {"id": "<archive id>", "kept": 0, "more": true} while parts remain; call again
```

### `dismiss` (since 0.6.0-alpha.4)

`{id, what, note?}` → `{id, dismissed, task?}` or `{id, done}`

Accepts a rendering (`what: "render"`) or unpacking (`what: "unpack"`) of the
document `id` that was given up (the third failed try at the last stage; the
same condition as the task of `dms:preparationResponsible`), without trying
again. Same callers and checks as `retry`. As the module's carrier the record
is closed with the outcome `skipped` (`mdOutcome` or `unpackOutcome`; the tries
stay), and its note (`mdNote` or `unpackNote`) says `dismissed`, followed by the
caller's `note` (on one line, at most 500 characters) and the earlier note (at
most 2000 characters in all), and `dismissed: true` tells a dismissal from a
tool's `skipped`. Every reset of the record (`retry`, new content, `md`
ended) and every later result (`render`, `addParts`, `finishUnpack`) empties
`dismissed`. Who dismissed and when is in the record's version list
(`GET /v1/objects/{id}/versions`: `at` and `account`, the calling person of the
module operation); it needs `history` on the record, which
`dms:preparationResponsible` holds, and cannot be filtered by account. The update is bound to the record's version as read: a record written
meanwhile fails the call with `version.changed` and a hint to read it again. A
second `dismiss` of a record dismissed already (`dismissed` true, still
`skipped`) answers `dismissed: true` again and writes nothing. No work list
takes a record closed so; the record leaves the given-up condition and its task
comes off (`task: "detached"`), from a fresh read. The document, its texts,
images and parts stay as they are; `retry` starts the work again later as on
any record. Work that is not given up is `dms.not_given_up` (409): use
`retry`, or wait for the drones. A document without a record of that kind is
`dms.no_record` (404). A
document that is gone is answered as by `retry`. A held lock fails the call
with `lock.held` and the module's hint.

```sh
curl -s -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  "$I3CM/v1/modules/dms/ops/dismiss" -d '{"id": "<document id>", "what": "render", "note": "scan unreadable"}'
# answers {"id": "<document id>", "dismissed": true, "task": "detached"}
```

### `sweepRecords`

`{after?, skip?}` → `{deleted, kept?, staled?, marksCleared?, relinked?, skipped?, fullScan?, next?}`

Deletes records whose document is gone, and loose images and parts whose whole
is gone: ways that run no hooks (redacting, restoring, purging an object) can
leave them, and `onGone` deletes at most 50 loose objects per deleted document.
For a clerk in the module room (`rights.denied` otherwise). One page of at most
50 objects per call, first the rendering records, then the unpacking records,
then loose images, then loose parts; `next` is the cursor for the next call
(pass it unchanged as `after`; a value of another form is `dms.bad_params`),
and it is absent at the end. A record is deleted only when its document cannot
be found by the module's carrier. A loose object is deleted only by its own
mark: `looseOf` set, created by the module's carrier, its end at the whole
(`of`, `containerOf`) empty, and the whole named in `looseOf` not found by the
carrier. An image or document without `looseOf`, or created by someone else,
is never deleted here, however unbound. A frozen loose object
whose whole is gone stays and is counted in `kept` (deleting it would take back
the whole call). A record under an agent's
lock fails the call with `lock.held` and a hint; try again later.

Last (`next: "pending:"`, since 0.6.0-alpha.5) it settles documents with the
mark `contentPending`: a record of a kind the document's current media type
no longer has is deleted (counted in `deleted`; an unpacking record whose
archive still has parts is set `stale` instead, `staled`), and the mark is
emptied, with `caughtUp` at the records, once every record left caught up
(`marksCleared`). A record caught up counts only for the content it was
caught up to (`caughtUp` and its `inputSha256` the document's current hash).
A document whose records still wait for a drone is not written. At most one
document is written per call, in an order bound to its version, and `next`
points just past it. Known limit: the kernel has no savepoints, and a
refused order fails the whole call even when module code goes on, and the
module cannot see a lock before it writes. So a record under a drone's lock
fails that call with `dms.sweep_locked` (409): the module's own error, since
the kernel would put its own `lock.held` back in place of a passed-on one,
with `params.skipped` and `params.next`, the cursor past the document. The
next call with the same `after` tries the document again; a caller that has
tried about three times goes on with `params.next`, or calls with the same
`after` and `skip: true`, which passes over the first marked document that
needs a write and names it in `skipped`. Documents before it that need
nothing are passed over in the same call.

A record whose end `document` was ended while its document is there gets
the link back in the record parts of the sweep (`relinked`), unless the
document has another record of the kind: the work lists read the mark only
through that end (`document.contentPending`), so such a record would
otherwise be offered by its own fields alone, and one with outcome `ok`
never again. A kernel that does not take the query for an empty end
`document` is served by looking at every record with its references; the
answer then says `fullScan: true`.

The records are found by a query for an empty end `document`. A kernel that
does not take that query (`path.bad_filter`, `query.path_not_allowed`,
`filter.bad`) is served by going through all records page by page, which takes
more calls.

### `upgradeStock`

`{next?, retryFailed?, skipMdplain?, only?}` → `{renderRecords, unpackRecords, missingRecords, mdplain, binders, channels, readers, rooms,
frozenSkipped, doclingBacklog, failed, failedIds?, failures, unmarkedIds?, open?, openIds?, unmigratable?,
unmigratableIds?, passes?, more?, next?}`

Brings the stock of versions before 0.5 over to the records as objects of
their own, one budgeted part per call, as the module's carrier `system`. For a
clerk in the module room, or since 0.6.0-alpha.2 `dms:stockResponsible` there
(asked as `create@dms:UpgradeFailure` at the work room; `rights.denied` otherwise): the work covers the whole
tenant, as `sweepRecords` does. Call it without `next` to start, then again with
`next` of each answer, unchanged, as long as the answer has `more: true`; a value
of another form is `dms.bad_params`. Without `next` it starts from the
beginning; a run from the beginning over a stock already brought over writes
nothing.

It is an operation, not the kernel's upgrade hook, on purpose: a lifecycle hook
runs in the one order that records the new version, under that order's time
limit, and a tenant whose stock does not fit would answer
`module.upgrade_pending` for good. The module declares no lifecycle hook; the new
version comes in at once, and the module's operations stay open while the stock
is brought over. A document not reached yet works as under the earlier version
except that it is in no work list (it has no record yet; `retry` gives it one),
and documents filed through `concerns` are not shown in the view `binders` until
step 5 has reached their binder.

The steps, in this order:

1. **Rendering records.** Each document with an attached `dms:Rendition` gets
   a `dms:RenderRecord` with the fields of the old record (`mdStage`,
   `mdOutcome`, `mdTries`, `mdTriedAt`, `mdTool`, `mdToolVersion`, `mdPages`,
   `mdChars`, `mdTables`, `mdNote`), `documentId`, `mediaType` and `hasMd`
   from the document; `dms:Rendition` is detached in the same order. A record
   that docling after an earlier stage would take as current work (a PDF with
   `md` from its text layer, or a PDF or an image with `md` from OCR judged
   `ok` or `poor`) is marked `doclingBacklog = true` (see [renderers-and-unpackers.md](renderers-and-unpackers.md)). A
   mail, or a media type no tool family handles, gets no record; its old
   record is only detached.
2. **Unpacking records.** Each document with an attached `dms:UnpackAttempt`
   or with `unpackState` gets a `dms:UnpackRecord` with the fields of the old
   attempt. `unpackState = waiting` stays `waiting`; `started` with an
   attached attempt gives no state; `started` without one (parts left over
   from earlier content) gives `stale`, which a clerk clears with `retry`.
   `dms:UnpackAttempt` is detached and `unpackState` ended.
3. **Missing records.** Each document with content and without `md` whose
   media type a tool family handles, and each archive, gets its record if it
   has none, as with new content. A PDF or image with `md` but without a
   record gets one with `hasMd = true`, `mdNote = "stage unknown"` and
   `doclingBacklog = true`. Other documents with `md` get none; `retry`
   creates one when needed.
4. **`mdplain`.** Each document with `md` gets `mdplain` cut again; it is
   written where it differs or is missing.
5. **Binders.** Each link `concerns` from a document to a `dms:Binder`
   becomes a link at `dms:Binder.items`; the link `concerns` is then ended.
6. **Channels** (since 0.6.0-alpha.1). Each document with `source` and without
   `channel` that is not frozen gets `channel` set to its source. Left with
   `source` only (unmigratable): documents whose channel has no room
   (`channels.withoutRoom`; the filing rule could not place them). A document
   with a type of another module is refused by the kernel (the filing rule's
   carrier may not place it) and marked as a failure (since 0.6.0-alpha.3;
   `channels.foreignTypes` is gone).
7. **Readers** (since 0.6.0-alpha.2). Each channel with a room `dms` made that
   is not frozen: the readers its scan source kept are linked at
   `channelReaders` and unlinked from `readers` (a move), and for each reader
   without its assignment at the room the link is ended and made again, in one
   order; at a channel known to be adopted (since 0.6.0-alpha.3: no scan
   source and a room not directly under `dms`) every reader left is unlinked
   (`readers.removedAdopted`); a room that cannot be read fails the step for the
   channel; a scan source in a moved room is passed over (`readers.roomMoved`); the module's hook `keepReaders`
   makes the assignments (the carrier `system` reads assignments but grants
   none). Counted in `readers.channels` and, after the order went through,
   `readers.granted`.
8. **Rooms** (since 0.6.0-alpha.2). Each document of a channel that lies in no
   channel's room and is not frozen is placed into its channel's room; the
   filing rule then holds it there and ends its placement in `dms`. Counted in
   `rooms.placed`; a document whose channel has no room stays and is counted in
   `rooms.withoutRoom`.
9. **Input hash** (since 0.6.0-alpha.3), in two parts `inputRenderRecords`
   and `inputUnpackRecords`, before step 10 removes what it reads: each record
   without `inputSha256` gets the hash of the content its work is on, bound to
   the record's version. Where the document's deprecated `contentHash` differs
   from `_content.sha256`, the content was replaced before this version: the
   step runs the content hook's work for new content (`onContent`, below)
   instead. Counted in `inputSha256`: `renderRecords`, `unpackRecords` (looked
   at), `filled`, `replaced`, `withoutContent` (the document is gone or has no
   content: left and counted, not as unmigratable).
10. **Content hash** (since 0.6.0-alpha.3, `contentHash`). Removes the
   deprecated `contentHash` (`sha256:…`) from each document that is not
   frozen (`contentHash.cleared`); a key of another method is left and
   counted (`contentHash.otherMethod`), not as unmigratable. Only the current
   version changes: earlier versions, and backups of them, keep the old value;
   only the kernel's redaction removes it from the history.
11. **Channel faults** (since 0.6.0-alpha.6, `channelFaults`). Each channel
   with the state `failing` or a fault field of an earlier version
   (`failingSince`, `lastErrorAt`, `lastError`, `lastErrorText`,
   `lastErrorBy`, `errorRun`, `rejectedCases`, `rejectedOpen`,
   `lastRejectedAt`) gets, in one order: the fields emptied and `failing`
   turned into `active`; a `dms:ChannelFault` when it was `failing` or counted
   errors in a row (`code` from `lastError`, `unknown` without one; `since` from
   `failingSince`, else `lastErrorAt`; `run` from `errorRun`, at least 3 for a
   channel that was `failing`, so that its task stays); a `dms:RejectedCases`
   when it had refused items (`open` from `rejectedOpen`, 0 without it: a count an earlier
   version emptied is not brought back). A task the channel carries stays. The named filter cannot
   ask for the list `rejectedCases`; earlier versions wrote it only with `rejectedOpen`, so a
   channel with cases but without that count is not found by the step and is brought over at its
   next report, state change, resolve or import. Each channel is written bound to the version
   read: one a report or an import brought over meanwhile fails the call with `version.changed`,
   and the next pass finds it in step. Counted in
   `channelFaults`: `channels` (looked at), `faults`, `rejectedCases`
   (attached) and `activated`. Before step 12, so that the tasks are planned
   from the faults.
12. **Tasks** (since 0.6.0-alpha.3), in four parts `taskChannels`,
   `taskRenderRecords`, `taskUnpackRecords` and `taskMarks`: each channel
   with a fault of three errors or more (or still `failing`) whose room `dms`
   made, each record given up and each final failure
   mark gets its task (`tasks:Task`, see [types.md](types.md#tasks-since-060-alpha3)),
   or its subject brought up to date; a task in step writes nothing, so a
   second run writes nothing. Counted in `tasks`: `channels`, `renderRecords`,
   `unpackRecords`, `marks` (looked at), `attached`, `updated`, `detached`,
   `foreign` (an open object whose task part has another role: left),
   `blocked` (a task of the module with a parent, subtasks or a recurrence:
   left) and `denied` (the carrier may not write the task: skipped). A task of
   the module closed under an earlier `tasks` is opened again (`updated`; until
   0.6.0-alpha.3 it was left and counted as `leftClosed`). Marks accepted with
   `acceptFailure` are not in the step. Adopted
   channels are looked at and get none. The lifecycle hook writes no tasks.
13. **Report** (`report`). Counts the final failure marks (below) for the last
   answer. It only reads, in a call of its own: a call that handled objects
   ends before it (`next` names the step `report`), so that a slow report
   never takes the last section's work back with it. It reads at most 1000
   marks per call and goes on with `more`, carrying the count in `next`. A run
   with `retryFailed` begins with a step `clearFailures` before step 1.

**Work is found by a search.** Each step queries a named filter of the
module's catalog that finds what is not brought over yet; an object brought
over drops out of it:

| Step | Named filter | Finds |
|---|---|---|
| 1 | `dms:upgradeRendition` | documents with an attached `dms:Rendition` (`mdStage.exists()`), a frozen one only while it has no rendering record (`renderRecord.exists()`) |
| 2 | `dms:upgradeUnpackAttempt`, `dms:upgradeUnpackState` | documents with an attached `dms:UnpackAttempt` (`unpackOutcome.exists()`) or with `unpackState`, a frozen one only while it has no unpacking record |
| 3 | `dms:upgradeMissingRecord` | documents with content without the rendering record their media type needs (with `md`: only PDFs and images), or archives without an unpacking record |
| 4 | `dms:upgradeMdplain` | documents with `md` (`_texts.md.exists()`): whether `mdplain` differs is no filter, so this step compares |
| 5 | `dms:upgradeBinder` | binders still linked by `concerns` (`documents.exists()`) |
| 6 | `dms:upgradeChannel` | documents with `source`, without `channel`, not frozen |
| 7 | `dms:upgradeReaders` | channels with a room, not frozen: whether a reader or an assignment is missing is no filter, so this step compares |
| 8 | `dms:upgradeRoom` | documents with `channel` that lie in no channel's room (`not(_room.channel.exists())`), not frozen |
| 9 | `dms:upgradeInputRender`, `dms:upgradeInputUnpack` | records without `inputSha256` |
| 10 | `dms:upgradeContentHash` | documents with `contentHash`, not frozen |
| 11 | `dms:upgradeChannelFaults` | channels with `state = 'failing'` or a fault field of an earlier version |
| 12 | `dms:upgradeTaskChannels`, `dms:upgradeTaskRenderRecords`, `dms:upgradeTaskUnpackRecords`, `dms:upgradeTaskMarks` | channels with a room and a fault of three errors or more, or still `failing` (the step passes over adopted channels and those not `active`), records given up, final marks; they stay in the search while open, and a pass ends when nothing is written |

A query may follow reference ends only through a named filter alone, so
these are named filters, not expressions of the operation. Frozen
binders and documents left at a binder because they are frozen are still
found and counted; nothing is written for them.

**Options.** `skipMdplain: true` leaves the step for `mdplain` out of the
run, in every pass (`next.skipMdplain`). `only: "mdplain"` runs that step alone
(after `clearFailures` with `retryFailed`) and ends with the usual report
(`next.only`); no other value is taken yet. A boolean and a string, else
`dms.bad_params`; both together are `dms.bad_params`. Both are carried in
`next`; given together with `next` they are added to it, and where the run
then leaves out the step `next` stands at, it goes on at the start of the next
step it takes (a paused run switched to `skipMdplain` goes on at the binders;
switched to `only: "mdplain"`, a `next` before that step starts it from the
beginning and one after it goes to the report); the steps left out are dropped
from the steps of the pass and from those that left objects open, so no later
pass runs them, and a pass left without steps goes to the report. A mark still
to write goes along.
A `next` of 0.5.2 is taken.

**Passes.** A run goes through the steps in passes (`next.pass`, from 1).
When a pass reaches the end of its last step, another pass starts if the pass
left objects open (below) and made progress, and fewer than 10 passes ran.
Progress is a write that brings an object over for good (steps 1, 2, 3 and the
binders; rewriting `mdplain` does not count) or a real failure counted below
the final count. Otherwise the run ends with the report: it ends at a pass that
left objects open but made no progress, at a pass that left nothing open, or
after the tenth pass. A pass after the first only retries open objects: it runs
only the steps that left objects open in the pass before (`next.steps`; the
steps of the current pass that left objects open are in `next.openSteps`), so
`md` is not read again unless the step for `mdplain` left objects open. The
objects a pass leaves open are carried in `next.open` (a count and the first
50 ids) and reported in the last answer. `open` is an upper bound: an object
left open in two steps of a pass counts twice once more than 50 objects are
listed.

**What cannot be brought over.** Some objects stay in a step's search although
the step has nothing to write: a frozen document with an old record or state
whose media type gets no new record (a frozen mail, for example), and a
document whose new record exists but is not linked to it. They are neither
open nor marked and are no progress. The first pass counts them in steps 1 to 3
(`next.unmigratable`), and the last answer reports them as `unmigratable` (a
count, an upper bound as `open`) and `unmigratableIds` (the first 50). Each run
finds them again; the frozen ones are also counted in `frozen` of their step.
A document whose old record or state is still attached (left open in step 1 or
2, for example by a lock) gets no fresh record in step 3: its own record, with
the fields of the old one, comes when step 1 or 2 brings it over.

**Repeatable.** Every step checks the target state first: a document with a
record of its own is passed over, a document already in `items` is not linked
again, `mdplain` in step is not written.

**Frozen objects stay as they are.** At a frozen document the old record,
`unpackState` and the link `concerns` cannot be removed (the kernel refuses
with `object.frozen`, which would take back the whole call), so the operation
asks for `frozen` first and leaves them: the new record is created all the
same (it is an object of its own), and no work list reads the old one. A
frozen document is put into the binder's `items` and keeps its `concerns`. A
binder frozen under 0.4.3 stays frozen (`@noFreeze` only prevents new
freezing): nothing can be linked at its `items`, so its documents stay at
`concerns` and are reachable at the binder's end `documents`.

**Budget.** A call handles at most 50 objects (documents, binders, and
documents of one binder); in the step for `mdplain` at most 10 documents, and
it reads no further document once it has read 2 MiB of `md` and `mdplain`. A
call that has handled at least one object also ends after 4 s of wall time,
read from the WASI monotonic clock. It always handles at least one. The object
view names a document's texts but gives neither their size nor a hash, so the
step reads `md` and the stored `mdplain` (each once) and compares: a stored
text that differs from the new cut only in a byte order mark, line endings,
white space at line ends or blank lines (runs, and at the start or end) is not
written again. A binder with more
documents than fit is handled over several calls: `next` then names the binder
and the position in its end `documents`. The position counts only the
documents that stay at that end (frozen ones, objects that are not
documents), since the others leave it when their `concerns` is ended. Each
call is one order of module code, and the kernel gives such an order 10 s
(its limit `ORDER_TIMEOUT`, error `module.timeout`). A call that exceeds the
limit is taken back whole, nothing is half written, and the same `next` meets
the same work again.

**Measured.** On a test tenant, calls of 50 objects took about 0.3 to 0.7 s
each; a run over 600 documents in 30 calls took at most 0.72 s per call. On a
large stock of mails the step for `mdplain` as it was before 0.5.3 (50
documents and 8 MiB per call, no time budget) took a median of 10.6 s per
call, and calls ran into the time limit: rewriting `mdplain` is expensive,
since every write updates the kernel's text and search indexes. Hence the
smaller sections of that step, the time budget of 4 s and `skipMdplain`. With `skipMdplain`, a paused run on that stock finished in one
call.

**A failing write.** The kernel has no savepoints: a write that fails aborts
the whole order, also when the module catches the error, so a call cannot
write the others and report one failure in the same order; and the module
cannot ask for locks beforehand. What can be asked first is asked first
(frozen documents and binders, above). When a write fails anyway, the call
answers `dms.upgrade_object_failed` (409) with `params.id` (the document or
binder), `params.step`, `params.cause` (the kernel's error) and `params.next`.
Nothing of that call was written. `params.next` starts from where the failed
call began and names the object to stop at (`until`, with its pass). Call
again with it: the call handles again what lies before the object (the kernel
took those writes back), passes the object over, counts it as open in this
pass and ends; the call after it goes on after the object. The object is the
holder of the failed write: a link at a binder's `items` names the binder,
which is then passed over as a whole (a lock on a document does not stop
linking to it), ending a document's `concerns` names the document.

**A lock is no failure.** `lock.held`, `lock.expired`, `version.changed`,
`order.retry` and `tenant.busy` may succeed when tried again unchanged: the
object stays open, nothing is marked, and the next pass tries it again. A lock
held through a whole pass that brings nothing else over ends the run with the
object listed as open (`open`, `openIds`); a later run takes it up.

**Real failures are marked.** Any other error is a failure of the object. Its
count travels in `params.next` (`failure`: the object, its step, the cause and
the count so far; `params.tries` says it too), since the aborted order can
write nothing. The next call writes only the mark, a `dms:UpgradeFailure` in
the work room with `objectId`, `step`, `cause` and `tries` (created, or the
object's mark updated), and ends. Below three the object is tried again in the
next pass, and the mark goes when it comes through in the step the mark names.
The third failure makes the mark final: every step passes the object over,
counted in `failed`, in this run and in later ones. When writing the mark fails
too, the call answers `dms.upgrade_mark_failed` (409) with the same params;
its `next` goes on without the mark (`until.unmarked`): that call counts the
object in `failures.unmarked`, lists it in `unmarkedIds` (at most 50), and the
object stays open. A mark of 0.5.1 has no `tries` and counts none: its object
is tried like any other.

**It ends.** Within a pass every successful call moves the position on, and a
failed call is followed by one that stops at the failing object (or, if that
one fails earlier, at an earlier one), so a pass ends. An object to stop at
that the redo never reaches (deleted meanwhile, or no longer found) is
forgotten at the end of the pass. A new pass needs progress in the pass before;
the writes that count bring objects over once each, and a mark below three
raises an object's count, so there are finitely many of either; and a run has
at most 10 passes. Each failed call costs one call more; a lock costs one
failed call per pass.

**Trying the failed objects again.** Start a run with `{"retryFailed": true}`
once the cause of the final marks is gone: it first deletes the marks (step
`clearFailures`, within the budget, `failures.cleared`) and then runs every
step, trying those objects again. A mark that cannot be deleted is not marked
in turn: the call fails with `dms.upgrade_object_failed` naming the mark, which
stays and counts as open. `retryFailed` counts only without `next`:
together with `next` it is ignored, as `next` carries the step. A value other
than a boolean is `dms.bad_params`. Clerks read the marks (`GET
/v1/types/dms:UpgradeFailure/objects`, e.g. `where=tries >= 3`). Deleting a
document deletes its marks (hook `onGone`); a mark of a deleted binder, or of
a document deleted on a way without hooks, stays until the next `retryFailed`
run deletes it.

**`next`.** `next` is checked strictly: anything that is not a position of this
version is `dms.bad_params`, also a `next` of 0.5.1 (with `skip`, without
`pass`). A run interrupted under 0.5.1 starts again from the beginning; it
repeats no work. A `next` of 0.5.2 is taken as it is (it carries neither
option).

**Answer.** `{renderRecords, unpackRecords, missingRecords, mdplain, binders,
frozenSkipped, doclingBacklog, failed, failedIds?, failures, unmarkedIds?, open?, openIds?, unmigratable?,
unmigratableIds?, passes?, more?, next?}` with counters per step, as
`{"renderRecords": {"created", "existing", "withoutRecord", "detached",
"frozen", "doclingBacklog"}, "unpackRecords": {"created", "existing",
"withoutRecord", "detached", "stateEnded", "frozen", "waiting", "stale"},
"missingRecords": {"render", "unpack", "stageUnknown"}, "mdplain": {"checked",
"written"}, "binders": {"linked", "present", "unlinked", "frozenDocuments",
"frozenBinders", "frozenBinderLinks"}}`. `frozenSkipped` sums what stays at
frozen objects, `doclingBacklog` the records marked for the backlog in this
call. `failures` is `{"marked", "cleared", "unmarked"}`: marks written
(created or updated) and deleted in this call, and objects passed over without
a mark. The counters are those of the call; add them up over the calls, except
`failed` and `failedIds`: in an answer with `more` they count the objects
passed over in this call because their mark is final (in each step that passes
them, listed once); **in the last answer of a run** (without `more`, from the
step `report`) `failed` is the number of final marks and `failedIds` their
first 50 objects, and `open` and `openIds` (first 50) name the objects the
last pass left open (locked, or failed fewer than three times, or unmarked),
`unmigratable` and `unmigratableIds` what cannot be brought over (above), and
`passes` the number of passes. To check
the result, see
[../operator/README.md](../operator/README.md#upgrading-from-04).

### `acceptFailure` (since 0.6.0-alpha.4)

`{id}` → `{id, accepted, task?}`

Accepts the final failure mark `id` (`dms:UpgradeFailure` with `tries` 3 or
more) without trying the object again. Same callers as `upgradeStock` (a clerk
in the module room or above, or `dms:stockResponsible`). As the module's
carrier the mark gets `acceptedAt` (once: a mark accepted already is not
written again; who accepted it is in the mark's version list, readable with
`history`, which `dms:stockResponsible` and `dms:clerk` hold on the marks), and its task comes off (`task: "detached"`), from a fresh read.
The mark stays: every step still passes the object over, and the report counts
it in `failed`, until a run with `retryFailed` deletes the marks, accepted ones
included, and tries the objects again. A mark below three tries is
`dms.not_final` (409): the upgrade tries the object again. An id that is no
failure mark is `dms.bad_params`. The named filter `acceptedFailures`
(`acceptedAt.exists()`) lists the accepted marks.

```sh
curl -s -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  "$I3CM/v1/modules/dms/ops/acceptFailure" -d '{"id": "<mark id>"}'
# answers {"id": "<mark id>", "accepted": true, "task": "detached"}
```

### `assign`, `unassign` and `assigned`

`assign {id, document}` → `{id, document, changed}` assigns a document to an
object of any type (since 0.6.0-alpha.6); `unassign {id, document}` →
`{id, document, changed}` ends the assignment; `assigned {id, offset?}` →
`{id, documents, hidden, next?}` lists the assigned documents. The link lies in
the type `dms:Documents` at the object (`assigned`, see
[types.md](types.md#types)), not in the document's `concerns`: a frozen
document cannot get a new `concerns`, but it can be assigned to an object that
is not frozen. Only the module's carrier reads and writes `dms:Documents`.

`assign` and `unassign` check first, in the caller's identity and in this
order:

1. the caller reads the object, and it shows none of the kernel's structural
   types to the caller (in its types or, for another module's subtype such as
   its settings, its parts): rooms, groups and group memberships, accounts (person, agent, drone) and drone configurations, delegations, assignments, modules, profiles and registered keys, person settings, module configurations and tenant settings, tokens and invitations, backup scopes, generators and their templates, hosts, deployments, registry entries and installs; otherwise
   `dms.bad_target` (404). `base:Person` and `base:Company` are business
   objects and take documents. The kernel's own refusals of the attach are
   answered the same: `assignment.fixed`, `object.fixed_room`,
   `personal.type_not_allowed` (an object in a person's own room),
   `park.type_not_allowed` (an object in a module's park room) and
   `base.managed` (a type only the kernel writes);
2. the caller may write the object (otherwise `rights.denied`). While the
   object does not carry `dms:Documents`, the module asks the kernel
   `may(id, "write")`: write on every explicit type of the object, also those
   the caller cannot read. Once it carries the type, that question would ask
   for `dms:Documents` too, which no person may write; the module then asks
   for write on every explicit type of the object **the caller can read**,
   apart from `dms:Documents` (at least one). **Current limit:** a type of the
   object the caller cannot read is not asked in that case. So once a document
   is assigned to an object, a caller who may write a single type of it that
   the caller reads may assign and unassign documents there, until the kernel
   offers a write check that leaves out the module's own types;
3. the object is not frozen (otherwise `dms.target_frozen`, 409);
4. the caller reads the document (otherwise `dms.bad_document`, 404), and the
   module's carrier reads it as a document (otherwise `dms.not_a_document`; the
   carrier reads every document, of other modules' subtypes as well, unless it
   is hidden from it); `document` and `id` differ.

Then the carrier `system` writes, in one order bound to the object's version as
read (`expectVersions`; an object read without a version is not written,
`dms.no_version`): `assign` attaches `dms:Documents` when the object does not
carry it and links the document at `assigned`; `unassign` unlinks it and
detaches `dms:Documents` when the end holds no other document the carrier
reads. The module reads the end page by page (`ends`) rather than from the
object view, which lists at most 100; `ends` too lists only what the carrier
reads, so this is no full count. A document hidden from the carrier is not
seen: an `unassign` of the last document it does see then asks for the
detach, which the kernel refuses while a link is left, and the call fails;
nothing is lost. A document already assigned
(`assign`) or not assigned (`unassign`) answers `changed: false` and writes
nothing, so both are repeatable.

Conflicts: on an object that carries `dms:Documents`, a change by someone else
meanwhile fails the call with `version.changed` and a lock with `lock.held`,
both passed through without the object states the carrier read
(`params.objects` is left out). On an object without the type the carrier
cannot read the object yet, and the kernel answers a lock or a change meanwhile
as `rights.denied` or `object.not_found`; the module then reads the object
again as the caller and, when the caller still reads and may write it, answers
`dms.target_busy` (409, repeat the call).

`assigned` needs only the right to read the object (otherwise
`dms.bad_target`). The carrier reads up to 100 links of `assigned` from
`offset` (default 0); each document is read in the caller's identity:
`documents` are the ids the caller reads, `hidden` counts the others without
naming them. `next` is the offset of the next call; it is absent once a page
comes back empty. Documents the carrier cannot read (hidden from it) are
neither listed nor counted.

`dms` knows only `dms:Documents`; a field for documents that another module
declares on its own type stays that module's business. An assignment does not
keep the document from being deleted: the kernel ends the link and gives the
object a new version (except while the object is frozen, when it refuses to
delete the document). When the last assigned document is deleted,
`dms:Documents` stays attached and empty.

```http
POST /v1/modules/dms/ops/assign
{"id": "<object id>", "document": "<document id>"}
# answers {"id": "<object id>", "document": "<document id>", "changed": true}

POST /v1/modules/dms/ops/assigned
{"id": "<object id>"}
# answers {"id": "<object id>", "documents": ["<document id>"], "hidden": 1, "next": 100}
```

### Hook `onContent`

Runs after new content of a document (also of subtypes), on every way of
writing content, as the module's carrier, in the order that wrote the content.
It writes only what changes, and never a record that exists (since
0.6.0-alpha.5): a renderer or unpacker may hold the lock on it, and the kernel
would refuse the new content with `lock.held`. It writes the document and new
records only:

1. **Missing records first.** A document whose media type a tool family
   handles and that has no rendering record gets one (`mediaType` in lower
   case without parameters, `hasMd` as the document has `md`), an archive
   without an unpacking record one; an archive that lies in another archive
   whose record is not finished (no attempt yet, or `partial`) gets
   `unpackState = waiting`. Mails get none. A second record of a kind is left
   to the operations, which delete it.
2. **Same or new content?** The kernel runs the hook on every content write,
   also of the same bytes, and passes no earlier hash. Each record keeps the
   hash of the content its work is on (`inputSha256`, since 0.6.0-alpha.3,
   written when the record is created, reset, and with each result); the hook
   compares it with `_content.sha256`:
   * equal at every record: the same bytes again, nothing starts again; only
     the same bytes under another media type than the rendering record's
     starts the rendering again (as new content, step 3);
   * a record without `inputSha256` (made before this version and not yet
     filled by `upgradeStock`): the document's deprecated `contentHash`
     stands in for it (different: new content); without one, it is left for
     the next result to fill;
   * different at a record: new content (step 3).

   **Limit:** a document without any record is unknown and keeps its `md`;
   until the kernel passes the earlier hash to the hook, a document without a
   record keeps its old `md` when its content is replaced. Documents without
   content, content without a hash, mails and documents whose `contentHash`
   has another method (another prefix than `sha256:`) are left alone. The hook
   writes no `contentHash`.
3. **New content.** The hook marks the document with `contentPending` (the
   new media type, `application/octet-stream` without one) when it has
   records from before, ends `md` and `mdplain`, deletes the images of the
   earlier `md` (derived from the earlier content; a frozen one is kept), ends
   the link `duplicateOf`, and detaches what earlier versions attached
   (`dms:Rendition`, `dms:UnpackAttempt`, and `unpackState`). The text hook,
   which ending `md` runs in the same order, leaves the records of a marked
   document alone. The records are now **stale**: their `inputSha256` differs
   from the content, or the document carries the mark. A filter cannot compare
   two attributes, so the work lists read the mark: while it stands, a record
   is offered in the list of the family that starts the mark's media type
   (also a `partial` unpacking, and whatever its outcome and tries), and by no
   list on its own fields. A drone still on the earlier content gets
   `dms.content_changed` (an error writes nothing, so the record is not reset
   there). The next `render`, `addParts` or `finishUnpack` with the current
   content reads the record as reset (`catch_up_values`: the docling fields
   and the backlog mark emptied, tries 0, `unpackRun` counted up, the new
   hash and media type) and writes that reset with its result in its first
   write; then, as the carrier, it deletes the record of a kind the new media
   type no longer has (an unpacking record whose archive still has parts is
   set `stale` instead) and empties the mark, once no record of the document
   is on other content. `retry` does the same. While the mark stays (another
   record is still on earlier content), the record caught up says `caughtUp`,
   and the lists go by its own fields; emptying the mark empties `caughtUp`
   too; `caughtUp` counts only while the record's `inputSha256` is the
   current content's, and a record the content hook creates while it marks
   the document says `caughtUp` at once (it is on the current content). A
   given-up task of a record whose kind the new media type has not comes off
   with the sweep or the step `contentPending` (they delete the record), or
   with the step `tasks` of `upgradeStock`; the content hook does not write
   records, so it does not detach it. What the caller's own record gets goes into its first write, in the
   caller's identity (it holds the lock); the other records and the document
   are written as the carrier, after a fresh read, bound to the document's
   version. Another drone's lock on the record of the other kind fails the
   call with `lock.held` (the kernel has no write that passes a locked object
   by); `sweepRecords` and the step `contentPending` of `upgradeStock` settle
   the document later. A document frozen in between keeps the mark; its
   records say `caughtUp`. A mark that stands follows the current media type
   on every content write, also when the content is the records' again; a
   mark without records is emptied. `render` for a family that does not
   handle the current media type, on a record taken by the mark, catches it up
   and answers `done: "content_changed"`; a stale archive inside one that is
   not finished is reset with `waiting` and answered `done: "archive_waiting"`.
   Only the module's carriers set or empty `contentPending`: the hook
   `guardDocument` refuses it to anyone else (`dms.document_managed`).
4. **Parts are not deleted in the hook.** They stay readable until the next
   unpacking reconciles them, or until a clerk acts (`stale`, or an unpacking
   given up): catching up counts the record's
   `unpackRun` up, parts stored in a run carry it as `archiveRun`, `addParts`
   keeps a part with the same path and `sha256` and replaces the others it
   is sent, and `finishUnpack` deletes the parts of earlier runs left over,
   not with `failed` or with `skipped` noted `archive.limit` (see the drone contract). An archive with parts whose new content is no
   archive gets an unpacking record with `unpackState = stale` when it has
   none, and its record is set `stale` when the rendering catches up; it stays off
   the unpackers' list until a clerk clears the parts with `retry`
   (`what: "unpack"`).

The hook's answer: `changed`, `replaced`, `records`, and where it applies
`pending` (the mark set), `imagesDeleted`, `imagesKept` (frozen images, which stay), `mediaTypeChanged` and `parts` (`stale` or
`reconciledByUnpacking`).

### Hook `onText`

Runs after `dms:md` of a document was written or ended, on every way (the
module's operations, the kernel's text operation, `PUT …/texts/dms:md`, a file
written through a view), as the module's carrier:

- `md` written: `mdplain` is cut from it and written when it differs (images,
  HTML comments, raw HTML and control characters go; links keep their text).
  The rendering record says `hasMd = true`. `md` larger than 4 MiB is not cut:
  `mdplain` is ended and the record's `mdNote` says
  `mdplain omitted: md too large`.
- `md` ended: `mdplain` is ended and the rendering record is reset (the docling
  fields and the backlog mark included, as by `retry`), so that the document
  is back in its work list, whoever ended `md`.
- A document without a record whose media type a tool family handles gets
  one.

It writes only what differs, which ends the hook chain. While a renderer holds
the lock on the record, the write fails with `lock.held` and a hint, and the
write of `md` is refused as a whole: try again when the lock is released.

### Hook `onGone`

A filter hook: runs when a document leaves the named filter `stored` (every
document with content), and acts only when the document was deleted, also as a
part deleted with its archive or an attachment deleted with its mail. As the
module's carrier it deletes the document's records of both kinds and the
failure marks `upgradeStock` left for it (`dms:UpgradeFailure`). A record
under an agent's lock makes the whole delete fail with `lock.held` and a hint:
deleting a document fails while a renderer or unpacker works on it; locks
expire. It also deletes the loose images and parts of the deleted document
(`looseOf` equal to its id, created by the carrier), at most 50, frozen ones
left out; deleting a
loose part runs the hook for it in turn. The deletions count against the time
limit of the deleting order. Records and loose objects left by ways without
hooks, or beyond the 50, are cleared by `sweepRecords`.

### Links without an operation

The module has no hook for links, and no operation for the links below; the kernel checks them by
the kind of each end:

- **`source`, `concerns`, `duplicateOf`** are data of the document. Linking
  and unlinking need the right to write the document (reading the target is
  enough there), and the document gets a new version. On a frozen document they
  are fixed. An account that can only read a document cannot tie it to a scan
  source, even with the right to write the source. Setting `source` does not
  move a document into the source's room in this version. (In 0.4.3 the
  hook `checkSourceLink` checked this for `source`; it is gone.)
- **`items` of a binder** is a datum of the binder. Filing a document into a
  binder is an ordinary `link` at `dms:Binder.items` (`{"op": "link",
  "reference": "dms:Binder.items", "from": "<binder id>", "to": "<document
  id>"}`): it needs the right to write the binder and to read the document, also
  when the document is frozen, and gives the binder a new version, not the
  document.
- **`assigned` of `dms:Documents`** is a datum of the object that carries
  the type; only the module's carrier writes it, through `assign` and
  `unassign` (see [`assign`, `unassign` and `assigned`](#assign-unassign-and-assigned)).

## Errors

Errors are JSON objects with `error_id`, `description`, `params`, `hint` (the
next step) and `status` (the HTTP status).

| Error id | Status | Meaning |
|---|---|---|
| `dms.bad_params` | 400 | a parameter is missing or malformed; `params.param` names it; also the former parameter `upload` (now `ticket`) |
| `dms.render_ok_without_texts` | 400 | `render`: outcome `ok`, or `poor` with images, without `md` |
| `dms.render_payload_without_ok` | 400 | `render`: texts or images with another outcome than `ok` or `poor`; in docling after an earlier stage, with another outcome than `ok` |
| `dms.md_inline_image` | 400 | `render`, `finishUnpack`: `md` embeds an image as a `data:` URI |
| `dms.no_hash` | 400 | `import`: the core reported no hash for the content |
| `dms.order_result` | 400 | the core did not report a created object, the document's room, or the version of the outermost archive's record |
| `dms.unknown_operation` | 400 | the component has no operation of that name |
| `dms.image_name_taken` | 400 | `render`: two images of the call have the same name (`params.name`) |
| `dms.bad_source` | 404 | `import`: no scan source with its own room under this id |
| `dms.no_record` | 404 | `retry` (caller no clerk in the document's rooms), `dismiss`: the document has no record of that kind of work (`params.what`) |
| `dms.no_module_room` | 404 | the module room `dms` is missing in this tenant |
| `rights.denied` | 404 | `render`, `addParts`, `finishUnpack`: the caller may not write the document's record or lacks `derive` on the document; `retry`: the caller is no clerk in a room of the document (for a gone document: in the module room); `sweepRecords`: the caller is no clerk in the module room; `file`: the caller is no clerk in `room` or `from`, may not write a document that is not frozen, or may not write a loose image or part of the document (`params.at`) |
| `dms.duplicate` | 409 | `import`: the file was already imported from this scan source (`params.existing`, if readable) |
| `dms.duplicate_part` | 409 | `addParts`: the archive has parts for some of the paths already (`params.existing`) |
| `dms.unpack_closed` | 409 | `addParts`, `finishUnpack`: the archive's attempt is closed (`ok`, `empty`, `skipped`); to unpack it again a clerk calls `retry` with `what: "unpack"` |
| `dms.unpack_stale` | 409 | `addParts`, `finishUnpack`: parts of the archive's earlier content are still to be cleared; release the lock, a clerk calls `retry` with `what: "unpack"` |
| `dms.outermost_in_progress` | 409 | `addParts`: the outermost archive of the tree is still being unpacked |
| `dms.container_in_progress` | 409 | `addParts`: an archive between this one and the outermost is not finished |
| `dms.archive_waiting` | 409 | `addParts`, `finishUnpack`: the archive waits for the archive it is a part of (abandoned: a clerk calls `retry` with `what: "unpack"` on it) |
| `dms.content_changed` | 409 | `render`, `addParts`, `finishUnpack`: the document has other content than `contentHash` names |
| `dms.md_present` | 409 | `render`: the document has `md` already and its record says so, and the call is not docling after an earlier stage at a record in `needsMdDoclingAfter` or `needsMdDoclingBacklog` (for docling: another renderer was faster, or docling is not due; release the lock); to render it again a clerk calls `retry` with `what: "render"` |
| `dms.not_renderable` | 409 | `render`: the document has no rendering record (no tool family handles its media type, or the document has no record yet: use `retry`); `retry` with `what: "render"`: no tool family handles the document's media type, or it is a mail |
| `dms.not_given_up` | 409 | `dismiss`: the document's rendering or unpacking is not given up (or it has no record of that kind); use `retry` |
| `dms.not_final` | 409 | `acceptFailure`: the mark counts fewer than three failures; the upgrade tries the object again |
| `dms.reserved_room` | 409 | `file`: `room` or `from` is `dms-nobody`, the work room `dms-work` or the room of a channel or scan source; `import`: `room` is one of these |
| `dms.part_follows_whole` | 409 | `file`: the document is a part of an archive; file the archive |
| `dms.foreign_type` | 409 | `file`: the object has a type of another module, which moves it |
| `dms.not_a_document` | 409 | `file`, `alignRooms`: the object is not a document; `assign`, `unassign`: the module's carrier does not read `document` as a document (`params.document`) |
| `dms.target_frozen` | 409 | since 0.6.0-alpha.6: `assign`, `unassign`: the object is frozen; its documents stay as they are |
| `dms.target_busy` | 409 | since 0.6.0-alpha.6: `assign`, `unassign` on an object without `dms:Documents`: the object is locked or was changed meanwhile; repeat |
| `dms.not_a_part` | 409 | hook `onContent`, `retry` with `what: "unpack"`: a document to delete is not bound to the archive by `container` or `containerOf`; nothing is written and the new content is refused. A clerk unlinks the reference at the named document (`params.id`) or deletes it, then writes the content again |
| `dms.bad_binding` | 409 | `render`, `retry`, deleting parts (`alignRooms` and `file` pass such an object over, `skipped`): an image is bound by both `document` and `of`, or a document by both `container` and `containerOf` (`params.ends`); a clerk unlinks one |
| `dms.upgrade_object_failed` | 409 | `upgradeStock`: writing one document or binder failed (`params.id`, `params.step`, `params.cause`, for a real failure `params.tries`); nothing of the call was written. Call again with `params.next`: it redoes the work before the object, passes the object over as open and goes on; a real failure is counted at the object's mark first (`dms:UpgradeFailure`), a lock is not |
| `dms.upgrade_mark_failed` | 409 | `upgradeStock`: writing the failure mark of an object failed (`params.id`, `params.step`, `params.cause`); nothing of the call was written. Call again with `params.next`, which goes on without the mark (`unmarkedIds`); the object stays open |
| `dms.too_many_loose` | 409 | `file`: more than 500 loose images and parts to check one by one, for a caller who is a clerk in none of the document's rooms (`params.count`); file it as a clerk of one of its rooms |
| `dms.no_version` | 400 | since 0.6.0-alpha.6: `assign`, `unassign`: the object was read without its version; nothing is written |
| `dms.render_mail` | 422 | `render`: mails are not rendered |
| `dms.bad_stage` | 422 | `render`: the stage `ocr` of earlier versions; docling renders every PDF and image |
| `dms.stage_mismatch` | 422 | `render`: the tool family `stage` does not handle the document's media type |
| `dms.no_content` | 422 | answered by no operation since 0.5.4: `render`, `addParts` and `finishUnpack` answer `done: "no_content"` for a document without content (`addParts` and `finishUnpack` answered this error up to 0.5.3) |
| `dms.too_many_images` | 422 | `render`: more than 500 images of an earlier `md` to replace |
| `dms.concern_not_readable` | 422 | `import`: the caller cannot read an object named in `concerns` (`params.concern`) |
| `dms.too_many_duplicates` | 422 | `addParts`: too many documents with the paths of the call to check (`import` answered it up to 0.5.4 for more than 10,000 documents with the same content; since 0.6.0-alpha.1 it stores the document without `duplicateOf`) |
| `dms.sweep_locked` | 409 | since 0.6.0-alpha.5: `sweepRecords` met a lock on a record of a marked document; `params.next` passes over it |
| `dms.document_managed` | 409 | since 0.6.0-alpha.5: a create or update of a document that sets or empties `contentPending`, by anyone but the module's carriers (hook `guardDocument`) |
| `dms.channel_managed` | 409 | a link or unlink of a channel's `channelRoom`, a write of its `kind`, `ingestTypes` or `ingestRooms`, or an attach of `dms:Channel`, by anyone but the module's carriers |
| `dms.channel_paused` | 409 | `import`: the channel is paused; repeat later |
| `dms.channel_retired` | 409 | `import`: the channel is retired |
| `dms.bad_target` | 404 | since 0.6.0-alpha.6: `assign`, `unassign`, `assigned`: no object under `id`, or one the caller cannot read; `assign`, `unassign`: an object of the kernel's structure (room, group, account, assignment, settings and the like; not persons and companies), or one the kernel refuses to attach to (`assignment.fixed`, `object.fixed_room`, `personal.type_not_allowed`, `park.type_not_allowed`, `base.managed`) |
| `dms.bad_document` | 404 | since 0.6.0-alpha.6: `assign`, `unassign`: no document under `document`, or one the caller cannot read |
| `dms.bad_channel` | 404 | `import`, `reportChannel`, `setChannelState`: the id names no channel with a room (also a scan source frozen before 0.6, which could not become a channel); `resolveChannel`: the id names no channel, or one the caller cannot read (a channel without a room is resolved) |
| `dms.not_an_archive` | 422 | `addParts`, `finishUnpack`: the document has no unpacking record or is not an archive of `needsUnpack`; `retry` with `what: "unpack"`: the document is no archive and has no unpacking record |
| `dms.too_many_parts` | 422 | `addParts`: the tree of the outermost archive would exceed 10,000 parts or 4 GiB; `finishUnpack`: more archives inside to release than it can page through |
| `dms.outermost_not_unpacked` | 422 | `addParts`: an archive inside another whose outermost archive has no unpacking record |
| `dms.container_chain` | 422 | `addParts`: the chain of archives is deeper than 16 or runs in a circle; hook `onContent`: the parts of an archive nest deeper than 32 or in a circle |
| `dms.bad_parent` | 422 | `createScanSource`, `createChannel`: `parent` is not the module room |
| `dms.unpack_outcome` | 422 | `finishUnpack`: `empty` for an archive with parts |
| `dms.unpack_payload` | 422 | `finishUnpack`: a table of contents with another outcome than `ok` or `skipped` |

Errors of the core (missing rights, a held lock, an object not found) are
passed through with their own id and status, among them `ticket.invalid`
(409), `placement.owned`, `object.last_room`, `room.unknown`, `lock.held`,
`version.changed` and `object.frozen`. `lock.held` from the hooks `onContent`,
`onText` and `onGone` and from `retry` and `sweepRecords` carries a hint of the
module.

Settled matters are no errors: `render`, `addParts`, `finishUnpack` and
`retry` answer them with success and `done` (`document_gone`, `md_present`,
`no_content`; see [Records and `done`](#records-and-done); `frozen_archive` only
from 0.5.0-alpha.2 to alpha.4). Removed in 0.5.0-alpha.2: `dms.mdplain_present`
and `dms.no_md` (with `setMdplain`). Removed in 0.5.0-alpha.7:
`dms.poor_not_final` (the text layer of a PDF now keeps `poor` with `md` as a
provisional text).
