# HTTP client contract of `dms`

> **Status: Draft.** This page is a proposal for review. It describes module 0.8.0-alpha.6, a
> pre-release on kernel 0.13.0-beta.6 or later that requires the module `tasks` 0.7.0-alpha.11 or
> later; entries without a version mark hold since 0.5.3. Until it is accepted, the operations
> reference ([../developer/operations.md](../developer/operations.md)) remains the authority, and
> where the two differ, the code of 0.8.0-alpha.6 decides. Entries marked **since** a version
> describe what that version added (inbound channels since 0.6.0-alpha.1, section 3.3; the seats of
> a channel's room since 0.8.0); what is still marked **planned** is not built yet.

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
   parts, texts and renditions; duplicates by the content's hash; the outcomes of each operation; the
   skip reasons that `dms` owns; the conformance cases of `dms`. The work of drones on stored
   documents has a contract of its own ([../drones/contract.md](../drones/contract.md)).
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
| Contract version | **0.8.0-alpha.2**, the version of the module it describes |
| Kernel required | 0.13.0-beta.5 or later, with the kernel features the module declares (an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`) |
| Modules required | `base`, and `tasks` 0.7.0-alpha.11 or later |
| Module interface | `i3cm:module@0.13.0` (a property of the build; clients do not see it) |
| Call shape | `POST /v1/modules/dms/ops/<operation>` with a JSON object of parameters |
| Answers | a JSON object; errors in the kernel's error envelope (`error_id`, `description`, `params`, `hint`) with the HTTP status of the table below |

This contract is for **HTTP clients** that bring items in (ingesters) and for admin clients.
Drones have their own contract ([../drones/contract.md](../drones/contract.md)); an ingester never
needs it.

Calls between modules (for example `alignRooms` called from another module's operation) have the
same outcomes, but they run inside the caller's order: any error aborts the caller's whole order.
There are no client classes and no `Idempotency-Key` for them.

**Unknown and unreadable ids.** Since 0.7.0-alpha.10 no operation tells an object that exists but
that the caller cannot read from an id that names nothing: both get the same answer, with the same
error id, status, `params` and hint, and nothing is written. For a document (`file`, `alignRooms`,
`retry`, `dismiss`, `releaseFromChannel`, `returnToChannel`) the answer is `object.not_found`
(404) with `params: {id}` and no hint; for a channel it is the operation's own answer for an
unknown channel (`dms.bad_channel` for `import`, `reportChannel`, `setChannelState` and
`resolveChannel`, `object.not_found` for `deleteChannel`, `rights.denied` for `adoptChannel` and
`releaseChannel`, `ok: false` for `mayIngest`); for a failure mark (`acceptFailure`) it is
`dms.bad_params`. A deleted object is not readable either, so it answers the same. The rights and
the state of an object are told only to a caller who reads it, with one exception by design: an
importer delivers into a channel it does not read, and learns the channel's state when it may
deliver into it. A caller that reads a record of a document (a clerk, the preparation
responsible) can tell a deleted document from one it may not read by the healing of `retry`
(the records are deleted only for a deleted one); the record names the document anyway.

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
| Module `dms` | entry `name = "dms"`, `loaded` and `active` in the tenant, `version` of the 0.8 line the client was built for, in SemVer order (this page: 0.8.0-alpha.2 or later, below 0.9.0; `dms` always declares its version, so a null `version` fails the check) |
| Kernel | `GET /v1/version`: 0.13.0-beta.5 or later |

A failing check is `stop`: the client names the version it found and the one it needs.
`module.upgrade_pending` (409) on any call is `wait` (the tenant is syncing the module).

**What may change within 0.x.**

- **Patch versions (0.8.x)** only add: new optional parameters, new fields in answers, new error
  ids for cases that were not reachable before, new conformance cases. A client ignores fields it
  does not know.
- **Minor versions (0.9, …)** may change operations, as 0.6, 0.7 and 0.8 did (section
  [8](#8-contract-history)). For 0.6, for example
  ([../planned.md](../planned.md)): documents lie in their channel's room by a filing rule
  (since 0.6.0-alpha.2); readers of channels and scan sources become assignments (since
  0.6.0-alpha.2); a new operation `deleteScanSource` (since 0.6.0-alpha.2); inbound channels replace scan sources (section
[3.3](#33-channels)), with the new operations `createChannel`, `setChannelState`
and `reportChannel`, `channel` in `import`, and a further preflight check of the configured
channel. A client pins the minor version it was built for.
- **Unknown answers.** An unknown `done` value is read as `done` (nothing stored). An unknown `dms.*`
  error id is read by its status: 400 and 404 as `stop`, 409 and 422 as `skip` (pending), 5xx as `retry`. A client names every unknown error id in its report, so that
  a new precondition the module reports is seen and the item can be taken up again.

## 2. Profiles and roles

A client account holds the profile its use needs; rights act in the room named and every room
below it. Profiles are assigned by a tenant administrator
([../tenant-admin/README.md](../tenant-admin/README.md)).

| Profile | Use | Rights in plain words |
|---|---|---|
| `dms:importer` | ingest | create documents in the module room `dms` and below it (which includes the rooms of channels). It **reads no documents**: `duplicateOf` and `params.existing` are answered only for documents the caller may read, so an importer usually gets neither. |
| `dms:clerk` | admin, and ingest with `file` | read, write, create and delete documents and binders; edit and delete images; read rooms; read the records the module keeps for later processing and the failure marks of the upgrade. Calls `file`, `retry`, `alignRooms`; in the module room also `sweepRecords` and `upgradeStock`. |
| `dms:sourceAdmin` | admin | **deprecated since 0.7.0-alpha.3**: no rights since 0.7.0-alpha.12 (up to 0.7.0-alpha.11 those of `channelAdmin`); not to be assigned, replace its assignments by `channelAdmin`. Up to 0.7.0-alpha.2 it read, wrote and created scan sources (`createScanSource`) |
| `dms:reader` | reading | read documents, images and binders, and the deprecated scan sources |
| `dms:sourceReader` | reading | **deprecated since 0.7.0-alpha.3**: no rights since 0.7.0-alpha.12 (up to 0.7.0-alpha.11 those of `channelReader`); up to 0.7 `upgradeStock` replaced its assignments at the rooms of channels by `channelReader`, since 0.8.0 only on an update from a version before 0.7.0-alpha.12 the update converts its assignments made by the module or by hand: at a channel's room it seats the holder (at the seat `recipients` since 0.8.0-alpha.5), at any other room (the root, the module room, an adopted channel's room) the holder gets `dms:reader` at the same room, what the profile read there up to 0.7.0-alpha.11; an update from a later version leaves them. An invited agent's copy is left (the kernel lets only the inviting person change it; it reads nothing then). Up to 0.7.0-alpha.2 it was assigned at a scan source's room and read the scan source too |
| `dms:channelAdmin` (since 0.6.0-alpha.1) | admin | replaces `sourceAdmin`: read, write and create channels in the module room (scanners too); needed for `createChannel` and `setChannelState`. Since 0.6.0-alpha.2 it is the profile that names a channel's readers (which grants them) and deletes channels, through `deleteChannel` only; it is recognised by `create@dms:Channel` at the module room. Since 0.8.0 it seats a channel's readers through `setChannelReaders` instead and reads the rooms in the module room (the channels' rooms with their seats). Up to 0.7.0-alpha.2 it also created and deleted scan sources (`createScanSource`, `deleteScanSource`, both gone). |
| `dms:channelReader` (since 0.6.0-alpha.1) | reading | **deprecated since 0.8.0** (replaced by the seat `recipients`, named `readers` up to 0.8.0-alpha.4, and its profile `readsChannel`; the update to 0.8 seats its holders and ends the assignments at channels' rooms; this version still declares it, deprecated): read documents, images and the channel, assigned at a channel's room (since 0.7.0-alpha.3 at a scanner's room too). `dms:reader` does not read channels (they carry the ingesters' error texts and refused items). |
| `dms:intakeResponsible` (since 0.6.0-alpha.1) | tasks | meant to receive the tasks of the inbound channels (section 3.3): reads channels wherever they lie (also adopted channels outside the module room) and the accounts and groups named as readers; writes a channel's name, description, location and `state` (directly, or through `setChannelState`, which also ends the run of errors): it reports, pauses and retires channels. Since 0.6.0-alpha.2 it does not name readers: naming a reader grants it the reader profile, which is for channel admins (`dms.channel_managed`). Room, `kind`, `ingestTypes` and `ingestRooms` are written by the module only: writing them is refused with `dms.channel_managed`. |
| `dms:preparationResponsible` (since 0.6.0-alpha.1) | tasks | meant to receive the tasks of rendering and unpacking: reads the records in the work room (with their earlier versions) and the documents and images they belong to. Since 0.6.0-alpha.2 it calls `retry` for any document that has a record of that kind, without being a clerk. |
| `dms:stockResponsible` (since 0.6.0-alpha.1) | tasks | meant to receive the tasks of the stock upgrade: reads the failure marks of the upgrade. Since 0.6.0-alpha.2 it calls `upgradeStock` (also with `retryFailed`) without being a clerk. The module recognises it by `create` on the failure marks in the work room, a right no other profile shipped carries: granting that right grants `upgradeStock`. Its holders may also create failure marks themselves, and the upgrade passes over every object that has a mark (until `retryFailed`). |
| `dms:readsChannel` (since 0.8.0) | reading | the profile of the seat `recipients` of a channel's room (named `readers` up to 0.8.0-alpha.4): read the channel's documents, images, the channel, its fault and refused items. Seated by a channel admin through `setChannelReaders`; may also be assigned directly at a room (same rights, but the holder is no reader of the channel). Replaces `dms:channelReader`, which keeps its rights until it is retired. |
| `dms:readsEInvoices` (since 0.8.0) | e-invoice drones | the profile of the seat `einvoiceProcessor` of a channel's room (accounts only; named `einvoice` up to 0.8.0-alpha.4), or assigned directly at a room with the room given (at the module room `dms` for every channel `dms` made; an assignment without a room given, such as one at the root room through `POST /v1/assignments` or the profiles of `POST /v1/drones`, reads nothing, see the drone contract, section 2): read documents, their work type `dms:EInvoicePending` (and write it, to lock and fail) and the log. Replaces `dms:einvoiceReader`. |
| `dms:keeper` | none | held only by the module's own carrier, which writes inside the module's operations and hooks. **No client account holds it.** |

**Since 0.6.0-alpha.1:** `dms:importer` is unchanged. `reportChannel` needs the right to deliver into the channel (`mayIngest`) or to create documents in the channel's room, which `dms:importer` gives there, and so does an importer profile of another module whose documents are documents of `dms` (the mail module's importer at a mailbox's room).

Since 0.6.0-alpha.3 the three roles get tasks of the module `tasks` (`tasks:Task`), attached to the objects of their process (section 3.3, Tasks); each role profile reads and writes those tasks where the objects lie (`intakeResponsible` in `dms`, the others in `dms-work`). Until 0.6.0-alpha.2 the roles were profiles only.

`file`, `retry`, `sweepRecords` and `upgradeStock` ask whether the caller is a clerk in a room by
the right `create@dms:Binder`; a profile that creates documents but not binders does not count.
Since 0.6.0-alpha.2 `retry` also takes `dms:preparationResponsible` (the right `history` on the
document's record of that kind, which no other profile shipped carries) and `upgradeStock` also
takes `dms:stockResponsible` (the right `create` on `dms:UpgradeFailure` in the work room). A
profile that carries these rights is granted these operations.

**Since 0.8.0:** the readers of a channel are the holders of the seat `recipients` (named
`readers` up to 0.8.0-alpha.4) of the channel's
room (kind `dms:channel`). `channelReaders` is derived from the seat and read only: a link or
unlink answers the kernel's `attribute.derived`. A channel admin seats and unseats a reader with
`setChannelReaders {room, seat: "recipients", holder, change: "seat" | "unseat"}` -> `{channel,
seat, recipients, recipientCount}` (`seat`: `recipients`; `recipients`: the seat's holders after
the change that the caller may read; `recipientCount`: all of them). **Since 0.8.0-alpha.5** the
seat `readers` is the deprecated former name, which this version still declares: `seat: "readers"`
is accepted as an alias and seats `recipients`; a holder still on the former seat is taken off it
in the same order (seating moves it over, unseating takes it off both), the answer shows the
holders of both seats and repeats the last two fields as `readers` and `readerCount`, the names
up to 0.8.0-alpha.4 (deprecated). The update moves the holders of the former seat by itself.
Any other seat is `dms.bad_params` (`param` `seat`; the seat `einvoiceProcessor` is seated by an
administrator directly). Only at a channel the module made (`dms.channel_managed` otherwise, and without
`dms:channelAdmin`), only a holder the caller reads (`object.not_found` naming the holder
otherwise; the account of an agent a person invited is never readable, so such an agent is never
a reader). An agent a person invited as the caller gets `object.not_found` for the holder (the
operation asks the kernel whether the caller reads the holder, and the kernel answers no for such
a caller), or `dms.channel_managed` without `dms:channelAdmin`; nothing is written. Seating twice
or unseating a holder not seated writes nothing. The module no longer makes or ends assignments
in its operations; the paragraphs below describe versions up to 0.7. The update to 0.8 (lifecycle
hook `upgradeChannels`) seats the readers of 0.7 by itself: every account or group linked at
`channelReaders`, and every holder of an assignment of `dms:channelReader` or `dms:sourceReader`
at the channel's room made by the module or by hand, holds the seat afterwards; those assignments
end once the seat is held, so no reader loses access in between. Since 0.8.0-alpha.5 the same
goes for assignments of `dms:einvoiceReader` made by hand (one room, no mask): at a channel's room
the account takes the seat `einvoiceProcessor`, at any other room it gets `dms:readsEInvoices` at
that room. A channel the module made is
deleted only through `deleteChannel` (`dms.channel_managed`, 409, for a direct delete, and since
0.7.0-alpha.32 also when it would go with a whole it hangs at as a part); an adopted channel that
goes with a whole needs the right to delete it as a whole object (`rights.denied` otherwise).

**Since 0.6.0-alpha.2:** the module makes the assignments of the reader profiles itself: each
account or group named in a channel's `channelReaders` gets `dms:channelReader` at the channel's
room (up to 0.7.0-alpha.2 `dms:sourceReader` at a scan source's room), with the origin
`module:dms`; one removed from `channelReaders` loses it. A channel with readers is deleted only
through `deleteChannel` (up to 0.7.0-alpha.2 also `deleteScanSource`), which ends the readers'
links first; a direct delete of it answers `dms.channel_managed` (409), because nothing can end the
assignments once the channel is gone: a channel made by `dms` goes with `deleteChannel`; an
adopted channel is
deleted by its own module once its readers are gone (it has none since 0.6.0-alpha.2; the step
`readers` of `upgradeStock` unlinks any left from before). Since 0.7.0-alpha.5 `deleteChannel`
answers `dms.channel_foreign_type` (409, `params.type`) for a channel made by `dms` that carries a
type of another module: a tenant administrator detaches that type, then the call is repeated;
`adoptChannel` refuses a channel made by `dms` with `dms.bad_params` (`param` `id`). An assignment an administrator made stays as it is and is not made twice. Naming a reader grants: only a channel
admin names readers, and `channelReaders` is set only on channels with a room made by `dms`
(`createChannel`); who reads an adopted channel is answered by the module that owns the object.
`dms:channelAdmin` no longer deletes channels directly: it calls `deleteChannel`.
Since 0.7.0-alpha.32 (in 0.7) a reader was named once: a second link of an account or group the
channel's `channelReaders` listed already answered `dms.channel_managed` (409, "a reader of the
channel already"); since 0.8.0 `channelReaders` cannot be linked at all and a holder holds the seat
once. A channel deleted along with a whole (linked as its part through a reference that is not the
module's, on a kernel that runs the delete checks of such parts) is refused with
`dms.channel_managed` (409) when the module made it (in 0.7: when it had readers), whoever deletes
the whole; any other channel needs the right to delete it as a whole object, as the kernel decides
it for a delete by name (the right on `*` or on a type the channel has carried since its creation;
for an adopted channel, its module's), else `rights.denied`. A document deleted along with a whole
needs that right on the document as well. A caller who cannot read the part gets the kernel's
generic refusal of a part's delete.

The profiles of drones (`dms:renderer`, `dms:unpacker`) are in the drone contract.

## 3. Feature sets

The operations of this contract fall into two feature sets, which client libraries may offer as
separate features:

| Feature | Operations | Kernel parts used |
|---|---|---|
| **ingest** | `import`, `file` | upload tickets, `Idempotency-Key` |
| **admin** | `createChannel`, `retry`, `dismiss`, `alignRooms`, `sweepRecords`, `upgradeStock`, `acceptFailure` | `Idempotency-Key`, paging by cursor |

`alignRooms` is also called by other modules (as their carrier) after they move frozen documents
of `dms`.

`releaseFromChannel` and `returnToChannel` (since 0.7.0-alpha.4) belong to no feature set: only the
carrier of the module that adopted a channel calls them, from its own operations (see
[../developer/operations.md](../developer/operations.md#releasefromchannel-and-returntochannel-since-070-alpha4)).

Since 0.6.0-alpha.1: `reportChannel` and `myChannels` join **ingest**, `createChannel` and `setChannelState` join
**admin** (section [3.3](#33-channels)); since 0.7.0-alpha.1 `resolveChannel` joins **admin**.

A third feature set, **drone**, has its own contract ([../drones/contract.md](../drones/contract.md)).

### 3.0 Storing never waits

A client that stores documents is done as soon as `dms` has accepted the call: `import` or
`file` answered with success (or as a duplicate). Everything after that (texts, renditions, the
parts of an archive) happens later without the client and never blocks storing.

- No client of the feature **ingest**, and no layer on top of `dms`, waits, polls or blocks for
  that later processing. A missing text, rendition or part is never a reason to keep an item open.
- **Pending** for a storing client means only that the server has not accepted the item yet
  (it answered `wait`, or a skip reason marked pending). It never means "later processing has not
  finished".
- **One exception** (since 0.7.0-alpha.1): replacing the content of an existing archive while it is
  being unpacked is answered `lock.held` until the unpacker's lock ends; wait and repeat (section 6).
  Storing new documents is not affected.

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
- **Content hash.** The parameter `contentHash` (of the drone operations) is `sha256:` followed by
  the 64 lowercase hexadecimal digits of the content's SHA-256. The kernel reports the digits
  without the prefix, in `content.sha256` of the object view (and as `sha256` in the answer of an
  upload); the client adds `sha256:`. It is compared as a string. The attribute
  `dms:Document.contentHash` is deprecated since 0.6.0-alpha.3: the module no longer writes it,
  and a client must not read it as the content's hash (use `content.sha256`).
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
- **Live references and deletes** (since 0.7.0-alpha.16, kernel 0.13.0-beta.1). The kernel refuses
  a whole order (`object.referenced`) that deletes an object a live object outside the order still
  points at (someone's task that concerns a part, a binder that holds it). Where the module
  deletes several objects in one call (parts of an archive, images, records, failure marks), it
  asks the kernel first, as its carrier, and leaves such an object in place; the rest of the call
  goes through. The answer then carries
  `"referenced": {"count": <n>, "items": [{"id": "<object>"}], "moreHidden"?: true, "more"?: true}`:
  `count` the objects left in place that the caller may read, `items` the first 10 of them,
  `moreHidden: true` when objects the caller may not read were left in place as well (they are
  neither counted nor named), `more: true` when objects were left in place without a proof either
  way: one call asks the kernel at most 16 questions, and once they are spent, only what was proven
  free is deleted. The referencing objects and the number of references are never named.
  `referenced` is absent when nothing was left in place. It is information, not an error: a client
  reports it and goes on (class `done`); the object is taken by a later call of the same operation
  once the reference is gone (`sweepRecords` for records and loose objects, a new unpacking for
  parts). The parts of an archive are asked a page (about 200) at a time: a call that leaves
  parts in place deletes the others, and answers `more` only when it deleted something; when the
  referenced parts fill every page the call may ask (up to four) it deletes nothing, answers
  without `more` and with `referenced.more: true`, and the references must end before a later call gets further. Answers
  that carry it: `retry`, `sweepRecords`, `upgradeStock`, and the drone operations `render`,
  `addParts`, `finishUnpack`. A single object the caller asks to delete is refused instead:
  `deleteChannel` answers `dms.referenced` (409) with `params.count`, the referencing objects the
  caller may read, and `params.moreHidden: true` when there are others.

### 3.2 Classes and attempts

Each outcome maps to one client class. The classes are the base classes of the kernel's
contract; `dms` only says which of its answers set which class.

| Class | Meaning for the item |
|---|---|
| `done` | the item is finished. A replayed answer (`Idempotent-Replay: true`) is `done` with the flag `replayed`. |
| `duplicate` | the item is finished and the server already had its content. The kernel never reports duplicates (an upload does not tell whether the content exists); the `dms` adapter sets this class from `duplicateOf` in the answer of `import` (stored, pointing to the original), and per part from `dms.duplicate_part`. Since 0.7.0-alpha.1 a duplicate is always stored; up to 0.6.0-alpha.5 `import` refused one from the same channel or scan source with `dms.duplicate` (409, nothing stored), and an adapter that talks to such a version still maps that answer to `duplicate`. A replayed answer of this kind stays `duplicate`, with the flag `replayed`. |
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
| `lock.held` (409) | base: own lock known to this process `stop`, own lock unknown to it `wait`, someone else's lock `wait` until `params.expires`, then `skip`, `locked` | section 6 |
| `version.changed` (409) | base: `retry` with the same key (no `dms` operation takes an expected version from the client) | section 6 |
| `order.retry` (409), `tenant.busy` (409) | `wait` | repeat with the same `Idempotency-Key` |
| `module.timeout` (400) | `retry` 2 or 3 times with back-off, then `skip`, `timeout` (pending) | the order was rolled back whole and the key is free again; section 6 |
| `module.upgrade_pending` (409) | `wait` | |
| `tenant.syncing` (503) | `wait` (honour `Retry-After`) | the tenant's modules are being synced, for example while a module's lifecycle hook runs in sections (kernel 0.12.4). This error belongs to the kernel's contract and is listed here until that contract is published. |
| `idempotency.*` | see [3.1](#31-common-rules) | |
| `object.not_found` (404), `rights.denied` (404) | base: `skip` per object (`not_found`, `rights_denied`), with a stop threshold: after 20 distinct refusals in a run, `stop`. `rights.denied` on an account-wide route (an upload token, the preflight, an operation that names no object) is `stop` at once. Tables below name the adapter overrides. | `object.not_found`: missing or not visible to the caller; `rights.denied`: the caller lacks the right for this action (also given instead of `lock.held` or `version.changed` for an object the caller cannot read) |
| `dms.bad_params` (400), `dms.unknown_operation` (400) | `stop` | a client fault; `params.param` names the parameter |
| `dms.order_result` (400) | `retry` | the kernel did not report what the module expected |
| `dms.no_module_room` (404) | `stop` | the tenant lacks the module room |
| `dms.document_managed` (409) | `stop` | since 0.6.0-alpha.5: a create or update of a document that sets or empties `contentPending`, the mark of new content the module keeps; leave the attribute out. Since 0.7.0-alpha.31 also a link of an existing object at `container` of a document or `document` of an image (`params.what` the end), and an attach of a document or image type to an existing object of another type (`params.what` the type); see section 3.3, "Parts of documents and images" |

### 3.3 Channels

> **Since 0.6.0-alpha.1**, on kernel 0.12.7 or later. Nothing in this section is answered by
> module 0.5.x. The decision is recorded in
> [../decisions/0019-inbound-channels.md](../decisions/0019-inbound-channels.md). Operations and
> changes marked "since 0.6.0-alpha.1" in section 4 belong to it. Since 0.6.0-alpha.2: the readers
> as assignments, the filing rule and `deleteScanSource`. Since 0.6.0-alpha.3: the tasks (below).
> Since 0.8.0: the readers as the seat `recipients` (up to 0.8.0-alpha.4 `readers`) of the channel's room. Still planned: the setup
> page for channels.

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
| `channelRoom` | the channel's own room (opposite end at the room: `channel`). Only this end makes a room a channel's room |
| `ingestTypes?`, `ingestRooms?` | what an ingester must be allowed to do to deliver into the channel: create an object of every type in `ingestTypes` (absent: `dms:Document`) in every room in `ingestRooms` (absent: the channel's `channelRoom`). No read right is required: an ingester may be blind. Absent on channels made with `createChannel`; set by `adoptChannel`, for a mailbox the mail module's types and the rooms in which its import actually creates mails. Checked by `mayIngest`, read by `myChannels`. A type that needs a host type (a facet) must be named together with its host: alone it can never be created, so no ingester could ever deliver into the channel; the module cannot check this at run time. |
| `einvoiceDetection?` | since 0.7.0-alpha.15 (first form): when `true`, documents of the channel (linked at `channel`, or lying in its `channelRoom`) with content of the media type `application/xml`, `text/xml` or `application/pdf` get the work type `dms:EInvoicePending` with each new content, for a drone that reads e-invoices (drone contract, section 10). Off when absent. Set with `createChannel`; changed by a channel admin (`create@dms:Channel` at the module room) at a channel whose room `dms` made, or by the carrier of the module that owns an adopted channel; anyone else, the intake responsible included, gets `dms.channel_managed` (409), and an update that repeats the current value passes. The switch decides that the content of the channel's documents is read into another module's data, so it is a decision of the channel's administrator, not of whoever may write the channel (decision of this version, first form). Turning it on gives documents already stored no work (`retry` with `what: "einvoice"` does, per document); turning it off takes no work off: work attached stays until it is finished or started again; new content after that gets none. |
| `formerRooms?` | since 0.7.0-alpha.6: the rooms an adopted channel lay in before `adoptChannel` moved it, while its documents may still lie there by a placement of their own; emptied once they are through. Written by the module only (`dms.channel_managed` for anyone else) |
| (managed) | `channelRoom`, `kind`, `ingestTypes` and `ingestRooms` decide who may deliver into the channel: only the module's carriers set them (in `createChannel`, `adoptChannel` and the upgrade; up to 0.7.0-alpha.2 also `createScanSource`). Any other change of them (an update that repeats the current value passes), a link or unlink of `channelRoom` (also for a channel the same order creates: a channel a writer creates directly has no room and takes nothing), attaching `dms:Channel` to an existing object, and a create of a channel together with other types (since 0.7.0-alpha.3 `dms:ScanSource` included), with ingest lists, or of the kind `mailbox` answer `dms.channel_managed` (409, `stop`). |
| `channelReaders` | the accounts and groups that read the channel's documents. **Since 0.8.0** derived by the kernel from the holders of the seat `recipients` of the channel's room (and of the deprecated seat `readers`) and read only (a link or unlink answers `attribute.derived`; seat readers with `setChannelReaders`); the update to 0.8 seats the readers of 0.7. Up to 0.7: since 0.6.0-alpha.2 the module gives each of them an assignment of `dms:channelReader` at the channel's room (up to 0.7.0-alpha.2 `dms:sourceReader` at a scan source), and ends it when the reader is removed or the channel is deleted through `deleteChannel`. Set only on channels with a room made by `dms` (directly under the module room), and only by a channel admin (`create@dms:Channel` at the module room); any other link answers `dms.channel_managed` (409), a caller who cannot see the channel gets the kernel's answer for an unknown object. A reader is named once (since 0.7.0-alpha.32): a link of an account or group listed already answers `dms.channel_managed` (409). An adopted channel has no readers here: who reads it is answered by the module that owns the object. An invited agent cannot name readers (the kernel refuses module code to create rights for it). |
| `state` | `active`, `paused` or `retired`; searchable. `failing` was a state up to 0.6.0-alpha.5 and is deprecated: the module no longer sets it, and `upgradeStock` turns it into `active` with a fault |
| (no times) | since 0.7.0-alpha.1 a channel keeps no times of its own: `lastImportAt` and `lastSeenAt` (the last import and the last report up to 0.6.0-alpha.5) are no longer declared, so the kernel neither returns nor accepts them. The last delivery is the newest document at the channel's end `arrivals` (`_createdAt`; the column `arrived` of the view `dms:channels`) |
| `failingSince?`, `lastErrorAt?`, `lastError?`, `lastErrorText?`, `lastErrorBy?`, `errorRun?`, `rejectedCases?`, `rejectedOpen?`, `lastRejectedAt?` | deprecated since 0.7.0-alpha.1: where versions up to 0.6.0-alpha.5 kept the last error and the refused items. No longer written; `upgradeStock` moves them into the two types below and empties them. Read `dms:ChannelFault` and `dms:RejectedCases` instead |

Since 0.7.0-alpha.1 two types of their own, attached to the channel and written by the module
only, carry what goes wrong. Both require `dms:Channel` (the kernel answers `integrity.violated`).
While a fault or refused items are attached, the kernel refuses to detach `dms:Channel`. Since
0.7.0-alpha.8 the owning module gives an adopted channel up with `releaseChannel` (section 3.3,
"Giving a channel up"), which takes the fault and the refused items off. Up to 0.7.0-alpha.7 `dms`
had no such operation: someone with `dms:intakeResponsible` (or a channel admin) first stopped the
ingester, resolved the fault (`resolveChannel`) and removed the refused items; then the owning
module detached `dms:Channel` or deleted its object. The ingester is
stopped first because `reportChannel` still attaches a fault or refused items on a paused or
retired channel. Deleting the object needs `delete` on `*` in its rooms, or else `delete` on every type it carries, so a module that holds `delete` only on its own types cannot delete it either while a fault or refused items are attached.

| Type and attribute | Meaning |
|---|---|
| `dms:ChannelFault` | the stream reports errors; attached at the first error report, taken off by a report `ok`, an `import` into the channel that stores its document (not one refused as a duplicate), or `resolveChannel` |
| `code`, `text?`, `reportedBy?` | the last error reported: its code (searchable), its text, the reporting ingester if named |
| `since`, `lastAt` | the first and the last error of the run |
| `run` | the error reports in a row |
| `dms:RejectedCases` | items reported as finally refused (`reportChannel` with `rejected`); stays when the stream works again, until a person clears it (detaches the type, or empties `cases` and sets `open` to 0; the subject of an open intake task names the items until the next report) |
| `cases?` | the cases (`code`, the sender's key `ref`, `at?`, `ingester?`), merged by `code` and `ref`, at most 1,000 |
| `open`, `reportedAt?` | the number of items open (counts on beyond the cases kept), and when the last one was reported |

A document shows its channel at `channel`; a channel shows its documents at the opposite end
`arrivals`.

**The filing rule (since 0.6.0-alpha.2).** A document with `channel` lies in the channel's room:
the module's placement rule `documentsAtChannel` places it there while `channel` is set and ends
its ordinary placement in the module room `dms`. When `channel` ends, the rule's placement ends,
and a document left without a room goes back to `dms`. The rule's placement belongs to the rule:
removing it answers the kernel's `placement.owned`, and `file` refuses to take a document out of
a channel's room anyway. The rule makes `channelRoom` a room end: only the module's own code links
it (others get the kernel's `placement.end_reserved`, 409, also for a channel the same order
creates). When this version is installed, the kernel applies the rule to the whole stock. The
link `channel` of a document is the module's as well: only its own code makes or ends it
(`import`, `upgradeStock`, `releaseFromChannel`, `returnToChannel`); anyone else gets `dms.channel_managed` (409), and a caller who cannot
see the document gets the kernel's own refusal. Documents of other modules' types
are never linked (see `adoptChannel`).

**Links that take one target (since 0.7.0-alpha.30).** The deprecated link `source` of a document
(from which `upgradeStock` links `channel`) is the module's as well: a link or unlink of it by
anyone but the module's own code answers `dms.channel_managed` (409). The module's own code
does not link a second target at an end that takes one either: `channel` and `source` of a
document, `channelRoom` of a channel and the room's end `channel` (a room is the room of one
channel only), and `releasedFrom` of a document (the link `channelReleased`). Such a link is
refused with `dms.channel_managed` (409, `params.what` names the end) while the end holds a
target, also when the earlier link would end later in the same order; the module ends the
earlier link first. Anyone else gets the general `dms.channel_managed` for these links, the same
whether the end is taken or not.

**Parts of documents and images (since 0.7.0-alpha.31).** The kernel deletes a whole with its
parts, without the checks the module makes before deleting each of them. So what becomes a part
is checked when it is linked: a link at `container` of a document (the part of an archive) or at
`document` of an image is accepted only for a part that is new in the order (created or cloned in
it, named by its local name `ref`; also the links a `create` with `sameWholeAs` or a clone makes)
or when the module links it. Linking an existing object as a part, also an existing document, is
refused with `dms.document_managed` (409, `params.what` names the end); create the part in the
same order as its link, or clone it. Unlinking a part is not restricted by the module. Likewise an
`attach` of `dms:Document` (or a subtype) or `dms:Image` to an existing object is refused with
`dms.document_managed` (409, `params.what` names the type) unless the object carries that type
already (a subtype attached to a document), the object is new in the order, or the caller is the
module or another module's carrier attaching a type of its own namespace. Other types attached to
documents (a task, for example) are not affected. Parts linked through another module's own part
reference are that module's to guard.

Consequences: a part created in an earlier order of the same transaction and linked by its id is
refused (link it in the order that creates it); a local name that has the form of an id counts as
an existing object. A part can be unlinked, but not linked again, so moving parts between archives
is the module's. Another module's carrier is refused too when it links an existing document at
`container` or attaches plain `dms:Document` to an object of its own (a subtype of its own
namespace passes).

A document that still has `source` but no `channel` (stored from a scan source before 0.6.0)
blocks `deleteChannel` of that scanner channel, and no operation ends its `source`: delete such
documents first.

**Deleting an adopted channel's room.** Because `channelRoom` is a room end of the kernel, a
module that adopted one of its objects as a channel deletes in this order: the object (or its
channel part) first, then the room. Deleting the room while the channel still links it is refused
by the kernel (`placement.end_reserved`).

**Scan sources become channels.** A scan source of 0.5 becomes a channel of kind `scanner` with
**the same object id**: when the module is activated or upgraded, its lifecycle hook attaches
`dms:Channel` to every scan source and copies its name, location, description, last import, room
and readers, before any operation of the new version is answered (a scan source is now a facet
that requires `dms:Channel`). Until the hook is done the module answers `module.upgrade_pending`.
A frozen scan source cannot take the new type: the hook leaves it, and the kernel lists it as an
unmet requirement (`requiresUnmet`) in its upgrade report; an import into it answers
`dms.bad_channel`. An administrator creates a new channel for that scanner and configures the
ingester with its id. A scan source whose room is the room of another channel becomes a channel
without a room, which takes no documents. A clerk runs `upgradeStock` once more after the sync. Its
documents keep their ids; a step of the stock upgrade (`upgradeStock`) sets `channel` from
`source` on the documents that are **not frozen** (a frozen document cannot take a new reference
value). Since the scan source object is the channel object, the `source` of any
document, frozen or not, already points to its channel. The old attributes of the scan source stay
readable (read only). Up to 0.7.0-alpha.2 the old names stayed accepted as aliases: `source` in
`import`, `createScanSource`, and the profiles `sourceReader` and `sourceAdmin`. **Since
0.7.0-alpha.3** `import` refuses `source` (`dms.bad_params`, `params.param: "source"`),
`createScanSource` and `deleteScanSource` are gone (a scanner is created with `createChannel`
`kind: "scanner"` and deleted with `deleteChannel`), and the two profiles are deprecated with the
rights of `channelReader` and `channelAdmin`. `Document.source` itself stays readable for as long
as frozen documents need it.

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
HTTP clients never call it. `createChannel` is for channels that `dms` itself holds. A module that
creates a new object of its facet type together with `dms:Channel` gives `name`, `kind` and
**`state`** (all three are required attributes of `dms:Channel`; `"state": "active"` for a channel
that takes documents at once), and at most `description` and `location` besides; the room and the
ingest lists come through `adoptChannel`. Since 0.7.0-alpha.6, `adoptChannel` with another room
(the object moved) also takes the channel's documents out of the old room where they lie there
by a placement of their own, a page of 100 at a time (`moved`, `skipped`, `skippedCount`,
`align` up to 0.7.0-alpha.18, and `more` with `next` for the rest; pass `next` unchanged). Since
0.7.0-alpha.19 the parts, images and loose objects of each document come along in the same order
(a part or image keeps a placement of its own, now in the new room); a call spends at most 500
reads, 250 movements and 2.5 seconds and then answers `next` where it stopped, with `at` (no longer
a multiple of 100) and, within a document's followers, `walk`; when the check for documents of
other modules does not get through within a call, nothing moves yet and `next` carries `checked`;
a document with a follower the module cannot move (another module's type, unreadable, no
placements, deeper than 32 levels) is left (`skipped`); there is no `align`. Since 0.7.0-alpha.17 a
document left (`skipped`) keeps the old room in `formerRooms` after the last page, which then says
`left: true`, and `next` carries `left` as well (the parameter `left?` of `adoptChannel`). A channel with 10 moves not
through yet is not moved again (`dms.moves_pending`, 409; since 0.7.0-alpha.17 `params.documents`
names up to 10 documents still there that the caller may read, with `count`, `moreHidden?` and
`countTruncated?`). A document that stays for good holds the move until it is released from the
channel (`releaseFromChannel`), its own placement in the old room is removed, or its module
removes its type.

Since 0.7.0-alpha.21 `releaseFromChannel` and `returnToChannel` take the document's parts and
images (at every level) out of the room the document leaves (the channel's room, or `from`), in
the same order as the document, as `file` with `from` does: the answer adds `followers: {placed,
removed, left?, skipped?, skippedCount?, moreHidden?, recover?}`, and `next` may carry `from`, `room` and
`walk`; the calling module passes it unchanged to `alignRooms` (as the same carrier) until no
`more`. That works for the rooms of the channel (the `next` of `releaseFromChannel`); the `next` of
`returnToChannel` leaves `from`, which is not the channel's, and goes on only for a clerk there. `returnToChannel` moves the followers only after the caller's own `remove` went through.

**Readers and invited agents.** Since 0.8.0 the readers are the holders of the seat `recipients` of
the channel's room, seated and unseated only through `setChannelReaders`: an agent a person invited
seats and unseats no one (`object.not_found` for the holder, or `dms.channel_managed`), and the
account of such an agent cannot hold the seat. Class `stop`: a person does these steps. Up to 0.7,
with kernel 0.13.0-alpha.2 and later, an order started by such an agent could not end assignments:
unlinking a reader of a channel, `deleteChannel` of a channel with readers and `releaseChannel` of
a channel with readers failed in such an order as a whole with 404 `grant.reserved`
(`params.reason: "delegated"`; an agent's own unlink by REST: 404 `rights.denied` with the same
reason), and linking a reader failed the same way.

**Giving a channel up (since 0.7.0-alpha.8).** Before that module deletes its object, or when the
object is to stop being a channel, it calls `releaseChannel` `{id, dryRun?}` from its own operation,
on a handle of its carrier (between modules only; HTTP clients never call it). The checks of the
caller are those of `releaseFromChannel`, and the caller must read the object and may write its
types there, as in `adoptChannel`; anyone else, and any caller at a channel `dms` made, gets
`rights.denied`; a scan source of an earlier version is refused with `dms.bad_params`. The channel
must be `paused` or `retired` (`dms.channel_active`, 409), no document may be linked to it at
`channel` (`dms.source_in_use`, 409, `params.documents`: take such documents out with
`releaseFromChannel` or delete them first, since the filing rule stops with the channel), and the
module's task part on it must be one `tasks` lets go (`dms.foreign_task`, 409, for one with a
parent, subtasks or a recurrence). Documents released from the channel do not refuse it; their
link back ends. The carrier of `dms` ends the links to released documents (up to 0.7 also the
readers' links), at most 100 per call: a call that leaves links writes only these
unlinks and answers `released: false`, `more: true` and `next` (call again with it; a repeat is
safe). The last call also takes off the fault with its task, the refused items and the room link,
and detaches `dms:Channel`; the object, its own types and its room stay. Answer:
`{id, released: true, rejectedCases, releasedDocuments, task?}` (up to 0.7 also `readers`; `task`: `detached`, or
`denied` when the carrier may not take the module's task off and leaves it); an object that is no
channel (any more) answers `released: false` and writes nothing. `dryRun: true` writes nothing
and answers the counts of all calls for a delete dialog: `{id, dryRun: true, released: false,
state, fault, rejectedCases, releasedDocuments, documents, blockedBy}` (up to 0.7 also `readers`),
`blockedBy` naming the error ids a real call would answer.

The module calls `releaseChannel` before it touches its facet type. A module whose facet type is
its only type on the object (a mailbox) calls `releaseChannel`, then deletes the object in the same
operation: deleting then needs only `delete` on its own type, and `@requires` is checked at the end
of the order. Detaching the facet type first would leave the channel without a type of the module,
and `releaseChannel` would answer `rights.denied`. A module that keeps the object detaches its
facet type after `releaseChannel`, in the same call, or the kernel refuses the order
(`integrity.violated`, `type.precondition`). Links at the channel that the carrier of `dms` cannot
see would make the kernel refuse the detach of `dms:Channel` (`integrity.violated` with
`reference.type_lost`).

**The ingester's rule.** An ingester (the client that brings documents in) always stores **into a
channel**, whatever the source: it is configured with the id of its channel and sends it as
`channel` with every `import`.

- It reports the health of its stream with `reportChannel` (on each poll, or after each batch):
  `{channel, ok: true}` when the stream works, `{channel, error: {code, text}}` when it does not
  (the scanner is offline, the folder cannot be read, the mailbox refuses the login). It does
  **not** report a broken stream by failing imports, and it never makes up an import to signal it.
  An error of a single item (a bad message, a file too large) is not a stream error: it never
  goes to the channel's fault. An item that the system **finally refuses** (a final `skip`, for example
  `dms.concern_not_readable`: the importer cannot read an object named in `concerns`) is reported
  as well, in the list `rejected` of `reportChannel`, so that a person sees it (see Tasks below). A
  `stop` such as `rights.denied` on the target room concerns the configuration, not the item: it is
  a stream error and goes to `error`.
- A report is cheap and never waits for later processing; storing never waits for it either
  (section [3.0](#30-storing-never-waits)). A failed report never holds up storing: whatever
  class it gets, the ingester goes on with its items, and the next poll reports again.
- **Preflight, in addition to section 1:** the configured channel exists and is `active` (with
  or without a fault; `failing` under a version up to 0.6.0-alpha.5). An account that may read the channel (`dms:channelReader` at its room) reads it with
  `GET /v1/objects/<channel id>` and checks `state`. An importer reads nothing; it learns the same
  from the first `reportChannel` answer (`state`) or the first `import`: `dms.bad_channel` and
  `dms.channel_retired` are `stop`, `dms.channel_paused` is `wait`.

**States.**

| State | Set by | `import` | Meaning |
|---|---|---|---|
| `active` | `createChannel`, `setChannelState` | accepted | the channel is in use; a fault (`dms:ChannelFault`) says whether its stream reports errors, and documents that still arrive are stored |
| `failing` (up to 0.6.0-alpha.5) | `reportChannel` after 3 consecutive error reports | accepted | deprecated: since 0.7.0-alpha.1 a report never changes the state, and `upgradeStock` turns `failing` into `active` with a fault |
| `paused` | `setChannelState` | 409 `dms.channel_paused`, `wait` | an administrator stopped the channel for a while |
| `retired` | `setChannelState` | 409 `dms.channel_retired`, `stop` | the channel is out of use; its documents stay |

`reportChannel` never changes the state (up to 0.6.0-alpha.5 it switched between `active` and
`failing`). `paused` stops only the inbound direction: a module that also sends through the channel
(a mailbox) may go on sending while it is paused; a `retired` channel does neither. A module's own
import operation (the mail module's import, for example) checks `paused` and `retired` itself and
answers with the same error ids, `dms.channel_paused` and `dms.channel_retired`, so that a client
reads the same classes whichever operation stores into the channel. Retiring is not deleting:
removing a channel with its room is a separate step, `deleteChannel` (since 0.6.0-alpha.2,
section 4.3).

**Tasks** (since 0.6.0-alpha.3, which required the module `tasks` 0.7.0-alpha.9 or later;
since 0.6.0-alpha.4, and in the current version, `tasks` 0.7.0-alpha.11 or later is required; the table below is the design, the paragraph after it what is built). `dms` creates no task objects of
its own:
an object that needs a person gets the task module's facet and so appears in the central task
list; its state is kept once, on the object. A task goes to the role responsible for its process;
who holds the role is set per tenant. The role's profile (section 2) brings the read rights the
task needs; the task facet grants none. The reasons are the object's own attributes and types (for
a channel its fault, `dms:ChannelFault`, and its refused items, `dms:RejectedCases`); `dms` writes the task's message from them, keeps it current,
and removes the facet when nothing is open any more, so one object carries at most one task.

| Process | Role | Becomes a task | Ends |
|---|---|---|---|
| inbound channels | `dms:intakeResponsible` | a channel whose fault counts three errors in a row; a channel without readers; items reported as `rejected` (the cases, code and the sender's key, never content, collected on the channel: at most one task per channel, updated with each report) | `active` again, readers named, the refusals resolved by a person |
| rendering and unpacking | `dms:preparationResponsible` | a record whose drones gave up: `failed` at the third try, or an unpacking left `partial` | `retry`, or the document is deleted |
| stock upgrade | `dms:stockResponsible` | an object `upgradeStock` marked as failed | a later `upgradeStock` moves it |

A failure below the limit of tries is drone work, not a task. An outcome `skipped` (for example an
archive over the limit) is a documented end, not a task. Clients do nothing for these tasks beyond
reporting.

**Built in 0.6.0-alpha.3.** The module attaches `tasks:Task` with a one-line `subject`, `status:
"open"` and `role`, and no assignees or due date. Each task write is an order of its own, right
after the module's write that opens or settles the object, computed from the object as it is then:

- a channel whose room `dms` made turns `failing`: role `dms:intakeResponsible`, subject with the
  channel's name, since when it fails, the errors in a row, the last error code and the refused
  items open; kept current by `reportChannel`. Since 0.7.0-alpha.1 the task follows the fault: it
  is attached once `dms:ChannelFault` counts three errors in a row while the channel is `active`
  ("since" is the first error of the run), and detached with the fault (`reportChannel` with `ok`,
  an `import` that stores its document, `resolveChannel`); `setChannelState` to `paused` or `retired`
  takes it off and leaves the fault, `active` again brings it back while the fault stands (up to
  0.6.0-alpha.5 it followed the state `failing`). Adopted channels get no task of `dms`: the
  module that owns the object runs its process and may attach its own. Channels without readers
  and refused items alone open no task yet;
- a rendering or unpacking given up (the third failed try at the last stage; a PDF's text layer
  hands on to docling, and a failure of docling after an earlier stage keeps the earlier `md`):
  role `dms:preparationResponsible`, at the record (never at the document, which may be frozen),
  subject with the document's id and the stage; detached by `retry`, `dismiss` (since
  0.6.0-alpha.4), a later success or `md` written another way; an unpacking left `partial` opens
  no task;
- a failure mark of `upgradeStock` turning final (three failures): role `dms:stockResponsible`, at
  the mark, subject with the step and the object's id; the mark's delete (`retryFailed`, the
  object came through, the object deleted) takes the task part with it, and `acceptFailure`
  (since 0.6.0-alpha.4) detaches it.

**Accepting without fixing** (since 0.6.0-alpha.4). Each task has an operation that settles its
object without fixing the cause: `resolveChannel {channel}` (since 0.7.0-alpha.1) or
`setChannelState` with `paused` or `retired` for a channel;
`dismiss {id, what: "render" | "unpack", note?}` for a rendering or unpacking given up (the
record is closed as `skipped` with the note `dismissed` and the flag `dismissed`, bound to the
record's version; same callers as `retry`; a second call answers the same; work that is not
given up is `dms.not_given_up`, 409, a document without such a record `dms.no_record`, 404); `acceptFailure {id}` for a final failure mark (the mark gets
`acceptedAt` and stays, listed by `@dms:acceptedFailures`, so the object is still passed over; same callers as `upgradeStock`; a
mark below three tries is `dms.not_final`, 409). Both answer `task` as above. Who dismissed or
accepted, and when, is read from the object's version list (`GET /v1/objects/{id}/versions`,
`at` and `account`; `account` is the calling person of the module operation), with `history` on
the record or mark; the list cannot be filtered by account.

Subjects carry ids, never titles or file names. A deleted object takes its task part with it;
since 0.7.0-alpha.14 `dms` detaches `tasks:Task` in the same order right before the delete (from
`tasks` 0.8 the marks of an open task go with the detach, which the kernel would otherwise ask
`delete` on), except a task with the role of another module or with a parent, subtasks or a
recurrence. Either way the carrier needs `delete` on `tasks:Task` where the object lies. **Only the role of its kind is the module's**: a task part with any other role is
never changed or taken off, and none is attached beside it; nor is a task of the module that got a
parent, subtasks or a recurrence. Nobody closes a task with a role (`tasks` 0.7.0-alpha.8 and
later refuse `done` and `cancelled` with `tasks.status_reserved`); it ends when the module detaches
it. Since 0.6.0-alpha.4 a task closed under an earlier `tasks` while its object is still open is
opened again (`status: "open"`, answered `updated`); it is detached when the object is settled,
and a later problem gets a fresh task. A task write the carrier may not make is skipped; the module's own write
stands. A task write that `tasks` refuses after the module's own checks fails the whole call,
the triggering report or result included, with the error of `tasks` (the kernel has no sub-order
a module could catch). The attach writes the type with its role in one operation and names every other attribute of
`tasks:Task` empty (up to kernel 0.12.8 a part attached again brings back the earlier one's
values); the detach first ends every link of the task part (people may link assignees,
escalation or related objects; up to kernel 0.12.8 a type with links cannot be detached); updates
write only `subject`. The module writes no status but `open`. The answers of `reportChannel`, `setChannelState`, `resolveChannel`, `import` (never: it answers as before), `render`, `addParts`, `finishUnpack`,
`retry` and of the text hook carry `task` when a task was looked at: `attached`, `updated`,
`detached`, `foreign`, `blocked` or `denied` (`leftClosed` until 0.6.0-alpha.3). Role holders find the tasks in the
views "Open" and "By role" of `tasks` and through the named filters `@dms:intakeTasks`,
`@dms:preparationTasks` and `@dms:stockTasks`. A channel that carries a task part is still a
channel of `dms` (whether a channel is adopted is decided by its room); `deleteChannel` refuses a
channel whose task part is not the module's (`dms.foreign_task`, 409).

**Views.** The view `dms:channels` lists the channels by kind, with their state and their
documents; it replaced the view `dms:sources` (gone since 0.7.0-alpha.3). Since 0.7.0-alpha.1 the views
`dms:channelFaults` and `dms:rejectedCases` list the channels with a fault and with refused items. A kind may have a specialist view through
the default view of its facet type: a mailbox opens in the mail module's view.

**Errors and classes.** The channel errors set the following classes; none of them is a skip
reason.

| Error | Operations | Class | Note |
|---|---|---|---|
| `dms.channel_paused` (409) | `import`, and the import operations of modules with their own channels | `wait` | repeat later with the same `Idempotency-Key`; the item stays pending |
| `dms.channel_retired` (409) | `import`, and the import operations of modules with their own channels | `stop` | the configuration names a channel that is out of use |
| `dms.bad_channel` (404) | `import`, `reportChannel`, `setChannelState`; `resolveChannel` | `stop` | the channel does not exist, is not visible, or has no room (`resolveChannel`: does not exist or is not visible; a channel without a room is resolved) |

## 4. Operations

Each table lists the outcomes particular to the operation; the common ones of 3.2 apply as well.
Request and answer fields marked `?` are optional. The operations reference gives every check in
detail.

### 4.1 ingest

#### `import`

Stores one uploaded file as a new `dms:Document`.

```json
{"ticket": "tk_…", "mediaType": "application/pdf", "filename": "scan.pdf",
 "channel": "<channel id>", "title": "…", "documentDate": "2026-03-01",
 "sender": "…", "concerns": ["<id>", "…"]}
```

`ticket` and `mediaType` are required. Give `channel` (a channel's id, a scanner's too) **or**
`room`, or neither (then the module room). The former parameter `source` is refused since
0.7.0-alpha.3 (`dms.bad_params` with `params.param: "source"`, nothing stored): send the same id as
`channel`. `concerns`: at most 100 ids the caller can read.

Answer: `{"id": "<document id>", "duplicateOf"?: "<id>"}`.

**Duplicates** are found by the kernel's content hash (`_content.sha256`, since 0.6.0-alpha.3;
before, by the attribute `contentHash`) among all documents of the tenant, mails left out. A
redaction that replaces a document's content rewrites that hash, so the redacted content no longer
finds the document. "All documents" means every object with `dms:Document` the module's carrier
reads, so a document of another module that carries a type of `dms` (a mail attachment, for
example) can be the original that `duplicateOf` points to.

**A duplicate is always stored** (since 0.7.0-alpha.1): the document is created and points to the
oldest original with `duplicateOf`, whether the original came through the same channel (or scan
source), another one or none. The answer carries `duplicateOf` only if the caller may read the
original. Imports into one channel run one after the other (the module holds the channel for the
call), so within one channel of two imports of the same file the later one always points to the
earlier one. The hold covers one channel only: the same file arriving at the same time through two channels,
or through a channel and `room` or the module room (which hold nothing), can give two documents
without `duplicateOf` between them; a later import of that content points to the older one.

*Transition.* Up to 0.6.0-alpha.5 a file whose content was already imported through the same
channel or scan source was refused with `dms.duplicate` (409): nothing was written, the ticket
stayed valid, and `params.existing` named the earlier document if the caller could read it. A
client that may meet such a version keeps mapping `dms.duplicate` to `duplicate` (nothing stored,
release the ticket as below); against 0.7.0-alpha.1 and later it never gets it. A client that
relied on the refusal to drop repeats of the same file must now leave that to the
`Idempotency-Key` (below) or check before uploading.

**Repeat behaviour.** Within 24 hours of the first request, a repeat with the same
`Idempotency-Key` and the same body (the same, now spent, ticket included) returns the stored
answer with `Idempotent-Replay: true`: an import is **safely repeatable for 24 hours**. If the
first call failed, nothing was written, the key is free and the ticket still valid, so the
repeat simply runs. Without the stored answer (key older than 24 hours, or none sent) the earlier
ticket is spent if the first call succeeded, so the repeat gets `ticket.invalid`. After uploading
again, **a second document is created** with `duplicateOf`, also with `channel` or `source`
(up to 0.6.0-alpha.5 a repeat into the same channel or scan source answered `dms.duplicate`). The
`Idempotency-Key` is the only guard against storing the same item twice. Clients therefore
always send an `Idempotency-Key`, keep key and body in their resume store until they have the
answer, and resume within 24 hours.

**Tickets after a duplicate.** Since 0.7.0-alpha.1 every duplicate is stored, so its ticket is
used like any other. Against a version up to 0.6.0-alpha.5, a ticket of a call answered
`dms.duplicate` stays unused. Unused tickets count against the kernel's staging limit (`upload.staging_full`: 8 GiB per account,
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
target, for a channel `dms:channelReader` at the channel's room. Since 0.7.0-alpha.1 the import
stores every duplicate, so a hit only tells the client that the content is there: whether it then
skips the item (records it as `duplicate` and uploads nothing) or imports it anyway (a new document
with `duplicateOf`) is the client's choice. Up to 0.6.0-alpha.5 a hit linked to the same scan
source (its reference `source`) meant the import would answer `dms.duplicate`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id}` | `done` | — |
| 200 | `{id, duplicateOf}` | `duplicate` (a new document was stored; it points to the original, named in `duplicateOf`, from the same channel or another) | — |
| 409 | `dms.duplicate` (`params.existing?`) | `duplicate` (nothing stored; release the ticket). Only from versions up to 0.6.0-alpha.5; since 0.7.0-alpha.1 never answered | — |
| 409 | `ticket.invalid` | kernel's contract: upload again, repeat | yes |
| 409 | `dms.reserved_room` | `stop` (the configured `room` is reserved or a channel's room; since 0.7.0-alpha.10 only for a caller the kernel lets create documents there: the room is checked after the create, which the refusal takes back; any other caller gets the kernel's refusal of the create) | — |
| 404 | `dms.bad_source` | `stop` (the configured source does not exist or has no room). Only from versions before 0.6.0-alpha.1, when `source` was given without `channel` | — |
| 404 | `rights.denied` | adapter override: `stop` (no right to create documents in the configured room; the refusal concerns the configuration, not the item) | — |
| 422 | `dms.concern_not_readable` (`params.concern`) | `skip`, `concern_not_readable` | — |
| 422 | `dms.too_many_duplicates` | `skip`, `too_many_duplicates` (0.5.x only: since 0.6.0-alpha.1 the document is stored without `duplicateOf`) | — |
| 400 | `dms.no_hash` | `stop` | — |
| 400 | `dms.bad_params` | `stop` | — |

**Since 0.6.0-alpha.1: `channel`** (see [3.3](#33-channels)).

- `channel` (a channel's id) replaces `source`. Give `channel` **or** `room`, or neither. Up to
  0.7.0-alpha.2 `source` stayed accepted as an alias (`source` and `channel` with different ids
  were `dms.bad_params`); since 0.7.0-alpha.3 `source` is refused with `dms.bad_params`.
- Up to 0.6.0-alpha.5 the duplicate rule "same scan source" became **same channel**: the call
  failed with `dms.duplicate` if a document with the same content already belonged to the channel
  (by `channel`, or by `source` for documents stored before 0.6.0). Since 0.7.0-alpha.1 such a
  document is stored with `duplicateOf` (see above). The pre-check above looks for `channel` or
  `source` equal to the channel, and needs `dms:channelReader` at the channel's room.
- Each import links `channel`, never `source`. Up to
  0.6.0-alpha.5 it also set the channel's `lastImportAt`; since 0.7.0-alpha.1 it holds the channel
  until the call ends instead (the kernel's `hold`, kernel 0.13.0), which writes nothing: imports
  into one channel run one after the other, and a report or another import on the same channel
  waits for the call. The kernel waits up to 5 s for the lock, the server repeats the order once,
  then answers 409 `order.retry`: `wait`, repeat with the same `Idempotency-Key` (section 6). The
  room of a channel is refused as `room` (`dms.reserved_room`), as the room of a scan source.
- **Deliver into one channel one item at a time.** The hold covers the whole call, the creation
  of the document included, so parallel calls into one channel only queue behind each other and,
  in a burst, end in `order.retry` more often than before 0.7.0-alpha.1. An ingester runs its
  imports into a channel sequentially; parallel work belongs to different channels.
- New outcomes:

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 409 | `dms.channel_paused` | `wait` (an administrator paused the channel; repeat later with the same key) | no |
| 409 | `dms.channel_retired` | `stop` (the configured channel is out of use) | — |
| 404 | `dms.bad_channel` | `stop` (the configured channel does not exist, is not visible, or has no room; replaces `dms.bad_source`, up to 0.7.0-alpha.2 also for the alias `source`; also a channel whose `ingestTypes` lack `dms:Document`: it takes its documents through its own module's import) | — |
| 404 | `rights.denied` | `stop` (the caller may not deliver into the channel: checked before the channel's state, so an import never tells someone without the right whether a channel is paused. A create right that holds only under a condition counts as not given, as in `myChannels`. Since 0.7.0-alpha.10 only for a channel the caller reads; a channel it neither delivers into nor reads answers `dms.bad_channel`, as an id that names no channel) | — |

**Protected rooms (since 0.8.0-alpha.4, kernel 0.13.0-beta.6).** An import into a channel whose
room the kernel protects is refused with the kernel's `room.protected` (`params.room`,
`params.art: create`; class `stop` until an administrator lifts the protection), where the caller
reads the channel. A caller who does not read the channel gets `room.protected` only when it may
create the channel's types in the module room; otherwise it still gets `dms.bad_channel`, which
names no channel to someone who may not see it. The kernel answers the right for the protected
state, so this second case misses two kinds of importers, who keep getting `dms.bad_channel`: every
importer when the protection lies on the module room or above it, and an importer whose
assignment lies at the channel's room itself. Either answer is a refusal, and nothing is stored.
The module raises `room.protected` itself with status 400 on kernels up to 0.13.0-beta.6; read the
error id, not the status.

A channel with a fault takes imports as usual, and so did a `failing` one up to 0.6.0-alpha.5.
Since 0.7.0-alpha.1 an import that stores its document takes the channel's fault off (and its task with
it, in an order of its own); refused items stay. A duplicate is stored as well, so it takes the
fault off too (up to 0.6.0-alpha.5 an import refused as `dms.duplicate` left both). The answer does
not change.

#### `reportChannel` (since 0.6.0-alpha.1)

Reports the health of a channel's stream (see [3.3](#33-channels)). Needs the
right to deliver into the channel (as `mayIngest` decides it) or to create documents in the
channel's room (`create` on `dms:Document` there: `dms:importer`, or another module's importer
profile whose documents are documents of `dms`); the module writes the channel, its fault and its
refused items as its carrier. At most 1,000 refused cases are kept at a channel; beyond that
`open` of `dms:RejectedCases` still counts.

```json
{"channel": "<channel id>", "ok": true, "imported"?: 12}
{"channel": "<channel id>", "error": {"code": "imap.auth", "text": "…"}, "imported"?: 0}
{"channel": "<channel id>", "ok": true,
 "rejected"?: [{"code": "dms.concern_not_readable", "ref": "<message-id or file name>", "at"?: "2026-12-17T15:00:00Z"}]}
```

`ok` and `error` exclude each other. `code` is a free string with a prefix for the transport, for
example `imap.connect`, `imap.auth`, `imap.folder_missing`, `oauth.expired`, `graph.throttled`,
`scanner.offline`, `thunderbird.folder_missing` (lowercase letters, digits, `.`, `_`, `-`; at most 64 characters); `text` is a
message for people (at most 1,000 characters, no credentials). Only errors of the **stream** are
reported here: an error that concerns one item (a bad message, a file too large) belongs to that
item's own answer and never to the channel's fault.

`rejected` (optional, with `ok` or `error`) lists items that were **finally refused** since the last
report: per case the error `code` of a final `skip` the ingester got (`dms.concern_not_readable`, …), `ref`,
the item's key at the sender (a Message-ID, a file name, a path; at most 500 characters, never
content or credentials), and optionally `at` (any RFC 3339 time; kept in UTC with seconds). At most 100 cases per report; the ingester sends more
in the next report. `dms` adds them to `cases` of the channel's `dms:RejectedCases` (attached at
the first), merging cases with the same `code` and `ref` (a report repeated after a lost answer adds
nothing), counts them in `open` and sets `reportedAt`; they do not touch the fault or the state,
and they stay when the stream works again, until a person clears them. Items still being retried are not reported. A report with `rejected` is still a report:
the ingester does not wait for it, and storing goes on.

`imported` (optional, an integer of 0 or more) is the number of documents the ingester stored
since its last report. It is still checked (a value that is no whole number of 0 or more is
`dms.bad_params`) but, since 0.7.0-alpha.1, no longer kept: the channel's last delivery is its
newest document. Up to 0.6.0-alpha.5 a value above 0 set `lastImportAt`. An ingester may leave it
out.

Answer: `{"channel": "<channel id>", "state": "active", "errorRun": 0}`.

- A report writes no time at the channel (up to 0.6.0-alpha.5 every report set `lastSeenAt`): a
  success at a channel without a fault and without new refused items writes nothing. **Silence is
  never an error:** a channel gets no fault because no report came (an ingester may run only while
  a desktop program is open).
- Several ingesters may serve one channel (a desktop add-on and a background service, say). A
  report may name its sender in the optional `ingester` (at most 64 characters), which is kept with the last error
  (`reportedBy` of the fault) and with each refused case. The run of errors counts per channel,
  not per ingester: a success from one ingester ends it.
- An error report attaches `dms:ChannelFault` (`run` 1, `since` and `lastAt` now) or, at a channel
  that has one, writes `code`, `text`, `lastAt`, `reportedBy` and counts `run` up. The state stays
  (up to 0.6.0-alpha.5 the third error in a row made an `active` channel `failing`).
- A success report takes the fault off (up to 0.6.0-alpha.5: `errorRun` to 0, `failing` back to
  `active`). An `import` into the channel that stores its document takes it off as well.
- `errorRun` in the answer is the fault's `run` after the report, 0 without a fault.
- At a channel whose room `dms` made, the third error in a row attaches the task of
  `dms:intakeResponsible` in an order of its own; later reports keep its subject current, and
  the fault's end takes the task off (section 3.3, Tasks).
- A channel that still carries `failing` or the fields of 0.6.0-alpha.5 is brought over first
  (as by `upgradeStock`), and the report counts on from the fault they held.
- A `paused` or `retired` channel keeps its state; the report is still recorded, and the answer's
  `state` tells the ingester that it should not store now.
- It never waits for later processing and writes only the channel's two types (and, for the fields
  of an earlier version, the channel); a report that changes nothing (an `ok` at a channel without
  a fault, no new refused case) writes nothing.

**Repeat behaviour.** A report is an observation, not an item: send a new `Idempotency-Key` with
each report. A replay with the same key changes nothing; a lost answer is not repeated, the next
poll reports again. A repeated error report without a stored answer counts once more in the
fault's `run`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{channel, state, errorRun}` | `done`; with `state` `paused` hold the items (`wait`), with `retired` `stop` | — |
| 404 | `dms.bad_channel` | `stop` (also for a channel the caller may neither deliver into nor read) | — |
| 404 | `rights.denied` | adapter override: `stop` (a caller who reads the channel but may not deliver into it: a fault of the configuration) | — |
| 409 | `version.changed` | base reading: another report came at the same time; repeat with a new key | no |
| 409 | `lock.held` | base reading (section 6) | no |
| 400 | `dms.bad_params` (both or neither of `ok` and `error`, bad `code`, text too long, more than 100 `rejected` or a bad case, `ingester` too long) | `stop` | — |

Whatever the class, a failed report does not stop storing (section 3.3).

#### `myChannels` (since 0.6.0-alpha.1)

`{kind?}` → `{items: [{channel, kind, name, state}]}`: the channels the caller may deliver into,
so that an ingester can offer them for choice ("where may I store?") instead of being configured
with an id by hand.

- A channel is listed exactly when `mayIngest` grants it for the caller: the caller may create
  an object of every type in `ingestTypes` in every room in `ingestRooms` (section 3.3). The
  module asks the kernel in the caller's identity, as an order would decide it, also for rooms
  the caller cannot read.
- It needs **no read right**: an importer (`dms:importer`, an importer profile of another
  module) calls it. The list and the import give the same answer for the same identity: a
  channel is listed exactly when an import into it would pass the rights check. The answer carries only id, kind, name and state; it says nothing about other
  channels, not even how many there are.
- `paused` and `retired` channels are listed with their `state`; the ingester decides whether to
  show them. Channels without a room are left out.
- `kind` filters by kind (for example `mailbox` for a mail client).
- A create right that holds only under a condition counts as not given: such a channel is left
  out, although an import into it might succeed.
- At most 1,000 channels are listed, ordered by `name`, then id; when more would be listed the
  answer carries `truncated: true` (narrow it with `kind`).

| Status | Error | Class | Attempt? |
|---|---|---|---|
| 200 | `{items}` (possibly empty) | `done` | — |
| 400 | `dms.bad_params` (`kind` not of the form of a kind) | `stop` | — |

#### `file`

Places a document in one more room, or moves it with `from`. Needs a clerk in `room` (and
`from`).

**A document of a channel always stays in the channel's room.** The placement rule
`documentsAtChannel` holds every document with `channel` in that channel's room. `file` (also with
`from`) and the kernel's `move` therefore only add another room: the document lies in both rooms
afterwards, and the channel's readers keep reading it. This is by design. Only a module that adopted
the channel can take a document out of it, with `releaseFromChannel`.

```json
{"id": "<document id>", "room": "<room id>", "from"?: "<room id>"}
```

Answer: `{"id", "rooms": [...], "placed"?, "removed"?, "followers"?, "skipped"?, "more"?, "next"?}`.
With `more: true`, call **`alignRooms` with `next` as its parameters** until no `more` (never a
second `file`). Since 0.7.0-alpha.21 `file` with `from` takes the document's parts and images (at
every level) out of `from` as well, in the same order, and gives each a placement of its own in
`room` where it loses one: `followers: {placed, removed, left?, skipped?, skippedCount?,
moreHidden?, recover?}` counts those movements, and `next` may carry `from`, `room` and `walk` for
`alignRooms`. `left: true`: a part or image the module cannot move (a type of another module) was
passed over with everything below it and keeps its placement in `from`; the rest moved, and so did
the document (`done`). `skipped` names up to 10 of those the caller may read, `skippedCount`
counts them, `moreHidden: true` says there are others; all of these are per call. Once the other
module took its type off, `alignRooms` with `followers.recover` (`{id, from, room}`) takes them
along. The kernel tells no provenance of
a placement: a part's own placement in `from` goes whoever made it (re-place the part afterwards
to keep it there); placements in rooms the module cannot read stay.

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

The operations of the feature drone are described in the drone contract
([../drones/contract.md](../drones/contract.md)). No ingester calls them.

### 4.3 admin

#### `createScanSource` and `deleteScanSource` (gone since 0.7.0-alpha.3)

Up to 0.7.0-alpha.2 `createScanSource` `{name, parent?, location?, description?, readers?}`
created a scan source (one object with `dms:Channel` and `dms:ScanSource`) with its room, and
`deleteScanSource` `{id}` deleted it. Since 0.7.0-alpha.3 a scanner is a channel like any other:
`createChannel` with `kind: "scanner"` creates it (its readers are linked afterwards at
`channelReaders`), and `deleteChannel` deletes it, a scan source of an earlier version included.
A call of either former operation is answered as for any operation the module does not declare.

#### `deleteChannel` (since 0.6.0-alpha.2)

Deletes a channel made by `dms` (a scanner, `folder`, `upload`, …; since 0.7.0-alpha.3 also a scan
source of an earlier version, one object with its channel) and its room, in one order.

```json
{"id": "<channel id>"}
```

Answer: `{"id", "room"}` (`room`: the channel's room, deleted with it; up to 0.7 the answer also
carried `readers`, the readers whose links ended). Since 0.8.0 the readers are the holders of the
room's seat `recipients` (and the deprecated `readers`) and go with the room; the assignments of `dms:channelReader` and `dms:sourceReader`
that the update to 0.8 kept at the room end in the same order.

Needs the right to write the channel and `dms:channelAdmin` (recognised by
`create@dms:Channel` at the module room). A channel through which documents arrived (`channel`),
or a scan source from which they came (`source`), is refused: file or delete those documents
first. An object left in the room (one filed there) makes the kernel refuse the deletion of the
room, and nothing is deleted; since 0.8.0 assignments, groups and memberships at the room do not
count as objects left there and end with the room. An adopted channel (its
module deletes it) and a channel that carries a type of another module answer `dms.bad_params`.
Up to 0.7.0-alpha.2 a scan source answered `dms.bad_params` here too (it went with
`deleteScanSource`).

**Repeat behaviour.** After success the id is gone: a repeat answers `object.not_found`, which
after a lost answer means done.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, room}` (up to 0.7 also `readers`) | `done` | — |
| 409 | `dms.source_in_use` (`params.documents`) | `stop` | — |
| 409 | `dms.foreign_task` (since 0.6.0-alpha.3: a task part that is not the module's; whoever attached it takes it off) | `stop` | — |
| 409 | `dms.referenced` (since 0.7.0-alpha.16: live objects still point at the channel or its room, `params.count` of them that the caller may read, `params.moreHidden` for others, none named; whoever holds such a reference ends it) | `stop` | — |
| 409 | `object.frozen` | `stop` | — |
| 400 | `dms.bad_params` (an adopted channel, a channel with another module's type) | `stop` | — |
| 404 | `object.not_found` (unknown, or not readable) | `stop` | — |
| 404 | `rights.denied` | `stop` | — |
| 409 | a refusal of the kernel for the room (`grant.beyond_own`, a room that is not empty) | `stop` | — |

#### `createChannel` (since 0.6.0-alpha.1)

Creates an inbound channel with its own room directly below the module room (see
[3.3](#33-channels)).

```json
{"name": "…", "kind": "scanner", "parent"?: "<module room id>", "location"?: "…",
 "description"?: "…", "einvoiceDetection"?: true}
```

Answer: `{"id": "<channel id>", "room": "<room id>"}`. Needs `dms:channelAdmin`. The channel starts
`active`. `parent`, if given, must be the module room. `kind` is free (section 3.3 gives its form),
except `mailbox` (the mail module's), whose channels carry a type of their own; `scanner` is taken
since 0.7.0-alpha.3 (before, it was refused in favour of `createScanSource`);
`location` must not hold credentials. `einvoiceDetection` (since 0.7.0-alpha.15) switches the
reading of e-invoices on for the channel's documents; absent or `false` leaves it off (anything but
a boolean is `dms.bad_params`). Readers are seated afterwards at the seat `recipients` of the
channel's room with `setChannelReaders` (since 0.8.0; `channelReaders` is derived from the seat and
read only, up to 0.7 readers were named by linking it). A channel without readers opens no task
(section 3.3, Tasks). Another module calls
`createChannel` from its own operation and attaches its facet type in the same order.

**Repeat behaviour.** Not idempotent by itself; a repeat without the stored
answer creates a second channel with a second room. With an `Idempotency-Key` it is safely
repeatable for 24 hours. After a lost answer without a key, or after 24 hours, look the channel up
by name.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, room}` | `done` | — |
| 422 | `dms.bad_parent` | `stop` | — |
| 400 | `dms.bad_params` (`location` with credentials, a `kind` of the wrong form, `readers` given, an `einvoiceDetection` that is no boolean) | `stop` | — |
| 404 | `rights.denied` | `stop` (names no object: an account-wide refusal) | — |

#### `setChannelState` (since 0.6.0-alpha.1)

```json
{"channel": "<channel id>", "state": "paused"}
```

`state` is `active`, `paused` or `retired`; `failing` is no state any more. Needs
the right to write the channel (`dms:channelAdmin`, `dms:intakeResponsible`); the change is
written in the caller's identity. Since 0.7.0-alpha.1 it leaves the channel's fault as it is (use
`resolveChannel`): `paused` and `retired` take the channel's task off, `active` brings it back
while the fault counts three errors or more, written by the module's carrier in the same call.
A channel that still carries `failing` or the fields of 0.6.0-alpha.5 is brought over first (as
by `upgradeStock`); `previous` names the state read. A retired channel may be set `active` again.

Answer: `{"channel": "<channel id>", "state": "paused", "previous": "active"}`.

**Repeat behaviour.** Idempotent: setting the state a channel has already changes nothing and
answers success.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{channel, state, previous}` | `done` | — |
| 404 | `dms.bad_channel` | `stop` (also for a channel the caller cannot read) | — |
| 404 | `rights.denied` | base: `skip`, `rights_denied`, with the base's stop threshold (a channel the caller reads but may not write) | — |
| 400 | `dms.bad_params` (`state: "failing"` or an unknown state) | `stop` | — |
| 409 | `lock.held` | base reading (section 6) | no |

#### `resolveChannel` (since 0.7.0-alpha.1)

```json
{"channel": "<channel id>"}
```

Declares the channel's fault resolved: the module's carrier takes `dms:ChannelFault` off (bound to
the version read) and the task of `dms:intakeResponsible` with it. Refused items
(`dms:RejectedCases`) stay. Needs the right to write the channel (`dms:channelAdmin`,
`dms:intakeResponsible`), as `setChannelState`. A channel that still carries `failing` or the
fields of 0.6.0-alpha.5 gets them emptied, without a fault. A channel without a room is resolved
as well.

Answer: `{"channel": "<channel id>", "resolved": true, "task"?: "detached"}`; `resolved` is
`false` when the channel had no fault.

**Repeat behaviour.** Idempotent: a second call finds no fault and answers `resolved: false`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{channel, resolved, task?}` | `done` | — |
| 404 | `dms.bad_channel` | `stop` (also for a channel the caller cannot read) | — |
| 404 | `rights.denied` | base: `skip`, `rights_denied` (a channel the caller reads but may not write) | — |
| 400 | `dms.bad_params` (no `channel`) | `stop` | — |
| 409 | `version.changed` | base reading: a report came at the same time; repeat | no |
| 409 | `lock.held` | base reading (section 6) | no |

#### `adoptChannel` (since 0.6.0-alpha.1; between modules only)

`{id, kind, name, room, ingestTypes?, ingestRooms?}`: another module calls it from its operations (a new mailbox: after the object exists, in the same order, which one transaction holds) and from its upgrade (existing mailboxes) to make its objects
channels, keeping their ids; the carrier of `dms` attaches `dms:Channel`.
It is not part of the HTTP contract, and an HTTP client never calls it. `room` is the object's existing room, wherever it lies (a mailbox's room stays below the mail module's room); `dms` does not move it and does not require it below the `dms` module room, unlike `createChannel`. Readers of the channel act through an assignment at that room. A repeat for an object that already carries `dms:Channel` changes only `ingestTypes` and `ingestRooms`, if given; nothing else. The other module calls it again whenever the rooms its import creates in change. An unknown type, a room that does not exist or more than 10 entries in either list is refused with `dms.bad_params`. A type in `ingestTypes` that needs a host type (a facet) must be named together with its host; alone it can never be created, so the channel would never be deliverable for anyone. The module cannot check this at run time.

Checked first, before any parameter: the caller is a **module carrier** (an agent account the
kernel registered for a module; a person's or agent's account is refused) and may write the
object's own types, every type of it outside `dms` (an object with none is refused; `dms:Channel`
is not asked for, so the same carrier can call again after the object became a channel). All
fail with the same `rights.denied`, also for an id that names no object, so the answer tells
nothing about objects. Then: the object carries no type of `dms` (a document, also a
mail as a document's subtype, never becomes a channel: `dms.bad_params`, `param` `id`), and `room`
is a room the object lies in that is no other channel's room (no other `dms:Channel` links it at
`channelRoom`; else
`dms.bad_params`, `param` `room`). The types are read as the carrier of `dms` reads them, so a part of
`dms` the caller cannot see still counts. Answer: `{id, room, adopted}`, `adopted` false for a repeat.

Whether the object lies in `room` is read by both identities (since 0.6.0-alpha.3): the caller's
view lists only the rooms it may read, and the carrier of `dms` does not see an object that
carries no type of `dms` yet. A room either view lists counts. When neither sees it (an existing
object of another module whose carrier reads no rooms), the carrier of `dms` attaches
`dms:Channel` first and reads the object again, now with all its rooms; a room the object does
not lie in then fails the call, and the attach goes back with the order. The calling carrier needs
no right on rooms.

**New objects of a facet type (since 0.6.0-alpha.2).** A facet type that requires `dms:Channel`
(`@requires`) cannot exist without it at the end of any order, so a new object of it is made in
two steps of one operation of its module:

1. The module's carrier creates the object with its own type **and** `dms:Channel`, giving only
   `name`, `kind` (not `scanner`), `state`, `description` and `location`. The guard of `dms`
   allows this only to the carrier of another module (its registered key `<module>:<carrier>`,
   the module not `dms`), only with at least one type of that module's namespace and no other type
   of `dms`; ingest lists, other attributes and a link of `channelRoom` answer
   `dms.channel_managed`. People, `dms:channelAdmin` and a carrier without a type of its own keep
   the ordinary rules (no channel of the kind `mailbox`, no other types). The carrier needs
   `create@dms:Channel` in the rooms it creates its objects in.
2. It calls `adoptChannel` on the new object: for a channel without a room the room is linked
   after the same checks as a first adoption (a room the object lies in, no other channel's) and
   the lists are set when given; name, kind and state stay as created. The answer says
   `adopted: true`. A channel with a room already changes only its lists (`adopted: false`).

Until step 2 the channel has no room and takes nothing. `adoptChannel` takes no readers, and
`channelReaders` stays empty on adopted channels. `room` must not be the root room, a room of
`dms` or a room `dms` made for one of its channels (directly under the module room), nor another
channel's room (`dms.bad_params`). The object's rooms are read as the carrier of `dms`, so the adopting
carrier needs no right to read rooms.

**An adopted channel moves with its object (since 0.6.0-alpha.2).** When the object moves to
another room, its module calls `adoptChannel` again with the new `room`: after the same checks as
a first adoption the carrier of `dms` ends the link to the old room and links the new one in one
order; the answer says `rehomed: true` (and `adopted: false`). The lists are set as well when
given; explicit `ingestRooms` are not rewritten by the move, so the caller passes the new list
with the new room. Documents linked to the channel at `channel` follow by the filing rule. One
with a type of another module cannot be moved by the module's carrier and blocks the move:
`dms.channel_foreign_documents` (409, `params.document`; the documents are read page by page and
the check stops at the first; since 0.7.0-alpha.17 every type of a document counts, also one the
calling module cannot read, except an attached task). No caller can resolve it in its own identity: the owning module
reports it to the tenant administrator, who ends the document's `channel` or deletes it. `dms` links
no such document to a channel, but a third module can attach a facet to a linked document later:
one such document blocks moving the channel until it is resolved (released from the channel with
`releaseFromChannel`, its own placement in the old room removed, or the facet removed by its
module). The check reads every document
of the channel when none is of another module's type, so moving a channel with many documents
costs one read per document; accepted, as moves are rare. Up to 0.7 a channel that still had readers from
an earlier version refused the move (`dms.bad_params`) until the step `readers` of `upgradeStock`
removed them; since 0.8.0 that step is gone (the update converts the readers) and so is the check. A channel
made by `dms` keeps its room: another `room` answers `dms.bad_params`.

**Documents of other modules' types.** Facet modules record where their objects arrived
themselves; `channel` on a document is set only for documents of `dms`'s own types. Their objects
lie in the channel's room because the module puts them there. The filing rule's carrier has no
right to place objects of other modules' types, so linking one would be refused for the whole
order: `import` refuses a `types` parameter (`dms.bad_params`); in `upgradeStock` the kernel refuses
such a link and the document is marked like any other failure.

The adopting module's own references stay its own. The ends of `dms:Channel` are named
`channelRoom` and `channelReaders` so that they never clash with the ends of a facet type the same
object carries: a facet type keeps its own end names (a mailbox's `mail:Mailbox.room`, say) and
must not reuse `channelRoom` or `channelReaders`. The kernel names a link hook's end by its bare
name and refuses a hook on an end name several references of one object share, so such a reuse
would break the hooks of both modules. The guard of `dms` watches only `channelRoom`. Attribute
names are a related case: a facet type with attributes of the same name as `dms:Channel`'s (`name`,
`description`, `location`, …) may hit the kernel's check for ambiguous attribute
paths (`path.ambiguous`, "several attachable types have this attribute") wherever a path names
such an attribute without its type. A facet module checks its part together with `dms` against
the kernel's model checks (the server's `catalog check`, or `Model::from_json` of the kernel's
core crate) before it adopts channels.

#### `mayIngest` (since 0.6.0-alpha.1; between modules only)

`{channel}` → `{ok}`: may the caller deliver into the channel? `ok` is true when, in the caller's
identity, the kernel allows creating an object of every type in `ingestTypes` in every room in
`ingestRooms` (section 3.3), as an order would decide it; no read right is needed, and the answer
reveals nothing an attempt would not. A channel without a room, an unknown id or an id that is no
channel gives `ok: false`. `myChannels` uses the same check, and another module's import calls it
before creating, so that the list and the import answer alike. It is not part of the HTTP contract.

#### `retry`

Starts rendering, unpacking or (since 0.7.0-alpha.15) the reading of an e-invoice of a document
again.

```json
{"id": "<document id>", "what": "render" | "unpack" | "einvoice"}
```

Answer: `{"id", "kept", "more"?, "referenced"?}` or `{"id", "done", "referenced"?}` (`referenced`
since 0.7.0-alpha.16: images, parts or records left in place for live references, see section
3.1). Since 0.7.0-alpha.21 `retry` does not delete an image or part (or a part's image) that
carries an open task (`tasks:Open`, or a task part not `done` or `cancelled`): it answers
`dms.open_tasks` (409) and writes nothing; `params.objects` names the first 10 such objects the
caller may read, `params.count` how many it may read, `params.moreHidden: true` that there are
others. Whoever works on the task closes it or takes it off the object, then the client calls
again. With `"what": "einvoice"`
`{"id", "sha256"}`. With `"what": "unpack"` and `more: true`, call again with the same parameters
until `more` is absent. `einvoice` attaches `dms:EInvoicePending` for the current content and takes
the earlier `dms:EInvoiceLog` off, whatever the switch of the document's channel says: this is the
way to have documents read that were stored before the switch was turned on.

**Repeat behaviour.** Each call resets again: a repeat throws away a result that later processing has
already stored. Use an `Idempotency-Key`; repeat only on `more`.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | `{id, kept}` | `done` | — |
| 200 | `{id, kept, more: true}` | call again | no |
| 200 | `{id, done: "document_gone" \| "no_content"}` | `done` | — |
| 409 | `dms.not_renderable` | `skip`, `not_renderable` | — |
| 409 | `dms.bad_binding`, `dms.not_a_part` | `skip`, `bad_binding` | — |
| 409 | `lock.held` | base reading: a drone holds the record, `wait` until `params.expires`, then `skip`, `locked` | no |
| 422 | `dms.not_an_archive` | `skip`, `not_an_archive` | — |
| 422 | `dms.not_einvoice_media` (`einvoice`: not `application/xml`, `text/xml` or `application/pdf`) | `skip`, `not_einvoice_media` | — |
| 409 | `dms.einvoice_frozen`, `dms.failure_open` (`einvoice`: a frozen document; a failure open in the kernel's failure list) | `skip` | — |
| 409 | `dms.open_tasks` (since 0.7.0-alpha.21: images or parts to delete carry open tasks; `params.objects`, `params.count`, `params.moreHidden`; nothing written) | `skip`, `open_tasks` | — |

`dismiss` with `"what": "einvoice"` (since 0.7.0-alpha.15, same callers as `retry`) takes the
work off when no failure is open (`dms:EInvoicePending` detached, `{id, dismissed: true}`): for
work the agent cannot reach (a document in no room it is assigned at) or should not do. With an
open failure it answers `dms.not_given_up` and names the failure list; without the work,
`dms.einvoice_closed` (409).
| 404 | `rights.denied` | `skip`, `rights_denied` | — |
| 404 | `object.not_found` | `skip`, `not_found`; since 0.7.0-alpha.10 also for a deleted document whose records the caller does not read (a clerk in the module room or the preparation responsible who reads a record of it gets `done: "document_gone"`) | — |

#### `alignRooms`

```json
{"id": "<document id>", "at"?: 0}
{"ids": ["<document id>", "…"], "at"?: 0}
{"id": "<document id>", "at"?: 0, "from": ["<room id>"], "room"?: "<room id>", "walk"?: [["<id>", 0, 125]]}
```

`id` and `ids` exclude each other; `ids` holds 1 to 50 ids. Answer:
`{"placed", "removed", "followers"?, "skipped"?, "more"?, "next"?}`. Pass `next` **unchanged** as
the parameters of the next call until `more` is absent. The third form (since 0.7.0-alpha.21) is
the `next` of `file`, `releaseFromChannel` and `returnToChannel`: it goes on with the document's
parts and images that keep a placement of their own in a room of `from` the document no longer
lies in (`followers: {placed, removed, left?, skipped?, skippedCount?, moreHidden?, recover?}`, at most 250
movements per call). `from` (at most 16 rooms), `room` and `walk` go with `id` only, `room` and
`walk` with `from` (`dms.bad_params` otherwise); clients do not build `walk` themselves (one that
does not lead from the document starts the walk again). Who may call the third form:

| Caller | Rooms of `from` it may name | Since |
|---|---|---|
| a person or agent with `dms:clerk` in the room | each room where it is a clerk | 0.7.0-alpha.21 |
| the carrier of the module that owns the document's channel (`channel` or `releasedFrom`) | the channel's room and its former rooms | 0.7.0-alpha.21 |
| the carrier of the module whose subtype of `dms:Document` the document is (an explicit, not implied type of that module on a document that does not carry `dms:Document` itself) | every room of `from` that the carrier of `dms` reads as a room | 0.7.0-alpha.22 |

Anyone else, and a room not covered, gets `rights.denied` and nothing moves (the `next` of
`returnToChannel` therefore goes on for a clerk in its `from`). The rights are asked before the
document's types: a caller without rights learns none of them. Everyone but the owning module
then gets `dms.foreign_type` for a document with a type of another module. A module that only
attached a type of its own to a plain `dms:Document` owns no document; the kernel's view does not
tell a subtype from a type another module attached beside it, so on a document of a subtype every
module with an explicit type of its own counts. `room` must be one of the document's current
rooms (another room is replaced by its first), and only rooms the document no longer lies in are
left. A part as `id` is refused with `dms.part_follows_whole`. `left` and `skipped` are per call:
collect them across the calls of a walk; `followers.recover` gives `{id, from, room}` for a later
call once the obstacle is gone.

**Moving your own documents (since 0.7.0-alpha.22).** A module whose documents are of its own
subtype of `dms:Document` (for example mails, never linked to a channel) moves one itself:

1. In one order of its carrier (or in orders before), place the document in the new room and
   remove it from the old one, and do the same for every follower of your own types (attachments,
   embedded documents and the like) that has a placement of its own in the old room. The kernel
   checks the carrier's `place` and `remove` rights there; `dms` has none on your types.
2. Call `alignRooms {"id": "<document id>", "from": ["<old room>"], "room": "<new room>"}` as the
   same carrier.
3. While the answer has `more: true`, call `alignRooms` again with `next` unchanged.

The walk follows the ends `parts`, `images`, `looseImages` and `looseParts` of the document and its followers. A follower of yours that hangs on the document only through a reference of your own (an `@partOf` reference with an end of your own, such as attachments) is not reached from the document: after moving it, call `alignRooms` with its id, `from` and `room` as well (it is not refused as a part), and follow its `next` chain the same way.

`dms` walks through your own-typed followers without moving them and moves its own followers
below them (rendered pages, the parts of an unpacked archive, the images of an attachment), so the
parts, images and deeper loose objects of the document then lie where the document lies.
`followers.left: true` with `skipped` names what stayed: your own-typed followers that still have
a placement of their own in a room of `from` (move them yourself), and followers of yet another
module's type that `dms` would have to move, which stay with everything below them. A follower
is named only in the call of the chain that reaches it, so collect `skipped` from every answer of
the chain; `left` and `recover` in any answer mean the same: once you or that module have moved
them or the type is off, call `alignRooms` with `recover`. A follower that `dms` would have to move (it has a placement of its own in a room of `from`)
and that carries a type of a third module is passed over with everything below it; a follower
that lies in the room left only through its whole is walked into whatever its types, and only the
objects of `dms` below it move. A large archive moves in its own order, one
document per walk: do not batch the moves of many large documents into one order, and finish the
`next` chain of one document before the next one.

**Repeat behaviour.** Idempotent: a call with nothing out of step changes nothing.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | without `more` | `done` (objects in `skipped` stay where they are) | — |
| 200 | `more: true` | call again with `next` | no |
| 409 | `object.not_in_room` | `retry` (two aligners met) | yes |
| 409 | `dms.not_a_document` | `skip`, `not_a_document` (nothing moved for the other ids either) | — |
| 409 | `dms.part_follows_whole` | `skip`, `part_of_archive` (third form) | — |
| 404 | `object.not_found` | `skip`, `not_found` (nothing moved for the other ids either), with the base's stop threshold | — |
| 404 | `rights.denied` | `skip`, `rights_denied` (third form: no right for a room of `from`, see the table above), with the base's stop threshold | — |
| 409 | `dms.foreign_type` (`params.type`) | `skip`, `foreign_type` (third form: the document has a type of another module; not for the module that owns the document's type since 0.7.0-alpha.22) | — |
| 400 | `module.timeout` | `retry` 2 or 3 times, then `skip`, `timeout` | yes |

#### `sweepRecords`

`{"after"?: "<cursor>"}` → `{"deleted", "kept"?, "staled"?, "marksCleared"?, "relinked"?, "referenced"?, "fullScan"?, "next"?}`
(`referenced` since 0.7.0-alpha.16: records and loose objects left in place for live references,
section 3.1; a marked document with such a record keeps its mark). Needs a
clerk in the module room. Call again with `after = next` until `next` is absent. Idempotent. Since
0.6.0-alpha.5 its last part (`pending:`) settles documents marked `contentPending`: records of a
kind the new media type no longer has are deleted, and the mark is emptied once no record is left
on earlier content, one document written per call; a lock a drone holds on one of its records
fails that call with `dms.sweep_locked` (409; `params.skipped`, `params.next` past the
document, `params.lock` the kernel's lock details). Retry with the same `after` about three times,
then go on with `params.next`; without `params.next`, call with the same `after` and `skip: true`,
which passes over the first marked document that needs a write (`skipped` in the answer). The
next full pass visits it again. Callers today: an operator's job or an agent with `dms:clerk` in
the module room; nothing in the module schedules it.

| Status | Error id or answer | Class | Attempt |
|---|---|---|---|
| 200 | with `next` | call again | no |
| 200 | without `next` | `done` | — |
| 409 | `lock.held` | base reading (section 6) | no |
| 409 | `dms.sweep_locked` | `wait`, repeat with the same `after` up to 3 times, then go on with `params.next` (or the same `after` with `skip: true`) | no |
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
{"skip": ["missingRecords", "mdplain"]}    // start, leaving out these steps (since 0.8.0-alpha.2)
{"only": ["channels", "rooms"]}            // start, running only these steps (since 0.8.0-alpha.2)
{"next": { … }, "limit": 1}                // go on, handling one object in this call (since 0.8.0-alpha.2)
{"next": { … }, "stepOver": true}          // pass over the next object of the step, nothing else
```

`skip` and `only` take a step name or a list of them (also the groups `inputSha256`, `tasks` and
`unpackRecords`; not `clearFailures` or `report`); `skipMdplain: true` is `skip: "mdplain"`. A step
named in both is `dms.bad_params`. Both are carried in `next` (`skipMdplain` for `mdplain`, `skip`
for the others). A run takes a step only with the steps it needs, given or carried
(`dms.bad_params` with `params.step` and `params.needs` otherwise): `movedChannels` with
`movedDocuments`, `contentHash` and `archiveHashes` with `inputSha256`, `openRuns`,
`unpackPending` and `unpackLogs` with `archiveHashes`. `only` given with `next` must name only
steps at or after the step of `next` (the others are named in `params.behind`). `retryFailed` counts only without `next`. `limit` (1 to 50) caps the
objects of the call it is given with and is not carried in `next`. `stepOver: true` needs `next`:
the first object of the step after its position is passed over, named in `steppedOver` and
reported as unmigratable at the end (in `movedDocuments` as open), and the call does nothing else
(`more: true` and the `next` after the object); for a call that the kernel ended with
`module.timeout` on that object (the kernel takes back such a call, so the module cannot note the
object itself). Find the object with `limit: 1`: the call that ends with `module.timeout` was
given the `next` to step over with. `stepOver` is `dms.bad_params` at `clearFailures` and the
report, with a failure mark still to write in `next`, before the object a failed call stops at,
and when no step after the position has an object (skip that step instead); at the end of a step
it walks on to the first object of the steps after it (once that walk used 3 s, the answer has
`more` and the `next` reached, without `steppedOver`: call `stepOver` again with it). `channels`
and `rooms` count `tooManyParts` and `followersLeft` (parts the module cannot move, named in
`followersLeftIds`).

**The loop.** Start without `next`; while the answer has `more: true`, call again with `next`
exactly as received. On `dms.upgrade_object_failed` or `dms.upgrade_mark_failed` (409) call again
with **`params.next`**: these are not failures of the run but the way it records a failing
object. The last answer (no `more`) carries `failed`, `failedIds`, `open`, `openIds`,
`unmigratable`, `unmigratableIds` and `passes`; add up the other counters over the calls. Since
0.7.0-alpha.16 a call that left objects in place for live references (leftover parts, failure
marks; an unpacking record that is referenced is not brought over and counts as unmigratable)
carries `referenced` for that call (section 3.1).

**Repeat behaviour.** A call repeated with the same `next` meets the same work; a run from the
start over a stock already brought over writes nothing.

**Since 0.6.0-alpha.1:** a further step, `channels`, sets `channel` from `source` on documents
that are not frozen (section [3.3](#33-channels)); the report counts them in
`channels.linked`. The scan sources themselves become channels in the module's lifecycle hook,
not in this operation. A document whose source is no channel (a scan source frozen before 0.6)
is counted in `channels.sourceNotChannel` and in `unmigratable`.

**Since 0.8.0 the steps `binders`, `readers` and `sourceAssignments` and the report
`deprecatedProfiles` are gone** (the kernel's module sync moves the binders, the lifecycle hook
`upgradeChannels` the readers); what this section says of them describes the versions up to 0.7.

**Since 0.6.0-alpha.2 (up to 0.7):** two further steps. `readers` names, at every channel with a room made by
`dms`, the readers its scan source kept (`readers` of 0.5) at `channelReaders` and unlinks them
from the former list in the same order (a move, done once), and gives every reader without its
assignment one (`readers.channels` looked at, `readers.granted` made, counted after the order went
through); at an adopted channel it unlinks every reader left from before
(`readers.removedAdopted`), and the module's hook ends the assignments it made for them. A channel
counts as adopted only when that is known: it carries a type of another module, or it is no scan
source and its room does not lie directly under the module room. A room the step cannot read fails
the step for that channel (a failure mark) and unlinks nothing. A scan source whose room an
administrator moved away from under the module room is passed over and counted
(`readers.roomMoved`), with its readers kept and nothing granted; this is where the upgrade grants, not the lifecycle hook, which
links no readers. `rooms` places each document of a channel that lies in no channel's room into
its channel's room (`rooms.placed`; `rooms.withoutRoom` counts documents whose channel has no
room, which stay where they are). The step `channels` leaves documents whose channel has no room
with `source` only (`channels.withoutRoom`, unmigratable): the filing rule cannot place them.
Frozen channels and documents are left. The kernel's own run of the filing rule after the upgrade
does most of the moving; the step catches what it left. `dms:stockResponsible` may call the
operation.

**Since 0.6.0-alpha.3:** a step `contentHash` removes the deprecated attribute `contentHash`
(`sha256:…`) from documents that are not frozen (`contentHash.cleared`; a key of another method is
left, `contentHash.otherMethod`). It changes only the current version: earlier versions, and
backups of them, keep the old value; only the kernel's redaction removes it from the history
(see the operator guide). A further step, `tasks` (parts `taskChannels`, `taskRenderRecords`,
`taskUnpackRecords`, `taskMarks`), gives the failing channels made by `dms` (since 0.7.0-alpha.1:
those whose fault counts three errors or more), the records given up
and the final failure marks of the stock their task (section [3.3](#33-channels), Tasks), or brings
its subject up to date. Counted in `tasks`: `channels`, `renderRecords`, `unpackRecords`, `marks`
(looked at), `attached`, `updated`, `detached`, `foreign` (an open object whose task part has a
role outside `dms`, left as it is). A run over a stock in step writes nothing. A failure mark that
turns final in a run gets its task in the same order as the mark.

**Since 0.7.0-alpha.1:** a step `channelFaults`, before `tasks`, brings each channel that still
carries the state `failing` or the fault fields of 0.6.0-alpha.5 over: it attaches
`dms:ChannelFault` (for a channel that was `failing` or counted errors in a row; at least three
errors for a `failing` one, so that its task stays) and `dms:RejectedCases` (for refused items),
empties the old fields and turns `failing` into `active`, in one order. Counted in
`channelFaults`: `channels` (looked at), `faults`, `rejectedCases` (attached), `activated`. A run
over a stock in step writes nothing.

**Since 0.7.0-alpha.3 (up to 0.7):** a step `sourceAssignments`, after `readers`, replaces each assignment of
the deprecated `dms:sourceReader` at the room of a channel made by `dms` that is not frozen by one
of `dms:channelReader`: it links the holder at the channel's `channelReaders`, and the module's
hook makes the new assignment and ends the old one (made by the module or by hand). Assignments of
`dms:sourceAdmin`, and those of `dms:sourceReader` it cannot replace (another room, a frozen
channel, a holder gone, the profile's own rooms, or another origin such as the copy of an invited
agent or a rule), are left and listed as unmigratable. Counted in `sourceAssignments`:
`assignments` (looked at), `replaced` (after the order went through), `admin`, `left`. A second
run writes nothing.

**Since 0.7.0-alpha.12:** both deprecated profiles give no rights, and (up to 0.7) the last answer of a run
had `deprecatedProfiles: {sourceReader, sourceAdmin, ids?}`: the assignments of the two profiles
still there (counted as the module's carrier sees them) and `ids`, the first 50 of them the caller
can read; one the caller cannot read is counted, not listed. In the same way `unmigratableIds`
lists no assignment the caller cannot read (still counted in `unmigratable`). The count belongs to the step that
reports and only reads; it goes over calls like the count of the marks (at most 1,000 objects read
per call), and `next` carries it as `deprecated`. Pass `next` on unchanged as before.

**Since 0.7.0-alpha.13, the id lists name only what the caller can open.** The steps find their
objects as the module's carrier, tenant-wide, and the counts (`failed`, `failures.unmarked`,
`open`, `unmigratable`) stay theirs. The lists `failedIds`, `unmarkedIds`, `openIds` and
`unmigratableIds`, of every answer, keep only the ids the caller can read (a read of any type; a
read that fails lists nothing): an object the caller cannot read is counted, not listed. Each list
is the first ones the caller reads among the first 50 found, and the module reads at most 200 ids
per call for this (an id beyond them is not listed). A list left empty is not in the answer. This
is a convenience, not a boundary:

**Who may run the stock operations sees ids tenant-wide.** Whoever may call `upgradeStock` (a
clerk in the module room, or `dms:stockResponsible`) acts across the whole tenant through the
module's carrier and gets ids, and only ids, of stock objects it may not read: in `next` (the
run's position and the objects it left open, which the run needs to go on), in the errors
`dms.upgrade_object_failed` and `dms.upgrade_mark_failed`, and in the failure marks
(`dms:UpgradeFailure`, attribute `objectId`). The same holds for `sweepRecords` (the id of a
skipped or locked document is its cursor) and for the `skipped` lists of `alignRooms` and `file`.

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
acts; `final`: it stays as it is until someone changes the document. The table lists the reasons
of the operations on this page; the drone contract lists those of drone operations
([section 5](../drones/contract.md#5-skip-reasons-of-drone-operations)).

| Reason | From | Meaning | Kind |
|---|---|---|---|
| `locked` | `lock.held` after waiting until `params.expires` | someone else (or another process of the same account) holds a lock on the document | pending |
| `not_renderable` | `dms.not_renderable` | the document cannot be rendered, or its rendering has not been started | final; a clerk's `retry` starts it |
| `not_an_archive` | `dms.not_an_archive` | the document is not an archive, or its unpacking has not been started | final |
| `bad_binding` | `dms.bad_binding`, `dms.not_a_part` | an image or part is bound both ways, or a part is bound otherwise | pending: a clerk unlinks one end |
| `concern_not_readable` | `dms.concern_not_readable` | the importer cannot read an object in `concerns` | final |
| `too_many_duplicates` | `dms.too_many_duplicates` in `import` | more than 10,000 documents have this content (since 0.6.0-alpha.1 no longer refused by `import`, stored without `duplicateOf`; `addParts` still answers it) | final |
| `part_of_archive` | `dms.part_follows_whole` | a part lies where its archive lies; file the archive | final |
| `foreign_type` | `dms.foreign_type` | the object has a type of another module, which moves it, for example `mail:MailAttachment` (the mail module moves its attachments itself); not a client fault | final |
| `not_a_document` | `dms.not_a_document` | the object is not a document | final |
| `too_many_loose` | `dms.too_many_loose` | more than 500 loose objects to check for a caller who is a clerk in none of the document's rooms | final for this account |
| `not_movable` | `object.last_room`, `placement.owned`, `room.unknown` | the kernel refuses the placement | final |
| `rights_denied` | `rights.denied` on an object (`file`, `retry`, and wherever the base reading applies) | the caller may not act on this document | final for this account |
| `not_found` | `object.not_found` | the object is not there or not visible | final |
| `open_tasks` | `dms.open_tasks` (`retry`, since 0.7.0-alpha.21) | images or parts the call would delete carry open tasks | pending: whoever works on the task closes it or takes it off |
| `timeout` | `module.timeout` after the last retry | the call ran out of the 10 s order limit each time (the limit includes waiting for locks, so it depends on load) | pending |

Candidates that are **not** skip reasons of 0.5.3:

- The channel errors of 0.6.0-alpha.1 (`dms.channel_paused`, `dms.channel_retired`,
  `dms.bad_channel`) set no skip reason: they are `wait` or `stop` (section
  [3.3](#33-channels)).

## 6. Locks, conflicts and the 10 s order limit

The readings come from the kernel's contract; the operations of this page keep to them. (Drone
operations have adapter overrides of their own, in the drone contract.)

| Situation | Reading |
|---|---|
| `lock.held`, `params.holder` = the caller, `params.lock` a lock this process holds (or its own read lock) | `stop`: the call did not present the lock (`I3cm-Lock`), a client fault |
| `lock.held`, `params.holder` = the caller, lock unknown to this process | `wait`: another process with the same account holds it (the holder is the account, not the process) |
| `lock.held`, someone else's lock | `wait` until `params.expires`, then `skip`, `locked`; `retry`, `sweepRecords`: a drone holds a record. Without `params.expires` (since 0.7.0-alpha.20 possible on a delete, see below): `wait` with back-off, then `skip`, `locked` |
| `version.changed` | `retry` with the same key, since no `dms` operation takes an expected version from the client (a client that sent one would `skip` unless its adapter rebases) |
| `module.timeout` (400) | the order was rolled back whole and the key is free again; the server never repeats it. `retry` 2 or 3 times with back-off, then `skip`, `timeout`; paged operations stay within the limit by design |
| `order.retry` | `wait`, repeat with the same `Idempotency-Key` (the server has already repeated it once) |
| `tenant.busy` | `wait` |

Paged operations and their budgets per call: `alignRooms` 50 movements and 500 loose objects
read; `sweepRecords` 50 objects; `retry` with `unpack` 50 parts deleted; `upgradeStock` 50 objects
(10 documents and 2 MiB in the step for `mdplain`) and 4 s of wall time. A client never splits these
itself: it follows `more`/`next`/`after`.

Deleting a document fails with `lock.held` while a drone holds the lock on one of its records.
Since 0.7.0-alpha.20 the kernel answers this in the deleter's own order, when it ends the record's
weak link to the document: a caller who cannot read the record gets a short form, in which
`params.expires` may be absent. Then wait with a back-off (a few seconds, growing) and
repeat; after a few tries `skip`, `locked`.

**New content of an archive that is being unpacked** (since 0.7.0-alpha.1). An unpacker locks the
archive itself (its work type is a part of the archive), not a record. Writing new content to an
archive while an unpacker holds it is therefore answered `lock.held` (someone else's lock) until
the unpacking ends or the lock expires. Read it as above: wait until `params.expires` and repeat
the call. The new content is then taken as usual: the archive is unpacked again for it, the parts
with the same bytes are kept and the others replaced. Before 0.7.0 new content did not wait for an
unpacker. Storing a new document never meets this lock; only replacing the content of an archive
does.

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

The cases of drone operations are listed in the drone contract
([section 7](../drones/contract.md#7-conformance-cases)).

One case in full, as an example:

```json
{
  "case": "import-replayed",
  "context": {
    "credentials": {"profile": "dms:importer"},
    "locks": [],
    "resume": {"pending": [{"key": "$key", "operation": "import",
                            "body": {"ticket": "tk_1", "mediaType": "application/pdf",
                                     "channel": "<channel id>"}}]}
  },
  "steps": [
    {"request": {"method": "POST", "path": "/v1/modules/dms/ops/import",
                 "headers": {"Idempotency-Key": "$key"},
                 "body": {"ticket": "tk_1", "mediaType": "application/pdf",
                          "channel": "<channel id>"}},
     "response": {"status": 200, "headers": {"Idempotent-Replay": "true"},
                  "body": {"id": "<document id>"}}}
  ],
  "outcome": {"class": "done", "flags": ["replayed"], "attempts": 0}
}
```

The other cases, in short:

| Case | Request | Server answer | Expected client result |
|---|---|---|---|
| `import-ok` | `import` with ticket and channel | 200 `{id}` | `done` |
| `import-duplicate-other-source` | `import` | 200 `{id, duplicateOf}` | `duplicate`, new id and original kept |
| `import-duplicate-same-source` | `import` with channel | 200 `{id, duplicateOf}` (up to 0.6.0-alpha.5: 409 `dms.duplicate`, `params.existing`) | `duplicate`, new id and original kept (from an older version: existing id kept, ticket released) |
| `import-duplicate-same-source-unreadable` | `import` with channel | 200 `{id}` without `duplicateOf` (up to 0.6.0-alpha.5: 409 `dms.duplicate`, no `params.existing`) | `done` (from an older version: `duplicate`, no id) |
| `import-ticket-spent` | repeated `import` with channel, key older than 24 hours | 409 `ticket.invalid` | upload again, repeat; then `duplicate` (a second document) |
| `import-replayed` | repeated `import` with `$key` and the same body | 200 `{id}`, `Idempotent-Replay: true` | `done`, `replayed` (in full above) |
| `import-unknown-422` | `import` | 422 with an unknown `dms.*` id | `skip` (pending), id named in the report |
| `import-not-json` | `import` | 502 with a body that is not JSON | the kernel's contract by status |
| `import-bad-source` | `import` | 404 `dms.bad_source` (versions before 0.6.0-alpha.1) | `stop` |
| `import-source-refused` | `import` with `source` (since 0.7.0-alpha.3) | 400 `dms.bad_params`, `params.param = "source"` | `stop`, configuration to change to `channel` |
| `import-reserved-room` | `import` with room | 409 `dms.reserved_room` | `stop` |
| `import-concern-not-readable` | `import` with concerns | 422 `dms.concern_not_readable` | `skip`, `concern_not_readable` |
| `file-ok` | `file` | 200 `{id, rooms}` | `done` |
| `file-more` | `file` | 200 with `more`, `next` | `done`, then `alignRooms` with `next` |
| `file-part` | `file` | 409 `dms.part_follows_whole` | `skip`, `part_of_archive` |
| `file-from-left` | repeated `file` with `from` | 400 `dms.bad_params`, `param = "from"` | read rooms; `done` if in `room` |
| `file-foreign-type` | `file` | 409 `dms.foreign_type`, `params.type = "mail:MailAttachment"` | `skip`, `foreign_type` |
| `file-locked-expires` | `file`, repeated after `params.expires` | 409 `lock.held` (someone else) twice | `wait`, then `skip`, `locked`; no attempt |
| `file-denied-threshold` | `file` on 20 distinct documents | 404 `rights.denied` each | `skip`, `rights_denied` 19 times, then `stop` |
| `retry-more` | `retry` with `unpack` | 200 `{id, kept, more: true}` | call again |
| `retry-open-tasks` | `retry` with `unpack` at an archive whose part carries an open task | 409 `dms.open_tasks`, `params.count = 1` | `skip`, `open_tasks`; nothing deleted |
| `file-followers-more` | `file` with `from` at an archive of more than 250 parts with own placements | 200 with `followers`, `more`, `next.walk` | `done`, then `alignRooms` with `next` until no `more` |
| `align-loop` | `alignRooms` | 200 with `more`, `next` | next call with `next` unchanged |
| `sweep-loop` | `sweepRecords` | 200 with `next` | next call with `after = next` |
| `upgrade-loop` | `upgradeStock` | 200 with `more`, `next` | next call with `next` unchanged |
| `upgrade-object-failed` | `upgradeStock` | 409 `dms.upgrade_object_failed`, `params.next` | next call with `params.next`, no attempt |
| `upgrade-timeout` | `upgradeStock` | 400 `module.timeout` | `retry` with the same `next` |
| `source-replayed` | repeated `createChannel` with `kind: "scanner"` and `$key` (up to 0.7.0-alpha.2 `createScanSource`) | 200 `{id, room}`, `Idempotent-Replay: true` | `done`, `replayed` |
| `idempotency-in-progress` | any call | 409 `idempotency.in_progress` | `wait`, same `$key` |
| `tenant-syncing` | any call | 503 `tenant.syncing`, `Retry-After` | `wait` |
| `preflight-version` | `GET /v1/modules` | `dms` at 0.4.3 | `stop` |
| `preflight-not-loaded` | `GET /v1/modules` | `{name: "dms", loaded: false, active: false, loadError}` | `stop` |
| `preflight-kernel` | `GET /v1/version` | `version` 0.12.3 | `stop` |

Since 0.6.0-alpha.1, for channels (section [3.3](#33-channels)); the module's unit tests carry
each case's name:

| Case | Request | Server answer | Expected client result |
|---|---|---|---|
| `import-channel-ok` | `import` with `channel` | 200 `{id}` | `done` |
| `import-channel-paused` | `import` with `channel` | 409 `dms.channel_paused`, then 200 `{id}` | `wait`, repeat with `$key`, no attempt; then `done` |
| `import-channel-retired` | `import` with `channel` | 409 `dms.channel_retired` | `stop` |
| `import-bad-channel` | `import` with `channel` | 404 `dms.bad_channel` | `stop` |
| `import-duplicate-same-channel` | `import` with `channel` | 200 `{id, duplicateOf}` (up to 0.6.0-alpha.5: 409 `dms.duplicate`, `params.existing`) | `duplicate`, new id and original kept |
| `report-ok` | `reportChannel` with `ok: true` | 200 `{channel, state: "active", errorRun: 0}` | `done` |
| `report-failing-goes-on` | `reportChannel` with `error` three times, then `import` | 200 `{state: "active", errorRun: 3}` (up to 0.6.0-alpha.5 `state: "failing"`), then 200 `{id}` | `done` for both: storing goes on |
| `resolve-channel` | `resolveChannel` at a channel with a fault | 200 `{channel, resolved: true}`, then `reportChannel` with `ok` answers `errorRun: 0` | `done` |
| `report-paused` | `reportChannel` with `ok: true` | 200 `{state: "paused"}` | items held (`wait`), no import sent |
| `report-bad-channel` | `reportChannel` | 404 `dms.bad_channel` | `stop` |
| `channel-state-failing` | `setChannelState` with `state: "failing"` | 400 `dms.bad_params` | `stop` |
| `my-channels-none` | `myChannels` by an importer without any channel | 200 `{items: []}` | `done` |
| `my-channels-one` | `myChannels` by an importer at one channel's room | 200 `{items: [{channel, kind, name, state: "active"}]}` | `done` |
| `my-channels-paused-retired` | `myChannels` with a paused and a retired channel the caller may deliver into | 200, both listed with `state` `paused` and `retired` | `done` |
| `my-channels-foreign-hidden` | `myChannels` with a channel at whose room the caller has no right | 200, that channel absent | `done` |
| `my-channels-kind` | `myChannels` with `kind: "mailbox"` | 200, only channels of that kind | `done` |
| `my-channels-mailbox-rights` | `myChannels` for a mailbox channel with `ingestTypes` `mail:Mail`, `mail:MailAttachment` and `ingestRooms` the rooms its import creates in; caller may create both there but not read the mailbox | 200, the channel listed; an import into it by the same caller succeeds | `done` |
| `my-channels-matches-import` | `myChannels`, then an import into each listed channel and into one unlisted channel, same identity | listed: the import passes the rights check; unlisted: `rights.denied` | `done`, then as the import |
| `channel-create-replayed` | repeated `createChannel` with `$key` | 200 `{id, room}`, `Idempotent-Replay: true` | `done`, `replayed` |

## 8. Contract history

| Version | Changes |
|---|---|
| 0.5.3 | First version of this contract (draft), describing module 0.5.3 on kernel 0.12.4. States that storing never waits for a drone (section 3.0). |
| 0.5.3 draft, round 1 | Review input from the kernel and mail layers: the base classes with adapter overrides (`duplicate` from `duplicateOf`, `replayed`, only `retry` consumes an attempt); the base readings of `lock.held`, `version.changed`, `module.timeout` and 404 with the stop threshold; the lifetime and scope of the `Idempotency-Key` and the resume rules; `tenant.syncing`; an unknown 422 is a pending skip; the preflight through `GET /v1/version` and `loaded`; tickets after a duplicate and the pre-check by content hash; `sha256` with every `complete`; calls between modules; the shape of the conformance cases. |
| 0.5.3 draft, round 2 | Kernel 0.12.7: a part sent again is stored once (`upload.part_conflict` with other bytes, release and restart of the session), tickets after a duplicate are released with `POST /v1/tickets/release`, idempotency keys are visible ASCII. The older behaviour stays described for kernel 0.12.4 to 0.12.6. |
| 0.5.4 draft | Drone operations moved to the drone contract ([../drones/contract.md](../drones/contract.md)); no change in behaviour. |
| 0.6.0 draft: inbound channels | Design (built in 0.6.0-alpha.1, see the next row): the type `dms:Channel` and the channel of a document (`channel`, else `source`, else `mailbox` for mails), scan sources as channels of kind `scanner` with the same ids, channels of other modules as facets, the ingester's rule and the extra preflight check (section 3.3); `createChannel`, `setChannelState`, `reportChannel` with `imported` and `rejected` (refused items, one task per channel), `myChannels` (the channels the caller may deliver into, by the attributes `ingestTypes` and `ingestRooms`), `mayIngest` between modules (the one check shared by the list and the imports), `adoptChannel` between modules only, from their operations and upgrades; `channel` in `import` with `dms.channel_paused`, `dms.channel_retired` and `dms.bad_channel`, and `source` as an alias; the profiles `channelReader` and `channelAdmin`; tasks for failing channels and channels without readers; the view `dms:channels`; conformance cases for channels. `import` no longer refuses a document because too many documents share its content (`dms.too_many_duplicates`): it is stored without `duplicateOf`. |
| 0.6.0-alpha.1 | Channels built on kernel 0.12.7: type, operations, profiles, `channel` in `import`, the view `dms:channels`. Differences from the draft: scan sources become channels in the module's lifecycle hook (frozen ones are skipped and answer `dms.bad_channel`), not in `upgradeStock`, which only links `channel` at documents; `reportChannel` also accepts the right to deliver into the channel; `setChannelState` needs the right to write the channel; `createScanSource` needs `create` on both types; `adoptChannel` needs the right to write the object; the three roles of tasks read only and get no tasks yet; readers stay a list without assignments. |
| 0.6.0-alpha.1, review round | `adoptChannel` only for module carriers that may write the object, checked first; objects of `dms` refused; `room` must be a room the object lies in and no other channel's. Room, `kind` and the ingest lists only by the module (`dms.channel_managed`). `import` checks the right to deliver before the state and refuses channels for other types; `setChannelState` and `reportChannel` answer `dms.bad_channel` to callers who cannot read the channel. `file` and `import` refuse the room of any channel. `dms:reader` no longer reads channels. `myChannels` says `truncated`; `reportChannel` keeps `at` in UTC and writes nothing without news; `createChannel` refuses the kinds `scanner` and `mailbox`. |
| 0.6.0-alpha.2, second review round | `createScanSource` no longer writes the scan source's former `readers`; the step `readers` moves them to the channel once, and a removed reader leaves the former list too. Readers left on adopted channels are unlinked (`readers.removedAdopted`); only a channel known to be adopted, a scan source in a moved room is passed over (`readers.roomMoved`), a room that cannot be read fails the step; rehoming refuses a channel with readers left. `adoptChannel` refuses rooms `dms` made; rehoming does not rewrite `ingestRooms`. Local names of `import` and `createChannel` are unique in the order. Types of the base do not count as another module's types. `deleteChannel` refuses objects with another module's type. |
| 0.6.0-alpha.2, review round | Readers only on channels with a room made by `dms`, named only by channel admins (guard on `channelReaders`); adopted channels have none. The lifecycle hook links no readers; the upgrade grants in `upgradeStock` step `readers`. A channel with readers is deleted only through `deleteChannel` (new) or `deleteScanSource`; admins no longer delete channels directly. An adopted channel moves with its object (`rehomed`). Documents of other modules' types are never linked to a channel (`import` refuses `types`; `channels.foreignTypes`). The link `channel` of a document is the module's. `adoptChannel` refuses the root room and the rooms of `dms`. The roles are recognised by rights no other profile carries (`create@dms:UpgradeFailure` in the work room for `stockResponsible`). Step `channels` leaves documents of channels without a room. |
| 0.6.0-alpha.2 | New objects of a facet type: another module's carrier creates them with `dms:Channel` (plain attributes only), and `adoptChannel` links the room of a channel that has none (`adopted: true`). Readers as assignments the module makes and ends (`channelReader`, `sourceReader` at a scan source) at the channel's room, on every change of `channelReaders` and of the room, and in the lifecycle hook for the existing channels. The filing rule `documentsAtChannel`: a document lies in its channel's room; `channelRoom` is a room end of the kernel. `deleteScanSource`; the admin profiles no longer delete scan sources directly. Steps `readers` and `rooms` of `upgradeStock`. `retry` for `dms:preparationResponsible`, `upgradeStock` for `dms:stockResponsible`. |
| 0.6.0-alpha.3 | Duplicates by `_content.sha256` (the search reads every document the carrier reads, other modules' documents with a type of `dms` included); `contentHash` deprecated and no longer written; steps `contentHash` and `inputSha256` of `upgradeStock`. `inputSha256` at records: the same bytes written again start nothing; new content no longer deletes images or parts in the hook (parts reconciled by `addParts` with `sha256` and `finishUnpack`, see the drone contract). Requires the module `tasks` 0.7.0-alpha.9 or later. `addParts` and `finishUnpack` require `contentHash`; replaced parts are deleted in batches (`partsMore`); new content deletes the earlier `md`'s images; a record of an earlier version is compared through the deprecated `contentHash`. Review round: each task write is its own order from a fresh read; only the role of its kind is the module's; nobody closes a task with a role (`tasks` 0.7.0-alpha.8 refuses it), and one closed under an earlier `tasks` stays closed while the object is open; subjects carry ids, no titles; a task the carrier may not write is skipped; `deleteChannel` refuses a foreign task part (`dms.foreign_task`); `adoptChannel` answers a room of another channel the object does not lie in like any other such room. Tasks (`tasks:Task`) for the three roles: failing channels made by `dms` (`failingSince` new), renderings and unpackings given up (at the record), final failure marks; detached when the object is no longer open, never before a delete; task parts of other roles untouched. Named filters `intakeTasks`, `preparationTasks`, `stockTasks`. Step `tasks` of `upgradeStock`. A task part does not make a channel another module's. `adoptChannel` reads the object with both identities and, when neither lists `room`, attaches first and checks again. Differences from the design: channels without readers and refused items alone open no task, an unpacking left `partial` opens none, and a mark's task ends with the mark. |
| 0.6.0-alpha.4 | A task with a role ends only by its detach: a task of the module closed under an earlier `tasks` is opened again while its object is open (`leftClosed` is gone from the answers and counts). New operations `dismiss` (a rendering or unpacking given up is closed as `skipped`, its task comes off) and `acceptFailure` (a final failure mark gets `acceptedAt`, its task comes off). The view `dms:inbox` is now `dms:unfiled` ("To file"); `#a=dms:inbox` links and paths under the old name break. Profiles carry `assign` hints. Requires `tasks` 0.7.0-alpha.11 or later. |
| 0.6.0-alpha.5 | The mark `contentPending` of new content on documents, set and emptied by the module only (`dms.document_managed`, 409, for anyone else). `sweepRecords` settles marked documents last (`pending:`; `staled`, `marksCleared`). Drone operations: see the drone contract. |
| 0.7.0-alpha.1 (duplicates and channel times) | **Contract change for ingesters:** `import` stores every duplicate, also one from the same channel or scan source, with `duplicateOf` pointing to the oldest original; `dms.duplicate` is no longer answered (older versions still answer it; adapters keep mapping it). Repeats are caught only by the `Idempotency-Key` (24 hours). Imports into one channel are serialised by the kernel's `hold` on the channel (kernel 0.13.0); the original is stable within one channel only, and ingesters deliver into one channel one item at a time (a waiting call gets `order.retry`). `dms:Channel` drops `lastImportAt` and `lastSeenAt`, `dms:ScanSource` drops `lastImportAt`: the last delivery is the newest document of the channel (column `arrived` of the views `dms:channels` and `dms:sources`); `reportChannel` still checks `imported` but keeps nothing of it and writes no time. |
| 0.7.0-alpha.2 | Section 6: writing new content to an archive while it is being unpacked is answered `lock.held` (the unpacker's lock lies on the archive since 0.7.0-alpha.1); read it as any `lock.held` of someone else: wait until `params.expires` and repeat. Before 0.7.0 new content did not wait for an unpacker. |
| 0.7.0-alpha.3 (unreleased) | **Contract change for ingesters:** the parameter `source` of `import` is gone; a call that sends it is refused with `dms.bad_params` (`params.param: "source"`) and stores nothing. Send the same id as `channel`: a scan source is a channel with the same id. `createScanSource` and `deleteScanSource` are gone: a scanner is a channel created with `createChannel` (`kind: "scanner"`) and deleted with `deleteChannel`. The profiles `sourceReader` and `sourceAdmin` are deprecated (the rights of `channelReader` and `channelAdmin`); the view `dms:sources` is gone. |
| 0.7.0-alpha.8 (2026-12-25) | `releaseChannel` between modules: the module that adopted a channel gives it up (section 3.3, "Giving a channel up"), with `dryRun` for its delete dialog. New error `dms.channel_active` (409); readers and released documents end in pages of 100 (`more`, `next`). `dms.source_in_use` and `dms.channel_foreign_documents` now carry status 409, as this contract named them; the module answered 400 before. |
| 0.7.0-alpha.10 (2026-12-25) | **Security:** an id the caller cannot read (unknown, deleted, or not readable for it) gets one answer in every operation, before the caller's rights and the object's state (section 1, "Unknown and unreadable ids"): `object.not_found` (404, `params: {id}`, no hint) for documents. Before, `retry` and `dismiss` answered an unknown id with `rights.denied` or `done: "document_gone"` and an unreadable one with `object.not_found`, `render` added the hint `check the id` to an unknown id, `addParts` and `finishUnpack` answered an unknown id `done: "document_gone"` even to an account without the unpacker profile, `import` answered a channel the caller cannot read with `rights.denied` and an unknown one with `dms.bad_channel`, `import` with `room` told any caller whether the room is reserved or a channel's (now checked after the caller's create, so a caller without the right to create there gets the kernel's refusal), and `acceptFailure` accepted a mark the caller cannot read. `retry` and `dismiss` answer `done: "document_gone"` only to a clerk in the module room or the preparation responsible who reads a record of the document. `object.not_found` raised by the module carries status 404 (400 before). |
| 0.7.0-alpha.12 (2026-12-25) | `dms:sourceReader` and `dms:sourceAdmin` give no rights (section 2). `upgradeStock`: the last answer adds `deprecatedProfiles: {sourceReader, sourceAdmin, ids?}`, and `next` may carry `deprecated` in the step that reports. `unmigratableIds` lists no assignment the caller cannot read. |
| 0.7.0-alpha.13 (2026-12-25) | `upgradeStock`: `failedIds`, `unmarkedIds`, `openIds` and `unmigratableIds` name only what the caller can open (section 4.3); the counts stay tenant-wide. Stated: callers of the stock operations see ids of stock objects tenant-wide in `next`, in errors and in the failure marks. |
| 0.7.0-alpha.14 (2026-12-25) | Deleting an object with a task part (`deleteChannel`, records, failure marks, parts and images) detaches `tasks:Task` first in the same order, so that the marks of an open task under `tasks` 0.8 go with it (section 3.3); no change for clients. |
| 0.7.0-alpha.15 | First form of reading e-invoices: the channel attribute `einvoiceDetection` (section 3.3; parameter of `createChannel`), `retry` with `what: "einvoice"` and its errors `dms.not_einvoice_media`, `dms.einvoice_frozen`; `dismiss` with `what: "einvoice"` takes the work off (`dms.not_given_up` while a failure is open). The drone side is section 10 of the drone contract. The switch is changed only by a channel admin at a channel `dms` made or by the owning module's carrier (`dms.channel_managed` otherwise). `dismiss` with `what: "einvoice"` takes the work off. Deleting a standalone document needs `delete@dms:Document` (or a module carrier; another module's subtype: `delete` on one of its own types): a right on a type attached later (a facet, a work or failure type) alone is refused with `rights.denied`, status 404 (hook `guardDocument` on `delete`, the module's own rule whatever the kernel's). |
| 0.7.0-alpha.16 (2026-12-26) | Needs kernel 0.13.0-beta.1. Live references protect what they point at: where a call deletes several objects, those a live object of someone else points at stay and are named in the new answer field `referenced: {count, items: [{id}], moreHidden?, more?}` of `retry`, `sweepRecords`, `upgradeStock`, `render`, `addParts` and `finishUnpack` (section 3.1); the rest of the call goes through, where the kernel would have refused all of it. `deleteChannel` refuses a channel or room that live objects point at with `dms.referenced` (409, `params.count`, `params.moreHidden`). |
| 0.7.0-alpha.17 (2026-12-26) | No change of the calls. Moves no longer fail with `rights.denied` (the filing rule: `placement.denied`) for a document that carries a type of another module (kernel 0.13.0-beta.1 checks `place` on every explicit type): the filing into a channel works again for such documents, and `file` for documents with an attached task. A document with an attached task (`tasks:Task`, `tasks:Open`, `tasks:Escalation`) is no longer refused with `dms.foreign_type` by `file`, `releaseFromChannel` and `returnToChannel`; other modules' types still are (read in full, whatever the caller sees). A task attached to a document moves with it, and where it can be seen follows the document's rooms; no right of the caller on tasks is asked. `adoptChannel` with another room reads every type of the channel's documents for `dms.channel_foreign_documents` (a facet the caller cannot read included, an attached task excepted); a document a move leaves keeps the old room in `formerRooms` (the last answer says `left: true`), and `next` carries `left`, the new parameter `left?` of `adoptChannel`; `dms.moves_pending` names the documents still in the old rooms (`params.documents`, `count`, `moreHidden?`, `countTruncated?`). |
| 0.7.0-alpha.18 (2026-12-26) | No change of the calls. `file` (and `releaseFromChannel`, `returnToChannel` with loose parts) asks for the write right on the module's own type of each loose object it takes along (`write@dms:Image`, `write@dms:Document`), not on the whole object: any other type attached to a loose object (such as a task, or a work type of the module) is left out of the check and no longer gives `rights.denied`; loose objects follow their whole without the check for another module's type, as in `alignRooms`. |
| 0.7.0-alpha.19 (2026-12-26) | `adoptChannel` with another room (section 3.3): the parts, images and loose objects of the channel's documents leave the old room in the same order as the documents (parts and images keep a placement of their own, in the new room); the call that moves the channel only relinks it and answers `more` with `next` (`at: 0`), the documents and followers move in the calls with `next`; a call stops once 500 reads, 250 movements or 2.5 seconds are spent and answers `next` with `at` (any position) and, within a document's followers, the new `walk` (`{id, frames}`; pass it unchanged, `dms.bad_params` with `param: "walk"` for another form); a move whose check for documents of other modules does not get through answers `rehomed: false`, `more` and `next` with the new `checked` (`dms.bad_params` with `param: "checked"` for another form); a document with a follower the module cannot move is `skipped` (the channel keeps `formerRooms`, `left: true`). The answer no longer has `align`. No other change of the calls. |
| 0.7.0-alpha.20 (2026-12-26) | Needs kernel 0.13.0-beta.2 (`minKernel`, feature `weak-references`). No change of the calls. `concerns`, the readers of channels and the links of the module's records and loose objects to their document are weak references: deleting their target ends them instead of being refused with `object.referenced`. A client that deletes an object documents concern, an account or group that reads channels, or a document with records or loose parts is no longer refused for those links, and `blockers` on a document no longer names its rendering record. Section 6: a delete of a document whose record a drone holds answers `lock.held` from the kernel; for a caller who cannot read the record `params.expires` may be absent: wait with a back-off. |
| 0.7.0-alpha.21 (2026-12-26) | `file` with `from`, `releaseFromChannel` and `returnToChannel` take the parts and images of the document (at every level) out of the rooms it leaves, in the same order (sections 3.3 and 4.1, `file`): new answer field `followers: {placed, removed, left?, skipped?, skippedCount?, moreHidden?, recover?}` (a follower the module cannot move is passed over with everything below it, the rest moves; per call), and `next` may carry `from`, `room` and `walk`, which `alignRooms` takes (third form, section 4.3; per room of `from` a clerk there, or in the channel's room and former rooms the carrier of the module that owns the document's channel, `rights.denied` and skip reason `rights_denied` otherwise; a part as `id` is `dms.part_follows_whole`). `retry` refuses to delete images or parts that carry open tasks: new error `dms.open_tasks` (409, `params.objects`, `params.count`, `params.moreHidden`), skip reason `open_tasks`. `render`, `addParts`, `finishUnpack`, `upgradeStock` and new content keep such an image or part and name it in `referenced`. |
| 0.7.0-alpha.22 (2026-12-26) | `alignRooms` with `from` (third form, section 4.3) also for the carrier of the module whose subtype of `dms:Document` the document is: every room of `from` that the carrier of `dms` reads as a room, and no `dms.foreign_type` for that module; followers of that module's own types are walked through (named in `followers.skipped`, not moved) and the followers of `dms` below them move; a module that moves its own documents then calls it with `from` and `room` and follows `next` (recipe "Moving your own documents"). Rights are still asked before types; a part as `id` is still refused; the answer is unchanged. No schema change. |
| 0.7.0-alpha.23 (2026-12-28) | Needs kernel 0.13.0-beta.3. No change of the calls. A caller that moves a document itself (the kernel's `move`; the module that calls `releaseFromChannel` or `returnToChannel`, whose own `place` and `remove` the kernel checks; a module that moves its own documents before `alignRooms`) needs `place` and `remove` on `*` or on one type the document has carried since its creation (`dms:Document`, or the module's subtype); types attached later (a task, the module's facets, failure types) go along. A right only on such a type moves no document. |
| 0.7.0-alpha.30 (2026-12-29) | **Security:** links that take one target (section 3.3, "Links that take one target"): a link at `channel`, `source` or `releasedFrom` of a document, at `channelRoom` of a channel, or to a room that is another channel's room, is refused with `dms.channel_managed` (409) while the end holds a target, for every caller; the end is freed first. The deprecated link `source` of a document is linked and unlinked only by the module (`dms.channel_managed` for anyone else). |
| 0.7.0-alpha.31 (2026-12-29) | **Security:** parts of documents and images (section 3.3, "Parts of documents and images"): a link at `container` of a document or `document` of an image is refused with `dms.document_managed` (409) unless the part is new in the order (created or cloned in it, also by `sameWholeAs`) or the module links it; an `attach` of `dms:Document` (or a subtype) or `dms:Image` to an existing object of another type is refused with `dms.document_managed` (409), except for the module and for another module's carrier attaching a type of its own. |
| 0.7.0-alpha.32 (2026-12-29) | **Security:** a channel with readers deleted along with a whole (section 2, readers; on kernels that run the delete checks of parts) is refused with `dms.channel_managed` (409) for everyone but the module, also for a caller who cannot see it (the kernel's generic refusal of a part's delete then); one without readers, and a document, deleted along with a whole need the right to delete them as whole objects, as for a delete by name (`rights.denied`). Deleting a document of another module's subtype by name: a folder type attached to it no longer counts as one of its own types. **Fixed:** a second link of a reader already named in `channelReaders` is refused with `dms.channel_managed` (409); a reader's assignment ends only with the last link that names it. |
| 0.8.0-alpha.1 (2026-12-29) | Needs kernel 0.13.0-beta.5 (rooms with kinds, seats and folders). **Contract change:** `channelReaders` is read only, derived from the seat `readers` of the channel's room; readers are seated with the new `setChannelReaders {room, seat, holder, change}` -> `{channel, readers, readerCount}` (section 2). `dms:Binder` is a folder of the kernel: its name and documents are the folder's `name` and `items`, the reverse end `binders` is gone (`_folders` instead). `deleteChannel` answers `{id, room}`, `releaseChannel` without `readers`. `upgradeStock` lost the steps `binders`, `readers` and `sourceAssignments`; the update converts the readers by itself. Details: CHANGELOG. |
| 0.8.0-alpha.2 (2026-12-29) | `upgradeStock` takes `skip` and `only` for every step (a name or a list; `skipMdplain` stays; steps that need others are refused without them), `limit` and `stepOver` with `next`; the answer may carry `steppedOver` and `followersLeftIds`, and `channels` and `rooms` count `tooManyParts` and `followersLeft`. No other change of the calls. |
| 0.6.0-alpha.1, kernel probe | The ends of `dms:Channel` are `channelRoom` and `channelReaders` (were `room` and `readers`): the kernel refuses a link hook whose end name several references of one object share, and a scan source carries its own `room` and `readers`. The room link is guarded by a hook at `channelRoom`; a scan source's `room` and `readers` stay one more version and decide nothing. Facet types must not reuse the channel's end names. The carrier of `dms` reads `base:Registered`, so module carriers are recognised in `adoptChannel`. |
