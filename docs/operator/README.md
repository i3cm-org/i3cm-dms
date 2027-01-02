# Running the module

> Describes module 0.8.0-alpha.2 (requires kernel 0.13.0-beta.5 or later and the module `tasks`
> 0.7.0-alpha.11 or later; see the table below). What is still to come is in
> [../planned.md](../planned.md); the changes are in
> [../../CHANGELOG.md](../../CHANGELOG.md).

`dms` is a mandatory module of i3cm. Every tenant has it active from its creation. An operator
installs a version of it on the server, keeps it in step with the kernel, and runs the agents that
render and unpack documents.

## Versions and compatibility

| Module | Kernel | Module interface |
|---|---|---|
| 0.4.3 | 0.11.3 | `i3cm:module@0.6.6` |
| 0.5.0 | 0.12.4 or later | `i3cm:module@0.11.0` |
| 0.5.1 | 0.12.4 or later | `i3cm:module@0.11.0` |
| 0.5.2 | 0.12.4 or later | `i3cm:module@0.11.0` |
| 0.5.3 | 0.12.4 or later | `i3cm:module@0.11.0` |
| 0.5.4 | 0.12.4 or later | `i3cm:module@0.11.0` |
| 0.6.0-alpha.1 (pre-release) | 0.12.7 or later (`minKernel`; checked against the kernel tag named in `.github/workflows/ci.yml`, `v0.12.7`) | `i3cm:module@0.11.0` |
| 0.6.0-alpha.2 (pre-release) | 0.12.7 or later | `i3cm:module@0.11.0` |
| 0.6.0-alpha.3 (pre-release) | 0.12.7 or later; **requires the module `tasks` 0.7.0-alpha.9 or later** | `i3cm:module@0.11.0` |
| 0.6.0-alpha.4 (pre-release) | 0.12.7 or later; **requires the module `tasks` 0.7.0-alpha.11 or later** | `i3cm:module@0.11.0` |
| 0.6.0-alpha.5 (pre-release) | 0.12.7 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.1 (pre-release) | **0.13.0 or later** (`minKernel` 0.13.0; a pre-release 0.13.0-alpha.1 counts); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.2 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.3 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.4 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.5 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.6 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.7 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.8 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.9 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.10 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.11 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.12 (pre-release) | 0.13.0 or later; requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.13 (pre-release) | 0.13.0 or later (CI checks against 0.13.0-alpha.4); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.11.0` |
| 0.7.0-alpha.14 (pre-release) | 0.13.0 or later (CI checks against 0.13.0-alpha.4); requires the module `tasks` 0.7.0-alpha.11 or later; needed with `tasks` 0.8 | `i3cm:module@0.11.0` |
| 0.7.0-alpha.15 (pre-release) | 0.13.0 or later (CI checks against 0.13.0-alpha.4); requires the module `tasks` 0.7.0-alpha.11 or later; needed with `tasks` 0.8 | `i3cm:module@0.11.0` |
| 0.7.0-alpha.16 (pre-release) | **0.13.0-beta.1 or later** (`minKernel` 0.13.0-beta.1: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.17 (pre-release) | **0.13.0-beta.1 or later** (`minKernel` 0.13.0-beta.1: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.18 (pre-release) | **0.13.0-beta.1 or later** (`minKernel` 0.13.0-beta.1: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.19 (pre-release) | **0.13.0-beta.1 or later** (`minKernel` 0.13.0-beta.1: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.20 (pre-release) | **0.13.0-beta.2 or later** (`minKernel` 0.13.0-beta.2 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.21 (pre-release) | **0.13.0-beta.2 or later** (`minKernel` 0.13.0-beta.2 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.22 (pre-release) | **0.13.0-beta.2 or later** (`minKernel` 0.13.0-beta.2 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.23 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.24 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.25 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.26 (pre-release, superseded: closes of archives over 500 parts fail) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.27 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.28 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.29 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.30 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.31 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.7.0-alpha.32 (pre-release) | **0.13.0-beta.3 or later** (`minKernel` 0.13.0-beta.3 and the kernel feature `weak-references`: an earlier kernel refuses the package with `module.kernel_too_old`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.1 (pre-release) | **0.13.0-beta.5 or later** (`minKernel` 0.13.0-beta.5 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype` and `query-room`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.2 (pre-release) | **0.13.0-beta.5 or later** (`minKernel` 0.13.0-beta.5 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype` and `query-room`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.3 (pre-release) | **0.13.0-beta.5 or later** (`minKernel` 0.13.0-beta.5 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype`, `query-room` and `get-with`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.4 (pre-release) | **0.13.0-beta.6 or later** (`minKernel` 0.13.0-beta.6 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype`, `query-room`, `get-with` and `host-room-protection`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.5 (pre-release) | **0.13.0-beta.6 or later** (`minKernel` 0.13.0-beta.6 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype`, `query-room`, `get-with` and `host-room-protection`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.6 (pre-release) | **0.13.0-beta.6 or later** (`minKernel` 0.13.0-beta.6 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype`, `query-room`, `get-with` and `host-room-protection`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |
| 0.8.0-alpha.7 (pre-release) | **0.13.0-beta.6 or later** (`minKernel` 0.13.0-beta.6 and the kernel features `weak-references`, `room-kinds`, `seats`, `folders`, `folder-supertype`, `query-room`, `get-with` and `host-room-protection`: an earlier kernel refuses the package with `module.kernel_too_old`, one without the features with `module.kernel_feature_missing`); requires the module `tasks` 0.7.0-alpha.11 or later | `i3cm:module@0.13.0` |

A module version runs only on the kernel it names. Version 0.5.4 needs kernel 0.12.4 or
later (its component is built against `i3cm:module@0.11.0`); it loads there because no profile carries a condition any more. Version 0.4.3 no longer loads on kernel 0.12: its `sourceReader` profile uses conditions in
rights, which kernel 0.12 refuses (`module.conditions_unsupported`). Upgrade the kernel and the module together. A tenant moves from
0.4.3 to 0.5.4 in one step; its stock is then brought over by the operation `upgradeStock`,
called repeatedly (see [Upgrading from 0.4](#upgrading-from-04), which also gives measured
durations).

**Limits of 0.5.** Its `upgradeStock` brings
the records, `mdplain` and the binders of the stock over (see
[Upgrading from 0.4](#upgrading-from-04)), but not yet the readers of scan sources: those that
0.4.3 knew through `readers` get no assignments, and documents of a source stay where they lie.
What readers lose compared with 0.4.3, and how to
assign `sourceReader` by hand at the room of each scan source, is in
[../tenant-admin/README.md](../tenant-admin/README.md#scan-sources). Frozen documents are
rendered (`md` through `derive`) and unpacked; their images and files are loose objects in the
rooms of the document. A tenant that ran 0.5.0-alpha.2 to alpha.4 has frozen documents rendered
without images (`imagesPending` at the record) and frozen archives left unpacked (note `frozen`):
a clerk catches them up with `retry`. Modules that move frozen documents of `dms` (mail with its
attachments) must call `dms:alignRooms` afterwards.
Documents filed into binders by 0.4.3 (through `concerns`) show in the view `binders` once
`upgradeStock` has moved their links to `items`; those of a binder frozen under 0.4.3 do not.

## Upgrading to 0.6.0-alpha.1

The pre-release brings inbound channels (`dms:Channel`). Every scan source becomes a channel of
kind `scanner` with the same id.

1. **At the sync of the tenant** the module's lifecycle hook (`upgradeChannels`, on `activate` and
   `upgrade`) attaches `dms:Channel` to every scan source and copies its name, location,
   description, last import, room and readers, in sections of 100 scan sources. Until it is done,
   the module answers every operation with `module.upgrade_pending`; the kernel repeats the hook
   at the next sync if it failed. A refusal names the scan source (`params.id`); fix or delete
   that object and let the tenant sync again.
2. **Frozen scan sources** cannot take the new type. The hook leaves them; the kernel lists them
   as unmet requirements of the type (`requiresUnmet` in its upgrade report). An import into one
   answers `dms.bad_channel`. Create a new channel for that scanner (`createScanSource` up to
   0.7.0-alpha.2, since then `createChannel` with `kind: "scanner"`; `createChannel` for another kind) and configure the importer with its id; the old documents
   stay where they are.
3. **Run `upgradeStock` once more** (a clerk in the module room, as for 0.5): its step `channels`
   sets `channel` from `source` at documents that are not frozen. A tenant that ran it under 0.5
   has nothing else to do there.

A test tenant that ran an earlier, untagged build of 0.6.0-alpha.1 lost the links of the channel
references that were renamed since (`room` and `readers` of `dms:Channel`, now `channelRoom` and
`channelReaders`), and the hook does not touch objects that are channels already: reset such a
tenant. Tenants coming from 0.5.x are not affected.

New imports link only `channel`, no longer `source`; `ScanSource.lastImportAt` and the view
`sources` are no longer kept current and go in the next version: use the view `channels`.

## Upgrading to 0.6.0-alpha.2

The pre-release makes the readers of channels assignments and files documents in their channel's
room.

1. **At the sync of the tenant** the kernel installs the module's new carrier `readers` and the
   filing rule `documentsAtChannel`, and runs the rule over the whole stock in batches: every
   document with `channel` is placed into its channel's room and leaves the module room `dms`. The
   sync grants no rights.
2. **Review the readers before upgrading.** `upgradeStock` grants: its step `readers` names, at
   each channel made by `dms`, the readers its scan source kept (`readers` of 0.5, moved once) and gives every
   named reader `dms:sourceReader` (`dms:channelReader` at other channels) at the channel's room.
   A list that named someone only for show now gives that one the right to read the channel's
   documents: correct the scan sources' `readers` first. Its step `rooms` moves the documents into
   their channel's rooms, so who may read a document follows the channel from then on.
3. **Run `upgradeStock` once more**: the steps `readers` and `rooms` count what they did in
   `readers.granted` and `rooms.placed`; `rooms.withoutRoom` counts documents of a channel that has
   no room, which stay where they are, `readers.removedAdopted` counts readers unlinked from
   channels of other modules, `readers.roomMoved` scan sources whose room no longer lies
   directly under `dms` (passed over, readers kept), and `channels.withoutRoom` counts
   documents left without `channel` (since 0.6.0-alpha.3 a document the filing rule cannot place
   is refused by the kernel and marked like any other failure; `channels.foreignTypes` is gone). Assignments an administrator made by hand stay and are not
   made twice. `dms:stockResponsible` may now call it as well as a clerk.
   Measure the duration of the calls as for 0.5; the two steps take at most 50 objects per call.
4. Frozen channels and frozen documents are left as they are.

Tenants that still hold the texts `plain` and `ocr` from the first releases keep them as read-only leftovers; the module does not migrate them.

## Upgrading to 0.8.0-alpha.7

From 0.8.0-alpha.6: same kernel (0.13.0-beta.6 or later), upgrade the module. No schema change.

**The update's counts in the sync report.** The last answer of the lifecycle hook
`upgradeChannels` carries `report {channels, kinds, seats, readers}`: what this run of the hook
did, summed over its sections, as counts only (no ids of holders, assignments or scan sources).
Kernel 0.13.0-beta.7 and later (feature `hook-report` in `GET /v1/version`), once the order that
ran the hook is committed, log it (`info`, `lifecycle hook report`) and put it into the module's
entry of the sync report, `modules.dms = {hook, from, to, report}` (an activation answers it as
`hookReport`; a failed sync of the module logs and reports nothing); an earlier kernel
ignores it, and the counts show nowhere, as before. Read `readers.kept`, `seats.kept`
(`unknownKind` among them) and the `protected` and `waitingForKind` counts there first: they say
whether anything is left. The holders and assignments themselves are found in the state, with
the queries below (seat holders of the channel rooms, assignments of the retired profiles).

**`upgradeStock`, step `contentHash`.** The step finds only documents whose `contentHash` starts
with `sha256:` (the module's own form). A hash another module wrote there stays, and such
documents are no longer walked again in every run. The count `contentHash.otherMethod` is 0
unless another module wrote a value that starts with `sha256:` in another case (the kernel's
`startsWith` ignores case, the module's check does not).

**`upgradeStock`, rooms without their kind (`roomKindLater`).** A channel room that was protected
during the update got no kind and waited for the module's next activation or update. Kernel
0.13.0-beta.7 and later (feature `room-kind-later` in `GET /v1/version`) let the carrier that
created a room give it its kind outside a lifecycle hook. Check the feature first, then lift the
protection and run `upgradeStock` with `{"roomKindLater": true}` (carried in `next`). Its step
`catchUpSeats` gives such a room the kind `dms:channel` as the carrier `rooms`, which created the
module's channel rooms, in the same way the update does; the step `catchUpReaders` after it seats
the holders of the former reader assignments there and ends the assignments. The module cannot
ask the kernel for its features, so the run does this only when told to. If the kernel refuses
the kind (`room.kind_fixed`: likely an earlier kernel without the feature, or one that did not
take the room as created by the carrier `rooms`), that call fails and writes nothing, but its
`next` goes on without the option and without any failure mark, and its hint names both causes.
Call again with that `next`, without giving `roomKindLater` again (a script that passes it on
every call repeats the same failing call); the rooms wait for the next update. The
answer counts it in `caughtUp.kinds`: `set`, `protected` (the room or a room of the channel is
still protected), `foreign` (the room has a kind of another module; it keeps it), `notOwn` (the
room was not created by the carrier `rooms`; it still waits for the next update). None of them
fails the call. The operation now also runs as the carrier `rooms`, only to set a channel room's
kind with `roomKindLater`.

## Upgrading to 0.8.0-alpha.6

From 0.8.0-alpha.5: same kernel (0.13.0-beta.6 or later), upgrade the module. No schema change.
The module's carrier `system` reads `base:Group` (read only, at the root), so that the update,
`setChannelReaders` and the conversions tell a seat group from a plain group; a holder whose kind
the carrier still cannot establish stays on the former seat (`seats.kept.unknownKind` in the
hook's answer, `caughtUp.seats.kept` in `upgradeStock`) and reads on through it. `addParts` and
`render` create parts and images in the first room of the whole that is not protected.

**Holders of unknown kind.** A holder counted as `unknownKind` keeps what it had: on a former
seat it reads on through that seat, and an assignment of a retired profile it holds stays with its
rights. The module only refuses to guess. On kernel 0.13.0-beta.7 (feature `hook-report` in `GET /v1/version`) the
hook's `report` in the sync report counts them (dms 0.8.0-alpha.7 and later), without naming them;
find them one by one in the state: holders still on the seats `readers` or `einvoice` of a channel room
(`GET /v1/rooms/{id}/seats`), and assignments of the retired profiles still there
(`GET /v1/types/base:Assignment/objects?where=profile in ('dms:channelReader', 'dms:sourceReader',
'dms:einvoiceReader')`). An administrator looks at each: a plain
group or an account is seated at `recipients` (`setChannelReaders`) or `einvoiceProcessor`, or
given the new profile, by hand, then unseated from the former seat or its old assignment ended;
a seat group cannot hold another seat and is only unseated from the former one, if it should not
read there.

## Upgrading to 0.8.0-alpha.5

From 0.8.0-alpha.4: same kernel (0.13.0-beta.6 or later), upgrade the module. No schema change.
The update renames the seats of channel rooms and converts the assignments of the retired
profiles itself; `upgradeStock` has one new step, `catchUpSeats`.

**Seats renamed.** The seat `readers` of a channel's room is now `recipients`, the seat
`einvoice` is now `einvoiceProcessor`. The kernel does not move seats on a module update, so the
former seats stay declared (marked deprecated) in this version and the update hook moves their
holders: each is seated at the new seat and unseated from the former one in the same order, so it
never loses reading. A holder the kernel would not seat stays on the former seat and reads on
through it (the answer of the hook counts them in `seats.kept` by reason; a group on `einvoice`
is one, since `einvoiceProcessor` takes accounts only: give its members the seat one by one).
A protected channel room is passed over (`seats.protected`); after the protection is lifted, the
step `catchUpSeats` of `upgradeStock` moves its holders (`caughtUp.seats`). `setChannelReaders`
accepts the former name `readers` in this version and answers with `recipients` and
`recipientCount` (plus `readers` and `readerCount`, deprecated): update clients to the new names.
This version still declares the former seats, deprecated.

**Holders kept on a former seat.** A holder the update could not move (counted in `seats.kept`,
by reason) still reads through the former seat `readers` or `einvoice`. You see them as the
holders of those seats at the channel's room (`GET /v1/rooms/{id}/seats`) and move them by hand:
seat them at `recipients` (with `setChannelReaders`) or `einvoiceProcessor` where the kernel takes
them, then unseat them from the former seat; a group on `einvoice` is replaced by its member
accounts.

**Retired profiles converted.** The update converts the assignments of the deprecated profiles
made by hand or by the module (one room, no mask), as it did for `dms:channelReader` since 0.8.0:

| Profile | Becomes |
|---|---|
| `dms:channelReader` | the seat `recipients` of the channel's room |
| `dms:einvoiceReader` | at a channel's room: the seat `einvoiceProcessor` (accounts only); at any other room (the root, the module room, an adopted channel's room): `dms:readsEInvoices` at the same room |
| `dms:sourceReader` | on an update from before 0.7.0-alpha.12 only, as before: the seat `recipients` at a channel's room, `dms:reader` at any other room |
| `dms:sourceAdmin` | left: it has granted nothing since 0.7.0-alpha.12; replace it by `dms:channelAdmin` where needed |

The new assignment or seat comes first, the old assignment ends after. Assignments in protected
rooms are passed over and converted by the step `catchUpReaders` once the protection is lifted.
An assignment of `dms:einvoiceReader` without a room given (it acts at the empty room
`dms-nobody`) reads nothing and is left. This version still declares the profiles and the room
`dms-nobody`, deprecated, with their rights; do not assign them.

**Invited agents.** The copy of an assignment a person gave to an agent they invited is never
converted: only that person, a tenant administrator or the kernel may change it. In particular an
invited agent that held `dms:sourceReader` outside a channel's room has read nothing there since
0.7.0-alpha.12 and keeps reading nothing after the update (the answer of the hook counts it, in
`readers.kept.invited`, or in `readers.left` when the copy carries the invitation as its origin). The
inviting person gives the agent what it needs again with
`POST /v1/agent-invitations/{id}/assignments`: `dms:reader` at the room, or `dms:readsChannel`
at a channel's room.

**E-invoice drones.** A direct assignment of `dms:readsEInvoices` at the root room made with
`POST /v1/assignments` (with or without the root's id as `room`), and the profiles given when a
drone is created with `POST /v1/drones`, read nothing: the kernel makes such assignments "each
right at the room the profile names", and the rights of `dms:readsEInvoices` name no room (it is
the profile of a seat). Give an e-invoice drone the seat `einvoiceProcessor` at each channel room,
or assign `dms:readsEInvoices` with `room` set to the module room `dms` (every channel `dms` made)
or to a channel's room. See [../tenant-admin/README.md](../tenant-admin/README.md).

**Deleting converted scan sources.** `dms:ScanSource` no longer requires `dms:Channel`, so it
counts as the type a channel made from a scan source of 0.5 carried since its creation:
`deleteChannel` deletes such a channel again (up to 0.8.0-alpha.4 it answered `rights.denied`
naming `dms:Channel`). No data changes.

## Upgrading to 0.8.0-alpha.4

From 0.8.0-alpha.3: upgrade the kernel to 0.13.0-beta.6 or later first (the package names the
kernel feature `host-room-protection` and is refused by older kernels), then the module. One
schema change: the attribute `step` of `dms:UpgradeFailure` gets an index, which the kernel adds
when it syncs the module (no data changes). `upgradeStock` has two new steps, `catchUpChannels` and `catchUpReaders`, and acts as the
carrier `readers` as well.

**Protected rooms.** The kernel refuses every write in a protected room, and a write the kernel
refuses takes back the whole lifecycle hook, which keeps the module in `module.upgrade_pending`.
The update hook `upgradeChannels` therefore asks, before each write, whether a room concerned is
protected, and passes over what lies in one instead of failing: scan sources (`channels.protected`),
channel rooms (`kinds.protected`: the room gets no kind) and reader assignments
(`readers.protected`). Any protected room of an object counts, also when the object lies in an
unprotected room as well. The hook does not lift a protection.

What was passed over is caught up after the protection is lifted:

1. **Lift the protection** of the rooms concerned (only where that is wanted).
2. **Run `upgradeStock`** (a clerk in the module room or the role responsible for the stock),
   call after call with `next` as usual. Its step `catchUpChannels` makes the scan sources that
   are no channels yet channels. Its step `catchUpReaders` goes through the reader assignments of
   earlier versions as the hook does: at a channel's room that has the kind `dms:channel` the
   holder takes the seat `readers` (checked first), then the assignment ends. The answer counts
   what the steps did in `caughtUp` (`channels`, `protected`, `readers`, `marks`: counts only, no
   ids), in a call where they changed something or found work still pending (`protected`,
   `waitingForKind`, `marksReferenced`). Both steps keep their position in
   `next`, work within the call's budget and fail an object as every step does (its mark, three
   tries; a marked assignment that fails gets a mark of its own, and the update's mark stays).
   Safe to run again: what is done is passed over. `skip` and `only` take the two step names;
   `catchUpReaders` runs only together with `catchUpChannels`. `stepOver` works at both steps
   (it passes over a scan source or a reader assignment; `steppedOver` is `null` when you cannot
   read the assignment) and walks through them from an earlier step.
3. **A channel room that got no kind** because it, or the channel, was protected during the
   update gets its kind at the module's next activation or update (kernels before 0.13.0-beta.7
   let a module set the kind of a room in a lifecycle hook only). On kernel 0.13.0-beta.7 and
   later (feature `room-kind-later` in `GET /v1/version`), `upgradeStock` with `{"roomKindLater": true}` gives it the
   kind once the protection is lifted, and the step `catchUpReaders` of the same run seats its
   readers (see "Upgrading to 0.8.0-alpha.7"). Until then its readers keep their former
   assignments (`waitingForKind` in the counts), and no assignment there becomes one of
   `dms:reader`; the next update, or such a run, seats them. The same holds for the room of a scan source that is
   no channel yet (still protected, or its conversion failed): its source readers wait.

**Scope of the step `catchUpReaders`.** Like every run of the update hook, it converts every
assignment of `dms:channelReader` made by the module or by hand at a channel's room with the kind,
not only those the update passed over: such an assignment keeps its rights, and its holder holds
the seat before it ends, so who reads stays the same. Leave the step out (`skip`) to keep
assignments of `dms:channelReader` made by hand since the update.

**Marks of the update.** An assignment of `dms:sourceReader` that the update would have converted
(an update from before 0.7.0-alpha.12) is recorded as a mark `dms:UpgradeFailure` with the step
`upgradeChannels` and the cause `room.protected` in the work room, because a later run cannot tell
the version the update came from. Only marks the module's carrier made count (the role
responsible for the stock may create marks, too). The step `catchUpReaders` (or the next update)
converts the assignment and deletes the mark; at its end it deletes the marks of assignments gone
(up to 1,000 marks looked through per run, within the call's time). A mark that live references
point at stays (`marksReferenced`): the run and the update go on without deleting it.
`retryFailed` leaves every mark with the step `upgradeChannels` and the cause `room.protected`,
whoever made it (an administrator deletes a stray one by hand); one with that step and another
cause goes like any other mark. `acceptFailure` refuses them (`dms.not_final`). When the work room itself is protected, nothing
can be recorded: the answer of the hook counts such assignments (`readers.protectedUnrecorded`),
and an administrator converts them by hand; a mark is not deleted while the work room is
protected.

**Errors.** Operations that are refused because a room is protected now answer the kernel's
`room.protected` (`params.room`: the protecting room; `params.art`) instead of `rights.denied`,
`dms.channel_managed` or `dms.bad_channel`: where a room is written at (placing, taking out,
creating, seating) when that room is protected, where an object is written when every room it
lies in is protected, or when the kernel marks it write-protected (kernel 0.13.0-beta.7,
`protectedBy` on the object: its own placements all lie in protected rooms, whatever room its
whole or a placement rule adds; otherwise an object that also lies in an unprotected room is
written through that one). On a write-protected object a caller without the right gets
`room.protected` as well: nobody writes it until the protection is lifted. `derive` stays
granted in protected rooms, so a refused `derive` stays `rights.denied`. The kernel answers
`room.protected` with status 403; an error the module raises itself goes out as 400 on kernels up
to 0.13.0-beta.6. Check the error id, not the status. See
[../developer/operations.md](../developer/operations.md#since-080-alpha4-protected-rooms).

## Upgrading to 0.8.0-alpha.2

From 0.8.0-alpha.1: install the new version; no data changes. It brings `upgradeStock` over large
stocks of earlier versions. If a run under 0.8.0-alpha.1 ended every call with
`module.timeout` (no `next`), start it again under this version with `{"skipMdplain": true}`; the
step `missingRecords` no longer searches what the kernel cannot find in time.

**Cost.** The step `missingRecords` reads every document with content once in each run (pages of
500, each call bounded by a 3 s budget); on a large stock that is many calls even when nothing
is missing. The steps `channels`, `inputSha256`, `contentHash` and `archiveHashes` take up to 500 objects per call
as their time allows. Leave out with `skip` what an earlier run brought over already.

**When a call still ends with `module.timeout`** (the kernel ends the call and takes back
everything it wrote, so no `next` comes back):

1. **Find the object.** Call again with the last `next` that came back and `"limit": 1`, and go
   on with each answer's `next` (with `"limit": 1` each time). The call that ends with
   `module.timeout` is the one whose object is the culprit: keep the `next` you gave it.
2. **Pass it over.** Call with that `next` and `"stepOver": true`. The call does nothing else: it
   names the object in `steppedOver` and answers with the `next` after it; go on from there
   without `limit`. The run reports the object as unmigratable at the end (in `movedDocuments` as
   open). A clerk brings such an object over by hand (`retry`, `file`, `adoptChannel`).
3. **Or leave the step out.** If the step times out before it handles any object (its search
   itself takes too long, or `stepOver` answers that no step after the position has an object),
   start the run with `skip` naming the step, e.g. `{"skipMdplain": true, "skip":
   ["missingRecords"]}`, and run it later on its own (`{"only": "missingRecords"}`). `skip` and
   `only` take a step name or a list (also the groups `inputSha256`, `tasks`, `unpackRecords`).
   To start at the step `channels` after steps 1 to 4 ran through, skip them:
   `{"skip": ["renderRecords", "unpackRecords", "missingRecords", "mdplain"]}`. Do not write a
   `next` by hand: the module cannot tell it from its own, and does not check what it leaves out.

**Steps that need others.** A run takes a step only with the steps it needs (`dms.bad_params`
names `step` and `needs` otherwise): `movedChannels` with `movedDocuments`, `contentHash` and
`archiveHashes` with `inputSha256`, `openRuns`, `unpackPending` and `unpackLogs` with
`archiveHashes`, `catchUpReaders` with `catchUpChannels`. Skip them together, or run them together with `only`.

**What a skipped step leaves undone**, until a later run takes it:

| Step | Left undone |
|---|---|
| `renderRecords` | the old rendering state stays attached; the document has no rendering record and is in no work list (`retry` gives it one) |
| `unpackRecords` (`unpackAttempts`, `unpackStates`) | the old unpacking attempt or state stays; the archive has no unpacking work |
| `missingRecords` | documents without the rendering record or the unpacking work their media type needs, in no work list until `retry` or a later run |
| `mdplain` | `mdplain` stays as an earlier version cut it |
| `channels` | documents of scan sources without `channel` (they keep `source`) |
| `rooms` | documents outside their channel's room: the channel's readers do not see them there |
| `movedDocuments` (with `movedChannels`) | documents keep their own placements in the rooms of earlier moves of their channel, and the channel keeps `formerRooms` |
| `inputSha256` (with `contentHash`, `archiveHashes` and the steps that need it) | records without `inputSha256`: content replaced before 0.6 is not noticed for them |
| `contentHash` | the deprecated `contentHash` stays at the documents |
| `contentPending` | documents keep the mark of new content, with their records of earlier content |
| `channelFaults` | the fault fields of an earlier version stay at the channels; a failing channel stays `failing` |
| `tasks` | no task for work given up, for faulty channels or for final failure marks |
| `archiveHashes` (with `openRuns`, `unpackPending`, `unpackLogs`) | parts without `archiveSha256`: the next unpacking of the archive reconciles them as parts of earlier content |
| `openRuns`, `unpackPending`, `unpackLogs` | unpacking records of earlier versions stay; their archives are not in the unpacking work list and have no log |

## Upgrading to 0.8.0-alpha.1

Needs kernel 0.13.0-beta.5 or later, with the features `room-kinds`, `seats`, `folders`,
`folder-supertype` and `query-room` (the package is refused otherwise): upgrade the kernel first; there is no way back after the update, so back up the tenant
first. The step `binders` of `upgradeStock` must have run through under 0.7.

Binders become folders of the kernel by themselves: the kernel's module sync moves each binder's
documents and name into its folder part before the module's own sync, in pages of 500 (a page
that fails fails the sync, and the next sync goes on). The sync report shows
`types.supertype_added` with `{objects, frozen, items, names}`; a dry run of the install shows
`objects`. The order of a binder's documents is lost, a document filed twice is filed once, and
links to documents deleted before are dropped (except in frozen binders). Moved binders get no
compartments (none are declared; the kernel adds compartment backfill in 0.13.0-beta.6).

The readers of channels move from assignments to the seat `readers` of each channel's room by
themselves, in the lifecycle hook `upgradeChannels` (no call of `upgradeStock` needed for them).
**The rule: the update keeps exactly who reads at a channel's room; nobody loses reading, nobody
gains it** (a `dms:sourceReader` elsewhere becomes a `dms:reader`, below). The room
of every channel the module made gets the kind `dms:channel`; every holder of an assignment of
`dms:channelReader` (made by the module or by hand) at the room is seated, and those assignments
end after the seat is held. A `dms:sourceReader` (made by the module or by hand) is converted the
same way only on an update from a version before 0.7.0-alpha.12; since that version the profile
has no rights, so its holders do not read through it and are left as they are. On such an update
(since 0.8.0-alpha.3) a `dms:sourceReader` without `profileRooms` outside a channel's room (the
root, the module room, another room; under 0.5 one at the root read every document; one with
`profileRooms`, as `POST /v1/assignments` makes at the root without a room, read nothing and stays
as a dead assignment) becomes a `dms:reader` of the same
holder at the same room before it ends, so its holder keeps reading documents and images there;
`dms:reader` also reads scan sources and binders, and no channels, channel faults or refused
cases (which the old profile read from 0.7.0-alpha.3 to 0.7.0-alpha.11). Holders the kernel would
refuse the assignment (an invited agent's or another module's agent account, a seat group, one
the module cannot read) keep the old one, counted by reason. Up to 0.8.0-alpha.2 such
assignments were left and granted nothing under 0.8.

**A `next` saved by 0.8.0-alpha.2 or earlier at `taskUnpackRecords`** goes on at
`archiveHashes` under 0.8.0-alpha.3, so that the steps that now come before it run.

Readers keep reading
throughout; groups stay groups. Under 0.7 a link at `channelReaders`, or an entry of a scan
source's former list, granted nothing by itself: a reader named only so is not seated. **Before
the update, review the channels' readers:** a reader linked at a channel without a reader
assignment of its own at its room is not seated (it may still read through a group); seat it
afterwards with `dms:setChannelReaders` if it should. The hook converts the live assignments of
`dms:channelReader` at a channel's room whenever it runs (they keep their rights, so this keeps
who reads): on an activation and on every update to a higher version, not on a sync of the same
version. **Do not assign `dms:channelReader` by hand after the update;** seat readers with
`dms:setChannelReaders`. Such an assignment grants reading past the seat, is missing from
`channelReaders`, and is converted only at the next update to a higher `dms` version. The hook works in sections of at most 20
channels or assignments, each ending after about 4 seconds.

**Do not install a newer `dms` version while the update is pending** (operations answer
`module.upgrade_pending`): sync the same version again: the kernel then continues a hook that stopped between sections,
and, when a section was refused (the sync is rolled back and the version stays unrecorded), runs
the update again from the version recorded before. The kernel passes the newer version's update the version it recorded last, and from 0.7.0-alpha.12 on the
update no longer converts `dms:sourceReader`; an update that stopped before its readers phase
from an earlier version would leave those readers unseated.

Holders that do not fit the seat (unreadable for the module, deactivated accounts, accounts of
invited agents, seat groups) are not seated and keep their former assignment; they keep reading
through it until an administrator ends it (unseating at the seat does not end it;
`dms:deleteChannel` ends the module's own ones at the channel's room). The hook counts what it
did (with `named` for readers named only by a link or list). Up to kernel 0.13.0-beta.6 the
kernel does not keep a lifecycle hook's answer, so the counts show neither in the sync report nor
in a log; since dms 0.8.0-alpha.7 on kernel 0.13.0-beta.7 (feature `hook-report` in `GET /v1/version`) they appear,
as counts without ids, as the hook's `report` in the sync report and in the kernel's log (see
"Upgrading to 0.8.0-alpha.7"). **After the update, look at the
assignments that are left:** every assignment of `dms:channelReader` or `dms:sourceReader` still
there is one the hook kept for its holder or left (another origin, a `dms:sourceReader` made by
hand, `profileRooms`, frozen, at a room that is no channel room of the module). List them as a
tenant administrator with `GET /v1/types/base:Assignment/objects?where=profile in
('dms:channelReader', 'dms:sourceReader')` (each names its `holder` and its room); an empty list
means every reader was brought over. They keep the rights of the deprecated profile; for each,
decide: seat the holder where it belongs (`dms:setChannelReaders`; a deactivated account only if
it is to read again once switched on) and end the assignment, or end the assignment alone. If the
kernel refuses to seat a holder, the update stops; the error names the room or the holder. End
that holder's former assignment there, then sync the module again.

## Upgrading to 0.7.0-alpha.32

No data changes, no change of profiles. A channel with readers is no longer deleted along with a
whole it was linked to as a part (a kernel folder, say), whoever deletes the whole; this takes
effect on a kernel that runs the delete checks of such parts. A second link of a reader already
named in a channel's `channelReaders` is refused (`dms.channel_managed`, 409); two orders at the
same time may still link a reader twice, which does no harm. Readers named twice keep their
assignment until the last link that names them ends. To find them, look for repeated ids in a
channel's `channelReaders`; to repair one, unlink it by target (`{"op": "unlink", "id":
"<channel>", "end": "channelReaders", "target": "<reader>"}`, which ends every link to it) and
link it once again in the same order (object views do not show link ids).

A channel or document deleted along with a whole now needs the right to delete it as a whole
object, as the kernel decides it for a delete by name (the right on `*` or on a type it has
carried since its creation). Deleting a document of another module's subtype by name is
unchanged, except that a folder type attached to it no longer counts as one of its own types. Images,
records, binders, channel faults, refused items and scan sources of earlier versions have no
delete check of the module: linked as parts of a whole over a reference that is not the module's
(a kernel folder), they go with the whole.

## Upgrading to 0.7.0-alpha.31

No data changes, no change of profiles. An existing object is made a part of a document or an
image (`container`, `document`) only by the module, and a document or image type is attached to
an existing object only where it carries that type already (client contract, section 3.3,
"Parts of documents and images"). Users who linked existing documents as parts of other documents
by hand get `dms.document_managed` (409) now: create the part in the same order as its link, or
clone it.

What counts as new: the part is named in the link by the local name (`ref`) of a `create` or
`clone` of the same order. A part created in an earlier order of the same transaction and linked
by its id is refused, and a local name that has the form of an id counts as an existing object.
A user can still unlink a part, but not link it again: moving parts between archives is the
module's. Another module's carrier is refused as well when it links an existing document at
`container` or attaches plain `dms:Document` to an object of its own (its own subtype passes).

Part links made before the upgrade stay. To look for parts that are no plain documents, list the
documents that are parts (for example `GET /v1/types/dms:Document/objects?where=container.exists()`)
and check the types of each: a part that also carries `dms:Channel`, a record type of the module
or a type it was not created with was most likely made a part by hand. End its link at
`container` before the whole is deleted, or detach the document type it was given.

## Upgrading to 0.7.0-alpha.30

No data changes. Links that take one target are kept to one by the module (client contract,
section 3.3, "Links that take one target"), and the deprecated link `source` of a document is
linked and unlinked only by the module. Consequence for operators: a document that still has
`source` (a document of a scan source stored before 0.6.0) but no `channel` keeps pointing at that
scan source, and no one but the module can end that link. Such documents block `deleteChannel` of
that scanner channel, as before; no operation ends their `source`. Delete those documents, or
store their content elsewhere and delete them, before the channel is deleted.

## Upgrading to 0.7.0-alpha.23

Needs kernel 0.13.0-beta.3 or later.

From 0.7.0-alpha.22: upgrade the kernel to 0.13.0-beta.3 or later first, then the module. No data
changes, no new `upgradeStock` step and no change of profiles. The four facets lose the mark
`@movesWithHost`; the module sync touches no data for it.

- **Moving needs the right on one original type.** Kernel 0.13.0-beta.3 asks `place` and `remove`
  on `*` or on one type an object has carried since its creation; attached types, facets and
  failure types go along. The module's carrier holds both on `*`, so its moves are unchanged. An
  account or another module's carrier that moves documents of `dms` itself (the kernel's `move`,
  `releaseFromChannel`, `returnToChannel`, a module moving its own documents before
  `alignRooms`) needs the right on `dms:Document`, on the module's own subtype or on `*`; a right
  only on a type attached later no longer moves a document.
- **Drones name work lists with the module.** A lock by filter or the events of a filter with a
  name without its module (`@unpack`) answer 400 `filter.unknown` on that kernel; use
  `@dms:unpack` (or `dms:unpack`), as the drone contract does.

## Upgrading to 0.7.0-alpha.22

Needs kernel 0.13.0-beta.2 or later.

From 0.7.0-alpha.21: no kernel change, no schema change, no data changes, no new `upgradeStock`
step and no change of profiles.

- **A module moves its own documents and their parts and images follow.** `dms:alignRooms` with
  `from` now also admits the carrier of the module whose subtype of `dms:Document` a document is
  (for example the mail module for its mails), in every room of `from`: after moving such a
  document (and its own-typed followers, such as attachments) itself, the module calls it and the
  parts, images and deeper loose objects of `dms` follow, also those below its own-typed followers.
  Clerks and the module that owns a document's channel keep their rights as before.

## Upgrading to 0.7.0-alpha.21

Needs kernel 0.13.0-beta.2 or later.

From 0.7.0-alpha.20: no kernel change, no data changes, no new `upgradeStock` step and no change
of profiles. The operation `alignRooms` now also impersonates the carrier `facets` (declared in
the module; the module sync takes it over).

- **Parts and images follow their document out of a room.** `file` with `from`,
  `releaseFromChannel` and `returnToChannel` take the parts and images (at every level, also those
  of loose objects) out of the room the document leaves, in the same order: each one with a
  placement of its own there gets one in the document's new room first, then loses the old one.
  Up to 0.7.0-alpha.20 they kept that placement and stayed readable in the old room. At most 250
  movements per call; the rest goes on with `dms:alignRooms` and the answer's `next` (`from`,
  `room`, `walk`). Parts left behind by earlier versions are not looked for; `alignRooms {id, from:
  [old room], room}` takes them out of a room the document no longer lies in.
- **Open tasks keep their objects.** `retry` (rendering, unpacking) no longer deletes an image or
  part that carries an open task (`tasks:Open`, or a task part not `done` or `cancelled`) and
  answers `dms.open_tasks` (409) instead, naming the objects the caller may read; nothing is
  deleted. Whoever works on the task closes it, or takes `tasks:Task` off the object, then calls
  again. `render`, new content, `addParts`, `finishUnpack` and `upgradeStock` keep such an image
  or part of earlier content and name it in `referenced`, as they do for referenced ones.
  Deleting a document still takes its parts and images along (the deleter's decision; the rule of
  `tasks` applies), and so do `onGone` and `sweepRecords` with the loose objects of a deleted
  document.

## Upgrading to 0.7.0-alpha.20

Needs kernel 0.13.0-beta.2 or later.

From 0.7.0-alpha.19: upgrade the kernel to 0.13.0-beta.2 or later first, then the module.
`minKernel` is 0.13.0-beta.2 and the module relies on the kernel feature `weak-references`
(`kernelFeatures`); an earlier kernel (0.13.0-beta.1 included) refuses the package cleanly with
`module.kernel_too_old`. No data changes, no new `upgradeStock` step and no change of profiles:
the mark applies to the links that exist, and the module sync adds the new named filters.

- **Event lists for renderers.** The new named filters `needsMdTextLayerEvents`,
  `needsMdDoclingEvents`, `needsMdConvertEvents`, `needsMdTextEvents`, `needsMdDoclingAfterEvents`,
  `needsMdDoclingBacklogEvents`, `needsMdEvents` (on rendering records) and `contentPendingEvents` (on documents) carry events
  (`GET /v1/filters/dms:<name>/events`), which the work lists cannot. Renderers that follow them
  lock by the work lists as before and still ask the work lists in their pauses; renderers that
  only poll keep working unchanged.
- **Objects deleted in the same order.** Kernel 0.13.0-beta.2 lets module code read an object its
  order deleted (`"deleted": true`); the module treats such an object as gone, as on earlier
  kernels. Nothing to do.

Some references of `dms` are now weak: they protect nothing, and the kernel ends them when their
target is deleted, in the same order. This lifts limits of 0.7.0-alpha.16:

- **Readers.** Deleting an account or group named as a reader of a channel (`channelReaders`) or a
  scan source (`readers`) ends those links; its assignments end with it, also for an account or
  group that reads any number of channels. The hook `onCarrierGone` of 0.7.0-alpha.16 to
  0.7.0-alpha.19 is gone. Also a group deleted by cascade (it lies in a room that is deleted, or in
  an account's own room).
- **`concerns`.** Deleting an object that documents concern ends the filing link of every document
  that is not frozen, for good: only the document's history shows it (a frozen document keeps its
  link, which does not protect). A binder's `items` are not weak and still protect the documents
  they hold. Objects deleted by cascade end the link as well. `deleteChannel` is no longer refused
  for a document that concerns the channel (a task that concerns it still refuses it).
- **Deleting a document inside an explicit kernel transaction.** The limit of 0.7.0-alpha.16 is
  lifted with kernel 0.13.0-beta.2: the rendering record's link is weak, and that kernel runs the
  `leave` hooks at the end of a transaction with what was deleted.
- **Locks.** A drone's lock on a record of a document being deleted now refuses the delete with the
  kernel's `lock.held` in the deleter's own order; for a caller who cannot read the record
  `expires` may be absent. Try again later, with a back-off.
- **The module's own objects of a document.** The links of rendering and unpacking records
  (`document`) and of loose images and parts (`of`, `containerOf`) to their document are weak: a
  document, also an archive with many loose parts, is never refused for them, and the kernel's
  `blockers` (and `GET /v1/objects/{id}/blockers`) no longer names a document's own rendering record.
  `onGone` and `sweepRecords` still delete those objects.
- **Still refused:** deleting a room that is a channel's room (`channelRoom`; use
  `deleteChannel`), and any reference of another module that is not weak.

## Upgrading to 0.7.0-alpha.19

Needs kernel 0.13.0-beta.1 or later.

From 0.7.0-alpha.18: replace the module. No data changes, no new `upgradeStock` step and no change
of profiles. Moving an adopted channel (`adoptChannel` with another room, called by the module
that owns the channel) now also takes the parts, images and loose objects of its documents out
of the old room, in calls of at most 500 reads, 250 movements and 2.5 seconds that go on from
`next` (also the check for documents of other modules before the move); the call that moves the
channel only relinks it, and the documents follow in the calls with `next`. The kernel places the
parts of an archive with it within the order, outside the module's time: an archive of 1000 parts
took 9.7 to 11.1 s in one call before this change (the kernel's limit is 10 s). For archives of
several thousand parts that call can still time out (`module.timeout`); the order is rolled back,
and the caller repeats the same call; a document with a
follower the module cannot move (another module's type) stays, and the channel keeps the old room
in `formerRooms`. The step `movedDocuments` of `upgradeStock` takes the followers along as well:
a document whose followers do not get through in a section, and a document left, stay open, and
the step `movedChannels` then keeps `formerRooms` of every moved channel in that pass (before, it
emptied them, and a document left counted as unmigratable). A later pass or run tries again, as
does `adoptChannel` with the channel's room; a document left for good holds the rooms until it is
released from the channel or its own placement in the old room is removed. Parts that a
channel move of an earlier version left in an old room are not found once that move is through
(`formerRooms` empty). Filing the outermost archive left its loose parts below the fourth
level behind until `dms:alignRooms` named the archive at the fourth level, and the parts of a
document kept their own placement when `file` with `from` or `releaseFromChannel` took the
document out of a room (see the known limits of 0.7.0-alpha.1 and the changelog). Since
0.7.0-alpha.21 both follow a document that leaves a room; a document placed in a further room
still needs `dms:alignRooms` for its deep loose parts.

## Upgrading to 0.7.0-alpha.18

Needs kernel 0.13.0-beta.1 or later.

From 0.7.0-alpha.17: replace the module. No data changes, no new `upgradeStock` step and no change
of profiles. A part attached to a loose image or part (such as a task), or a task on a
rendering record, no longer refuses a caller who may write the object's own part but not the
attached one (`file`, `render` by a renderer).

## Upgrading to 0.7.0-alpha.17

Needs kernel 0.13.0-beta.1 or later, as 0.7.0-alpha.16.

From 0.7.0-alpha.16: replace the module. No data changes and no new `upgradeStock` step; the
module sync updates the carrier's profile `keeper` in every tenant.

- **Moves of documents with a type of another module work again.** On kernel 0.13.0-beta.1 every
  move by the module (`file`, the channel's filing rule, the loose parts and images of an archive,
  `alignRooms`, moving a channel, `upgradeStock`, `deleteChannel`) failed (`rights.denied`, for
  the filing rule `placement.denied`) once a document carried another module's type, such as an
  attached task: the kernel asks for `place` and `remove` on every explicit type. The carrier
  `system` now holds them on every type at the root. Which documents the module moves, and for
  whom, is unchanged: the operations read a document's types as the carrier `facets` and leave a
  document with another module's type to that module; only the channel's filing rule and the
  loose objects following their whole may move such documents.
- **A document with an attached task is filed** (`file`, release from and return to a channel,
  moving a channel); the task moves with it. A document with any other type of another module is
  still refused (`dms.foreign_type`, `dms.channel_foreign_documents`): its module moves it.
- **Modules that call `releaseFromChannel` or `returnToChannel`:** their carrier now also needs
  `place` and `remove` on `tasks:Task` in the rooms it uses (or on `*`).

## Upgrading to 0.7.0-alpha.16

From 0.7.0-alpha.15: upgrade the kernel to 0.13.0-beta.1 or later first, then the module. The
component is built against `i3cm:module@0.13.0` and imports the host function `blockers`, which
kernels before 0.13.0-beta.1 do not have. `minKernel` in the module declaration is
`0.13.0-beta.1`, so an earlier kernel (0.13.0-alpha.4 included) refuses the package cleanly with
`module.kernel_too_old` instead of failing to load the component. No data changes and no new
`upgradeStock` step.

What changes in operation: kernel 0.13.0-beta.1 refuses an order that deletes something a live
object still points at (`object.referenced`). Where `dms` deletes several objects in one call (the
parts of an archive when it is unpacked again, images of an earlier `md`, records, failure marks)
it now asks the kernel first and leaves such objects in place, named in the answer field
`referenced`; the rest of the call goes through. A record or loose object of a deleted document
that is referenced lets go of the document instead of being deleted, and `sweepRecords` takes it
once the reference is gone. `deleteChannel` refuses a channel that live objects point at with
`dms.referenced` (409).

- **Deleting objects that `dms` points at.** The same kernel rule protects what live objects of
  `dms` point at. Readers are released automatically: deleting an account or group named as a
  reader of a channel (`channelReaders`, or `readers` of a scan source) ends those links in the same
  order (hook `onCarrierGone`, one question to the kernel per delete). Two limits: a group that is
  deleted along with its room gets no hook, so its reader links refuse the delete of the room (take
  the group off its channels, or delete the group first); and an account or group that reads more
  than about 400 channels cannot be deleted in one go (a channel admin takes it off channels
  first). A room that is a
  channel's room (`channelRoom`) and any object a document `concerns` still cannot be deleted while
  the link lives (`object.referenced`, the holder possibly hidden from the caller): a clerk unlinks
  `concerns`, `deleteChannel` removes a channel with its room link. For persons and accounts,
  deactivating instead of deleting keeps the channel's history readable. (Readers, `concerns` and groups deleted with their room: lifted in 0.7.0-alpha.20 with kernel 0.13.0-beta.2, the links are weak.)
- **Deleting a document inside an explicit kernel transaction.** On kernel 0.13.0-beta.1 the end of
  a transaction that deletes a document with a rendering record answers `object.referenced` (the
  record still points at the document) and the transaction is aborted; the same delete outside a
  transaction works. Delete documents outside explicit transactions until a later version of the
  module or the kernel lifts this.
- **Monitoring.** Answers of `sweepRecords` and `upgradeStock` may carry `referenced: {count,
  items, moreHidden?, more?}`. `count` counts only what the calling account may read;
  `moreHidden: true` says the module's carrier saw more. A `referenced` that keeps coming back
  means objects of someone else (tasks, binders, other modules) keep module objects alive; whoever
  holds the reference ends it, and the next call takes the object.
- **`referenced.more`.** One call asks the kernel at most 16 questions about references (references
  the carrier may not read cost several questions each). Once they are spent, the call deletes only
  what was proven free and answers `referenced.more: true`; calling again goes on. Where the
  parts of an archive are deleted, a call that deletes nothing because referenced parts fill
  every page it may ask about (up to four of about 200) answers `more: false` with `referenced.more: true`: calling again
  does not help until the references end.
- **Direct deletes.** A person or module that deletes a document directly gets the kernel's
  refusal `object.referenced` when someone else's object points at the document or one of its
  parts; `dms` does not soften that (it is the protection the kernel adds). For the module's own
  objects of the document the hook on deleted documents makes way: it deletes up to 20 records of
  a kind and 50 loose images and parts, ends the link to the document of up to 400 more of each
  (`sweepRecords` deletes them later), and ends the link of a referenced one instead of deleting
  it. An archive with more own objects than that is still refused for them, and `sweepRecords`
  does not help (it handles only documents that are gone): delete the archive's loose parts first
  (or unpack it again, which replaces its parts in batches), then delete the archive. A record of the module that links a document without content is not covered by
  the hook (it runs for documents with content only) and counts as a reference. (The module's own objects no longer refuse a delete since 0.7.0-alpha.20: their links are weak.)
- **`upgradeStock` and a referenced unpacking record.** Such a record is not brought over (its
  types would go with a record that stays): it is counted in `referenced` and as unmigratable, and
  the archive keeps working through the record. Way out: whoever holds the reference (for example
  the owner of a task that concerns the record) ends it; the next run of `upgradeStock` finds the
  record again and brings it over.

## Upgrading to 0.7.0-alpha.15

From 0.7.0-alpha.14: upgrade the module; no data changes and no new `upgradeStock` step, and nothing is switched on: the
reading of e-invoices (first form) runs only in channels whose `einvoiceDetection` a channel admin
sets to `true`, and only for content stored after that (a clerk's `retry` with
`"what": "einvoice"` starts documents stored before, one by one). To use it, run an agent with the
new profile `dms:einvoiceReader` (and the rights it needs in the module that keeps the invoice
data) on the named filter `einvoice`; see the drone contract, section 10. A module that freezes
documents of `dms` needs `freeze` on the new type `dms:EInvoiceLog` as well, and a document cannot
be frozen while it carries `dms:EInvoicePending`. Likewise, on kernel 0.13.0-alpha.4 an account of
another module that deletes a standalone document of a switched-on channel needs `delete` on
`dms:EInvoicePending`, `dms:EInvoicePendingFailure` and `dms:EInvoiceLog` besides the document's
own type (a later kernel no longer counts facets and failure types). New, the module's own rule
whatever the kernel's: a standalone document is deleted with `delete@dms:Document` (or by a module
carrier; another module's subtype with `delete` on one of its own types); a right only on a type
attached later is refused with `rights.denied` (status 404). An account that deleted standalone
documents without `delete@dms:Document`, holding `delete` only on types attached later (such as
the failure types), can no longer do so: give it `dms:clerk` where it is to delete. The profile `dms:einvoiceReader` is declared at the empty room
`dms-nobody`: assign it at the rooms of the channels it reads. From an earlier version: first follow the section for 0.7.0-alpha.14.

## Upgrading to 0.7.0-alpha.14

From 0.7.0-alpha.13: upgrade the module; no data changes, no new rights and no new `upgradeStock`
step. Upgrade `dms` to this version before, or together with, the module `tasks` 0.8: from that
version an open task carries marks of `tasks` (`tasks:Open`, `tasks:Escalation`) that the module's
carrier may not delete, and earlier versions of `dms` failed to delete any of their objects that
carried an open task (a channel in `deleteChannel`, a record, a failure mark in `upgradeStock`
with `retryFailed`, a part of an archive, an image of an earlier `md`). This version takes
`tasks:Task` off in the same order before such a delete; it works with `tasks` 0.7 as well. It
does so for objects in the rooms `dms` and `dms-work`, where the module's carrier holds `delete` on
`tasks:Task`; elsewhere (the rooms documents are filed into) the delete of an object with an open
task stays refused until the task's owner takes the task off, as before.
Such a refusal wrote nothing (the kernel aborts the whole order): repeat the call that failed
after the upgrade. A task with the role of another module is still not taken off (only that
module's carrier may), and `dms` leaves a task with a parent, subtasks or a recurrence alone: a
delete of its object stays refused until its owner takes it off.

**Limit of 10,000 parts per archive**, with or without a kernel transaction (was 25,000 without
one): on a tenant that already holds many parts of other archives the kernel's checks after the
last call of `finishUnpack` take longer (their cost grows with the tenant, not only with the
archive), and 25,000 parts ran out of time there. Set the unpacking drones' own file limit to
10,000 or less; they report `archive.too_large` beyond it (drone contract, section 9.4). Keep the
drones' HTTP waits at least 60 s for the last call and at least 300 s for the end of a
transaction. The limit goes up again once the kernel's detach no longer checks every part.

From an earlier version: first follow the section for 0.7.0-alpha.13.

## Upgrading to 0.7.0-alpha.13

From 0.7.0-alpha.12: upgrade the module; no data changes and no new `upgradeStock` step. The id
lists of `upgradeStock` (`failedIds`, `unmarkedIds`, `openIds`, `unmigratableIds`) now name only
objects the calling account can read; the counts are unchanged and cover the whole tenant. To see
every id, call it with an account that reads the whole tenant (a tenant administrator; a clerk
reads no assignments and no records). Objects that failed for good are also found through their
failure marks: each `dms:UpgradeFailure` in `dms-work` names its object in `objectId`. From an
earlier version: first follow the section for 0.7.0-alpha.12.

## Upgrading to 0.7.0-alpha.12

From 0.7.0-alpha.11. The deprecated profiles `dms:sourceReader` and `dms:sourceAdmin` stay declared
but give no rights any more: at the sync the kernel replaces their rights, and every assignment
left of them gives nothing from then on, whatever its origin.

1. **Before the upgrade, handle every assignment `upgradeStock` leaves in the step
   `sourceAssignments`** (`sourceAssignments.admin` and `sourceAssignments.left`, listed among
   `unmigratableIds`). No run of `upgradeStock` migrates them, before or after the upgrade, and
   they give nothing once the module is updated:
   - `dms:sourceAdmin`: assign `dms:channelAdmin` at the module room `dms` to the holder. Without
     it the holder loses the administration of channels.
   - `dms:sourceReader` at a room that is no room of a channel `dms` made (another room, the room
     of an adopted channel), at a frozen channel, with the profile's own rooms, or of another
     origin (the copy of an invited agent, a rule): give the holder what it needs instead, a
     reader link at the right channel (`channelReaders`, which a channel admin sets) or
     `dms:reader` at the room. Without it the holder stops reading there.

   Then end the old assignment (`DELETE /v1/assignments/<assignment id>`). The tenant
   administration finds all of them as the assignments matched by the module's named filter
   `dms:upgradeSourceAssignments` (on `base:Assignment`); `unmigratableIds` lists only the first
   50, and only those the calling account can read.
2. **Run `upgradeStock` to its end before the upgrade** (as since 0.7.0-alpha.3): the step
   `sourceAssignments` replaces every assignment of `dms:sourceReader` at a channel's room by
   `dms:channelReader`. A holder the step has not reached reads nothing there after the upgrade
   until a run of `upgradeStock` names it as a reader of the channel; a run after the upgrade
   still does that.
3. **Upgrade the module, run `upgradeStock` again and check `deprecatedProfiles`** in its last
   answer: `{sourceReader, sourceAdmin, ids?}` counts the assignments still left of both profiles,
   and `ids` lists the first 50 of them the calling account can read (all of them: the named filter
   `dms:upgradeSourceAssignments`). They give nothing, but the
   tenant's administration should end them (assign what the holder needs instead: `channelAdmin`,
   or name the holder as a reader of the right channel). Both profiles stay declared, without
   rights (see the changelog of 0.7.0-alpha.15).

`dms:ScanSource` and `dms:Document.source` stay declared and only read, for frozen documents. From
an earlier version: first follow the section for 0.7.0-alpha.11.

## Upgrading to 0.7.0-alpha.11

From 0.7.0-alpha.10: upgrade the module; no data changes and no `upgradeStock` step.
`finishUnpack` of a large archive (more than 5,000 parts) now answers `more: true` with `next` and
expects the same call again with that `next` (drone contract, section 9.4). **Update the unpacking
drones before the module.** A drone that does not know `more` takes the first answer as done and
releases its lock; the archive keeps its work type, comes back in the list `unpack`, and the drone
takes it again and again, in a loop the kernel counts no failure for. Archives left without a log by the timeouts of earlier
versions (on the kernel's failure list) are unpacked again after their failure is retried in the
failure list. **Limit of 25,000 parts per archive** (10,000 inside a kernel transaction; since
0.7.0-alpha.14 10,000 on both paths): beyond that the kernel's checks after the last call run out
of time, so drones report `archive.too_large`; set the drones' own file limit accordingly (drone
contract, section 9.4). From an earlier
version: first follow the section for 0.7.0-alpha.10.

## Upgrading to 0.7.0-alpha.10

From 0.7.0-alpha.9: upgrade the module; no data changes and no `upgradeStock` step. Answers to ids
a caller cannot read change (see the changelog): drones of your own that relied on
`done: "document_gone"` for every deleted document read `object.not_found` (404) of `render`,
`addParts` and `finishUnpack` as `done` (drone contract, "Gone documents"); the drones that read
404 as the contract says need no change. Clients that read the hint `check the id` find none. From
an earlier version: first follow the section for 0.7.0-alpha.9.

## Upgrading to 0.7.0-alpha.9

From 0.7.0-alpha.8: upgrade the module; no data changes and no `upgradeStock` step. A new carrier
`facets` with the profile `facetKeeper` appears; the profile reads every object of the tenant and
is never assigned to a person. The upgrade is required before running on kernel 0.13.0-alpha.2 or
later if other modules adopt existing objects (`adoptChannel`): on these kernels the module's
attach of `dms:Channel` failed before. From an earlier version: first follow the section for
0.7.0-alpha.8.

## Upgrading to 0.7.0-alpha.8

From 0.7.0-alpha.7: upgrade the module; no data changes. The new operation `releaseChannel` is
called only by other modules. From an earlier version: first follow the section for
0.7.0-alpha.7.

## Upgrading to 0.7.0-alpha.7

From 0.7.0-alpha.6: upgrade the module; no data changes and no `upgradeStock` step. For unpacking
drones two answers change: deleting the parts of an archive whose tree nests deeper than 32
levels is answered `dms.nesting_limit` instead of `dms.container_chain` (both final), and
`dms.container_chain` carries `params.note: "archive.recursive"`. An archive with 32 archives or
more above it gets no work any more but a `dms:UnpackLog` with the new note
`archive.nesting_limit`, and an archive in a circle of archives one with `archive.recursive`. From
an earlier version: first follow the section for 0.7.0-alpha.6.

## Upgrading to 0.7.0-alpha.6

From 0.7.0-alpha.5: upgrade the module, then run `upgradeStock` (with `next` as long as it answers
`more`) until nothing is open. Its new steps `movedDocuments` and `movedChannels` take the
documents of a moved adopted channel out of the channel's old room where they still lie there by a
placement of their own, and empty the channel's new attribute `formerRooms`. A channel moved
before this version kept no record of its old room: its documents stay where they are, and the
module that owns the channel, or a tenant administrator, removes such placements by hand. From an
earlier version: first follow the section for 0.7.0-alpha.5.

## Upgrading to 0.7.0-alpha.5

From 0.7.0-alpha.4: upgrade the module; no data changes and no `upgradeStock` step. From an
earlier version: first follow the section for 0.7.0-alpha.4.

## Upgrading to 0.7.0-alpha.4

From 0.7.0-alpha.3: upgrade the module; no data changes and no `upgradeStock` step. The release
adds `releaseFromChannel` and `returnToChannel` for modules that adopted a channel and the
reference `dms:Channel.channelReleased`. A module that calls them needs `place` and `remove` on
the document types listed in the developer documentation in the rooms it uses. From an earlier
version: first follow the section for 0.7.0-alpha.3.

## Upgrading to 0.7.0-alpha.3

The scan source becomes the channel: a scanner is a channel of kind `scanner`. The operations
`createScanSource` and `deleteScanSource`, the view `sources` and the parameter `source` of
`import` are gone; `createChannel` with `kind: "scanner"` and `deleteChannel` take their place. The
type `dms:ScanSource` and the reference `dms:Document.source` stay declared, deprecated and only
read (frozen documents carry only `source`). The profiles `dms:sourceReader` and `dms:sourceAdmin`
stay declared too, deprecated, with the rights of `dms:channelReader` and `dms:channelAdmin` (none
on scan sources any more), so that no reader loses access to documents with the upgrade (a holder of `dms:sourceReader` at the room of a scan source frozen before 0.6.0, which never became a channel, no longer reads that scan-source object unless it holds `dms:reader`); a later version removes them. Why in this
order: [ADR 0022](../decisions/0022-scan-sources-become-channels.md).

The order, per tenant:

1. **First switch the scanner stations from `source` to `channel`**, while the tenant still runs
   0.7.0-alpha.2 or earlier: `import` takes `channel` since 0.6.0-alpha.1, and the value stays the
   same (a scan source is a channel with the same id). Done in this order, intake never stops.
   After the upgrade an importer that still sends `source` is refused with `dms.bad_params`
   (`params.param: "source"`) and stores nothing, so a station that was missed fails loudly
   instead of filing into the module room; whether it keeps the files and sends them again
   depends on the station.
2. **Upgrade the module.** The `upgrade` hook (`from: "0.7.0-alpha.2"`) changes nothing in the
   stock. With the sync the kernel gives the two deprecated profiles their new rights: readers that
   hold `dms:sourceReader` at a channel's room read on as before (documents, images, the channel,
   its fault and refused items); only the deprecated scan-source part of the object they no longer
   read.
3. **Run `upgradeStock`** (a clerk in the module room or `dms:stockResponsible`, until the answer
   has no `more`, as for every version). Its new step `sourceAssignments` replaces every
   assignment of `dms:sourceReader` at the room of a channel the module made by one of
   `dms:channelReader`: the holder is named as a reader of the channel and the module's hook makes
   the new assignment and ends the old one, also one made by hand. The step is safe to run again;
   a second run writes nothing. It leaves the assignments of `dms:sourceAdmin` and those of
   `dms:sourceReader` it cannot replace (at another room, at a frozen channel, of a holder that is
   gone, or of another origin such as the copy of an invited agent or a rule, which only its
   person, a tenant administrator or the kernel may end), counts them (`sourceAssignments.admin`,
   `sourceAssignments.left`) and lists them in `unmigratableIds` of the last answer. A
   `dms:sourceReader` that an administrator assigned by hand to an invited agent counts as made by
   hand: the step names the agent as a reader, and if the kernel refuses the new assignment for the
   agent's account, the step leaves a failure mark for it after three tries; the old assignment
   stays, so no access is lost. Replace it by hand like the others. Replace those
   by hand: assign `dms:channelAdmin` at the module room instead of `dms:sourceAdmin`, name the
   holder of a `dms:sourceReader` as a reader of the right channel (or assign what it needs), then
   end the old assignment (`DELETE /v1/assignments/<id>`).

New scanners are created with `createChannel` (`{"name", "kind": "scanner", "location"?,
"description"?}`) and get their readers by a channel admin at `channelReaders`.

The version also lifts the business nesting limit of unpacking: archives below the fourth level
are stored as loose parts, and only a technical limit of 32 nested archives stays
(`dms.nesting_limit`). Nothing to run for it; its limits are listed with the
[known limits of 0.7.0-alpha.1](#unpacking-on-the-archive) (loose parts below the fourth level, at
most 32 archives).

A tenant coming from a version before 0.6.0 still gets its scan sources made channels by the
lifecycle hook `upgradeChannels`, which stays for that; then it runs `upgradeStock` as above, which
brings the readers over (step `readers`) before it replaces the old assignments. Such a tenant cannot switch
its stations first, because its scan sources only become channels with the upgrade: imports with
`source` work until the upgrade and are refused after it until the stations send `channel`, so plan
a short pause of the intake for the switch.

## Upgrading to 0.7.0-alpha.2

Nothing to run when the tenant is on 0.7.0-alpha.1 already: the `upgrade` hook (`from:
"0.7.0-alpha.1"`) finds nothing to change, and `upgradeStock` has nothing new to bring over. The
version fixes how `upgradeStock` turns the free-text note of an unpacking record of 0.6 into a note
of `dms:UnpackLog`: a known earlier reason (`archive.encrypted`, `archive.limit`) stays the note's
code, any other text (`frozen` included) becomes the code `legacy.note`, and the text itself is not carried over (the
record is deleted by the step, so the text is gone with it). Logs that 0.7.0-alpha.1 already wrote
keep the code they got: such a code is not one of the fixed codes (it may contain `/`, white
space or capitals) and carries at most the name of an entry of the archive; the fix applies to records still to be brought over. A tenant coming from
0.6.0-alpha.5 follows [Upgrading to 0.7.0-alpha.1](#upgrading-to-070-alpha1) below, with this
version.

## Upgrading to 0.7.0-alpha.1

The version follows 0.6.0-alpha.5 (there was no 0.6.0-alpha.6): the kernel runs the module's
`upgrade` hook with `from: "0.6.0-alpha.5"`. It needs **kernel 0.13.0** (the pre-release
0.13.0-alpha.1 counts) and brings three changes: the unpacking lies at the archive itself, the
faults of channels are types of their own, and duplicates are always stored while channels keep
no times.

### Unpacking on the archive

1. **Pause the unpacking drones** (`paused` at their drone configuration) before the sync, and
   deploy drones of the drone contract 0.7.0 (section 9 of [../drones/contract.md](../drones/contract.md))
   before you start them again: the work list `needsUnpack` is gone, unpackers take archives from
   `unpack` (`dms:UnpackPending`) and report failures to the kernel. Old drones lose their
   work list; new drones find nothing against an older `dms`.
   **Let the locks of the old drones expire, too.** Pausing stops new work, but a lock an old drone
   took on an unpacking record (for example one aborted in the middle of an archive) stays until its
   expiry. Such a record holds the step: `upgradeStock` cannot write it and reports it as `open`,
   with its id in `openIds`. Wait until those locks have expired (or run the operation once, wait
   for the expiry, and run it again): a later run brings the records over.
2. **At the sync** the documents gain `dms:UnpackPending`, `dms:UnpackLog` and `archiveSha256`; the
   kernel generates `dms:UnpackPendingFailure`. Nothing is written yet. `dms:UnpackRecord`,
   `dms:UnpackAttempt`, `unpackState` and `archiveRun` stay declared, deprecated.
3. **Run `upgradeStock`** (as `dms:stockResponsible` or a clerk in the module room) until it ends.
   Its steps `archiveHashes`, `openRuns`, `unpackPending` and `unpackLogs` (after the task steps of
   records) turn each unpacking record of an archive that is not frozen into the work type or the
   log at the archive, give the parts the hash of the archive's content where the record tells it,
   and delete the record. **Parts left over from earlier content (`stale` records) are deleted
   automatically** by the step `openRuns`, 50 to an order, those of the current content kept; you
   need no `retry` for them. Records of frozen archives stay, only read (`unpackTypes.frozen`).
   Counts in `unpackTypes`. Records still locked by a drone of the earlier contract are counted
   `open` (`openIds`): run the operation again once their locks have expired. The free-text note
   of a record is not carried over: a known earlier reason (`archive.encrypted`, `archive.limit`)
   becomes a note's code in the log, any other note (`frozen` included) the code `legacy.note` (since 0.7.0-alpha.2;
   0.7.0-alpha.1 took the text up to the first `:` or `;` as the code).
4. **Start the drones again.**

Clerks gain `delete` on `dms:UnpackPending`, `dms:UnpackLog` and `dms:UnpackPendingFailure`:
deleting a document checks every explicit type it carries. With it a clerk may also resolve the
failure of an archive in the kernel's failure list (`retry` or `discard`), which is intended.

**Known limits of 0.7.0-alpha.1:**

- **No atomic unpacking.** Module operations cannot join `/v1/transactions` in kernel 0.13.0, so
  every `addParts` call is an order of its own. Drones check the whole package before their first
  `addParts` and report every business error as a final failure before anything is stored; after
  that only transient failures, and a retry queries first. Still, the parts of a failed attempt
  stay visible until a retry of the drone completes the unpacking. A discard deletes nothing: the
  parts stay under the log with the note `discarded`; only a clerk's `retry` (which starts the
  unpacking again) or deleting the archive removes them.
- **A clerk who detaches the work type discards the unpacking.** Clerks may delete
  `dms:UnpackPending` (needed to delete archives); detaching it directly leaves the log with the
  note `discarded`, the archive is not unpacked, and nothing appears in the failure list. A clerk's
  `retry` starts the unpacking again.
- **A failure for good survives new content.** The kernel alone writes `dms:UnpackPendingFailure`,
  so `dms` cannot take it off when the archive gets new content: the archive is not unpacked again
  until the failure is resolved in the failure list (`GET /v1/failures`).
- **Frozen archives are not unpacked**, and an order that creates an archive and freezes it at once
  is refused (`object.no_freeze`): the work type holds it open. Freeze archives after unpacking.
- **Loose parts below the fourth level.** The kernel nests parts at most four levels below the
  outermost archive; `dms` stores the files of an archive at the fourth level as loose parts, in the
  rooms of the outermost archive. Unlike parts:
  - **Filing the outermost archive into a further room leaves them out of it.** After `file`
    without `from` places the outermost archive in another room, its deep loose parts are not
    visible there until `dms:alignRooms` is called with the id of each archive at the fourth level
    they came from. Since 0.7.0-alpha.21 an archive that leaves a room (`file` with `from`,
    `releaseFromChannel`, `returnToChannel`) takes them along, as its parts and images.
  - **Deleting the outermost archive deletes them a step later.** The kernel does not delete them
    with it; the hook `onGone` deletes them when the archive they came from goes with it, **at most
    50 per archive and call**. Beyond 50 loose parts of one archive the rest stays (readable in its
    rooms) until a clerk runs `dms:sweepRecords`.
  - They take the rights of documents in their rooms, not the archive's, and a lock on an archive
    above does not cover them.
- **At most 32 archives nest.** An archive with 32 archives above it is not unpacked: since
  0.7.0-alpha.7 it gets no work but a `dms:UnpackLog` of its content with the note
  `archive.nesting_limit`. Only work armed otherwise (a clerk's `dms:retry`) fails with
  `dms.nesting_limit` (final). This is a technical limit of replacing and deleting parts, not a
  business one.
- **New content waits for the unpacker.** The unpacker's lock lies on the archive itself (its work
  type is a part of the archive), so writing new content to an archive while it is being unpacked
  is answered `lock.held` until the unpacking ends or the lock expires (`params.expires`). Writers
  wait and repeat; the new content is then handled as usual: the work type moves to the new hash,
  and the next unpacking keeps the parts with the same bytes and replaces the others. Before 0.7.0
  new content did not wait for an unpacker (see 0.6.0-alpha.5 below).

### Faults of channels

At the sync of the tenant the channel gains two types of its own, `dms:ChannelFault` (the run of
errors ingesters report) and `dms:RejectedCases` (items refused for good, which stay until a person
clears them), and the operation `resolveChannel`. The state `failing` and the channel's fields
`failingSince`, `lastErrorAt`, `lastError`, `lastErrorText`, `lastErrorBy`, `errorRun`,
`rejectedCases`, `rejectedOpen` and `lastRejectedAt` are deprecated: still declared, so that the
sync changes no column, but no longer written; a later version removes them.

Run `upgradeStock` after the sync (as `dms:stockResponsible`). Its new step **`channelFaults`**,
before `tasks`, brings each channel with `failing` or one of those fields over in one order: a
`dms:ChannelFault` for a channel that was `failing` or counted errors in a row (at least three
errors for a `failing` one, so that its intake task stays), a `dms:RejectedCases` for refused
items, the fields emptied and `failing` turned into `active`. It reports
`channelFaults: {channels, faults, rejectedCases, activated}`; a second run writes nothing. A
channel the step has not reached yet is brought over by its next `reportChannel`,
`setChannelState`, `resolveChannel` or `import`, so ingesters need no pause. Ingesters need no
change either: a report's answer keeps `state` and `errorRun`, only `state` no longer turns
`failing`. Clients that read `failing`, `lastError` or `errorRun` at the channel read
`dms:ChannelFault` instead.

### Duplicates and channel times

- **Every duplicate is stored.** `import` no longer refuses a file already imported through the
  same channel or scan source (`dms.duplicate`): it stores the document with `duplicateOf`
  pointing to the original. Ingesters that counted on the refusal to drop repeats store them now;
  repeats of one call within 24 hours are still caught by the `Idempotency-Key`. Tell the
  operators of ingesters before the upgrade.
- **Channels keep no times.** `lastImportAt` and `lastSeenAt` of `dms:Channel` and `lastImportAt`
  of `dms:ScanSource` are no longer declared; the sync drops nothing (the values stay in the
  database, unread), and there is nothing to run. The views show the last delivery as the column
  `arrived` of the documents of a channel or scan source. Clients that read these attributes get
  nothing and must not write them (`attribute.unknown`).
- **Imports into one channel are held one after the other** by the kernel's `hold`, which needs
  kernel 0.13.0 and `write` on the channel for the module's carrier (it has it).

## Upgrading to 0.6.0-alpha.5

Nothing to run. At the sync of the tenant documents gain the optional attribute `contentPending`
and both record types `caughtUp`; nothing is written. New content of a document no longer fails
with `lock.held` while a renderer or unpacker works on it (for unpackers only before 0.7.0: since
0.7.0-alpha.1 an unpacker locks the archive itself, see the known limits of 0.7.0-alpha.1): the document is marked
`contentPending`, and the work lists offer its records by the mark until the next drone (or a
clerk's `retry`) catches them up. Renderers and unpackers need no change. Unpackers of
0.6.0-alpha.5 or later can ask `addParts` which files of an archive are there already and upload
only the others (drone contract, section 4); on an older `dms` they get `dms.bad_params` for such a
call and upload everything.

The mark is the module's: a hook `guardDocument` refuses `contentPending` from anyone but the
module's carriers (`dms.document_managed`). Records of a kind a document's new media type no
longer has (a PDF's rendering record after the PDF was replaced by a ZIP) are removed by
`sweepRecords` (its last part, `next: "pending:"`, counted in `deleted`, marks emptied in
`marksCleared`) and by the new step `contentPending` of `upgradeStock`, which reports
`contentPending: {documents, removed, staled, cleared}`; `documents` counts marked documents
looked at (a document handled again after a failed call counts again), `removed` records deleted, `staled` unpacking records set `stale` (the archive is none
any more and still has parts), `cleared` marks emptied. A document whose records still wait for a
drone is left and stays marked. Running the step on a stock without marks writes nothing.
`sweepRecords` writes at most one marked document per call.

**Known limit, intake tasks.** A channel on another module's object (for example a mailbox) that
lies in a room outside the module's rooms gets no intake task when it fails: the module's carrier
may not attach `tasks:Task` there. Error counting, the channel's fault (the state `failing` up to
0.6.0-alpha.5) and the channel views work as usual. A kernel change is planned to lift this.

**Who runs `sweepRecords` and `upgradeStock`, and how to get past a lock.** The module schedules
neither. Today an operator or an agent account with `dms:clerk` in the module room
(`upgradeStock` also `dms:stockResponsible`) calls them through the API, after an upgrade and then
from time to time (a periodic job of the operator's, for example daily); an admin view may call
them later. Each call is one page: call again with `next` until the answer has none. The kernel
has no savepoints yet, so a drone's lock on a record a call means to write fails the whole call:

- `sweepRecords` answers `dms.sweep_locked` (409) with `params.skipped` (the document) and
  `params.next` (the cursor past it). Retry with the same `after` a few times (three is enough;
  a drone's lock is short), then go on with `params.next`. If an answer lacks `params.next`, call
  with the same `after` and `skip: true`: the first marked document that needs a write is passed
  over and named in `skipped`. A skipped document is settled in the next full pass. `skip`
  applies only to the last part (`pending:`) and is ignored in the others. Two records of the same
  kind of one document whose end `document` was ended are not relinked and are looked at by every
  sweep; a clerk's `retry` on the document deletes the second, and the next sweep relinks the
  one left.
- `upgradeStock` answers `dms.upgrade_object_failed` with `params.next`: call again with it; it goes
  on after the object and a later pass tries the object again, so a lock never holds the run up.
  A lock or version conflict counts as open, not as a failure.

## Upgrading to 0.6.0-alpha.4

0. **Install `tasks` 0.7.0-alpha.11 or later first.** It adds an upgrade step that ends `series`,
   `occurrences`, `current` and `currentOf` links of tasks with a role, and refuses such links
   from then on (`tasks.role_not_allowed`, 422). `dms` never sets them; it still ends every link of
   its task before it takes the task off. CI checks the module against `tasks` 0.7.0-alpha.11.
1. **The view `dms:inbox` is now `dms:unfiled`** ("To file", "Zu ordnen"): the same documents
   (without a document date, parts of archives left out) under a name that is not taken for the
   frame's inbox of tasks. **Breaking:** links with `#a=dms:inbox`, file-system paths under the old
   view name and agents that read `dms:inbox` must use `dms:unfiled`.
2. **New operations** `dismiss` and `acceptFailure`, and the attribute `acceptedAt` of
   `dms:UpgradeFailure`: who may call them and what they do is in
   [../tenant-admin/README.md](../tenant-admin/README.md#tasks-since-060-alpha3). The carrier
   `system` now holds `write` on the failure marks as well (it updates a mark's count and
   `acceptedAt`).
3. **Closed tasks are opened again.** `tasks` refuses `done` and `cancelled` on a task with a role;
   a task of `dms` closed under an earlier `tasks` while its object is still open is opened again at
   the next write of the object, or by the step `tasks` of `upgradeStock` (counted in `updated`).
   Run `upgradeStock` once after the upgrade to bring them all in step.
4. **Profiles say who they are for** (`assign`): `channelReader` and `sourceReader` are assigned by
   the module, the drone and carrier profiles are for accounts. Nothing changes in existing
   assignments.
5. Nothing else is written at the sync of the tenant.

## Upgrading to 0.6.0-alpha.3

The pre-release gives the three responsible roles their work as tasks of the module `tasks`
(`tasks:Task`): a failing channel made by `dms` to `dms:intakeResponsible`, a rendering or unpacking
given up to `dms:preparationResponsible`, a final failure mark of `upgradeStock` to
`dms:stockResponsible` (who gets which task: [../tenant-admin/README.md](../tenant-admin/README.md#tasks-since-060-alpha3)).

1. **Install `tasks` 0.7.0-alpha.9 or later first.** `dms` now requires the module `tasks`
   (`requires: ["base", "tasks"]`); without it the tenant does not take the new version. The module
   declaration has no field for the smallest version of a required module: an older `tasks` lacks
   the attribute `role` and its rules (only the carrier of the module whose type the object
   carries sets it), the named filter `tasks:open` without `cancelled`, or the refusal of links
   under tasks with a role. CI checks the module against the catalog of `tasks` 0.7.0-alpha.9
   (0.7.0-alpha.11 since 0.6.0-alpha.4).
2. **At the sync of the tenant** nothing is written: the lifecycle hook attaches no tasks. The
   carrier `system` gains the rights on `tasks:Task` in `dms` and `dms-work`, and the three role
   profiles read and write it there. The records gain `inputSha256`, unpacking records
   `unpackRun` and documents `archiveRun` (all optional; `unpackRun` and `archiveRun` are no
   longer used since 0.7.0-alpha.1).
3. **Run `upgradeStock` soon** (a clerk in the module room, or a holder of
   `dms:stockResponsible`). Until it has run, the content hook tells new content at a record of
   an earlier version through the document's deprecated `contentHash`; that is why the step
   `inputSha256` runs before the step that removes it. The new steps run in this order, each at
   most 50 objects per call, each repeatable (a second run writes nothing):
   1. **`inputSha256`** (parts `inputRenderRecords`, `inputUnpackRecords`) writes into each
      rendering and unpacking record the hash of the content its work is on, bound to the
      record's version. Where the document's `contentHash` (written by the earlier version with
      the work) differs from its current content, the content was replaced before this version:
      the step does what the content hook does for new content (`md` and `mdplain` ended, images
      deleted; since 0.6.0-alpha.5 the document marked `contentPending` and the record filled with
      the earlier hash, so that it catches up with its next drone, instead of the record reset).
      Otherwise it takes the work to be on the current content. Counts in
      `inputSha256`: `renderRecords`, `unpackRecords` (looked at), `filled`, `replaced`,
      `withoutContent` (document gone or without content: left and counted, not as
      unmigratable).
   2. **`contentHash`** removes the deprecated `contentHash` from documents that are not frozen;
      `import` now finds duplicates by the kernel's own content hash. Counts in `contentHash`:
      `cleared`, and `otherMethod` (a key another module wrote: left and counted, not as
      unmigratable). **Only the current version changes**: earlier versions, and backups of them,
      keep the old value; only the kernel's redaction removes it from the history (see
      [Redacting documents](#redacting-documents)).
   3. **`tasks`** (parts `taskChannels`, `taskRenderRecords`, `taskUnpackRecords`, `taskMarks`)
      gives what is open in the stock its task: failing channels whose room `dms` made, records
      given up (no `md`, failed three times at the last stage; an unpacking failed three times)
      and final failure marks. Counts in `tasks`: `channels`, `renderRecords`, `unpackRecords`,
      `marks` (objects looked at), `attached`, `updated` (subject brought up to date), `detached`,
      `foreign` (an open object whose task part has another role: left as it is, no task of `dms`
      beside it), `blocked` (a task of the module with a parent, subtasks or a recurrence: left),
      `denied` (the carrier may not write the task: skipped). Since 0.6.0-alpha.4 a task closed
      under an earlier `tasks` while the object is still open is opened again and counted in
      `updated` (`leftClosed` is gone). A channel that turned failing before this
      version has no `failingSince`; its subject leaves out the "since". A write that fails is
      marked as in every other step.
4. **Known limit until the kernel passes the earlier content hash to the hook `onContent`:** a
   document without any record whose content is replaced keeps its old `md`. Same bytes written
   again no longer restart any work. Parts of an archive's earlier content stay readable until
   the next unpacking reconciles them, or until a clerk acts (`unpackState = stale`, or an
   unpacking given up). More known limits (of the unpacking before 0.7.0-alpha.1; since then see
   [Upgrading to 0.7.0-alpha.1](#upgrading-to-070-alpha1)):
   - The same bytes under a changed media type only reset the rendering record (and end `md`);
     the unpacking record and the parts are not reconciled.
   - After a reconciliation the tree counts of an outermost archive (`unpackTreeParts`,
     `unpackTreeBytes`) may count too little, by at most the subtree that was kept.
   - An unpacking of new content that stops at the limit (`skipped`, `archive.limit`) keeps the
     parts of the earlier content it never reached; the record counts only the parts of its own
     run. A clerk's `retry` clears them.
   - An archive whose content flips from one version to another and back while an unpacker that
     holds no lock is at work can end `ok` with fewer parts. Unpackers hold the record's lock.
   - The names the attach empties and the ends the detach ends follow `tasks:Task` of the pinned
     `tasks` (0.7.0-alpha.11); CI compares them with the pinned catalog.
   - A frozen image of an earlier `md` is kept, not deleted, when the content is replaced
     (`imagesKept` in the hook's answer).
   - Parts left over from an archive that is no longer one (its unpacking record is gone and
     content that is not an archive arrives) are not marked `stale`: no record is there to carry
     the mark. A clerk runs `retry` on the document.
   - A task part from stock older than `tasks` 0.7.0-alpha.5 may hold links of `parent`,
     `subtasks` or the series ends that the carrier can neither see nor write. Taking such a part
     off fails, and the failure aborts the write around it (see item 5). The step `tasks` of
     `upgradeStock` meets such parts and shows each as a failure mark; whoever attached the links
     ends them, then `retryFailed`.
   - A reference of another module whose target is `tasks:Task` and that is linked to a task part
     of `dms` makes taking that part off fail until kernel 0.12.9, which ends a type's links when
     it is detached. Before a detach the module ends the links of the ends `tasks` declares, not
     those of references other modules declare. Once the module requires kernel 0.12.9 (`minKernel`), those unlinks go.
5. **A task write refused by `tasks` fails the operation** (decided). The module writes a task
   right after the write that opens or settles its object, in the same call. Before it, the
   module checks what `tasks` checks: its right to create, write or delete `tasks:Task`, that the
   object carries the module's type, that the task part is its own role's, without a parent,
   subtasks or a recurrence, and it writes `role` only when it attaches. A refusal after these
   checks is unexpected; if it comes, the kernel takes back the whole call: the error report of
   `reportChannel`, the result of `render`, `finishUnpack` or `addParts`, or the step of
   `upgradeStock` is not stored, and the operation answers with the error of `tasks`. Repeat the
   call once the cause is fixed. A kernel feature that lets a module run an order whose failure
   it can catch (a sub-order) would let the module keep the result and skip the task; until
   then, a detach is made the same way.

## Upgrading from 0.4

A tenant that ran an earlier version of `dms` gets its stock brought over by the operation
`upgradeStock` (`POST /v1/modules/dms/ops/upgradeStock`), called by a clerk in the module room
(profile `dms:clerk` at the room `dms` or above). The module declares no lifecycle hook for this on
purpose: a hook runs in the one order that records the new version, under that order's time limit,
and a large stock would keep the version from coming in at all. Each call of `upgradeStock` is an
order of its own instead.

**Sequence.**

1. Stop the renderers and unpackers, or let their locks expire, and keep people and other
   modules from holding locks on documents and binders of `dms` while it runs (an office session
   holds one, for example). A lock is no failure, though: a lock on a document, binder or record
   a call writes makes that call fail with `dms.upgrade_object_failed`, nothing of the call is
   written, and `params.next` of the error goes on after the object; call again with it. The
   object stays open and the next pass tries it again; nothing is marked. A lock on a binder
   leaves the binder open as a whole. The run goes in passes (a pass after the first retries only
   the steps that left objects open) and ends at a pass that left objects open but made no
   progress, or after ten passes; an object still locked then is listed in the last answer as
   open (`open`, the first 50 in `openIds`), and a later run takes it up. Objects a step finds but
   cannot bring over (a frozen mail with an old record, for example) are listed as
   `unmigratable` (`unmigratableIds`); they need no action. Any other error is a real failure: the
   next call counts it at the object's mark (`dms:UpgradeFailure` with `tries`); after three
   the object is passed over for good and listed in `failed` and `failedIds`. Should writing the
   mark fail (`dms.upgrade_mark_failed`), call again with its `params.next`: the object stays
   open without a mark. A `next` of 0.5.1 is refused (`dms.bad_params`): start again with `{}`.
   A `next` of 0.5.2 is taken as it is.

   **Large stocks: leave `mdplain` for later.** The step for `mdplain` reads two texts per
   document and, where the stored `mdplain` differs from the new cut, writes it, which updates
   the full-text index; on a stock of hundreds of thousands of documents it takes hours.
   `mdplain` from 0.4.3 stays usable meanwhile. Run the upgrade with `{"skipMdplain": true}`
   first: every step but `mdplain` runs. Later, in the background, run `{"only": "mdplain"}` to
   bring `mdplain` in step (at most 10 documents and 2 MiB of texts per call). Both options are
   carried in `next`. A paused run can be switched: call with its `next` and `skipMdplain: true`
   (it goes on at the next step) or `only: "mdplain"`. With `only`, a `next` that stands in the
   step for `mdplain` goes on from its position there; a `next` before that step starts it from
   the beginning, and one after it goes to the report. To catch up all of `mdplain`, start
   `{"only": "mdplain"}` without `next`. A stored `mdplain` that differs from the cut only in line endings, a byte order mark or
   white space at line ends and blank lines is not written again.
2. Install the new version and start the server. The module's operations are open at once.
3. Call `upgradeStock` with `{}`, then with `{"next": <next of the answer>}` as long as the answer
   has `more: true` (with `skipMdplain` or `only` as above for large stocks). Each call handles at
   most 50 objects (10 in the step for `mdplain`, which reads no further document after 2 MiB of
   `md` and `mdplain`) and ends after about 4 s of wall time once it has handled one. The steps,
   in this order:
   1. the rendering records attached by earlier versions (`dms:Rendition`) become
      `dms:RenderRecord` objects in the work room, and the old ones are detached; a mail, or a
      document whose media type no tool family handles, gets no new record (`withoutRecord`);
   2. the unpacking records (`dms:UnpackAttempt`) and `unpackState` become `dms:UnpackRecord`
      objects (`waiting` stays, `started` without an attempt becomes `stale`);
   3. documents without a record get one: those without `md` whose media type a tool family
      handles, archives, and PDFs and images with `md` (`mdNote = "stage unknown"`);
   4. `mdplain` is cut again from every `md` and written where it differs (only in white space,
      line endings or a byte order mark counts as no difference);
   5. documents filed into a binder through `concerns` are linked at the binder's `items`, and
      the link `concerns` is ended; a large binder takes several calls, and `next` then names
      the binder and the position in it.
4. Start the renderers and unpackers again (with the changes in
   [Coming from 0.4.3](#coming-from-043)). Archives marked `stale` wait for a clerk's `retry`.

**While it runs.** A document not reached yet works as under the earlier version, except that it
is in no work list until it has a record (a clerk's `retry` gives it one at once), and documents
filed through `concerns` show in the view `binders` only once their binder is reached. Renderers
and unpackers may run again before the stock is through; they just do not see the documents not
reached yet.

**Repeatable.** Each step looks at the target state before it writes; calling `upgradeStock`
from the beginning over a stock already brought over writes nothing. Run it once more after a
later upgrade if in doubt.

**Open and failed objects.** Open objects need nothing but another run once their locks are
released. Objects marked for good (three real failures) are passed over by every later run. Once
the cause is gone, run `upgradeStock` with `{"retryFailed": true}` and then with `next` as before:
it deletes the marks first and tries those objects again; one that fails again is counted again. `retryFailed` counts only in the first call of a run: given together with `next`
it is ignored. The marks are readable by clerks:
`GET /v1/types/dms:UpgradeFailure/objects` (attributes `objectId`, `step`, `cause`, `tries`; the
time is the mark's creation time; `where=tries >= 3` for the final ones). Deleting a document deletes its marks; a mark of a deleted binder
stays until the next run with `retryFailed`.

**Frozen stock.** A document frozen before the upgrade keeps its old record, its `unpackState`
and its links `concerns` for good: they cannot be removed from a frozen document. It gets its new
record all the same, and no work list reads the old one. It is put into its binders' `items` and
keeps the old link. **A binder frozen under 0.4.3 stays frozen**: nothing can be linked at its
`items`, so its documents stay at `concerns`. The view `binders` does not show them;
they are reachable at the binder's end `documents` (`GET /v1/objects/<binder id>/ends/documents`).
Each answer counts all of this (`frozenSkipped`).

**Stock and docling.** `upgradeStock` marks the records of PDFs that already have `md` from their
text layer (any outcome), of PDFs and images with `md` from OCR judged `ok` or `poor`, and those of PDFs and images
with `md` but no earlier record, with `doclingBacklog = true`. They are the backlog
(`@dms:needsMdDoclingBacklog`): a docling renderer takes them only while no current work is
waiting (see [How the backlog runs](#how-the-backlog-runs)). Records that failed three times come
over unchanged and stay out of the lists; a clerk starts them again with `retry`.

**Size and duration.** Each call is one order under the kernel's time limit for an order (10 s).
A call that exceeds it is taken back whole (nothing half written), and the same `next` meets the
same work again. Every step finds its work by a search for what is not brought over yet, so a
stock already brought over costs few calls; only the step for `mdplain` reads every document that
has `md` (whether `mdplain` differs is no search), at most 10 documents per call. A pass after the
first runs only the steps that left objects open.

Measured: on a test tenant, calls of 50 objects took about 0.3 to 0.7 s each (at most 0.72 s in a
run over 600 documents in 30 calls). On a large stock of mails the step for `mdplain` as it was
before 0.5.3 (50 documents per call, no time budget) took a median of 10.6 s per call, and calls
ran into the time limit, because rewriting `mdplain` updates the kernel's text and search indexes.
That is why 0.5.3 cuts that step into sections of 10 documents, ends every call after 4 s and
offers `skipMdplain`. With `skipMdplain`, a paused run on that stock finished in one call.

**Checking the result.** Each answer carries the counters of its call; add them up. Afterwards:

- `GET /v1/types/dms:Rendition/objects` and `GET /v1/types/dms:UnpackAttempt/objects` list the
  documents that still carry an old record: only frozen documents should be left;
- `GET /v1/types/dms:RenderRecord/objects?where=@dms:needsMdDoclingBacklog` lists the backlog,
  `GET /v1/types/dms:UnpackPending/objects?where=@dms:unpack` the archives to unpack (since
  0.7.0), `GET /v1/failures` those whose unpacking failed for good;
- the view `binders` lists the documents of each binder; a binder that shows fewer than its end
  `documents` holds was frozen.

## Coming from 0.4.3

1. **Old assignments of `sourceReader`.** Assignments made for 0.4.3 name no room. They now act at
   the empty placeholder room `dms-nobody` and silently read nothing. End them
   (`GET /v1/assignments?carrier=<id>`, `DELETE /v1/assignments/<id>`) and assign
   `dms:sourceReader` again at the room of each scan source (see
   [../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)).
2. **Finding a source's room and readers.** The object view (`GET /v1/objects/<source id>`) shows
   no ends; ask them one by one: `GET /v1/objects/<source id>/ends/room` answers the source's room,
   `GET /v1/objects/<source id>/ends/readers` the accounts and groups meant to read it (for many
   sources at once: `POST /v1/objects/batch` with `"references": true`). The source lies in its own
   room, so the `rooms` field of its object view names that room as well. Assign each reader at
   that room.
3. **Sources below other sources.** 0.4.3 let `createScanSource` put a source's room below another
   room, also below another source's room. Rights act downwards: an assignment at the upper room
   also reads the documents of the lower source. Check the room tree
   (`GET /v1/rooms/<id>/children`) before assigning.
4. **Workers.** Renderers and unpackers send `ticket` instead of `upload` (in `images[]` and
   `parts[]`), from the kernel's upload route (`POST /v1/upload-tokens`, then the upload URL; see
   [../developer/operations.md](../developer/operations.md#files-and-tickets)). They lock records
   instead of documents, `render` requires `contentHash`, and `render` and `finishUnpack` refuse
   `mdplain` (see [../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md)).
5. **Scripts that moved documents.** `place`, `move` and `remove` in orders, and
   `POST /v1/objects/{id}/move`, give a clerk `rights.denied` now. Call the operation `dms:file`
   instead.
6. **Documents of a source filed elsewhere.** Documents of a source that were filed into other
   rooms under 0.4.3 are no longer read by the source's readers: the right now acts only in the
   source's room. In this version no document leaves a source room either (`file` refuses it as
   `from`). Assign the readers at those other rooms too, where they should keep reading.
7. **Importers that named a source room as `room`.** An importer that called `import` with `room`
   set to a source's room instead of `source` now gets `dms.reserved_room` (409). Pass the source's
   id as `source`.

## Redacting documents

The kernel's redaction (`i3cm-server redact` or `POST /v1/operator/tenants/{id}/redact`) replaces
values of one object in every version. For a document of `dms`:

- **It runs no hook of the module** and **freezes the document and its parts afterwards** (the
  parts of an archive, bound by `container`, are frozen with it). From then on nothing can change
  or delete them, `dms` included: no new rendering, no new records, no deletion. Name everything
  that must go in the redaction request (or requests) at once.
- **Name the derived texts** `dms:md` and `dms:mdplain` in `texts` (`null` removes them): they are
  taken from the content and keep the old wording otherwise, readable and searchable.
- **Name `dms:Document.contentHash`** in `attributes` (`null`, or `sha256:<hex>` of the
  replacement) for every document stored before 0.6.0-alpha.3. Earlier versions kept the duplicate
  key there, a copy of the content's hash that the redaction does not rewrite. Since 0.6.0-alpha.3
  the module writes it no more and finds duplicates by the kernel's own content hash
  (`_content.sha256`), which the redaction rewrites. The step `contentHash` of `upgradeStock`
  removes the attribute from the current version of documents that are not frozen; **earlier
  versions, and backups of them, keep the old value**, and only the redaction removes it from the
  history. Until that step has run, and always for frozen documents, the current version carries
  it as well.
- **Name `inputSha256` at the document's records** (`dms:RenderRecord` and `dms:UnpackRecord`,
  found by `documentId`; objects of their own, redacted separately): since 0.6.0-alpha.3 it holds
  the hash of the content their work is on. This is interim: once the kernel passes the earlier
  hash to the content hook (planned for kernel 0.12.9), the module drops the field.
- **Images and archive parts are objects of their own.** The images rendered from the document,
  the parts taken out of an archive, and the loose images and parts of a frozen document each carry
  content or text taken from the document: redact or delete them separately. Find them at the
  document's ends `images`, `parts`, `looseImages` and `looseParts`. Delete them before the
  redaction freezes the document: a part of a frozen archive cannot be deleted afterwards.

## Installing

The module is a package `dms-<version>.tar.gz`: the compiled catalog of the declarative part, the
UI template and the WebAssembly component. It is installed like any module (see the kernel's
operator documentation on tenants and modules): from the registry with
`i3cm-server module install dms@<version> --registry <url or file>`, or from a package file with
its signature `<file>.sig` next to it. In production, packages must be signed. Development
instances also accept unsigned packages.

A new version is in force after the next start of the server. The kernel then brings every tenant
to it in a background sync; until then the tenant answers `503 tenant.syncing`.

## What the module needs

- **No configuration of its own.** It reads no settings and opens no connections.
- **The module `tasks`, 0.7.0-alpha.11 or later** (since 0.6.0-alpha.4; 0.7.0-alpha.9 for 0.6.0-alpha.3): the work of the responsible
  roles is attached as tasks.
- **Its rooms.** The module room `dms`, the work room `dms-work` and the empty placeholder room
  `dms-nobody` are created by the kernel for the module in every tenant. If `dms` is missing, operations fail with `dms.no_module_room`. Nothing belongs in
  `dms-nobody` (see [../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)).
- **Agents for the content.** Without renderers documents are stored and found by title, date and
  sender, but not by their text. Without unpackers archives stay closed. Give each agent an account
  with the profile `dms:renderer` or `dms:unpacker` (see
  [../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md)).
- **Time for large archives.** New content of an archive deletes at most 50 of its parts in the
  same order, the innermost first. Parts left over mark the archive's record `stale`; a clerk
  clears them with `retry` (50 per call), and until then the archive is not unpacked again.
  Deleting an archive with thousands of parts in one order may exceed the order's time limit:
  empty it with `retry` first.
- **Locks.** Deleting a document fails with `lock.held` while a renderer or unpacker holds the lock
  on its record; locks expire.
- **docling renders every PDF and image** and does its own OCR; there is no OCR stage, and a
  renderer that reports the stage `ocr` is refused (`dms.bad_stage`). The text layer gives a PDF
  a provisional text quickly; a docling renderer then renders it once more and replaces `md` when
  it succeeds. Run one docling renderer (or more); without it, images and scans stay without
  text, and other PDFs keep the provisional text of their text layer, which is searchable.

## How the backlog runs

docling after an earlier stage has two work lists. `needsMdDoclingAfter` holds the current work:
documents rendered since this version, whose `md` came from their text layer (or from OCR of an
earlier version).
`needsMdDoclingBacklog` holds the backlog: documents that already had `md` before, marked
`doclingBacklog` at their record when the tenant is upgraded (see
[Upgrading from 0.4](#upgrading-from-04)).

- **New documents come first.** A docling renderer takes from the backlog only while the current
  list is empty. The backlog therefore runs in every idle time and pauses whenever new documents
  arrive; nothing has to be scheduled.
- **No rate limit in the module.** The module does not limit how many documents per hour go
  through docling. The load is limited by the renderer: run it with as many documents at once as
  the machine can carry. A large mail archive may take days; search works all the time on the
  earlier text.
- **Frozen documents.** A frozen document gets the new `md` of docling (a derived text) and its
  images as loose images, which replace the loose images of the earlier `md`.
- **Each document once.** docling leaves a document's `md` alone unless it succeeds. A document
  leaves both lists after docling tried it (`ok`, `poor`, `empty`, `skipped`) or failed three
  times; the view `rendering` shows `doclingOutcome`, `doclingTries` and `doclingNote` (tool and
  note of the last try without `ok`, so a third failure shows its reason).
- **One document now.** A clerk's `retry` (`what: "render"`) resets a document, the backlog mark
  included: it runs through the ladder again like a new document and then reaches docling through
  the current list.

## Watching it

The views change in 0.6.0 (see [../planned.md](../planned.md)):

- The view `rendering` shows rendering records by outcome and tool family, each with its
  document. `untextured` shows the records of documents that are still waiting for `md`.
- A document that failed three times with one tool family leaves its list. It stays visible in
  `rendering` with outcome `failed`.
- The records in `rendering` also show docling after an earlier stage: `doclingOutcome`,
  `doclingTries`, `doclingNote` and the backlog mark `doclingBacklog`. To see how much is left,
  count the records of `@dms:needsMdDoclingAfter` and `@dms:needsMdDoclingBacklog`.

## Building from source

```sh
cd ops
cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

The declarative part is checked with the kernel's `typecat check`. Every push runs lint, `typecat`,
clippy, build and tests in continuous integration.
