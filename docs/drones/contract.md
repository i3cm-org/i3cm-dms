# Drone contract of `dms`

> **Status: Draft.** This page is a proposal for review. It describes module 0.8.0-alpha.7, a
> pre-release on kernel 0.13.0-beta.6 or later; nothing here changes the module's behaviour.
> Until it is accepted, the operations reference
> ([../developer/operations.md](../developer/operations.md)) remains the authority, and where the
> two differ, the code of 0.8.0-alpha.7 decides.

This contract says what a drone of the module `dms` sends and how it reads each answer. A drone
finds the gaps in the named work lists of `dms`, does the work itself (rendering, unpacking) and
writes the results back through the operations of this page. How to write one is explained in
[../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md).

Clients that bring items in (ingesters) and admin clients have a contract of their own, the
client contract ([../clients/contract.md](../clients/contract.md)). An ingester never needs this
page.

## 1. Scope and versioning

This contract has the same version, call shape, answers and preflight as the client contract
([section 1](../clients/contract.md#1-scope-and-versioning)): contract version **0.8.0-alpha.2**, kernel
0.13.0-beta.5 or later, `POST /v1/modules/dms/ops/<operation>`, errors in the kernel's error envelope.
What may change within 0.x is the same as well, with one addition for drones:

- **Unknown answers.** An unknown `done` value is read as `done`: nothing stored, release the
  lock.

The rules that both contracts share are stated once, in the client contract, and hold here
unchanged:

- idempotency, one call as one order, the 10 s limit, the content hash and uploads
  ([3.1](../clients/contract.md#31-common-rules));
- the classes and attempts and the common errors
  ([3.2](../clients/contract.md#32-classes-and-attempts)); for drone operations the class `done`
  also means: release the lock and take the next record;
- the skip reasons that drone operations share with client operations
  ([section 5](../clients/contract.md#5-skip-reasons-of-dms)).

Where drone operations read an answer otherwise than that, this page says so as an **adapter
override** (section [6](#6-locks-and-versions-in-drone-operations)).

## 2. Profiles

Profiles are assigned by a tenant administrator
([../tenant-admin/README.md](../tenant-admin/README.md)); rights act in the room named and every
room below it.

| Profile | Use | Rights in plain words |
|---|---|---|
| `dms:renderer` | drone | read documents and images everywhere, `derive` on documents (write their derived texts), read and write rendering records in the work room |
| `dms:readsEInvoices` | drone | since 0.8.0: the profile of the seat `einvoiceProcessor` of a channel's room (accounts only; up to 0.8.0-alpha.4 named `einvoice`). Seated at the room of each channel the drone is to read by whoever may grant at that room (a tenant administrator), or assigned directly at a room with that room given: at the module room `dms` it reads every channel `dms` made (not adopted channels, whose rooms lie elsewhere). Its rights name no room, so an assignment without a room given acts nowhere and reads nothing: an assignment at the root room made by `POST /v1/assignments` (with or without the root's id as `room`) and the profiles given with `POST /v1/drones` are such assignments (the kernel treats them as "each right at the room the profile names"). Give an e-invoice drone the seat, or a direct assignment at the module room or a channel's room, after creating it. Reads documents, reads and writes the work type `dms:EInvoicePending` (lock it, report failures to the kernel), reads `dms:EInvoiceLog`; writes no document (section 10). The invoice data goes into another module with the rights the drone has there. Replaces `dms:einvoiceReader`. |
| `dms:einvoiceReader` | drone | **deprecated since 0.8.0, do not assign**: replaced by `dms:readsEInvoices`; existing assignments keep their rights until they are converted. Since 0.8.0-alpha.5 the update converts each assignment made by a person (one room, no mask): at a channel's room the account takes the seat `einvoiceProcessor`, elsewhere it gets `dms:readsEInvoices` at the same room; this version still declares it, deprecated. Since 0.7.0-alpha.15: read documents, read and write the work type `dms:EInvoicePending` (lock it, report failures to the kernel), read `dms:EInvoiceLog`; writes no document (section 10). Declared at the empty placeholder room `dms-nobody`: it read only where it was assigned at a room with the room given, a channel's room or the module room; an assignment at the root room through `POST /v1/assignments` (with or without the root's id) acts at `dms-nobody` and reads nothing. The invoice data goes into another module with the rights the drone has there. |
| `dms:unpacker` | drone | read documents everywhere, `derive` on documents; since 0.7.0 read and write the work type `dms:UnpackPending` (lock it, report failures to the kernel) and read `dms:UnpackLog` (before 0.7.0: read and write unpacking records in the work room). Places as many parts as an archive holds: give it to trusted agents only. |

## 3. Feature set drone

| Feature | Operations | Kernel parts used |
|---|---|---|
| **drone** | `render`, `addParts`, `finishUnpack`, `finishEInvoice` (section 10) | named filters, locks (`POST /v1/locks`, `I3cm-Lock`), upload tickets |

The feature **drone** is used by drones only. Its skip reasons describe the drone's own work list,
not the state of a stored item. Storing never waits for a drone: a client that stores documents is
done as soon as `dms` has accepted them
([3.0](../clients/contract.md#30-storing-never-waits)). The one exception: new content of an archive
waits for an unpacker's lock on it (9.5).

## 4. Operations

> Before 0.7.0 only for unpacking: what this section says about `needsUnpack`, unpacking records,
> `addParts`, `finishUnpack` and their errors describes `dms` before 0.7.0-alpha.1. From 0.7.0-alpha.1
> on, [section 9](#9-unpacking-since-070) applies to unpacking; rendering is unchanged.

These are the calls that drones make to `dms`: a drone finds the gaps in the named work lists,
does the work itself (rendering, unpacking) and writes the results back through these operations.
The feature is named after the drone that makes the calls; it is not a worker in the kernel's sense
(a called function: task in, result out).

Each table lists the outcomes particular to the operation; the common ones of the client contract
([3.2](../clients/contract.md#32-classes-and-attempts)) apply as well. Request and answer fields
marked `?` are optional. The operations reference gives every check in detail.

### Taking work

1. **Lock records** of a named filter, a few at a time:
   `POST /v1/locks {"filter": "@dms:<list>", "limit": 5}`. The answer names **records**
   (`dms:RenderRecord`, `dms:UnpackRecord`), not documents.
2. **Read each record** (`GET /v1/objects/<record id>`); its attribute `documentId` names the
   document. Read the document and keep `sha256:` followed by its `content.sha256` as the
   `contentHash` of the call.
3. **Call the operation with the document's id**, never the record's, and present the lock
   (`I3cm-Lock: lk_…`).
4. **Release the lock** after the answer (explicitly, or `I3cm-Lock-Release: true` with the call).
   Refresh it during long work (`POST /v1/locks/{id}/refresh`).

| List | Record | `stage` to send |
|---|---|---|
| `needsMdTextLayer` | rendering | `text` (the text layer of a PDF) |
| `needsMdDocling` | rendering | `docling` |
| `needsMdConvert` | rendering | `convert` |
| `needsMdText` | rendering | `text` |
| `needsMdDoclingAfter` | rendering | `docling` (current work: replaces a provisional text) |
| `needsMdDoclingBacklog` | rendering | `docling`; lock from it only while `needsMdDoclingAfter` is empty |
| `needsMd` | rendering | the family that handles the media type (all families in one list) |
| `needsUnpack` | unpacking | — (`addParts`, then `finishUnpack`); before 0.7.0 only: since 0.7.0 the list is `unpack`, on the archives themselves ([section 9](#9-unpacking-since-070)) |

A record leaves its list when a call stores a result, and comes back when the document gets new
content or a clerk calls `retry`. A failure (`outcome: "failed"`) keeps it in the list until the
third failed try of the same family.

**Waiting for work (since 0.7.0-alpha.20, kernel 0.13.0-beta.2).** The rendering lists above reach
the document over the reference `document` (its mark of new content, `document.contentPending`),
so the kernel carries no events for them: `GET /v1/filters/dms:<list>/events` answers 400
`filter.not_bindable`. Follow these event lists instead, and lock by the full list:

| Events of | Type | Stands for |
|---|---|---|
| `needsMdTextLayerEvents` | rendering record | `needsMdTextLayer` |
| `needsMdDoclingEvents` | rendering record | `needsMdDocling` |
| `needsMdConvertEvents` | rendering record | `needsMdConvert` |
| `needsMdTextEvents` | rendering record | `needsMdText` |
| `needsMdDoclingAfterEvents` | rendering record | `needsMdDoclingAfter` |
| `needsMdDoclingBacklogEvents` | rendering record | `needsMdDoclingBacklog` |
| `needsMdEvents` | rendering record | `needsMd` |
| `contentPendingEvents` | document | every list: a document with the mark of new content |

Each event list is its work list without the branches of the mark: the record's own fields only.
A renderer follows the event list of its family and `contentPendingEvents`
(`GET /v1/filters/dms:<name>/events`): on any event of `contentPendingEvents` (`enter` or
`leave`) and on an `enter` of its event list, it locks by its work list as in step 1, which alone
decides what is offered. An event may name a record the work list does not offer (its
document carries the mark, or another drone holds it), and a record may come into the work list
without an event of its event list (the mark set or emptied at its document, which
`contentPendingEvents` reports as a document, not as its record): lock by the work list in either
case, never by the id of the event. The event lists are not for locking. Event streams can be cut
off and events can be missed while a drone is down: in its pauses (no event for a while, and after
every reconnect) a renderer also asks its work list, as before. A docling renderer follows
`needsMdDoclingBacklogEvents` as well and still locks from the backlog only while
`needsMdDoclingAfter` is empty. The renderer's profile reads both types
(`dms:renderer`: documents everywhere, rendering records in the work room), so it receives the
events of both. A kernel before 0.13.0-beta.2, or a module before 0.7.0-alpha.20, has no event
lists (`filter.unknown`): poll the work lists.

### `done` answers

`render`, `addParts` and `finishUnpack` answer a settled matter with success and `done`. Nothing of
the call was stored; the item is `done`:

| `done` | Meaning |
|---|---|
| `document_gone` | the document is gone (deleted during the work); see [Gone documents](#gone-documents) for when it is answered |
| `md_present` | `render`: the document had `md` although its record said otherwise; the record was corrected |
| `no_content` | `render`: the document's content was removed; its rendering record was deleted. From 0.5.4 also `addParts` and `finishUnpack`: the archive's content was removed; its unpacking record was deleted, parts already stored stay |
| `content_changed` | since 0.6.0-alpha.5, `render`: the record was taken by the mark of new content (section 6) for a tool family that does not handle the document's current media type (a PDF's text layer for what is a DOCX now); the record was reset for the current content, and it comes back in the list of the right family |
| `archive_waiting` | before 0.7.0 only; since 0.6.0-alpha.5, `addParts` and `finishUnpack`: a stale record (new content, section 6) of an archive inside an archive that is not finished; the record was reset with `waiting`, and the archive comes back when the outer one is finished |

A gone document **whose records are already deleted** (for example the repeat of a call that
answered `document_gone`) answers `object.not_found` (404) instead: read it as `done` when the call
repeats one that answered `document_gone`, else as `skip`, `not_found`.

#### Gone documents

Since 0.7.0-alpha.10 no answer tells a document or archive that exists but that the caller cannot
read from an id that names nothing: both answer `object.not_found` (404) with `params: {id}` and
no hint, for every account, with or without the drone's profile, before any right or state is
looked at. A deleted document cannot be read either, so the module tells it apart only by what the
calling drone still reads of its own work:

- `render` answers `done: "document_gone"` when the renderer cannot read the document but reads
  a rendering record of it (`documentId`) that it may write: its work item, which lies in the work
  room. The module then deletes the document's records when its carrier no longer sees the
  document either. Without such a record the answer is `object.not_found`.
- `addParts` and `finishUnpack` answer a gone archive always with `object.not_found`, never
  `done: "document_gone"`: since 0.7.0 the work state lies on the archive itself and goes with
  it, so nothing is left to tell a deleted archive by.

While a drone holds its work lock on a document, the kernel refuses to delete it (`lock.held`),
so "deleted during the work" happens only after the lock was released or ran out. Deleting a
document deletes its rendering records with it, so in practice `render` on a deleted document
answers `object.not_found`; `done: "document_gone"` remains for a record the module still finds.

A drone that reads a record of the document can still tell a deleted document from one it may
not read by the healing: for a deleted one the records are deleted, for an unreadable one they
stay. It learns nothing it does not read already: the record names the document.

The renderer and unpacker profiles read every document, so for a drone with its profile a
document it cannot read is a deleted one: read `object.not_found` (404) of `render`, `addParts`
and `finishUnpack` on an item taken from a work list as `done` (the document is gone), and release
the lock. A drone without its profile (a wrong account) meets the same 404 for every id and never
`rights.denied` there; it learns `rights.denied` only at documents it reads.

### `render`

Stores a renderer's result for a document.

```json
{"id": "<document id>", "contentHash": "sha256:<hex>", "stage": "docling",
 "outcome": "ok", "tool": "…", "toolVersion"?: "…", "pages"?: 3, "chars"?: 1200,
 "tables"?: 0, "note"?: "…", "md"?: "…",
 "images"?: [{"ticket": "tk_…", "mediaType": "image/png", "name": "fig1.png",
              "page"?: 1, "caption"?: "…"}]}
```

- `outcome` is one of `ok`, `poor`, `empty`, `skipped`, `failed`. `ok` needs a non-empty `md`;
  `poor` may carry `md` and images; the others carry neither.
- `images`: at most 500, names unique in the call (case ignored), linked from `md` as
  `images/<name>/<name>`; no `data:` URIs in `md`. Do not send `mdplain` (refused).
- `contentHash` is required.

Answer: `{"id", "tries", "imagesKept"?, "referenced"?}` or `{"id", "done", "referenced"?}`. Since
0.7.0-alpha.16 an image of the earlier `md` (or a record of a document without content) that a
live object of someone else points at stays in place and is counted in `referenced: {count,
items: [{id}], moreHidden?, more?}` (`count` and `items`: those the renderer may read; client
contract, section 3.1); information, not an error: the call is done. Since 0.7.0-alpha.21 an image
of the earlier `md` that carries an open task (`tasks:Open`, or a task part not `done` or
`cancelled`) stays as well and is counted there too.

**Repeat behaviour.** A repeat after a stored result with `md` answers `dms.md_present` (the item
was done by the first call); a repeat after a result without `md` (`failed`, `empty`, …) counts
one more try. Send an `Idempotency-Key` so that a lost answer is replayed instead.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, tries}` | `done` | — |
| 200 | `{id, done}` | `done` | — |
| 409 | `dms.content_changed` | `skip`, `content_changed`: release the lock and read the document again before any new work on it | — |
| 409 | `dms.md_present` | `skip`, `md_present` (also: another renderer was faster, or docling is not due); `done` if it repeats a call of this client that stored `md` | — |
| 409 | `dms.not_renderable` | `skip`, `not_renderable` | — |
| 409 | `dms.bad_binding` | `skip`, `bad_binding` | — |
| 409 | `lock.held` | adapter override: `skip`, `locked` (section 6) | — |
| 409 | `version.changed` | adapter override: `skip`, `record_changed` (section 6) | — |
| 422 | `dms.render_mail` | `skip`, `mail` | — |
| 422 | `dms.too_many_images` | `skip`, `too_many_images` | — |
| 422 | `dms.stage_mismatch` | `stop` (the client's list-to-stage mapping is wrong). Since 0.6.0-alpha.5 a record taken by the mark of new content is answered `done: "content_changed"` instead, so a stale mark never stops a drone | — |
| 422 | `dms.bad_stage` | `stop` (`stage: "ocr"` is no longer taken) | — |
| 400 | `dms.render_ok_without_texts`, `dms.render_payload_without_ok`, `dms.md_inline_image`, `dms.image_name_taken`, `dms.bad_params` | `stop` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) and [Gone documents](#gone-documents) | — |
| 404 | `rights.denied` | base: `skip`, `rights_denied`; an account without the renderer profile reaches the stop threshold. Under a protection it may be temporary (see the known limit under "Protected rooms"), and many documents in one protected room can reach the threshold as well. Since 0.7.0-alpha.10 only at documents the account reads; at others it gets `object.not_found` | — |
| 400 | `module.timeout` | `retry` 2 or 3 times, then `skip`, `timeout` | yes |

### `addParts`

> This subsection and the next describe the unpacking of `dms` before 0.7.0, with unpacking
> records. From 0.7.0 on, [section 9](#9-unpacking-since-070) applies.

Stores up to 50 files of an archive as its parts, and answers for files not uploaded whether
the archive has them already (queries, since 0.6.0-alpha.5).

```json
{"id": "<archive id>", "contentHash": "sha256:<hex>", "tool"?: "…", "toolVersion"?: "…",
 "parts": [{"ticket": "tk_…", "mediaType": "text/plain", "path": "dir/a.txt",
            "size": 1234, "filename"?: "a.txt", "sha256"?: "<hex>"},
           {"mediaType": "text/plain", "path": "dir/b.txt", "size": 99, "filename"?: "b.txt",
            "sha256": "<hex>"}]}
```

`contentHash` is required (since 0.6.0-alpha.3; `dms.bad_params` without it): it must be the
archive's current content, else `dms.content_changed`. Parts of an earlier and a new content never
mix: when the archive's record is still on earlier content (new content arrived after the record
was made, see section 6), the first call with the current content resets the record and starts a
new run before it stores anything. `path` uses `/`, is unique in the call, has no empty, `.` or
`..` segment, no leading `/`, no backslash, at most 1024 bytes. `parts` holds 1 to 50 entries,
uploads and queries together.

Answer: `{"parts": [{"path", "id", "kept"?: true} | {"path", "needsUpload": true}], "replaced"?: n}`,
`{"id", "partsDeleted", "partsMore": true, "hint"}` or `{"id", "done"}`. Entries of `parts` keep
the order of the call's `parts`, one per entry.

**Upload only what is missing** (since 0.6.0-alpha.5). An entry **without `ticket`** is a query:
`path`, `sha256` (64 hex digits of the file's bytes; required, else `dms.bad_params` with `param`
`parts.sha256`), `size` and `mediaType` as for an upload, `filename` optional. `size` and
`mediaType` of a query are checked as for an upload, but not compared with the part found: the
`sha256` decides, and a part confirmed counts with its own stored size in `unpackBytes`. A query
creates and deletes no part. Its answer:

| The archive has at `path` | Answer | Effect |
|---|---|---|
| a part of an earlier run (`unpackRun`, after new content) with the same `sha256`, not frozen | `{"path", "id", "kept": true}` | the part is confirmed for this run (its `archiveRun` becomes the record's `unpackRun`) and counted in `unpackParts` and `unpackBytes` |
| a part of this run (or of an archive whose content never changed) with the same `sha256` | `{"path", "id", "kept": true}` | nothing: it is stored and counted already |
| a frozen part of an earlier run with the same `sha256` | `{"path", "id", "kept": true}` | nothing: it cannot be confirmed, and stays anyway (`partsKept` at `finishUnpack`) |
| a part of an earlier run with other bytes, not frozen | `{"path", "needsUpload": true}` | nothing: an upload of the path replaces the part; without one `finishUnpack` deletes it |
| no part | `{"path", "needsUpload": true}` | nothing |
| a part of this run, or a frozen part of an earlier run, with other bytes | the whole call is refused with `dms.duplicate_part`, as for an upload | nothing |

Upload the files answered `needsUpload` in a later call (with their tickets). A part confirmed by a
query counts for the current run only, under the same `contentHash`: at `finishUnpack` every part
confirmed or uploaded in this run stays, every other part of an earlier run is a leftover and is
deleted (in batches, `partsMore`), except when the attempt ends `failed` or `skipped` with the
note `archive.limit`. A confirmation of an older run has no effect: new content of the
archive (a new run) needs a new confirmation, and a drone that takes the archive over after another
one's lock expired starts with a query of its own. One call may mix queries and uploads.

A call of queries only is a first write like any other: on a record that is still on earlier
content (section 6) it resets the record and starts a new run, and on a record without an attempt
it opens one (`partial`), as an upload does; both write the record, so its version changes. A
call of queries that changes nothing (every `kept` part confirmed or counted already, or only
`needsUpload` answers, on an attempt that is open and on the current content) writes nothing, and
the record keeps its version: repeating queries never causes `version.changed`. **Never close with `finishUnpack` `ok` while an entry
answered `needsUpload` is not uploaded**: the closing call deletes every part of an earlier run
that this run did not confirm or upload, so a file still to be uploaded would be missing from the
archive's parts.

**Telling an older `dms` apart.** Before 0.6.0-alpha.5 an entry without `ticket` is refused with
`dms.bad_params`, `param` `ticket` (and nothing is written). A drone that gets this answer to a call
with queries talks to an older version: it uploads every file, as before.

**New content of an archive** (since 0.6.0-alpha.3). When the archive's content was replaced, its
parts stay until the next unpacking reconciles them. `sha256` (64 hex digits, the part's bytes) is
optional, and **sending it is how an unchanged part survives**: a part of the earlier content with
the same path and the same `sha256` is kept (`kept: true`, its id, no new part, its ticket is not
used); one with other bytes or without a hash is replaced: deleted and stored anew (`replaced`
counts them). When more than 50 parts are to be deleted (parts inside a replaced archive count),
the call deletes 50 and answers `{id, partsDeleted, partsMore: true}` with nothing else written:
send the same call again with a new `Idempotency-Key`. A frozen part of the earlier content cannot
be confirmed or replaced and answers `dms.duplicate_part`, also with the same bytes. Known limit:
`sha256` is taken on the unpacker's word and not compared with the stored bytes; an unpacker can
store any parts anyway. The parts of the earlier content stay readable until the attempt closes,
and after `failed` or `skipped` with `archive.limit` until the next attempt that deletes them.

**Repeat behaviour.** A part is identified by its path. Sending a path the archive has already
refuses the whole call with `dms.duplicate_part`, listing `params.existing: [{path, id}]`. The
client records those parts as `duplicate` (with their ids), removes them from the group and sends
the rest again; if nothing is left, the group is done. A repeat after a lost answer therefore never
creates a part twice.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{parts}` | `done` for each part | — |
| 200 | `{id, done}` | `done` | — |
| 409 | `dms.duplicate_part` (`params.existing`) | per listed part `duplicate`; resend the rest | no |
| 200 | `{id, partsDeleted, partsMore}` | `retry` at once with a new key, same body | no |
| 200 | `{parts}` with `needsUpload` entries | upload those files in the next group | — |
| 400 | `dms.bad_params` (`param` `contentHash`) | `stop` | — |
| 400 | `dms.bad_params` (`param` `ticket`) to a call with queries | an older `dms`: send uploads only from now on | no |
| 409 | `dms.content_changed` | `skip`, `content_changed` | — |
| 409 | `dms.unpack_stale` | `skip`, `unpack_stale` | — |
| 409 | `dms.unpack_closed` | `skip`, `unpack_closed` | — |
| 409 | `dms.archive_waiting`, `dms.outermost_in_progress`, `dms.container_in_progress` | `skip`, `waiting_for_outer` (release without a report) | — |
| 409 | `version.changed` (of the outermost archive's record) | adapter override: `wait`, repeat under the same lock with the same key (section 6) | no |
| 409 | `lock.held` | adapter override: `skip`, `locked` (section 6) | — |
| 422 | `dms.outermost_not_unpacked` | `skip`, `waiting_for_outer` | — |
| 422 | `dms.too_many_parts` | `skip`, `archive_limit`: close with `finishUnpack`, `skipped`, note `archive.limit` | — |
| 422 | `dms.too_many_duplicates` | `retry` with smaller groups | no |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive`; `done` when it answers a repeat of a call that already got `done: "no_content"` (the record is gone) | — |
| 422 | `dms.no_content` | only up to 0.5.3: `skip`, `no_content`; from 0.5.4 the answer is `done: "no_content"` | — |
| 422 | `dms.container_chain` | `skip`, `bad_nesting` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) and [Gone documents](#gone-documents) | — |
| 400 | `module.timeout` | `retry` with a smaller group (a new body, so a new key), 2 or 3 times, then `skip`, `timeout` | yes |

### `finishUnpack`

Closes the attempt on an archive.

```json
{"id": "<archive id>", "outcome": "ok", "contentHash": "sha256:<hex>", "tool"?: "…",
 "toolVersion"?: "…", "total"?: 12, "note"?: "…", "md"?: "…"}
```

`outcome`: `ok`, `empty` (no files; refused when parts were stored), `skipped` (reason in `note`,
for example `archive.encrypted` or `archive.limit`), `failed`. `md`, a table of contents, only with
`ok` or `skipped`. `contentHash` is required, as for `addParts` (since 0.6.0-alpha.3 also by the
server).

Answer: `{"id", "tries"}` or `{"id", "done"}`; after new content also `partsDeleted` and
`partsKept`.

**Parts of earlier content** (since 0.6.0-alpha.3). Closing with `ok`, `empty` or `skipped` after
new content deletes the parts of the earlier content this attempt neither kept nor replaced (frozen
ones stay), at most 50 per call. With more than 50, the answer is `{"id", "partsDeleted",
"partsMore": true, "hint"}` and nothing else is written: send the same call again with a new
`Idempotency-Key` until the answer has no `partsMore`. `failed` deletes nothing. Known limit: an
archive whose content flips from one version to another and back while an unpacker without the
record's lock is at work can end `ok` with fewer parts: hold the lock for the whole attempt.

**Repeat behaviour.** After `ok`, `empty` or `skipped` a repeat answers `dms.unpack_closed`; after
`failed` a repeat counts one more try. Send an `Idempotency-Key`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, tries}` | `done` | — |
| 200 | `{id, partsDeleted, partsMore}` | `retry` at once with a new key, same body | no |
| 200 | `{id, done}` | `done` | — |
| 409 | `dms.unpack_closed` | `skip`, `unpack_closed`; `done` if it repeats this client's own closing call | — |
| 409 | `dms.content_changed`, `dms.unpack_stale`, `dms.archive_waiting` | `skip` with the reason as for `addParts` | — |
| 409 | `lock.held` | adapter override: `skip`, `locked` (section 6) | — |
| 409 | `version.changed` | adapter override: `skip`, `record_changed` (section 6) | — |
| 422 | `dms.unpack_outcome`, `dms.unpack_payload` | `stop` | — |
| 422 | `dms.too_many_parts` | `skip`, `too_many_inner_archives` | — |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive`; `done` after an earlier `done: "no_content"` | — |
| 422 | `dms.no_content` | only up to 0.5.3: `skip`, `no_content`; from 0.5.4 `done: "no_content"` | — |
| 400 | `dms.md_inline_image`, `dms.bad_params` | `stop` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) and [Gone documents](#gone-documents) | — |

## 5. Skip reasons of drone operations

> Before 0.7.0 only for unpacking: what this section says about `needsUnpack`, unpacking records,
> `addParts`, `finishUnpack` and their errors describes `dms` before 0.7.0-alpha.1. From 0.7.0-alpha.1
> on, [section 9](#9-unpacking-since-070) applies to unpacking; rendering is unchanged.

Skip reasons are names of the contract, not server error ids; several error ids may map to one
reason. `pending`: the item comes back by itself (a work list offers it again) or after a clerk
acts; `final`: it stays as it is until someone changes the document.

| Reason | From | Meaning | Kind |
|---|---|---|---|
| `content_changed` | `dms.content_changed` | the document has other content than the one worked on | pending: the new content comes back in the list |
| `locked` | `lock.held` in a drone operation | someone else (or another process of the same account) holds a lock on the document | pending |
| `record_changed` | `version.changed` in `render`, `finishUnpack` | someone wrote the record during the call | pending |
| `md_present` | `dms.md_present` | the document has its text already, or docling is not due | final |
| `mail` | `dms.render_mail` | mails are not rendered | final |
| `too_many_images` | `dms.too_many_images` | more than 500 images of an earlier text to replace | pending: a clerk calls `retry` |
| `no_content` | `dms.no_content` | the archive has no content (only up to 0.5.3; from 0.5.4 a `done` answer) | final |
| `unpack_stale` | `dms.unpack_stale` | parts of earlier content are still to be cleared | pending: a clerk calls `retry` (before 0.7.0) |
| `unpack_closed` | `dms.unpack_closed` | the attempt was closed already | final |
| `waiting_for_outer` | `dms.archive_waiting`, `dms.outermost_in_progress`, `dms.container_in_progress`, `dms.outermost_not_unpacked` | the archive lies in an archive that is not finished | pending (before 0.7.0) |
| `archive_limit` | `dms.too_many_parts` in `addParts` | the tree would exceed 10,000 parts or 4 GiB | final, after closing with `skipped`, `archive.limit` (before 0.7.0) |
| `too_many_inner_archives` | `dms.too_many_parts` in `finishUnpack` | too many archives inside to release | pending: a clerk calls `retry` on them (before 0.7.0) |
| `bad_nesting` | `dms.container_chain` | archives nested in a circle (before 0.7.0-alpha.3 also deeper than 16) | final |

Drone operations also produce these reasons of the client contract, with the meaning and kind given
there ([section 5](../clients/contract.md#5-skip-reasons-of-dms)): `not_renderable`,
`not_an_archive`, `bad_binding`, `rights_denied` (`rights.denied` on a document in `render`),
`not_found` and `timeout`.

Candidates that are **not** skip reasons of 0.5.3:

- `frozen_archive` is no longer answered: since 0.5.0-alpha.5 frozen archives are unpacked into
  loose parts.
- `duplicate_part` is the class `duplicate` for single parts (see `addParts`), not a skip.
- `bad_stage` (`stage: "ocr"`) is a client fault: `stop`.
- `no_content` from `render` is a `done` answer, not a skip. From 0.5.4 `addParts` and
  `finishUnpack` answer it as `done` too; the skip reason `no_content` remains only for 0.5.3.

## 6. Locks and versions in drone operations

> Before 0.7.0 only for unpacking: what this section says about `needsUnpack`, unpacking records,
> `addParts`, `finishUnpack` and their errors describes `dms` before 0.7.0-alpha.1. From 0.7.0-alpha.1
> on, [section 9](#9-unpacking-since-070) applies to unpacking; rendering is unchanged.

The base readings come from the kernel's contract and are listed in the client contract
([section 6](../clients/contract.md#6-locks-conflicts-and-the-10-s-order-limit)). This table names
the adapter overrides of `dms` for drone operations and why they keep to the base.

| Situation | Base reading (all operations unless overridden) | Adapter override for drone operations (`render`, `addParts`, `finishUnpack`) |
|---|---|---|
| `lock.held`, `params.holder` = the caller, `params.lock` a lock this process holds (or its own read lock) | `stop`: the call did not present the lock (`I3cm-Lock`), a client fault | none: `stop` |
| `lock.held`, `params.holder` = the caller, lock unknown to this process | `wait`: another process with the same account holds it (the holder is the account, not the process) | `skip`, `locked` (pending) |
| `lock.held`, someone else's lock | `wait` until `params.expires`, then `skip`, `locked`; `retry`, `sweepRecords`: a drone holds a record | `skip`, `locked` (pending) at once: release the record's lock without a report |
| `version.changed` | `retry` with the same key, since no `dms` operation takes an expected version from the client (a client that sent one would `skip` unless its adapter rebases) | `render`, `finishUnpack`: release the lock, `skip`, `record_changed` (pending). `addParts`: repeat under the same lock with the same key, `wait` (no attempt) |
| `module.timeout` (400) | the order was rolled back whole and the key is free again; the server never repeats it. `retry` 2 or 3 times with back-off, then `skip`, `timeout`; paged operations stay within the limit by design | the same; `addParts` retries with a smaller group |
| `order.retry` | `wait`, repeat with the same `Idempotency-Key` (the server has already repeated it once) | same |
| `tenant.busy` | `wait` | same |

**Why the drone overrides keep to the base.**

- **`lock.held`.** A drone locks the **record** of its work list, not the document. The lock it
  meets is one on the document itself (a clerk editing it, or another process of the same
  account), and it may last up to an hour. Waiting would keep the record locked and the drone
  idle; the base would end in `skip`, `locked` after `params.expires` anyway. The drone skips at
  once and releases the record: the record stays in its work list, so the item comes back by
  itself, which is what `pending` means. A lock of the drone's own process that it did not present
  stays a client fault (`stop`), as in the base.
- **`version.changed`.** The module binds its first write to the version of the record it read at
  the start of the call; the client sends no version. In `render` and `finishUnpack` the record
  was written meanwhile by another writer (for example a second renderer that was faster): a
  repeat would work on a state that has moved on, so the drone skips, and the record comes back if
  it is still due. In `addParts` the record written is the one of the **outermost** archive, whose
  counts of the tree a sibling archive's parts updated: that is progress, not a conflict, so the
  drone repeats the same call under the same lock without consuming an attempt. As nothing of the
  failed call was stored, the same key is free and the parts are not created twice.

**Protected rooms (since 0.8.0-alpha.4, kernel 0.13.0-beta.6).** A write into a document or
archive whose every room is protected, or that the kernel marks write-protected (kernel
0.13.0-beta.7: `protectedBy` on the object; an archive deep in a tree whose own placement lies only
in a protected room, say), is refused with the kernel's `room.protected`
(`params.room`, `params.art: write`): `render`, `addParts`, `finishUnpack` and `finishEInvoice`.
Nothing of the call is stored: the drone releases its lock, and the record stays in its work
list until an administrator lifts the protection. A refused `derive` stays `rights.denied`, as the kernel grants
`derive` in protected rooms. The module raises `room.protected` itself with status 400 on kernels up
to 0.13.0-beta.6; read the error id, not the status. An ingester's `import` into a protected
channel is described in the client contract: it may still answer `dms.bad_channel` to an importer
that does not read the channel
([client contract, `import`](../clients/contract.md#import)).

**Known limit: `rights.denied` under a protection.** A drone whose right lies only inside a
protected room (seated or assigned there), on a document or archive that also has a placement of
its own in a free room (so it is not write-protected and has no `protectedBy`), gets 404
`rights.denied`, not `room.protected`: the module cannot tell where the drone's right lies, and
the kernel marks no protection on such an object. Nothing is stored and the work stays in its
list. A drone that stops at `rights.denied` stops all its work over one protected room, so before
it stops it may look whether the document lies in a protected room it reads
(`GET /v1/rooms/{id}` answers `protected`; a drone reads only the rooms it may read), and then
release the lock and skip the document instead. The module gives no other sign; an administrator
who lifts the protection brings the work through.

A drone refreshes its lock during long work and keeps its locks few: deleting a document fails
with `lock.held` while a drone holds the lock on one of its records.

**New content while a drone works** (since 0.6.0-alpha.5; for unpacking only before 0.7.0: since
0.7.0-alpha.1 an unpacker locks the archive itself, and new content of an archive waits for that
lock, see 9.5). New content of a document never waits for a renderer: the module's content hook writes no record that exists, so a drone's lock on the
record does not stop the upload. The hook marks the document instead (`contentPending`, the new
media type), and the record is **stale**: its `inputSha256` (or, for a record of an earlier version,
the document's deprecated `contentHash`) differs from the document's current `content.sha256`, or
the document carries the mark. Then:

- the drone still working on the earlier content gets `dms.content_changed` (409) from `render`,
  `addParts` or `finishUnpack`; nothing is written (the answer is an error, so the call can write
  nothing: the record is reset by the next call instead). It releases the record's lock at once
  and reads the document again before it takes it up anew;
- while the mark stands, the work lists offer the record by the mark, in the list of the family
  that starts the new media type (a PDF in `needsMdTextLayer`, an image or an Office file in
  `needsMdDocling`, an archive in `needsUnpack`), whatever the record's own outcome and tries say,
  also a `partial` unpacking. A drone that crashed is replaced so: once its lock expires, the next
  drone takes the record by filter;
- the next call with the current `contentHash` works on the record as on a reset one: its first
  write resets the record (tries counted from 0, `unpackRun` counted up, the new hash) together
  with the result and marks it `caughtUp`; then the module deletes the record of a kind the new
  media type no longer has and empties the mark (and `caughtUp` with it) once no record is left on
  earlier content. `retry` does the same for a clerk. A document frozen before that keeps the mark;
  its records then say `caughtUp` and go by their own fields again. `caughtUp` counts only for the
  content it was caught up to, and a record made for the new content says it at once;
- a call for a tool family that does not handle the current media type (the record was taken by
  the mark of an earlier media type) is answered `done: "content_changed"`: the record is reset for
  the current content, nothing of the call is stored, and the record comes back in the right list.
  No drone stops on a stale mark;
- a stale archive inside an archive that is not finished is reset with `waiting` and answered
  `done: "archive_waiting"`;
- the mark is the module's: only its carriers set or empty `contentPending`
  (`dms.document_managed` for anyone else).

Drones need no change for this: they read the document's content hash when they take a record, as
before. Known limit: settling the document writes the record of the other kind (deletes it, or sets
it `stale`) as the module's carrier, in the same order as the drone's result. When another drone
holds the lock on that record, the call fails with `lock.held` and nothing of it is stored; it is a
rare race (both kinds of record exist only while the media type changes between an archive and a
renderable type), answered like any `lock.held`, and `dms:sweepRecords` or `dms:upgradeStock` settle
the document once the lock is gone.

## 7. Conformance cases

> Before 0.7.0 only for unpacking: what this section says about `needsUnpack`, unpacking records,
> `addParts`, `finishUnpack` and their errors describes `dms` before 0.7.0-alpha.1. From 0.7.0-alpha.1
> on, [section 9](#9-unpacking-since-070) applies to unpacking; rendering is unchanged.

The cases below follow the format of the client contract's conformance cases
([section 7](../clients/contract.md#7-conformance-cases)) and come with them under
`clients/conformance/dms/`. The cases there for any call (`idempotency-in-progress`,
`tenant-syncing`) and for the preflight hold for drones as well.

One case in full, as an example:

```json
{
  "case": "addparts-outer-version",
  "context": {
    "credentials": {"profile": "dms:unpacker"},
    "locks": [{"lock": "lk_1", "objects": ["<record id>"]}],
    "resume": {}
  },
  "steps": [
    {"request": {"method": "POST", "path": "/v1/modules/dms/ops/addParts",
                 "headers": {"Idempotency-Key": "$key", "I3cm-Lock": "lk_1"},
                 "body": {"id": "<archive id>", "contentHash": "sha256:<hex>",
                          "parts": [{"ticket": "tk_1", "mediaType": "text/plain",
                                     "path": "a.txt", "size": 3}]}},
     "response": {"status": 409,
                  "body": {"error_id": "version.changed", "description": "…",
                           "params": {"objects": {"…": "the current state"}}}}},
    {"request": {"method": "POST", "path": "/v1/modules/dms/ops/addParts",
                 "headers": {"Idempotency-Key": "$key", "I3cm-Lock": "lk_1"},
                 "body": "same as step 1"},
     "response": {"status": 200, "body": {"parts": [{"path": "a.txt", "id": "<part id>"}]}}}
  ],
  "outcome": {"class": "done", "attempts": 0}
}
```

The other cases, in short:

| Case | Request | Server answer | Expected client result |
|---|---|---|---|
| `render-ok` | `render` with lock | 200 `{id, tries}` | `done`, lock released |
| `render-done-gone` | `render` | 200 `{id, done: "document_gone"}` | `done` |
| `render-done-md-present` | `render` | 200 `{id, done: "md_present"}` | `done` |
| `render-done-no-content` | `render` | 200 `{id, done: "no_content"}` | `done` |
| `addparts-done-no-content` | `addParts` on an archive without content (0.5.4) | 200 `{id, done: "no_content"}` | `done`, no parts sent again |
| `finish-repeat-after-no-content` | repeated `finishUnpack` after `done: "no_content"` | 422 `dms.not_an_archive` | `done` |
| `render-done-unknown` | `render` | 200 `{id, done: "<unknown>"}` | `done` |
| `render-content-changed` | `render` | 409 `dms.content_changed` | `skip`, `content_changed` (pending) |
| `render-md-present` | `render` | 409 `dms.md_present` | `skip`, `md_present` |
| `render-locked` | `render` | 409 `lock.held` (someone else) | `skip`, `locked` (pending), record's lock released |
| `render-own-lock-not-sent` | `render` without `I3cm-Lock` | 409 `lock.held`, `params.holder` = caller, `params.lock` = `lk_1` held by this process | `stop` |
| `render-record-changed` | `render` | 409 `version.changed` | `skip`, `record_changed` (pending) |
| `render-too-many-images` | `render` | 422 `dms.too_many_images` | `skip`, `too_many_images` |
| `render-bad-stage` | `render` with `stage: "ocr"` | 422 `dms.bad_stage` | `stop` |
| `render-gone-twice` | `render` repeated after `document_gone` | 404 `object.not_found` | `done` |
| `render-gone-unseen` | `render` of an item from a work list whose document the renderer no longer reads, without its record (0.7.0-alpha.10) | 404 `object.not_found` | `done` |
| `addparts-gone` | `addParts` or `finishUnpack` of an archive deleted during the work (0.7.0-alpha.10) | 404 `object.not_found` | `done`, lock released |
| `render-timeout` | `render` | 400 `module.timeout`, then 200 | `retry` with `$key`, 1 attempt consumed, then `done` |
| `render-timeout-exhausted` | `render` | 400 `module.timeout` each time | the retry budget (2 or 3 attempts) consumed, then `skip`, `timeout` |
| `addparts-ok` | `addParts` | 200 `{parts}` | `done` per part |
| `addparts-duplicate-part` | `addParts` | 409 `dms.duplicate_part`, `params.existing` | listed parts `duplicate`, rest sent again |
| `addparts-waiting` | `addParts` | 409 `dms.archive_waiting` | `skip`, `waiting_for_outer` (before 0.7.0) |
| `addparts-limit` | `addParts` | 422 `dms.too_many_parts` | `finishUnpack` `skipped` `archive.limit` (before 0.7.0) |
| `addparts-outer-version` | `addParts` | 409 `version.changed`, then 200 | repeat under the same lock with `$key`, no attempt (in full above) |
| `finish-closed` | `finishUnpack` | 409 `dms.unpack_closed` | `skip`, `unpack_closed` |
| `finish-stale` | `finishUnpack` | 409 `dms.unpack_stale` | `skip`, `unpack_stale` (pending) (before 0.7.0) |

## 8. Contract history

| Version | Changes |
|---|---|
| 0.7.0-alpha.1 | Section 9: unpacking on the archive itself. The work list `needsUnpack` (on unpacking records) is replaced by `unpack` (on the work type `dms:UnpackPending` at the archive); the profile `dms:unpacker` writes the work type instead of records. `contentHash` is required in `addParts` and `finishUnpack`. `finishUnpack` takes only `ok` and `empty`: a failed attempt is reported to the kernel (`POST /v1/objects/{id}/fail`, `type: "dms:UnpackPending"`, `final` for an archive that cannot be read), which counts the attempts; `failed` and `skipped` are refused with `dms.unpack_outcome`. New: `notes` in `finishUnpack`; the errors `dms.failure_open` and the answer fields `partsDeleted`/`partsMore` in `addParts` for replaced parts. Gone: `unpackRun` and the reconciling by runs (parts carry `archiveSha256`), the waiting of inner archives (`dms.archive_waiting`, `dms.outermost_*`, `dms.container_in_progress`), `dms.unpack_stale`, the limits of a tree of archives (`dms.too_many_parts`), the answer field `tries`. Frozen archives are no longer unpacked. Sections 4 to 7 keep describing the unpacking before 0.7.0 for the transition, marked as such. Section 9.2 requires the drone to check the whole package before its first `addParts` (a known limit until module operations join transactions). New errors `dms.too_deep` (parts nested deeper than the kernel allows) and, for orders of others, `dms.archive_without_work` and `dms.archive_earlier_parts`. A failure discarded in the kernel's failure list leaves `dms:UnpackLog` with the note `discarded`. Notes take an optional `count` (a summary note `link.skipped.more` beyond 100 notes); a frozen part with other bytes is noted `part.kept_other_bytes`; the `message` of a failure reported to the kernel carries only fixed codes (`archive.*`, `unpack.*`, `upload.staging_full`, `dms.too_deep`); documented: which documents are offered, `lock.held` (any lock of another holder on the archive or above it: release, report nothing, wait), `done: "no_content"`, and when `dms.bad_params`, `dms.unpack_payload` and `rights.denied` stop the drone. |
| 0.7.0-alpha.2 | No change of the calls. Section 9.3: `dms.too_deep` stated precisely: an archive at the fourth level below the outermost archive ends with a final failure, and this version stores no loose parts below that level (they come in a later version). Section 9.4: the deprecated free-text `note` of `finishUnpack` becomes the code `archive.encrypted` or `archive.limit` when it starts with that reason, else `legacy.note`; its text is no longer kept as a code. Section 9.5: since the drone's lock lies on the archive, new content of an archive waits for it (the writer gets `lock.held`); the drone meets `dms.content_changed` only for content changed outside its lock. Section 6 marks its rule that new content never waits for a drone as one for renderers, and for unpackers only before 0.7.0. |
| 0.7.0-alpha.3 | No change of the calls. Section 9.3: below the fourth level `dms` stores the files of an archive as loose parts (`containerOf`, in the rooms of the outermost archive); `dms.too_deep` should no longer occur. `dms.container_chain` means a circle only (before: also a chain deeper than 16); the new final error `dms.nesting_limit` refuses an archive with 32 or more archives above it, a technical limit of replacing and deleting parts. A part whose content is that of the archive or of an archive above it gets no `dms:UnpackPending` but a log of its content with the note `archive.recursive`; `finishUnpack` of the outer archive notes it as `archive.recursive` with its path (9.4). |
| 0.7.0-alpha.7 | No change of the calls. Section 9.3: an archive with 32 archives or more above it, and an archive whose chain above runs in a circle, get no `dms:UnpackPending` but a log of their content with the note `archive.nesting_limit` or `archive.recursive`; `dms.container_chain` carries `params.note: "archive.recursive"`; deleting parts deeper than 32 levels is answered `dms.nesting_limit` instead of `dms.container_chain` (both final). A part with the log `archive.recursive` that is kept for new content of the outer archive and no longer contains itself comes into the list `unpack`. Section 9.4: `finishUnpack` also notes parts with the log `archive.nesting_limit`, and parts with the log `archive.recursive` from a circle, each with its path. |
| 0.7.0-alpha.9 | No change of the calls. Section 9.2: on kernel 0.13.0-alpha.3 and later a drone may run one archive's unpacking in one kernel transaction (`POST /v1/transactions`, `addParts` and `finishUnpack` with `?transaction=<id>`); rules for it (any `dms` error aborts it except temporary conflicts, a ticket is used once, `fail` only after the end, the object limit counts rendering records, mapping of `tx.too_large` and `tx.expired`, inner archives one after another). The path without a transaction stays valid. |
| 0.7.0-alpha.10 | `render`, `addParts` and `finishUnpack` answer an id the caller cannot read (unknown, deleted, or not readable for it) with one answer, `object.not_found` (404, `params: {id}`, no hint), before the caller's rights and the document's state; an account without the drone's profile no longer gets `done: "document_gone"` or `rights.denied` for an id it cannot read. `render` answers `done: "document_gone"` only to a renderer that still reads its own rendering record (section 4, [Gone documents](#gone-documents)); `addParts` and `finishUnpack` answer a gone archive always `object.not_found`; a drone with its profile reads that 404 as `done`. `addParts` and `finishUnpack` ask `derive` before the archive's state, and `write` on `dms:UnpackPending` as soon as the archive carries the type (`dms.not_an_archive`, `dms.unpack_closed`, `dms.failure_open`, `done: "no_content"` stay answers for the unpacker). |
| 0.7.0-alpha.11 | Section 9.4: `finishUnpack` of a large archive goes over several calls. A new answer `{id, more: true, next, counted}` asks for the same call again with `next`; the count takes 5,000 parts per call, all parts are counted (no `count.partial` any more), only the last call writes the log and detaches `dms:UnpackPending`, and a repeat with the same `next` gives the same answer. New parameter `next`, refused with `dms.bad_params` when it is not of the archive's current content. The parts of earlier content are found by a query (`archiveId`), not by reading every part; `addParts` reads only the parts it replaces. Each counting call stays within the kernel's 10 s limit for module code, with or without a transaction. Limit of 25,000 parts per archive, 10,000 inside a transaction (`archive.too_large` beyond), because the kernel's checks after the last call's detach grow with the parts; the HTTP client waits at least 60 s for the last call. Drones must know `more` before the module is updated: an older drone takes the archive again and again without a counted failure. |
| 0.7.0-alpha.14 | No change of the calls. Section 9.4: the limit is 10,000 parts per archive with or without a transaction (was 25,000 without one) until the kernel's detach no longer checks every part of the whole; the cost of those checks grows with the size of the tenant (measured on a tenant with about 45,000 parts of other archives: 25,000 failed with `module.timeout`, 15,000 passed in 27.6 s, 10,000 in a transaction ended after 170 s). Section 9.2: `archive.too_large` names 10,000. Waits unchanged: at least 60 s for the last call, at least 300 s for the end of a transaction. |
| 0.7.0-alpha.15 | Section 10, first form: reading e-invoices. New work list `einvoice` on the work type `dms:EInvoicePending`, attached in channels whose switch `einvoiceDetection` is on to documents of `application/xml`, `text/xml` and `application/pdf`; new profile `dms:einvoiceReader`; new operation `finishEInvoice {id, outcome: found \| none \| failed, contentHash, tool?, toolVersion?, notes?}` writing `dms:EInvoiceLog`; the attributes of both types carry the prefix `einvoice`; new error `dms.einvoice_closed` (409, final). The data read is written by the drone into another module's type. |
| 0.7.0-alpha.16 (2026-12-26) | Needs kernel 0.13.0-beta.1. `render`, `addParts` and `finishUnpack` (9.3, 9.4) leave in place what a live object of someone else points at (an image of the earlier `md`, a part to be replaced or of earlier content) instead of having the kernel refuse the whole call (`object.referenced`), and count it in the new answer field `referenced: {count, items: [{id}], moreHidden?, more?}`, also in the answers with `partsMore` and `more`. Information, not an error: a drone treats these answers as before. Section 10.3: `found` means that an e-invoice was read; whether the drone stored its data says the note, and until the target type of the data is settled a drone reports `found` with the note `einvoice.data_not_stored`. Section 10.3: when `rights.denied` occurs and why an account without the profile usually gets `object.not_found` first. No change of the calls for clones (kernel 0.13.0-beta.1): a cloned document gets its own rendering record (`hasMd = false`, its `md` ended) and work (`dms:UnpackPending`, `dms:EInvoicePending`) as a new document does, and appears in the work lists like one; the work, failures and logs of its source are not taken over. The parts a cloned archive brought along are parts of its current content: a query of the same bytes answers `kept`, an upload of such a path `dms.duplicate_part`. A clone is not marked `duplicateOf` its source: a consumer of e-invoice data that must not count one invoice twice tells a clone by its link `clonedFrom` or by the content hash. |
| 0.7.0-alpha.18 (2026-12-26) | No change of the calls. `render` asks for the write right on the record type (`write@dms:RenderRecord`), not on the whole rendering record: a task attached to the record (such as one given up earlier) no longer gives `rights.denied` or `object.not_found`. |
| 0.7.0-alpha.20 (2026-12-26) | Needs kernel 0.13.0-beta.2. No change of the calls. Section 4, [Taking work](#taking-work): event lists for the renderers, `needsMdTextLayerEvents`, `needsMdDoclingEvents`, `needsMdConvertEvents`, `needsMdTextEvents`, `needsMdDoclingAfterEvents`, `needsMdDoclingBacklogEvents` and `needsMdEvents` on rendering records (the work list without the mark of new content) and `contentPendingEvents` on documents, whose events the kernel carries (`GET /v1/filters/{name}/events`), where it answers `filter.not_bindable` for the work lists; a renderer follows them, locks by the work list, and asks the work list in its pauses. The links of the rendering records to their documents are weak references: deleting a document is never refused for its record; a delete while a renderer holds the lock on the record answers the deleter `lock.held` (section 6). |
| 0.7.0-alpha.21 (2026-12-26) | No change of the calls. `render` (an image of the earlier `md`), `addParts` (a part to be replaced) and `finishUnpack` (a part of earlier content) keep an image or part that carries an open task, or a part whose image does, and count it in `referenced` (9.3, 9.4), as they do for live references. |
| 0.7.0-alpha.23 (2026-12-28) | Needs kernel 0.13.0-beta.3. No change of the calls. Name a work list with its module, as this contract does: a lock by filter (`POST /v1/locks {"filter": "@dms:<list>"}`, also `dms:<list>`) and the events of a filter (`GET /v1/filters/dms:<list>/events`) with a name without its module answer 400 `filter.unknown` on that kernel (before: 404 for a lock). |
| 0.7.0-alpha.24 (2026-12-28) | No change of the calls. Unpacking new content again goes through when a part of earlier content is kept for an open task or a live reference (`addParts` and `finishUnpack` name it in `referenced`): the end of the order no longer refuses it with `dms.archive_earlier_parts`. |
| 0.7.0-alpha.25 (2026-12-28) | No change of the calls. `finishUnpack` records the parts of earlier content it leaves in place in `dms:UnpackLog` (`unpackKept`, `unpackKeptMore`); the end of the order lets them pass without asking the kernel, so a part held by a reference (such as a binder's) no longer makes `finishUnpack` fail with `dms.archive_earlier_parts`. Known limit with kernel 0.13.0-beta.3: inside a transaction such a part may be deleted and the transaction refused at `end` (`object.referenced`), see section 9. |
| 0.7.0-alpha.26 (2026-12-28) | No new call shape; archives of more than about 6,000 files need drones 0.7.4 or later (an older drone stops after about one call per 5,000 files). Section 9.4: `finishUnpack` counts 2,000 parts per call (was 5,000), and an archive of more than 500 parts ends in one more call: the call that ends the count writes the log and answers `more` with a `next` that carries `close: true`; the call with that `next` only detaches the work type (bound to the log of its run: `next` carries the log's `at`, and a log whose `partCount`, `byteCount` or `at` differ gives `dms.bad_params`). A drone that follows `more` and `next` as before needs no change. The end of an order or transaction (`checkArchives`) no longer reads the parts the module's carrier created in it: a transaction of 10,000 parts no longer runs out of time at `end` in that hook. |
| 0.7.0-alpha.27 (2026-12-28) | No change of the calls. Fixes 0.7.0-alpha.26: the close (`next` with `close: true`) was always refused with `dms.bad_params`, because the time in `next` was compared with the log's `at` as text and the kernel spells a stored time its own way; the two are now compared as instants. |
| 0.7.0-alpha.28 (2026-12-28) | No new call shape a drone must know: drones 0.7.4 or later need no change. An archive now takes about one `finishUnpack` call per 1,000 files plus two, so drones before 0.7.4 (which allowed only about one call per 5,000 files) may stop on archives of more than about 1,000 files: update the drones first. Section 9.4: `finishUnpack` counts 1,000 parts per call (was 2,000), and for an archive of more than 500 parts the call that ends the count no longer writes the log: it answers `more` with a `next` that carries `counted: true`, and the call with that `next` writes the log and answers the `next` with `close: true` as before, so such an archive takes one call more. A `next` carries exactly one of `after`, `counted` and `close`; a `next` with `counted` and at most 500 `parts` is refused. Fixes `module.timeout` of the call that ended the count of 10,000 parts under load. Section 9.4 also notes that with current kernels the end of an explicit transaction is capped at 300 s: unpack archives of more than about 3,000 files without a transaction (the module's limit stays 10,000 parts). |
| 0.7.0-alpha.29 (2026-12-28) | No change of the calls. `adoptChannel` takes a room that is a folder as well (a room with a kind) as an adopted channel's room. |
| 0.7.0-alpha.30 (2026-12-29) | No change of the calls. Hardening of the links that take one target (client contract, section 3.3, "Links that take one target"); no drone links them. |
| 0.7.0-alpha.31 (2026-12-29) | No change of the calls. Parts of documents and images are guarded when they are linked (client contract, section 3.3, "Parts of documents and images"); the parts and images `addParts` and `render` store are created in the same order as their link and pass. |
| 0.7.0-alpha.32 (2026-12-29) | No change of the calls. Channels with readers deleted along with a whole and readers named twice (client contract, section 2); no drone touches them. |
| 0.8.0-alpha.1 (2026-12-29) | Needs kernel 0.13.0-beta.5. No change of the calls. Binders became folders of the kernel and channel readers a seat of the channel's room (client contract); no drone touches them. Section 2 and 10.2: an e-invoice drone holds the new profile `dms:readsEInvoices`, through the seat `einvoice` of a channel's room or assigned directly (at the root room for every channel); `dms:einvoiceReader` is deprecated and keeps its rights for existing assignments (documented after the release). |
| 0.8.0-alpha.2 (2026-12-29) | No change of the calls. |
| 0.8.0-alpha.5 | Needs kernel 0.13.0-beta.6. No change of the calls. Section 2 and 10.2: the seat `einvoice` is now `einvoiceProcessor` (the update moves its holders); a direct assignment of `dms:readsEInvoices` reads only with the room given, at the module room for every channel `dms` made; an assignment at the root room without a room given (`POST /v1/assignments` at the root, the profiles of `POST /v1/drones`) reads nothing, which the text up to 0.8.0-alpha.4 stated wrongly. The update converts the assignments of `dms:einvoiceReader`. The hint of `rights.denied` in `finishEInvoice` names the seat and `dms:readsEInvoices`. |
| 0.5.4 draft | Split out of the client contract, content unchanged: the profiles `dms:renderer` and `dms:unpacker`, the feature drone, taking work, the `done` answers, `render`, `addParts` and `finishUnpack`, the skip reasons and the adapter overrides of drone operations, and their conformance cases. For the history before the split see the client contract ([section 8](../clients/contract.md#8-contract-history)). |
| 0.6.0-alpha.4 | Known limit documented in section 6: new content of a document fails with `lock.held` while a drone holds the lock on its record; drones keep locks short and release them on `dms.content_changed`. |
| 0.6.0-alpha.5 | Section 4, `addParts`: an entry without `ticket` is a query (`path`, `sha256`, `size`, `mediaType`, `filename`?), answered `kept: true` (confirmed for the current run) or `needsUpload: true`; nothing created or deleted for it; uploads and queries mix in one call of at most 50 entries; an older `dms` refuses a query with `dms.bad_params`, `param` `ticket`. Section 6: new content no longer waits for a drone's lock (the known limit of 0.6.0-alpha.4 is gone): the record is stale, the drone on the earlier content gets `dms.content_changed`, the work lists offer the record by the document's mark `contentPending`, and the next call with the current content resets it. The mark is set and emptied by the module only (`dms.document_managed`). A record taken by the mark for a tool family that does not handle the current media type is answered `done: "content_changed"` (reset, nothing stored), a stale archive inside an unfinished one `done: "archive_waiting"`. Answers of `addParts` keep the order of `parts`; a query's `size` and `mediaType` are checked but not compared, a confirmed part counts with its stored size; a call of queries only resets a stale record and opens an attempt (a new version of the record), one that changes nothing writes nothing; `finishUnpack` `ok` only after every `needsUpload` entry is uploaded. |

## 9. Unpacking since 0.7.0

Contract version **0.7.0** (module 0.7.0-alpha.1 and later), kernel 0.13.0 or later (a pre-release 0.13.0-alpha.1 counts). It
replaces, for unpacking only, what sections 4 to 7 say about `needsUnpack`, `addParts` and
`finishUnpack`; rendering is unchanged. A drone written for sections 4 to 7 does not work against
0.7.0 (its work list is gone) and a drone written for this section does not work against an
earlier `dms` (the list `unpack` is unknown there): switch drones together with the module, and
pause them (`paused` at their drone configuration) while `dms:upgradeStock` brings the stock over.

### 9.1 The state of an archive

The state of the unpacking lies at the archive itself, in two types and one attribute:

| What | Where | Meaning |
|---|---|---|
| `dms:UnpackPending {sha256}` | attached to the archive | work to do: unpack the content with this hash. Attached by `dms` when an archive that is not frozen gets content, by `retry` and by `upgradeStock`; detached by `finishUnpack`. It holds the archive open for freezing (`@noFreeze`). |
| `dms:UnpackPendingFailure` | attached by the kernel | the work failed for good (after the last attempt, or at once with `final`). Resolved in the kernel's failure list. |
| `dms:UnpackLog {sha256, tool, toolVersion?, at, partCount, byteCount, total?, notes?, unpackKept?, unpackKeptMore?}` | attached to the archive | the last unpacking that came through: written by `finishUnpack`. `unpackKept` (since 0.7.0-alpha.25): the ids of the parts of earlier content `finishUnpack` left in place (an open task, a live reference, not proven free, frozen parts inside; at most 200), `unpackKeptMore: true` when there are more or not all were read. The record is not refreshed when a reference or task ends; it is written anew by the next unpacking. |
| `archiveSha256` | each part (and loose part) | the hash of the archive's content the part was stored or confirmed for. A part with another value, or none (stored before 0.7.0), belongs to earlier content. |

At the end of every order the transaction hook `checkArchives` refuses (`dms.archive_without_work`,
`dms.archive_earlier_parts`, 409) to leave an archive with content that is not frozen without its
unpacking (the work type, its failure, or a log of the current content), or without the work type
but with parts of earlier content that the unpacking did not leave in place on purpose (parts with
an open task pass since 0.7.0-alpha.24; parts `finishUnpack` kept for a live reference, named in
`referenced` and recorded in `unpackKept` of the log, since 0.7.0-alpha.25). A drone never meets
these errors when it follows this section.

**Known limit with kernel 0.13.0-beta.3: unpacking inside a transaction.** Inside a drone
transaction (`on` … `end`) that kernel's answer about references does not see a part of earlier
content held only by a protecting reference (such as a binder's `dms:Binder.items`). `addParts`
may then replace such a part and `finishUnpack` delete it, and the kernel refuses the transaction
at `end` with `object.referenced`. From drones 0.7.2 on the drone repeats the unpacking outside a
transaction in the same attempt; with an older drone, set `--unpack-transaction off` (then `retry` the failure), or
remove the reference first. Kernel 0.13.0-beta.4 and later answer inside the transaction as well, and the part is
kept and named in `referenced` there too.

When the kernel's failure list discards a failure (`POST /v1/failures/{id}/dms:UnpackPending/discard`),
it detaches the failure type and `dms:UnpackPending` in one order; `dms` then writes
`dms:UnpackLog` for the current content in the same order (tool `unknown`, the parts of the failed
attempt counted, the note `discarded`). The archive stays out of the list `unpack`; a discard
deletes nothing, its parts stay until a clerk's `retry` or until the archive is deleted. A clerk
who detaches `dms:UnpackPending` directly (clerks may delete it) discards the unpacking the same
way: the log says `discarded`, and nothing appears in the failure list. A log with `discarded` does not hold the archive to rule 2 above.

`dms:UnpackPending` is `@noFreeze`: an order that creates an archive with content and freezes it at
once is refused by the kernel (`object.no_freeze`), because the module attaches the work type in
the same order. Freeze an archive after its unpacking. A module that freezes documents of `dms`
needs `freeze` on every explicit type the document carries, so on `dms:UnpackLog` (and on
`dms:UnpackPendingFailure` while a failure stands) as well as on `dms:Document`.

### 9.2 Taking work

1. **Lock archives** of the named filter `unpack`, a few at a time:
   `POST /v1/locks {"filter": "@dms:unpack", "limit": 5}`. The answer names **archives** (the lock
   is on the work type, and so on the archive): no record to read first. The kernel leaves out an
   archive with an open failure or in its waiting time after a failed attempt; a lock by this
   filter that expires while the work type hangs counts an attempt.

   **Which documents are offered:** only those carrying `dms:UnpackPending`, and only documents of
   an archive media type get it: `application/zip`, `application/x-zip-compressed`,
   `application/x-tar`, `application/gzip`, `application/x-gzip`, `application/x-gtar`,
   `application/x-compressed-tar` and `application/x-7z-compressed`. `dms` goes by the media type
   alone: office and other formats that are ZIP inside but stored with their own media type (such
   as DOCX, ODT, EPUB or JAR) are not offered, and a file stored as `application/zip` is unpacked
   whatever its file name extension.
2. **Read the archive** (`GET /v1/objects/<id>`): `sha256:` followed by the `sha256` of its
   `dms:UnpackPending` (which equals its `content.sha256`) is the `contentHash` of every call.
3. **Upload the files, call `addParts`** in groups of at most 50, then **`finishUnpack`**, each with
   the lock (`I3cm-Lock: lk_…`).
4. **A failed attempt** goes to the kernel, not to `dms`:
   `POST /v1/objects/<id>/fail {"type": "dms:UnpackPending", "message": "…", "final"?: true,
   "tool"?: "…", "toolVersion"?: "…", "log"?: "…"}`, then release the lock. `final: true` for an
   archive that cannot be read (encrypted, damaged, an unknown method, too large for the drone);
   without it the kernel counts the attempt (three in all) and offers the archive again after its
   waiting time. The `message` carries only one of the fixed codes below, never a file name, path
   or other name from the archive; details (such as the entry that failed) go into `log`. Whether a
   failure is `final` is the drone's choice per case; the table gives the usual choice.

   | `message` | Usual `final` | Meaning |
   |---|---|---|
   | `archive.too_large` | yes | beyond the drone's or the operator's size limits (disk, files, nesting depth, memory, CPU time, largest entry the kernel takes), or more parts than `dms` takes in one archive (10,000, with or without a transaction; section 9.4) |
   | `archive.encrypted` | yes | the archive or an entry is encrypted |
   | `archive.unknown_method` | yes | a compression method the drone does not know |
   | `archive.damaged` | yes | the archive cannot be read as a whole |
   | `archive.unsupported` | yes | a format or feature the drone does not handle |
   | `archive.hash_mismatch` | no | the bytes read do not match the `contentHash` (a cut-off download can cause it; after three attempts it ends anyway) |
   | `unpack.crashed` | yes | the unpacker crashed on this archive, e.g. a parser fault |
   | `unpack.killed` | no | the unpacker was killed (signal 9, usually out of memory in the container) |
   | `unpack.timeout` | no | the unpacker ran past its wall time |
   | `unpack.read_refused` | no | the kernel refused to deliver the content (other than 404; a 404 means the archive or its content is gone: release the lock and report nothing) |
   | `unpack.bad_work` | no | the work type or the content names no valid hash (can resolve with the next content) |
   | `unpack.interrupted` | no | the attempt was cut off after parts were sent (connection lost, or before a stop after `dms.bad_params` or `dms.unpack_payload`, 9.5) |
   | `upload.staging_full` | no | the kernel's staging area stayed full for three attempts in a row (the first two times the drone only pauses, without a report) |
   | `dms.too_deep` | yes | answered by `addParts` (9.3); should not occur since 0.7.0-alpha.3 |
   | `dms.container_chain` | yes | answered by `addParts` and `finishUnpack`: the archive contains itself, the chain of archives runs in a circle (9.3) |
   | `dms.nesting_limit` | yes | answered by `addParts` and `finishUnpack`: 32 archives or more above the archive, or parts deeper than 32 levels to delete, a technical limit (9.3) |
5. **Release the lock** after the last call.

**`lock.held`.** A lock on a whole covers its parts: any lock of another holder on an outer
archive (not only a drone's write lock) locks the inner archives and parts below it. Whenever
`addParts` or `finishUnpack` is answered `lock.held` by a lock of another holder, on the archive
or on an archive above it, the drone reads `params.expires` from the answer, releases its own
lock, reports nothing (no `fail`, the attempt is not counted) and waits until that time before it
takes the archive again. A `lock.held` naming the drone's own account is handled as in section 6.

**Two ways to run an unpacking.** Without a transaction, each call of `addParts` and
`finishUnpack` is an order of its own, and the parts of one unpacking are not stored all at once.
Since kernel 0.13.0-alpha.3 (0.13.0-alpha.2 was published without images) a drone may instead run
the unpacking of one archive in one kernel transaction: `POST /v1/transactions`, then `addParts`
and `finishUnpack` with `?transaction=<id>`, then end it. The calls are the same; `dms` needs no
change. The parts, the log and the work of inner archives become visible together when the
transaction ends. Both ways are valid.

**Required order of work, both ways.** A drone of this contract **must**:

1. **Read and check the whole package before the first `addParts`**: that it opens (not encrypted,
   a method the drone knows, not damaged), and that it stays within the drone's and the operator's
   limits (files, bytes, depth). Every such business error goes out as
   `POST /v1/objects/<id>/fail` with `final: true` **before anything is stored**.
2. **After the first `addParts`, report only transient failures** (a timeout, a lost connection):
   `fail` without `final` (in a transaction also the final cases of rule 5 below); a `lock.held` is never reported, see the paragraph above. The kernel offers the archive again after its waiting time.
3. **On a retry, query first**: send the entries without `ticket` (with `sha256`) and upload only
   those answered `needsUpload`; parts stored by an earlier attempt are answered `kept`.

**Rules for an unpacking in a transaction:**

1. **Any error of `dms` aborts the transaction**, except the temporary conflicts `lock.held`,
   `order.retry`, `tenant.busy` and `value.reserved`. That includes `dms.duplicate_part`: the
   drone starts the unpacking again in a new transaction (or without one).
2. **A ticket belongs to the transaction after its first use.** After a lost answer, send the entry
   again as a query (no `ticket`, with `sha256`), never the ticket again (`ticket.invalid`).
3. **Report `fail` only after the transaction was rolled back or aborted**: while it is open the
   archive is write-locked by it.
4. **Mind the kernel's object limit per transaction** (100,000 by default). It counts the rendering
   records the content hook makes for the parts as well, about two objects per renderable part:
   check the package against about half of the limit before the first `addParts`, and against
   the limit of 10,000 parts in one transaction (section 9.4).
5. **Map the transaction's end to the failure report:** `tx.too_large` is `archive.too_large`
   (final), `tx.expired` is `unpack.timeout` (not final). An abort by an error of `dms` is handled
   as this contract says for that error outside a transaction (`dms.container_chain` and
   `dms.nesting_limit` final, `dms.content_changed` not reported). Any other abort is
   `unpack.interrupted` (not final).
6. **Inner archives of one tree are expected to run one after another:** the transaction locks the whole, so a
   drone working on another archive of the same tree meanwhile gets `lock.held` (handled as above).

**Known limit without a transaction:** the parts of a failed attempt stay stored and visible until a
retry of the drone completes the unpacking (which keeps them, or deletes those of other bytes). A
discard deletes nothing: the parts stay, under the log with the note `discarded`; only a clerk's
`retry` (which starts the unpacking again) or deleting the archive removes them. The calls of one
unpacking are bound together by the drone's lock and by `contentHash`. In a transaction, an
aborted or rolled-back attempt leaves nothing behind.

### 9.3 `addParts`

```json
{"id": "<archive id>", "contentHash": "sha256:<hex>", "tool"?: "…", "toolVersion"?: "…",
 "parts": [{"ticket"?: "tk_…", "mediaType": "text/plain", "path": "dir/a.txt",
            "size": 1234, "filename"?: "a.txt", "sha256"?: "<hex>"}]}
```

Answer: `{"parts": [{"path", "id"} | {"path", "id", "kept": true} | {"path", "needsUpload": true}],
"replaced"?: n, "referenced"?}`, in the order of `parts`; or `{"id", "partsDeleted", "partsMore":
true, "referenced"?}`: parts of earlier content were deleted and nothing else was written; send the
same call again (a new key). Since 0.7.0-alpha.16 a part to be replaced that a live object of
someone else points at (a task that concerns it, a binder that holds it) is not deleted: it stays
beside the new part of its path, with its earlier `archiveSha256`, and is counted in `referenced:
{count, items: [{id}], moreHidden?, more?}` (client contract, section 3.1); the call goes through. `finishUnpack`
meets it again among the parts of earlier content. Since 0.7.0-alpha.21 the same holds for a part
that carries an open task (`tasks:Open`, or a task part not `done` or `cancelled`), or whose image
does.

The rules of the entries (paths, file names, queries without `ticket`, at most 50) are those of
section 4. What is new: `contentHash` is required; a part is matched by its path and by its
`archiveSha256`:

| The archive has for the path | Upload | Query (`sha256`) |
|---|---|---|
| nothing | created with `archiveSha256` of the current content | `needsUpload` |
| a part of the current content | `dms.duplicate_part` | same bytes: `kept`; other bytes: `dms.duplicate_part` |
| a part of earlier content, same bytes, not frozen | `kept` (confirmed: its `archiveSha256` becomes the current hash) | `kept` (confirmed) |
| a part of earlier content, other bytes, not frozen | the part is deleted with its own parts and replaced (`replaced`) | `needsUpload` |
| a frozen part | same bytes: `kept`; other bytes: `dms.duplicate_part` | same bytes: `kept`; other bytes: `dms.duplicate_part` |

**A frozen part with other bytes.** `dms.duplicate_part` refuses the whole call of `addParts`, not
only the entries named in `params.existing`. The drone sends the other paths of the call again
without those. `params.existing` also names parts of the current content, which an upload meets
whatever their bytes; so the drone queries first (9.2, rule 3 of the required order) and notes only
the paths a **query** answered as conflicting frozen parts, not every path in `params.existing`.
For each such path it finishes with `finishUnpack` `ok` and a note
`{"code": "part.kept_other_bytes", "path": "<path>", "id": "<id of the part kept>"}`: the frozen
part stays as it is, and the log says that the archive holds other bytes for that path.

An archive among the new parts gets its own `dms:UnpackPending` at once and comes into the list
`unpack`; nothing waits for the outer archive. `dms` sets no limit of its own on the parts of an
archive or on a tree of archives; the drone keeps its own limits (and reports an archive beyond
them as a final failure). How deep archives nest has one technical limit: an archive with 32
archives above it (counted along `container` and `containerOf`) gets no `dms:UnpackPending` and
does not come into the list `unpack`: it gets a `dms:UnpackLog` of its content with no parts, the
tool `unknown` and the note `archive.nesting_limit` (since 0.7.0-alpha.7). Work armed otherwise
(a clerk's `dms:retry`) is refused with `dms.nesting_limit` (final). It is no limit of the business but comes from replacing and deleting
parts: the walk that deletes the parts of an archive follows at most 32 levels, and each loose part
on the way costs the kernel one of its 16 rounds of hooks when the outermost archive is deleted.

**Below the fourth level.** The kernel nests parts at most four levels below the outermost archive.
`dms` counts the level of the archive along `container` up to the first `containerOf` or the
outermost archive; the files of an archive at the fourth level (or deeper) are stored as **loose
parts**: `containerOf` points to the archive they came from, `looseOf` names it, and they lie in
the rooms of the outermost archive of the chain, so whoever reads that archive reads them. A loose
part is a whole of its own: the files of an archive among them are parts again, four levels deep.
For the drone nothing changes: the same calls, the same answers.

**An archive that contains itself.** A new part whose content is that of the archive or of an
archive above it gets no `dms:UnpackPending` (it would be unpacked without end) and does not come
into the list `unpack`: it gets a `dms:UnpackLog` of its content with no parts, the tool `unknown`
and the note `archive.recursive`. `finishUnpack` of the outer archive adds the note
`{"code": "archive.recursive", "path": "<path>"}` to its log for each such part. An archive whose
chain of archives above runs in a circle (an archive met twice) contains itself as well and gets
the same log; work armed otherwise is refused with `dms.container_chain` (final,
`params.note: "archive.recursive"`). When such a part is kept for new content of the outer archive
and no longer contains itself, `dms` detaches its log and gives it `dms:UnpackPending`: it comes
into the list `unpack` like any new archive. Since 0.7.0-alpha.7 `finishUnpack` of the outer
archive also adds `{"code": "archive.recursive", "path": "<path>"}` for each part that carries the
log `archive.recursive` from a circle, and `{"code": "archive.nesting_limit", "path": "<path>"}`
for each part that carries the log `archive.nesting_limit`.

| Status | Error | Class, reason | Note |
|---|---|---|---|
| 200 | `done: "document_gone"` | `done` | before 0.7.0-alpha.10 only: the archive was deleted; since then a gone archive is 404 `object.not_found` ([Gone documents](#gone-documents)) |
| 200 | `done: "no_content"` | `done` | the archive's content was removed; its work type was detached unless a failure of the kernel is open (9.4) |
| 400 | `dms.bad_params` (also without `contentHash`) | `stop` | — |
| 403 | `rights.denied` | `stop` | the account lacks `write` on `dms:UnpackPending` or `derive` |
| 404 | `object.not_found` (`params: {id}`, no hint) | `done`, release the lock | since 0.7.0-alpha.10: the archive cannot be read, the same answer for an unknown id, a deleted archive and one the account may not read, asked before the rights and the state; a drone with the unpacker profile reads every archive, so for it the archive is gone ([Gone documents](#gone-documents)) |
| 409 | `dms.content_changed` | `skip`, `content_changed` | new content: release the lock; the archive comes back with the new hash |
| 409 | `lock.held` (another holder) | release the own lock, report nothing, wait until `params.expires` | a lock on the archive or on an archive above it covers its parts (9.2) |
| 409 | `dms.unpack_closed` | `skip`, `unpack_closed` | the archive carries no work type (unpacked meanwhile, or never up) |
| 409 | `dms.failure_open` | `skip`, `unpack_closed` | the kernel's failure stands |
| 409 | `dms.duplicate_part` | `stop` for the entries named in `existing`; send the rest again | the whole call is refused, nothing of it is stored |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive` | — |
| 422 | `dms.container_chain` | report the attempt to the kernel as `final` | `addParts` and `finishUnpack`: the archive contains itself, the chain of archives runs in a circle (an archive met twice; `params.note: "archive.recursive"` since 0.7.0-alpha.7); before 0.7.0-alpha.3 also a chain deeper than 16, before 0.7.0-alpha.7 also parts deeper than 32 levels to delete |
| 422 | `dms.nesting_limit` | report the attempt to the kernel as `final` | `addParts` and `finishUnpack`, since 0.7.0-alpha.3: 32 archives or more lie above the archive (`params.length`, `params.max`); since 0.7.0-alpha.7 also parts deeper than 32 levels to delete (`params.max`); a technical limit of replacing and deleting parts, not a business limit |
| 422 | `dms.too_deep` | report the attempt to the kernel as `final` | should not occur since 0.7.0-alpha.3: below the fourth level `dms` stores loose parts. Kept for the case that the kernel still refuses parts as nested too deep (`partOf.too_deep`); before 0.7.0-alpha.3 an archive at the fourth level ended with it |

### 9.4 `finishUnpack`

```json
{"id": "<archive id>", "contentHash": "sha256:<hex>", "outcome": "ok" | "empty",
 "tool"?: "…", "toolVersion"?: "…", "total"?: 12, "md"?: "…",
 "notes"?: [{"code": "link.skipped", "path"?: "…", "id"?: "…", "count"?: 3}], "note"?: "…",
 "next"?: {…}}
```

Answer: `{"id", "parts", "bytes", "partsDeleted"?, "partsKept"?, "referenced"?}` (done), or one of
the two answers that ask for the same call again (each may carry `referenced` too). Since
0.7.0-alpha.16 a part of earlier content that a live object of someone else points at stays, as a
frozen one does, and is counted in `referenced: {count, items: [{id}], moreHidden?, more?}` of
the call that met it (client contract, section 3.1); it is not in `partsKept`, which counts frozen
parts. Since 0.7.0-alpha.21 the same holds for a part of earlier content that carries an open task,
or whose image does. `partsMore` is answered only by a call that deleted something: when the referenced parts
fill every page of candidates the call may ask (up to four), the call goes on as if no parts of
earlier content were left, with `referenced.more: true`:

- `{"id", "partsDeleted", "partsMore": true}`: parts of earlier content were deleted (at most 50
  objects per call) and nothing else was written; send the same call again.
- `{"id", "more": true, "next": {…}, "counted", "partsDeleted"?}` (since 0.7.0-alpha.11): the
  parts of the current content are being counted, 1,000 per call (2 pages of 500; 2,000 up to
  0.7.0-alpha.27, 5,000 up to 0.7.0-alpha.25); `counted` is the number so far, `partsDeleted` the
  parts of earlier content deleted so far. Send the same call again with `next` set to the
  answer's `next`, unchanged, until an answer comes without `more`; the last answer's
  `partsDeleted` is the sum over these calls. The content of `next` is the module's own state: a
  drone neither reads nor changes it: `counted` in the answer is the number of parts counted so
  far, while inside `next` it is a flag (`counted: true`); `next` is opaque and goes back
  unchanged. For an archive of at most 500 parts the call that ends the
  count writes the log and ends the work. For an archive of more than 500 parts the work ends in
  two more answers with `more`: the call that ends the count writes no log (since
  0.7.0-alpha.28; its `next` carries `counted: true`), the call with that `next` counts nothing
  and writes the log and the table of contents (its `next` carries `close: true`, since
  0.7.0-alpha.26), and the call after it only detaches the work type, so that the kernel's checks
  after the detach have a call of their own. When the call that ends the count finds no new part
  (the page before was full, this one is empty), it writes the log itself and its `next` carries
  `close: true`: an answer whose `counted` did not grow always carries `close`. Repeating a call
  with the same `next` (after a lost answer) gives an equivalent answer: its `partsDeleted` may
  count only what the repeat deleted, and a repeated call that writes the log writes it again with
  a new `at` (the close is bound to the newest log, so use the `next` of the newest answer); a
  repeated closing call after a lost answer meets the closed archive (`dms.unpack_closed`), as a
  repeated last call always did. Every call looks for parts of earlier content first and deletes them, and
  `empty` is checked against the parts the archive has, whatever `next` says. A `next` of other
  content is refused with `dms.bad_params` (`param: "next"`); start again without it. Send no
  `addParts` for the archive between these calls: parts stored meanwhile may be missed by the
  count.
- **A drone must know `more` before the module is updated to 0.7.0-alpha.11.** A drone that takes
  any 200 answer of `finishUnpack` as done releases its lock after the first `more`; the archive
  keeps `dms:UnpackPending` and comes back in the list `unpack`, and the drone takes it again,
  over and over, without a failure the kernel counts. Update the unpacking drones first, then the
  module.

The kernel's limit for module code (10 s, `module.timeout`) bounds each call on its own, also
inside a transaction, where every call joins it. Up to 0.7.0-alpha.10 `finishUnpack` read every
part of the archive one by one to find those of earlier content and counted at most 10,000 parts
in one call (the note `count.partial` beyond): from about 1,500 parts it ran out of time. Since
0.7.0-alpha.11 the parts of earlier content are found by a query and only they are read, and the
count goes in steps (1,000 parts since 0.7.0-alpha.28, 2,000 since 0.7.0-alpha.26, 5,000 before:
on a slow host a step of 5,000 took 6 to 10 s, and under load a step of 2,000 up to 14 s): an
archive of 10,000 parts takes twelve calls to finish (ten counting steps, the log, the detach;
when the last page of the count is full and the kernel still answers a `next`, the call after it
finds no new part and writes the log itself, so the number of calls stays the same), each with a bounded cost (at most 2 queries of 500 parts and the search for earlier
parts; the call that writes the log no count query, the closing call no query), and nothing is
written but the deletions of earlier parts until the log. Up to 0.7.0-alpha.27 the call that
ended the count also wrote the log and the table of contents, and at 10,000 parts it took 12.4 s
under load and failed with `module.timeout`. Inside a transaction the calls add no objects beyond the deletions, the log,
`md` and the detach.

**Limit: at most 10,000 parts per archive, with or without a transaction** (the module's limit,
since 0.7.0-alpha.14; 25,000 without a transaction before; on kernels before 0.13.0-beta.4.1 a
transaction holds far fewer, see the last point below). The last call's order detaches `dms:UnpackPending`,
and up to kernel 0.13.0-alpha.3 the kernel checks every part of the archive again after a detach
on it, in two steps, neither in the module's hands. The first runs before the module's hooks
and counts against the 10 s, which run from the start of the request and are checked only while
module code runs: when the kernel's step takes them up, the next module code (the hook
`dms:checkArchives`) is stopped with `module.timeout`, however little it does itself. The second
runs after the hooks and is not bounded by the 10 s, but adds to the call's wall time. Measured,
the last call took 11 s of wall time at 5,000 parts, 22 s at 12,000 and 33 s at 30,000 (both
steps together, the first still within the 10 s), and at 50,000 the first step alone passed the
10 s and the call failed with `module.timeout`. The archive then keeps `dms:UnpackPending` and no
log, and every repeat fails the same way. These numbers come from a tenant without other archives:
the cost of the kernel's checks grows with the size of the tenant, not only of the archive. On a
tenant already holding about 45,000 parts of other archives, 25,000 parts without a transaction
failed three times out of three (`module.timeout` in the hook `dms:checkArchives` after 11 to
15 s), 15,000 passed twice (the last call 27.6 s), and 10,000 inside one transaction passed (its
end 170 s). So:

- a drone counts the files of the archive itself (each inner archive counts on its own) and
  reports `archive.too_large` (section 9.2, final) for more than 10,000, before it uploads
  anything;
- a drone that went past the limit anyway and gets `module.timeout` from the last call of
  `finishUnpack` reports `archive.too_large` (final), not a timeout;
- the HTTP client of a drone waits at least 60 s for the last call of `finishUnpack`, whatever
  the size of the archive;
- inside a transaction the same work runs at the transaction's end, where the kernel gives each
  hook its own 10 s: the end of a transaction of 5,000 parts took 68 s on an empty tenant, of
  10,000 parts 170 s on the tenant above (earlier measurements; for current kernels see the next
  point). The module's limit inside a transaction is the same as without one, 10,000 parts, and a
  drone waits at least 300 s for the end of a transaction.
- **Large archives and the end of a transaction (operational note).** Kernels before 0.13.0-beta.4.1
  cap the end of an explicit transaction at 300 s, the kernel's own work after the hooks included:
  there a transaction holding an archive of more than about 3,000 files is expected to fail at its
  end, so a drone unpacks such an archive without an explicit transaction. From kernel
  0.13.0-beta.4.1 the cap counts module code only, and the detach of `dms:UnpackPending` no longer
  grows with the parts. Measured there with 10,000 files under load: inside one transaction 12
  calls of `finishUnpack` (4.6 to 12.7 s of wall time each), the end of the transaction after
  122 s, the whole unpacking 2,598 s; without a transaction the counting calls took 0.3 to 0.5 s
  and the close 1.4 s. The module's limit of 10,000 parts stays; the transaction's own deadline
  (3,600 s) now bounds a slow upload.

The limit goes up once the kernel's detach no longer checks every part of the whole.

Since 0.7.0-alpha.26 two costs of the module's own are gone from these numbers. The check at the
end of an order (`checkArchives`) read every document the order changed, also every part the
order created: at the end of a transaction of 10,000 parts that was 10,000 reads, and on a slow
host the hook ran out of time after six to ten minutes. It no longer reads a document that the
module's carrier created alone in the order (each `addParts` order no longer reads its 50 new
parts either). And the last call of `finishUnpack` of a large archive does nothing but the
detach: on a slow host the counting calls of 5,000 parts took 6 to 10 s and the last call ran out
of time at 10,000 parts. The kernel's own checks after the detach (above) remain, and the limit
of 10,000 parts stays until they are measured again.

- `ok`: every file of the archive is a part (all `needsUpload` entries uploaded); `md` is the table
  of contents. `empty`: the archive holds no files; refused when it has parts of the current content.
- The parts and loose parts of earlier content (another `archiveSha256`, or none) are deleted first,
  frozen ones kept (`partsKept`). Since 0.7.0-alpha.11 they are found by `archiveId`, as `dms`
  stores every part.
- Then, in one order: `dms:UnpackLog` written with the hash, the tool (`unknown` when none is
  named), the time, the parts and bytes of the current content as `dms` counts them, `total` and the
  notes (at most 100; `note`, the deprecated free text of section 4, becomes one note whose code is
  `archive.encrypted` or `archive.limit` when the text starts with that reason, else
  `legacy.note`, and is not added when 100 notes are given or its code is already among them; the
  text itself is not kept, since 0.7.0-alpha.2, and 0.7.0-alpha.1 took the text
  up to the first `:` or `;` as the code); `md`; `dms:UnpackPending` detached. The archive leaves
  the list. Send `notes` with fixed codes instead of `note`; never put a name or path from the
  archive into a code.
- `failed` and `skipped` are refused (422 `dms.unpack_outcome`, `stop`): report a failure to the
  kernel (9.2, step 4). There is no `tries` in the answer: the kernel counts.
- **Notes** are `{code, path?, id?, count?}`: `code` 1 to 100 characters, `path` the path in the
  archive, `id` a part, `count` a non-negative integer (other values are `dms.bad_params`). At most
  100 notes are taken; a drone with more sends the first 99 and one summary note
  `{"code": "link.skipped.more", "count": n}` with the number `n` of the notes left out. A frozen
  part kept with other bytes is noted as `part.kept_other_bytes` (9.3); `dms` adds
  `archive.recursive` with the path of each part whose content is that of the archive or of an
  archive above it, and since 0.7.0-alpha.7 also of each part with the log `archive.recursive`
  from a circle, and `archive.nesting_limit` with the path of each part with that log (9.3).
  Other notes are fixed codes
  of the drone's own (lower case, dots, underscores; never a name or path from the archive), for
  example `archive.zero_blocks` for an input of zero blocks only that was read as an empty tar.
- **An archive whose content was removed** (not an empty archive, which is `empty`): one call of
  `finishUnpack` or `addParts` is answered `done: "no_content"`, and `dms` takes
  `dms:UnpackPending` off the archive itself, but only when no failure of the kernel is open;
  otherwise the work type stays until the failure is resolved in the failure list. The detach can
  be answered `lock.held` (another holder's lock on the archive or above it), handled as in 9.2.
  After `done` the drone releases its lock and reports nothing.

The errors are those of `addParts`, and 422 `dms.unpack_outcome`, `dms.unpack_payload` (`stop`).

### 9.5 After the drone

- **`dms.bad_params` or `dms.unpack_payload` after parts were stored** (an earlier `addParts` of
  this attempt answered): the drone reports a failure to the kernel **without** `final`
  (`POST /v1/objects/<id>/fail`, 9.2 step 4), releases its lock, and then **the whole drone
  stops**: it takes no more work until it is fixed. The error is the drone's own; the kernel offers
  the archive again after its waiting time.
- **`rights.denied`** means stop: the account lacks a right that only an administrator can give;
  the drone releases its lock and takes no more work of this kind until its profile is fixed.
  Except under a protection: see the known limit under "Protected rooms" (a right only inside a
  protected room gives `rights.denied` too, for a while).
- **New content** of an archive moves its work type to the new hash (or attaches it); the parts of
  the earlier content stay until the next unpacking keeps the unchanged ones and deletes the others.
  While a drone holds its lock on the archive, new content cannot arrive: the drone's lock lies on
  the archive itself (the work type is a part of it), so the writer of the content gets `lock.held`
  until the drone releases the lock or it expires (client contract, section 6). A drone therefore
  meets `dms.content_changed` only when the content changed outside its lock (for example after its
  lock expired); it releases the lock, and the archive comes back with the new hash. Before 0.7.0
  new content did not wait for the drone (section 6).
- **A failure for good** stays until someone with the right resolves it in the kernel's failure list
  (`POST /v1/failures/{id}/dms:UnpackPending/retry` or `…/discard`). `dms:dismiss` with `what:
  "unpack"` is refused since 0.7.0 and names these routes. The failure stays when the archive gets new
  content meanwhile: `dms` cannot detach a type only the kernel writes, so the archive with new
  content is not unpacked until the failure is resolved in the failure list (`retry` there takes the
  failure off and the work type, moved to the new content, comes back into the list). A discard
  writes the log of the current content (9.1).
- **`retry` with `what: "unpack"`** deletes the parts (in batches, `more: true`), then attaches the
  work type for the current content, detaches the log and ends `md`; it refuses an archive with an
  open failure (`dms.failure_open`) and a frozen archive (`dms.archive_frozen`).
- **Frozen archives** are not unpacked: they get no work type. Archives frozen before 0.7.0 keep
  their parts and their unpacking record of an earlier version, read only.

## 10. Reading e-invoices

Since module 0.7.0-alpha.15, in a **first form**: the calls below may still change before 0.7.0.
`dms` keeps only the state of the work. Reading an e-invoice (an XML invoice, or one embedded in a
PDF) is the drone's work, and **the data it reads is no type of `dms`**: the drone writes it into
the type of the module that keeps invoice data (for example a procurement module's invoice data type, which also decides which account may write it), attached to the
document, with its own rights in that module. `dms` neither reads nor checks that data.

### 10.1 Which documents get the work

| What | Where | Meaning |
|---|---|---|
| `einvoiceDetection` | attribute of `dms:Channel` | the switch: when `true`, documents of the channel get the work with each new content. Off by default (absent). Set with `createChannel`, or by a channel admin at a channel `dms` made and by the owning module's carrier at an adopted channel (client contract). |
| `dms:EInvoicePending {einvoiceSha256}` | attached to the document | work to do: read the content with this hash. It holds the document open for freezing (`@noFreeze`). |
| `dms:EInvoicePendingFailure` | attached by the kernel | the work failed for good (after the last attempt, or at once with `final`). Resolved in the kernel's failure list (failure context `dms:einvoice`). |
| `dms:EInvoiceLog {einvoiceSha256, einvoiceOutcome, einvoiceAt, einvoiceTool, einvoiceToolVersion?, einvoiceNotes?}` | attached to the document | the last reading that came through: written by `finishEInvoice`. |

`dms` attaches the work when a document that is not frozen gets content of the media type
`application/xml`, `text/xml` or `application/pdf` and lies in a channel whose switch is on: the
document links the channel (`channel`) or lies in the channel's own room (documents that another
module stores into a channel it adopted lie there without the link). The choice is coarse on
purpose: a PDF without an embedded invoice ends with the outcome `none`. New content moves the
work to the new hash; a log of the current content means the work is done, and the same bytes
written again get no new work. With the switch off, or with another media type, new content takes
the work of the earlier content off. Turning the switch on gives documents already stored no work
(a clerk starts them one by one with `retry`, `what: "einvoice"`); turning it off takes no work
off: what is attached stays until it is finished or started again.

### 10.2 Taking work

The drone reads only the rooms where it holds its profile: since 0.8.0 the rooms of the channels
where it holds the seat `einvoiceProcessor` (`dms:readsEInvoices`; up to 0.8.0-alpha.4 the seat
`einvoice`), or the room of a direct assignment of that profile made with the room given (at the
module room `dms`: every channel `dms` made). An assignment without a room given, which is what
`POST /v1/assignments` at the root room and `POST /v1/drones` make, reads nothing (section 2). An
existing assignment of the deprecated `dms:einvoiceReader` acts at the room of its assignment
until the update converts it. A document in the list that lies in no room the drone reads (work a clerk started with
`retry` outside those rooms) cannot be locked or read by it; a clerk takes such work off with
`dismiss` (10.4), or the administrator assigns the profile there too.

1. **Lock documents** of the named filter `einvoice`:
   `POST /v1/locks {"filter": "@dms:einvoice", "limit": 5}`. The kernel leaves out a document with
   an open failure or in its waiting time after a failed attempt; a lock by this filter that
   expires while the work type hangs counts an attempt.
2. **Read the document** (`GET /v1/objects/<id>`) and its content: `sha256:` followed by the
   `einvoiceSha256` of its `dms:EInvoicePending` is the `contentHash` of `finishEInvoice`.
3. **Write the invoice data** into the other module's type, with the drone's rights there, when an
   e-invoice is found. That write is the other module's business; `dms` does not take part in it.
4. **Call `finishEInvoice`** with the lock (`I3cm-Lock: lk_…`), then **release the lock**.
5. **A failed attempt** (the drone could not finish, for a reason that may pass) goes to the
   kernel, not to `dms`: `POST /v1/objects/<id>/fail {"type": "dms:EInvoicePending",
   "message": "…", "final"?: true}`, then release the lock. Without `final` the kernel counts the
   attempt (three in all). The `message` carries a fixed code (such as `einvoice.timeout`,
   `einvoice.read_refused`), never a name or a value from the document. An invoice that cannot be
   read is no failed attempt: it is the outcome `failed` of `finishEInvoice`.

While the drone holds its lock, new content of the document cannot arrive (the writer gets
`lock.held`): keep the lock short.

### 10.3 `finishEInvoice`

```json
{"id": "<document id>", "contentHash": "sha256:<hex>", "outcome": "found" | "none" | "failed",
 "tool"?: "…", "toolVersion"?: "…",
 "notes"?: [{"code": "einvoice.invalid", "path"?: "…", "id"?: "…", "count"?: 1}]}
```

Answer: `{"id", "outcome"}`, or `{"id", "done": "no_content"}`.

- `found`: an e-invoice was read. Whether the drone stored its data says the note: until the
  target type of the data is settled, a drone reports `found` with the note
  `einvoice.data_not_stored`. `none`: the content holds no e-invoice (note `einvoice.none` if
  wanted); `failed`: it holds one that cannot be read, such as one that is invalid (note
  `einvoice.invalid`). All three are final results of the reading.
- In one order: `dms:EInvoiceLog` written (attached or replaced) with the hash, the outcome, the
  time, the tool (`unknown` when none is named) and the notes (attributes `einvoiceSha256`,
  `einvoiceOutcome`, `einvoiceAt`, `einvoiceTool`, `einvoiceToolVersion`, `einvoiceNotes`), and `dms:EInvoicePending`
  detached. The document leaves the list.
- **Notes** as in `finishUnpack` (9.4): at most 100, `{code, path?, id?, count?}`, fixed codes of
  the drone (lower case, dots, underscores), never a name or value from the document.
- **Read first**: an id the caller cannot read (unknown, deleted, or not readable for it) is
  `object.not_found` (404) before anything else; a drone with its profile reads it as `done`.
  Then, while the document carries the work type, `write` on it (`rights.denied`), also before
  the answer for removed content.
- A document whose content was removed is answered `done: "no_content"`, and `dms` takes the work
  type off (not while a failure is open).

| Error | Status | Drone |
|---|---|---|
| `object.not_found` | 404 | done: release the lock, report nothing |
| `dms.einvoice_closed` | 409 | done, final: the reading was closed (also a repeat after a lost answer) or the document is not up for reading; release the lock, report nothing |
| `dms.content_changed` | 409 | the content changed outside the lock; release the lock, report nothing: the document comes back with the new hash |
| `dms.failure_open` | 409 | the kernel's failure stands; release the lock, report nothing |
| `rights.denied` | 404 | stop: the account reads the document but lacks `write` on `dms:EInvoicePending`. Under a protection it may only be temporary (a right that lies only in a protected room, the document also in a free room): see the known limit under "Protected rooms" before stopping. Rare with profiles: an account without `dms:readsEInvoices` (or the deprecated `dms:einvoiceReader`) usually cannot read the document either and gets `object.not_found` first (and `filter.unknown` on the list `einvoice`), which a drone also takes as a reason to stop when it repeats for every document |
| `dms.bad_params` | 400 | stop: the drone's own error (`outcome`, `contentHash`, `notes`) |
| `lock.held` | 409 | another holder's lock: release the own lock, report nothing, wait until `params.expires` |

### 10.4 After the drone

- **A failure for good** stays until someone with the right resolves it in the kernel's failure
  list (`POST /v1/failures/{id}/dms:EInvoicePending/retry` or `…/discard`). A discard takes the
  failure and the work off and writes no log (unlike unpacking): the same bytes written again then
  get the work again. `dms:dismiss` with `what: "einvoice"` is refused then (`dms.not_given_up`)
  and names these routes.
- **New content while a failure stands** moves the work type to the new hash, but the document is
  not read until the failure is resolved in the failure list: the kernel leaves a document with an
  open failure out of the list `einvoice`, and `dms` cannot take off the failure type, which only
  the kernel writes.
- **`dismiss` with `what: "einvoice"`** (the callers of `retry`) takes the work off when no failure
  is open: `dms:EInvoicePending` is detached, no log is written, and the answer is
  `{"id", "dismissed": true}`; without the work type it is `dms.einvoice_closed`. New content brings
  the work back as 10.1 says.
- **`retry` with `what: "einvoice"`** (a clerk in a room of the document, or
  `dms:preparationResponsible`) attaches the work for the current content and takes the log off,
  whatever the channel's switch says; it refuses an open failure (`dms.failure_open`), a frozen
  document (`dms.einvoice_frozen`, 409) and another media type (`dms.not_einvoice_media`, 422).
- **Freezing**: a document cannot be frozen while it carries the work type. A module that freezes
  documents of `dms` needs `freeze` on `dms:EInvoiceLog` (and on `dms:EInvoicePendingFailure`
  while a failure stands) as well as on `dms:Document`.
