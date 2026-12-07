# Operations, hooks and errors

> Describes module 0.5.0-alpha.1 (unreleased, requires kernel 0.12) as built on this branch. What
> is still to come for kernel 0.12 is in [../planned.md](../planned.md).

## Operations

`ops/` holds the module's code as a WebAssembly component (`wasm32-wasip2`): the
logic in `ops/logic` with unit tests, a thin component in `ops/component`.
Operations are called with `POST /v1/modules/dms/ops/<name>` and a JSON object
of parameters; files are uploaded first and passed by their pickup ticket
(see [Files and tickets](#files-and-tickets)). The module interface is
`i3cm:module@0.8.0`. Each call is one order: if any step fails, nothing is written.
The caller's rights are checked first; what callers may not do themselves the
operations do as the carriers `system` (profile `keeper`) and `rooms` (profile
`roomMaker`).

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
once a later version brings it, and the room of a scan source (its documents
come with `source`; the module says so only to a caller who may create
documents in that room, anyone else gets the kernel's `rights.denied`). `title` defaults to the file name, else to `Document <date>`;
`documentDate` is `YYYY-MM-DD`; `concerns` lists up to 100 object ids, each of
which the caller must be able to read.

The document is created in the caller's identity, so the caller needs the
right to create documents in that room. With a source, the document is linked
to it and `lastImportAt` is set; imports into one source run one after the
other. `contentHash` is set from the content's SHA-256.

Duplicates are found by `contentHash`. A file already imported from the same
source is refused with `dms.duplicate` (the ticket stays valid). No error of
`import` names a content hash. Otherwise
the new document points to the original with `duplicateOf`: the oldest
document with that content that is not itself a duplicate. Ids of other
documents (`duplicateOf` in the result, `params.existing` in the error) are
reported only when the caller may read them.

### `render`

`{id, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?,
mdplain?, images?: [{ticket, mediaType, name, page?, caption?}]}` → `{id, tries}`

Stores a renderer's result for document `id`; `stage` and `outcome` take the
values of `mdStage` and `mdOutcome`. It writes the rendering record (in the
caller's identity; `tries` continues the count when the last attempt was of the
same family and starts at 1 otherwise; `toolVersion`, `note` and the figures of
an earlier attempt are cleared) and, for `ok`, the images in the document's
first room (the kernel lists them in all its rooms) and the texts `md` and
`mdplain`. The images are created by the module's carrier: linking an image to
its document as a part needs the right to write the document, which a renderer
does not have. `poor` may carry them too, but only at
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

`images` is a list of up to 500 `{ticket, mediaType, name, page?, caption?}`.
A name is a plain file name of at most 200 bytes: no leading dot, no
surrounding spaces, no control characters and none of
``/ \ ( ) [ ] < > " ' ` * : ? | # %``. Names must be unique within one call,
compared without regard to case. `md` links to an image as
`images/<name>/<name>`.

The renderer's order is bound to the version of the document read at the start,
so two renderers without a lock cannot both write: the second gets
`version.changed`. Then, with texts, the module's carrier deletes the images the
document still has from an earlier `md` (at most 500; more are refused with
`dms.too_many_images`), creates the new images and writes the texts; results
without texts leave the images. Whoever may call `render` on a document can
thereby have images created for it. `mdplain` is still required with `md` in
this version. A frozen document cannot be rendered in this version: the kernel
refuses the record with `object.frozen`, and no try is counted. The work lists
leave frozen documents out (`_frozen = false`); the same refusal holds for
`addParts`, `finishUnpack` and `setMdplain`.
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

`{id, parts: [{ticket, mediaType, path, size, filename?}], contentHash?, tool?, toolVersion?}`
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
(documents in the archive's first room, listed by the kernel in all its rooms,
with `title`, `archivePath` and `archiveId`, their content from the caller's
tickets, linked to the archive as `container`) and the counts of the tree on the outermost archive. Parts are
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
it directly below the module room `dms`, and answers the id of that room as
`room`. `parent` may be left out; given, it must be the id of the module room
(`dms.bad_parent`, 422 otherwise): rights act downwards, so the readers of a
source above another would read the documents of the one below. `readers` is
stored on the source but gives no right in this version: assign
`dms:sourceReader` at the source's room (see
[../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)). `readers` lists up to 50 ids of
accounts or groups the caller can read; name a group instead of many accounts.
A `location` with credentials (`user@host`, `scheme://user:password@host`) is
refused: credentials belong to the importer's configuration.

### `file`

`{id, room, from?}` → `{id, rooms}`

Places the document `id` in one more room (`room`), or, with `from`, moves it
from `from` to `room`. `rooms` lists the document's rooms afterwards. Checked
in this order, before anything is written:

1. The caller reads the document (else `object.not_found`); it is a
   `dms:Document` (`dms.not_a_document`).
2. The caller is a clerk in `room` and, with `from`, in `from`. The module asks
   `create@dms:Binder` at the room: at a room the kernel answers only
   `create@<type>`, and of the module's profiles only `clerk` may create
   binders (`create@dms:Document` would let importers through). A profile that
   may create documents but not binders therefore cannot use `file`. Both must
   be rooms (`dms.bad_params` otherwise); `from` must be a room of the
   document and differ from `room` (`dms.bad_params`). Otherwise
   `rights.denied`.
3. For a document that is not frozen, the caller must also be able to write
   it: placing an object in a room gives it every right that holds there, so a
   mere reader could otherwise take a document into a room where they write and
   delete. For a frozen document the room rights are enough.
4. Refused: a part of an archive (`dms.part_follows_whole`: parts lie where
   their whole lies), an object with a type of another module
   (`dms.foreign_type`: its module moves it), and as `room` or `from` the
   placeholder room `dms-nobody` or the room of a scan source
   (`dms.reserved_room`: documents come into a source's room only through
   `import` with `source`).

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

### Hook `onContent`

Runs after new content of a document (also of subtypes), on every way of
writing content, and keeps `contentHash` in step with it. On first content it
sets the hash. When the content was replaced, it also ends `md` and `mdplain`,
deletes the images, detaches the rendering record and ends the link
`duplicateOf`, so that the document falls into its renderer's filter again;
of an archive it also deletes its parts, at most 50 documents per order and
the innermost first (an archive inside goes only once it is empty), detaches the
unpacking record and ends its `unpackState`, so that the new archive is
unpacked again. Frozen parts are kept. Parts left over (`partsMore` or
`partsKept` in the hook's answer) end the hook without an error; the archive
then keeps, or gets, `unpackState` `started` and stays off the unpackers' list.
A clerk finds the leftovers by the query `archiveId = <archive id>`, deletes
them and ends `unpackState`; the archive is then unpacked again. Frozen
leftovers cannot be deleted; such an archive stays off the list in this
version. An archive `waiting` inside another keeps waiting. The carrier deletes
only documents bound to the archive by `container`; any other target stops the
hook with `dms.not_a_part`, nothing is written, and the new content is refused:
a clerk unlinks `container` at the named document or deletes it, then writes
the content again. All in the
order that wrote the content. A part the carrier may
not delete refuses the new content as a whole: a part under someone else's
lock, opened in an online office, or carrying a type of another module
(deleting needs the right for every type). Release it, or a clerk unlinks it
from the archive, then write the content again. The hook deletes the parts of
any document with new content; it deletes only documents whose `container` is
the archive (or, below it, a part of it), so a module that grants writing
documents without deleting them still cannot have unrelated documents deleted.
Documents without content, content for which the core reports no hash, mails
and hashes of other methods (another prefix than `sha256:`) are left alone;
for those the owning module also keeps the parts of an archive.
Needs a core that ends a text with `"content": null`.

### Hook `checkSourceLink`

Runs before a link at the end `source` of a document is made, from either
side, in the identity of the order. Tying a document to a source needs the
right to write the document (`write@dms:Document`), not only the source:
`import` links as the module's carrier, a `clerk` files documents. Refused
otherwise with `rights.denied`. Setting `source` does not move a document into
the source's room in this version.

## Errors

Errors are JSON objects with `error_id`, `description`, `params`, `hint` (the
next step) and `status` (the HTTP status).

| Error id | Status | Meaning |
|---|---|---|
| `dms.bad_params` | 400 | a parameter is missing or malformed; `params.param` names it; also the former parameter `upload` (now `ticket`) |
| `dms.render_ok_without_texts` | 400 | `render`: outcome `ok`, or `poor` with texts, without both `md` and `mdplain` |
| `dms.render_payload_without_ok` | 400 | `render`: texts or images with another outcome than `ok` or `poor` |
| `dms.md_inline_image` | 400 | `render`, `setMdplain`, `finishUnpack`: a text embeds an image as a `data:` URI |
| `dms.no_hash` | 400 | `import`: the core reported no hash for the content |
| `dms.order_result` | 400 | the core did not report a created object, the document's room, or the archive's version |
| `dms.unknown_operation` | 400 | the component has no operation of that name |
| `dms.image_name_taken` | 400 | `render`: two images of the call have the same name (`params.name`) |
| `dms.bad_source` | 404 | `import`: no scan source with its own room under this id |
| `dms.no_module_room` | 404 | the module room `dms` is missing in this tenant |
| `rights.denied` | 404 | `setMdplain`: the caller may neither record renderings for the document nor write it; hook `checkSourceLink`: linking a document to a scan source without the right to write the document; `file`: the caller is no clerk in `room` or `from`, or may not write a document that is not frozen |
| `dms.duplicate` | 409 | `import`: the file was already imported from this scan source (`params.existing`, if readable) |
| `dms.duplicate_part` | 409 | `addParts`: the archive has parts for some of the paths already (`params.existing`) |
| `dms.unpack_closed` | 409 | `addParts`, `finishUnpack`: the archive's attempt is closed (`ok`, `empty`, `skipped`); to unpack it again a clerk deletes its parts and its record and ends `unpackState` |
| `dms.outermost_in_progress` | 409 | `addParts`: the outermost archive of the tree is still being unpacked |
| `dms.container_in_progress` | 409 | `addParts`: an archive between this one and the outermost is not finished |
| `dms.archive_waiting` | 409 | `addParts`, `finishUnpack`: the archive waits for the archive it is a part of (abandoned: a clerk finishes that one or ends `unpackState`) |
| `dms.content_changed` | 409 | `addParts`, `finishUnpack`: the archive has other content than `contentHash` names |
| `dms.md_present` | 409 | `render`: the document has `md` already |
| `dms.mdplain_present` | 409 | `setMdplain`: the document has `mdplain` already |
| `dms.reserved_room` | 409 | `file`: `room` or `from` is `dms-nobody` or the room of a scan source; `import`: `room` is `dms-nobody` or the room of a scan source |
| `dms.part_follows_whole` | 409 | `file`: the document is a part of an archive; file the archive |
| `dms.foreign_type` | 409 | `file`: the object has a type of another module, which moves it |
| `dms.not_a_document` | 409 | `file`: the object is not a document |
| `dms.not_a_part` | 409 | hook `onContent`: a document to delete is not bound to the archive; nothing is written and the new content is refused. A clerk unlinks `container` at the named document (`params.id`) or deletes it, then writes the content again |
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
| `dms.container_chain` | 422 | `addParts`: the chain of archives is deeper than 16 or runs in a circle; hook `onContent`: the parts of an archive nest deeper than 32 or in a circle |
| `dms.bad_parent` | 422 | `createScanSource`: `parent` is not the module room |
| `dms.unpack_outcome` | 422 | `finishUnpack`: `empty` for an archive with parts |
| `dms.unpack_payload` | 422 | `finishUnpack`: a table of contents with another outcome than `ok` or `skipped` |

Errors of the core (missing rights, a held lock, an object not found) are
passed through with their own id and status, among them `ticket.invalid`
(409), `placement.owned`, `object.last_room`, `room.unknown`, `lock.held` and
`object.frozen`.
