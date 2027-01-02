# Kernel interfaces for rooms with kinds, seats and folders

Version 0.8.0 of `dms` uses the kernel's rooms with kinds, seats and folders, which kernel
0.13.0-beta.5 offers (features `folders`, `room-kinds` and `seats` in `GET /v1/version`; the move
of existing binders under `folder-supertype`; the query key `room` under `query-room`), and since
0.8.0-alpha.4 the question whether a room is protected against writing, which kernel 0.13.0-beta.6
offers (feature `host-room-protection`). The package names these features in
`kernelFeatures`; a kernel without them refuses it (`module.kernel_feature_missing`), and
`minKernel` is 0.13.0-beta.6. This page lists every interface the
module relies on as the kernel offers it, and what the kernel does not offer yet.

## Host functions (WIT `i3cm:module@0.13.0`, feature `seats`)

`ops/wit/module.wit` is the kernel's copy from its development line.

| Function | Shape | Used by |
|---|---|---|
| `seat-holders` | `seat-holders(room, seat?)` → JSON `{"seats": [{"name", "holders": [{"id", "type"}]}]}`, `type` `account` or `group`; with `seat` only that seat (`seat.unknown` otherwise); a room the handle's identity cannot read is `object.not_found`; the holders are named whether or not the handle reads them; a room without a kind has no seats | `setChannelReaders` (current holders, idempotence, answer), `upgradeChannels` (holders seated already) |
| `may-caller` | `may-caller(id, art)` → `may` for the person whose request started the operation, asked only of objects the handle's identity reads; `false` for others and in a frame no person's request started (hooks, schedules, calls from another module) | `setChannelReaders` (`read` of the holder), `intoBinder` |
| `seats-of` | the seats a carrier holds | not used |
| `room-protection` (feature `host-room-protection`, kernel 0.13.0-beta.6) | `room-protection(room)` → JSON `{"id", "protected", "protectedAt", "protectedBy", "_may": {"protect"}}` as `GET /v1/rooms/{id}` answers it for the handle's identity, read in the open order; `protectedBy` the nearest protected room on the path; `room.unknown` for a room the identity neither reads nor may protect | the operations that write, after one of their own checks refused (they answer `room.protected` then: `file`, `alignRooms`, `import`, `setChannelReaders`, `deleteChannel`, `render`, `addParts`, `finishUnpack`, `finishEInvoice`), asked as the caller, then as the carrier; `upgradeChannels` before each write, to pass over protected channel rooms; the steps `catchUpChannels`, `catchUpSeats` and `catchUpReaders` of `upgradeStock`, which catch up what the update passed over |

## Orders

| Operation | Shape | Used by |
|---|---|---|
| `seat` | `{"op": "seat", "room", "seat", "holder"}`; seating again changes nothing | `setChannelReaders`, `upgradeChannels` (as `system`) |
| `unseat` | `{"op": "unseat", "room", "seat", "holder"}`; `seat.not_holder` for a holder not seated | `setChannelReaders` (as `system`) |
| create a room with a kind | `{"op": "create", "room": <parent>, "types": {"base:Room": {"name", "kind": "dms:channel"}}}`, by a carrier of the module (`room.kind_foreign` otherwise) | `createChannel` (as `rooms`) |
| give an existing room its kind | `{"op": "update", "id": <room>, "types": {"base:Room": {"kind": "dms:channel"}}}`, once, in the module's lifecycle hooks; with the feature `room-kind-later` (kernel 0.13.0-beta.7) also outside them, by the carrier that created the room (outside a hook `room.kind_fixed` for everyone else: persons, a guardian, the module's code as its caller, another carrier of the module; a room keeps a kind once set, `room.kind_fixed`; code of another module gets `room.kind_foreign`, in a hook and outside one; the room's protection holds in a hook as well, `room.protected`, art `write`); naming the kind a room has writes nothing | `upgradeChannels` (as `rooms`); the step `catchUpSeats` of `upgradeStock` with `roomKindLater` (as `rooms`, which created the module's channel rooms; checked before the write) |
| end a former reader assignment | `{"op": "delete", "id": <assignment>}` of `dms:channelReader` or `dms:sourceReader`, after its holder is seated in an earlier order of the same section | `upgradeChannels` (as `readers`) |
| file into a folder | `{"op": "link", "reference": "base:Folder.items", "from": <folder>, "to": <object>}` | `intoBinder` (as `system`) |

Who seats: `grant` on `base:GroupMembership` at the room and the limits of granting over the
seat's profiles; a seat with `fill: "operation"` only the module's code as its carrier
(`seat.operation_only` otherwise). An order of an agent a person invited seats and unseats nobody
(`grant.reserved`, reason `delegated`), and `may-caller` is always false for such a caller, so
`setChannelReaders` refuses it before any order (`object.not_found` for the holder). A holder the
seating identity cannot read is `object.not_found` (the kernel checks reading first, so nothing
leaks); the account of an invited agent lies in a park room nobody reads, so such an agent never
holds a seat. `seat.holder_invalid` with reason `delegated` is only for a readable account an
agent acts for. A group cannot hold a seat whose profiles are for
accounts (`seat.holder_invalid`, reason `assign`): the seat `einvoiceProcessor` (up to 0.8.0-alpha.4 `einvoice`) takes accounts only. The
seat `recipients` (up to 0.8.0-alpha.4 `readers`) takes persons and groups: `readsChannel` keeps the default `assign: "person"`
(`assign` knows `person`, `account` and `data`, no value for groups).

## Declarations (`i3cm/module.ts`, `i3cm/types/documents.ts`)

- `roomKinds: RoomKindDef[]`: `{name, title, serves: {type, via}, seats: [{name, title,
  profiles, fill, operation?, operationTitle?}]}`; `serves.via` a reference to one `base:Room`.
- `folderTypes: FolderTypeDef[]`: `{type, accepts, itemsFrom, nameFrom, upload}`. `itemsFrom` and
  `nameFrom` name what `dms:Binder` stored up to 0.7 (both no longer declared), for the move of
  existing binders; `upload` is kept by the kernel for later use. Other fields are refused
  (`folderTypes.bad_definition`).
- `kernelOnly: true` on `intoBinder`: no hook or schedule runs it, and it is no data source.
- `@seat("channel", "readers")` on `dms:Channel.channelReaders`, an optional list of
  `base:Carrier` (`seat.bad_derived` otherwise); `seat` from `@i3cm/lib`.
- `dms:Binder extends Folder` (`@i3cm/base`): `name` from `base:Structure`, `items` with the
  reverse end `_folders` on every type; `folderTypes` names `itemsFrom: "items"` and `nameFrom:
  "name"`, which the module sync (feature `folder-supertype`) moves for existing binders: report
  `types.supertype_added {objects, frozen, items, names}`, items unordered and each once, links to
  documents deleted before dropped except in frozen binders, `folder.attach_room` for a binder
  that is a room (none is).
- Seat profiles `readsChannel` and `readsEInvoices` without a fixed room and no `data` profiles
  (`seat.profile_fixed_room` otherwise).
- `grant` on `base:GroupMembership` at the module room for the carrier `system`, to seat.

## Readers of 0.7 and `adopt` (feature `seat-adopt`)

The update seats the readers of 0.7 with `seat` and ends their former assignments, in the hook
`upgradeChannels` (see the CHANGELOG, "Update from 0.7"). The kernel's `{"op": "adopt", "room",
"seat", "group"}` does not fit that stock, so the module does not name `seat-adopt`:

- `adopt` turns one group lying in the room into the seat group; its members become the holders.
  A reader of 0.7 is an account or a group holding its own assignment of `dms:channelReader` at
  the room; there is no group whose members are the readers. Adopting a reader group would make
  that tenant group the kernel's seat group (renamed, its memberships the kernel's), and its
  members, not the group, the holders.
- `adopt` wants the group's assignments to be exactly the seat's profiles at the room
  (`seat.adopt_mismatch`, reason `assignments`): `dms:readsChannel`, while the stock holds
  `dms:channelReader` (or `dms:sourceReader`); a reader group usually holds further assignments
  and lies elsewhere (reasons `room`, `member`).
- Building a group to adopt (create it in the room, give it `dms:readsChannel` there, add every
  reader as a member, adopt) would need `create` on `base:Group` and `grant` on `base:Assignment`
  for the carrier, and gives nothing over seating each reader, which the carrier may already.

What would make `adopt` fit: a form that takes the holders of a profile's assignments at the room
(`{"op": "adopt", "room", "seat", "profile": "dms:channelReader"}`), seats each holder and ends
those assignments in one step, with the seat's profiles replacing the former profile (or a seat
declaration that names the profiles it replaces). Seating before ending, in one section, already
leaves no step without the right, so the module needs no such form.

## Answers of lifecycle hooks

| What | Used by |
|---|---|
| A place for the answer of a lifecycle hook: a field `report` (counts and short notes, at most 16 KiB serialized, else replaced by `{"truncated": true, "bytes": n}`) that the kernel logs at `info` once the order is committed and puts into the sync report as `modules.<name> = {hook, from, to, report}` (an activation answers it as `hookReport`); only the report of the last answer (without `more`) counts. Kernel 0.13.0-beta.7, feature `hook-report` in `GET /v1/version` | `upgradeChannels` (since 0.8.0-alpha.7): its last answer carries `report {channels, kinds, seats, readers}`, the counts of this run summed over its sections, without ids. Filled on every kernel; an earlier one ignores the field |

## Not offered by the kernel yet

| What | Effect on the module |
|---|---|
| Hooks on `place` and `remove` (refused by the module check, `hook.invalid`) | `guardPlacement` is written and tested but not declared; moves past `file` follow the kernel's rights alone, as up to 0.7 |
| Uploads into folders | `intoBinder` is declared (`upload` of the folder type) but not called |
| Compartments in folders moved from an earlier version (announced for 0.13.0-beta.6) | none: `dms:Binder` declares no compartments |
| Rights of rooms without a type | not used |
| FUSE for folders | not used |

## Known warnings

`typecat check` warns with `operation.grants_without_human` about every operation that
impersonates a carrier whose profiles carry `grant` and that is neither `humanOnly` nor
`hookOnly`. Since 0.8.0 the carrier `system` holds `grant` on `base:GroupMembership` at the module
room (profile `keeper`), which the kernel asks for `seat` and `unseat`. So every such operation
that impersonates `system` is warned about. Only `setChannelReaders` and the lifecycle hook `upgradeChannels` (`hookOnly`, not warned about) use the right; no other
operation seats, assigns, adds members or creates accounts or tokens. A carrier of its own for
seating (holding only the `grant`) would leave the warning on `setChannelReaders` alone.
`deleteChannel` also impersonates the deprecated carrier `readers` (profile `readerGrantor`,
`grant` on `base:Assignment`), only to end the reader assignments of 0.7 the update kept at the
channel's room; it makes none.
