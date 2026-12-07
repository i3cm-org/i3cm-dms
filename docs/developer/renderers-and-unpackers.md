# Writing a renderer or an unpacker

> Describes module 0.5.0-alpha.1 (unreleased, requires kernel 0.12) as built on this branch. What
> is still to come for kernel 0.12 is in [../planned.md](../planned.md); there, for example, the work lists
> select records instead of documents.

The module does not read file contents itself. External agents do that work; they are not part
of this repository, and any agent with the right profile can take the role: **renderers** turn
content into Markdown (`md`), **unpackers** take the files out of archives. They work from lists
the module publishes as named filters and store their results through the module's operations.
This page shows the loop; the exact parameters and errors are in [operations.md](operations.md),
the filters in [types.md](types.md#named-filters).

## Rights

| Agent | Profile | What it can do |
|---|---|---|
| renderer | `dms:renderer` | read documents and images in every room, record rendering attempts; results only through `render`, which also creates the images as the module's carrier |
| unpacker | `dms:unpacker` | read documents in every room, record unpacking attempts; parts only through `addParts` and `finishUnpack` |

Neither profile can change a document's attributes, content or texts directly.

## Renderer loop

1. **Pick a list.** One list per tool family: `needsMdTextLayer`, `needsMdOcr`, `needsMdDocling`,
   `needsMdConvert`, `needsMdText`. An OCR renderer that runs without a text layer renderer uses
   `needsMdOcrFirst`.
2. **Lock a few documents** by the filter (the lists leave frozen documents out; if a document
   read with `frozen: true` comes your way anyway, skip it and release the lock: `render` would
   fail with `object.frozen`), for example
   `POST /v1/locks {"filter": "@dms:needsMdOcr", "limit": 5}`. A lock takes a document with all its
   parts.
3. **Read the content** (`GET /v1/objects/{id}/content`) and render it.
4. **Upload images** (`POST /v1/upload-tokens`, then each image to the upload URL; see
   [Files and tickets](operations.md#files-and-tickets)) and keep their pickup tickets (`tk_…`). Name each image as `md` links it:
   `images/<name>/<name>`. Never embed images as `data:` URIs.
5. **Store the result** with `POST /v1/modules/dms/ops/render`, the lock in the header `I3cm-Lock`:
   `stage` (the tool family), `outcome` (`ok`, `poor`, `empty`, `skipped`, `failed`), tool name and
   version, figures, and with `ok` the texts `md` and `mdplain` and the images, each with its
   `ticket` (`upload` is refused). If the call fails, the tickets stay valid; send them again.
   `mdplain` is still required with `md` in this version (and taken by `finishUnpack`).
6. **Release the lock.** `render` does not release it. Release it yourself
   (`POST /v1/locks/{id}/release` or `DELETE /v1/locks/{id}`), or send `I3cm-Lock-Release: true`
   with the call. An unreleased lock expires after the kernel's lock time. A failed attempt stays in
   the list until the same family failed three times.

**The ladder for PDFs.** A PDF goes to the text layer first. If the text layer is judged `poor` or
`empty`, it goes to OCR. If OCR judges it `poor` or `empty`, it goes to docling. Report `poor`
without texts on a stage another stage follows; the next stage needs the document without `md`. With 0.5, docling also runs after a successful text layer or OCR and replaces `md` (see [../planned.md](../planned.md#texts)).

**Conflicts.** The order of `render` is bound to the version of the document read at its start.
While another agent holds the lock, a call gets `lock.held`. A second renderer without a lock gets
`version.changed` if the first wrote in between, and `dms.md_present` if it reads the document
after the first has written. In every case nothing is written.

## Unpacker loop

1. **Lock archives** from `needsUnpack` (ZIP, tar, gzip); frozen archives are left out
   (`addParts` and `finishUnpack` would fail with `object.frozen`). A lock takes an archive with all its
   parts. Refresh it (`POST /v1/locks/{id}/refresh`) during a long run of `addParts`.
2. **Take the files out** and upload each one; keep its pickup ticket.
3. **Store them in groups** of up to 50 with `addParts` (path, media type, size, `ticket`),
   with `contentHash` of the archive as read. It is optional, but without it a changed archive is
   not detected. Paths already stored are refused with `dms.duplicate_part` and listed: leave them
   out and send the rest again. If the archive waits for an outer archive
   (`dms.archive_waiting`, `dms.outermost_in_progress`, `dms.container_in_progress`), release the
   lock without a report: the archive comes back to the list when the outer one is finished.
4. **Close the attempt** with `finishUnpack`: `ok`, `empty`, `skipped` (with a reason such as
   `archive.encrypted` or `archive.limit`) or `failed`. With `ok` or `skipped` it may carry a table
   of contents as `md`. Release the lock as for renderers.
5. Parts are documents like any other and appear in the renderers' lists. An archive inside an
   archive waits (`unpackState` `waiting`) until the outer one is closed, then joins the list.

**Limits.** The tree of an outermost archive holds at most 10,000 parts and 4 GiB. Beyond that,
close the archive with `skipped` and the note `archive.limit`. The sizes are the unpacker's word,
so give the profile to trusted agents only.

## What the module does after you

- New content of a document ends its `md` and `mdplain`, deletes its images and its rendering
  record, and for an archive deletes up to 50 of its parts per order: the document comes back into
  its list. If parts are left over (or frozen parts kept), the archive stays `started` and off the
  unpackers' list until a clerk has deleted them and ended `unpackState`.
- A document that has `md` is refused by `render` (`dms.md_present`). To render it again, a clerk
  ends `md` and `mdplain` and removes the rendering record.
