# Writing a renderer or an unpacker

> Describes module 0.5.4 (requires kernel 0.12.4 or later). What
> is still to come for kernel 0.12 is in [../planned.md](../planned.md).

The module does not read file contents itself. External agents do that work; they are not part
of this repository, and any agent with the right profile can take the role: **renderers** turn
content into Markdown (`md`), **unpackers** take the files out of archives. They work from lists
the module publishes as named filters and store their results through the module's operations.
This page shows the loop; the exact parameters and errors are in [operations.md](operations.md),
the filters and records in [types.md](types.md#records).

## The work item is a record

Each document a renderer can handle has a **rendering record** (`dms:RenderRecord`), each archive
an **unpacking record** (`dms:UnpackRecord`): objects of their own in the work room `dms-work`,
created by the module with the content. The work lists select records, and an agent locks
records, not documents. A record names its document in `documentId` (and at the end `document`);
the operations take the id of the **document**.

**Coming from 0.5.0-alpha.1.** Documents stored under 0.5.0-alpha.1 that have no `md` have no
record yet and are in no list. They join the lists when they get new content, or when a clerk
calls `retry` for them; until then `render` refuses them with `dms.not_renderable`.

## Rights

| Agent | Profile | What it can do |
|---|---|---|
| renderer | `dms:renderer` | read documents and images in every room; read and write rendering records; `derive` on documents |
| unpacker | `dms:unpacker` | read documents in every room; read and write unpacking records; `derive` on documents |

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

1. **Lock records** from `needsUnpack` (ZIP, tar, gzip, 7z). Refresh the lock
   (`POST /v1/locks/{id}/refresh`) during a long run of `addParts`.
2. **Read the archive** named in `documentId`; keep `content.sha256` and whether it is `frozen`.
3. **A frozen archive** is unpacked like any other: its files become loose parts (objects of
   their own in the rooms of the archive, see
   [Loose images and parts](operations.md#loose-images-and-parts)); nothing changes for you.
   `addParts` with an empty `parts` list is `dms.bad_params` at every archive, and neither
   `addParts` nor `finishUnpack` answers `done: "frozen_archive"` any more (versions 0.5.0-alpha.2
   to alpha.4 closed frozen archives that way; a clerk puts them back into the list with
   `retry`).
4. **Take the files out** and upload each one; keep its pickup ticket.
5. **Store them in groups** of up to 50 with `addParts` (path, media type, size, `ticket`), with
   `contentHash` of the archive as read. It is optional, but without it a changed archive is not
   detected. Paths already stored are refused with `dms.duplicate_part` and listed: leave them out
   and send the rest again. If the archive waits for an outer archive (`dms.archive_waiting`,
   `dms.outermost_in_progress`, `dms.container_in_progress`), release the lock without a report:
   the archive comes back to the list when the outer one is finished.
   `{id, done: "no_content"}` (from `addParts` or `finishUnpack`): the archive's content was
   removed; its unpacking records are deleted (never a rendering record), nothing of the call is
   stored. Release the lock and take the next record; new content brings the archive back with a
   new record. If the same content comes back, the parts stored before the removal stay: you get
   `dms.duplicate_part` for them and leave them out, and a clerk can clear them with `retry`
   (`what: "unpack"`).
6. **Close the attempt** with `finishUnpack`: `ok`, `empty`, `skipped` (with a reason such as
   `archive.encrypted` or `archive.limit`) or `failed`. With `ok` or `skipped` it may carry a table
   of contents as `md` (no `mdplain`). Release the lock as for renderers.
7. Parts are documents like any other and appear in the renderers' lists. An archive inside an
   archive gets its own record with `waiting` until the outer one is closed, then joins the list.

**`dms.too_many_images`.** `render` refuses a document with more than 500 images of an earlier
`md` to delete (frozen ones do not count), and counts no try: the record stays in its list.
Release the lock without a report and skip the document; a clerk clears its images with `retry`,
and it comes back to the list.

**`dms.unpack_stale`.** `addParts` and `finishUnpack` refuse a record marked `stale`: parts of the
archive's earlier content are still to be cleared. Release the lock without a report; a clerk
clears the archive with `retry`, and it comes back to the list.

**Counts and limits.** The record of the archive counts its own parts (`unpackParts`,
`unpackBytes`). The counts of the whole tree (`unpackTreeParts`, `unpackTreeBytes`) stand only at
the record of the **outermost** archive; an archive inside adds to them there. The tree of an
outermost archive holds at most 10,000 parts and 4 GiB. Beyond that, close the archive with
`skipped` and the note `archive.limit`. The sizes are the unpacker's word, so give the profile to
trusted agents only.

## What the module does after you

- When `md` is written (by you, or any other way), the module cuts `mdplain` and sets `hasMd` at
  the record; when `md` is ended, the record is reset and the document comes back into its list.
- New content of a document ends its `md` and `mdplain`, deletes its images and resets its record:
  the document comes back into its list. For an archive the module deletes up to 50 of its parts
  per order; if parts are left over (or frozen parts kept), the record is marked `stale` and stays
  off the list until a clerk has cleared it with `retry`.
- Deleting a document deletes its records and its loose images and parts. It fails with `lock.held` while you hold the lock on
  one of them, also when the document goes as a part of its archive or as an attachment of its
  mail: release locks you do not need.
- To render or unpack a document again, a clerk calls `retry`.
