# 0019 — Documents arrive through inbound channels, of which scan sources are one kind

- Status: proposed
- Date: 2026-12-17

## Context

Documents reach the module through several streams: scanners and watched folders (the scan
sources of [0007](0007-scan-sources-with-own-room.md)), upload gateways, and the mailboxes of the
mail module, later perhaps a phone gateway. Today there are two parallel patterns for the same
thing: the scan source of `dms`, with its own room, readers and `lastImportAt`, and the mailbox of
the mail module, with its own type, room and reference from each mail. There is no common list of
the streams, no common way to see that a stream is broken, and no common place for a client that
stores documents to name where they came from.

Two constraints of the kernel shape the answer. The supertypes of a type are fixed once objects
carry it (`install.supertype_changed`), so `dms:ScanSource` cannot be made a subtype of a new type.
A new version may add `@requires` to a type: its existing objects stay usable until the module's
`upgrade` hook attaches the host. A frozen object takes no new type and no new reference value.
Views group only by attributes of their entry type.

The design is built in 0.6.0-alpha.1 (kernel 0.12.7), except the tasks (the task module offers no
facet yet), the readers as assignments and the setup page; the readers as assignments, the
filing rule into a channel's room and the creation of new facet objects together with their
channel follow in 0.6.0-alpha.2. Two points differ from the decision
below as first written: scan sources become channels in the module's lifecycle hook, not in
`upgradeStock` (which links `channel` at documents only), and frozen scan sources, which cannot
take the new type, are skipped and reported.

## Decision

1. **A type `dms:Channel`** (never frozen, default view `dms:channels`) is one inbound stream.
   Attributes: `name`, `kind` (a free string, documented values `scanner`, `folder`, `upload`,
   `mailbox`, `phone`), `description`, `location` (shown only), its own room (`channelRoom`) directly below the
   module room (an adopted channel keeps its room where it lies), its readers (`channelReaders`), `state` (`active`, `paused`, `failing`, `retired`), `lastImportAt`,
   `lastSeenAt`, the last error (`lastErrorAt`, `lastError`, `lastErrorText`, `errorRun`), and the
   refusals collected (`rejectedOpen`, `lastRejectedAt`). A
   tenant may have several channels of one kind. A document points to its channel with
   `channel`.
2. **Scan sources become a facet.** `dms:ScanSource` requires `dms:Channel`. A step of
   `upgradeStock` attaches `dms:Channel` (kind `scanner`) to each scan source with the same object
   id, copies its attributes and sets `channel` from `source` on the documents that are not
   frozen. The old attributes stay declared, read only, for one release; `Document.source` stays
   readable as long as frozen documents need it. `createScanSource` becomes a deprecated alias of
   `createChannel` with kind `scanner`.
3. **The channel of a document** is `channel`; if empty, `source` (scans before 0.6.0); for a mail,
   the mail module's `mailbox`. A list of a channel's documents asks for these references.
4. **Channels of other modules** are facet types that require `dms:Channel` (the mail module's
   mailbox). That module creates its objects and rooms as before; new and existing ones become channels
   through `adoptChannel`, called from that module's operations (in the same order) and upgrade and
   written by the carrier of `dms`. An adopted channel keeps its room where it lies. Such a module's own import operation checks `paused` and
   `retired` and answers with the same error ids as `import`.
5. **Operations:** `createChannel` and `setChannelState` (administrators), `reportChannel`
   (ingesters, with the right to create documents in the channel's room: `ok` or a stream error, and an
   optional count `imported`; three errors in a row turn `active` into `failing`, a success turns
   it back; `paused` and `retired` are left alone), `adoptChannel` (between modules), and
   `channel` in `import` in place of `source` (`dms.channel_paused` is `wait`,
   `dms.channel_retired` and `dms.bad_channel` are `stop`; duplicates by "same channel").
6. **Profiles:** `channelReader` and `channelAdmin` replace `sourceReader` and `sourceAdmin`, with
   the same rights on `dms:Channel`; the old names stay aliases for one release. `importer` is
   unchanged.
7. **The ingester's rule:** an ingester always stores into a channel and reports the health of its
   stream with `reportChannel`, never by failing imports. Storing still never waits for a drone.
   The preflight checks that the configured channel exists and is `active` or `failing`.
8. **Tasks and views:** `dms` creates no task objects: the channel itself gets the task module's
   facet, for the role `dms:intakeResponsible`, when it turns `failing` (removed when it is
   `active` again), when it has no readers, and when items are finally refused one by one (a
   final `skip`, for example `dms.concern_not_readable`), which the ingester reports in
   `reportChannel` as `rejected` (code and the sender's key, no content), collected on the
   channel rather than one task per item.
   The view `dms:channels` lists channels by kind with their state and documents
   and replaces `dms:sources` in time; a kind may have its own view through its facet type.
9. **Where may I store?** `myChannels` lists the channels the caller may deliver into, for
   ingesters without a read right. A channel names in `ingestTypes` the types and in
   `ingestRooms` the rooms in which an import into it creates objects (absent: `dms:Document` in
   the channel's room; a mailbox: the mail module's types and the rooms its import creates mails
   in, given and kept current with `adoptChannel`). One check, `mayIngest`, asks the kernel for
   each room and type in the caller's identity. The kernel answers this for rooms the caller
   cannot read, but not for other objects the caller cannot see, so the check names rooms, not the
   channel object. No read right is required: an ingester may be blind. `myChannels` and the
   imports of other modules use the same check, so the list and the import answer alike, as long
   as the import creates only in those rooms.

## Alternatives considered

- **`ScanSource extends Channel`:** the kernel refuses to change the supertypes of a type that
  has objects (`install.supertype_changed`).
- **A new channel object with new ids, and references migrated to it:** it would change the ids
  that clients, links and configurations hold, and frozen documents could not be migrated at all.
- **Keeping a channel type per module:** two patterns (scan source and mailbox) and more to come,
  no common list of streams and no common health report.
- **The kind only by subtype, no `kind` attribute:** not possible. `extends` is refused on types
  with objects, so existing scan sources and mailboxes could not become subtypes, and views group
  only by an attribute of the entry type itself, so the list of channels by kind needs `kind` on
  `dms:Channel`. Channels without a facet type (`folder`, `upload`) need it anyway.

## Consequences

- One list of all inbound streams with their state, and one way for every ingester to report its
  health; a broken stream shows up even when no document arrives.
- `upgradeStock` gets a further step. Frozen scan sources cannot take `dms:Channel`, and frozen
  documents keep only `source`.
- The channel of a document is read from up to three references (`channel`, `source`, `mailbox`);
  clients filter on all of them. A later kernel feature may unify this.
- Aliases for one release: `source` in `import`, `createScanSource`, `sourceReader`,
  `sourceAdmin`; the old scan source attributes are dropped after that.
- The tasks of point 8 depend on the interface of the task module, which is not settled yet.
- The planned removal of scan sources (`deleteScanSource`) has to apply to channels; retiring a
  channel is not removing it.
- The ends of `dms:Channel` are named `channelRoom` and `channelReaders`, not `room` and
  `readers`. One object carries `dms:Channel` together with a facet type (a scan source, another
  module's mailbox) whose own ends may be called `room` or `readers`, and the kernel names a link
  hook's end by its bare name: an end name shared on one object makes every link hook on it fail
  to load, the guard of the channel's room as well as the facet module's own hooks. Facet types
  therefore keep their own end names and must not reuse the channel's. Only `channelRoom` makes a
  room a channel's room; a scan source's `room` and `readers` stay one more version and decide
  nothing. A load check in CI runs the kernel's model checks on the module's part.
- See the client contract ([../clients/contract.md](../clients/contract.md), section 3.3) for the
  wire.
- **Amended in 0.6.0-alpha.6:** the fault of a stream and the items refused for good are no longer
  attributes and a state of the channel but two types attached to it, `dms:ChannelFault` (taken
  off when the stream works again or by `resolveChannel`) and `dms:RejectedCases` (kept until a
  person clears it). A report no longer changes `state`; `failing` and the old fields are
  deprecated and moved over by the step `channelFaults` of `upgradeStock`. The state of a channel
  now says only whether it is in use (`active`, `paused`, `retired`); whether its stream works is
  told by the fault, and a fault no longer outlives a success while refused items do.
