# Operations, hooks and errors

> Describes module 0.5.4 (requires kernel 0.12.4 or later); not every later change is worked
> in (some are marked "since" with their version); all are listed in [../../CHANGELOG.md](../../CHANGELOG.md). The current version is
> 0.8.0-alpha.2 (requires kernel 0.13.0-beta.5 or later); where this page and its code differ, the
> code decides. The plan for 0.5 and 0.6 (historical) is in [../planned.md](../planned.md).

## Since 0.8.0: rooms with kinds, seats and folders

Version 0.8.0 (since `0.8.0-alpha.1`) moves the module onto the kernel's rooms with kinds,
seats and folders. Where the sections below still describe readers as links, the step `binders`,
`readers` or `sourceAssignments` of `upgradeStock`, or `Binder.items`, they describe 0.7; the
current state is:

- **Readers of a channel** are the holders of the seat `recipients` of the channel's room (kind
  `dms:channel`; named `readers` up to 0.8.0-alpha.4, see "Seats renamed" below);
  `channelReaders` is derived and read only (from both seats in 0.8.0-alpha.5). The seat's `fill: "operation"` governs
  seating only: only the module seats, while an administrator who may grant memberships at the
  room unseats, and every holder may leave on its own. `setChannelReaders` `{room, seat:
  "recipients", holder, change: "seat" | "unseat"}` → `{channel, seat, recipients,
  recipientCount}` (as `system`; since 0.8.0-alpha.5 `seat: "readers"` is an alias, a holder on
  the former seat is taken off it in the same order (one the kernel would not seat at the new
  seat that `system` can tell, a seat group, a holder it cannot read or an invited agent's account,
  is left there and nothing is written; a deactivated account there gets the kernel's
  `seat.holder_invalid`, since `system` does not read `base:Account`, and stays on the former seat,
  still reading, so nothing is lost), and the answer repeats the holders as
  `readers` and `readerCount`, deprecated): the caller
  holds `create@dms:Channel` at the module room (`dms.channel_managed` otherwise); the caller
  reads the room, the room is the room of exactly one channel and the caller reads that channel
  (otherwise `object.not_found` naming the room: one answer for an unknown id, a room that is no
  channel's and a room or channel the caller cannot read); the channel belongs to the module (its
  room has the kind `dms:channel` or lies directly under the module room, the one test of "a
  channel the module made" that `guardChannel`, `deleteChannel`, `setChannelReaders` and
  `upgradeChannels` share; `dms.channel_managed` for an adopted channel); the
  channel is not frozen (`object.frozen`) and the caller may write it (`write@dms:Channel`,
  `dms.channel_managed` otherwise), both as up to 0.7; the caller reads the holder
  (`may-caller(holder, read)`; `object.not_found` naming the holder otherwise, also for the
  account of an agent a person invited, which lies where nobody reads it). An agent a person
  invited as the caller is refused by the operation itself: `may-caller` is always false for such
  a caller, so it answers `object.not_found` for the holder (`dms.channel_managed` before that
  when the agent lacks `create@dms:Channel`) and sends no order. Seating twice or unseating a
  holder not seated writes nothing. The answer is `{channel, seat, recipients, recipientCount}`
  (plus `readers` and `readerCount`, deprecated): the seat's
  holders after the change that the caller may read (`may-caller(holder, read)`), and the number
  of all of them. The filter matters only for a caller who may write the channel without the
  profile `dms:channelAdmin` (that profile reads `base:Carrier` at the root, so all holders). The seat `einvoiceProcessor` (accounts, profile `readsEInvoices`) is
  granted directly by an administrator (`POST /v1/rooms/{id}/seats/einvoiceProcessor/holders`).
- **`createChannel`** creates the room with `kind: "dms:channel"`. **`upgradeChannels`** (the
  lifecycle hook, on `activate` and `upgrade`) brings the readers of 0.7 over to the seat after
  the phase that makes scan sources channels. Its rule: **the update keeps exactly who reads at
  a channel's room, nobody loses reading, nobody gains it**; a `dms:sourceReader` elsewhere
  becomes a `dms:reader`, whose rights differ by the version it comes from (below). Under 0.7 only an assignment made a reader read; a
  link at `channelReaders` or an entry of a former list granted nothing. A live
  `dms:channelReader` keeps its rights, so the hook converts it whenever it runs: on `activate`
  and on every `upgrade` (the kernel runs `upgrade` only for a higher version, not for a sync of
  the same version; an assignment made by hand after the update is converted at the next higher
  version, and until then grants reading past the seat and is missing from `channelReaders`); `dms:sourceReader` only on an
  `upgrade` whose `from` (the version the kernel recorded) lies before 0.7.0-alpha.12, the last in
  which it granted reading (to every holder). Phases:
  - phase `kinds` (pages of 20 channels): the room of every channel the module made (directly
    under the module room, not frozen) without a kind gets `dms:channel`, once, as the carrier
    `rooms`. Before that, the channel's `channelReaders` (the links of 0.7) and, at a scan source
    of an earlier version that is not frozen, its former list `readers` are read (once the room
    has its kind, the kernel writes `channelReaders` from the seat's holders and ends the earlier
    links). They are not seated: those that hold no reader assignment of their own at the room as
    the phase `readers` converts it (read as the carrier `readers` at the holder's end
    `assignments`; they may still read through a group) are counted and named (`named`,
    `namedHolders`); as `system`, the former list is unlinked. Rooms of adopted channels, rooms
    with another kind and frozen rooms are skipped;
  - phase `readers` (pages of 20 assignments): every assignment made by the module (`origin`
    `module:dms`) or by hand (no `origin`) of `dms:channelReader`, and, only on an update from a
    version before 0.7.0-alpha.12 (`from`), of `dms:sourceReader` (the query `profile in
    ('dms:channelReader', 'dms:sourceReader')` on `base:Assignment`, read as the carrier
    `readers`), not frozen, without `profileRooms`, with exactly one room, that room having the
    kind `dms:channel` and not frozen, of a holder that fits the seat: its holder is seated (one
    order of `system` per page); the seat's holders are read again after that order, and the
    assignments of holders the seat names end (one order of `readers` per page); one whose holder
    the seat does not name is kept (`notSeated`). Since 0.8.0-alpha.3, on an update from a version
    before 0.7.0-alpha.12, an assignment of `dms:sourceReader` made so (not frozen, no
    `profileRooms`, one room) at a room that is readable, not frozen and no channel's (the root,
    the module room, any other room) becomes a `dms:reader` of the same holder at the same room:
    the carrier `readers` makes the new assignment in an order of its own (unless the holder holds
    one there already), and the old one ends afterwards in the page's order of `readers`; counted
    as `converted`, the first 50 old ids as `convertedAssignments` (in the hook's answer; the
    kernel keeps only `more` and `state` of it and shows none of its counts, so an operator finds
    what is left as the assignments of `dms:sourceReader` still there). Up to 0.7.0-alpha.11 such an
    assignment read documents, images and scan sources at its room (at the root, without
    `profileRooms`: every one in the tenant). One with `profileRooms` (what
    `POST /v1/assignments` makes at the root without a room) acted at the profile's room
    `dms-nobody` and read nothing: it is left, a dead assignment, until a later version retires
    the profile. `dms:reader` reads documents, images, scan sources and binders; the old profile read
    documents, images and scan sources under 0.5 and 0.6 (binders are new), and documents,
    images, channels, channel faults and refused cases from 0.7.0-alpha.3 to 0.7.0-alpha.11 (scan
    sources and binders are new; channels, channel faults and refused cases are no longer read
    through it). The holder is checked for what the kernel would refuse (a refused order aborts
    the hook on every attempt), not as for the seat: one the carrier `system` cannot read, an
    invited agent's account, another module's agent or drone account (`origin` set) and a seat
    group are kept with the reason (`unreadable`, `invited`, `moduleAgent`, `seatGroup`); a
    deactivated account gets it, as it held the old one. A `dms:reader` of the holder at the room
    made by the module or by hand counts as there already. Up to 0.8.0-alpha.2 these were left and read nothing under 0.8. Any other assignment is
    left and counted: one of another origin, with more than one room, at a frozen room, a
    `dms:channelReader` outside a channel's room, and every `dms:sourceReader` on an activation or
    an update from 0.7.0-alpha.12 on (the profile has had no rights since).
  Where the host has a clock, a section of either phase also ends once 4 s
  (`SECTION_MILLIS`) have passed, after the channel or assignment it handled last, which it
  hands on as `after`.
  A holder fits the seat when the carrier `system` reads it and it is a group that is no seat
  group (`base:Group.seat` empty) or an account that is no delegated account (an agent account
  that names its invitation at `delegation`, or one with a `sponsor` and no `origin`): the kernel
  refuses a seat order for any other holder and with it the whole section, so the hook checks
  first. Beyond that, an account must not be deactivated: `deactivated` lies in the part
  `base:Account`, which `system` does not read (its rights on `base:AgentAccount` and
  `base:Carrier` do not cover it), so the hook reads it as the carrier `readers`, whose profile
  `readerGrantor` reads `base:Account` since 0.8.0-alpha.1. The kernel refuses a deactivated
  account at a seat (`seat.holder_invalid`, reason `deactivated`, since kernel 0.13.0-beta.6);
  the module leaves it itself, before the seat would fail the section, to an administrator. A holder that does not fit is not seated, its
  former assignment stays, and it keeps reading through it until an administrator ends it
  (unseating does not end it; `deleteChannel` does).
  The answer is `kinds: {set, present, skipped}` and `readers: {seated, present, ended, left,
  kept: {unreadable?, noCarrier?, inactive?, invited?, seatGroup?, notSeated?}, keptHolders,
  keptAssignments, named, namedHolders}` (`kept` counts each assignment whose holder does not fit
  or was not seated; the ids are the
  first 50 holders, each once, and the first 50 assignments kept for them; `named` the readers of
  links and lists without a reader assignment of their own at the room, the first 50 named), carried from section to
  section in `state`. Since 0.8.0-alpha.7 the last answer (without `more`) carries the counts of
  this run of the hook, summed over its sections, as `report {channels, kinds, seats, readers}`
  (a run that starts afresh, without saved state, counts only itself): counts only, without the
  id lists of the answer (`frozenIds`, `keptHolders`, `keptAssignments`, `namedHolders`,
  `convertedAssignments`), under 2 KiB. Kernel 0.13.0-beta.7 (feature `hook-report` in `GET /v1/version`) logs it
  (`info`) once the order that ran the hook is committed and puts it into the module's entry of
  the sync report (`modules.dms = {hook, from, to, report}`); an activation answers it as
  `hookReport`; a report over 16 KiB would be replaced by `{"truncated": true, "bytes": n}`. An
  earlier kernel ignores the field and keeps only `more` and `state`, so there the counts show
  nowhere. A section that ends with `more` carries no report (the kernel takes only the last
  one). An administrator finds what was
  kept or left as the assignments of `dms:channelReader` or `dms:sourceReader` still there after
  the update (a query on `base:Assignment` with `where=profile in ('dms:channelReader',
  'dms:sourceReader')`). No reader loses access in between: the former assignments keep their
  rights until the holder holds the seat, and all orders of one section commit together. Safe to
  run again: rooms with the kind and seated holders are passed over, converted assignments are
  gone. The kernel's order operation `adopt` (feature `seat-adopt`) is not used: it turns one
  group whose assignments are exactly the seat's profiles at the room into the seat group, while
  the readers of 0.7 each held their own assignment of a profile the seat does not have.
- **`deleteChannel`** answers `{id, room}`, **`releaseChannel`** without `readers`; neither ends
  readers' links. The hook `keepReaders` and its carrier work are gone. `deleteChannel` ends the
  module's own assignments of `dms:channelReader` and `dms:sourceReader` (`origin` `module:dms`,
  not frozen) the update kept at the channel's room, as the carrier `readers` (it impersonates
  `system` and `readers`; the query `{"room": <room>, "references": true}` of kernel feature
  `query-room`, one page of at most 500, any further ones end with the room), in the same open
  order as the delete of the channel and its room;
  assignments, groups and memberships at the room do not stop the delete of the room (the kernel
  does not count them as objects left there) and end with it. A channel the module made (decided
  by its room alone: of the kind `dms:channel`, also when moved elsewhere, or directly under the
  module room) is deleted
  only through `deleteChannel`, also when it goes with a whole (`deletedWith`, since
  0.7.0-alpha.32: refused for every caller but the module's carriers); an adopted channel deleted
  with a whole needs the kernel's right to delete it as a whole object.
- **Binders** are folders of the kernel (`dms:Binder extends base:Folder`): their name and
  documents are the folder's `name` and `items`; a document's folders are the kernel's end
  `_folders`. The kernel's module sync moves the binders of earlier versions (feature
  `folder-supertype`, `itemsFrom: "items"` and `nameFrom: "name"` in `folderTypes`): their items
  and name go into the folder part before the module's own sync and hooks, unordered, each
  document once, links to documents deleted before dropped (kept in frozen binders); the module
  moves nothing itself. A right on `base:Folder` covers the binders' `items` and `name` too:
  whoever holds it refiles and renames binders (it makes no clerk). A document a kernel
  transaction is filing (a pending link at `items`) cannot be deleted by anyone else until the
  transaction ends (`lock.held`). **`intoBinder`** `{folder, ticket, filename?, mediaType?,
  compartment?}` → `{object, readable, duplicateOf?}` (`kernelOnly`, called by the kernel for an
  upload into a binder, as `system`): only a binder (`dms:Binder` or a type that extends it;
  another folder is `dms.bad_params`); the document lies in the binder's rooms where the caller
  may create documents (the reserved rooms and the rooms of channels passed over; none left: the
  module room), created in the first and placed in the others, and is filed into the binder by
  the carrier. Without the right in any such room the upload is refused before anything is
  written. Import and placement are two orders of the carrier in the call's open order: a refusal
  of the second aborts the call, the created document included. The kernel
  does not offer uploads into folders yet, so it does not call `intoBinder` so far.
- **`guardPlacement`** (written for a hook before `place` and `remove` of `dms:Document`; not
  declared, because the kernel runs no such hooks yet, so moves past `file` follow the kernel's
  rights alone, as up to 0.7): refuses
  the reserved rooms and the rooms of the module's channels (`dms.reserved_room`), and a document
  that is not frozen for an identity without `write@dms:Document` on it (`rights.denied`); the
  module's carriers pass. It decides by `by`, the acting account the kernel always names in the
  input `{object, room, by, on}`.
- **`upgradeStock`** no longer has the steps `binders`, `readers` and `sourceAssignments` nor the
  report `deprecatedProfiles`; a `next` of an earlier version that stands at one of them goes on
  with the step after it. The readers' steps moved to `upgradeChannels`, which runs by itself
  with the update.

The kernel interfaces this relies on, and what the kernel does not offer yet, are listed in
[pending-kernel-api.md](pending-kernel-api.md).

## Since 0.8.0-alpha.4: protected rooms

Kernel 0.13.0-beta.6 protects rooms against writing: where a protected room lies on the path of
a placement, the placement grants only `read`, `history` and `derive`, and every other write is
refused with `room.protected` (`params.room` the protecting room, `params.art`). An object that
also lies in an unprotected room is written through that room. The module's own checks ask the
kernel's rights first, and under a protection they say no. Up to 0.8.0-alpha.3 the caller then got
`rights.denied` (404), `dms.channel_managed` (409) or, for an importer that reads no channel,
`dms.bad_channel` (404), naming a profile it already held.

Since 0.8.0-alpha.4, when one of these checks refuses a write, the module asks the kernel whether
the rooms the write concerns are protected (host function `room-protection`, as the caller, then
as the carrier `system`) and then answers the kernel's error instead: `room.protected` with
`params.room` (the protecting room), `params.art` and a `hint`. A write at a room (placing,
taking out, creating, seating) is refused for the protection when that room is protected; a write
of an object only when the kernel marks it write-protected (`protectedBy` on its view, kernel
0.13.0-beta.7, feature `object-protected-by` in `GET /v1/version`: none of its own placements lies
outside a protection; a placement through its whole or a placement rule does not lift it; the
room named is its `protectedBy`), or, on earlier kernels, when every room it lies in is protected.
On a write-protected object a caller without the right gets `room.protected` as well, since nobody
can write it until the protection is lifted.
**Known limit:** an object that is not write-protected, refused to a caller whose right lies only
inside a protected room (an e-invoice drone seated at a protected channel room, the document also
in a free room), gets `rights.denied`: the module cannot tell where the caller's right lies (`may`
answers `false` for the protected state), and the kernel names no protection on such an object.
The rooms asked about:

| Operation | Rooms | `art` |
|---|---|---|
| `file` | `room`; `from` (each only when the caller reads it); every room of the document (its write) | `place`; `remove`; `write` |
| `alignRooms` with `from` | each room of `from` the caller reads | `remove` |
| `import` into a channel | the rooms of the channel (for a caller who reads no channel: only with the right to create the channel's types in the module room; see below) | `create` |
| `setChannelReaders` | the channel's room (for a caller who reads it); every room of the channel (its write) | `grant`; `write` |
| `deleteChannel` | the channel's room; every room of the channel (its delete) | `delete` |
| `render` | every room of the record | `write` |
| `addParts`, `finishUnpack` | every room of the archive (the work type's write) | `write` |
| `finishEInvoice` | every room of the document | `write` |

**Parts and images of a whole in several rooms** (since 0.8.0-alpha.6). `addParts` creates the
parts of an archive, and `render` the images of a document, in one room of the whole; the kernel
lists them in all its rooms. That room is the first of the whole's rooms that is not protected.
Up to 0.8.0-alpha.5 it was the first room in the kernel's order, which follows the rooms' ids, so
an archive in a protected and a free room got `room.protected` (art `create`, the protected room)
whenever the protected room came first. When every room is protected, `addParts` answers
`room.protected` with art `write` already at its first check (the write of the work type on the
archive, as since 0.8.0-alpha.4), and `render` answers `room.protected` with art `create`. Loose
parts and images (of a frozen whole, or below the fourth level) are placed in every room of the
whole, so one protected room among them answers `room.protected` (art `place`) before anything is
written; `addParts` asks only when it will create a part (not for a call with queries only, with
every part kept, or for a step that only deletes parts of earlier content), so such a call
answers `kept` and `needsUpload` as before.

**Known limit of `import`.** A caller who does not read the channel gets `room.protected` only
when `may(module room, create@T)` holds for the channel's types; otherwise the answer stays
`dms.bad_channel`, so that an id names no channel to someone who may not see it. The kernel
answers `may` for the protected state, so two kinds of importers still get `dms.bad_channel` for
an import into a protected channel they do not read: every importer when the protection lies on
the module room or above it (the right is false for everyone then), and an importer whose
assignment lies at the channel's room itself (never recognised by this check). The answer is a
refusal either way and nothing is written.

A refusal with no protection behind it stays as it was, and a call that passes its checks asks
nothing. A refused `derive` (`render`, `addParts`, `finishUnpack`) stays `rights.denied`: the
kernel grants `derive` in protected rooms. The module cannot tell whether the caller would hold
the right without the protection (`may` answers for the protected state), so a caller without the
right gets `room.protected` as well where it reads the room concerned (or, for an object, reads
the object). That is the trade-off: such a caller learns that the room is protected, which it
could read from the room anyway; a caller who reads neither learns nothing new. Writes the module
makes as its carriers after the checks pass are refused by the kernel itself with
`room.protected`, which passes through unchanged. Drones and clients should rely on the error id:
the kernel answers `room.protected` with status 403, but a module error with status 403 goes out
as 400 on kernels up to 0.13.0-beta.6.

**The update and `upgradeStock`.** A write the kernel refuses takes back the whole order of a
lifecycle hook, also when the module catches the error, and keeps the module in
`module.upgrade_pending`. The hook `upgradeChannels` therefore asks before it writes and passes
over what lies in a protected room (counted as `protected` in `channels`, `kinds` and
`readers`; any protected room of an object counts, the conservative choice). A channel's room
without its kind waits for the next activation or update (`waitingForKind`): it is neither a
seat's room nor a plain room, so no source reader there becomes a reader of the room. So does a
room that a scan source which is no channel yet (not frozen) lies in or links as its `room`: it
becomes a channel's room. On kernel 0.13.0-beta.7 (feature `room-kind-later` in
`GET /v1/version`), a run of `upgradeStock` with `roomKindLater: true` closes the gap of a
channel's room without its kind without a new update: its step `catchUpSeats` gives such a room
the kind as the carrier `rooms`, which created it (the kernel lets only the creator do so outside
a lifecycle hook), with the same `update` as the hook, reads and counts the channel's named
readers first (a `dms:sourceReader` the update marked for conversion counts as reading, as in the
hook) and unlinks a former list after; `catchUpReaders`, which follows, seats the holders there.
The module cannot read the kernel's features, so the caller says it; the option is carried in
`next`. Everything is checked before the write, because a refusal would take back the whole call:
a frozen room is left; a room still protected (the room or a room of the channel) is counted as
`caughtUp.kinds.protected`; a room with a kind of another module keeps it (`foreign`: a room's
kind is fixed once set, the kernel would answer `room.kind_fixed`); a room another identity
created waits for the next update (`notOwn`; the kernel would answer `room.kind_fixed` as well).
`caughtUp.kinds {set, protected, foreign, notOwn}` is answered only in a run that counted one of
them. A protection set between the check and the write is refused by the kernel and counts as one
failed try of the channel, as any refused write in a step (the kernel checks a room's protection
for its kind in a hook too: `room.protected`, art `write`). When the kernel refuses the kind with
`room.kind_fixed` (likely a kernel without the feature, or one that did not take the room as
created by `rooms`), the call fails (nothing of it is written), but its `next` goes on without
`roomKindLater` and without a failure, so no mark is written and the run ends as one without the
option, provided the caller does not give `roomKindLater` again. The steps
`catchUpChannels` and `catchUpReaders` of `upgradeStock` (before `channels`) catch up what the hook
passed over once the protection is lifted, as the carriers `system` and `readers`: positions in
`next`, the call's budget, and a failing object marked like in every step; `caughtUp {channels,
protected, readers, marks}` answers counts without ids, in a call where the steps changed
something or found work still pending (`protected`, `readers.waitingForKind`,
`readers.marksReferenced`). `catchUpReaders` needs `catchUpChannels` in the same run (`dms.bad_params`). `stepOver`
walks through both steps: `catchUpChannels` has no named filter (it searches every scan source),
`catchUpReaders` searches the reader assignments as `readers`; `steppedOver` is `null` for an
object the caller cannot read. `catchUpReaders` converts every reader assignment
the hook would, also a `dms:channelReader` made by hand since the update. Only the assignments of
`dms:sourceReader` the update would convert need a record (the version the update came from is
known only to the hook): a mark `dms:UpgradeFailure {objectId: <assignment>, step:
"upgradeChannels", cause: "room.protected"}` in the work room, without `tries`. Only a mark the
carrier made (`created_by`) with that cause counts, since the role responsible for the stock may
create marks too; `retryFailed` leaves every mark with that step and cause, whoever made it (one
with that step and another cause goes like any other), `acceptFailure` refuses them, and the
catch-up deletes them once the assignment is converted, and at the end of the step once it is
gone (at most 10 pages of 100 marks looked through per run, within the call's time; not while the
work room is protected). Every such delete goes through the reference check: a mark that live
references point at stays (`marksReferenced`), as its refused delete would take back the whole
hook or call. The marks are read per page of assignments, by their ids,
so that an error reading them fails the call and not an assignment. A failure of a marked
assignment gets a failure mark of its own (step `catchUpReaders`): the update's mark is never
written over, and the failure mark goes when the assignment comes through.
Everything else follows from the state (a scan source without `dms:Channel`, a live reader
assignment).

**Seats renamed, profiles converted (since 0.8.0-alpha.5).** The seats of a channel's room are
`recipients` (was `readers`) and `einvoiceProcessor` (was `einvoice`). The kernel moves no seat
on a module update, lets nobody but itself end a seat group, and answers `seat.unknown` for
`unseat` at a seat the kind no longer declares; so this version still declares the former seats,
deprecated, and the module moves their holders:

- **Hook `upgradeChannels`, phase `kinds`:** at each channel's room that has the kind, every
  holder of a former seat is seated at the new seat and unseated from the former one in one order
  per room (one seated at both only leaves). A holder the kernel would not seat (an invited
  agent, a deactivated account, a seat group, one the carrier does not read, a group at
  `einvoiceProcessor`, which takes accounts only) stays on the former seat and reads on through
  it. Since 0.8.0-alpha.6 so does a holder whose kind the carrier cannot establish (`kept.unknownKind`):
  a group whose part `base:Group` it does not read (the kernel marks a seat group there, in
  `base:Group.seat`; a right on `base:Carrier` shows the object as a group without that part), or
  an agent account whose part `base:AgentAccount` it does not read. It is never seated, as a
  refused seat takes back the whole order (in the hook: the whole hook). The carrier `system`
  reads `base:Group` at the root for this since 0.8.0-alpha.6; `setChannelReaders` and the
  readers phase use the same check. A protected room is passed over. Answered in `seats {moved, kept, protected}`. A room that
  gets its kind in this run has no former seat yet.
- **`upgradeStock`, step `catchUpSeats`** (after `catchUpChannels`, before `catchUpReaders`, with
  the carrier `readers`): the same per channel, for the rooms the hook passed over; answered in
  `caughtUp.seats`. It searches every channel (no named filter) and needs no other step. With
  `roomKindLater` (since 0.8.0-alpha.7; kernel 0.13.0-beta.7, feature `room-kind-later` in `GET /v1/version`) it first gives a
  channel room without its kind that kind, as the carrier `rooms` (see "The update and
  `upgradeStock`" above; `caughtUp.kinds`).
- **Readers phase and `catchUpReaders`:** the assignments of `dms:einvoiceReader` join those of
  `dms:channelReader` and `dms:sourceReader` (same query, same checks). One made by the module or
  by hand, with one room, no `profileRooms` and no mask: at a channel's room with the kind its
  account takes the seat `einvoiceProcessor` (the assignment ends once the seat names it); at any
  other room (the root, the module room, an adopted channel's room) the holder gets
  `dms:readsEInvoices` at the same room through the carrier `readers`, in an order before the one
  that ends the old assignment (counted `converted`). One with `profileRooms` acts at
  `dms-nobody` and reads nothing: left. Protected rooms and channel rooms still waiting for their
  kind are passed over as for the other profiles; no mark is needed, the state tells.
- `dms:channelReader` goes to the seat `recipients`, `dms:sourceReader` as before (only on an
  update from before 0.7.0-alpha.12). `dms:sourceAdmin` has granted nothing since 0.7.0-alpha.12;
  its assignments are left (their holders replace them by `dms:channelAdmin` where needed).
- **Invited agents** (the copy of an assignment a person gave to an agent they invited, origin of
  the invitation) are never converted: the kernel lets only the inviting person, a tenant
  administrator or the kernel change such a copy. A copy of `dms:sourceReader` outside a channel's
  room read nothing since 0.7.0-alpha.12; the inviting person gives the agent what it needs with
  `POST /v1/agent-invitations/{id}/assignments` (`dms:reader` at the room, or
  `dms:readsChannel` at a channel's room).
- **Assignment-move** (kernel, for moving a module's assignments between its rooms) does not
  apply: it moves the same profile for the same holder, whereas these conversions change the
  profile or turn an assignment into a seat, and seating is a membership the kernel writes.
- This version still declares the profiles `dms:einvoiceReader`, `dms:channelReader`,
  `dms:sourceReader`, `dms:sourceAdmin` and the room `dms-nobody`, deprecated, with their rights,
  so that no holder loses reading before its assignment is converted. Do not assign them.
- **Holders kept on a former seat** (counted in `seats.kept`) read on through it. An
  administrator sees them as the holders of the seat `readers` or `einvoice` of the room
  (`GET /v1/rooms/{id}/seats`) and moves them by hand: seat them at the new seat where the kernel
  takes them, then unseat them from the former one.
- **Time.** Both phases of the hook work in sections of at most 4 s each (a section is its own
  order; the kernel's limit for a hook call is 10 s), pages of 20; `upgradeStock` uses the
  call's budget. A tenant with many channels or assignments takes more sections, not a longer one.

## Operations

`ops/` holds the module's code as a WebAssembly component (`wasm32-wasip2`): the
logic in `ops/logic` with unit tests, a thin component in `ops/component`.
Operations are called with `POST /v1/modules/dms/ops/<name>` and a JSON object
of parameters; files are uploaded first and passed by their pickup ticket
(see [Files and tickets](#files-and-tickets)). The module interface is
`i3cm:module@0.13.0` since 0.7.0-alpha.16 (with `blockers`: kernel 0.13.0-beta.1 or later, which
lists the features `blockers` and `clone` the module names in `kernelFeatures`; up to
0.7.0-alpha.15 `i3cm:module@0.11.0`). Each call is one order: if any step fails, nothing is written.
The caller's rights are checked first; what callers may not do themselves the
operations do as the carriers `system` (profile `keeper`), `rooms` (profile
`roomMaker`), `readers` (profile `readerGrantor`) and `facets` (profile
`facetKeeper`, which reads every type and attaches `dms:Channel` to objects of
other modules). The kernel has no savepoints: an error anywhere takes back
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
correction back.

**Unknown and unreadable ids** (since 0.7.0-alpha.10). Every operation reads the
object as the caller first. An id the caller cannot read, whether it names
nothing, a deleted object or one the caller may not read, gets one answer before
any right or state is looked at: `object.not_found` (404, `params: {id}`, no
hint) for documents (helpers `not_found`, `read_as_caller` and `read_both` in
`lib.rs`), the operation's answer for an unknown channel or mark otherwise.
`document_gone` is answered only from what the caller reads of its own work: a
renderer that reads a rendering record of the id it may write (`render`), a
clerk in the module room or the preparation responsible who reads a record of
the id (`retry`, `dismiss`). Records are deleted only when the carrier does not
see the document either; a caller that reads a record can therefore tell a
deleted document from an unreadable one by the healing, which tells it nothing
the record does not name already. `addParts` and `finishUnpack` answer a gone
archive always `object.not_found`: its work state went with it.


| `done` | situation | what the module did |
|---|---|---|
| `document_gone` | the document was deleted; since 0.7.0-alpha.10 only for a caller who still reads its own work item (see below) | deleted its records of both kinds, when the carrier does not see the document either |
| `md_present` | `render`: the document has `md`, but its record said `hasMd = false` (for example after `md` was written another way) | set `hasMd` and `mediaType` of the record from the document |
| `no_content` | `render`, `retry` with `what: "render"`: the document's content was removed | deleted its rendering record, so that the document leaves the work lists; its texts stay |
| `no_content` | `addParts`, `finishUnpack`: the archive's content was removed (since 0.5.4; before, `dms.no_content`) | since 0.7.0-alpha.1: detached `dms:UnpackPending` (not when a failure of the kernel stands), so that the archive leaves the list `unpack`; its parts and texts stay and none of the call's parts is stored. Content that comes back gets the work type again, and the next unpacking reconciles the parts by `archiveSha256`. Before 0.7.0-alpha.1 the archive's unpacking records were deleted instead |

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
- **Moving.** `file` aligns them with the whole: the loose objects directly
  at the document it moves, not those at its parts (see
  [below the fourth level](#loose-parts-below-the-fourth-level-when-the-archive-moves)).
  A module that moves frozen
  documents of `dms` by its own rules or operations must call
  [`alignRooms`](#alignrooms) afterwards and repeat it on `more`. Moving a
  channel (`adoptChannel`, `upgradeStock`) takes them along at every level
  since 0.7.0-alpha.19.
- **Deleting.** The hook `onGone` deletes the loose objects of a deleted
  document (at most 50 per delete, frozen ones left out). After deleting
  documents on a way that runs no hooks (`purge-object`), and for large
  archives, call [`sweepRecords`](#sweeprecords) until it gives no `next`. A second record of the same kind for a document (possible
until the kernel can make `documentId` unique) is deleted on the way.

### Weak references (since 0.7.0-alpha.20)

Kernel feature `weak-references` (`kernelFeatures`; a kernel without it refuses the package): a
reference marked `@weak` protects no target. The kernel does not count it in `object.referenced`,
`blockers` does not list it, and a delete ends its links in the same order (the holder gets a
version, without the caller's right to write it; a write lock someone else holds on the holder
refuses the delete with `lock.held`). No `link` or `unlink` hook runs for a link ended so, and a
link held by a frozen object stays. Weak in `dms`:

| Reference | Why |
|---|---|
| `dms:Channel.channelReaders`, `dms:ScanSource.readers` | a deleted account or group stops being a reader; its assignments end with it (also a group deleted by cascade) |
| `dms:Document.concerns` | a filing link to any object: deleting that object ends it |
| `dms:RenderRecord.document`, `dms:UnpackRecord.document` | the module's records never hold up their document; `onGone` and `sweepRecords` find them by `documentId` |
| `dms:Image.of`, `dms:Document.containerOf` | loose images and parts never hold up their whole; `onGone` and `sweepRecords` find them by `looseOf` |

Not weak: `channelRoom` (a live channel keeps its room: deleting the room is refused, use
`deleteChannel`), `channel`, `releasedFrom` and `source` of a document, and the wholes of parts and
images (`container`, `document`: `@partOf`, where the kernel does not allow it). The CI checks the
list against the kernel's model (`tools/catalog-check`).

The kernel ends weak links to everything an order deletes: the objects it names, their parts, and
what goes by cascade (a group lying in a deleted room, the objects of an account's own room).

So since 0.7.0-alpha.20 a document is never refused for the module's own records or loose objects,
however many it has, and `blockers` (and `GET /v1/objects/{id}/blockers`) on a document no longer
names its own rendering record (it did for every rendered document: the kernel's trial delete runs
no hooks).

### Moves and the carrier's rights (since 0.7.0-alpha.17)

Since kernel 0.13.0-beta.3 (the module's `minKernel` since 0.7.0-alpha.23) a `place`, `remove` or
`move` needs the right on `*` or on one type the object has carried since its creation and that the
caller reads; types attached later, facets and failure types go along without a right of their own.
(Kernel 0.13.0-beta.1 and beta.2 asked it on every explicit type, except facets marked
`@movesWithHost`.) A direct order without it answers `rights.denied`, a placement rule
`placement.denied`. The carrier `system` moves for the module:
`file`, the filing rule `documentsAtChannel` (the kernel applies placement rules as the module's
first carrier), the loose images and parts placed in the rooms of their whole, `alignRooms`,
`adoptChannel`, `upgradeStock` and `deleteChannel`. A document may be of another module's subtype
of `dms:Document`, whose type cannot be declared ahead, so the profile `keeper` holds `place` and
`remove` on every type (`*`) at the root.

What is moved is still decided by the module's code alone:

- `file`, `releaseFromChannel`, `returnToChannel`, the move of a channel's documents
  (`adoptChannel`) and the step `movedDocuments` of `upgradeStock` move only documents without a
  type of another module (a task does not count). The types are read as the carrier `facets`,
  which reads every type: `system`'s own view shows only the types `system` reads, so another
  module's facet would be invisible to it. `file` moves only for a clerk in the rooms involved.
- The filing rule `documentsAtChannel` is the kernel's: it places a document linked to a channel
  in the channel's room, whatever else it carries. `alignRooms` and the loose objects of a document
  follow their whole into its rooms, also when they carry another type. Both may thus move objects
  with a type of another module.
- The other carriers move nothing; `releaseFromChannel` and `returnToChannel` place in `room` and
  remove from `from` in the caller's identity, where the caller's rights decide.

### Parts and images follow their document (since 0.7.0-alpha.21)

The kernel ends only the placements a part or image has through its whole when the whole leaves a
room. Parts and images that `addParts` and `render` created keep the placement of their own in
the first room of their whole. Up to 0.7.0-alpha.20 only the move of a channel took them along;
now every operation that takes a document out of a room does, in the same order as the
document's own move:

| Operation | Rooms left | Room of the new own placement |
|---|---|---|
| `file` with `from` | `from` | `room` |
| `releaseFromChannel` | the channel's room, and the rooms of a move under way | `room` |
| `returnToChannel` | `from` | the channel's room |
| `alignRooms` with `from` | `from`, minus the rooms the document lies in | `room` if the document lies there, else its first room |

- **What moves.** The parts and images at every level, the parts and images of the loose objects,
  and the loose objects below the document's own (those of parts, such as loose parts below the
  fourth level), walked depth first in the order of the kernel's ends. A part or image with a
  placement of its own in a room left gets one in the new room first, where it has none, then
  loses the one in the room left; a loose object below the document's own is placed in every room
  the document will lie in and leaves the rooms left. The loose objects directly at the document
  are aligned as before (`placed`, `removed`). Placements of other origins, and in rooms the
  document keeps, are never touched.
- **Who moves.** The carrier `system`, which reads every type of a follower through the carrier
  `facets` (`alignRooms` now impersonates `facets` as well). The caller's rights are asked as
  before, for the document's own move only (`file`: clerk in both rooms, write on the document;
  the release operations: the kernel checks the caller's `place` and `remove`); the followers ask
  nothing more of the caller: they are parts of the document the caller moves.
- **A follower the module cannot move** (a type of another module other than the task part and
  its marks, one the carrier cannot read although it is listed, a view without `placements`, a
  chain deeper than 32 levels) is passed over with everything below it; the rest of the walk
  moves, and the document moves all the same. The answer says `followers.left: true`, names the
  first 10 followers passed over that the caller may read (`skipped`), counts those
  (`skippedCount`) and says `moreHidden: true` when others were passed over. They keep their
  placement in the room left. Recovery: once the obstacle is gone (the other module took its
  type off), `alignRooms {id, from: [the room left], room}` takes them along; the answer gives
  exactly these parameters in `followers.recover` whenever `left` is set. `left` and `skipped`
  are per call: a walk over several calls (`more`) reports in each answer only what that call
  passed over, so a client collects them across the calls. (The move of a channel keeps its own
  rule: such a document is left there.)
- **No provenance.** The kernel's view tells where a placement comes from (own or through the
  whole), not who made it. A part's own placement in a room its document leaves is removed,
  whoever made it, and the part gets one in the new room: a part cannot stay alone in a room its
  document leaves. Whoever wants it there places it again afterwards.
- **Rooms the carrier cannot read.** A follower's own placements in rooms the carrier does not
  see are not in its view and stay.
- **Order.** `file` and `releaseFromChannel` move the followers in the one order of the call.
  `returnToChannel` sends them after the caller's own `remove` went through: a refused remove fails
  the call before any follower moves (and the kernel takes back the whole call in any case).
- **Budget.** At most 250 movements (the document's own and its loose objects' included), 500
  reads and 2.5 s of module time per call (counted from the start of the call, checks and loose
  objects included), after the loose objects (which keep their own budget of 50 movements). The
  answer adds `followers: {placed, removed, left?, skipped?, skippedCount?, moreHidden?, recover?}` when the
  walk planned movements or passed followers over, and `more: true` with `next` while loose
  objects or followers are left: `next` is `{id, at?, from, room, walk?}`, the parameters of
  [`alignRooms`](#alignrooms). Pass it unchanged and repeat while the answer says `more`.
- **Who goes on.** `alignRooms` with `from` takes followers out of rooms, so it asks, per room
  of `from`: the caller is a clerk there (a room the carrier cannot read counts as no right), or
  the caller is the carrier of another module whose module owns the channel the document is
  linked to (`channel`) or was released from (`releasedFrom`), and the room is that channel's
  room or one of its `formerRooms` (this covers the `next` of `releaseFromChannel`), or (since
  0.7.0-alpha.22) the caller is the carrier of the module whose subtype of `dms:Document` the
  document is, for every room of `from` the carrier of `dms` reads as a room (see
  [A module moves its own documents](#a-module-moves-its-own-documents-since-070-alpha22)). Otherwise
  `rights.denied` (`params.at`: the room), before anything moves and before the document's types
  are looked at; then a part as `id` is refused with `dms.part_follows_whole`, a document with a
  type of another module with `dms.foreign_type` (not for the module that owns the document's
  type). A `walk` that does not lead from the document along its ends starts again from the
  document.
- **The `next` of `returnToChannel`** names `from`, a room that is not the channel's. The kernel
  checked the caller's `remove` there, but it answers questions about rights at a room only for
  `create`, so the module cannot ask again without writing, and nothing it keeps proves who left
  that room. That continuation therefore needs a clerk in `from`: the module that returned the
  document hands `next` to one (or a clerk calls `alignRooms {id, from: [from], room}` later).
  Up to that, the followers not yet moved keep their placement in `from`. Most documents need no
  continuation: one call moves up to 250 followers.
- **Not walked.** A document placed in a further room without leaving one (`file` without
  `from`), and parts left behind by earlier versions: `alignRooms {id, from: [old room], room}`
  takes the latter out of a room the document no longer lies in.

### A module moves its own documents (since 0.7.0-alpha.22)

A module whose documents are of its own subtype of `dms:Document` and never linked to a channel
(mails, for example) moves them itself: `file` refuses them (`dms.foreign_type`), and no channel
moves them. Its carrier places the document in the new room and removes it from the old one, and
does the same for its own-typed followers with a placement of their own in the old room
(attachments, embedded documents), in the same order or before; the kernel checks its `place` and
`remove`, and `dms` has no rights on those types. Then it calls `alignRooms {id, from: [old room],
room: <new room>}` and follows `next` while the answer says `more`. The followers of `dms` (at
every level, also below the module's own-typed followers) follow as for `file` with `from`.
The walk follows only the ends `parts`, `images`, `looseImages` and `looseParts`: an own-typed
follower that hangs on the document only through a reference of the module's own (an `@partOf`
reference with an end of its own, such as attachments) is not reached from the document, so the
module calls `alignRooms` for it by its id as well (it is not refused as a part).

- **Who counts as owner.** The calling carrier's module (never `dms`) owns an explicit, not
  implied type of the document (the task part and its marks name no owner), read as the caller
  (which reads its own types) or as the carrier `system`, and the document does not carry
  `dms:Document` itself, as the carrier `facets` reads every type: it was created as a subtype.
  Types that cannot be read make no owner. A module that only attached a type of its own to a
  plain `dms:Document` owns no document. The kernel's view does not tell a subtype from a type
  another module attached beside it, so on a document of a subtype every module with an explicit
  type of its own counts. That is harmless for what the call does: the walk only takes the
  followers of `dms` out of rooms the document no longer lies in, after placing them where it lies.
- **What it may.** Every room of `from` that the carrier of `dms` reads as a room (otherwise
  `rights.denied` with `at`); the document's types are not refused to it (`dms.foreign_type` is
  for the others). `room` is still checked against the document's current rooms (another room is
  replaced by its first), and rooms the document still lies in are never left. A part as `id` is
  still refused (`dms.part_follows_whole`).
- **Its own followers are walked through.** A follower whose types are all of `dms` (the base
  types and the task part aside) or of the calling module, with at least one of the module's, gets
  no movement; while it has a placement of its own in a room of `from` it is named in `skipped`
  (with `left` and `recover`) for the module to move, and the walk goes on below it and moves the
  followers of `dms` there. It is named only in the call of the chain that reaches it: the module
  collects `skipped` across the calls. A `walk` in `next` may stand below such a follower. A
  follower `dms` would have to move (a placement of its own in a room of `from`) with a type of a
  third module is passed over with everything below it, as for everyone; a follower that lies in
  the room left only through its whole is walked into whatever its types (its types are not
  read), and only the objects of `dms` below it move.
- **Order of the checks.** The ownership is the right: it is asked before anything else about
  the document, and a caller without it (and without the other rights) gets `rights.denied`
  without a type name.
- **Large archives.** One document per walk: move a document with many parts in an order of its
  own and finish its `next` chain before the next document.
- `file`, `releaseFromChannel`, `returnToChannel`, the move of a channel and the other callers of
  `alignRooms` walk as before: for them every follower with another module's type is passed over
  with everything below it.

### Open tasks and deletes (since 0.7.0-alpha.21)

`tasks` lets an object with an open task be deleted by whoever sees the task, and the carrier
`system` reads `tasks:Task` in the rooms `dms` and `dms-work`. So the module could delete, on a
caller's behalf, an image or part that someone still works on. A task counts as open when the
object carries the mark `tasks:Open`, or a part `tasks:Task` whose `status` is not `done` or
`cancelled` (also one without a readable status); a task with a role of `dms` is the module's own
and does not count (the module attaches none to documents, parts or images). A task the carrier
does not see is not in its view: the delete then goes to the kernel, and the rule of `tasks`
decides.

| Path | Objects | Since 0.7.0-alpha.21 |
|---|---|---|
| `retry` `render` | the images and loose images of the document | refused: `dms.open_tasks` (409), nothing written |
| `retry` `unpack` | the parts and loose parts (and the images that go with a part) | refused: `dms.open_tasks` (409), nothing of the call deleted; parts deleted by earlier calls of the same `retry` stay deleted |
| `render` | the images of the earlier `md` | kept, named in `referenced`: the renderer cannot close the task; the kept image stays in the document's `images` beside the new ones |
| hook `onContent` | the images of the earlier content | kept, named in `referenced` (`count` 0, `moreHidden`): the content write goes through |
| `addParts` | parts replaced by an upload | kept as a frozen part, named in `referenced`; the new part is created beside it |
| `finishUnpack`, `upgradeStock` (step `openRuns`) | parts of earlier content | kept as a frozen part, named in `referenced` |
| hook `onGone`, `sweepRecords` | loose images and parts of a deleted document | unchanged: they go with the document whoever deleted it decided to delete |
| `retry`, `sweepRecords`, `upgradeStock`, `onGone`, `render` | the module's records and failure marks | unchanged: their tasks are the module's own |
| `deleteChannel` | the channel and its room | unchanged: a task part that is not the module's refuses already (`dms.foreign_task`) |
| deleting a document (anyone) | its parts and images, by the kernel's cascade | unchanged: the deleter's decision; the rule of `tasks` applies |

`dms.open_tasks` names `params.id` (the document of the call), `params.objects` (the first 10
objects with open tasks the caller may read), `params.count` (how many the caller may read) and
`params.moreHidden: true` when the carrier found others; its hint: whoever works on a task closes
it, or takes it off the object (detach `tasks:Task`), then the call is made again. A kept part
stays with the parts above it, as a frozen one; a part whose image carries an open task is kept
as well. The images of a part are read for that only when the part goes in the batch.

A part kept for an open task is not deleted later on its own. It goes with the next call that
deletes the parts of earlier content once its task is closed or detached: the next unpacking of
the document (`retry` `unpack`, a new upload that `addParts` replaces), `finishUnpack`, or the
step `openRuns` of `upgradeStock`. Until then a part kept by `addParts` and the new part created
beside it may carry the same `archivePath`: a client that looks parts up by `archivePath` takes
the one whose `archiveSha256` equals the archive's current content hash; the kept one is named in
`referenced` of the `addParts` answer.

### Live references and deletes (since 0.7.0-alpha.16)

Since kernel 0.13.0-beta.1 references protect their target: an order is refused as a whole
(`object.referenced`, 409) when, at its end, a live object outside what the order deletes points
at something it deletes (someone's `tasks:Task` that concerns a part, a binder whose `items`
holds an image's document, any reference of another module). The module deletes many objects in
one order, so one such reference would make all of them fail. Before such a batch it asks the
kernel (host function `blockers`, as the identity that deletes, the carrier `system`), leaves the
referenced objects out and goes on with the rest:

- **What counts.** Every reference the kernel names. Since 0.7.0-alpha.20 the links of the
  module's records and loose objects to their document are weak and never named (above). Before,
  a link of a record (`dms:RenderRecord.document`, `dms:UnpackRecord.document`) to a document with
  content in its view, or that the carrier could not read any more, did not count, since `onGone`
  deleted those records in the same order; the module still passes such an entry over.
- **Which object.** A reference names the object of the deleted set it points at; a part or an
  image deleted with a candidate is followed up along `container` or `document` to it (so an
  archive whose part is referenced counts as referenced too: it would take the part along). When
  the answer cannot be attributed (references the carrier may not read, more than the kernel
  lists), the candidates not attributed are halved and each half asked on its own, down to single
  objects; references held by other candidates of the batch do not count there. A single object
  whose question stays unclear, or is refused, counts as referenced.
- **Rounds.** An object left out may itself point at another candidate (a part that is the
  original of another part's `duplicateOf`): the rest is asked again, at most four rounds per
  batch. When the last round still finds something, the rest is not proven free and is left out
  too.
- **Budget of questions.** One call of an operation or hook asks at most 16 questions in all. Once
  they are spent, nothing more is asked: what is not proven free is left out, only what was
  proven free is deleted, and the answer says `referenced.more: true`.
- **Parts.** In the deletion of the parts of an archive, a page of up to 200 candidates (in the
  order of the walk, counted with their images) is asked in one question first, the batch is
  planned from those found free, and the batch itself is asked once more before it goes. When a
  page leaves nothing to delete, the next one is asked in the same call (at most 4 pages, while
  questions are left). A
  referenced part stays as a frozen one does: its own parts go, the parts above it stay, and the
  budget of 50 goes to parts that can go. `more` is set when a deletable part remains past the
  budget, or when parts beyond the page or not proven free remain and the call deleted something;
  a call that deletes nothing answers `more: false` (another call would find the same), with
  `referenced.more: true` when such parts remain. So `more` never loops on references.
- **Another refusal.** When the kernel refuses the first question of a batch for another reason
  (`object.frozen`, `room.not_empty`, `object.not_found`, `blockers.unavailable`), nothing is left
  out: the delete goes as before and the kernel decides.
- **The answer.** An operation that left objects in place answers
  `referenced: {count, items: [{id}], moreHidden?, more?}`: `count` the referenced objects the
  caller may read (asked with `get` as the caller, as for the id lists of `upgradeStock`), `items`
  the first 10 of them, `moreHidden: true` when the carrier found referenced objects the caller may
  not read (neither counted nor named), `more: true` when objects were left out without a proof
  (budget, rounds). Neither the referencing objects nor the number of references are named. The
  hooks `onGone` and `onContent` name no ids (`count` 0, `moreHidden: true`): a hook's answer may
  reach whoever wrote; `retry` of a gone document neither. Absent when nothing was left in place.
- **Where.** The deletion of parts (`retry` with `unpack`, the replaced parts of `addParts`, the
  parts of earlier content of `finishUnpack`, the step `openRuns` of `upgradeStock`), the images
  and records of `retry` (`render`), `render` (the images of the earlier `md`, the record of a
  document without content), `sweepRecords` (records, loose objects, records of a marked document,
  which then keeps its mark), the hooks `onGone` and `onContent` (images of the earlier content),
  and `upgradeStock` (failure marks, unpacking records, records of the step `contentPending`). A
  record of the module beyond the one kept (two records of one document) that is referenced stays
  until a later call.
- **Past the caps of `onGone`.** The hook deletes at most 20 records of a kind and 50 loose
  objects of the deleted document and leaves the rest to `sweepRecords`, which finds them by
  `documentId` and `looseOf`. Their links to the document (`document`, `of`, `containerOf`) are
  weak (see [Weak references](#weak-references-since-070-alpha20)): the kernel has ended them
  before the hook runs, so a delete of a document is never refused for the module's own objects,
  however many it has. Only where such a link still exists (a fallback; the kernel ends them all)
  does the hook end it for up to 400 more loose objects and count them in `unlinked`.
- **A document that concerns the object deleted.** `concerns` is weak: a document that concerns a
  channel (or any object a call deletes) no longer gives `dms.referenced` or `object.referenced`;
  the kernel ends the link silently in the same order. A reference that is not weak still blocks,
  such as a task (`tasks:Task`) that concerns the object.
- **One object asked for.** `deleteChannel` deletes one channel (with its room): when live
  references point at either, it answers `dms.referenced` (409) with `params.count`, the
  referencing objects the caller may read, and `params.moreHidden: true` when the carrier saw
  others, instead of the kernel's refusal; nothing is written.
- **The rest of a batch** is unchanged: the order-size budgets (50 parts, 500 images, 50 records)
  stay, and a detach of a task part in front of a delete goes with the delete it belongs to.

Without the host function (a kernel before 0.13.0-beta.1) the component does not load: see the
operator notes.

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

`{ticket, mediaType, filename?, channel? | room?, title?, documentDate?,
sender?, concerns?}` → `{id, duplicateOf?}`

Stores a file as a document: in the room of the channel `channel` (its id),
else in `room`, else in the module room `dms`. Giving both `channel` and `room`
is refused. `channel` must be an object id (a UUID): a malformed one gives
`dms.bad_params`, one that names no channel with its own room gives
`dms.bad_channel` (see [Channels](#channels-since-060-alpha1)). The former
parameter `source` is refused (since 0.7.0-alpha.3) with `dms.bad_params`
naming `source`, before anything is read or written, also together with
`channel`: a scan source is a channel with the same id, so a scanner station
sends that id as `channel`. Before, `source` was taken as another name of
`channel`; a station that still sends it now fails loudly instead of having
its documents land in the module room. The module's reserved rooms are refused as `room`
(`dms.reserved_room`, 409): the placeholder room `dms-nobody`, the work room
`dms-work`, and the room of a channel or scan source (its documents come with
`channel`; the module checks this for every caller, so the answer tells whether
an id is the room of a channel). `title` defaults to the file name, else to
`Document <date>`; `documentDate` is `YYYY-MM-DD`; `concerns` lists up to 100
object ids, each of which the caller must be able to read.

The document is created in the caller's identity, so the caller needs the
right to create documents in that room. With a channel, the
carrier first holds the channel with the kernel's `hold` (`{"op": "hold",
"id": <channel>}`, kernel 0.13.0; since 0.7.0-alpha.1, before that it updated
`lastImportAt`): the channel is locked until the call ends, without a version
or a hook, so imports into one channel run one after the other. Then the
document is linked to the channel. No time is written at the channel; its last
delivery is its newest document. Since 0.6.0-alpha.3 no `contentHash` is
written (the attribute is deprecated).

Duplicates are found by the kernel's content hash (`_content.sha256 = '<hex>'`,
mails left out; before 0.6.0-alpha.3 by `contentHash`). A duplicate is always
stored (since 0.7.0-alpha.1; before, a file already imported into the same
channel or scan source was refused with `dms.duplicate`): the new document
points to the original with `duplicateOf`, the oldest document with that
content that is not itself a duplicate. Because imports into one channel are
held one after the other, within one channel of two imports of the same file
the later one points to the earlier one. Across channels, or with `room` or
the module room (no hold), two imports of the same file at the same time can
give two documents without `duplicateOf`; a later import points to the older
one. Repeats of the same call are caught by the kernel's replay
of the `Idempotency-Key` (24 hours), not by the module. No error of `import`
names a content hash. Ids of other documents (`duplicateOf` in the result) are
reported only when the caller may read them.

### `render`

`{id, contentHash, stage, outcome, tool, toolVersion?, pages?, chars?, tables?,
note?, md?, images?: [{ticket, mediaType, name, page?, caption?}]}` →
`{id, tries, imagesKept?, referenced?}` or `{id, done, referenced?}` (`referenced` since
0.7.0-alpha.16, see [Live references and deletes](#live-references-and-deletes-since-070-alpha16))

Stores a renderer's result for document `id` (the document, not its record);
`stage` and `outcome` take the values of `mdStage` and `mdOutcome`.
`contentHash` is required: `sha256:` and the `content.sha256` of the object
view, as read when the renderer took the document. If the document has other
content by now, the call is refused with `dms.content_changed` (409): release
the lock, the new content comes back in the work list. `mdplain` is no
parameter any more: the module cuts it from `md` (hook `onText`), and a call
that sends it is refused with `dms.bad_params`.

Checked before anything is written, in this order: the parameters; the caller
reads the document (else `done: "document_gone"` for a renderer that reads and
may write a record of it, `object.not_found` for anyone else); the caller writes
its record and has `derive` on the document; a gone document whose record the
caller reads (`done: "document_gone"`); other content (`dms.content_changed`); no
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

### Unpacking (since 0.7.0)

Since 0.7.0 (kernel 0.13.0) the state of an unpacking lies at the archive itself, no longer in an
unpacking record ([../decisions/0020-unpacking-state-at-the-archive.md](../decisions/0020-unpacking-state-at-the-archive.md)):

- `dms:UnpackPending {sha256}`: work to do, attached by the module when an archive that is not
  frozen gets content (hook `onContent`), by `retry` and by `upgradeStock`; detached by
  `finishUnpack`. Unpackers lock archives by the named filter `unpack`. A processing type: a failed
  attempt is reported to the kernel (`POST /v1/objects/{id}/fail` with `type: "dms:UnpackPending"`,
  `final` for an archive that cannot be read), which counts three attempts and then attaches
  `dms:UnpackPendingFailure` (failure context `dms:unpack`), resolved in the kernel's failure list.
- `dms:UnpackLog`: the last unpacking that came through, written by `finishUnpack`.
- `archiveSha256` at each part: the archive's content it was stored or confirmed for.

The drone's side is in the drone contract,
[section 9](../drones/contract.md#9-unpacking-since-070). `addParts` and `finishUnpack` are each an
order of their own (the kernel lets module operations join no transaction yet), bound by the
drone's lock on the archive and `contentHash`.

### `addParts`

`{id, parts: [{ticket?, mediaType, path, size, filename?, sha256?}], contentHash, tool?, toolVersion?}`
→ `{parts: [{path, id, kept?} | {path, needsUpload}], replaced?, referenced?}`, `{id, partsDeleted, partsMore, referenced?}` or `{id, done}`
(a replaced part that a live reference points at stays beside its replacement, see
[Live references and deletes](#live-references-and-deletes-since-070-alpha16))

Checked in this order, before anything is written:

1. the parameters: 1 to 50 entries; `path` relative with `/`, no empty, `.` or `..` segment, no
   backslash or control characters, at most 1024 bytes, unique in the call; `size` a whole number
   of at least 0; `filename` a plain file name (default: the last segment of `path`); `ticket` a
   pickup ticket (`upload` is refused); without `ticket` the entry is a query and needs `sha256`
   (64 hex digits);
2. the archive: the caller reads it (else `object.not_found`, also for a deleted archive, since
   0.7.0-alpha.10); the caller has `derive` on it, and `write@dms:UnpackPending` when the archive
   carries the type (the kernel answers a right on one type `false` for an object without it)
   (`rights.denied`, asked before the state since 0.7.0-alpha.10); no content → `done: "no_content"` (its `dms:UnpackPending` is
   detached); an archive media type, else `dms.not_an_archive`; it carries `dms:UnpackPending`,
   else `dms.unpack_closed`; no `dms:UnpackPendingFailure`, else `dms.failure_open`;
3. `contentHash` is required and must be the archive's current content, which the work type names
   (`dms.content_changed`);
4. the chain of archives above it runs in no circle (`dms.container_chain`: the archive contains
   itself, `params.note: "archive.recursive"` since 0.7.0-alpha.7) and holds fewer than 32
   archives (`dms.nesting_limit`, since 0.7.0-alpha.3; before, a chain deeper than 16 was
   `dms.container_chain`). Since 0.7.0-alpha.7 the content hook gives such an archive no work
   (see below), so these answers meet only work armed otherwise, such as by `dms:retry`. That is a technical limit, not a business one: the walk that deletes the
   parts of an archive (replacing, `finishUnpack`, `retry`, `upgradeStock`) follows at most 32
   levels, and each loose part on the way costs the kernel one of its 16 rounds of hooks when the
   outermost archive is deleted;
5. paths the archive has parts for: a part of the current content refuses an upload and a query
   of other bytes (`dms.duplicate_part`, `params.existing`); a query of the same bytes is `kept`. A
   part of earlier content (another `archiveSha256`, or none) that is not frozen is confirmed
   (`archiveSha256` set to the current hash) when the entry's `sha256` equals its content, else an
   upload deletes it with its own parts and replaces it (`replaced`); more than 50 to delete: the
   call deletes 50 and answers `partsMore: true`, nothing else written. A frozen part with the same
   bytes is `kept`, with other bytes a duplicate.

Then, as the carrier, in one order: the confirmations and the new parts (in the archive's first
room, with `archivePath`, `archiveId` and `archiveSha256`, linked as `container` before their
content). An archive among them gets its own `dms:UnpackPending` from the content hook at once,
unless its content is that of the archive or of an archive above it: an archive that contains
itself is not unpacked again; the content hook gives it a `dms:UnpackLog` of its content instead
(tool `unknown`, no parts, the note `archive.recursive`), so that `checkArchives`, `upgradeStock`
and `retry` see its state. An archive contains itself also when the chain of archives above it
meets an archive twice (since 0.7.0-alpha.7). An archive with 32 archives or more above it, whose
unpacking point 4 would refuse, gets such a log with the note `archive.nesting_limit` instead of
the work at once (since 0.7.0-alpha.7; before, it got `dms:UnpackPending` and its unpacking failed
with `dms.nesting_limit`). Such a log is judged again when what lies above may have changed: a
part of earlier content that is kept and confirmed for the archive's new content, and the same
content written again. When nothing stands in the way any more, the log is detached and
`dms:UnpackPending` attached, as for a fresh archive; when the note still holds, the log stays;
when another note holds, the log is rewritten with it and work armed meanwhile ends (since
0.7.0-alpha.7). Known limit: only the kept part itself is judged again, not the archives inside
it. A deeper part whose log `archive.recursive` named the earlier content of the outer archive
keeps that stale log while the archives between are kept unchanged; a clerk's `dms:retry` with
`what: "unpack"` at that part gives it its work. The module sets no limit of its own on the parts of an archive or a tree
of archives, and on the depth of nesting only the technical one of point 4. The kernel nests parts at most four levels below the outermost archive: the level of the
archive is counted along `container` up to the first `containerOf` or the outermost archive, and the
files of an archive at the fourth level or deeper are loose parts (since 0.7.0-alpha.3):
`containerOf` the archive, `looseOf` its id, created in the first room of the outermost archive of
the chain and placed in its other rooms. A loose part is a whole of its own; the files of an
archive among them are parts again.

#### Loose parts below the fourth level when the archive moves

They lie in every room of the outermost archive **when they are created**. When the outermost
archive moves later, they do not follow by themselves: they hang at the archive at the fourth
level (`containerOf`), which is a part of a part, not at the archive that moves.

- `file`, `releaseFromChannel` and `returnToChannel` align the loose objects directly at the
  document they move. Since 0.7.0-alpha.21, when the document leaves a room (`file` with `from`,
  both release operations), they also walk its parts and images at every level
  ([Parts and images follow their document](#parts-and-images-follow-their-document)): the loose
  parts below the fourth level are placed in every room the document will lie in and leave the room
  left. A document placed in a further room without leaving one (`file` without `from`) is not
  walked: the loose parts below the fourth level are missing in the new room until they are
  aligned.
- Align them with [`alignRooms`](#alignrooms) `{ids}` naming the archives at the fourth level:
  their rooms are those of the outermost archive (through it), so the loose parts follow. Find
  those archives along the end `parts` of the outermost archive, four levels down; the archives
  whose end `looseParts` is not empty are the ones to name.
- Moving a channel (`adoptChannel` with another room, the step `movedDocuments` of
  `upgradeStock`) takes them along with the rest of the document's followers since
  0.7.0-alpha.19 (see [Moving an adopted channel](#channels-since-060-alpha1)).
- The walk is bounded per call (250 movements, 500 reads, 2.5 s of module time); its `next`
  names the rooms left and where the walk stood (`walk`), and `alignRooms` goes on from there.
  Up to 0.7.0-alpha.20 the parts and images of the archive kept the placement of their own in the
  first room of their whole when `file` with `from` or `releaseFromChannel` took the archive out
  of it (the kernel ends only the placement through the whole).

### `finishUnpack`

`{id, outcome, contentHash, tool?, toolVersion?, total?, notes?, note?, md?, next?}` →
`{id, parts, bytes, partsDeleted?, partsKept?, referenced?}`, `{id, partsDeleted, partsMore, referenced?}`,
`{id, more, next, counted, partsDeleted?, referenced?}` or `{id, done}` (`referenced`: parts of
earlier content left in place for live references, see
[Live references and deletes](#live-references-and-deletes-since-070-alpha16))

Closes the unpacking with `ok` (every file is a part) or `empty` (no files; refused with parts of
the current content, `dms.unpack_outcome`). `failed` and `skipped` are refused
(`dms.unpack_outcome`, with the hint to report the attempt to the kernel). Checked as `addParts`
(points 2 to 4). `md`, the table of contents, only with `ok` (`dms.unpack_payload`); no `data:`
URI; `mdplain` is refused as a parameter. `notes`: at most 100 `{code, path?, id?, count?}` (`count` an integer of 0 or more); `note`, the
deprecated free text of earlier versions, becomes one note whose code is `archive.encrypted` or
`archive.limit` when the text starts with that reason, else `legacy.note`; the text is not kept
(since 0.7.0-alpha.2; 0.7.0-alpha.1 took the text up to the first `:` or `;` as the code).

First the parts and loose parts of earlier content go (frozen ones stay, `partsKept`), at most 50
per call (`partsMore: true`: the same call again). Since 0.7.0-alpha.11 they are found by a query
on `archiveId` and `archiveSha256` (`not(archiveSha256 = <sha>)`, and `archiveSha256.empty()`,
both `not(_frozen = true)`, a page of 50) and only they are read; the walk of
`plan_delete_listed` checks each as before (bound by `container`, or a loose part by
`containerOf` and `looseOf`). Then the parts of the current content are counted, 2 pages of 500
per call (`COUNT_PAGES_PER_CALL`; 4 pages up to 0.7.0-alpha.27, which took up to 14 s per call
under load, 10 pages up to 0.7.0-alpha.25, which took 6 to 10 s per call on a slow host): with more left the call answers `more: true` and `next`
(`{sha256, after, parts, bytes, recursive?, limited?, deleted?}`, the count so far), writes
nothing but deletions of earlier parts, and the same call with that `next` goes on; a repeat with
the same `next` counts the same pages again. Every call looks for parts of earlier content first
(hits that give no deletion are paged past, at most 20 pages), and `empty` is checked by a query
of the parts of the current content, so a `next` handed in at the start skips neither. Up to 0.7.0-alpha.10 the deletion read
every part of the archive one by one (about 1,500 parts took the 10 s of a call) and the count
stopped at 10,000 parts (`count.partial`). The last call, as the carrier, in one order:
`dms:UnpackLog` written (attached, or replaced) with `sha256`, `tool` (`unknown` when none is
named), `toolVersion`, `at`, `partCount` and `byteCount` (the parts of the current content and the
sizes of their contents, counted by the module), `total`, `notes` and, since 0.7.0-alpha.25,
`unpackKept` (the ids of the parts of earlier content this call leaves in place: an open task on
them or their image, a live reference, not proven free of references, frozen parts inside; at most
200) and `unpackKeptMore: true` when there are more or not all of them were read (each `null` when
not set); `md`; `dms:UnpackPending` detached. The hook `checkArchives` reads `unpackKept` instead
of asking the kernel about references. A part `addParts` kept beside its replacement is still a
part of earlier content at the last call and is looked at and recorded there. To the notes the module adds `{code: "archive.recursive", path}` for each part of the
current content whose content is that of the archive or of an archive above it (since
0.7.0-alpha.3; within the 100 notes), and, since 0.7.0-alpha.7, for each part that carries a log
with `archive.recursive` (a circle of archives), and `{code: "archive.nesting_limit", path}` for
each part that carries a log with that note.

**Large archives end in calls of their own** (since 0.7.0-alpha.26). When the count is through
and the archive has more than 500 parts of the current content (`CLOSE_APART`), the call that
ended the count writes only its deletions of earlier parts (since 0.7.0-alpha.28), looks for
the frozen parts that stay (one query) and answers `more: true` with `next` `{sha256, counted:
true, parts, bytes, recursive?, limited?, deleted?, kept?}`. The same call with that `next`
counts nothing: it writes the log, `md` (whose text hook `onText` derives `mdplain` in the same
order) and deletions of earlier parts it still finds in one order but leaves `dms:UnpackPending`
in place, and answers `more: true` with `next` `{sha256, close: true, parts, bytes, at, deleted?,
kept?}` (`counted` the parts). Up to 0.7.0-alpha.27 the call that ended the count wrote the log
itself; at 10,000 parts (with an `md` of 10,000 lines) it took 12.4 s under load and failed with
`module.timeout`. Exception: a call that ends the count without finding a new part (the page
before was full and the kernel still answered `next`, this page is empty) writes the log itself
and answers the `close`, so that an answer whose `counted` did not grow always shows progress.
A `next` carries exactly one of `after`, `counted: true` and `close: true` (else `dms.bad_params`);
a `next` with `counted` and at most 500 `parts` is refused too, since the call that ends the count
answers it only for more than 500. `counted` in the answer is the number of parts counted so far; inside
`next` it is a flag. `next` is opaque to the drone and goes back unchanged.
The same call with the `next` of `close` only detaches the work type: it reads the
archive (with the checks above) and writes the detach, nothing else, and answers `{id, parts,
bytes, partsDeleted?, partsKept?}` from `next`. The kernel's checks after the detach grow with
the parts of the archive; the last call leaves them its whole 10 s. The close is bound to the log
of its run: `next` carries the log's time as `at`, and the archive must carry a log of its current
content whose `partCount`, `byteCount` and `at` equal `parts`, `bytes` and `at` of `next` (the times compared as instants);
otherwise (another run's log, a log of other content, none) the call is `dms.bad_params`. A
repeat of a call with the same `next` (after a lost answer) gives an equivalent answer, not
always the same: its `partsDeleted` may count only what the repeat deleted, and a repeat of the
call that wrote the log writes the log again with a new `at` (the close is bound to the newest
log, so its `next` is the one to send); a repeat of the closing call after it went through meets the closed archive
(`dms.unpack_closed`). Between the two calls the archive carries `dms:UnpackPending` and a log of
its current content: the close is still due. Host calls per call, for
any number of parts: counting calls 2 query pages of 500 plus the search for earlier parts (2
queries of 50 when there are none), the one that ends the count one more query (frozen parts
kept) and an order only for deletions; the call that writes the log no count query, the search
for earlier parts and one order; the closing call no query, one order. An archive of 10,000
parts takes 12 calls: 10 counting calls, the log, the close. When the last page of the count is
full and the kernel still answers a `next`, the call after it finds no new part and writes the
log itself (see above), so the number of calls stays the same.

### `finishEInvoice` (since 0.7.0-alpha.15, first form)

`{id, outcome, contentHash, tool?, toolVersion?, notes?}` → `{id, outcome}` or
`{id, done: "no_content"}`

Closes the reading of an e-invoice at a document that carries `dms:EInvoicePending`, for a drone
on the seat `einvoiceProcessor` of the channel's room or with `dms:readsEInvoices` assigned at a
room above the document (list `einvoice`). `outcome` is `found`, `none` or `failed` (an invoice
that cannot be read; a failed attempt goes to the kernel, `POST /v1/objects/{id}/fail` with
`type: "dms:EInvoicePending"`). `notes` as in `finishUnpack`. Checked in this order: the
parameters (`dms.bad_params`); the document read as the caller (`object.not_found`); while it
carries the work type, `write` on `dms:EInvoicePending` (`rights.denied`); without content
`done: "no_content"` (the work type detached unless a failure stands); the work type attached
(`dms.einvoice_closed`, 409, final, also for a repeat after a lost answer); no open failure (`dms.failure_open`); `contentHash` the
current content and the content the work names (`dms.content_changed`). Then, as the carrier, in
one order: `dms:EInvoiceLog` written (attached or replaced) with `einvoiceSha256`, `einvoiceOutcome`
(the parameter `outcome`), `einvoiceAt`, `einvoiceTool` (`unknown` when none is named),
`einvoiceToolVersion` and `einvoiceNotes`, and `dms:EInvoicePending`
detached. The data the drone read is not stored by `dms`: the drone writes it into another
module's type with its own rights there.

The content hook attaches the work to a document that is not frozen, with content of the media
type `application/xml`, `text/xml` or `application/pdf`, in a channel whose `einvoiceDetection` is
`true`: one the document links at `channel`, or one whose `channelRoom` the document lies in (read
as the carrier: the document's rooms and the channels at their end `channel`). New content moves
the work to its hash or, with the switch off or another media type, detaches it; a log of the
current content stops it; the same bytes written again change nothing. Turning the switch on or
off changes no document. The hook `guardChannel` lets only a channel admin (`create@dms:Channel`
at the module room) at a channel whose room `dms` made, the owning module's carrier at an adopted
channel, and the module's carriers change `einvoiceDetection` (`dms.channel_managed`); a create of
a channel needs `create@dms:Channel` anyway. See the drone contract, section 10.

### Hook `guardDocument` on `delete` (since 0.7.0-alpha.15)

Before a document (also of a subtype) is deleted, in the deleter's identity: the module's own rule
for deleting a document, which holds whatever the kernel's rule is. A standalone document is
deleted with `delete@dms:Document` on it (clerks, the carrier `system`) or by the module's
carriers; a right on a type attached to it later (a facet, a work or failure type, such as those
the preparation responsible resolves) does not delete it. An object of another module's subtype of
`dms:Document` (read as the carrier `facets`: it carries no explicit `dms:Document`) is deleted by
a caller with `delete` on one of its explicit types outside `dms` and the task part (since
0.7.0-alpha.32 not a `base:` type); which of them counts is that module's and the kernel's rule
(for comparison: the kernel's rule for 0.13.0-beta.1 is that deleting or freezing a whole object
needs the right on `*` or on a type the object has carried since its creation, facets and failure
types not counting (an interim rule until profiles without types)). An object the carrier cannot
read is left to the kernel (since 0.7.0-alpha.32 not when it is deleted with a whole, where the
kernel's right on the whole object, `may(id, "delete")`, decides). Anyone else gets
`rights.denied` (status 404 in the module's error, its status for a missing right). An error of a
rights question fails the delete. Decision of this version, to be confirmed.

### Scanners (since 0.7.0-alpha.3)

A scanner is a channel of kind `scanner`, created with `createChannel` like any
other channel (below). The former operations `createScanSource` and
`deleteScanSource` are gone; `deleteChannel` deletes a scan source of an
earlier version as the channel it is. The type `dms:ScanSource` and the
reference `dms:Document.source` stay declared, deprecated and only read: frozen
documents of a scan source stored before 0.6.0 carry only `source`, which
points to their channel (the same object), and a scan source frozen before
0.6.0 never became a channel. No operation creates a scan source or sets
`source` any more; both go in a later version. See
[ADR 0022](../decisions/0022-scan-sources-become-channels.md) for the order of
the change and the deprecated profiles `dms:sourceReader` and
`dms:sourceAdmin`.

### Channels (since 0.6.0-alpha.1)

The operations of channels are described with their parameters, answers and
errors in the client contract
([../clients/contract.md](../clients/contract.md#33-channels)):

- `createChannel` `{name, kind, parent?, location?, description?}` → `{id, room}`:
  in the caller's identity, with its own room named like it directly below the
  module room `dms`. The steps, all in the one order of the call: the carrier
  `rooms` creates the room below `dms` and links its parent; the caller creates
  the channel directly in that room; the carrier `system` links the channel to
  its room (`channelRoom`). The link is a datum of the channel and reads the
  room, so neither the caller (who need not read rooms) nor `rooms` (which has
  no right on channels) could set it. A caller without the right to create
  channels there gets `rights.denied`, and the room is taken back with
  everything else. `parent` may be left out; given, it must be the id of the
  module room (`dms.bad_parent`, 422 otherwise): rights act downwards, so the
  readers of a channel above another would read the documents of the one
  below. `kind` is any kind but `mailbox` (another module's facet type),
  `scanner` included since 0.7.0-alpha.3. `readers` is refused: a channel admin
  links the readers afterwards. A `location` with credentials (`user@host`,
  `scheme://user:password@host`) is refused: credentials belong to the
  importer's configuration.
- `setChannelState` `{channel, state}` → `{channel, state, previous}`, written in
  the caller's identity (the right to write the channel).
- `reportChannel` `{channel, ok | error, imported?, ingester?, rejected?}` →
  `{channel, state, errorRun}`, written by the carrier with the version read,
  so that two reports at once lose no count. Since 0.7.0-alpha.1 the state is
  never changed by a report: an `error` attaches `dms:ChannelFault` (`run` 1)
  or counts it on (`code`, `text`, `lastAt`, `reportedBy` of the last error,
  `since` of the first), `ok` takes it off; `errorRun` in the answer is its
  `run` (0 without a fault). `rejected` merges into `dms:RejectedCases`
  (attached at the first item), which stays until a person clears it.
- `resolveChannel` `{channel}` → `{channel, resolved, task?}` (since
  0.7.0-alpha.1): for a caller who may write the channel (as
  `setChannelState`; `dms.bad_channel` for a channel the caller cannot read,
  `rights.denied` for a reader without the right to write). The carrier takes
  `dms:ChannelFault` off with the version read, and the task with it;
  `resolved` says whether there was a fault. Refused items stay.
- `myChannels` `{kind?}` → `{items, truncated?}`, `mayIngest` `{channel}` → `{ok}`.
- `adoptChannel` `{id, kind, name, room, ingestTypes?, ingestRooms?, at?, clean?, left?}` →
  `{id, room, adopted}`. First, before any parameter: the caller is a module
  carrier (its account is a `base:AgentAccount` with `base:Registered`, read by
  the carrier of `dms`, which reads both parts) and may write the object's
  types outside `dms` (`write@ns:Type` for each; a plain `write` would ask for
  `dms:Channel` too once the object is a channel, and a repeat would fail), else
  `rights.denied`; an object with no type outside `dms` is refused alike. Then:
  no type of `dms` at the object, `room` a room the object lies in and no other
  channel's (another `dms:Channel` at `channelRoom`; objects of other types at
  the room's end `channel` do not count). The carrier `facets` attaches
  `dms:Channel` and the carrier `system` links `channelRoom` (since
  0.7.0-alpha.9; the kernel since 0.13.0-alpha.2 lets only a reader of an
  object change its types, and `system` reads no type of another module, so
  its own attach failed with `object.not_found`). "Lies in" counts a room listed in
  the caller's view or the carrier's (each lists only rooms it may read, and
  the carrier sees no object without a type of `dms`); when neither lists it,
  `facets` attaches first, `system` reads the object again and fails the call if
  the room is not among its rooms (since 0.6.0-alpha.3). A task part
  (`tasks:Task`) at the object is no type of an owner: it does not count
  as a type outside `dms`.
- **Channels `dms` made are never adopted** (since 0.7.0-alpha.5). An object
  that is a channel already and whose room lies directly under the module
  room (a channel of `createChannel`) is refused with `dms.bad_params`
  (`param` `id`) on every path, before anything is written: also when another
  module's carrier attached a type of its own to it, which would otherwise let
  that module rewrite `ingestTypes` and `ingestRooms` and so decide who
  delivers into the channel. A room the carrier cannot read fails the call with
  the kernel's error. Adoption never links such a room (the rules of the room
  refuse the root room, the rooms of `dms` and the rooms `dms` made), so no
  legitimate adopter meets this refusal.
- **Tasks** (since 0.6.0-alpha.3; by the fault since 0.7.0-alpha.1). At a
  channel whose room `dms` made, the task of `dms:intakeResponsible` is
  attached once the fault counts three errors in a row and the channel is
  `active`, its subject kept current with each report, and detached with the
  fault (`reportChannel` with `ok`, `import`, `resolveChannel`), each in an
  order of the carrier's own after the write. `setChannelState` to `paused` or
  `retired` takes the task off and leaves the fault; `active` again brings the
  task back while the fault stands. Adopted channels get no task of `dms`.
- `import` takes `channel` (the former alias `source` is refused since
  0.7.0-alpha.3): a channel whose `ingestTypes` lack
  `dms:Document` is `dms.bad_channel`; the right to deliver is checked before
  the state; the carrier holds the channel (`hold`, since 0.7.0-alpha.1; before,
  it set `lastImportAt`) and links `dms:Document.channel`. Since 0.7.0-alpha.6
  it reads the channel's room again after the hold (the kernel holds the
  channel until the order ends) and uses that room; a room changed in between
  is checked again as before (the right to deliver, the state). Since 0.7.0-alpha.1
  an import that stores its document (every import that comes through,
  duplicates included) takes the channel's fault off afterwards, in an order of
  the carrier's own from a fresh read of the channel bound to its version (the
  hold keeps the channel until the call ends), and its task after it.
- **No times at the channel** (since 0.7.0-alpha.1). `lastImportAt` and
  `lastSeenAt` are no longer declared; `reportChannel` writes no time (it still
  checks `imported`), and a success at a channel without a fault writes
  nothing. The last delivery is the newest document at the end `arrivals`
  (column `arrived` of the view `channels`).
- **Fields of earlier versions** (since 0.7.0-alpha.1). A channel that still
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
  on a paused or retired channel. Deleting the object needs `delete` on `*` in its rooms, or else `delete` on every type it carries, so a module that holds `delete` only on its own types cannot delete it either while a fault or refused items are attached.
- The hook `guardChannel` (phase `before`, on `create` and `update` of
  `dms:Channel` and on `link` and `unlink` at its end `channelRoom`) refuses
  writers other than the module's carriers (`system`, `rooms` and, since
  0.7.0-alpha.9, `facets`; also for `guardDocument`) that change `kind`, `ingestTypes`
  or `ingestRooms` of an existing channel (a repeat of the current value
  passes), give a new one ingest lists, any other type (since 0.7.0-alpha.3 also
  `dms:ScanSource`, which no one creates any more) or the kind `mailbox`, attach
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
  The kernel runs the create hooks of the attached type only (and those of its
  supertypes): attaching another module's facet type to an existing channel
  runs no hook of `dms:Channel`, so the guard cannot refuse it. Such a type
  gives that module no hold on a channel `dms` made: `adoptChannel`,
  `releaseFromChannel` and `returnToChannel` refuse it, and `deleteChannel`
  names the type (`dms.channel_foreign_type`).
- The ends of `dms:Channel` are `channelRoom` and `channelReaders`. The kernel
  names a link hook's end by its bare name and refuses a hook whose end
  several references of one object share (`path.ambiguous`); a scan source,
  carried by the same object, has ends `room` and `readers`, and another
  module's facet type may have them too. `channelReaders` has no hook: since
  0.8.0 the kernel derives it from the seat `recipients` of the channel's room
  (up to 0.7 it named who was meant to read, and the right came from an
  assignment of `dms:channelReader`), and seating readers is what
  `channelAdmin` is for. Only `channelRoom` makes a
  room a channel's room (for `file`, `import`, `adoptChannel` and the
  upgrade); a scan source's `room` and `readers` are only read and decide
  nothing.
- The lifecycle hook `upgradeChannels` (on `activate` and `upgrade`, in
  sections of 100) attaches `dms:Channel` to every scan source and copies its
  name (the id if empty), location, description, last import, room (linked
  at `channelRoom`, not when that room belongs to another channel); since 0.8.0
  its former list `readers` is seated at the seat `recipients` of the room in the
  phase `kinds` (up to 0.7 linked at `channelReaders`). Frozen scan sources are
  left: the kernel lists them as unmet requirements (`requiresUnmet`). The
  hook counts them as `channels.frozen` in its report, which kernel
  0.13.0-beta.7 (feature `hook-report` in `GET /v1/version`) shows in the sync report; the list
  `frozenIds` stays in the hook's state and is shown to no one. A refusal
  names the scan source in `params.id`. It stays while a tenant may come from a
  version before 0.6.0, where scan sources were no channels yet; on a tenant
  upgraded since, every scan source is a channel already and the hook writes
  nothing.

### Readers, filing rule and `deleteChannel` (since 0.6.0-alpha.2)

- **Readers as holders of a seat** (since 0.8.0; up to 0.7 the hook `keepReaders` made an
  assignment of `dms:channelReader` at the channel's room for every account or group linked at
  `channelReaders`, as the carrier `readers`). A channel's readers are the holders of the seat
  `recipients` (up to 0.8.0-alpha.4 `readers`) of its room (kind `dms:channel`, profile `dms:readsChannel`, `fill: "operation"`):
  only the module seats them, through `setChannelReaders` (as `system`, after its checks; see
  "Since 0.8.0" above); `fill` governs seating only, so an administrator who may grant
  memberships at the room unseats, and a holder may leave on its own. The kernel derives `channelReaders` from the seat's holders (`@seat`,
  read only; a write is the kernel's `attribute.derived`), so there is no link hook on it and no
  assignment the module keeps: the kernel gives the seat group the profile at the room, and a
  holder reads through its membership. A reader is a holder once; seating it again writes
  nothing.
- **The readers of earlier versions** (lifecycle hook `upgradeChannels`, since 0.8.0): see
  "Since 0.8.0" above. The update keeps exactly who reads: every holder of a converted assignment
  (`dms:channelReader` by the module or by hand, `dms:sourceReader` by the module) at the room of
  a channel the module made holds the seat afterwards, and that assignment ends only after its
  holder holds the seat; links and former lists without such an assignment are not seated.
- **Guards** (`guardChannel`, phase `before`): links of `dms:Document.channel` and (since
  0.7.0-alpha.4) `dms:Channel.channelReleased`, at both its ends, and (since 0.7.0-alpha.30) the
  deprecated `dms:Document.source` only by the module's carriers; a delete of a channel the
  module made (decided by its room alone: directly under the module room, or of the kind
  `dms:channel`) only by the module's carriers (`deleteChannel`, which deletes its room with it: deleted on
  its own, the room would stay behind with its seats held). A caller who can neither read nor
  write the object nor create such objects where it lies is left to the kernel's own answer,
  except (since 0.7.0-alpha.32) on the delete of a channel deleted with a whole (`deletedWith`
  set, on kernels that run the delete hooks of parts): the kernel checks the rights on the whole
  only and runs the hook also for a part the caller cannot read, so a channel the module made is
  refused for every caller but the module's carriers (`dms.channel_managed`), an adopted one
  passes only for a caller with `may(id, "delete")`, the kernel's right to delete the whole
  object as a delete by name asks it (`*` or a type it has carried since its creation, no block;
  `false` for an object the caller cannot see; so the module that owns an adopted channel), and
  a channel the carrier does not find (hidden) or a hook without the part's `id` is refused
  (`rights.denied`); another failed read is returned. Deleted by name, a channel the carrier does
  not find is the kernel's, any other failed read refuses. `channelReaders` has no guard any more
  (since 0.8.0): it is derived, and the kernel refuses every write of it.
  Since 0.7.0-alpha.30 the carriers' links at ends that take one target are checked too: a link
  at `channel`, `source` or `releasedFrom` of a document, at `channelRoom` of a channel, or to a
  room that is another channel's room is refused (`dms.channel_managed`, "holds one already")
  while the end holds a target, read as the carrier with the order so far (the kernel counts the
  targets of an end only at the end of an order). An end the view names as ambiguous counts as
  taken. Everyone else is refused these links anyway, with the same answer whether the end is
  taken or not.
- **Delete of a document** (`guardDocument`, `delete`, since 0.7.0-alpha.32):
  by name as before, except that a `base:` type attached to another module's
  subtype (a folder) does not count as one of its own types; deleted with a
  whole (`deletedWith`), the module's carriers pass and anyone else needs
  `may(id, "delete")` (the kernel's right on the whole object; a hidden part
  gives `false` for a caller who does not see it, while one who sees hidden
  objects, such as a tenant administrator with `*`, deletes it along with the
  normal right, as by name), a hook without the part's `id` refuses. Only a
  hidden channel is refused for everyone (the module's carriers do not find
  it). Known limit:
  `dms:Image`, the records, binders, channel faults, refused items and the
  deprecated scan source have no delete hook; hung under a foreign whole they
  go with the rights on the whole.
- **Parts** (`guardDocument`, phase `before`, since 0.7.0-alpha.31): the kernel deletes a whole
  with its parts without their delete hooks, so a part is guarded when it is linked. A link at
  `container` of a document or `document` of an image passes for a part new in the order (an
  explicit `link` whose holder `from` is a local name, not an id; any link the kernel makes for a
  new object, whose `op` is the `create` of `sameWholeAs` or of a clone, on kernels that fire link
  hooks for those; if a later kernel names the new side in a parameter `new`, as announced, the
  value `"id"`) and for the module's carriers; anyone else
  gets `dms.document_managed` (409). The kernel checked before the hook that the caller reads the
  objects the operation names. Unlinks are left to the kernel. An `attach` of `dms:Document` (or a
  subtype; the create hook of `dms:Document`, whose `op` is the `attach`) or of `dms:Image` or a
  subtype (the `attach` hook of `dms:Image`, which also runs for any attach to an image: the
  object is read to tell) passes for an object that carries that type already (read as `facets`;
  in `types`, or in `parts` for an object created as a subtype), an object of the order, the module's carriers and another module's carrier for a type
  of its own namespace; anyone else gets `dms.document_managed` (409). The module's own links of
  parts (`addParts`, `render`) create the part in the same order and run as carriers. A type that
  only brings `dms:Document` along (no subtype) runs neither hook at the attach; the link guard
  covers it.
- **A reader deleted** (since 0.7.0-alpha.20; since 0.8.0 through the seat): an account or
  group deleted leaves the seat (the kernel ends its membership in the seat group in the same
  order and writes `channelReaders` again). Up to 0.7 `channelReaders` and the scan source's
  `readers` were weak references whose links the kernel ended with the reader, together with the
  reader's assignments.
- **The lifecycle hook `upgradeChannels`** seats the readers of earlier versions (since 0.8.0):
  see the hook in "Channels" above and in "Since 0.8.0".
- **Placement rule `documentsAtChannel`** (`module.ts`, `placements`):
  `dms:Document` on `channel`, `place` at `channel.channelRoom`, `leave` `@dms`,
  `fallback` `@dms`. Applied by the kernel as the carrier `system`, which has
  `place` and `remove` on documents everywhere, but not on other modules' types:
  documents with such a type are never linked to a channel (`import` refuses
  `types`, the step `channels` leaves them). `channelRoom` becomes a room end of
  the kernel: only the module's code links it.
- **Foreign facet types.** `guardChannel` lets another module's carrier create a
  new object of a type of its own namespace together with `dms:Channel` (plain
  attributes only: `name`, `kind`, `state`, `description`, `location`);
  `adoptChannel` then links the room of a channel that has
  none, or moves the link to the object's new room (`rehomed: true`). The rooms
  of the object are read as `system`. **`state` is required** in that create,
  as `name` and `kind` are (`dms:Channel` declares all three as required; the
  kernel refuses a create without them): give `"state": "active"` for a channel
  that takes documents at once, or `paused`.
- **Moving an adopted channel** (since 0.7.0-alpha.6). With another room,
  `adoptChannel` also ends the own placements its documents have in the old
  room (an `import` creates each document in the channel's room, a placement
  of its own besides the filing rule's): for each document at `arrivals` with a
  placement of origin `own` in the old room, the carrier places it in the new
  room first (unless it has an own placement there already; the filing rule's
  placement in the new room comes only at the end of the order), then removes
  it from the old room. Frozen documents too (`place` and `remove` stay free at
  a frozen object). Placements of the filing rule and of a whole, placements
  in other rooms and documents released from the channel (no longer at
  `arrivals`) are not touched. An own placement in the old room is ended
  whoever made it, as long as the move is under way: a clerk's `file` into the
  old room during the move included. What is left is described below.

  **The call that moves the channel only relinks it** (since 0.7.0-alpha.19).
  After the check below it writes the old room into `formerRooms`, unlinks the
  old room and links the new one, and moves no document and no follower: the
  kernel moves every document by the filing rule, and the parts with their
  wholes, within that order and outside the module's clock. The answer is
  `{id, room, adopted: false, rehomed: true, moved: 0, skipped: [],
  skippedCount: 0, more: true, next}` with `at: 0`, `clean: false` and `left:
  false` in `next`; the calls with `next` (a repeat with the new room) end the
  own placements and take the followers along. Up to 0.7.0-alpha.18 the first
  page was moved in the same call.

  **The followers come along** (since 0.7.0-alpha.19). `addParts` and `render`
  create parts and images in the first room of their whole, the channel's
  room, so besides the placement through the whole they have one of their
  own there. In the same order as each document, each of its parts and
  images at every level with a placement of its own in a room of
  `formerRooms` is placed in the channel's new room (where it has no own
  placement there yet) and then removed from the old rooms: it keeps one
  placement of its own, as before the move, so that unlinking it from its
  whole later (`container`) still leaves it a room. The module's loose images
  and parts at the document or at any of its parts (also the loose parts below
  the fourth level) are placed in the rooms the document will lie in where they
  do not lie yet, then taken out of the old rooms. The rooms the document will
  lie in are its rooms without the rooms of `formerRooms` where it lies only by
  a placement of its own or of the filing rule, plus the channel's room. A
  placement names no rule, so a rule placement counts as the filing rule's only
  in the room the filing rule places in as the documents are read: the old room
  in the call that moves the channel, the channel's room in later calls and in
  `upgradeStock`; a rule placement in a room of `formerRooms` there is another
  module's rule, and that room stays one of the document's rooms.
  Placements of other origins, other rooms and objects at the loose ends that
  the module did not create are not touched; an object reached twice is moved
  once. This also holds for a document whose own placement left the old room
  earlier: its followers still there are taken out, and it counts as `moved`.
  A document that is a part, or has a type of another module, is not walked
  (its whole, or its module, moves it): the followers of another module's
  document stay where they are.

  **Budget of a call.** One call spends at most 500 reads (the page of
  `arrivals`, the documents, their types, the followers' views, pages of their
  ends and the types of each follower that moves), 250 movements and 2.5
  seconds of module time (where the host has a clock), checked before each
  document and each follower. The kernel's deadline of 10 s for the call
  covers its own work on the order too: each movement, and for the move of a
  whole the placements of all its parts. Measured on kernel 0.13.0-beta.1
  with a budget of 4 s and 500 movements, steady calls took 4.0 to 4.1 s in
  all; 2.5 s and 250 movements leave the kernel about 7.5 s. Once spent, the movements planned so far go in the call's order,
  and `next` goes on where the call stopped: `at` at that document and, when
  the call stopped within its followers, `walk` (`{id, frames}`), where the
  walk stood, so the next call does not read the followers done again. Every
  call gets at least one document or follower through; size alone never
  leaves a document. A document counts in `moved` once, in the call that ends
  its walk. A `walk` is checked before it is taken up: each frame must still
  be the object before the position of the frame above it (a loose one still the
  module's loose object of its node), and the position of the top frame must lie
  within its end; a `walk` that no longer leads from the document at `at`
  (documents or followers shifted meanwhile) starts that document's walk again,
  and one that is not of the form the module hands out is refused
  (`dms.bad_params`, `param` `walk`). Positions are positions in the kernel's
  ends: a follower deleted or unlinked between two calls shifts them, so a
  resumed walk may pass a follower over; the closing pass (one that finds
  nothing to move, from 0) walks every document from the start and takes it
  along. A pass that went on over a `walk` never counts as a pass of a single
  page.

  **The check before the move** is bounded the same way (since
  0.7.0-alpha.19): the call that moves the channel first reads the types of
  every document at `arrivals` (`dms.channel_foreign_documents`), one read per
  page and per document. When the budget is spent before the check gets
  through, nothing moves yet: the answer is `{id, room, adopted: false,
  rehomed: false, more: true, next}`, and `next` carries `checked`, the
  position (a multiple of 100) up to which the documents were checked; the call
  with `next` goes on checking from there and then moves the channel. A check
  that gets through only by spending the budget leaves the relink to the next
  call as well (`next` with `checked` at the end), so the relink starts on a
  fresh clock. A
  `checked` of another form is refused (`dms.bad_params`, `param` `checked`);
  it is read only by the call that moves the channel. A document that takes a
  type of another module after its page was checked is not refused: the move
  leaves it (`skipped`, the channel keeps `formerRooms`).

  **The kernel's share is beyond the module's control.** The relink, and in a
  later call the move of a document's own placement, makes the kernel place
  every part of the document with its whole within the call's order. The
  module cannot time or split that work. Measured on kernel 0.13.0-beta.1, the
  call that moved a channel together with an archive of 300 parts took 6.4 s
  and one with an archive of 1000 parts 9.7 to 11.1 s, with a module budget of
  4 s spent in the same call (up to then). For archives of several thousand
  parts the call that moves the channel, or the call that moves that
  document, can still come near the deadline (`module.timeout`): the kernel
  then rolls the whole order back, nothing is lost, and repeating the same
  call (with the same parameters, under less load) is safe, as every call is
  idempotent. An archive of that size is better split before the channel
  moves.

  **Left as it is:** a part, a document with a type of another module, a
  document the carrier cannot read, a view without `placements`, and (since
  0.7.0-alpha.19) a document with a follower that carries a type of another
  module, whose types the carrier `facets` cannot read, that has no
  `placements`, that the carrier `system` does not read although it is there,
  or that lies more than 32 levels deep: `skipped` names at most 50 of them,
  `skippedCount` counts them all. Such a follower can also be met after earlier
  calls took part of the document's followers along: those stay in the new
  room, the rest and the document stay as they are, and the channel keeps the
  old room. A follower listed but gone (deleted since its whole was read) is
  passed over. A part at `arrivals` that its
  whole's walk took along in the same call is not counted. Before
  0.7.0-alpha.19 parts and images kept their placement in the old room,
  `formerRooms` was emptied anyway, and each moved document with loose objects
  was named in `align` for the caller to align (`alignRooms`); the answer no
  longer has `align`. Parts left in an old room by a move of an earlier
  version whose `formerRooms` is already empty are not found.

  The answer of a repeat adds `moved` (the count),
  `skipped` and `skippedCount`. One page of 100 documents goes in the call, in
  the call's one order: a page fails as a whole when one of its documents cannot
  be placed or removed (a lock someone holds, an online office's lease), and the
  caller repeats the call. With more to do, the answer has `more: true` and
  `next`, the parameters of the next call (the same with `at`, the position in
  `arrivals`, `clean`, whether the pass found nothing to move so far, and
  `left`, since 0.7.0-alpha.17, whether it left a document so far):
  `adoptChannel` with the new room and `next` goes on (`{id, room, adopted:
  false, moved, skipped, skippedCount, more?, next?}`). Pass `next`
  unchanged (since 0.7.0-alpha.19 it may carry `walk`, see the budget above). Meanwhile the channel keeps the old room in `formerRooms` (managed:
  only the module's carriers write it, `dms.channel_managed` otherwise).
  **Passes.** The calls go over `arrivals` in passes from position 0 to a page
  shorter than 100 (also an empty one, when `at` lies beyond the end).
  Documents deleted or released between two calls shift the positions, so a
  pass over several calls can pass a document over: `formerRooms` is emptied
  only after a pass that found nothing to move, or a pass of a single page
  (read and moved in one call). After any other pass that moved something,
  `next` starts another pass at 0 (`clean: true`). `at` must be a position the
  module could hand out: a whole number below 4294967196 (`dms.bad_params`
  otherwise; up to 0.7.0-alpha.18 also a multiple of 100); an `at` without
  `clean` counts as a pass that moved something, so a far `at` only starts a new
  pass and never ends the move.

  **A document left keeps the rooms** (since 0.7.0-alpha.17): a pass that left
  a document (`skipped`) keeps the rooms in `formerRooms` also once the move is
  done, so its own placement there stays known; the last answer says so with
  `left: true` (no `more`). A repeat of `adoptChannel` with the channel's room
  tries again, and the steps of `upgradeStock` treat it as before (`skipped`,
  the channel stays open). A `left` that is not true or false is refused
  (`dms.bad_params`); an `at` other than 0 without `left` counts as a pass that
  left one, and every new pass from 0 starts with `left: false`.

  **At most 10 unfinished moves.** The rooms of
  moves not through yet are never dropped: a move of a channel that keeps 10
  rooms in `formerRooms` is refused with `dms.moves_pending` (409) before
  anything is written; repeat `adoptChannel` with the channel's current room
  until the earlier moves are through, or run `upgradeStock`. A document that
  stays for good (a part, a document with a type of another module, one the
  module cannot read) holds the rooms until it is released from the channel
  (`releaseFromChannel`), its own placement in the old room is removed, or its
  module removes its type. The error names such documents (by their own
  placements only: one held only by its followers is not named): `params.documents`,
  the first 10 the caller may read, `params.count`, how many the caller may
  read, `params.moreHidden` when others are among them, `params.countTruncated`
  when the channel has more than 1000 documents (only those are read). A repeat of
  `adoptChannel` with the channel's room always goes on with the rooms in
  `formerRooms`. Both the move and a repeat hold the channel (`hold`, as
  `import` does) before they read `arrivals`, so no import adds a document
  while a page is read and moved. What a caller leaves is caught up by the steps
  `movedDocuments` and `movedChannels` of `upgradeStock`, which page by
  document id through a named filter.
- **`deleteChannel`** `{id}` → `{id, room}` (up to 0.7 also `readers`; since 0.7.0-alpha.16 refused with
  `dms.referenced`, 409, `params.count` and `params.moreHidden?`, when live references point at
  the channel or its room; since 0.7.0-alpha.20 a document that concerns the channel is no such
  reference: `concerns` is weak and the kernel ends the link silently, while a task that concerns
  the channel still refuses it;
  see [Live references and deletes](#live-references-and-deletes-since-070-alpha16)),
  as the carrier `system`: the caller reads the channel (`object.not_found`
  otherwise), may write it and holds `create@dms:Channel` at the module room
  (`rights.denied`); a channel with a room `dms` made, also a scan source of an
  earlier version (since 0.7.0-alpha.3; before, `deleteScanSource`), whose
  own `room` is taken when it has no `channelRoom` and the room names it and no
  other channel (an adopted channel or one without a room: `dms.bad_params`); not frozen
  (`object.frozen`), without documents at `imports` or `arrivals`
  (`dms.source_in_use`, `documents`), without a task part that is not the
  module's (`dms.foreign_task`, since 0.6.0-alpha.3; the module's own task goes
  with the channel, since 0.7.0-alpha.14 detached in the same order right before
  the delete), without a type of another module (since 0.7.0-alpha.5,
  `dms.channel_foreign_type`, 409, naming `type`: another module's carrier
  attached it to the channel; the kernel asks `delete` on every explicit type
  both to delete an object and to detach a type, and the module's carrier holds
  it on no type of another module, so `dms` can neither detach nor delete it.
  A tenant administrator, or the module that owns the type, detaches it; then
  `deleteChannel` again. The type is found in the caller's view or the
  carrier's, else in the kernel's refusal of the order). One order: unlink every reader (the hook
  revokes), delete the channel, delete its room. `keeper` deletes channels (and
  the deprecated scan source on the same object) everywhere and rooms in `dms`;
  `channelAdmin` does not delete either directly.

### `file`

`{id, room, from?}` → `{id, rooms, placed?, removed?, followers?, more?, next?, skipped?}`

Since 0.7.0-alpha.21 `file` with `from` takes the parts and images of the document out of `from`
as well (`followers`, and `next` for `alignRooms`; see
[Parts and images follow their document](#parts-and-images-follow-their-document-since-070-alpha21)).

Places the document `id` in one more room (`room`), or, with `from`, moves it
from `from` to `room`. `rooms` lists the document's rooms afterwards. A
document with `channel` stays in its channel's room whatever `file` or the
kernel's `move` does (placement rule `documentsAtChannel`): they only add a
room, and the channel's readers keep reading it; only a module that adopted
the channel takes a document out, with `releaseFromChannel`. Checked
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
   (`dms.foreign_type`: its module moves it; the types are read as the carrier
   `facets`, which reads every type, since `system` sees only its own). Since
   0.7.0-alpha.17 an attached task (`tasks:Task` with its marks `tasks:Open` and
   `tasks:Escalation`) does not count: the task moves with the document, and
   where it can be seen follows the document's rooms; no right of the caller on
   tasks is asked. And as `room` or `from` the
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
   them there, and nothing more is asked. **Otherwise** the write right on the
   module's own type is asked per loose object (`write@dms:Image` at an image,
   `write@dms:Document` at a part; since 0.7.0-alpha.18 not on the whole object:
   any other type attached to the loose object, such as a task or a work type of
   the module, is left out of the check, and loose objects follow their whole
   without the check for another module's type, as in `alignRooms`), for at
   most 500 of them (`dms.too_many_loose`, 409, above;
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

**Invited agents and readers (kernel 0.13.0-alpha.2 and later; up to 0.7).** Since 0.8.0
readers are seated through `setChannelReaders`, which an agent a person invited cannot use (see
"Since 0.8.0"), and `releaseChannel` ends no reader's assignment; `deleteChannel` still ends the reader
assignments the update kept at the channel's room (holders it could not seat), so in that case an
order an agent a person invited started can still be refused as below. Up to 0.7:
an order an agent a person invited started may not end assignments, nor any hook or
carrier it reaches. Unlinking a reader of a channel (the hook `keepReaders`
then ended the reader's assignment), `deleteChannel` of a channel with readers
and `releaseChannel` of a channel with readers therefore fail in such an order
as a whole with 404 `grant.reserved` (`params.reason: "delegated"`); an agent's
own unlink by REST answers 404 `rights.denied` with the same reason. Nothing
is written. The module cannot tell beforehand: the kernel offers module code no
way to see that the caller acts for a person. Linking a new reader makes an
assignment and fails the same way. A person, or an account acting on its own
rights, does these steps.

### `releaseFromChannel` and `returnToChannel` (since 0.7.0-alpha.4)

`releaseFromChannel` `{id, room}` → `{id, channel, room, placed?, removed?, followers?, more?, next?, skipped?}`

`returnToChannel` `{id, channel, from}` → `{id, channel, placed?, removed?, followers?, more?, next?, skipped?}`

Since 0.7.0-alpha.21 both take the parts and images of the document out of the rooms it leaves
(see [Parts and images follow their document](#parts-and-images-follow-their-document-since-070-alpha21));
what does not fit in the call goes on with `alignRooms` and `next`.

A module that adopted a channel (`adoptChannel`) takes a document that
arrived through it out of the channel into a room of its choice, for example a
confidential room, and can put it back. Neither the module nor its users can
do this with `file`: the links `channel` and `channelReleased` belong to the
module's carriers (hook `guardChannel`), and `file` refuses a channel's room
as `from`.

**Who calls.** Only the carrier of another module: the caller's account is a
`base:AgentAccount` with `base:Registered` whose key is `<module>:<carrier>`,
the module not `dms` (recognised as in `adoptChannel`), and the channel carries
an explicit type of that module's namespace, counted as `adoptChannel` counts
the owner's types: explicit types outside `dms` only, not the implied ones of
supertypes, never the task part `tasks:Task`, which names no owner, and here
also no type the view marks `implied` (read
as the caller, who reads its own types, and as the carrier of `dms`). The
channel must also be adopted: its room is not one `dms` made below the module
room. A type of another module attached to a channel made by `createChannel`
does not make that module the channel's owner. Everyone
else, also a person with every right, gets `rights.denied` (404) before
anything is written; for `returnToChannel` also at a channel of another
module. **The operations are meant for module code, not for REST:** a call
over `POST /v1/modules/dms/ops/...` with the token of a person or an agent
always answers `rights.denied`. The module calls them from its own operation
(declared with `impersonates: ["system"]`) on a handle of its carrier, in the
same order:

```rust
// in the operation of the module `demo`, which adopted the channel
let system = conn.impersonate("system")?;
let answer = system.call(
    "dms:releaseFromChannel",
    &json!({ "id": document, "room": confidential_room }).to_string(),
)?;
// later, to put it back:
system.call(
    "dms:returnToChannel",
    &json!({ "id": document, "channel": channel, "from": confidential_room }).to_string(),
)?;
```

**Rights the caller's carrier needs.** The caller places the document in
`room` and removes it from `from` in its own identity (below), and the kernel
(0.13.0-beta.3 and later) asks `place` in `room` and `remove` in `from` on
`*` or on **one type the document has carried since its creation**: give the
carrier's profile `place` and `remove` at the rooms it uses on `dms:Document`
(or on every type, `*`). Types attached later go along without a right of
their own: an attached task (`tasks:Task` and its marks; since 0.7.0-alpha.17
such a document is no longer refused), the attached records of versions
before 0.5 (`dms:Rendition`, `dms:UnpackAttempt`), the module's facets
(`dms:UnpackPending`, `dms:UnpackLog`, `dms:EInvoicePending`,
`dms:EInvoiceLog`) and the failure types the kernel attaches
(`dms:UnpackPendingFailure`, `dms:EInvoicePendingFailure`). A right only on
such a type moves no document. Images and parts follow their whole. The module's own
carrier `system` holds `place` and `remove` on every type (profile `keeper`,
since 0.7.0-alpha.17). A document with a type of another module other than a
task is refused before anything moves (`dms.foreign_type`); the module reads
the document's types as its carrier `facets`, which reads every type. With the loose parts of a document the
caller also needs the right to write each one taken along, unless it is a clerk
in one of the document's rooms (as in `file`). On newer kernels a target room
the caller cannot read answers `room.unknown` before `rights.denied`.
Both operations write the channel (its reference `channelReleased`), so a call
while an import into the same channel runs may wait or end in the kernel's
retryable answer (`lock.held`); repeat the call then.

`releaseFromChannel`, checked in this order:

1. The caller is such a carrier (above).
2. The caller and the module's carrier read the document (the kernel's
   `object.not_found` otherwise, as in `file`); it is a `dms:Document`
   (`dms.not_a_document`).
3. The document is linked to a channel (`dms.not_in_channel`, 409, with `id`;
   also for a second call after the document has left), and that channel
   carries a type of the caller's module (`rights.denied`).
4. The document is not frozen (`dms.frozen_in_channel`, 409, with `id`): a
   frozen document takes no link or unlink of `channel` (the kernel's
   `object.frozen`). Release a document before it is frozen. Then the
   channel's room must be readable (`dms.bad_channel`).
5. `room` is a room (`dms.bad_params`), not the room of a channel or scan
   source and neither `dms-nobody` nor `dms-work` (`dms.reserved_room`).
6. The document is no part of an archive (`dms.part_follows_whole`) and
   carries no type of another module (`dms.foreign_type`), as in `file`.
7. When the document lies in the channel's room, the kernel's view names why
   (`placements`); a view without them is refused (`dms.no_placements`, 409),
   as the module cannot tell whether a placement of its own is to be removed.
8. Loose parts come along as in `file` (step 5 there), planned for the rooms
   the document will have (its rooms, minus the channel's room, plus `room`).
   Loose images exist only at frozen documents, which are not released.

Then, in the call's one order: the **caller** places the document in `room`
(a document that lies in `room` already is not placed); the carrier `system`
takes the document out of the channel's room (only a placement of its own
there: the filing rule's placement ends with the link, and removing it would
answer `placement.owned`) and, since 0.7.0-alpha.6, out of the rooms of a move
of the channel under way (`formerRooms`, where the document has a placement of
its own, not `room`), ends `channel`, links the channel to the document
at `dms:Channel.channelReleased` (the document's end `releasedFrom`) and
aligns the loose parts. The channel holds this link, not the document: the
channel is never frozen, so a released document that is frozen later neither
blocks the link nor the channel's delete, and a channel holds any number of
released documents (a document is released from at most one). The kernel's `may`
answers no question about `place`, so the right cannot be asked beforehand: a
caller without `place` in `room` gets the kernel's `rights.denied`
(`params.art: "place"`) and the whole call is taken back. The profile
`dms:clerk` is not needed.

`returnToChannel`, checked in this order:

1. The caller is such a carrier.
2. The document as in step 2 above; it is linked to no channel
   (`dms.in_channel`, 409, with `id` and `channel`).
3. `channel` carries a type of the caller's module (`rights.denied`), checked
   before anything about the document's past is told.
4. The document is not frozen (`dms.frozen_in_channel`) and was released from
   `channel`: its end `releasedFrom` names it (`dms.not_released`, 409, with
   `id`, and the channel it was released from as `channel` when the caller may
   read that one). A document returns only to the channel it was released
   from, and is released at most once before it is returned: while released it
   has no channel to be released from. A channel deleted meanwhile ends the
   link with it; a later return then answers `dms.not_released`.
5. `channel` has a room (`dms.bad_channel`) and is not retired
   (`dms.channel_retired`, 409); a paused channel takes the document back,
   returning is no delivery.
6. `from` is a room, not a channel's or a reserved one (as `room` above), and
   the document lies in it (`dms.bad_params`).
7. Part, foreign type and loose parts as above, for the rooms the document
   will have (its rooms, minus `from`, plus the channel's room).

Then, in the call's one order: the carrier `system` places the document in the
channel's room (unless it lies there already), ends the channel's link to it
at `channelReleased`, links
`channel` and aligns the loose parts; then the **caller** takes the document
out of `from` (the kernel checks `remove` there; `rights.denied` with
`params.art: "remove"` otherwise, and the whole call is taken back). The
placement in the channel's room comes first, so `from` is never the
document's last room. A returned document then lies in the channel's room
twice over, by a placement of its own and by the filing rule's, as a document
`import` stored there.

**What changes for the channel.** A released document is no longer at the
channel's end `arrivals` but at `channelReleased`: it no longer counts for the
channel's last delivery (its newest document), no longer blocks `deleteChannel`
(`dms.source_in_use` counts `imports` and `arrivals`; also when it is frozen,
as the channel holds the link, which ends with the channel), and the channel's
readers no longer read it, as it has left the channel's room. A returned
document counts again for all three. The answers name `placed`, `removed`,
`skipped`, `more` and `next` as `file` does, only at a document with loose
parts of its own; align the rest with `alignRooms` and `next`.

### `releaseChannel` (since 0.7.0-alpha.8)

`releaseChannel` `{id, dryRun?}` → `{id, released, rejectedCases, readers, releasedDocuments, more?, next?, task?}`

A module that adopted a channel (`adoptChannel`) gives it up again, for
example before it deletes its object: everything of `dms` on the object goes,
the object, its own types and its room stay. Without it the module could
neither detach `dms:Channel` (the parts `dms:ChannelFault` and
`dms:RejectedCases` require it, and the module's carrier holds no right on
them) nor delete the object (the kernel asks `delete` on every explicit type,
and the module's carrier holds it on no type of `dms`).

**Who calls.** As for `releaseFromChannel`: only the carrier of another
module, from its own operation on a handle of its carrier (declared with
`impersonates: ["system"]`), at a channel that carries an explicit, not
implied type of that module's namespace and whose room is not one `dms` made.
In addition the caller reads the object and may write each of its types
outside `dms`, as `adoptChannel` asks. Everyone else, also at a channel made by
`createChannel` with the caller's type attached, at an object the caller
cannot read and at an unknown id, gets the same `rights.denied` (404) before
anything is written. A channel made by `dms` goes with `deleteChannel`; so
does a scan source of an earlier version (`dms:ScanSource` on the object:
`dms.bad_params`, `param` `id`).

**Giving the object up.** A module whose facet type is its only type on the
object (a mailbox that carries `mail:Mailbox` and `dms:Channel`) calls
`releaseChannel` and then deletes the object, in the same operation: once
`dms` is off the object, deleting it needs only `delete` on the module's own
type, and the kernel checks `@requires` at the end of the order, so the facet
type never stands without its host. Call `releaseChannel` **first**: a
facet type detached before it takes the module's namespace off the object,
and when it was the module's only type there `releaseChannel` answers
`rights.denied` (the channel then carries no type of the caller's module). A
module that keeps the object detaches its facet type after `releaseChannel`,
in the same call (the object needs another type of its own: the last type
cannot be detached; the carrier needs `delete` on the facet type); otherwise
the kernel refuses the whole order (`integrity.violated`,
`type.precondition`).

```rust
// in the operation of the module `demo` that deletes its object
let system = conn.impersonate("system")?;
let preview = system.call("dms:releaseChannel", &json!({ "id": object, "dryRun": true }).to_string())?;
// ... after the person confirmed (and the channel was paused):
loop {
    let answer: Value = serde_json::from_str(&system.call("dms:releaseChannel", &json!({ "id": object }).to_string())?)?;
    if answer["more"] != true { break; }
    // a channel with more than 100 readers and released documents: one more call, in a new
    // operation call when the order's time runs short (the links ended so far stay ended)
}
system.order(&json!([{ "op": "delete", "id": object }]))?;
```

Checked in this order, after the caller:

1. An object without `dms:Channel` (released already, or never a channel)
   answers `{id, released: false, rejectedCases: 0, readers: 0,
   releasedDocuments: 0}` and writes nothing: a repeat is harmless. The
   carrier of `dms` no longer sees such an object, so the module cannot tell a
   released channel from an object that never was one. The same answer comes
   when the channel is gone at the read after the hold (below).
2. The channel is not frozen (`object.frozen`).
3. The channel takes no deliveries any more: its state is `paused` or
   `retired` (`dms.channel_active`, 409, with `id` and `state`; also for
   `failing` of a version up to 0.6.0-alpha.5). Pause it first with
   `setChannelState`.
4. No document is linked to the channel at `channel` (its end `arrivals`, read
   as the carrier of `dms` and as the caller, so documents of the caller's own
   types count too): `dms.source_in_use` (409, `documents`). These documents
   lie in the channel's room by the filing rule `documentsAtChannel`, which
   stops with the channel; the kernel then takes the rule's placements back and
   puts a document whose last placement that was into the rule's fallback, the
   module room `dms`. Take them out first with `releaseFromChannel` (into a
   room of the module) or delete them. A clerk's `file` does not help: the
   link `channel` belongs to the module's carriers. A frozen document takes no
   unlink of `channel` and is not released, so a channel with frozen documents
   stays a channel.
5. The module's task part (`dms:intakeResponsible`) can be taken off: one with
   a `parent`, subtasks or a `recurrence`, which the rules of `tasks` refuse to
   detach, refuses the call as in `deleteChannel` (`dms.foreign_task`, 409).

Steps 2 to 5 are read after the carrier holds the channel, as `import` holds
it, from the channel read again then (its state and room included).

The documents released from the channel (`channelReleased`) do not refuse the
call: they lie in rooms of their own and only lose the way back
(`returnToChannel` then answers `dms.not_released`), as when a channel is
deleted.

**What is written**, as the carrier `system`, bound to the version read:

- Up to 0.7 first the links to the readers (the hook `keepReaders` ended the
  assignments the module made, at the room that was still linked; since 0.8.0
  the readers are the seat's and stay with the room), then the links to the
  released documents, at most 100 together per call. A call that leaves links
  ends only these and answers `released: false`, `more: true` and `next` (the
  parameters of the next call, `{id}`), with the readers and released
  documents it unlinked counted in `readers` and `releasedDocuments`. It
  writes nothing but unlinks, so a repeat, or a call that is lost, is safe;
  each call passes the checks again.
- The last call (the rest of the links fit) also takes off the fault
  (`dms:ChannelFault`, as a successful import ends it) with the module's task
  part, the refused items (`dms:RejectedCases`), the link to the room
  (`channelRoom`) and last `dms:Channel` itself, with every attribute of
  earlier versions, and answers `released: true` with `rejectedCases` (the
  refused items that went), `readers`, `releasedDocuments` (of this call) and
  `task`: `detached` when the module's task came off, `denied` when the
  carrier may not take it off (no right to delete `tasks:Task` at the object's
  rooms, or no module `tasks`): it is left on the object, which then carries a
  task of `dms` without the channel. A task part of another role is someone
  else's and stays, without `task` in the answer.

Links the carrier of `dms` cannot see (at an end of `dms:Channel`, from an
object it may not read) are not unlinked: the kernel then refuses the detach
of `dms:Channel`, and with it the whole order (`integrity.violated` with
`reference.type_lost`). There should be none: the carrier reads every
document and every account and group.

**`dryRun: true`** writes nothing (no hold either) and refuses nothing for the
gates of steps 2 to 5. It answers `{id, dryRun: true, released: false, state,
fault, rejectedCases, readers, releasedDocuments, documents, blockedBy}`, with
all readers and released documents counted, not one page: `fault` whether the
channel has an open fault, `documents` the documents linked at `channel`, and
`blockedBy` the error ids a call without `dryRun` would answer
(`object.frozen`, `dms.channel_active`, `dms.source_in_use`,
`dms.foreign_task`), empty when it would go through. The checks of the caller
apply as without `dryRun`. A module's delete dialog shows these counts.

### `alignRooms`

`{id, at?}` or `{ids: [id, …], at?}` → `{placed, removed, more?, next?, skipped?}`;
since 0.7.0-alpha.21 also `{id, at?, from, room?, walk?}` → `{placed, removed, followers?, more?, next?, skipped?}`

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
  The form with `from` (since 0.7.0-alpha.21) takes parts and images out of
  rooms, so it needs a clerk in every room of `from`, or the carrier of the
  module that owns the document's channel (see
  [Parts and images follow their document](#parts-and-images-follow-their-document-since-070-alpha21)),
  or (since 0.7.0-alpha.22) the carrier of the module whose subtype of `dms:Document` the
  document is, in every room (see
  [A module moves its own documents](#a-module-moves-its-own-documents-since-070-alpha22));
  `rights.denied` otherwise, and `dms.part_follows_whole` for a part as `id`.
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
- **A channel the document just left** (since 0.7.0-alpha.5). Later in the
  order of `releaseFromChannel`, the document still lies in the channel's room
  by the filing rule: the kernel ends that placement only at the end of the
  order. A channel's room in which the document's `placements` name origin
  `rule` only, while the document no longer links to that channel, does not
  count; the loose objects leave it. A view without `placements` keeps every
  room.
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
- **The followers of a document that left rooms** (since 0.7.0-alpha.21): with `from` (at most
  16 rooms), `room` and `walk`, as the `next` of `file`, `releaseFromChannel` and
  `returnToChannel` names them, the call goes on with the parts and images that still have a
  placement of their own in a room of `from` the document no longer lies in (see
  [Parts and images follow their document](#parts-and-images-follow-their-document-since-070-alpha21)).
  Without `walk` the loose objects are aligned first and the walk starts at the document; with
  `walk` it goes on where the walk stood. `from`, `room` and `walk` go with `id` only, `room` and
  `walk` with `from` (`dms.bad_params` otherwise). Only readers of the document call it, as
  before: the call only takes followers out of rooms the document no longer lies in.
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

`{id, what}` → `{id, kept, more?, referenced?}` or `{id, done, referenced?}`

Starts rendering (`what: "render"`), unpacking (`what: "unpack"`) or, since
0.7.0-alpha.15, the reading of an e-invoice (`what: "einvoice"`) of the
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
module room) or the role responsible for a record of it, and since 0.7.0-alpha.10
a record of it that the caller reads. Any other caller gets `object.not_found`
for a document it cannot read, as for an unknown id. Everything as the module's carrier, in one order; since
0.6.0-alpha.3 the order also takes off the task of a rendering or unpacking
given up (`detach` of `tasks:Task` at the record, role
`dms:preparationResponsible`):

- `render`: the rendering record is reset (every field of the attempt empty,
  `mdTries = 0`, `hasMd = false`, `mediaType` from the document; also
  `doclingOutcome`, `doclingTries`, `doclingNote` and the backlog mark
  `doclingBacklog`, so the document runs like a new one), `md` and `mdplain`
  are ended, the images are deleted, at a frozen document also its loose
  images. Frozen images are kept and counted in `kept`. Since 0.7.0-alpha.21 an image to delete
  that carries an open task refuses the call with `dms.open_tasks` (409) before anything is
  written (see [Open tasks and deletes](#open-tasks-and-deletes-since-070-alpha21)). A record that a
  version before the loose form marked `imagesPending` is reset like any
  other, so the document is rendered again, now with loose images. A missing record is created (also for a document stored before
  records were objects, which has none); a document whose media type no tool
  family handles (and a mail) is `dms.not_renderable` (409). A document without
  content loses its rendering record and is answered `done: "no_content"`; its
  texts stay.
- `unpack` (since 0.7.0): an archive whose unpacking failed for good
  (`dms:UnpackPendingFailure`) is `dms.failure_open`: resolve it in the
  kernel's failure list (`POST /v1/failures/{id}/dms:UnpackPending/retry`). A
  frozen archive is `dms.archive_frozen`. The parts are deleted, loose parts
  too, at most 50 documents per call, the innermost first; frozen parts are
  kept. Since 0.7.0-alpha.21 a part of the call's batch that carries an open task, or whose image
  does, refuses the call with `dms.open_tasks` (409): nothing of the call is deleted. While deletable parts remain, the answer says `more: true`: call again.
  With the last of them, in one order, `dms:UnpackPending` is attached for the
  current content (back in the filter `unpack`), `dms:UnpackLog` is detached,
  `md` and `mdplain` are ended, and unpacking records and attached state of
  earlier versions are deleted. A document that is no archive (any more) loses
  its work type and records once its leftover parts are gone and keeps its
  texts. A document that is no archive with content and has no unpacking
  state and no parts is `dms.not_an_archive`. The responsible role is
  recognised by `history@dms:UnpackPending` or `history@dms:UnpackLog` on the
  archive (or on an unpacking record of an earlier version).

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

With `what: "einvoice"` (since 0.7.0-alpha.15) the answer is `{id, sha256}`: as the carrier, in
one order, `dms:EInvoicePending` is attached for the current content (or moved there) and the
earlier `dms:EInvoiceLog` detached; nothing is written when the work of the current content stands
already. The channel's switch is not asked. Refused: an open failure (`dms.failure_open`), a frozen
document (`dms.einvoice_frozen`, 409), another media type than `application/xml`, `text/xml` and
`application/pdf` (`dms.not_einvoice_media`, 422); a document without content loses the work type
and is answered `done: "no_content"`. A caller who is no clerk in the document's rooms is
recognised as `dms:preparationResponsible` by `history` on `dms:EInvoicePending` or
`dms:EInvoiceLog`. `dismiss` with `what: "einvoice"` takes the work off when no failure is open
(`dms:EInvoicePending` detached as the carrier, `{id, dismissed: true}`, no log), for work an
agent cannot reach or should not do; with an open failure `dms.not_given_up` (the failure list);
without the work type `dms.einvoice_closed`.

### `dismiss` (since 0.6.0-alpha.4)

`{id, what, note?}` → `{id, dismissed, task?}` or `{id, done}`

Since 0.7.0 an unpacking given up is the kernel's failure of
`dms:UnpackPendingFailure`: `dismiss` with `what: "unpack"` is refused with
`dms.not_given_up` and a hint to the kernel's routes
(`POST /v1/failures/{id}/dms:UnpackPending/discard` or `…/retry`).

Accepts a rendering (`what: "render"`) of the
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

`{after?, skip?}` → `{deleted, kept?, staled?, marksCleared?, relinked?, referenced?, skipped?, fullScan?, next?}`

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

> Since 0.8.0 the steps 5 (`binders`), 7 (`readers`) and 7a (`sourceAssignments`), their named
> filters and the report `deprecatedProfiles` are gone: what is said of them below describes the
> versions up to 0.7. Binders are moved by the kernel's module sync, the readers by the lifecycle
> hook `upgradeChannels` (see "Since 0.8.0" above).

`{next?, retryFailed?, skipMdplain?, skip?, only?, limit?, stepOver?, roomKindLater?}` → `{renderRecords, unpackRecords, missingRecords, mdplain, binders (up to 0.7), channels, readers (up to 0.7), sourceAssignments (up to 0.7), rooms, movedChannels,
frozenSkipped, doclingBacklog, failed, failedIds?, failures, unmarkedIds?, open?, openIds?, unmigratable?,
unmigratableIds?, passes?, steppedOver?, followersLeftIds?, referenced?, more?, next?}` (`referenced` since 0.7.0-alpha.16: what this
call left in place for live references, see
[Live references and deletes](#live-references-and-deletes-since-070-alpha16); a referenced
unpacking record is not brought over and counts as unmigratable; once the reference ends, a
later run brings it over)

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
   or with `unpackState` gets, since 0.7.0, the types of its state when it is
   not frozen (`dms:UnpackLog` for an attempt closed with `ok`, `empty` or
   `skipped`, else `dms:UnpackPending`); a frozen one gets a `dms:UnpackRecord`
   with the fields of the old attempt, as before. `unpackState = waiting` stays `waiting`; `started` with an
   attached attempt gives no state; `started` without one (parts left over
   from earlier content) gives `stale`, which a clerk clears with `retry`.
   `dms:UnpackAttempt` is detached and `unpackState` ended.
3. **Missing records.** Each document with content and without `md` whose
   media type a tool family handles gets its record if it has none, as with
   new content; since 0.7.0 each archive that is not frozen and has no
   unpacking state at all (no record, no `dms:UnpackPending`, no
   `dms:UnpackLog`) gets `dms:UnpackPending` (counted in
   `missingRecords.unpack`). A PDF or image with `md` but without a
   record gets one with `hasMd = true`, `mdNote = "stage unknown"` and
   `doclingBacklog = true`. Other documents with `md` get none; `retry`
   creates one when needed.
4. **`mdplain`.** Each document with `md` gets `mdplain` cut again; it is
   written where it differs or is missing.
5. **Binders** (up to 0.7; since 0.8.0 the kernel's module sync moves the
   binders into the folder part). Each link `concerns` from a document to a
   `dms:Binder` became a link at `dms:Binder.items`; the link `concerns` was
   then ended.
6. **Channels** (since 0.6.0-alpha.1). Each document with `source` and without
   `channel` that is not frozen gets `channel` set to its source. Left with
   `source` only (unmigratable): documents whose channel has no room
   (`channels.withoutRoom`; the filing rule could not place them). A document
   with a type of another module is refused by the kernel (the filing rule's
   carrier may not place it) and marked as a failure (since 0.6.0-alpha.3;
   `channels.foreignTypes` is gone).
7. **Readers** (from 0.6.0-alpha.2 to 0.7; since 0.8.0 the lifecycle hook
   `upgradeChannels` seats the readers, see "Since 0.8.0" above). Each channel with a room `dms` made that
   is not frozen: the readers its scan source kept are linked at
   `channelReaders` and unlinked from `readers` (a move), and for each reader
   without its assignment at the room the link is ended and made again, in one
   order; at a channel known to be adopted (since 0.6.0-alpha.3: no scan
   source and a room not directly under `dms`) every reader left is unlinked
   (`readers.removedAdopted`); a room that cannot be read fails the step for the
   channel; a scan source in a moved room is passed over (`readers.roomMoved`); the module's hook `keepReaders`
   makes the assignments (the carrier `system` reads assignments but grants
   none). Counted in `readers.channels` and, after the order went through,
   `readers.granted`. Since 0.7.0-alpha.3 the readers of a scan source get
   `dms:channelReader` too: a reader that holds only the deprecated
   `dms:sourceReader` counts as missing its assignment, and the hook on the new
   link ends the old one.
7a. **Assignments of the deprecated profiles** (`sourceAssignments`, from
   0.7.0-alpha.3 to 0.7; since 0.8.0 `upgradeChannels` seats the holders of
   `dms:sourceReader` at a channel's room and ends the assignments). Each assignment of `dms:sourceReader` (named filter
   `dms:upgradeSourceAssignments`, on `base:Assignment`) at the room of a
   channel `dms` made that is not frozen: its holder is linked at the channel's
   `channelReaders` (unlinked and linked again when it is named already), and
   the hook `keepReaders` makes the holder's `dms:channelReader` at the room
   (unless it has one) and ends its assignments to `dms:sourceReader` there
   made by the module or by an administrator, as the carrier `readers`. The
   assignment is gone then and drops out of the search: the step is safe to
   run again, and a second run writes nothing. The holder is named as a reader
   of the channel afterwards, which it was in effect. Left and counted, and
   listed in `unmigratable` (with `unmigratableIds`) for an administrator: every
   assignment of `dms:sourceAdmin` (`sourceAssignments.admin`; the module's
   carriers may not hand on the rights of `dms:channelAdmin`, so an
   administrator assigns `dms:channelAdmin` instead and ends the old one), and
   one of `dms:sourceReader` at a room that is no room of a channel `dms` made,
   with the profile's own rooms, at a frozen channel, of a holder that is
   gone, or of another origin (the copy of an invited agent, a rule: only its
   person, a tenant administrator or the kernel may end it, and the hook leaves
   it too) (`sourceAssignments.left`). Counted in `sourceAssignments.assignments`
   and, after the order went through, `sourceAssignments.replaced`. Both
   profiles stay declared. From 0.7.0-alpha.3 to 0.7.0-alpha.11 they had the
   rights of `dms:channelReader` and `dms:channelAdmin` and none on
   `dms:ScanSource`, so that no reader lost access to documents before the
   step ran; since 0.7.0-alpha.12 they have no rights, and the report counts
   what is left of them (step 13); see
   [ADR 0022](../decisions/0022-scan-sources-become-channels.md).
8. **Rooms** (since 0.6.0-alpha.2). Each document of a channel that lies in no
   channel's room and is not frozen is placed into its channel's room; the
   filing rule then holds it there and ends its placement in `dms`. Counted in
   `rooms.placed`; a document whose channel has no room stays and is counted in
   `rooms.withoutRoom`.
8a. **Moved channels** (since 0.7.0-alpha.6, `movedDocuments`). Each document
   of a channel that keeps rooms of an earlier move in `formerRooms` (a move by
   `adoptChannel` whose documents were not through in its calls) loses its own
   placements there as `adoptChannel` ends them: placed in the channel's room
   first where it has no own placement there, then removed; frozen documents
   too. Since 0.7.0-alpha.19 its followers come along in the same order, as in
   `adoptChannel` (parts and images at every level get an own placement in
   the channel's room and lose theirs in the old rooms; loose objects at any
   level are placed in the document's rooms and taken out; also for a document
   whose own placement left earlier), at most 500 reads and 250 movements per
   document, and checked against the time within the followers too: a section
   of this step ends after 2.5 s of module time instead of 4 s, so the kernel's
   work on its orders (the parts of each whole moved) stays within the call's
   deadline.
   What is planned goes; a document whose followers do not get through stays
   open for the next pass, which starts its walk anew (for a document with
   more followers than one walk reaches, repeat `adoptChannel` with the
   channel's room, whose calls go on where they stopped). Before, only its
   loose objects were aligned, up to 50 movements, the rest counted in
   `movedChannels.looseLeft`, which stays 0 now. A part, a document with a
   type of another module, a view without `placements` and a document with a
   follower the module cannot move are left (`movedChannels.skipped`, counted
   in the first pass) and, since 0.7.0-alpha.19, stay open as well (before,
   they counted as unmigratable and step 8b dropped the old rooms). Counted
   in `movedChannels.documents` once its move is through.
8b. **Moved channels done** (`movedChannels`). Each channel with
   `formerRooms` gets it emptied (`movedChannels.channels`), unless step 8a
   left documents open in the same pass: then every channel with
   `formerRooms` keeps it and stays open too, so the old rooms of a document
   left stay known for a later pass, a later run, or `adoptChannel` with the
   channel's room. While a document stays left for good (see "At most 10
   unfinished moves"), its channel, and in that pass every other channel with
   `formerRooms`, keeps the rooms.
   A second run finds nothing. Channels moved before 0.7.0-alpha.6 kept no
   `formerRooms`: their documents' placements in the old room are not found by
   these steps (the kernel's `placements` tell an own placement from `import`
   apart from one a clerk made with `file` in no way).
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
11. **Channel faults** (since 0.7.0-alpha.1, `channelFaults`). Each channel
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
12a. **Archive hashes** (since 0.7.0, between `taskRenderRecords` and `taskUnpackRecords`; up to 0.8.0-alpha.2 between `taskUnpackRecords` and `taskMarks`, so that records 12b to 12d deleted got a task first; `dms:upgradeArchiveHashes`). Each part
   that is not frozen and has no `archiveSha256` gets the hash of its archive's
   current content where the archive's unpacking record tells that the part
   belongs to it (the record's work on the current content, and the part made
   in the record's run, `archiveRun` = `unpackRun`, or the record counts no
   runs); without a record, where the archive's `dms:UnpackLog` is of its
   current content and the part has no run. `archiveRun` is ended, bound to the
   part's version. Other parts are left (`unpackTypes.hashesUnknown`,
   unmigratable): the next unpacking reconciles them as earlier content.
12b. **Open runs** (since 0.7.0, `dms:upgradeOpenRuns`). Unpacking records
   `partial`, `waiting` or `stale` become `dms:UnpackPending` for the archive's
   current content; for `stale` the parts of earlier content are deleted first,
   50 to an order, at most 20 orders (1000 parts) per record in a call; a record with more is
   finished by the next run. The record is deleted in the same order, bound to the
   versions of the record and the archive.
12c. **Unpacking to do** (since 0.7.0, `dms:upgradeUnpackPending`). Records not
   tried yet or `failed`: `dms:UnpackPending`; the record goes. The kernel
   counts attempts anew.
12d. **Unpacking logs** (since 0.7.0, `dms:upgradeUnpackLogs`). Records `ok`,
   `empty` or `skipped`: `dms:UnpackLog` from the record (`tool` or `unknown`,
   `at` from `unpackTriedAt`, `partCount`/`byteCount` from
   `unpackParts`/`unpackBytes`, `total`, the note as a note's code, `skipped`
   and `dismissed` as notes; since 0.7.0-alpha.2 the free-text note gives the
   code `archive.encrypted` or `archive.limit` when its leading word is one of
   these earlier reasons, else `legacy.note`, and its text is not kept); a record on other content than the current gives
   `dms:UnpackPending` instead. The record goes.
   In 12b to 12d a record whose document is gone, has no content or is no
   archive is deleted; a record of a frozen document stays, only read
   (`unpackTypes.frozen`, unmigratable). **Pause the unpacking drones**
   (`paused` at their drone configuration) before the run: these steps delete
   records a drone of an earlier version may hold a lock on. Pausing stops new
   work only: a lock taken before (also by an attempt that was aborted) holds
   its record until it expires, and the step lists the record as open
   (`open`, `openIds`); a run after the expiry brings it over.
13. **Report** (`report`). Counts the final failure marks (below) for the last
   answer. It only reads, in a call of its own: a call that handled objects
   ends before it (`next` names the step `report`), so that a slow report
   never takes the last section's work back with it. It reads at most 1000
   marks per call and goes on with `more`, carrying the count in `next`. Then
   (from 0.7.0-alpha.12 to 0.7) it counted the assignments left of the deprecated
   profiles `dms:sourceReader` and `dms:sourceAdmin` (named filter
   `dms:upgradeSourceAssignments`, read as the carrier `system`), within the
   same 1000 objects read per call, carrying the position and the counts in
   `next` (`deprecated`). It writes nothing. A run with `retryFailed` begins
   with a step `clearFailures` before step 1.

**Work is found by a search.** Each step queries a named filter of the
module's catalog that finds what is not brought over yet; an object brought
over drops out of it:

| Step | Named filter | Finds |
|---|---|---|
| 1 | `dms:upgradeRendition` | documents with an attached `dms:Rendition` (`mdStage.exists()`), a frozen one only while it has no rendering record (`renderRecord.exists()`) |
| 2 | `dms:upgradeUnpackAttempt`, `dms:upgradeUnpackState` | documents with an attached `dms:UnpackAttempt` (`unpackOutcome.exists()`) or with `unpackState`, a frozen one only while it has no unpacking record |
| 3 | `dms:upgradeMissingRecord` | since 0.8.0-alpha.2 every document with content (`_content.exists()`), the page with views (no read per document; since 0.8.0-alpha.3 without references, which the kernel read at every end of every document of the page); the step decides per document from the view whether it may lack the rendering record its media type needs (with `md`: only PDFs and images) or is an archive without an unpacking state, asks for the records of those documents of the page by `documentId` in a few queries (`documentId in (...)`, 200 documents each), and looks at the end `renderRecord` or `unpackRecord` only of a document still without one (up to 0.8.0-alpha.2: the ends from the page's references, then two queries per document). Up to 0.8.0-alpha.1 the filter itself said so (an OR of record ends, media types, `_texts` and `_freezable`); the kernel read every document of the type to find the few that match, longer than a call may take on large stocks. Pages of up to 500 documents, bounded by the time budget; nothing here is unmigratable. Each run reads every document with content once here |
| 4 | `dms:upgradeMdplain` | documents with `md` (`_texts.md.exists()`): whether `mdplain` differs is no filter, so this step compares |
| 5 (up to 0.7) | `dms:upgradeBinder` | binders still linked by `concerns` (`documents.exists()`) |
| 6 | `dms:upgradeChannel` | documents with `source`, without `channel`, not frozen |
| 7 (up to 0.7) | `dms:upgradeReaders` | channels with a room, not frozen: whether a reader or an assignment is missing is no filter, so this step compares |
| 7a (up to 0.7) | `dms:upgradeSourceAssignments` | assignments (`base:Assignment`) of `dms:sourceReader` or `dms:sourceAdmin` |
| 8 | `dms:upgradeRoom` | documents with `channel` that lie in no channel's room (`not(_room.channel.exists())`), not frozen |
| 9 | `dms:upgradeInputRender`, `dms:upgradeInputUnpack` | records without `inputSha256` |
| 10 | `dms:upgradeContentHash` | documents with `contentHash`, not frozen |
| 11 | `dms:upgradeChannelFaults` | channels with `state = 'failing'` or a fault field of an earlier version |
| 12 | `dms:upgradeTaskChannels`, `dms:upgradeTaskRenderRecords`, `dms:upgradeTaskUnpackRecords`, `dms:upgradeTaskMarks` | channels with a room and a fault of three errors or more, or still `failing` (the step passes over adopted channels and those not `active`), records given up, final marks; they stay in the search while open, and a pass ends when nothing is written |

A query may follow reference ends only through a named filter alone, so
these are named filters, not expressions of the operation. Frozen
binders and documents left at a binder because they are frozen are still
found and counted; nothing is written for them.

**Options.** `skip` leaves steps out of the run, in every pass; `only` runs
steps alone (after `clearFailures` with `retryFailed`) and ends with the usual
report. Each takes a step name or a non-empty list of them, also the groups
`inputSha256`, `tasks` and `unpackRecords`, not `clearFailures` or `report`
(since 0.8.0-alpha.2; before, `only` took `"mdplain"` alone). `skipMdplain:
true` is `skip: "mdplain"`. Anything else is `dms.bad_params`, and so is a
step in both. Both are carried in `next` (`skipMdplain` for `mdplain`, `skip`
for the others, `only` as a name or a list); given together with `next` they
are added to it, and where the run then leaves out the step `next` stands at,
it goes on at the start of the next step it takes (a paused run switched to
`skipMdplain` goes on at the step `channels`; switched to `only: "mdplain"`, a
`next` before that step starts it from the beginning). `only` given with
`next` must name only steps at or after the step of `next` (`dms.bad_params`
with the steps behind in `params.behind`: they would be left out unseen). The steps left out are
dropped from the steps of the pass and from those that left objects open, so
no later pass runs them, and a pass left without steps goes to the report. A
mark still to write goes along. A `next` of 0.5.2 is taken.

**Steps that need others.** A run takes a step only together with the steps it
needs, whether `skip` and `only` are given or carried in `next`
(`dms.bad_params` with `params.step` and `params.needs`):

| Step | Needs | Why |
|---|---|---|
| `movedChannels` | `movedDocuments` | it empties `formerRooms`, which `movedDocuments` reads to bring documents out of the old rooms |
| `contentHash` | `inputSha256` | it removes the deprecated `contentHash`, which `inputSha256` reads as the content earlier work was on |
| `archiveHashes` | `inputSha256` | it reads the content an unpacking record's work is on from the record's `inputSha256`, which `inputSha256` fills |
| `openRuns`, `unpackPending`, `unpackLogs` | `archiveHashes` | they delete the unpacking records `archiveHashes` reads |

A `next` written by hand cannot be told from one the module wrote, so the
steps before its position are not checked; leave steps out with `skip`, which
is checked.

**`limit` and `stepOver`.** `limit` (1 to 50) caps the objects of the call it
is given with, in any step (also `mdplain` and `missingRecords`); it is not
carried in `next`. `stepOver: true`, only with `next`, passes the first object
of the step after the position over (named in `steppedOver`, reported as
unmigratable; in `movedDocuments` as open, so that `movedChannels` keeps the
old rooms of its channel) and does nothing else: the answer has `more: true`
and the `next` after the object, so a call that steps over cannot end on the
following object and step over the same one again. It is for a call the
kernel ended with `module.timeout` on that object, which the module cannot
note itself because the kernel takes back such a call; `limit: 1` finds the
object (the call that times out started from the `next` to step over with).
The walk takes every step with a search, also `catchUpChannels` (no named
filter: every scan source) and `catchUpReaders` (the reader assignments, searched
as the carrier `readers`); `steppedOver` is `null` for an object the caller
cannot read (a reader assignment), so that the answer is not taken for a walk
that used its time.
`stepOver` is `dms.bad_params` at `clearFailures` and `report` (no search), with
a failure mark still to write in `next` (call once without it), before the
object a failed call stops at (`until`), and when no step after the position
has an object; at the end of a step it walks on to the first object of the
steps the pass runs after it, and once that walk used 3 s it answers the
position reached without `steppedOver` (call `stepOver` again with that
`next`). A query of a step that itself exceeds the limit
is avoided with `skip` of that step.

**Orders.** The steps `channels` and `rooms` queue the link or placement of
each document and write them in orders of 25 documents, fewer once the parts
and images moved along reach 100, and the rest before the call ends or the
next step searches; each channel is read once per call (a read that fails is
the failure of the document in hand and is not kept). A refusal is the failure
of the document whose operation the kernel names (`op_index`; without it, the
first queued), handled as a failed write of that document alone.

**Time.** A call ends after 4 s (in the steps that page on with the time and in
`missingRecords`: since 0.8.0-alpha.3 the writes get 3 s counted from when their
pages arrived, less when the pages were slow (`min(3 s, (8 s - read time) / 2)`,
at least 0.5 s, so that the kernel keeps time within its 10 s for the filing
rule and the transaction hooks after the module returns), and 6.5 s in all,
pages included; the first page of another step is read only within 3 s of the
call's start, a further page of the same step only when the last one, as long
again, would not take the call past 6.5 s; `channels` and `rooms` start at most
500 movements per call (a document and each part and image moved along; a
document that would pass it waits for the next call), and `channels` links at
most 75 documents in a call whose search took 2 s or more; up to 0.8.0-alpha.2 3 s from the start, so a search
that took 3 s on a large stock left a call a handful of documents; where the
host has a clock) once it has
handled an object or read a page, also when the pages found nothing to do; the
time is checked before each object, so also between the orders of `channels`
and `rooms`, and the report reads its marks on in the next call once the time
is up. The steps `channels`, `inputSha256`, `contentHash` and `archiveHashes` read pages of
500 (of 50 up to 0.8.0-alpha.2: on a large stock a page costs about as much as a page of 50)
and go on until the time is used, up to 500 objects per call, the next call right after the
last object handled; `missingRecords`
reads pages of 500 and, since 0.8.0-alpha.3, gets through every document of a
page that writes nothing whatever the time (a mail, a document with its record),
so that a call whose page took its time still moves on by a page; the time
check applies to the documents that write. The steps `channels` and `rooms`
read each document, and the walk each follower, with the reference ends they
look at only (`get-with`, since 0.8.0-alpha.3; a mail has many more), and the
module room once per call. The questions about live references are budgeted per call
(16): an unpacking record of `openRuns`, `unpackPending` or `unpackLogs` the
budget no longer reaches ends the call before it and comes first in the next
one, instead of counting as referenced. The kernel moves a document's parts
and images along when `rooms` places it or `channels` links it (the filing
rule places it), outside the module's clock: they are counted from the view's
ends `parts` and `images` (at most 100 each), and where the view cuts one,
from the archive's `dms:UnpackLog` (`partCount`) or, for a stock of an earlier
version, its unpacking record (`unpackTreeParts`, `unpackParts`). A document
with more than 100 is moved in a call of its own, one with more than 250 is
left (`channels.tooManyParts`, `rooms.tooManyParts`, unmigratable);
`adoptChannel` or `file` moves it. Each part and image keeps the placement of
its own it was created with in the module room when the document leaves it, so
the same order ends those (as `alignRooms` with `from`: a placement of its own
in the channel's room first, then the remove; loose objects are placed in the
channel's room and leave the module room), at most 510 movements per
document (a place and a remove for each of 250 followers); a document whose
followers do not get through in a
call of its own is left as well. Followers the module cannot move (a type of
another module, types it cannot read) stay and are counted in
`channels.followersLeft` and `rooms.followersLeft`, the first 50 named in
`followersLeftIds` (those the caller reads).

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
"missingRecords": {"render", "unpack", "stageUnknown"}, "unpackTypes": {"hashesSet",
"hashesUnknown", "records", "pending", "logs", "partsDeleted", "deleted", "frozen"}, "mdplain": {"checked",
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
`unmigratable` and `unmigratableIds` what cannot be brought over (above),
`passes` the number of passes, and, up to 0.7, `deprecatedProfiles` (since
0.7.0-alpha.12) `{sourceReader, sourceAdmin, ids?}`: the assignments left of
the two deprecated profiles, and the first 50 of them the caller can read (one
it cannot read is counted, not listed). To check
the result, see
[../operator/README.md](../operator/README.md#upgrading-from-04).

**Id lists** (since 0.7.0-alpha.13; 0.7.0-alpha.12 for assignments in
`unmigratableIds`): `failedIds`, `unmarkedIds`, `openIds` and
`unmigratableIds` keep, in every answer, only the ids the caller reads (`get`
as the caller, any type; a failed read lists nothing). The counts stay those
of the steps, which read as the carrier `system`, tenant-wide: an object the
caller cannot read is counted, not listed. Each list is the first ones the
caller reads among the first 50 found; at most 200 ids are read per call for
this, an id in two lists once, and an id beyond them is not listed. An empty
list is left out of the answer.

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

### Hook `onContent`

Runs after new content of a document (also of subtypes), on every way of
writing content, as the module's carrier, in the order that wrote the content.
It writes only what changes, and never a record that exists (since
0.6.0-alpha.5): a renderer or unpacker may hold the lock on it, and the kernel
would refuse the new content with `lock.held`. It writes the document and new
records only. **Archives since 0.7.0-alpha.1:** an unpacker locks the archive
itself, not a record (the work type `dms:UnpackPending` is a part of the
archive), so new content of an archive that is being unpacked is refused by
the kernel with `lock.held` until the unpacking ends or the lock expires; the
writer waits until `params.expires` and repeats. The new content is then
handled as usual: the hook moves the work type to the new hash, and the next
unpacking keeps the parts with the same bytes and replaces the others. Before
0.7.0 new content did not wait for an unpacker.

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
   (whatever its outcome and tries; before 0.7.0-alpha.1 also a `partial`
   unpacking), and by no list on its own fields. Since 0.7.0-alpha.1 an
   archive is not marked for its unpacking: its work type follows the new
   hash at once. A drone still on the earlier content gets
   `dms.content_changed` (an error writes nothing, so the record is not reset
   there). The next `render`, `addParts` or `finishUnpack` with the current
   content reads the record as reset (`catch_up_values`: the docling fields
   and the backlog mark emptied, tries 0, the new hash and media type; before
   0.7.0-alpha.1 `unpackRun` counted up on unpacking records) and writes that reset with its result in its first
   write; then, as the carrier, it deletes the record of a kind the new media
   type no longer has (before 0.7.0-alpha.1 an unpacking record whose archive
   still had parts was set `stale` instead) and empties the mark, once no record of the document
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
   and answers `done: "content_changed"`; before 0.7.0-alpha.1 a stale archive
   inside one that is not finished was reset with `waiting` and answered
   `done: "archive_waiting"` (since then archives carry `dms:UnpackPending`
   and nothing waits).
   Only the module's carriers set or empty `contentPending`: the hook
   `guardDocument` refuses it to anyone else (`dms.document_managed`).
4. **Parts are not deleted in the hook.** They stay readable until the next
   unpacking reconciles them, or until a clerk acts. Since 0.7.0-alpha.1 the
   hook moves `dms:UnpackPending` to the new hash (or attaches it); parts
   carry `archiveSha256`, `addParts` keeps a part with the same path and
   `sha256` and replaces the others it is sent, and `finishUnpack` deletes
   the parts of earlier content left over (see the drone contract, section
   9). An archive with parts whose new content is no archive loses its work
   type; its parts stay until a clerk clears them with `retry`
   (`what: "unpack"`). Before 0.7.0-alpha.1 the record's `unpackRun` counted
   runs, parts carried it as `archiveRun`, and such an archive got an
   unpacking record with `unpackState = stale`.

The hook's answer: `changed`, `replaced`, `records`, and where it applies
`pending` (the mark set), `imagesDeleted`, `imagesKept` (frozen images, which stay), `referenced` (since
0.7.0-alpha.16: images a live reference points at, which stay as well, so that they never stop the
content write), `mediaTypeChanged` and `parts` (`stale` or `reconciledByUnpacking`).

### Hook `checkArchives` (since 0.7.0)

A transaction hook on `dms:Document` (`create`, `content`, `attach`, `detach`, `part`): once at the
end of every order that changed documents, as the carrier `system`, read only. For each changed
document that is an archive with content, not frozen and not deleted:

1. it carries `dms:UnpackPending`, `dms:UnpackPendingFailure` or a `dms:UnpackLog` of its current
   content, else the order is refused with `dms.archive_without_work` (409); an archive of an
   earlier version with its unpacking record, `dms:UnpackAttempt` or `unpackState` passes until
   `upgradeStock` brought it over;
2. without `dms:UnpackPending` it has no part or loose part that is not frozen with an
   `archiveSha256` of other content, else `dms.archive_earlier_parts` (409, `part`), unless the
   unpacking left that part in place on purpose: it is named in `unpackKept` of the log of the
   current content, that log says `unpackKeptMore: true`, or the part or one of its images carries
   an open task. An archive whose log of the current content has the note `discarded` is not
   judged by this rule; parts without `archiveSha256` (from versions before 0.7.0) and parts no
   longer bound to the archive (`container`, or `containerOf` with `looseOf`) are not judged.
   Since 0.7.0-alpha.25 the hook asks the kernel nothing about references (0.7.0-alpha.24 asked
   `blockers` and planned the deletion; inside the hook that question did not find every
   reference): `finishUnpack` records the parts of earlier content it leaves in place (an open
   task, a live reference, not proven free, frozen parts inside) in its log, and the hook reads
   that record. Every other part of earlier content is named, whatever it holds. A log written
   before 0.7.0-alpha.25 has no `unpackKept`: there only the task check applies, and a part held
   only by a reference is named until a `retry` unpacks the archive again. The check looks at the
   first 50 parts of earlier content (5 pages of 10) and reads at most 50 parts and 50 of their
   images one by one (since 0.7.0-alpha.26; the images of a part only as its view lists them, a part whose view
   cuts its images short passes); what lies beyond passes.

**Cost** (since 0.7.0-alpha.26). A document the order created and that only the module's first
carrier wrote in it (the entry's `kinds` has `create`, its `by` names that carrier alone) is not
read: the module's own operations arm what they create (`addParts` stores parts with the
archive's hash, the content hook gives an archive among them its work; an import creates as the
caller and is still read). Up to 0.7.0-alpha.25 the hook read every changed document: at the end of a transaction
that stored 10,000 parts that was 10,000 reads (in pages of 100) and ran out of time; every
`addParts` order read its 50 new parts. Now such an order reads the archive and no part. An
archive judged costs a bounded number of host calls, whatever its parts: one read, at most one
query for the record of an earlier version, at most 5 queries of 10, 50 reads of parts and 50
reads of their images for rule 2, and
one `me()` per call. Any other changed document (written by someone else, or only changed) costs
one read, at most 100 per call as the kernel pages the list. Looser than before: a document the
module's carrier created alone is trusted to carry its work; a clone (written by the cloner as
well) and a document someone else changed in the same order are still judged.

### Hook `onCloned` (since 0.7.0-alpha.16)

After every create of a `dms:Document` (also of a subtype); only a clone is looked at (kernel
0.13.0-beta.1 passes `clonedFrom`, the id of the object's own source, also for a part cloned with
its whole), as the carrier `system`. Any other create passes at once. The kernel takes the content,
the values, the texts, the links the source holds and the parts over, but runs no content, text or
link hook for them; the hook gives each document of the clone, in one order per document:

1. **A file of an archive only with its archive.** The kernel hangs the clone of a part at the whole
   of its source. The kernel gives the clone operation's `ref` (in `op.ref`) only to the object the
   operation names, not to the parts cloned along with it: a document with `container` and
   `op.ref` is a part cloned alone and is refused with `dms.part_clone` (409), whatever values the
   clone gives; clone the archive, or copy the file by downloading and importing it. The source is
   not read. The kernel's `_may.clone` is `true` for a part all the same.
   A loose part cloned alone is a document of its own (`containerOf` and `looseOf` are not taken
   over). Images are `@notClonable`: the kernel leaves them out of a document's clone.
2. **`archiveId`**: set to the clone of the archive at a part cloned with it; a clone in no archive
   loses `archiveId`, `archiveSha256` and `archivePath`.
3. **Records and work** as the hook `onContent` gives them to new content, without looking for
   records (a clone has none): a rendering record with `hasMd = false`, and `md` and `mdplain`
   ended after it (the clone is rendered anew: its images were not cloned); `dms:UnpackPending` for
   an archive (its unpacking keeps the parts that came along, see
   [types.md](types.md#cloning-since-070-alpha16)); `dms:EInvoicePending` in the room of a channel
   whose switch `einvoiceDetection` is on. Work its source gave up is tried again on the clone.
   Nothing is written at the source.

The answer is `{cloned: false}` for a create that is no clone, else `{cloned: true, archiveId?:
"set" | "cleared", content}` with `content` the answer of the content work. What a clone takes over
and leaves out, type by type, and who may clone, is in
[types.md](types.md#cloning-since-070-alpha16). No other hook counts a clone twice: `onContent`,
`onText` and the link hooks (`guardChannel`; up to 0.7 `keepReaders`) do not run for what a clone takes over
on kernel 0.13.0-beta.4.1 (`onText` runs once for the `md` the hook ends); later kernels fire link
hooks for a clone's links, and `guardDocument` passes the links of a clone's parts (their `op` is
the clone's `create`), while `channel` and `source` are not cloned (`@noClone`) and `releasedFrom` is held by the
channel; `guardDocument` passes a clone unless its `types`
give `contentPending`; `checkArchives` judges the clone of an archive at the end of the order, after
this hook attached its work. A clone of a very large archive runs this hook once per part in one
order under the kernel's time budget: measured on kernel 0.13.0-beta.1 at about 45 to 50 ms per part, an archive of up to about 200 parts clones (200 parts in 9.5 s), and from about 300 parts the order fails with `module.timeout` and writes nothing.

### Hook `onCarrierGone` (0.7.0-alpha.16 to 0.7.0-alpha.19)

From 0.7.0-alpha.16 to 0.7.0-alpha.19 an after-delete hook on `base:Carrier` ended the readers'
links of channels and scan sources to a deleted account or group. Since 0.7.0-alpha.20 those
references are weak (see [Weak references](#weak-references-since-070-alpha20)): the kernel ends
them itself (also for a group deleted along with its room), and the hook is gone.

### Hook `onUnpackDetached` (since 0.7.0-alpha.1)

After every detach on a document; only a detach of `dms:UnpackPending` is looked at, as the carrier
`system`. When the work type leaves an archive with content that is not frozen, carries neither
the work type nor its failure any more, and has no `dms:UnpackLog` of its current content, the
unpacking ended without `finishUnpack`: that is the kernel's `discard` of a failure
(`POST /v1/failures/{id}/dms:UnpackPending/discard` detaches the failure type and the work type in
one order), or a detach by someone with the right to. The hook writes `dms:UnpackLog` in the same
order: the current hash, tool `unknown`, the time, the parts and bytes of the current content
counted, the note `discarded` (an earlier log is replaced). The parts of the failed attempt and of
earlier content stay until a clerk's `retry`. `finishUnpack` writes its log before it detaches the
work type, and content that is no archive or none needs no log: the hook writes nothing there.
It counts at most 1,000 parts in its one call (2 pages of 500, `DETACHED_COUNT_PAGES`, the same as
one counting call of `finishUnpack`). Up to 0.7.0-alpha.27 it counted 2,000, up to
0.7.0-alpha.25 5,000. From 1,001 parts on, the log carries the note `count.partial`. An archive that carries
`dms:UnpackPending` and a log of its current content is one whose closing call of `finishUnpack`
is still due (see above); a detach of the work type there writes no log, the log stands.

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
hooks, or beyond the 50, are cleared by `sweepRecords`. Since 0.7.0-alpha.16 a
record or loose object that a live reference points at is not deleted (the
deletion of the document would fail with it): its own link to the deleted
document (`document`, `of`, `containerOf`) is ended instead, and
`sweepRecords` takes it once the reference is gone; a referenced failure mark
stays. Records past the first 20 of a kind and loose objects past the 50 (up to 400 more of
each) are not deleted but let go of the document in the same order (`unlinked`), and
`sweepRecords` deletes them, so that a direct delete of a big archive is not refused for them.
The answer `{deleted, unlinked?, referenced?}` counts what stays and names no ids.
Since 0.7.0-alpha.20 the links `document`, `of` and `containerOf` are weak: the kernel has ended
them by the time the hook runs, so the hook finds its objects by `documentId` and `looseOf` as
before, and ending a link that is gone already writes nothing. A drone's lock on a record now
refuses the delete through the kernel's own ending of the link, in the deleter's order
(`lock.held` without the module's hint; for a caller who cannot read the record it comes in a
short form, where `expires` may be absent: wait with a back-off).

### Links without an operation

The module has no operation and no hook for links; the kernel checks them by
the kind of each end:

- **`source`, `concerns`, `duplicateOf`** are data of the document. Linking
  and unlinking need the right to write the document (reading the target is
  enough there), and the document gets a new version. On a frozen document they
  are fixed. An account that can only read a document cannot tie it to a scan
  source, even with the right to write the source. `source` is deprecated
  since 0.7.0-alpha.3: no operation of the module sets it, nobody should link
  it, and it moves no document (`channel` does). (In 0.4.3 the
  hook `checkSourceLink` checked this for `source`; it is gone.) Since
  0.7.0-alpha.20 `concerns` is weak: deleting the object a document concerns
  ends the link, and the document gets a version (a frozen document keeps it).
- **`items` of a binder** is a datum of the binder. Filing a document into a
  binder is an ordinary `link` at `dms:Binder.items` (`{"op": "link",
  "reference": "dms:Binder.items", "from": "<binder id>", "to": "<document
  id>"}`): it needs the right to write the binder and to read the document, also
  when the document is frozen, and gives the binder a new version, not the
  document.

## Errors

Errors are JSON objects with `error_id`, `description`, `params`, `hint` (the
next step) and `status` (the HTTP status).

| Error id | Status | Meaning |
|---|---|---|
| `dms.bad_params` | 400 | a parameter is missing or malformed; `params.param` names it; also the former parameters `upload` (now `ticket`) and, since 0.7.0-alpha.3, `source` of `import` (now `channel`) |
| `dms.render_ok_without_texts` | 400 | `render`: outcome `ok`, or `poor` with images, without `md` |
| `dms.render_payload_without_ok` | 400 | `render`: texts or images with another outcome than `ok` or `poor`; in docling after an earlier stage, with another outcome than `ok` |
| `dms.md_inline_image` | 400 | `render`, `finishUnpack`: `md` embeds an image as a `data:` URI |
| `dms.no_hash` | 400 | `import`: the core reported no hash for the content |
| `dms.order_result` | 400 | the core did not report a created object, the document's room, or the version of the outermost archive's record |
| `dms.unknown_operation` | 400 | the component has no operation of that name |
| `dms.image_name_taken` | 400 | `render`: two images of the call have the same name (`params.name`) |
| `dms.bad_source` | 404 | no longer answered (`import` answered it for a `source` without a channel up to 0.5; since 0.7.0-alpha.3 `source` is refused with `dms.bad_params`) |
| `dms.failure_open` | 409 | `addParts`, `finishUnpack`, `retry` (`unpack`): the archive's unpacking failed for good (`dms:UnpackPendingFailure`); resolve it in the kernel's failure list |
| `dms.archive_frozen` | 409 | `retry` (`unpack`): a frozen archive is not unpacked again |
| `dms.archive_without_work` | 409 | hook `checkArchives`: an order would leave an archive with content without its unpacking |
| `dms.archive_earlier_parts` | 409 | hook `checkArchives`: an order would leave an archive without `dms:UnpackPending` with a part of earlier content (`part`) that the unpacking did not leave in place on purpose; parts with an open task (on them or their image) pass since 0.7.0-alpha.24, parts recorded in `unpackKept` of the log of the current content (or with `unpackKeptMore`) since 0.7.0-alpha.25 |
| `dms.part_clone` | 409 | hook `onCloned` (since 0.7.0-alpha.16): a file of an archive cloned without its archive (the clone would hang at the same archive as a second part at the same path) |
| `dms.readers_not_released` | 409 | 0.7.0-alpha.16 to 0.7.0-alpha.19, hook `onCarrierGone` (gone since 0.7.0-alpha.20, the readers are weak references): the links of channels or scan sources to a deleted account or group could not be ended; names no ids. Take the account or group off its channels first |
| `dms.no_record` | 404 | `retry` (caller no clerk in the document's rooms), `dismiss`: the document has no record of that kind of work (`params.what`) |
| `dms.no_module_room` | 404 | the module room `dms` is missing in this tenant |
| `rights.denied` | 404 | `render`: the caller may not write the document's record or lacks `derive` on the document; `addParts`, `finishUnpack`: the caller may not write `dms:UnpackPending` at the archive or lacks `derive` on it; `retry`: the caller is no clerk in a room of the document (for a gone document: in the module room); `sweepRecords`: the caller is no clerk in the module room; `file`: the caller is no clerk in `room` or `from`, may not write a document that is not frozen, or may not write a loose image or part of the document (`params.at`); `releaseFromChannel`, `returnToChannel`, `releaseChannel`: the caller is no carrier of another module, the channel carries no type of the caller's module (or `dms` made it; for `releaseChannel` also: the caller cannot read the object or write its types), the caller may not write a loose object taken along, or (the kernel's answer to the caller's own operation, `params.art`) lacks `place` in `room` or `remove` in `from` |
| `dms.duplicate` | 409 | no longer answered since 0.7.0-alpha.1 (`import` stores every duplicate); up to 0.6.0-alpha.5 `import`: the file was already imported from this channel or scan source (`params.existing`, if readable) |
| `dms.duplicate_part` | 409 | `addParts`: the archive has parts for some of the paths already (`params.existing`) |
| `dms.unpack_closed` | 409 | `addParts`, `finishUnpack`: the archive carries no `dms:UnpackPending` (unpacked, or not up for unpacking); to unpack it again a clerk calls `retry` with `what: "unpack"`. Removed in 0.7.0-alpha.1 (raised by no operation any more): `dms.unpack_stale`, `dms.outermost_in_progress`, `dms.container_in_progress`, `dms.archive_waiting`, `dms.too_many_parts`, `dms.outermost_not_unpacked` |
| `dms.content_changed` | 409 | `render`, `addParts`, `finishUnpack`: the document has other content than `contentHash` names |
| `dms.md_present` | 409 | `render`: the document has `md` already and its record says so, and the call is not docling after an earlier stage at a record in `needsMdDoclingAfter` or `needsMdDoclingBacklog` (for docling: another renderer was faster, or docling is not due; release the lock); to render it again a clerk calls `retry` with `what: "render"` |
| `dms.not_renderable` | 409 | `render`: the document has no rendering record (no tool family handles its media type, or the document has no record yet: use `retry`); `retry` with `what: "render"`: no tool family handles the document's media type, or it is a mail |
| `dms.not_given_up` | 409 | `dismiss`: the document's rendering or unpacking is not given up (or it has no record of that kind); use `retry` |
| `dms.not_final` | 409 | `acceptFailure`: the mark counts fewer than three failures; the upgrade tries the object again |
| `dms.reserved_room` | 409 | `file` (and `releaseFromChannel`: `room`; `returnToChannel`: `from`): `room` or `from` is `dms-nobody`, the work room `dms-work` or the room of a channel or scan source; `import`: `room` is one of these |
| `dms.part_follows_whole` | 409 | `file`, `releaseFromChannel`, `returnToChannel`: the document is a part of an archive; file the archive |
| `dms.foreign_type` | 409 | `file`, `releaseFromChannel`, `returnToChannel`: the object has a type of another module, which moves it (an attached task does not count since 0.7.0-alpha.17; the types are read as the carrier `facets`, which reads every type) |
| `dms.not_a_document` | 409 | `file`, `alignRooms`, `releaseFromChannel`, `returnToChannel`: the object is not a document |
| `dms.not_a_part` | 409 | hook `onContent`, `retry` with `what: "unpack"`: a document to delete is not bound to the archive by `container` or `containerOf`; nothing is written and the new content is refused. A clerk unlinks the reference at the named document (`params.id`) or deletes it, then writes the content again |
| `dms.bad_binding` | 409 | `render`, `retry`, deleting parts (`alignRooms` and `file` pass such an object over, `skipped`): an image is bound by both `document` and `of`, or a document by both `container` and `containerOf` (`params.ends`); a clerk unlinks one |
| `dms.upgrade_object_failed` | 409 | `upgradeStock`: writing one document or binder failed (`params.id`, `params.step`, `params.cause`, for a real failure `params.tries`); nothing of the call was written. Call again with `params.next`: it redoes the work before the object, passes the object over as open and goes on; a real failure is counted at the object's mark first (`dms:UpgradeFailure`), a lock is not |
| `dms.upgrade_mark_failed` | 409 | `upgradeStock`: writing the failure mark of an object failed (`params.id`, `params.step`, `params.cause`); nothing of the call was written. Call again with `params.next`, which goes on without the mark (`unmarkedIds`); the object stays open |
| `dms.too_many_loose` | 409 | `file`: more than 500 loose images and parts to check one by one, for a caller who is a clerk in none of the document's rooms (`params.count`); file it as a clerk of one of its rooms |
| `dms.render_mail` | 422 | `render`: mails are not rendered |
| `dms.bad_stage` | 422 | `render`: the stage `ocr` of earlier versions; docling renders every PDF and image |
| `dms.stage_mismatch` | 422 | `render`: the tool family `stage` does not handle the document's media type |
| `dms.no_content` | 422 | answered by no operation since 0.5.4: `render`, `addParts` and `finishUnpack` answer `done: "no_content"` for a document without content (`addParts` and `finishUnpack` answered this error up to 0.5.3) |
| `dms.too_many_images` | 422 | `render`: more than 500 images of an earlier `md` to replace |
| `dms.concern_not_readable` | 422 | `import`: the caller cannot read an object named in `concerns` (`params.concern`) |
| `dms.too_many_duplicates` | 422 | `addParts`: too many documents with the paths of the call to check (`import` answered it up to 0.5.4 for more than 10,000 documents with the same content; since 0.6.0-alpha.1 it stores the document without `duplicateOf`) |
| `dms.sweep_locked` | 409 | since 0.6.0-alpha.5: `sweepRecords` met a lock on a record of a marked document; `params.next` passes over it |
| `dms.referenced` | 409 | since 0.7.0-alpha.16: `deleteChannel`: live references point at the channel or its room (`params.count` the referencing objects the caller may read, `params.moreHidden` when there are others, none named); whoever holds such a reference ends it |
| `dms.open_tasks` | 409 | since 0.7.0-alpha.21, `retry` (`render`, `unpack`): the call would delete images or parts that carry open tasks (`params.id`, `params.objects` the first 10 the caller may read, `params.count`, `params.moreHidden`); nothing is deleted. Whoever works on a task closes it, or detaches `tasks:Task` from the object, then call again |
| `dms.document_managed` | 409 | since 0.6.0-alpha.5: a create or update of a document that sets or empties `contentPending`, by anyone but the module's carriers (hook `guardDocument`); since 0.7.0-alpha.31 also a link of an existing object at `container` of a document or `document` of an image (`params.what` the end), and an attach of a document or image type to an existing object of another type (`params.what` the type), by anyone but the module's carriers (see "Parts") |
| `dms.channel_managed` | 409 | a link or unlink of a channel's `channelRoom`, a write of its `kind`, `ingestTypes`, `ingestRooms` or (since 0.7.0-alpha.6) `formerRooms`, or an attach of `dms:Channel`, by anyone but the module's carriers; since 0.7.0-alpha.32 also a link of a reader the channel's `channelReaders` lists already, and the delete of a channel with readers deleted along with a whole |
| `dms.not_in_channel` | 409 | since 0.7.0-alpha.4, `releaseFromChannel`: the document is linked to no channel (`params.id`), also at a second call |
| `dms.in_channel` | 409 | since 0.7.0-alpha.4, `returnToChannel`: the document is linked to a channel already (`params.id`, `params.channel`); release it first |
| `dms.not_released` | 409 | since 0.7.0-alpha.4, `returnToChannel`: the document was not released from `channel` (`params.id`; `params.channel`, the channel it was released from, when the caller may read it) |
| `dms.frozen_in_channel` | 409 | since 0.7.0-alpha.4, `releaseFromChannel`, `returnToChannel`: the document is frozen and takes no link or unlink of `channel` (`params.id`); release a document before it is frozen |
| `dms.no_placements` | 409 | since 0.7.0-alpha.4, `releaseFromChannel`: the kernel's view of the document names no `placements`, so the module cannot tell whether the document lies in the channel's room by a placement of its own (`params.id`) |
| `dms.channel_foreign_type` | 409 | since 0.7.0-alpha.5, `deleteChannel`: the channel carries a type of another module (`params.id`, `params.type`), which the module may neither detach nor delete; a tenant administrator detaches it, then `deleteChannel` again |
| `dms.moves_pending` | 409 | since 0.7.0-alpha.6, `adoptChannel` with another room: the channel keeps 10 rooms of moves whose documents are not through yet (`params.id`); repeat `adoptChannel` with its current room until they are, or run `upgradeStock`, then move it. Since 0.7.0-alpha.17 the documents still there are named (`params.documents`, at most 10 the caller may read, `params.count`, `params.moreHidden?`, `params.countTruncated?`); one that stays for good (a part, another module's type) is released from the channel (`releaseFromChannel`), its own placement in the old room removed, or its type removed by its module |
| `dms.foreign_task` | 409 | `deleteChannel` (since 0.6.0-alpha.3): the channel carries a task part that is not the module's, or the module's with a parent, subtasks or a recurrence; `releaseChannel` (since 0.7.0-alpha.8): the module's task part has a parent, subtasks or a recurrence (`params.id`) |
| `dms.channel_active` | 409 | since 0.7.0-alpha.8, `releaseChannel`: the channel still takes deliveries (`params.state`, neither `paused` nor `retired`); pause it first |
| `dms.source_in_use` | 409 | `deleteChannel`: documents came from the channel or arrived through it (`params.documents`); `releaseChannel` (since 0.7.0-alpha.8): documents are linked to the channel (`params.documents`); take them out with `releaseFromChannel` or delete them. Up to 0.7.0-alpha.7 the module answered it with status 400 |
| `dms.channel_foreign_documents` | 409 | `adoptChannel` with another room: a document of the channel carries a type of another module (`params.document`). Up to 0.7.0-alpha.7 the module answered it with status 400. Since 0.7.0-alpha.17 an attached task does not count, and the types are read as the carrier `facets` (every type), so a facet neither the caller nor `system` reads refuses as well. |
| `dms.channel_paused` | 409 | `import`: the channel is paused; repeat later |
| `dms.channel_retired` | 409 | `import`, `returnToChannel` (since 0.7.0-alpha.4): the channel is retired |
| `dms.bad_channel` | 404 | `import`, `reportChannel`, `setChannelState`, `releaseFromChannel`, `returnToChannel`: the id names no channel with a room (also a scan source frozen before 0.6, which could not become a channel); `resolveChannel`: the id names no channel, or one the caller cannot read (a channel without a room is resolved) |
| `dms.not_an_archive` | 422 | `addParts`, `finishUnpack`: the document's content is no archive media type; `retry` with `what: "unpack"`: the document is no archive and has no unpacking record |
| `dms.nesting_limit` | 422 | since 0.7.0-alpha.3, `addParts`, `finishUnpack`: 32 archives or more lie above the archive (`params.length`, `params.max`); a technical limit of replacing and deleting parts, not a business limit; the unpacker reports the attempt as a final failure. Since 0.7.0-alpha.7 also deleting the parts of an archive (`addParts`, `finishUnpack`, `retry`, `upgradeStock`): the parts nest deeper than 32 (`params.max`) |
| `dms.container_chain` | 422 | `addParts`, `finishUnpack`: the archive contains itself, the chain of archives runs in a circle (`params.note: "archive.recursive"` since 0.7.0-alpha.7; before 0.7.0-alpha.3 also: deeper than 16); deleting the parts of an archive (`addParts`, `finishUnpack`, `retry`, `upgradeStock`): the parts nest in a circle (before 0.7.0-alpha.7 also: deeper than 32) |
| `dms.bad_parent` | 422 | `createChannel` (before 0.7.0-alpha.3 also `createScanSource`): `parent` is not the module room |
| `dms.unpack_outcome` | 422 | `finishUnpack`: `empty` for an archive with parts |
| `dms.unpack_payload` | 422 | `finishUnpack`: a table of contents with another outcome than `ok` |
| `dms.too_deep` | 422 | since 0.7.0-alpha.1, `addParts`: the kernel refused the parts as nested too deep (`partOf.too_deep`: parts nest at most four levels below the outermost archive); the unpacker reports the attempt as a final failure. Should not occur since 0.7.0-alpha.3, which stores loose parts below the fourth level; kept as a safety net |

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
