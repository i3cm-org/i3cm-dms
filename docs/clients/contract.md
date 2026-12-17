# HTTP client contract of `dms`

> **Status: Draft.** This page is a proposal for review. It describes module 0.5.3 as released;
> nothing here changes the module's behaviour. Until it is accepted, the operations reference
> ([../developer/operations.md](../developer/operations.md)) remains the authority, and where the
> two differ, the code of 0.5.3 decides. Sections and entries marked **planned for 0.6.0** describe
> a design that is not built yet (inbound channels, section 3.3).

This contract says what a client of the module `dms` sends and how it reads each answer. It is
the middle of three layers:

1. **The kernel's client contract** covers what every module shares: uploads with tickets and
   their renewal, the `Idempotency-Key`, the error envelope, the client classes `done`,
   `duplicate`, `retry`, `wait`, `skip` and `stop` with their base readings, typed skip reasons,
   resuming, the generic preflight, and the format of the conformance suite. This page refers to
   it as "the kernel's contract" and does not restate it; where `dms` reads an answer otherwise
   than the base reading, this page says so as an **adapter override**.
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

This contract is for **HTTP clients**. Calls between modules (for example `alignRooms` called
from another module's operation) have the same outcomes, but they run inside the caller's order:
any error aborts the caller's whole order. There are no client classes and no `Idempotency-Key`
for them.

**Checking the version at start (preflight).** The generic check is the base's (the kernel's
contract): it reads the kernel's version from `GET /v1/version` (no token needed; the answer
carries `version`, `revision` and `features`; `/health` carries no version), and the modules from
`GET /v1/modules`, an array with one entry per installed module. An entry is usable only with
`loaded: true`; a module that did not load is listed as `{name, loaded: false, active: false,
loadError}`, so check `loaded`, not whether `operations` is missing. `version` may be null for a
module that declares none.

`dms` states only its version range for that check:

| | |
|---|---|
| Module `dms` | entry `name = "dms"`, `loaded` and `active` in the tenant, `version` 0.5.3 or a later 0.5.x (a pre-release of 0.5.0 does not qualify; `dms` always declares its version, so a null `version` fails the check) |
| Kernel | `GET /v1/version`: 0.12.4 or later |

A failing check is `stop`: the client names the version it found and the one it needs.
`module.upgrade_pending` (409) on any call is `wait` (the tenant is syncing the module).

**What may change within 0.x.**

- **Patch versions (0.5.x)** only add: new optional parameters, new fields in answers, new error
  ids for cases that were not reachable before, new conformance cases. A client ignores fields it
  does not know.
- **Minor versions (0.6, …)** may change operations. Planned for 0.6
  ([../planned.md](../planned.md)): `import` with `source` creates the document in the module room
  and a filing rule moves it; readers of scan sources become assignments; a new operation
  `deleteScanSource`; inbound channels replace scan sources (section
[3.3](#33-channels-planned-for-060)), with the new operations `createChannel`, `setChannelState`
and `reportChannel`, `channel` in `import`, and a further preflight check of the configured
channel. A client pins the minor version it was built for.
- **Unknown answers.** An unknown `done` value is read as `done` (nothing stored, release the
  lock). An unknown `dms.*` error id is read by its status: 400 and 404 as `stop`, 409 and 422 as
  `skip` (pending), 5xx as `retry`. A client names every unknown error id in its report, so that
  a new precondition the module reports is seen and the item can be taken up again.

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
| `dms:channelAdmin` (planned for 0.6.0) | admin | replaces `sourceAdmin` with the same rights on `dms:Channel`: read, write, create and delete channels in the module room; needed for `createChannel` and `setChannelState`. `sourceAdmin` stays an alias for one release. |
| `dms:channelReader` (planned for 0.6.0) | reading | replaces `sourceReader` with the same rights on `dms:Channel`: read documents, images and the channel, assigned at a channel's room. `sourceReader` stays an alias for one release. `dms:reader` reads channels as well. |
| `dms:keeper` | none | held only by the module's own carrier, which writes inside the module's operations and hooks. **No client account holds it.** |

**Planned for 0.6.0:** `dms:importer` is unchanged. `reportChannel` needs the right to create documents in the channel's room, which `dms:importer` gives there, and so does an importer profile of another module whose documents are documents of `dms` (the mail module's importer at a mailbox's room).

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

Planned for 0.6.0: `reportChannel` joins **ingest**, `createChannel` and `setChannelState` join
**admin** (section [3.3](#33-channels-planned-for-060)).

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

- **Idempotency.** Send an `Idempotency-Key` with every call (the kernel's contract). As the
  kernel keeps it:
  - a key belongs to the **account in the tenant**: another process with the same account and
    key meets the same stored answer;
  - the **route is stored and compared**: the same key on another operation is
    `idempotency.conflict`, and so is the same key with another body (compared as normalized
    JSON);
  - a key is valid for **24 hours from its first request**;
  - **only successes are stored**, in the same transaction as the data: after an error the key is
    free again and nothing of the call was written.

  A repeat with the same key and body within 24 hours returns the stored answer with
  `Idempotent-Replay: true` and writes nothing. A client therefore keeps the key **and the exact
  body** of a call in its resume store until it has the answer, and repeats with both. The
  tables below say what a repeat **without** the stored answer does (key older than 24 hours,
  key not sent, or a new key).

  | Error | Class |
  |---|---|
  | `idempotency.in_progress` (409) | `wait`: the first request still runs |
  | `idempotency.conflict` (409), `idempotency.bad_key` (400) | `stop`: a client fault |
  | `idempotency.secret_result` (409) | `skip`; no operation of `dms` is marked `secretResult` |
- **One call is one order.** An error means that nothing of the call was written, also what the
  module wrote as its carrier. Tickets of a failed call stay valid and can be sent again.
- **The 10 s limit.** Each call runs in one order of module code, which the kernel stops after
  10 s (`module.timeout`). Operations with much work do it in budgeted parts and answer a cursor
  (`more`/`next`, `after`); see [section 6](#6-locks-conflicts-and-the-10-s-order-limit).
- **Content hash.** `contentHash` is `sha256:` followed by the 64 lowercase hexadecimal digits of
  the content's SHA-256. The kernel reports the digits without the prefix, in `content.sha256` of
  the object view (and as `sha256` in the answer of an upload); the client adds `sha256:`. It is
  compared as a string.
- **Uploads.** Always send `sha256` with `complete` of an upload session. Since kernel 0.12.7 each
  part is stored once: the same part sent again with the same bytes answers 200 and changes
  nothing (`done`); with other bytes it answers 409 `upload.part_conflict` and the first part stays
  (`stop` for that session: release it with `DELETE /upload/{tenant}/sessions/{id}` and start a new
  one, which is also the way to resume with another part size). On kernel 0.12.4 to 0.12.6 a part
  sent again with other bytes overwrites the earlier one without an error
  ([i3cm-base#128](https://github.com/i3cm-org/i3cm-base/issues/128)); the checksum at
  `complete` is what catches it there.
- **Idempotency keys** consist of visible ASCII characters (kernel 0.12.7); hexadecimal keys and
  UUIDs fit. Anything else is `idempotency.bad_key`.

### 3.2 Classes and attempts

Each outcome maps to one client class. The classes are the base classes of the kernel's
contract; `dms` only says which of its answers set which class.

| Class | Meaning for the item |
|---|---|
| `done` | the item is finished; for drone operations release the lock and take the next record. A replayed answer (`Idempotent-Replay: true`) is `done` with the flag `replayed`. |
| `duplicate` | the item is finished and the server already had its content. The kernel never reports duplicates (an upload does not tell whether the content exists); the `dms` adapter sets this class from `dms.duplicate` (nothing stored) and from `duplicateOf` in the answer of `import` (stored, pointing to the original), and per part from `dms.duplicate_part`. A replayed answer of this kind stays `duplicate`, with the flag `replayed`. |
| `skip` | the item is not done and the client stops working on it; the **skip reason** (section 5) says whether it is `pending` (it comes back by itself or after a clerk acts) or `final` |
| `retry` | repeat the same call with the same `Idempotency-Key`; **consumes an attempt** of the client's retry budget (the kernel's contract sets the budget and the back-off) |
| `wait` | repeat the same call later; **does not consume an attempt** |
| `stop` | a fault of the client, its configuration or its rights; do not go on with further items of the same kind |

Only `retry` consumes an attempt. `stop` and `skip` are final for the call: the client does not
repeat it. A pending skip reason only says that the item may come back later (in a work list, or
in a later run), not that the client repeats the call now.

In the tables "attempt" says whether the outcome consumes an attempt; `—` where the item ends.

**Common errors.** Kernel errors keep the class the kernel's contract gives them. The ones a
`dms` client meets most, and the `dms` errors common to all operations, read as follows:

| Error | Class | Note |
|---|---|---|
| `ticket.invalid` (409) | as the kernel's contract (upload again, then repeat) | a ticket of a call that succeeded is spent; see `import` for what the repeat then answers |
| `lock.held` (409) | base: own lock known to this process `stop`, own lock unknown to it `wait`, someone else's lock `wait` until `params.expires`, then `skip`, `locked`; adapter override for drone operations: `skip`, `locked` (pending) at once | section 6 |
| `version.changed` (409) | base: `retry` with the same key (no `dms` operation takes an expected version from the client); adapter overrides in `render`, `finishUnpack` and `addParts` | section 6 |
| `order.retry` (409), `tenant.busy` (409) | `wait` | repeat with the same `Idempotency-Key` |
| `module.timeout` (400) | `retry` 2 or 3 times with back-off, then `skip`, `timeout` (pending) | the order was rolled back whole and the key is free again; section 6 |
| `module.upgrade_pending` (409) | `wait` | |
| `tenant.syncing` (503) | `wait` (honour `Retry-After`) | the tenant's modules are being synced, for example while a module's lifecycle hook runs in sections (kernel 0.12.4). This error belongs to the kernel's contract and is listed here until that contract is published. |
| `idempotency.*` | see [3.1](#31-common-rules) | |
| `object.not_found` (404), `rights.denied` (404) | base: `skip` per object (`not_found`, `rights_denied`), with a stop threshold: after 20 distinct refusals in a run, `stop`. `rights.denied` on an account-wide route (an upload token, the preflight, an operation that names no object) is `stop` at once. Tables below name the adapter overrides. | `object.not_found`: missing or not visible to the caller; `rights.denied`: the caller lacks the right for this action (also given instead of `lock.held` or `version.changed` for an object the caller cannot read) |
| `dms.bad_params` (400), `dms.unknown_operation` (400) | `stop` | a client fault; `params.param` names the parameter |
| `dms.order_result` (400) | `retry` | the kernel did not report what the module expected |
| `dms.no_module_room` (404) | `stop` | the tenant lacks the module room |

### 3.3 Channels (planned for 0.6.0)

> **Planned, not built.** Nothing in this section is answered by module 0.5.3. It describes the
> design for 0.6.0 so that client authors can prepare for it; the decision is recorded in
> [../decisions/0019-inbound-channels.md](../decisions/0019-inbound-channels.md). Operations and
> changes marked "planned for 0.6.0" in section 4 belong to it.

**What a channel is.** An inbound channel (`dms:Channel`) is one stream through which documents
arrive: a scanner, a watched folder, an upload gateway, a mailbox, later a phone gateway. A tenant
may have several channels of the same kind (a scanner station in the office and one in the lab).
Each channel has its own room: directly below the module room for a channel made by `createChannel`, wherever it lies for a channel adopted from another module (a mailbox's room below the mail module's room). And a document stored through it
points to it with its reference `channel` (for older documents see "The channel of a document"
below). Channels are never frozen.

| Attribute | Meaning |
|---|---|
| `name` | required, searchable |
| `kind` | required, searchable; a free string, not a fixed list, so that another module can add a kind without a release of `dms`. Documented values: `scanner`, `folder`, `upload`, `mailbox`, `phone`. Lowercase letters, digits and `-`, at most 32 characters. It is an attribute of `dms:Channel` itself because views group only by attributes of their entry type, so the list of channels by kind needs it there; it also names the kind of channels that have no facet type (`folder`, `upload`). A module with a facet type sets it for its channels (`mailbox`). |
| `description?`, `location?` | shown only; `location` never holds credentials |
| `room` | the channel's own room |
| `readers` | the accounts and groups meant to read the channel's documents (the right itself comes from an assignment of `dms:channelReader` at the channel's room) |
| `state` | `active`, `paused`, `failing` or `retired`; searchable |
| `lastImportAt?` | written by the module on each `import` into the channel, and by `reportChannel` with `imported` above 0 (for modules with an import operation of their own) |
| `lastSeenAt?` | the last report of the ingester (`reportChannel`) |
| `lastErrorAt?`, `lastError?`, `lastErrorText?`, `errorRun?` | the last error reported: its time, its code (searchable), its text, and the number of consecutive failed reports; `lastErrorBy?` the reporting ingester, if named |
| `rejectedOpen?`, `lastRejectedAt?` | the number of finally refused items collected in the channel's open task for refusals, and when the last one was reported (`reportChannel` with `rejected`); written by the module |

A document shows its channel at `channel`; a channel shows its documents at the opposite end
`arrivals`.

**Scan sources become channels.** A scan source of 0.5 becomes a channel of kind `scanner` with
**the same object id**: the module's stock upgrade (`upgradeStock`) attaches `dms:Channel` to it in
a step of its own and copies its attributes. Its documents keep their ids; the step sets `channel`
from `source` on the documents that are **not frozen** (a frozen document cannot take a new
reference value). Since the scan source object is the channel object, the `source` of any
document, frozen or not, already points to its channel. For one release the old attributes of the
scan source stay readable (read only), and the old names stay accepted as aliases: `source` in
`import`, `createScanSource`, and the profiles `sourceReader` and `sourceAdmin`. A client of 0.6
uses the new names only. `Document.source` itself stays readable for as long as frozen documents
need it.

**The channel of a document.** The channel of a document is its `channel`; if that is empty, its
`source` (documents from a scan source stored before 0.6.0, and frozen ones); for a mail
(`mail:Mail`), its `mailbox`. The mail module keeps `mailbox` as the channel reference of old and
new mails alike and does not set `channel` on new mails as well. A client that lists the documents
of channel X therefore asks for `channel = X or source = X`
(`GET /v1/types/dms:Document/objects?where=` with that filter) and, for mails, for `mailbox = X`,
as the mail module's contract says. For a mail channel, the list of its documents is the list of its mails; their attachments (`mail:MailAttachment`) hang on the mail, not directly on the channel. Alternatively, a client lists everything in the channel's room.

**Channels of other modules.** A module with a kind of channel of its own (a mail module's
mailbox, for example) declares its type as a facet that requires `dms:Channel`. Its objects are
channels as well: they appear in the common list of channels, their documents point to them, and
the ingester rules below hold for them. That module creates its objects and their rooms as before and makes them channels through
`adoptChannel` `{id, kind, name, room}`, in the same order for a new object and from its upgrade
for existing ones. It is an operation between modules only (called from another module's
operations and upgrade, written by the carrier of `dms`, so the caller needs no `channelAdmin`).
HTTP clients never call it. `createChannel` is for channels that `dms` itself holds.

**The ingester's rule.** An ingester (the client that brings documents in) always stores **into a
channel**, whatever the source: it is configured with the id of its channel and sends it as
`channel` with every `import`.

- It reports the health of its stream with `reportChannel` (on each poll, or after each batch):
  `{channel, ok: true}` when the stream works, `{channel, error: {code, text}}` when it does not
  (the scanner is offline, the folder cannot be read, the mailbox refuses the login). It does
  **not** report a broken stream by failing imports, and it never makes up an import to signal it.
  An error of a single item (a bad message, a file too large) is not a stream error: it never
  goes to `lastError`. An item that the system **finally refuses** (a `stop` or final `skip`, for
  example `mail.too_many_parts`) is reported as well, in the list `rejected` of `reportChannel`, so
  that a person sees it (see Tasks below).
- A report is cheap and never waits for a drone; storing still never waits for one (section
  [3.0](#30-storing-never-waits-for-a-drone)). A failed report never holds up storing: whatever
  class it gets, the ingester goes on with its items, and the next poll reports again.
- **Preflight, in addition to section 1:** the configured channel exists and is `active` or
  `failing`. An account that may read the channel (`dms:channelReader` at its room) reads it with
  `GET /v1/objects/<channel id>` and checks `state`. An importer reads nothing; it learns the same
  from the first `reportChannel` answer (`state`) or the first `import`: `dms.bad_channel` and
  `dms.channel_retired` are `stop`, `dms.channel_paused` is `wait`.

**States.**

| State | Set by | `import` | Meaning |
|---|---|---|---|
| `active` | `createChannel`, `setChannelState`, `reportChannel` after a success | accepted | the stream works |
| `failing` | `reportChannel` after 3 consecutive error reports | accepted | the stream reports errors; documents that still arrive are stored |
| `paused` | `setChannelState` | 409 `dms.channel_paused`, `wait` | an administrator stopped the channel for a while |
| `retired` | `setChannelState` | 409 `dms.channel_retired`, `stop` | the channel is out of use; its documents stay |

`reportChannel` switches only between `active` and `failing`; it never changes `paused` or
`retired`. `paused` stops only the inbound direction: a module that also sends through the channel
(a mailbox) may go on sending while it is paused; a `retired` channel does neither. A module's own
import operation (the mail module's import, for example) checks `paused` and `retired` itself and
answers with the same error ids, `dms.channel_paused` and `dms.channel_retired`, so that a client
reads the same classes whichever operation stores into the channel. Retiring is not deleting:
removing a channel with its room stays a separate, planned step ([../planned.md](../planned.md)).

**Tasks** (planned; depends on the interface of the task module). A channel that turns `failing`
opens a task in the central task list ("channel X failing", linking the channel and its view); the
task closes when the channel is `active` again. A new channel without readers opens a task for the
holders of `dms:channelAdmin`. Items reported as `rejected` open **at most one task per channel**
("N deliveries refused"), which `dms` updates with each new report instead of opening a task per
item; the list of cases (code and the sender's key, never content) hangs on that task. The task
closes when a person resolves it; the next refusal opens a new one. Clients do nothing for these
tasks beyond reporting.

**Views.** The view `dms:channels` lists the channels by kind, with their state and their
documents; it replaces the view `dms:sources` in time. A kind may have a specialist view through
the default view of its facet type: a mailbox opens in the mail module's view.

**Errors and classes.** The channel errors set the following classes; none of them is a skip
reason.

| Error | Operations | Class | Note |
|---|---|---|---|
| `dms.channel_paused` (409) | `import`, and the import operations of modules with their own channels | `wait` | repeat later with the same `Idempotency-Key`; the item stays pending |
| `dms.channel_retired` (409) | `import`, and the import operations of modules with their own channels | `stop` | the configuration names a channel that is out of use |
| `dms.bad_channel` (404) | `import`, `reportChannel`, `setChannelState` | `stop` | the channel does not exist, is not visible, or has no room |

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

**Repeat behaviour.** Within 24 hours of the first request, a repeat with the same
`Idempotency-Key` and the same body (the same, now spent, ticket included) returns the stored
answer with `Idempotent-Replay: true`: an import is **safely repeatable for 24 hours**. If the
first call failed, nothing was written, the key is free and the ticket still valid, so the
repeat simply runs. Without the stored answer (key older than 24 hours, or none sent) the earlier
ticket is spent if the first call succeeded, so the repeat gets `ticket.invalid`. After uploading
again: with `source` the repeat answers `dms.duplicate` (the earlier import happened, the item is
done); **without `source`, a second document is created** with `duplicateOf`. Clients therefore
always send an `Idempotency-Key`, keep key and body in their resume store until they have the
answer, and resume within 24 hours.

**Tickets after a duplicate.** A ticket of a call answered `dms.duplicate` stays unused. Unused
tickets count against the kernel's staging limit (`upload.staging_full`: 8 GiB per account,
64 GiB per tenant, open sessions included; also `ticket.too_many`), so a mass import with many
duplicates can fill it within a day. Since kernel 0.12.7 the client releases such a ticket with
`POST /v1/tickets/release` `{"ticket": "tk_…"}` (only the account that owns it; another gets 404
`rights.denied`); the space is free at once. An answer `released: false` means the ticket was
already used, expired or released: that is `done` as well. It then marks the ticket used in its
resume store. On kernel 0.12.4 to 0.12.6 there is no release: let the ticket expire (24 hours)
([i3cm-base#129](https://github.com/i3cm-org/i3cm-base/issues/129)).

**Pre-check before uploading (optional, only with read rights at the room of the source).** It is an optimisation, not part of the required preflight. A client can ask before uploading
whether the content is there already: `GET /v1/types/dms:Document/objects?where=` with
`_content.sha256 = '<hex>'` (the 64 digits, without `sha256:`; the field is part of the kernel's
filter language). The filter only finds documents the caller may read, and **`dms:importer` reads
no documents**: a plain importer cannot make the check. It needs an account that reads the
target, for a scan source `dms:sourceReader` at the source's room. If a hit is linked to the same
scan source (its reference `source`), the import would answer `dms.duplicate`: the client records
the item as `duplicate` and uploads nothing. A hit from another source does not spare the upload:
the import creates a new document with `duplicateOf`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id}` | `done` | — |
| 200 | `{id, duplicateOf}` | `duplicate` (a new document was stored; it points to the original of another source, named in `duplicateOf`) | — |
| 409 | `dms.duplicate` (`params.existing?`) | `duplicate` (nothing stored; mark the ticket used) | — |
| 409 | `ticket.invalid` | kernel's contract: upload again, repeat | yes |
| 409 | `dms.reserved_room` | `stop` (the configured `room` is reserved) | — |
| 404 | `dms.bad_source` | `stop` (the configured source does not exist or has no room) | — |
| 404 | `rights.denied` | adapter override: `stop` (no right to create documents in the configured room; the refusal concerns the configuration, not the item) | — |
| 422 | `dms.concern_not_readable` (`params.concern`) | `skip`, `concern_not_readable` | — |
| 422 | `dms.too_many_duplicates` | `skip`, `too_many_duplicates` | — |
| 400 | `dms.no_hash` | `stop` | — |
| 400 | `dms.bad_params` | `stop` | — |

**Planned for 0.6.0: `channel`** (see [3.3](#33-channels-planned-for-060)).

- `channel` (a channel's id) replaces `source`. Give `channel` **or** `room`, or neither. `source`
  stays accepted as an alias for one release; `source` and `channel` with different ids are
  `dms.bad_params`.
- The duplicate rule "same scan source" becomes **same channel**: the call fails with
  `dms.duplicate` if a document with the same content already belongs to the channel (by
  `channel`, or by `source` for documents stored before 0.6.0). The pre-check above then looks
  for `channel` or `source` equal to the channel, and needs `dms:channelReader` at the channel's
  room.
- Each import sets the channel's `lastImportAt`.
- New outcomes:

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 409 | `dms.channel_paused` | `wait` (an administrator paused the channel; repeat later with the same key) | no |
| 409 | `dms.channel_retired` | `stop` (the configured channel is out of use) | — |
| 404 | `dms.bad_channel` | `stop` (the configured channel does not exist, is not visible, or has no room; replaces `dms.bad_source`, also for the alias `source`) | — |

A `failing` channel takes imports as usual.

#### `reportChannel` (planned for 0.6.0)

Reports the health of a channel's stream (see [3.3](#33-channels-planned-for-060)). Needs the
right to create documents in the channel's room (`create` on `dms:Document` there: `dms:importer`,
or another module's importer profile whose documents are documents of `dms`); the module writes
the channel as its carrier.

```json
{"channel": "<channel id>", "ok": true, "imported"?: 12}
{"channel": "<channel id>", "error": {"code": "imap.auth", "text": "…"}, "imported"?: 0}
{"channel": "<channel id>", "ok": true,
 "rejected"?: [{"code": "mail.too_many_parts", "ref": "<message-id or file name>", "at"?: "2026-12-17T15:00:00Z"}]}
```

`ok` and `error` exclude each other. `code` is a free string with a prefix for the transport, for
example `imap.connect`, `imap.auth`, `imap.folder_missing`, `oauth.expired`, `graph.throttled`,
`scanner.offline`, `thunderbird.folder_missing` (lowercase letters, digits, `.`, `_`, `-`; at most 64 characters); `text` is a
message for people (at most 1,000 characters, no credentials). Only errors of the **stream** are
reported here: an error that concerns one item (a bad message, a file too large) belongs to that
item's own answer and never to `lastError`.

`rejected` (optional, with `ok` or `error`) lists items that were **finally refused** since the last
report: per case the error `code` the ingester got (`mail.too_many_parts`, `dms.bad_params`, …), `ref`,
the item's key at the sender (a Message-ID, a file name, a path; at most 500 characters, never
content or credentials), and optionally `at`. At most 100 cases per report; the ingester sends more
in the next report. `dms` adds them to the channel's one open task for refusals (section 3.3),
merging cases with the same `code` and `ref` (a report repeated after a lost answer adds nothing),
and counts them in `rejectedOpen`, and sets `lastRejectedAt`; they do not touch `errorRun` or the
state. Items still being retried are not reported. A report with `rejected` is still a report:
the ingester does not wait for it, and storing goes on.

`imported` (optional, an integer of 0 or more) is the number of documents the ingester stored
since its last report. With `imported` above 0 the report sets `lastImportAt`. This is for modules
whose own import operation stores documents instead of `dms:import` (the mail module's import, for
example); `dms:import` sets `lastImportAt` itself, so an ingester that uses it may leave
`imported` out.

Answer: `{"channel": "<channel id>", "state": "active", "errorRun": 0}`.

- Every report sets `lastSeenAt`. **Silence is never an error:** a channel does not turn `failing`
  because no report came (an ingester may run only while a desktop program is open).
- Several ingesters may serve one channel (a desktop add-on and a drone). A report may name its
  sender in the optional `ingester` (at most 64 characters), which is kept with the last error
  (`lastErrorBy`) and with each refused case. `errorRun` counts per channel, not per ingester: a
  success from one ingester resets it.
- An error report sets `lastErrorAt`, `lastError`, `lastErrorText` and counts `errorRun` up; at
  the third error in a row an `active` channel becomes `failing`.
- A success report sets `errorRun` to 0 and makes a `failing` channel `active` again.
- A `paused` or `retired` channel keeps its state; the report is still recorded, and the answer's
  `state` tells the ingester that it should not store now.
- It never waits for a drone and writes only the channel.

**Repeat behaviour.** A report is an observation, not an item: send a new `Idempotency-Key` with
each report. A replay with the same key changes nothing; a lost answer is not repeated, the next
poll reports again. A repeated error report without a stored answer counts once more in
`errorRun`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{channel, state, errorRun}` | `done`; with `state` `paused` hold the items (`wait`), with `retired` `stop` | — |
| 404 | `dms.bad_channel` | `stop` | — |
| 404 | `rights.denied` | adapter override: `stop` (no importer's right at the channel's room: a fault of the configuration) | — |
| 400 | `dms.bad_params` (both or neither of `ok` and `error`, bad `code`, text too long, more than 100 `rejected` or a bad case, `ingester` too long) | `stop` | — |

Whatever the class, a failed report does not stop storing (section 3.3).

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
| 409 | `dms.foreign_type` (`params.type`) | `skip`, `foreign_type` (not a client fault: for example a `mail:MailAttachment` is moved by the mail module) | — |
| 409 | `dms.not_a_document` | `skip`, `not_a_document` | — |
| 409 | `dms.too_many_loose` (`params.count`) | `skip`, `too_many_loose` | — |
| 409 | `dms.reserved_room` | `stop` | — |
| 409 | `object.last_room`, `placement.owned`, `room.unknown` | `skip`, `not_movable` | — |
| 409 | `lock.held` | base reading (section 6) | no |
| 404 | `rights.denied` | `skip`, `rights_denied` (rights may differ per document), with the base's stop threshold | — |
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

#### `done` answers

`render`, `addParts` and `finishUnpack` answer a settled matter with success and `done`. Nothing of
the call was stored; the item is `done`:

| `done` | Meaning |
|---|---|
| `document_gone` | the document was deleted; the module deleted its records |
| `md_present` | `render`: the document had `md` although its record said otherwise; the record was corrected |
| `no_content` | `render`: the document's content was removed; its rendering record was deleted. From 0.5.4 also `addParts` and `finishUnpack`: the archive's content was removed; its unpacking record was deleted, parts already stored stay |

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
| 409 | `lock.held` | adapter override: `skip`, `locked` (section 6) | — |
| 409 | `version.changed` | adapter override: `skip`, `record_changed` (section 6) | — |
| 422 | `dms.render_mail` | `skip`, `mail` | — |
| 422 | `dms.too_many_images` | `skip`, `too_many_images` | — |
| 422 | `dms.stage_mismatch` | `stop` (the client's list-to-stage mapping is wrong) | — |
| 422 | `dms.bad_stage` | `stop` (`stage: "ocr"` is no longer taken) | — |
| 400 | `dms.render_ok_without_texts`, `dms.render_payload_without_ok`, `dms.md_inline_image`, `dms.image_name_taken`, `dms.bad_params` | `stop` | — |
| 404 | `object.not_found` | see [`done` answers](#done-answers) | — |
| 404 | `rights.denied` | base: `skip`, `rights_denied`; an account without the renderer profile reaches the stop threshold | — |
| 400 | `module.timeout` | `retry` 2 or 3 times, then `skip`, `timeout` | yes |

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
| 409 | `lock.held` | adapter override: `skip`, `locked` (section 6) | — |
| 409 | `version.changed` | adapter override: `skip`, `record_changed` (section 6) | — |
| 422 | `dms.unpack_outcome`, `dms.unpack_payload` | `stop` | — |
| 422 | `dms.too_many_parts` | `skip`, `too_many_inner_archives` | — |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive`; `done` after an earlier `done: "no_content"` | — |
| 422 | `dms.no_content` | only up to 0.5.3: `skip`, `no_content`; from 0.5.4 `done: "no_content"` | — |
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

**Repeat behaviour.** Not idempotent by itself: a repeat without the stored answer creates a
second source with a second room. With an `Idempotency-Key` it is safely repeatable for 24 hours:
the same key and body return the stored answer. Always send one and keep key and body until the
answer is in; after a lost answer without a key, or after 24 hours, look the source up by name.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, room}` | `done` | — |
| 422 | `dms.bad_parent` | `stop` | — |
| 400 | `dms.bad_params` (`location` with credentials, too many readers) | `stop` | — |
| 404 | `rights.denied` | `stop` (names no object: an account-wide refusal) | — |

**Planned for 0.6.0:** `createScanSource` stays for one release as a deprecated alias of
`createChannel` with `kind: "scanner"`; it still takes `readers` and answers `{id, room}`.

#### `createChannel` (planned for 0.6.0)

Creates an inbound channel with its own room directly below the module room (see
[3.3](#33-channels-planned-for-060)).

```json
{"name": "…", "kind": "scanner", "parent"?: "<module room id>", "location"?: "…",
 "description"?: "…"}
```

Answer: `{"id": "<channel id>", "room": "<room id>"}`. Needs `dms:channelAdmin`. The channel starts
`active`. `parent`, if given, must be the module room. `kind` is free (section 3.3 gives its form);
`location` must not hold credentials. Readers are named afterwards by writing the channel's
`readers`; a channel without readers opens a task (planned, section 3.3). Another module calls
`createChannel` from its own operation and attaches its facet type in the same order.

**Repeat behaviour.** As `createScanSource`: not idempotent by itself; a repeat without the stored
answer creates a second channel with a second room. With an `Idempotency-Key` it is safely
repeatable for 24 hours. After a lost answer without a key, or after 24 hours, look the channel up
by name.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, room}` | `done` | — |
| 422 | `dms.bad_parent` | `stop` | — |
| 400 | `dms.bad_params` (`location` with credentials, a `kind` of the wrong form) | `stop` | — |
| 404 | `rights.denied` | `stop` (names no object: an account-wide refusal) | — |

#### `setChannelState` (planned for 0.6.0)

```json
{"channel": "<channel id>", "state": "paused"}
```

`state` is `active`, `paused` or `retired`; `failing` is set only by `reportChannel`. Needs
`dms:channelAdmin`. Setting `active` also sets `errorRun` to 0 (a channel whose stream still
fails turns `failing` again after three error reports). A retired channel may be set `active`
again.

Answer: `{"channel": "<channel id>", "state": "paused", "previous": "active"}`.

**Repeat behaviour.** Idempotent: setting the state a channel has already changes nothing and
answers success.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{channel, state, previous}` | `done` | — |
| 404 | `dms.bad_channel` | `stop` | — |
| 404 | `rights.denied` | base: `skip`, `rights_denied`, with the base's stop threshold | — |
| 400 | `dms.bad_params` (`state: "failing"` or an unknown state) | `stop` | — |
| 409 | `lock.held` | base reading (section 6) | no |

#### `adoptChannel` (planned for 0.6.0; between modules only)

`{id, kind, name, room}`: another module calls it from its operations (a new mailbox, in the same order) and from its upgrade (existing mailboxes) to make its objects
channels, keeping their ids; the carrier of `dms` attaches `dms:Channel`.
It is not part of the HTTP contract, and an HTTP client never calls it. `room` is the object's existing room, wherever it lies (a mailbox's room stays below the mail module's room); `dms` does not move it and does not require it below the `dms` module room, unlike `createChannel`. Readers of the channel act through an assignment at that room. A repeat for an object that already carries `dms:Channel` changes nothing.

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
| 409 | `lock.held` | base reading: a drone holds the record, `wait` until `params.expires`, then `skip`, `locked` | no |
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
| 404 | `object.not_found` | `skip`, `not_found` (nothing moved for the other ids either), with the base's stop threshold | — |
| 400 | `module.timeout` | `retry` 2 or 3 times, then `skip`, `timeout` | yes |

#### `sweepRecords`

`{"after"?: "<cursor>"}` → `{"deleted", "kept"?, "next"?}`. Needs a clerk in the module room.
Call again with `after = next` until `next` is absent. Idempotent.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | with `next` | call again | no |
| 200 | without `next` | `done` | — |
| 409 | `lock.held` | base reading (section 6) | no |
| 404 | `rights.denied` | `stop` (names no object: an account-wide refusal) | — |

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

**Planned for 0.6.0:** a further step makes each scan source a channel of kind `scanner` (same
id) and sets `channel` from `source` on documents that are not frozen (section
[3.3](#33-channels-planned-for-060)). A frozen scan source cannot take the new type; it is
counted in `unmigratable`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `more: true` | call again with `next` | no |
| 200 | without `more` | `done` (report `failed`, `open`, `unmigratable`) | — |
| 409 | `dms.upgrade_object_failed`, `dms.upgrade_mark_failed` | call again with `params.next` | no |
| 400 | `module.timeout` | `retry` with the same `next`, 2 or 3 times, then `skip`, `timeout` | yes |
| 409 | `lock.held` | base reading (section 6), same `next` | no |
| 409 | `order.retry`, `tenant.busy` | `wait`, same `next` | no |
| 404 | `rights.denied` | `stop` (names no object: an account-wide refusal) | — |
| 400 | `dms.bad_params` (`next` of another version, bad option) | `stop`; start without `next` | — |

## 5. Skip reasons of `dms`

Skip reasons are names of this contract, not server error ids; several error ids may map to one
reason. `pending`: the item comes back by itself (a work list offers it again) or after a clerk
acts; `final`: it stays as it is until someone changes the document.

| Reason | From | Meaning | Kind |
|---|---|---|---|
| `content_changed` | `dms.content_changed` | the document has other content than the one worked on | pending: the new content comes back in the list |
| `locked` | `lock.held` in a drone operation; in other operations after waiting until `params.expires` | someone else (or another process of the same account) holds a lock on the document | pending |
| `record_changed` | `version.changed` in `render`, `finishUnpack` | someone wrote the record during the call | pending |
| `md_present` | `dms.md_present` | the document has its text already, or docling is not due | final |
| `not_renderable` | `dms.not_renderable` | no tool family handles the media type, or no record yet | final; a clerk's `retry` gives it a record |
| `mail` | `dms.render_mail` | mails are not rendered | final |
| `too_many_images` | `dms.too_many_images` | more than 500 images of an earlier text to replace | pending: a clerk calls `retry` |
| `not_an_archive` | `dms.not_an_archive` | no unpacking record, or not an archive media type | final |
| `no_content` | `dms.no_content` | the archive has no content (only up to 0.5.3; from 0.5.4 a `done` answer) | final |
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
| `foreign_type` | `dms.foreign_type` | the object has a type of another module, which moves it, for example `mail:MailAttachment` (the mail module moves its attachments itself); not a client fault | final |
| `not_a_document` | `dms.not_a_document` | the object is not a document | final |
| `too_many_loose` | `dms.too_many_loose` | more than 500 loose objects to check for a caller who is a clerk in none of the document's rooms | final for this account |
| `not_movable` | `object.last_room`, `placement.owned`, `room.unknown` | the kernel refuses the placement | final |
| `rights_denied` | `rights.denied` on an object (`file`, `retry`, `render`, and wherever the base reading applies) | the caller may not act on this document | final for this account |
| `not_found` | `object.not_found` | the object is not there or not visible | final |
| `timeout` | `module.timeout` after the last retry | the call ran out of the 10 s order limit each time (the limit includes waiting for locks, so it depends on load) | pending |

Candidates that are **not** skip reasons of 0.5.3:

- `frozen_archive` is no longer answered: since 0.5.0-alpha.5 frozen archives are unpacked into
  loose parts.
- `duplicate_part` is the class `duplicate` for single parts (see `addParts`), not a skip.
- `bad_stage` (`stage: "ocr"`) is a client fault: `stop`.
- The channel errors planned for 0.6.0 (`dms.channel_paused`, `dms.channel_retired`,
  `dms.bad_channel`) set no skip reason: they are `wait` or `stop` (section
  [3.3](#33-channels-planned-for-060)).
- `no_content` from `render` is a `done` answer, not a skip. From 0.5.4 `addParts` and
  `finishUnpack` answer it as `done` too; the skip reason `no_content` remains only for 0.5.3.

## 6. Locks, conflicts and the 10 s order limit

The base readings come from the kernel's contract; the column for drone operations names the
adapter overrides of `dms` and why they keep to the base.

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

Paged operations and their budgets per call: `alignRooms` 50 movements and 500 loose objects
read; `sweepRecords` 50 objects; `retry` with `unpack` 50 parts deleted; `upgradeStock` 50 objects
(10 documents and 2 MiB in the step for `mdplain`) and 4 s of wall time. A client never splits these
itself: it follows `more`/`next`/`after`.

A drone refreshes its lock during long work and keeps its locks few: deleting a document fails
with `lock.held` while a drone holds the lock on one of its records.

## 7. Conformance cases

`dms` will provide the cases below under `clients/conformance/dms/`, one JSON file each, in the
format of the kernel's conformance suite. **The schema comes with the kernel's contract; the files
follow once it exists.** Until then the cases are sketched in the shape the kernel proposes:

- `steps`: the sequence of requests and the answers the fake server gives, one step per request
  (a repeat is a further step);
- `context`: what the client starts with: locks it holds, its resume store, its credentials;
- `outcome`: the class the client must reach and the attempts it consumed;
- `$key` in a request stands for the `Idempotency-Key`: every step with `$key` must carry the same
  key, so a case checks that a repeat keeps it;
- an **unknown value** in a case is an `error_id` the client does not know, or a body that is not
  JSON.

Two cases in full, as examples:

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

```json
{
  "case": "import-replayed",
  "context": {
    "credentials": {"profile": "dms:importer"},
    "locks": [],
    "resume": {"pending": [{"key": "$key", "operation": "import",
                            "body": {"ticket": "tk_1", "mediaType": "application/pdf",
                                     "source": "<scan source id>"}}]}
  },
  "steps": [
    {"request": {"method": "POST", "path": "/v1/modules/dms/ops/import",
                 "headers": {"Idempotency-Key": "$key"},
                 "body": {"ticket": "tk_1", "mediaType": "application/pdf",
                          "source": "<scan source id>"}},
     "response": {"status": 200, "headers": {"Idempotent-Replay": "true"},
                  "body": {"id": "<document id>"}}}
  ],
  "outcome": {"class": "done", "flags": ["replayed"], "attempts": 0}
}
```

The other cases, in short:

| Case | Request | Server answer | Expected client result |
|---|---|---|---|
| `import-ok` | `import` with ticket and source | 200 `{id}` | `done` |
| `import-duplicate-other-source` | `import` | 200 `{id, duplicateOf}` | `duplicate`, new id and original kept |
| `import-duplicate-same-source` | `import` with source | 409 `dms.duplicate`, `params.existing` | `duplicate`, existing id kept, ticket marked used |
| `import-duplicate-same-source-unreadable` | `import` with source | 409 `dms.duplicate`, no `params.existing` | `duplicate`, no id |
| `import-ticket-spent` | repeated `import` with source, key older than 24 hours | 409 `ticket.invalid` | upload again, repeat; then `duplicate` |
| `import-replayed` | repeated `import` with `$key` and the same body | 200 `{id}`, `Idempotent-Replay: true` | `done`, `replayed` (in full above) |
| `import-unknown-422` | `import` | 422 with an unknown `dms.*` id | `skip` (pending), id named in the report |
| `import-not-json` | `import` | 502 with a body that is not JSON | the kernel's contract by status |
| `import-bad-source` | `import` | 404 `dms.bad_source` | `stop` |
| `import-reserved-room` | `import` with room | 409 `dms.reserved_room` | `stop` |
| `import-concern-not-readable` | `import` with concerns | 422 `dms.concern_not_readable` | `skip`, `concern_not_readable` |
| `file-ok` | `file` | 200 `{id, rooms}` | `done` |
| `file-more` | `file` | 200 with `more`, `next` | `done`, then `alignRooms` with `next` |
| `file-part` | `file` | 409 `dms.part_follows_whole` | `skip`, `part_of_archive` |
| `file-from-left` | repeated `file` with `from` | 400 `dms.bad_params`, `param = "from"` | read rooms; `done` if in `room` |
| `file-foreign-type` | `file` | 409 `dms.foreign_type`, `params.type = "mail:MailAttachment"` | `skip`, `foreign_type` |
| `file-locked-expires` | `file`, repeated after `params.expires` | 409 `lock.held` (someone else) twice | `wait`, then `skip`, `locked`; no attempt |
| `file-denied-threshold` | `file` on 20 distinct documents | 404 `rights.denied` each | `skip`, `rights_denied` 19 times, then `stop` |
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
| `retry-more` | `retry` with `unpack` | 200 `{id, kept, more: true}` | call again |
| `align-loop` | `alignRooms` | 200 with `more`, `next` | next call with `next` unchanged |
| `sweep-loop` | `sweepRecords` | 200 with `next` | next call with `after = next` |
| `upgrade-loop` | `upgradeStock` | 200 with `more`, `next` | next call with `next` unchanged |
| `upgrade-object-failed` | `upgradeStock` | 409 `dms.upgrade_object_failed`, `params.next` | next call with `params.next`, no attempt |
| `upgrade-timeout` | `upgradeStock` | 400 `module.timeout` | `retry` with the same `next` |
| `source-replayed` | repeated `createScanSource` with `$key` | 200 `{id, room}`, `Idempotent-Replay: true` | `done`, `replayed` |
| `idempotency-in-progress` | any call | 409 `idempotency.in_progress` | `wait`, same `$key` |
| `tenant-syncing` | any call | 503 `tenant.syncing`, `Retry-After` | `wait` |
| `preflight-version` | `GET /v1/modules` | `dms` at 0.4.3 | `stop` |
| `preflight-not-loaded` | `GET /v1/modules` | `{name: "dms", loaded: false, active: false, loadError}` | `stop` |
| `preflight-kernel` | `GET /v1/version` | `version` 0.12.3 | `stop` |

Planned for 0.6.0, for channels (section [3.3](#33-channels-planned-for-060)):

| Case | Request | Server answer | Expected client result |
|---|---|---|---|
| `import-channel-ok` | `import` with `channel` | 200 `{id}` | `done` |
| `import-channel-paused` | `import` with `channel` | 409 `dms.channel_paused`, then 200 `{id}` | `wait`, repeat with `$key`, no attempt; then `done` |
| `import-channel-retired` | `import` with `channel` | 409 `dms.channel_retired` | `stop` |
| `import-bad-channel` | `import` with `channel` | 404 `dms.bad_channel` | `stop` |
| `import-duplicate-same-channel` | `import` with `channel` | 409 `dms.duplicate`, `params.existing` | `duplicate`, existing id kept, ticket marked used |
| `report-ok` | `reportChannel` with `ok: true` | 200 `{channel, state: "active", errorRun: 0}` | `done` |
| `report-failing-goes-on` | `reportChannel` with `error`, then `import` | 200 `{state: "failing", errorRun: 3}`, then 200 `{id}` | `done` for both: storing goes on |
| `report-paused` | `reportChannel` with `ok: true` | 200 `{state: "paused"}` | items held (`wait`), no import sent |
| `report-bad-channel` | `reportChannel` | 404 `dms.bad_channel` | `stop` |
| `channel-state-failing` | `setChannelState` with `state: "failing"` | 400 `dms.bad_params` | `stop` |
| `channel-create-replayed` | repeated `createChannel` with `$key` | 200 `{id, room}`, `Idempotent-Replay: true` | `done`, `replayed` |

## 8. Contract history

| Version | Changes |
|---|---|
| 0.5.3 | First version of this contract (draft), describing module 0.5.3 on kernel 0.12.4. States that storing never waits for a drone (section 3.0). |
| 0.5.3 draft, round 1 | Review input from the kernel and mail layers: the base classes with adapter overrides (`duplicate` from `duplicateOf`, `replayed`, only `retry` consumes an attempt); the base readings of `lock.held`, `version.changed`, `module.timeout` and 404 with the stop threshold; the lifetime and scope of the `Idempotency-Key` and the resume rules; `tenant.syncing`; an unknown 422 is a pending skip; the preflight through `GET /v1/version` and `loaded`; tickets after a duplicate and the pre-check by content hash; `sha256` with every `complete`; calls between modules; the shape of the conformance cases. |
| 0.5.3 draft, round 2 | Kernel 0.12.7: a part sent again is stored once (`upload.part_conflict` with other bytes, release and restart of the session), tickets after a duplicate are released with `POST /v1/tickets/release`, idempotency keys are visible ASCII. The older behaviour stays described for kernel 0.12.4 to 0.12.6. |
| 0.5.4 draft | `addParts` and `finishUnpack` answer `done: "no_content"` on an archive without content instead of the error `dms.no_content`; a repeat then gets `dms.not_an_archive`, which counts as `done`. |
| 0.6.0 draft: inbound channels | Planned, not built: the type `dms:Channel` and the channel of a document (`channel`, else `source`, else `mailbox` for mails), scan sources as channels of kind `scanner` with the same ids, channels of other modules as facets, the ingester's rule and the extra preflight check (section 3.3); `createChannel`, `setChannelState`, `reportChannel` with `imported` and `rejected` (refused items, one task per channel), `adoptChannel` between modules only, from their operations and upgrades; `channel` in `import` with `dms.channel_paused`, `dms.channel_retired` and `dms.bad_channel`, and `source` as an alias; the profiles `channelReader` and `channelAdmin`; tasks for failing channels and channels without readers; the view `dms:channels`; conformance cases for channels. |
