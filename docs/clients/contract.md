# HTTP client contract of `dms`

> **Status: Draft.** This page is a proposal for review. It describes module 0.5.3 as released;
> nothing here changes the module's behaviour. Until it is accepted, the operations reference
> ([../developer/operations.md](../developer/operations.md)) remains the authority, and where the
> two differ, the code of 0.5.3 decides.

This contract says what a client of the module `dms` sends and how it reads each answer. It is
the middle of three layers:

1. **The kernel's client contract** covers what every module shares: uploads with tickets and
   their renewal, the `Idempotency-Key`, the error envelope, the client classes `stop`, `skip`,
   `retry` and `wait`, typed skip reasons, resuming, the preflight, and the format of the
   conformance suite. This page refers to it as "the kernel's contract" and does not restate it.
   Until it is published, the kernel's API reference is the source
   ([api.md](https://github.com/i3cm-org/i3cm-base/blob/main/docs/developer/api.md)).
2. **`dms` (this page)** covers storing documents: scans, file drops, archive files and their
   parts, texts and renditions; duplicates by `contentHash`; the outcomes of each operation; the
   skip reasons that `dms` owns; the conformance cases of `dms`.
3. **Modules on top of `dms`** (a mail module, for example) have contracts of their own. Their
   types may extend `dms:Document` (a mail attachment, say), but they create such objects through
   their own operations: `import` only ever creates a plain `dms:Document`. Such a layer reuses
   the building blocks of this one: the content hash, the ticket handling and the outcome table.

A client library implements the layers it needs; clients in other languages implement the
contract directly. It describes the wire, not the module's inside: for why an operation behaves
as it does, follow the links to the operations reference.

## 1. Scope and versioning

| | |
|---|---|
| Contract version | **0.5.3**, the version of the module it describes |
| Kernel required | 0.12.4 or later |
| Module interface | `i3cm:module@0.11.0` (a property of the build; clients do not see it) |
| Call shape | `POST /v1/modules/dms/ops/<operation>` with a JSON object of parameters |
| Answers | a JSON object; errors in the kernel's error envelope (`error_id`, `description`, `params`, `hint`) with the HTTP status of the table below |

**Checking the version at start (preflight).** Besides the kernel's preflight, a client of
`dms`:

1. calls `GET /v1/modules` and finds the entry `name = "dms"`;
2. requires that it is `loaded` and active in the tenant, and that its `version` is 0.5.3 or a
   later 0.5.x (a pre-release of 0.5.0 does not qualify);
3. requires the kernel's version (entry `base`, or `GET /v1/version`) to be 0.12.4 or later;
4. optionally checks that the operations it needs are listed in the entry's `operations`.

A failing check is `stop`: the client names the version it found and the one it needs.
`module.upgrade_pending` (409) on any call is `wait` (the tenant is syncing the module).

**What may change within 0.x.**

- **Patch versions (0.5.x)** only add: new optional parameters, new fields in answers, new error
  ids for cases that were not reachable before, new conformance cases. A client ignores fields it
  does not know.
- **Minor versions (0.6, …)** may change operations. Planned for 0.6
  ([../planned.md](../planned.md)): `import` with `source` creates the document in the module room
  and a filing rule moves it; readers of scan sources become assignments; a new operation
  `deleteScanSource`. A client pins the minor version it was built for.
- **Unknown answers.** An unknown `done` value is read as `done` (nothing stored, release the
  lock). An unknown `dms.*` error id is read by its status: 400 and 404 as `stop`, 409 as `skip`
  (pending), 422 as `skip` (final), 5xx as `retry`.

## 2. Profiles and roles

A client account holds the profile its use needs; rights act in the room named and every room
below it. Profiles are assigned by a tenant administrator
([../tenant-admin/README.md](../tenant-admin/README.md)).

| Profile | Use | Rights in plain words |
|---|---|---|
| `dms:importer` | ingest | create documents in the module room `dms` and below it (which includes the rooms of scan sources). It **reads no documents**: `duplicateOf` and `params.existing` are answered only for documents the caller may read, so an importer usually gets neither. |
| `dms:clerk` | admin, and ingest with `file` | read, write, create and delete documents and binders; edit and delete images; read rooms; read the records of rendering and unpacking and the failure marks of the upgrade. Calls `file`, `retry`, `alignRooms`; in the module room also `sweepRecords` and `upgradeStock`. |
| `dms:sourceAdmin` | admin | read, write, create and delete scan sources in the module room; needed for `createScanSource` |
| `dms:renderer` | drone | read documents and images everywhere, `derive` on documents (write their derived texts), read and write rendering records in the work room |
| `dms:unpacker` | drone | read documents everywhere, `derive` on documents, read and write unpacking records in the work room. Can place up to 10,000 parts per outermost archive: give it to trusted agents only. |
| `dms:reader`, `dms:sourceReader` | reading | read documents, images, scan sources (and binders); `sourceReader` is assigned at a scan source's room |
| `dms:keeper` | none | held only by the module's own carrier, which writes inside the module's operations and hooks. **No client account holds it.** |

`file`, `retry`, `sweepRecords` and `upgradeStock` ask whether the caller is a clerk in a room by
the right `create@dms:Binder`; a profile that creates documents but not binders does not count.

## 3. Feature sets

The operations fall into three feature sets, which client libraries may offer as separate
features:

| Feature | Operations | Kernel parts used |
|---|---|---|
| **ingest** | `import`, `file` | upload tickets, `Idempotency-Key` |
| **drone** | `render`, `addParts`, `finishUnpack` | named filters, locks (`POST /v1/locks`, `I3cm-Lock`), upload tickets |
| **admin** | `createScanSource`, `retry`, `alignRooms`, `sweepRecords`, `upgradeStock` | `Idempotency-Key`, paging by cursor |

`alignRooms` is also called by other modules (as their carrier) after they move frozen documents
of `dms`.

### 3.0 Storing never waits for a drone

A client that stores documents is done as soon as `dms` has accepted the call: `import` or
`file` answered with success (or as a duplicate). Rendering, unpacking, texts and every other
step after that are done later by drones, independently of the client that stored the item.

- No client of the feature **ingest**, and no layer on top of `dms`, waits, polls or blocks for
  the result of a drone. A missing text, rendition or part is never a reason to keep an item open.
- **Pending** for a storing client means only that the server has not accepted the item yet
  (it answered `wait`, or a skip reason marked pending). It never means "a drone has not
  finished".
- The feature **drone** is used by drones only. Its skip reasons describe the drone's own work
  list, not the state of a stored item.

### 3.1 Common rules

- **Idempotency.** Send an `Idempotency-Key` with every call (the kernel's contract). A repeat with
  the same key and body returns the stored answer and writes nothing; only successful answers are
  stored. The tables below say what a repeat **without** the stored answer does (key expired,
  key not sent, or a new key after an error).
- **One call is one order.** An error means that nothing of the call was written, also what the
  module wrote as its carrier. Tickets of a failed call stay valid and can be sent again.
- **The 10 s limit.** Each call runs in one order of module code, which the kernel stops after
  10 s (`module.timeout`). Operations with much work do it in budgeted parts and answer a cursor
  (`more`/`next`, `after`); see [section 6](#6-locks-conflicts-and-the-10-s-order-limit).
- **Content hash.** `contentHash` is `sha256:` followed by the 64 lowercase hexadecimal digits of
  the content's SHA-256, exactly as the kernel reports it in `content.sha256` of the object view
  (and as `sha256` in the answer of an upload). It is compared as a string.

### 3.2 Classes and attempts

Each outcome maps to one client class:

| Class | Meaning for the item |
|---|---|
| `done` | the item is finished; for drone operations release the lock and take the next record |
| `duplicate` | the item is finished because the server already has it; the answer may name the existing object |
| `skip` | the item is not done and the client stops working on it; the **skip reason** (section 5) says whether it is `pending` (comes back by itself or after a clerk acts) or `final` |
| `retry` | repeat the same call; **consumes an attempt** of the client's retry budget (the kernel's contract sets the budget and the back-off) |
| `wait` | repeat the same call later; **does not consume an attempt** |
| `stop` | a fault of the client, its configuration or its rights; do not go on with further items of the same kind |

In the tables "attempt" says whether the outcome consumes an attempt; `—` where the item ends.

**Common errors.** Kernel errors keep the class the kernel's contract gives them. The ones a
`dms` client meets most, and the `dms` errors common to all operations, read as follows:

| Error | Class | Note |
|---|---|---|
| `ticket.invalid` (409) | as the kernel's contract (upload again, then repeat) | a ticket of a call that succeeded is spent; see `import` for what the repeat then answers |
| `lock.held` (409) | drone operations: `skip`, `locked` (pending); others: `wait` | section 6 |
| `version.changed` (409) | per operation | section 6 |
| `order.retry` (409), `tenant.busy` (409) | `wait` | repeat with the same `Idempotency-Key` |
| `module.timeout` | `retry` | section 6 |
| `module.upgrade_pending` (409) | `wait` | |
| `rights.denied` (404), `object.not_found` (404) | `stop`, except where a table says otherwise | 404 means "not there or not allowed"; both look the same |
| `dms.bad_params` (400), `dms.unknown_operation` (400) | `stop` | a client fault; `params.param` names the parameter |
| `dms.order_result` (400) | `retry` | the kernel did not report what the module expected |
| `dms.no_module_room` (404) | `stop` | the tenant lacks the module room |

## 4. Operations

Each table lists the outcomes particular to the operation; the common ones of 3.2 apply as well.
Request and answer fields marked `?` are optional. The operations reference gives every check in
detail.

### 4.1 ingest

#### `import`

Stores one uploaded file as a new `dms:Document`.

```json
{"ticket": "tk_…", "mediaType": "application/pdf", "filename": "scan.pdf",
 "source": "<scan source id>", "title": "…", "documentDate": "2026-03-01",
 "sender": "…", "concerns": ["<id>", "…"]}
```

`ticket` and `mediaType` are required. Give `source` (a scan source's id) **or** `room`, or
neither (then the module room). `concerns`: at most 100 ids the caller can read.

Answer: `{"id": "<document id>", "duplicateOf"?: "<id>"}`.

**Duplicates** are found by `contentHash` among all documents of the tenant:

- **Same scan source:** a document with the same content was already imported from `source`. The
  call fails with `dms.duplicate` (409); nothing is written, the ticket stays valid (and simply
  expires). `params.existing` names the earlier document if the caller may read it.
- **Other source, or no source:** the document is created and points to the oldest original with
  `duplicateOf`. The answer carries `duplicateOf` only if the caller may read the original.

**Repeat behaviour.** With the stored answer of its `Idempotency-Key` a repeat is safe. Without
it, the earlier ticket is spent if the first call succeeded, so the repeat gets `ticket.invalid`.
After uploading again: with `source` the repeat answers `dms.duplicate` (the earlier import
happened, the item is done); **without `source`, a second document is created** with
`duplicateOf`. Clients that import into rooms therefore always send an `Idempotency-Key` and keep
it until they have the answer.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id}` | `done` | — |
| 200 | `{id, duplicateOf}` | `done` (the new document is a duplicate of another source's) | — |
| 409 | `dms.duplicate` (`params.existing?`) | `duplicate` | — |
| 409 | `ticket.invalid` | kernel's contract: upload again, repeat | yes |
| 409 | `dms.reserved_room` | `stop` (the configured `room` is reserved) | — |
| 404 | `dms.bad_source` | `stop` (the configured source does not exist or has no room) | — |
| 404 | `rights.denied` | `stop` (no right to create documents in that room) | — |
| 422 | `dms.concern_not_readable` (`params.concern`) | `skip`, `concern_not_readable` | — |
| 422 | `dms.too_many_duplicates` | `skip`, `too_many_duplicates` | — |
| 400 | `dms.no_hash` | `stop` | — |
| 400 | `dms.bad_params` | `stop` | — |

#### `file`

Places a document in one more room, or moves it with `from`. Needs a clerk in `room` (and
`from`).

```json
{"id": "<document id>", "room": "<room id>", "from"?: "<room id>"}
```

Answer: `{"id", "rooms": [...], "placed"?, "removed"?, "skipped"?, "more"?, "next"?}`. With
`more: true`, call **`alignRooms` with `next` as its parameters** until no `more` (never a second
`file`).

**Repeat behaviour.** Without `from`: a repeat finds the document in `room` and answers success
(aligning loose objects again if needed). With `from`: once the document has left `from`, a repeat
fails with `dms.bad_params` (`params.param = "from"`). A client that lost the answer reads the
document's rooms: if it lies in `room` and not in `from`, the item is `done`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | without `more` | `done` | — |
| 200 | `more: true`, `next` | `done` for `file`; continue with `alignRooms` | — |
| 409 | `dms.part_follows_whole` | `skip`, `part_of_archive` | — |
| 409 | `dms.foreign_type` | `skip`, `foreign_type` | — |
| 409 | `dms.not_a_document` | `skip`, `not_a_document` | — |
| 409 | `dms.too_many_loose` (`params.count`) | `skip`, `too_many_loose` | — |
| 409 | `dms.reserved_room` | `stop` | — |
| 409 | `object.last_room`, `placement.owned`, `room.unknown` | `skip`, `not_movable` | — |
| 409 | `lock.held` | `wait` | no |
| 404 | `rights.denied` | `skip`, `rights_denied` (rights may differ per document) | — |
| 400 | `dms.bad_params` with `param = "from"` after a lost answer | check the rooms, see above | — |

### 4.2 drone

These are the calls that drones make to `dms`: a drone finds the gaps in the named work lists,
does the work itself (rendering, unpacking) and writes the results back through these operations.
The feature is named after the drone that makes the calls; it is not a worker in the kernel's sense
(a called function: task in, result out).

#### Taking work

1. **Lock records** of a named filter, a few at a time:
   `POST /v1/locks {"filter": "@dms:<list>", "limit": 5}`. The answer names **records**
   (`dms:RenderRecord`, `dms:UnpackRecord`), not documents.
2. **Read each record** (`GET /v1/objects/<record id>`); its attribute `documentId` names the
   document. Read the document and keep `content.sha256` as the `contentHash` of the call.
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

#### `done` answers

`render`, `addParts` and `finishUnpack` answer a settled matter with success and `done`. Nothing of
the call was stored; the item is `done`:

| `done` | Meaning |
|---|---|
| `document_gone` | the document was deleted; the module deleted its records |
| `md_present` | `render`: the document had `md` although its record said otherwise; the record was corrected |
| `no_content` | `render`: the document's content was removed; its rendering record was deleted |

A gone document **whose records are already deleted** (for example the repeat of a call that
answered `document_gone`) answers `object.not_found` (404) instead: read it as `done` when the call
repeats one that answered `document_gone`, else as `skip`, `not_found`.

#### `render`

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
| 409 | `dms.content_changed` | `skip`, `content_changed` | — |
| 409 | `dms.md_present` | `skip`, `md_present` (also: another renderer was faster, or docling is not due); `done` if it repeats a call of this client that stored `md` | — |
| 409 | `dms.not_renderable` | `skip`, `not_renderable` | — |
| 409 | `dms.bad_binding` | `skip`, `bad_binding` | — |
| 409 | `lock.held` | `skip`, `locked` | — |
| 409 | `version.changed` | `skip`, `record_changed` | — |
| 422 | `dms.render_mail` | `skip`, `mail` | — |
| 422 | `dms.too_many_images` | `skip`, `too_many_images` | — |
| 422 | `dms.stage_mismatch` | `stop` (the client's list-to-stage mapping is wrong) | — |
| 422 | `dms.bad_stage` | `stop` (`stage: "ocr"` is no longer taken) | — |
| 400 | `dms.render_ok_without_texts`, `dms.render_payload_without_ok`, `dms.md_inline_image`, `dms.image_name_taken`, `dms.bad_params` | `stop` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |
| 404 | `rights.denied` | `stop` (the account lacks the renderer profile) | — |
| — | `module.timeout` | `retry` | yes |

#### `addParts`

Stores up to 50 files of an archive as its parts.

```json
{"id": "<archive id>", "contentHash": "sha256:<hex>", "tool"?: "…", "toolVersion"?: "…",
 "parts": [{"ticket": "tk_…", "mediaType": "text/plain", "path": "dir/a.txt",
            "size": 1234, "filename"?: "a.txt"}]}
```

`contentHash` is optional on the server; **this contract requires it**: without it a replaced
archive is not detected. `path` uses `/`, is unique in the call, has no empty, `.` or `..`
segment, no leading `/`, no backslash, at most 1024 bytes. `parts` holds 1 to 50 entries.

Answer: `{"parts": [{"path", "id"}]}` or `{"id", "done"}`.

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
| 409 | `dms.content_changed` | `skip`, `content_changed` | — |
| 409 | `dms.unpack_stale` | `skip`, `unpack_stale` | — |
| 409 | `dms.unpack_closed` | `skip`, `unpack_closed` | — |
| 409 | `dms.archive_waiting`, `dms.outermost_in_progress`, `dms.container_in_progress` | `skip`, `waiting_for_outer` (release without a report) | — |
| 409 | `version.changed` (of the outermost archive's record) | `wait`: repeat under the same lock | no |
| 409 | `lock.held` | `skip`, `locked` | — |
| 422 | `dms.outermost_not_unpacked` | `skip`, `waiting_for_outer` | — |
| 422 | `dms.too_many_parts` | `skip`, `archive_limit`: close with `finishUnpack`, `skipped`, note `archive.limit` | — |
| 422 | `dms.too_many_duplicates` | `retry` with smaller groups | no |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive` | — |
| 422 | `dms.no_content` | `skip`, `no_content` | — |
| 422 | `dms.container_chain` | `skip`, `bad_nesting` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |
| — | `module.timeout` | `retry` with a smaller group | yes |

#### `finishUnpack`

Closes the attempt on an archive.

```json
{"id": "<archive id>", "outcome": "ok", "contentHash": "sha256:<hex>", "tool"?: "…",
 "toolVersion"?: "…", "total"?: 12, "note"?: "…", "md"?: "…"}
```

`outcome`: `ok`, `empty` (no files; refused when parts were stored), `skipped` (reason in `note`,
for example `archive.encrypted` or `archive.limit`), `failed`. `md`, a table of contents, only with
`ok` or `skipped`. `contentHash` is required by this contract, as for `addParts`.

Answer: `{"id", "tries"}` or `{"id", "done"}`.

**Repeat behaviour.** After `ok`, `empty` or `skipped` a repeat answers `dms.unpack_closed`; after
`failed` a repeat counts one more try. Send an `Idempotency-Key`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, tries}` | `done` | — |
| 200 | `{id, done}` | `done` | — |
| 409 | `dms.unpack_closed` | `skip`, `unpack_closed`; `done` if it repeats this client's own closing call | — |
| 409 | `dms.content_changed`, `dms.unpack_stale`, `dms.archive_waiting` | `skip` with the reason as for `addParts` | — |
| 409 | `lock.held` | `skip`, `locked` | — |
| 409 | `version.changed` | `skip`, `record_changed` | — |
| 422 | `dms.unpack_outcome`, `dms.unpack_payload` | `stop` | — |
| 422 | `dms.too_many_parts` | `skip`, `too_many_inner_archives` | — |
| 422 | `dms.not_an_archive`, `dms.no_content` | `skip` with that reason | — |
| 400 | `dms.md_inline_image`, `dms.bad_params` | `stop` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |

### 4.3 admin

#### `createScanSource`

```json
{"name": "…", "parent"?: "<module room id>", "location"?: "…", "description"?: "…",
 "readers"?: ["<account or group id>", "…"]}
```

Answer: `{"id": "<scan source id>", "room": "<room id>"}`. Needs `dms:sourceAdmin`. `parent`, if
given, must be the module room. `location` must not hold credentials. `readers` (at most 50) is
stored but grants nothing in 0.5: assign `dms:sourceReader` at the returned room.

**Repeat behaviour.** Not idempotent: a repeat creates a second source with a second room. Always
send an `Idempotency-Key`; after a lost answer without one, look the source up by name.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, room}` | `done` | — |
| 422 | `dms.bad_parent` | `stop` | — |
| 400 | `dms.bad_params` (`location` with credentials, too many readers) | `stop` | — |
| 404 | `rights.denied` | `stop` | — |

#### `retry`

Starts rendering or unpacking of a document again.

```json
{"id": "<document id>", "what": "render"}
```

Answer: `{"id", "kept", "more"?}` or `{"id", "done"}`. With `"what": "unpack"` and `more: true`,
call again with the same parameters until `more` is absent.

**Repeat behaviour.** Each call resets again: a repeat after a renderer has already stored a new
result throws that result away. Use an `Idempotency-Key`; repeat only on `more`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, kept}` | `done` | — |
| 200 | `{id, kept, more: true}` | call again | no |
| 200 | `{id, done: "document_gone" \| "no_content"}` | `done` | — |
| 409 | `dms.not_renderable` | `skip`, `not_renderable` | — |
| 409 | `dms.bad_binding`, `dms.not_a_part` | `skip`, `bad_binding` | — |
| 409 | `lock.held` | `wait` (a drone holds the record) | no |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive` | — |
| 404 | `rights.denied` | `skip`, `rights_denied` | — |

#### `alignRooms`

```json
{"id": "<document id>", "at"?: 0}
{"ids": ["<document id>", "…"], "at"?: 0}
```

`id` and `ids` exclude each other; `ids` holds 1 to 50 ids. Answer:
`{"placed", "removed", "skipped"?, "more"?, "next"?}`. Pass `next` **unchanged** as the parameters
of the next call until `more` is absent.

**Repeat behaviour.** Idempotent: a call with nothing out of step changes nothing.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | without `more` | `done` (objects in `skipped` stay where they are) | — |
| 200 | `more: true` | call again with `next` | no |
| 409 | `object.not_in_room` | `retry` (two aligners met) | yes |
| 409 | `dms.not_a_document` | `skip`, `not_a_document` (nothing moved for the other ids either) | — |
| 404 | `object.not_found` | `skip`, `not_found` (nothing moved for the other ids either) | — |
| — | `module.timeout` | `retry` | yes |

#### `sweepRecords`

`{"after"?: "<cursor>"}` → `{"deleted", "kept"?, "next"?}`. Needs a clerk in the module room.
Call again with `after = next` until `next` is absent. Idempotent.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | with `next` | call again | no |
| 200 | without `next` | `done` | — |
| 409 | `lock.held` | `wait` | no |
| 404 | `rights.denied` | `stop` | — |

#### `upgradeStock`

Brings the stock of module versions before 0.5 over, one budgeted part per call. Needs a clerk in
the module room.

```text
{}                                         // start a run
{"skipMdplain": true}                      // start, leaving out the step for mdplain
{"only": "mdplain"}                        // start, running only the step for mdplain
{"retryFailed": true}                      // start, clearing the final failure marks first
{"next": { … }}                            // go on
{"next": { … }, "skipMdplain": true}       // go on, switched to skip the mdplain step
```

`skipMdplain` (boolean) and `only` (only the string `"mdplain"`) exclude each other; both are
carried in `next`. `retryFailed` counts only without `next`.

**The loop.** Start without `next`; while the answer has `more: true`, call again with `next`
exactly as received. On `dms.upgrade_object_failed` or `dms.upgrade_mark_failed` (409) call again
with **`params.next`**: these are not failures of the run but the way it records a failing
object. The last answer (no `more`) carries `failed`, `failedIds`, `open`, `openIds`,
`unmigratable`, `unmigratableIds` and `passes`; add up the other counters over the calls.

**Repeat behaviour.** A call repeated with the same `next` meets the same work; a run from the
start over a stock already brought over writes nothing.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `more: true` | call again with `next` | no |
| 200 | without `more` | `done` (report `failed`, `open`, `unmigratable`) | — |
| 409 | `dms.upgrade_object_failed`, `dms.upgrade_mark_failed` | call again with `params.next` | no |
| — | `module.timeout` | `retry` with the same `next` | yes |
| 409 | `lock.held`, `order.retry`, `tenant.busy` | `wait`, same `next` | no |
| 404 | `rights.denied` | `stop` | — |
| 400 | `dms.bad_params` (`next` of another version, bad option) | `stop`; start without `next` | — |

## 5. Skip reasons of `dms`

Skip reasons are names of this contract, not server error ids; several error ids may map to one
reason. `pending`: the item comes back by itself (a work list offers it again) or after a clerk
acts; `final`: it stays as it is until someone changes the document.

| Reason | From | Meaning | Kind |
|---|---|---|---|
| `content_changed` | `dms.content_changed` | the document has other content than the one worked on | pending: the new content comes back in the list |
| `locked` | `lock.held` in a drone operation | someone else holds a lock on the document | pending |
| `record_changed` | `version.changed` in `render`, `finishUnpack` | someone wrote the record during the call | pending |
| `md_present` | `dms.md_present` | the document has its text already, or docling is not due | final |
| `not_renderable` | `dms.not_renderable` | no tool family handles the media type, or no record yet | final; a clerk's `retry` gives it a record |
| `mail` | `dms.render_mail` | mails are not rendered | final |
| `too_many_images` | `dms.too_many_images` | more than 500 images of an earlier text to replace | pending: a clerk calls `retry` |
| `not_an_archive` | `dms.not_an_archive` | no unpacking record, or not an archive media type | final |
| `no_content` | `dms.no_content` | the archive has no content | final |
| `unpack_stale` | `dms.unpack_stale` | parts of earlier content are still to be cleared | pending: a clerk calls `retry` |
| `unpack_closed` | `dms.unpack_closed` | the attempt was closed already | final |
| `waiting_for_outer` | `dms.archive_waiting`, `dms.outermost_in_progress`, `dms.container_in_progress`, `dms.outermost_not_unpacked` | the archive lies in an archive that is not finished | pending |
| `archive_limit` | `dms.too_many_parts` in `addParts` | the tree would exceed 10,000 parts or 4 GiB | final, after closing with `skipped`, `archive.limit` |
| `too_many_inner_archives` | `dms.too_many_parts` in `finishUnpack` | too many archives inside to release | pending: a clerk calls `retry` on them |
| `bad_nesting` | `dms.container_chain` | archives nested deeper than 16 or in a circle | final |
| `bad_binding` | `dms.bad_binding`, `dms.not_a_part` | an image or part is bound both ways, or a part is bound otherwise | pending: a clerk unlinks one end |
| `concern_not_readable` | `dms.concern_not_readable` | the importer cannot read an object in `concerns` | final |
| `too_many_duplicates` | `dms.too_many_duplicates` in `import` | more than 10,000 documents have this content | final |
| `part_of_archive` | `dms.part_follows_whole` | a part lies where its archive lies; file the archive | final |
| `foreign_type` | `dms.foreign_type` | the object has a type of another module, which moves it | final |
| `not_a_document` | `dms.not_a_document` | the object is not a document | final |
| `too_many_loose` | `dms.too_many_loose` | more than 500 loose objects to check for a caller who is a clerk in none of the document's rooms | final for this account |
| `not_movable` | `object.last_room`, `placement.owned`, `room.unknown` | the kernel refuses the placement | final |
| `rights_denied` | `rights.denied` in `file`, `retry` | the caller may not act on this document | final for this account |
| `not_found` | `object.not_found` | the object is not there or not visible | final |

Candidates that are **not** skip reasons of 0.5.3:

- `frozen_archive` is no longer answered: since 0.5.0-alpha.5 frozen archives are unpacked into
  loose parts.
- `duplicate_part` is the class `duplicate` for single parts (see `addParts`), not a skip.
- `bad_stage` (`stage: "ocr"`) is a client fault: `stop`.
- `no_content` from `render` is a `done` answer, not a skip; the skip reason `no_content` comes from
  `addParts` and `finishUnpack`.

## 6. Locks, conflicts and the 10 s order limit

| Situation | Drone operations (`render`, `addParts`, `finishUnpack`) | Other operations |
|---|---|---|
| `lock.held` | someone else holds a lock on the document (a clerk editing it): release the record's lock without a report; `skip`, `locked` | `wait` and repeat; `retry`, `sweepRecords`: a drone holds a record |
| `lock.held` with `params.holder` = the caller | the call did not present the caller's own lock: add `I3cm-Lock` and repeat (a client fault if it persists) | same |
| `version.changed` | `render`, `finishUnpack`: release the lock, `skip`, `record_changed`; `addParts`: the outermost archive's record was written by a sibling archive, repeat under the same lock (`wait`) | `wait` |
| `module.timeout` | the call was taken back whole; `retry` (for `addParts` with a smaller group) | `retry` with the same parameters or cursor; paged operations stay within the limit by design |
| `order.retry` | `wait`, repeat with the same `Idempotency-Key` | same |
| `tenant.busy` | `wait` | same |

Paged operations and their budgets per call: `alignRooms` 50 movements and 500 loose objects
read; `sweepRecords` 50 objects; `retry` with `unpack` 50 parts deleted; `upgradeStock` 50 objects
(10 documents and 2 MiB in the step for `mdplain`) and 4 s of wall time. A client never splits these
itself: it follows `more`/`next`/`after`.

A drone refreshes its lock during long work and keeps its locks few: deleting a document fails
with `lock.held` while a drone holds the lock on one of its records.

## 7. Conformance cases

`dms` will provide the cases below under `clients/conformance/dms/`, one JSON file each, in the
format of the kernel's conformance suite. **The files follow once that format exists;** this list
fixes their names and content.

| Case | Request | Server answer | Expected client result |
|---|---|---|---|
| `import-ok` | `import` with ticket and source | 200 `{id}` | `done` |
| `import-duplicate-other-source` | `import` | 200 `{id, duplicateOf}` | `done`, duplicate recorded |
| `import-duplicate-same-source` | `import` with source | 409 `dms.duplicate`, `params.existing` | `duplicate`, existing id kept |
| `import-duplicate-same-source-unreadable` | `import` with source | 409 `dms.duplicate`, no `params.existing` | `duplicate`, no id |
| `import-ticket-spent` | repeated `import` without stored answer | 409 `ticket.invalid` | upload again, repeat; then `duplicate` |
| `import-bad-source` | `import` | 404 `dms.bad_source` | `stop` |
| `import-reserved-room` | `import` with room | 409 `dms.reserved_room` | `stop` |
| `import-concern-not-readable` | `import` with concerns | 422 `dms.concern_not_readable` | `skip`, `concern_not_readable` |
| `file-ok` | `file` | 200 `{id, rooms}` | `done` |
| `file-more` | `file` | 200 with `more`, `next` | `done`, then `alignRooms` with `next` |
| `file-part` | `file` | 409 `dms.part_follows_whole` | `skip`, `part_of_archive` |
| `file-from-left` | repeated `file` with `from` | 400 `dms.bad_params`, `param = "from"` | read rooms; `done` if in `room` |
| `render-ok` | `render` with lock | 200 `{id, tries}` | `done`, lock released |
| `render-done-gone` | `render` | 200 `{id, done: "document_gone"}` | `done` |
| `render-done-md-present` | `render` | 200 `{id, done: "md_present"}` | `done` |
| `render-done-no-content` | `render` | 200 `{id, done: "no_content"}` | `done` |
| `render-done-unknown` | `render` | 200 `{id, done: "<unknown>"}` | `done` |
| `render-content-changed` | `render` | 409 `dms.content_changed` | `skip`, `content_changed` (pending) |
| `render-md-present` | `render` | 409 `dms.md_present` | `skip`, `md_present` |
| `render-locked` | `render` | 409 `lock.held` | `skip`, `locked` |
| `render-too-many-images` | `render` | 422 `dms.too_many_images` | `skip`, `too_many_images` |
| `render-bad-stage` | `render` with `stage: "ocr"` | 422 `dms.bad_stage` | `stop` |
| `render-gone-twice` | `render` repeated after `document_gone` | 404 `object.not_found` | `done` |
| `render-timeout` | `render` | `module.timeout` | `retry`, attempt consumed |
| `addparts-ok` | `addParts` | 200 `{parts}` | `done` per part |
| `addparts-duplicate-part` | `addParts` | 409 `dms.duplicate_part`, `params.existing` | listed parts `duplicate`, rest sent again |
| `addparts-waiting` | `addParts` | 409 `dms.archive_waiting` | `skip`, `waiting_for_outer` |
| `addparts-limit` | `addParts` | 422 `dms.too_many_parts` | `finishUnpack` `skipped` `archive.limit` |
| `addparts-outer-version` | `addParts` | 409 `version.changed` | repeat under the same lock, no attempt |
| `finish-closed` | `finishUnpack` | 409 `dms.unpack_closed` | `skip`, `unpack_closed` |
| `finish-stale` | `finishUnpack` | 409 `dms.unpack_stale` | `skip`, `unpack_stale` (pending) |
| `retry-more` | `retry` with `unpack` | 200 `{id, kept, more: true}` | call again |
| `align-loop` | `alignRooms` | 200 with `more`, `next` | next call with `next` unchanged |
| `sweep-loop` | `sweepRecords` | 200 with `next` | next call with `after = next` |
| `upgrade-loop` | `upgradeStock` | 200 with `more`, `next` | next call with `next` unchanged |
| `upgrade-object-failed` | `upgradeStock` | 409 `dms.upgrade_object_failed`, `params.next` | next call with `params.next`, no attempt |
| `upgrade-timeout` | `upgradeStock` | `module.timeout` | `retry` with the same `next` |
| `preflight-version` | `GET /v1/modules` | `dms` at 0.4.3 | `stop` |

## 8. Contract history

| Version | Changes |
|---|---|
| 0.5.3 | First version of this contract (draft), describing module 0.5.3 on kernel 0.12.4. States that storing never waits for a drone (section 3.0). |
