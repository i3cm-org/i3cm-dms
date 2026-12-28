# Pending kernel API (rooms with kinds, seats and folders)

Version 0.8.0 of `dms` is written against the kernel's design for rooms with kinds, seats and
folders before any kernel tag offers it. This page lists every interface the module relies on and
whether the kernel has confirmed it. Each entry names where the module relies on it.
Until then the package loads on no kernel: `minKernel` and the version `0.8.0-alpha.1` are
placeholders, and the kernel features `room-kinds`, `seats` and `folders` are named in
`kernelFeatures`.

## Host functions (WIT, `ops/wit/module.wit`, block "PENDING KERNEL API")

| Function | Shape | State | Used by |
|---|---|---|---|
| `seat-holders` | `seat-holders(room: string, seat: option<string>) -> result<string, string>`; JSON `{"seats": [{"name": <seat>, "holders": [{"id", "type"}]}]}`, `type` `account` or `group`; with `seat` only that seat; holders only as far as the handle reads them; a room without a kind has no seats | confirmed by the kernel | `setChannelReaders` (current holders, idempotence, answer: the holders' ids) |
| `may-caller` | `may-caller(id: string, art: string) -> result<bool, string>`; the rights of the caller of the operation, in every operation that runs for a caller: the ones the kernel starts (an upload into a folder) and the ones a user interface calls directly (the operation of a seat, `setChannelReaders`); answers only for objects the handle may read, else `false` | confirmed by the kernel; that it also holds for operations called directly is an assumption, to be confirmed by the kernel's owner | `intoBinder` (`create@dms:Document` per room, `read` of the new document and of a duplicate's original), `setChannelReaders` (`read` of the holder) |

There is no host function telling whether the caller is an agent a person invited (a delegated
account); the module does not ask. The kernel refuses `seat` and `unseat` in an order such an
agent started (`grant.reserved`, reason `delegated`), and `setChannelReaders` passes that refusal
on unchanged. A change that writes nothing (seating a holder already seated, unseating one not
seated) orders no `seat` or `unseat` and so is not refused. Confirmed by the kernel.

## Orders

| Operation | Shape | State | Used by |
|---|---|---|---|
| `seat` | `{"op": "seat", "room", "seat", "holder"}`; idempotent; refused for an agent a person invited (`grant.reserved`, reason `delegated`) | confirmed | `setChannelReaders` (as `system`) |
| `unseat` | `{"op": "unseat", "room", "seat", "holder"}`; `seat.not_holder` for a holder not seated; refused for an agent a person invited like `seat` | confirmed | `setChannelReaders` (as `system`) |
| create a room with a kind | `{"op": "create", "room": <parent>, "types": {"base:Room": {"name", "kind": "dms:channel"}}}` | confirmed | `createChannel` (as `rooms`) |
| set the kind of an existing room | `{"op": "update", "id": <room>, "types": {"base:Room": {"kind": "dms:channel"}}}`, once, only in the carrier's `upgrade` hook, by the carrier with `create@base:Room` at the parent | confirmed | `upgradeChannels` (as `rooms`, `hookOnly`) |
| file into a folder | `{"op": "link", "reference": "base:Folder.items", "from": <folder>, "to": <object>}` | as assumed | `intoBinder` (as `system`) |

## Declarations (`i3cm/module.ts`, `i3cm/types/documents.ts`)

- `roomKinds: [{name, title, serves: {type, via}, seats: [{name, title, profiles, fill, operation?, operationTitle?}]}]`.
- `folderTypes: [{type, accepts, itemsFrom, nameFrom, upload}]`.
- `kernelOnly: true` on an operation (`intoBinder`): callable only by the kernel; the caller is
  in the context of the call, not in its input. Confirmed.
- Hooks `{type, on: "place" | "remove", phase: "before", op}`; input `{object, room, by, on}`, all
  ids; `by`, the acting account, is always set, and `guardPlacement` decides by it (a call
  without `by` is refused as a bad parameter). Confirmed.
- Decorator `@seat(kind, seat)` on `dms:Channel.channelReaders`; `seat` exported by `@i3cm/lib`.
  Confirmed.
- `base:Folder` exported by `@i3cm/base`, with `items`, `name` (from `base:Structure`) and the
  reverse end `_folders` on every type. Confirmed.
- Seat profiles without a fixed room (`readsChannel`, `readsEInvoices`).
- `grant` on `base:GroupMembership` at the module room for the carrier `system`, to seat.
- Kernel features `room-kinds`, `seats`, `folders` (`GET /v1/version`): `folders` is offered on
  the kernel's development line; `room-kinds` and `seats` follow. All three stay declared in
  `kernelFeatures`.

## Known warnings

`typecat check` warns with `operation.grants_without_human` about every operation that
impersonates a carrier whose profiles carry `grant` and that is neither `humanOnly` nor
`hookOnly`. Since 0.8.0 the carrier `system` holds `grant` on `base:GroupMembership` at the module
room (profile `keeper`), which the kernel asks for `seat` and `unseat`. So every such operation
that impersonates `system` is warned about:

`import`, `render`, `addParts`, `finishUnpack`, `finishEInvoice`, `createChannel`,
`setChannelState`, `reportChannel`, `resolveChannel`, `myChannels`, `mayIngest`, `adoptChannel`,
`file`, `releaseFromChannel`, `returnToChannel`, `releaseChannel`, `retry`, `dismiss`,
`sweepRecords`, `alignRooms`, `upgradeStock`, `acceptFailure`, `deleteChannel`,
`setChannelReaders`, `intoBinder`.

The operations marked `hookOnly` (`onContent`, `onText`, `onGone`, `onCloned`,
`onUnpackDetached`, `upgradeChannels`, `guardPlacement`, `guardChannel`, `guardDocument` and the
others) are left out by typecat. Only `setChannelReaders` uses the right: it orders `seat` and
`unseat`, which the kernel refuses for an agent a person invited (`grant.reserved`, reason
`delegated`); no other operation seats, assigns, adds members or creates accounts or tokens. The
carrier design is kept for now; a carrier of its own for seating (holding only the `grant`) would
leave the warning on `setChannelReaders` alone.

## What the kernel at 0.13.0-beta.3 refuses only because of this

- typecat and the catalog check: unknown exports `roomKinds` and `folderTypes`, the unknown
  decorator `@seat`, `base:Folder` as a supertype, `kernelOnly` on an operation, hooks on
  `place` and `remove`, the features in `kernelFeatures`.
- The component imports the two functions above, which the kernel does not link: it cannot be
  instantiated on 0.13.0-beta.3.
