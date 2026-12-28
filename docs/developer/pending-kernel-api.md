# Pending kernel API (rooms with kinds, seats and folders)

Version 0.8.0 of `dms` is written against the kernel's design for rooms with kinds, seats and
folders before any kernel tag offers it. This page lists every interface the module assumes, so
that it can be reconciled when the kernel lands. Each entry names where the module relies on it.
Until then the package loads on no kernel: `minKernel` and the version `0.8.0-alpha.1` are
placeholders, and the kernel features `room-kinds`, `seats` and `folders` are named in
`kernelFeatures`.

## Host functions (WIT, `ops/wit/module.wit`, block "PENDING KERNEL API")

| Function | Shape assumed | Used by |
|---|---|---|
| `seat-holders` | `seat-holders(room: string, seat: option<string>) -> result<string, string>`; JSON `[{"seat", "holders": [id]}]`, holders only as far as the handle reads them; a room without a kind has none | `setChannelReaders` (current holders, idempotence, answer) |
| `may-caller` | `may-caller(id: string, art: string) -> result<bool, string>`; the rights of the caller on whose behalf the kernel started the operation; `false` for objects the handle cannot read | `intoBinder` (`create@dms:Document` per room, `read` of the new document and of a duplicate's original), `setChannelReaders` (`read` of the holder) |
| `caller-delegated` | `caller-delegated() -> bool`; whether the handle acts for an agent a person invited | `setChannelReaders` refuses such a caller before the kernel would refuse `seat` and `unseat` |

`caller-delegated` is not named in the kernel's design; the design only says that the kernel
refuses `seat` and `unseat` for such an order (`grant.reserved`, reason `delegated`). Without the
function the operation would leave that refusal to the kernel.

`may-caller` is named for operations the kernel starts on behalf of a caller (an upload, the
operations of a folder). `setChannelReaders` is also the operation of a seat (`fill: "operation"`),
which a user interface calls directly; whether the kernel offers `may-caller` there, or the
operation should read the holder as the caller (`get`), is to be settled.

## Orders

| Operation | Shape assumed | Used by |
|---|---|---|
| `seat` | `{"op": "seat", "room", "seat", "holder"}`; idempotent | `setChannelReaders` (as `system`) |
| `unseat` | `{"op": "unseat", "room", "seat", "holder"}`; `seat.not_holder` for a holder not seated | `setChannelReaders` (as `system`) |
| create a room with a kind | `{"op": "create", "room": <parent>, "types": {"base:Room": {"name", "kind": "dms:channel"}}}` | `createChannel` (as `rooms`) |
| set the kind of an existing room | `{"op": "update", "id": <room>, "types": {"base:Room": {"kind": "dms:channel"}}}`, once, only in the `upgrade` hook, by the carrier with `create@base:Room` at the parent | `upgradeChannels` (as `rooms`) |
| file into a folder | `{"op": "link", "reference": "base:Folder.items", "from": <folder>, "to": <object>}` | `intoBinder` (as `system`) |

## Declarations (`i3cm/module.ts`, `i3cm/types/documents.ts`)

- `roomKinds: [{name, title, serves: {type, via}, seats: [{name, title, profiles, fill, operation?, operationTitle?}]}]`.
- `folderTypes: [{type, accepts, itemsFrom, nameFrom, upload}]`.
- `kernelOnly: true` on an operation (`intoBinder`): callable only by the kernel; the caller is
  in the context of the call, not in its input.
- Hooks `{type, on: "place" | "remove", phase: "before", op}`; input `{object, room, by?, on}`.
- Decorator `@seat(kind, seat)` on `dms:Channel.channelReaders`; `seat` exported by `@i3cm/lib`.
- `base:Folder` exported by `@i3cm/base`, with `items`, `name` (from `base:Structure`) and the
  reverse end `_folders` on every type.
- Seat profiles without a fixed room (`readsChannel`, `readsEInvoices`).
- `grant` on `base:GroupMembership` at the module room for the carrier `system`, to seat.
- Kernel features `room-kinds`, `seats`, `folders` (`GET /v1/version`).

## What the kernel at 0.13.0-beta.3 refuses only because of this

- typecat and the catalog check: unknown exports `roomKinds` and `folderTypes`, the unknown
  decorator `@seat`, `base:Folder` as a supertype, `kernelOnly` on an operation, hooks on
  `place` and `remove`, the features in `kernelFeatures`.
- The component imports the three functions above, which the kernel does not link: it cannot be
  instantiated on 0.13.0-beta.3.
