# Writing a renderer or an unpacker

> Describes module 0.5.4 (requires kernel 0.12.4 or later); not every later change is worked
> in (some are marked "since" with their version); all are listed in [../../CHANGELOG.md](../../CHANGELOG.md). The current version is
> 0.8.0-alpha.2 (requires kernel 0.13.0-beta.5 or later); where this page and its code differ, the
> code decides. The plan for 0.5 and 0.6 (historical) is in [../planned.md](../planned.md).

The module does not read file contents itself. External agents do that work; they are not part
of this repository, and any agent with the right profile can take the role: **renderers** turn
content into Markdown (`md`), **unpackers** take the files out of archives. They work from lists
the module publishes as named filters and store their results through the module's operations.
This page shows the loop; the exact parameters and errors are in [operations.md](operations.md),
the filters and records in [types.md](types.md#records).

## The work item is a record

Each document a renderer can handle has a **rendering record** (`dms:RenderRecord`), an object
of its own in the work room `dms-work`, created by the module with the content. (Archives had an
unpacking record, `dms:UnpackRecord`, before 0.7.0; since then an unpacker locks the archive
itself, see [Unpacker loop](#unpacker-loop).) The work lists select records, and an agent locks
records, not documents. A record names its document in `documentId` (and at the end `document`);
the operations take the id of the **document**.

**Coming from 0.5.0-alpha.1.** Documents stored under 0.5.0-alpha.1 that have no `md` have no
record yet and are in no list. They join the lists when they get new content, or when a clerk
calls `retry` for them; until then `render` refuses them with `dms.not_renderable`.

## Rights

| Agent | Profile | What it can do |
|---|---|---|
| renderer | `dms:renderer` | read documents and images in every room; read and write rendering records; `derive` on documents |
| unpacker | `dms:unpacker` | read documents in every room; read and write the work type `dms:UnpackPending` (since 0.7.0; before: unpacking records); read `dms:UnpackLog`; `derive` on documents |

`derive` is the kernel's right to write the derived texts of a document (`md` and `mdplain`), also
when the document is frozen. Neither profile can change a document's attributes, content or other
texts, create documents or images, or delete anything.

**What an agent may and should do.** Store results only through `render`, `addParts` and
`finishUnpack`: they check the result, count the tries, create images and parts as the module's
carrier and keep the record in step. With `derive` an agent could also write `md` directly through
the kernel; the module then cuts `mdplain` and marks the record, but nothing checks the text and
no try is counted, so do not. Lock records, not documents. Write a record only through the
operations; a record written by hand is reset by the next `retry` or new content.

## Renderer loop

1. **Pick a list.** One list per tool family: `needsMdTextLayer`, `needsMdDocling`,
   `needsMdConvert`, `needsMdText`. There is no OCR list: docling renders every PDF and image and
   does its own OCR. A docling renderer also takes the two lists of
   [docling after an earlier stage](#docling-after-an-earlier-stage).
   To learn when work comes, follow the events of the list's event list and of
   `contentPendingEvents` (since 0.7.0-alpha.20; the work lists themselves carry no events, as they
   read the document's mark over a reference), then lock by the work list; ask the work list in
   pauses as well. See the [drone contract](../drones/contract.md#taking-work).
2. **Lock a few records** by the filter, for example
   `POST /v1/locks {"filter": "@dms:needsMdDocling", "limit": 5}`. Frozen documents are in the lists
   like any other: do not skip them. The answer names the locked **records**, and each record
   names its document:

   ```text
   POST /v1/locks {"filter": "@dms:needsMdDocling", "limit": 5}
     → {"lock": "lk_…", "mode": …, "objects": ["<record id>", …], "expires": …}
   GET /v1/objects/<record id>
     → the attribute documentId of the part dms:RenderRecord: "<document id>"
   ```
3. **Read the document** named in the record's `documentId` (`GET /v1/objects/{id}`) and keep
   `content.sha256` of the object view: you send it back as `contentHash` (`sha256:<hex>`). Read
   the content (`GET /v1/objects/{id}/content`) and render it.
4. **Upload images** (`POST /v1/upload-tokens`, then each image to the upload URL; see
   [Files and tickets](operations.md#files-and-tickets)) and keep their pickup tickets (`tk_…`).
   Name each image as `md` links it: `images/<name>/<name>`; give `page` and `caption` when the
   tool reports them. Never embed images as `data:` URIs, and do not send the original of a
   document that is itself an image as an entry of `images`. **For a frozen document send images
   as for any other**: the module stores them as loose images (objects of their own in the rooms
   of the document, see [Loose images and parts](operations.md#loose-images-and-parts)) and
   rewrites the image links of your `md` to `loose-images/<name>/<name>`; write `md` with
   `images/<name>/<name>` as always. Only inline image links `![alt](images/<name>/<name>)` with
   a name of the call are rewritten (also with `<…>` around the target or a title after it, and
   also inside code blocks); reference links (`![alt][ref]` with `[ref]: …`), HTML `<img>` and
   plain links stay as written, so use inline image links. Versions 0.5.0-alpha.2 to alpha.4 stored no images there and
   answered `imagesOmitted`; that answer is gone. When `md` is replaced, the images of the earlier
   `md` are deleted (at a frozen document its loose images); a frozen one among them is kept, and
   the answer counts it in `imagesKept`.
5. **Store the result** with `POST /v1/modules/dms/ops/render`, the lock in the header `I3cm-Lock`:
   the document's `id`, `contentHash`, `stage` (the tool family), `outcome` (`ok`, `poor`, `empty`,
   `skipped`, `failed`), tool name and version, figures, and with `ok` (or `poor`, below) the text
   `md` and the images, each with its `ticket`. The stage `ocr` of earlier versions is refused with
   `dms.bad_stage`. Do not send `mdplain`: the module cuts it from `md` and refuses
   the parameter. If the call fails, the tickets stay valid; send them again.
6. **Read the answer.** `{id, tries}` stored the result. `{id, done: …}` stored nothing because
   the matter was settled (`document_gone`: the document was deleted and its record with it;
   since 0.7.0-alpha.10 a deleted document whose record is gone too answers `object.not_found`
   (404), read it the same;
   `md_present`: the document has `md` already, the record was corrected; `no_content`: the
   document's content was removed, its record deleted); take the next record.
7. **Release the lock.** `render` does not release it. Release it yourself
   (`POST /v1/locks/{id}/release` or `DELETE /v1/locks/{id}`), or send `I3cm-Lock-Release: true`
   with the call. An unreleased lock expires after the kernel's lock time. A failed attempt stays in
   the list until the same family failed three times.

**Every PDF and every image goes to docling.** docling renders them and does its own OCR; there
is no OCR stage.

- **PDFs.** A PDF goes to its text layer first (family `text`, `needsMdTextLayer`). **Run a
  text-layer renderer:** a fresh PDF reaches docling only through its text layer, so without one
  no PDF is ever rendered. The text layer
  gives only a provisional text, whatever its outcome: report `ok` or `poor` with the `md` you
  found, and the module stores it so that the document can be found at once. docling always comes
  afterwards: a PDF with a provisional `md` through `needsMdDoclingAfter` (below), a PDF whose
  text layer left no `md` (`poor` without `md`, `empty`, `skipped`, or the third failure) through
  `needsMdDocling`. A failure below three tries brings the PDF back to the text layer.
- **Images** (TIFF, JPEG, PNG, WebP, BMP, GIF) go to docling at once, through `needsMdDocling`.
  docling is their only and last stage.
- **docling is the last stage** of every PDF and image: `poor` with `md` is stored as the text (a
  weak text beats none), and if a provisional text is there already, it stays unless docling
  delivers `ok` (below). **Report `poor` at the last stage always with its `md`;** without any
  text report `empty`. The module books a `poor` without `md` at the last stage of a media type as
  `empty` and adds `poor without md` to `mdNote`; such a record is in no list.
- **Records of earlier versions** that name the former stage `ocr` stay readable: without `md`
  they are in `needsMdDocling` whatever their outcome (also after three failures), with `md`
  (`ok` or `poor`) in `needsMdDoclingAfter`. A clerk's `retry` resets them, and the document then
  runs like a new one.

Only the lists keep this order; `render` does not check it. Do not send the image itself as an
entry of `images`.

## docling after an earlier stage

The text layer gives a PDF its first, provisional text quickly. docling then renders the PDF once
more and replaces `md` when it succeeds; the same holds for PDFs and images whose `md` came from
OCR under an earlier version. Two lists hold this work, both on
`dms:RenderRecord` and both with records whose document already has `md`:

| List | Holds |
|---|---|
| `needsMdDoclingAfter` | **current work:** PDFs with `md` from their text layer (judged `ok` or `poor`), and PDFs and images with `md` from OCR of an earlier version judged `ok` or `poor` |
| `needsMdDoclingBacklog` | **backlog:** records marked `doclingBacklog` (documents that already had `md` when the tenant was upgraded), whatever their stage |

Both hold a record until docling has tried it (`doclingOutcome`), or until docling failed three
times (`doclingTries`). No record is in both lists.

**The rule for a docling renderer:** lock from `needsMdDoclingBacklog` only while
`needsMdDoclingAfter` is empty. Check the current list before each lock of backlog records, so new
documents always come first and the backlog runs in every idle time. The module does not limit an
amount per time; limit the load through the number of documents you render at once. The lists also
include frozen documents (`derive`); send their images as for any other, as above.

**The call** is `render` with `stage: "docling"`, as on the ladder, with `contentHash`:

- `ok` with `md` (and images): replaces `md`, `mdplain` follows, the images of the earlier stage
  are deleted and yours created (at a frozen document as loose images). The record says `mdStage = docling`,
  `mdOutcome = ok`, `doclingOutcome = ok`, and `doclingNote` is emptied.
- `skipped`, `poor`, `empty`, `failed`: `md` stays, and so do `mdStage` and `mdOutcome`. The record
  keeps only `doclingOutcome`, `doclingTries` and `doclingNote` (`<tool> <toolVersion>: <note>` of
  this try; the earlier stage keeps `mdTool` and `mdNote`). These outcomes carry no `md` and no
  images, also `poor`: such a call gets `dms.render_payload_without_ok` and stores nothing. `failed`
  brings the record back until the third try.
- The answer's `tries` counts the tries of docling after an earlier stage (`doclingTries`).
- A record no longer in either list (another renderer was faster, the third failure, a stage
  docling does not follow) gives the error `dms.md_present` (409), and nothing is written. Release
  the lock and take the next record. Only a record that said `hasMd = false` while the document
  had `md` answers `done: "md_present"`.

Starting again empties the docling fields and the backlog mark (`retry`, new content, `md`
ended): the document then runs like a new one.

**Conflicts.** The order of `render` is bound to the version of the record read at its start. While
another agent holds the record's lock, a call gets `lock.held`. A second renderer without a lock
gets `version.changed` if the first wrote in between, and `dms.md_present` if it reads the document
after the first has written. `dms.md_present` is an error only while the record agrees that `md` is
there; when `md` came another way and the record did not know it yet, the answer is `done:
"md_present"` with success. On `version.changed` someone wrote the record since you read it (new
content, a `retry`, another renderer): release the lock and store nothing; if the document still
needs work, its record comes back in the list. Other content than `contentHash` names gives
`dms.content_changed`: release the lock, the new content comes back in the list (by the
document's mark `contentPending`, since 0.6.0-alpha.5; the next call with the current content
resets the record with its result). While someone else
holds a lock on the **document** itself (a clerk editing it), the module's writes fail with
`lock.held`; release the record's lock and try again later. In every error case nothing is written.

## Unpacker loop

Since 0.7.0 (kernel 0.13.0 or later) the work item of an unpacker is the **archive itself**: it
carries the work type `dms:UnpackPending` until it is unpacked. The full rules are in the drone
contract, [section 9](../drones/contract.md#9-unpacking-since-070); an unpacker written for an
earlier version (`needsUnpack`, records) does not work against 0.7.0.

1. **Lock archives** from the filter `unpack` (ZIP, tar, gzip, 7z):
   `POST /v1/locks {"filter": "@dms:unpack", "limit": 5}`. The answer names the archives. Refresh
   the lock (`POST /v1/locks/{id}/refresh`) during a long run of `addParts`.
2. **Read the archive**; keep `sha256:` and the `sha256` of its `dms:UnpackPending` as
   `contentHash` (it equals the content's hash).
3. **Check the whole package first**, before anything is stored: that it opens (not encrypted, a
   method you know, not damaged) and stays within your limits and the operator's (files, bytes,
   depth). Report every such error as a final failure (step 6) now: after the first `addParts`
   the parts are stored, and module operations cannot run in one transaction yet.
   **Then take the files out** and upload each one; keep its pickup ticket. A file you may have stored
   before (an archive unpacked again after new content) can be asked for first: an entry without
   `ticket`, with `sha256`, answers `kept` or `needsUpload`.
4. **Store them in groups** of up to 50 with `addParts` (path, media type, size, `ticket`), with
   `contentHash` (required). Each part gets `archiveSha256`, the archive's hash. Parts of earlier
   content with the same bytes are kept, with other bytes replaced. Paths of the current content
   stored already are refused with `dms.duplicate_part` and listed: leave them out and send the
   rest again. An archive among the files gets its own work type at once and joins the list.
5. **Close** with `finishUnpack`: `ok` (with the table of contents as `md`) or `empty`. The module
   deletes the parts of earlier content (an answer with `partsMore: true` asks for the same call
   again), writes `dms:UnpackLog` (with your `notes`, such as `link.skipped`) and detaches the work
   type. Release the lock.
6. **A failed attempt** is reported to the kernel, not to the module:
   `POST /v1/objects/{id}/fail {"type": "dms:UnpackPending", "message": "…"}`, with `"final": true`
   when the archive cannot be read (encrypted, damaged, beyond your limits). The kernel counts the
   attempts (three) and offers the archive again after its waiting time; after the last one, or a
   final report, it attaches `dms:UnpackPendingFailure` and the archive leaves the list until the
   failure is resolved in the kernel's failure list. After your first `addParts` report only
   transient failures (no `final`); on the next attempt ask for the files first (entries without
   `ticket`) and upload only those answered `needsUpload`. A discard in the failure list leaves
   the archive with `dms:UnpackLog` noted `discarded`; the parts of the failed attempt stay until a
   clerk's `retry`. `dms.too_deep` is a final failure; it should not occur since 0.7.0-alpha.3
   (see nesting below).
7. `{id, done: "no_content"}` or `{id, done: "document_gone"}`: release the lock and take the
   next archive. Since 0.7.0-alpha.10 a deleted archive answers `object.not_found` (404) instead
   of `done: "document_gone"`: read it the same. `dms.content_changed`: the archive got new content; release the lock, it comes
   back with the new hash.

**Nesting.** The kernel nests parts at most four levels below the outermost archive. The files of
an archive at the fourth level (counted along `container` up to the first `containerOf` or the
outermost archive) are stored as loose parts (`containerOf` the archive they came from), in the
rooms of the outermost archive; a loose part that is an archive is a whole of its own, and its files
are parts again. The calls stay the same. A part whose content is that of the archive or of an
archive above it gets no work type but a log of its content with the note `archive.recursive`
(an archive that contains itself is not unpacked again), and `finishUnpack` of the outer archive
notes it as `archive.recursive` with its path. An archive whose chain of archives above runs in a
circle contains itself as well: it gets the same log, and work armed otherwise is refused with
`dms.container_chain` (final, `params.note: "archive.recursive"`). When the archive above such a
part gets new content and the part is kept, the log is judged again: no longer recursive, it is
detached and the part gets its work. Since 0.7.0-alpha.7 `finishUnpack` of the outer archive also
notes each part with the log `archive.recursive` from a circle as `archive.recursive`, and each
part with the log `archive.nesting_limit` as `archive.nesting_limit`, each with its path.

**Limits.** The module sets none of its own on the parts of an archive or a tree of archives; the
kernel's limits of an order apply. The depth of nesting has one technical limit: an archive with 32
archives above it gets no work type but a log of its content with the note `archive.nesting_limit`
(since 0.7.0-alpha.7); work armed otherwise is refused with `dms.nesting_limit` (final). It comes from replacing and deleting
parts (the walk that deletes them follows at most 32 levels; each loose part on the way costs the
kernel a round of hooks when the outermost archive is deleted), not from the business. Keep your own limits (parts, bytes, depth) and report an archive
beyond them as a final failure. The sizes are your word, so give the profile to trusted agents
only.

**Frozen archives** are not unpacked since 0.7.0. Loose parts that earlier versions created at
frozen archives stay.

**`dms.too_many_images`.** `render` refuses a document with more than 500 images of an earlier
`md` to delete (frozen ones do not count), and counts no try: the record stays in its list.
Release the lock without a report and skip the document; a clerk clears its images with `retry`,
and it comes back to the list.

## What the module does after you

- When `md` is written (by you, or any other way), the module cuts `mdplain` and sets `hasMd` at
  the record; when `md` is ended, the record is reset and the document comes back into its list.
- New content of a document ends its `md` and `mdplain`, deletes its images and resets its record:
  the document comes back into its list. An archive gets `dms:UnpackPending` for the new content;
  its parts stay until the next unpacking keeps the unchanged ones and deletes the others.
- Deleting a document deletes its records and its loose images and parts (the work type and the
  log of an archive go with it). It fails with `lock.held` while you hold the lock on
  one of them, also when the document goes as a part of its archive or as an attachment of its
  mail: release locks you do not need.
- To render or unpack a document again, a clerk calls `retry`.
