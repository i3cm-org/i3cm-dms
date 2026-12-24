# Drone contract of `dms`

> **Status: Draft.** This page is a proposal for review. It describes module 0.5.3 as released;
> nothing here changes the module's behaviour. Until it is accepted, the operations reference
> ([../developer/operations.md](../developer/operations.md)) remains the authority, and where the
> two differ, the code of 0.5.3 decides.

This contract says what a drone of the module `dms` sends and how it reads each answer. A drone
finds the gaps in the named work lists of `dms`, does the work itself (rendering, unpacking) and
writes the results back through the operations of this page. How to write one is explained in
[../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md).

Clients that bring items in (ingesters) and admin clients have a contract of their own, the
client contract ([../clients/contract.md](../clients/contract.md)). An ingester never needs this
page.

## 1. Scope and versioning

This contract has the same version, call shape, answers and preflight as the client contract
([section 1](../clients/contract.md#1-scope-and-versioning)): contract version **0.5.3**, kernel
0.12.4 or later, `POST /v1/modules/dms/ops/<operation>`, errors in the kernel's error envelope.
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
| `dms:unpacker` | drone | read documents everywhere, `derive` on documents, read and write unpacking records in the work room. Can place up to 10,000 parts per outermost archive: give it to trusted agents only. |

## 3. Feature set drone

| Feature | Operations | Kernel parts used |
|---|---|---|
| **drone** | `render`, `addParts`, `finishUnpack` | named filters, locks (`POST /v1/locks`, `I3cm-Lock`), upload tickets |

The feature **drone** is used by drones only. Its skip reasons describe the drone's own work list,
not the state of a stored item. Storing never waits for a drone: a client that stores documents is
done as soon as `dms` has accepted them
([3.0](../clients/contract.md#30-storing-never-waits)).

## 4. Operations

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
| `needsUnpack` | unpacking | — (`addParts`, then `finishUnpack`) |

A record leaves its list when a call stores a result, and comes back when the document gets new
content or a clerk calls `retry`. A failure (`outcome: "failed"`) keeps it in the list until the
third failed try of the same family.

### `done` answers

`render`, `addParts` and `finishUnpack` answer a settled matter with success and `done`. Nothing of
the call was stored; the item is `done`:

| `done` | Meaning |
|---|---|
| `document_gone` | the document was deleted; the module deleted its records |
| `md_present` | `render`: the document had `md` although its record said otherwise; the record was corrected |
| `no_content` | `render`: the document's content was removed; its rendering record was deleted. From 0.5.4 also `addParts` and `finishUnpack`: the archive's content was removed; its unpacking record was deleted, parts already stored stay |
| `content_changed` | since 0.6.0-alpha.5, `render`: the record was taken by the mark of new content (section 6) for a tool family that does not handle the document's current media type (a PDF's text layer for what is a DOCX now); the record was reset for the current content, and it comes back in the list of the right family |
| `archive_waiting` | since 0.6.0-alpha.5, `addParts` and `finishUnpack`: a stale record (new content, section 6) of an archive inside an archive that is not finished; the record was reset with `waiting`, and the archive comes back when the outer one is finished |

A gone document **whose records are already deleted** (for example the repeat of a call that
answered `document_gone`) answers `object.not_found` (404) instead: read it as `done` when the call
repeats one that answered `document_gone`, else as `skip`, `not_found`.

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

Answer: `{"id", "tries", "imagesKept"?}` or `{"id", "done"}`.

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
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |
| 404 | `rights.denied` | base: `skip`, `rights_denied`; an account without the renderer profile reaches the stop threshold | — |
| 400 | `module.timeout` | `retry` 2 or 3 times, then `skip`, `timeout` | yes |

### `addParts`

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
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |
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
`Idempotency-Key` until the answer has no `partsMore`. `failed` deletes nothing, and since
0.6.0-alpha.6 neither does `skipped` with the note `archive.limit` (the note's id before the first
`:` or `;`, so `archive.limit; not taken: big.bin` counts): an attempt that stopped at the
limit (`dms.too_many_parts`) never asked for the later parts. Those parts stay until a later
attempt deletes them or a clerk calls `retry`; the record's counts cover the parts of the current
run only. Known limit: an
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
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |

## 5. Skip reasons of drone operations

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
| `unpack_stale` | `dms.unpack_stale` | parts of earlier content are still to be cleared | pending: a clerk calls `retry` |
| `unpack_closed` | `dms.unpack_closed` | the attempt was closed already | final |
| `waiting_for_outer` | `dms.archive_waiting`, `dms.outermost_in_progress`, `dms.container_in_progress`, `dms.outermost_not_unpacked` | the archive lies in an archive that is not finished | pending |
| `archive_limit` | `dms.too_many_parts` in `addParts` | the tree would exceed 10,000 parts or 4 GiB | final, after closing with `skipped`, `archive.limit` |
| `too_many_inner_archives` | `dms.too_many_parts` in `finishUnpack` | too many archives inside to release | pending: a clerk calls `retry` on them |
| `bad_nesting` | `dms.container_chain` | archives nested deeper than 16 or in a circle | final |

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

A drone refreshes its lock during long work and keeps its locks few: deleting a document fails
with `lock.held` while a drone holds the lock on one of its records.

**New content while a drone works** (since 0.6.0-alpha.5). New content of a document never waits
for a drone: the module's content hook writes no record that exists, so a drone's lock on the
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
| `render-timeout` | `render` | 400 `module.timeout`, then 200 | `retry` with `$key`, 1 attempt consumed, then `done` |
| `render-timeout-exhausted` | `render` | 400 `module.timeout` each time | the retry budget (2 or 3 attempts) consumed, then `skip`, `timeout` |
| `addparts-ok` | `addParts` | 200 `{parts}` | `done` per part |
| `addparts-duplicate-part` | `addParts` | 409 `dms.duplicate_part`, `params.existing` | listed parts `duplicate`, rest sent again |
| `addparts-waiting` | `addParts` | 409 `dms.archive_waiting` | `skip`, `waiting_for_outer` |
| `addparts-limit` | `addParts` | 422 `dms.too_many_parts` | `finishUnpack` `skipped` `archive.limit` |
| `addparts-outer-version` | `addParts` | 409 `version.changed`, then 200 | repeat under the same lock with `$key`, no attempt (in full above) |
| `finish-closed` | `finishUnpack` | 409 `dms.unpack_closed` | `skip`, `unpack_closed` |
| `finish-stale` | `finishUnpack` | 409 `dms.unpack_stale` | `skip`, `unpack_stale` (pending) |

## 8. Contract history

| Version | Changes |
|---|---|
| 0.5.4 draft | Split out of the client contract, content unchanged: the profiles `dms:renderer` and `dms:unpacker`, the feature drone, taking work, the `done` answers, `render`, `addParts` and `finishUnpack`, the skip reasons and the adapter overrides of drone operations, and their conformance cases. For the history before the split see the client contract ([section 8](../clients/contract.md#8-contract-history)). |
| 0.6.0-alpha.4 | Known limit documented in section 6: new content of a document fails with `lock.held` while a drone holds the lock on its record; drones keep locks short and release them on `dms.content_changed`. |
| 0.6.0-alpha.6 | Section 4, `finishUnpack`: `skipped` with the note `archive.limit` no longer deletes the parts of earlier content, like `failed`. |
| 0.6.0-alpha.5 | Section 4, `addParts`: an entry without `ticket` is a query (`path`, `sha256`, `size`, `mediaType`, `filename`?), answered `kept: true` (confirmed for the current run) or `needsUpload: true`; nothing created or deleted for it; uploads and queries mix in one call of at most 50 entries; an older `dms` refuses a query with `dms.bad_params`, `param` `ticket`. Section 6: new content no longer waits for a drone's lock (the known limit of 0.6.0-alpha.4 is gone): the record is stale, the drone on the earlier content gets `dms.content_changed`, the work lists offer the record by the document's mark `contentPending`, and the next call with the current content resets it. The mark is set and emptied by the module only (`dms.document_managed`). A record taken by the mark for a tool family that does not handle the current media type is answered `done: "content_changed"` (reset, nothing stored), a stale archive inside an unfinished one `done: "archive_waiting"`. Answers of `addParts` keep the order of `parts`; a query's `size` and `mediaType` are checked but not compared, a confirmed part counts with its stored size; a call of queries only resets a stale record and opens an attempt (a new version of the record), one that changes nothing writes nothing; `finishUnpack` `ok` only after every `needsUpload` entry is uploaded. |
