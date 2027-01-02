# Changelog

All notable changes to the `dms` module. Versions follow semantic versioning; pre-releases
(`-alpha.N`, `-rc.N`) are steps towards the next version and are tagged as pre-releases (alpha
versions since 0.6.0-alpha.3; earlier alpha versions were not tagged).

## 0.8.0-alpha.7 (2027-01-02)

Version 0.8.0-alpha.7 (kernel 0.13.0-beta.6 or later).

### Added

- **The update hook's report.** The last answer of `upgradeChannels` (the one without `more`)
  carries `report {channels, kinds, seats, readers}`: the counts of this run of the hook, summed
  over its sections, counts only and no ids (under 2 KiB in the worst case). Kernel
  0.13.0-beta.7 (feature `hook-report` in `GET /v1/version`) logs it once the order is committed
  and shows it in the sync report as `modules.dms = {hook, from, to, report}` (on activation in
  the answer, as `hookReport`); earlier kernels ignore the field. Sections that end with `more` carry
  no report. The hook's answer itself keeps its id lists.
- **`upgradeStock` gives channel rooms their kind later (`roomKindLater`).** A channel room that
  was protected during the update got no kind and waited for the next activation or update.
  With `{"roomKindLater": true}` (carried in `next`), on kernel 0.13.0-beta.7 (feature
  `room-kind-later` in `GET /v1/version`), the step `catchUpSeats` gives such a room the kind
  `dms:channel` once the protection is lifted, as the carrier `rooms` that created it, in the
  same way the update does; `catchUpReaders` then seats its readers. Checked before the write,
  so nothing fails the call: a room still protected, one with a kind of another module and one
  another identity created are left and counted in `caughtUp.kinds {set, protected, foreign,
  notOwn}`. The module cannot ask the kernel for its features, so the option is the caller's. On
  a refusal of the kind (`room.kind_fixed`: likely a kernel without the feature, or one that did
  not take the room as created by `rooms`) that call fails and writes nothing, but its `next`
  goes on without the option and without a failure, with a hint naming both causes, so no
  channel gets a failure mark; call again with that `next` without giving `roomKindLater` again. `upgradeStock`
  now also runs as the carrier `rooms`, only to set a channel room's kind with `roomKindLater`
  and for nothing else: the component impersonates it on every call, as the manifest is static,
  but the logic drops the handle in a run without the option. The minimum kernel stays
  0.13.0-beta.6.

### Fixed

- **Write-protected objects answer `room.protected` on kernel 0.13.0-beta.7.** Since that kernel
  an object is write-protected when none of its own placements lies outside a protection; a
  placement through its whole or a placement rule no longer lifts it, and the object carries
  `protectedBy` (feature `object-protected-by` in `GET /v1/version`). The module's fallback after
  its own refused check asked only whether every room of the object was protected, so such an
  object in a free room as well got `rights.denied`: `addParts` at an archive deep in a tree,
  `file` of a part without `from`. The fallback now answers `room.protected` naming `protectedBy`
  where the kernel gives it (`file`, `setChannelReaders`, `deleteChannel`, `render`, `addParts`,
  `finishUnpack`, `finishEInvoice`). On such an object a caller without the right gets
  `room.protected` as well, since nobody can write it until the protection is lifted. Known limit: an object that is not write-protected, refused to
  a caller whose right lies only inside a protected room (an e-invoice drone seated at a protected
  channel room, the document also in a free room), still gets `rights.denied`.

- **`upgradeStock` no longer walks foreign content hashes again in every run.** The step
  `contentHash` searched every document with `contentHash` (filter `upgradeContentHash`); a hash
  another module wrote there is left, so such documents were found again in every run. The filter
  now takes only values that start with `sha256:` (`contentHash.startsWith('sha256:')`, kernel
  0.13.0-beta.6). The count `otherMethod` and its branch stay as a guard: it is 0 unless another
  module wrote a value that starts with `sha256:` in another case (the kernel's `startsWith`
  ignores case, the module's check does not).

## 0.8.0-alpha.6 (2027-01-02)

Version 0.8.0-alpha.6 (kernel 0.13.0-beta.6, unchanged).

### Fixed

- **A seat group on a former seat no longer stops the update.** The module told a seat group by
  the attribute `seat` of `base:Group`, which its carriers did not read (their right on
  `base:Carrier`, the supertype, shows a group without that part), so such a group counted as a
  plain group and was seated: the kernel refused it (`seat.holder_invalid`, reason `seat`), which
  took back the whole upgrade hook, and `setChannelReaders` answered the same instead of writing
  nothing. The carrier `system` now reads `base:Group` (read only, at the root). A holder whose
  kind the carrier cannot establish (a group whose part `base:Group` it does not read, an agent
  account whose part `base:AgentAccount` it does not read) is never seated or given an
  assignment: it stays on the former seat, counted as `kept.unknownKind`.
- **`addParts` and `render` in a whole with a protected and a free room.** Parts and images were
  created in the whole's first room in the kernel's order (by room id); when that room was
  protected, the kernel refused the create with `room.protected`. They are now created in the
  first room that is not protected. Loose parts and images, which must lie in every room, answer
  `room.protected` (art `place`) before anything is written when one room is protected.

## 0.8.0-alpha.5 (2027-01-02)

Version 0.8.0-alpha.5 (kernel 0.13.0-beta.6, unchanged): seats renamed, deprecated profiles
converted.

### Changed

- **Seats renamed.** The seats of a channel's room are `recipients` (was `readers`) and
  `einvoiceProcessor` (was `einvoice`). The former seats stay declared, deprecated, for one
  version: the kernel moves no seat on an update, only it ends a seat group, and `unseat` at a
  seat no longer declared is refused, so dropping them would leave their holders reading for
  good. The update hook moves each holder to the new seat (seated there first, unseated from the
  former seat in the same order; answered in `seats {moved, kept, protected}`). A holder the
  kernel would not seat stays and reads on through the former seat; a group on `einvoice` is one
  (`einvoiceProcessor` takes accounts only). `channelReaders` is derived from both seats.
- **`setChannelReaders`** takes `seat: "recipients"`; the former name `readers` is accepted as
  an alias in this version, and a holder still on the former seat is taken off it in the same
  order. The answer is `{channel, seat, recipients, recipientCount}` plus `readers` and
  `readerCount`, the former names (deprecated). A holder on the former seat whom the kernel would
  not seat at the new one, as far as the operation sees it (a seat group, a holder it cannot read,
  an invited agent's account), is left there and nothing is written, as for a holder seated
  already. A deactivated account there gets the kernel's refusal (`seat.holder_invalid`) and stays
  on the former seat, reading on.
- **Deprecated profiles converted by the update.** Assignments of `dms:einvoiceReader` made by
  hand or by the module (one room, no mask): at a channel's room the account takes the seat
  `einvoiceProcessor`, at any other room it gets `dms:readsEInvoices` at the same room, made
  before the old assignment ends. `dms:channelReader` goes to the seat `recipients` and
  `dms:sourceReader` as before. `dms:sourceAdmin` (no rights since 0.7.0-alpha.12) is left. The
  copies of invited agents are never converted (only the inviting person may change them; they
  give the agent what it needs with `POST /v1/agent-invitations/{id}/assignments`). The
  profiles, the former seats and the room `dms-nobody` stay declared with their rights until a
  later version, so that nobody loses reading before the conversion.
- **`upgradeStock`** has a new step `catchUpSeats` (after `catchUpChannels`): it moves the
  holders of the former seats in channel rooms the update passed over because they were
  protected, answered in `caughtUp.seats`.
- The hint of `rights.denied` in `finishEInvoice` names the seat `einvoiceProcessor` and
  `dms:readsEInvoices` instead of the retired profile.

### Fixed

- **`deleteChannel` of a channel made from a scan source of 0.5.** `dms:ScanSource` required
  `dms:Channel` and so was a facet, and the channel type was attached later: the object had no
  type that counts for deleting a whole (the kernel counts only types carried since creation that
  are no facets), and the delete was refused with `rights.denied` naming `dms:Channel`.
  `dms:ScanSource` no longer requires `dms:Channel`; every scan source that is not frozen carries
  it since the update to 0.6.
- **Direct assignments of `dms:readsEInvoices` documented correctly.** The drone contract, the
  client contract and the tenant-admin guide said that an assignment at the root room reads every
  channel. The profile is a seat's profile and its rights name no room, so an assignment without
  a room given (what `POST /v1/assignments` makes at the root, and `POST /v1/drones` makes for
  the profiles it is given) acts nowhere. The documents now name what works: the seat
  `einvoiceProcessor` at each channel room, or an assignment with `room` set to the module room
  (every channel the module made) or a channel's room.
- **Documents.** The client contract says what the update does with `dms:sourceReader` outside
  channel rooms (it becomes `dms:reader` at the same room on an update from before
  0.7.0-alpha.12); the headers of both contracts name this version; the operator and tenant-admin
  guides describe the invited agents left with `dms:sourceReader` and their remedy.

## 0.8.0-alpha.4 (2027-01-01)

Version 0.8.0-alpha.4: protected rooms (kernel 0.13.0-beta.6).

### Fixed

- **Deleting around references passes on failed reads.** When asking whether a live reference
  stands in the way of a delete, a failed read other than "not found" used to count as "no
  reference" or "referenced"; it now fails the call with the kernel's error, so nothing is deleted
  on a guess.
- **`upgradeStock` with `retryFailed` clears every mark of a page.** The step `clearFailures`
  ends the call when the questions about references allowed per call are used up, with the
  position at the first mark it did not handle; the next call of the same run goes on there. Up
  to 0.8.0-alpha.3 the marks past the budget stayed until another run with `retryFailed`.
- **`room.protected` instead of misleading refusals.** `file`, `alignRooms`, `import`,
  `setChannelReaders`, `deleteChannel`, `render`, `addParts`, `finishUnpack` and
  `finishEInvoice` answered `rights.denied`, `dms.channel_managed` or `dms.bad_channel` when a
  protected room refused the write. When such a check refuses, the module now asks whether the
  rooms concerned are protected and answers `room.protected` with `params.room` (the protecting
  room) and `params.art`: for a write at a room when that room is protected, for a write of an
  object only when every room it lies in is protected. A refused `derive` and a refusal without a
  protection stay as they were; rooms the caller does not read are not asked about for it.
- **The update no longer fails on protected channel rooms.** The lifecycle hook
  `upgradeChannels` asks before each write and passes over scan sources, channel rooms and reader
  assignments in protected rooms (counted as `protected`) instead of failing and leaving the
  module in `module.upgrade_pending`. A channel's room left without its kind keeps its readers'
  assignments until the next activation or update (`waitingForKind`). An assignment of
  `dms:sourceReader` the update would convert is recorded as a mark with the step
  `upgradeChannels` in the work room; only marks the module's carrier made count. The room of a
  scan source that is no channel yet (one passed over, or one whose conversion failed) counts as
  waiting too: no source reader there becomes a reader of the whole room.

### Added

- **`upgradeStock` catches up the update.** New steps `catchUpChannels` and `catchUpReaders`
  (before `channels`) make the scan sources the update passed over channels and convert the
  reader assignments of earlier versions at channels' rooms with the kind, once a protection is
  lifted, with their position in `next` and a failing object marked as in every step; answered
  in `caughtUp` as counts (when the steps changed something or found work still pending:
  protected, waiting, marks that stay). Like every run of the update
  hook, `catchUpReaders` also converts a `dms:channelReader` made by hand since the update (its
  holder takes the seat first). `catchUpReaders` needs `catchUpChannels` in the same run. A
  failure of a marked assignment gets a mark of its own; the update's mark stays until the
  assignment is converted. At the end of the step the marks of assignments gone are deleted,
  within the call's time. A mark that live references point at stays (`marksReferenced`), so
  neither the hook nor the run stops on it.
  `stepOver` works at both steps and walks through them.

### Changed

- Requires kernel 0.13.0-beta.6 or later and names the kernel feature `host-room-protection`
  (the kernel's answer whether a room is protected).
- `upgradeStock` also acts as the carrier `readers`, for the step `catchUpReaders`.
- `acceptFailure` refuses the marks of the update (`dms.not_final`, with a hint to lift the
  protection and run `upgradeStock`). `retryFailed` leaves every mark with the update's step and
  cause, whoever made it; a mark with that step and another cause goes like any other.
- `stepOver` names the object it passed over in `steppedOver` only when the caller reads it, else
  `steppedOver: null`.
- The attribute `step` of `dms:UpgradeFailure` is indexed (the kernel adds the index when it
  syncs the module; no data changes).
- The module interface copy (`ops/wit/module.wit`) follows kernel 0.13.0-beta.6.

## 0.8.0-alpha.3 (2026-12-30)

Stock upgrade on large mail stocks, readers from 0.5.

### Fixed

- **`missingRecords` gets through a page per call.** Since 0.8.0-alpha.2 the step read its page
  of up to 500 documents with references, so the kernel read every end of every document (with
  read checks of their targets); on a stock of mails with many references that, and two queries
  per document, used the call's time, and each call got through about one document. The page now
  comes without references; the records of the page's documents that may lack one are asked for
  by `documentId` in a few queries; documents that write nothing are handled whatever the time.
- **`channels` and `rooms` read less per document.** Each document is read with the reference
  ends the steps look at only, each follower (part, image, loose object) with the ends of the walk
  only (kernel `get-with`; the module now names the kernel feature `get-with`), and the module
  room once per call instead of once per document.
- **A `dms:sourceReader` outside a channel's room keeps its reading.** On an update from before
  0.7.0-alpha.12 (for example straight from 0.5) the hook `upgradeChannels` turns an assignment of
  `dms:sourceReader` (made by the module or by hand, not frozen, one room, no `profileRooms`) at
  a room that is no channel's (the root, the module room, another room) into one of `dms:reader`
  of the same holder at the same room, in an order of its own, and then ends the old one;
  counted in `readers` as `converted` with `convertedAssignments` (in the hook's answer, which the
  kernel does not show: look at the assignments). Up to 0.8.0-alpha.2 these were left and granted
  nothing under 0.8: a holder of such an assignment at the root (one without `profileRooms`) lost
  reading of every document. An assignment of `dms:sourceReader` with `profileRooms` (what
  `POST /v1/assignments` makes at the root without a room) acted at the profile's room
  `dms-nobody` and read nothing: it stays, a dead assignment, until a later version retires the
  profile.
  What the holder reads at that room changes with the version it came from: `dms:reader` reads
  documents, images, scan sources and binders. Under 0.5 and 0.6 `dms:sourceReader` read
  documents, images and scan sources (binders are new); from 0.7.0-alpha.3 to 0.7.0-alpha.11 it
  read documents, images, channels, channel faults and refused cases (scan sources and binders
  are new; channels, channel faults and refused cases are no longer read through it: an
  administrator assigns what the holder needs). Not converted, kept with the reason
  (`kept`, `keptHolders`, `keptAssignments`): a holder the module cannot read (`unreadable`), an
  invited agent's account (`invited`), another module's agent or drone account (`moduleAgent`) and
  a seat group (`seatGroup`): the kernel would refuse the assignment, and a refused order aborts
  the hook. A deactivated account is converted (it held the old assignment). A `dms:reader` the
  holder holds there already, made by the module or by hand, is not made twice. The carrier
  `readers` now reads scan sources and binders at the root, so that it may grant `dms:reader`.
  Assignments at a channel's room still go to the seat.
- **A slow search no longer uses up a call.** In the steps that page on with the time
  (`channels`, `inputSha256`, `contentHash`, `archiveHashes`) and in `missingRecords` the 3 s of
  a call count from when its page arrived, with 6.5 s in all, pages included (no further page is
  read when the last one would take the call past that); up to 0.8.0-alpha.2 they counted from
  the call's start, so a search of 3 s on a large stock (the filter of `channels` on a stock of
  mails) left a call a handful of documents. These steps read pages of 500 instead of 50. The
  write window shrinks as the read time grows (`min(3 s, (8 s - read time) / 2)`), so that the
  kernel keeps time for the filing rule and its hooks after the module returns; the first page of
  another step is read only within 3 s of the call's start; `channels` and `rooms` start at most
  500 movements per call, and `channels` links at most 75 documents after a search of 2 s or more.
- **A `next` of 0.8.0-alpha.2 or earlier at `taskUnpackRecords`** goes on at the start of
  `archiveHashes`, so that the four steps that now come before `taskUnpackRecords` are not passed
  over; a position of this version there carries `unpackTasksLast`.
- **`taskUnpackRecords` runs after `openRuns`, `unpackPending` and `unpackLogs`** and passes over
  the unpacking records they delete in the same call; before, a record given up got a task and
  was deleted right after. Its report counts only records that stay.

### Docs

- **Contract headers brought to 0.8.** The client and drone contracts, the tenant-admin guide and
  the operator guide describe module 0.8.0-alpha.2 on kernel 0.13.0-beta.5 or later with the module
  `tasks` 0.7.0-alpha.11 or later (module interface `i3cm:module@0.13.0`); they named 0.5.x or
  0.6.0-alpha.2, kernel 0.12.4 and `i3cm:module@0.11.0`. The preflight checks the 0.8 line.
- **`deleteChannel` and `releaseChannel` answers.** Documented as built since 0.8.0:
  `deleteChannel` answers `{id, room}`, `releaseChannel` (and its `dryRun`) without `readers`.
- **E-invoice seat documented.** The drone contract and the tenant-admin guide name the seat
  `einvoice` of a channel's room with the profile `dms:readsEInvoices` (since 0.8.0; or assigned
  directly, at the root room for every channel) and mark `dms:einvoiceReader` as deprecated since
  0.8.0, still effective for existing assignments.
- **Further current-state text brought to 0.8 in the client contract.** `createChannel` seats
  readers through `setChannelReaders` (not by linking `channelReaders`); tasks are built (since
  0.6.0-alpha.3), adopted channels are given up with `releaseChannel` (since 0.7.0-alpha.8),
  channels are removed with `deleteChannel`; invited agents and readers, and moving a channel, as
  of 0.8 (the step `readers` of `upgradeStock` is gone), with the earlier behaviour marked "up to
  0.7".
- **Version claims elsewhere.** `README.md` and `docs/README.md` name 0.8.0-alpha.3 as the current
  pre-release and 0.5.4 as the latest release that is not a pre-release; the headers of the
  operations, types, renderer and architecture pages say which version they describe and where the
  later changes are listed. The operations reference gives `deleteChannel` as `{id, room}`.
- `planned.md` is marked as the historical plan for 0.5 and 0.6; the CHANGELOG says what each
  version brings. `deleteChannel` is documented to still end the reader assignments the update
  kept at a channel's room.

## 0.8.0-alpha.2 (2026-12-29)

Needs kernel 0.13.0-beta.5 or later, as 0.8.0-alpha.1 (`minKernel` and kernel features unchanged).
No data changes, no change of the calls beyond the new options of `upgradeStock` and the new
counts `channels.tooManyParts` and `rooms.tooManyParts`. Fixes runs of `upgradeStock` on large
stocks updated from 0.5 that ended every call with `module.timeout`.

### Fixed

- **`upgradeStock`, step `missingRecords`: no search the kernel cannot finish in time.** Its
  named filter `dms:upgradeMissingRecord` asked for what is missing (an OR of record ends, media
  types, `_texts` and `_freezable`, which walks the parts of every document). Such a filter finds
  few documents in a large stock, and the kernel reads every document of the type to find a page
  of them: on a stock of some thousand documents a page took longer than a call may
  (`module.timeout` on every call, no `next`). The filter is now `_content.exists()`, which finds
  a page at once, with the views and references of its documents; the step decides per document
  from its view (a record at the ends `renderRecord` and `unpackRecord` included) and asks for
  its records by `documentId` only where the end is empty. Up to 500 documents per call, bounded
  by a 3 s budget; a document that needs nothing is no longer counted as unmigratable. Each run
  reads every document with content once in this step. One condition is now read from the
  archive itself: whether it may get unpacking work asks the archive's own types (not frozen, no
  `dms:UnpackPending`, `dms:UnpackLog` or failure type), where the filter asked `_freezable`, which
  looked at its parts as well.
- **The time budget also between pages that find nothing to do.** A call that has read a page
  ends after 4 s, also when no object was handled yet (a run over many empty steps or pages), and
  the report reads its marks on in the next call once the time is up.
- **`channels`, `inputSha256`, `contentHash` and `archiveHashes` use their time.** They took 50
  objects per call in well under the budget, so a large stock took thousands of calls per step.
  They now go on page after page of 50 until 3 s are used (less than the 4 s of the other steps:
  a call overshoots by the object in hand, and the kernel's own work on the order, such as the
  filing rule after `channels`, comes after the module's clock), up to 500 objects per call.
- **`openRuns`, `unpackPending` and `unpackLogs` no longer count records as unmigratable when the
  call's questions about references are spent.** The module asks the kernel at most 16 such
  questions per call; a record beyond them was counted as referenced and unmigratable (since
  0.7.0-alpha.20), so a run reported many records it had not tried and needed more runs. The call
  now ends before such a record, and the next call takes it first.
- **`channels` and `rooms` write in orders of 25.** Each document got an order of its own
  (and its channel was read again for each), so a call brought only a few documents over. The
  links, and the placements, now go in orders of 25 documents (fewer once their parts and images
  reach 100), the call checks its time between them, and it reads each channel once (a read that
  fails is the failure of the document in hand, not kept); a refused write is still the failure
  of the document whose operation the kernel names (`op_index`).
- **`channels` and `rooms` take a document with many parts alone.** The kernel moves the parts
  and images along with the document, outside the module's clock (in `channels` the link makes
  the filing rule move it). They are counted from the view's ends `parts` and `images`, and where
  the view cuts them at 100, from the archive's `dms:UnpackLog` (`partCount`) or the unpacking
  record of an earlier version. A document with more than 100 is moved in a call of its own, one
  with more than 250 is left (`channels.tooManyParts`, `rooms.tooManyParts`, unmigratable): the
  kernel carries out the moves of its parts after the module's clock, and a large archive in one
  order would exceed the call's limit. `alignRooms` or `adoptChannel` moves it.
- **`channels` and `rooms` take the parts' own placements out of the module room.** When the
  filing rule moved a document into its channel's room, its parts and images lay there through
  it, but each kept the placement of its own it was created with in the module room (the module
  room kept showing them). The same order now ends those placements, as `alignRooms` with `from`
  does: each part and image gets a placement of its own in the channel's room, then leaves the
  module room; loose objects follow. At most 510 such movements per document (a place and a
  remove for each of 250 followers); a document whose followers do not get through in a call of
  its own is left (`tooManyParts`, unmigratable). Followers the module cannot move (a type of
  another module) stay in the module room and are counted (`channels.followersLeft`,
  `rooms.followersLeft`) and named (`followersLeftIds`). For a stock brought over by an earlier
  version,
  `alignRooms {id, from: [module room], room: <channel room>}` takes them out.

### Added

- **`upgradeStock {skip, only}` for every step.** Each takes a step name or a list (also the
  groups `inputSha256`, `tasks` and `unpackRecords`; not `clearFailures` or `report`);
  `skipMdplain: true` is `skip: "mdplain"`, as before. Carried in `next`. A run takes a step only
  with the steps it needs, given or carried (`dms.bad_params` with `step` and `needs` otherwise):
  `movedChannels` with `movedDocuments`, `contentHash` and `archiveHashes` with `inputSha256`,
  `openRuns`, `unpackPending` and `unpackLogs` with `archiveHashes`. `only` given with `next` is
  refused while it names steps before the position (`params.behind`).
- **`upgradeStock {limit}`** (1 to 50): the most objects this call handles, in any step; not
  carried in `next`. `limit: 1` finds the object a call ends on.
- **`upgradeStock {next, stepOver: true}`** passes the next object of the step over, names it in
  `steppedOver` and reports it as unmigratable (in `movedDocuments` as open, so that
  `movedChannels` keeps the old rooms of its channel), and does nothing else in that call: the
  way past an object on which the kernel ended a call with `module.timeout` (such a call is taken
  back whole, so the module cannot note the object itself). At a step's end it walks on to the
  first object of the steps after it; once that walk used 3 s, it answers the position reached
  without `steppedOver`, and `stepOver` with that `next` goes on. Refused at `clearFailures` and the report, with a failure
  mark still to write, before the object a failed call stops at, and when no later step has an
  object.

## 0.8.0-alpha.1 (2026-12-29)

Built on the kernel's rooms with kinds, seats and folders: **needs kernel 0.13.0-beta.5 or
later** (`minKernel` 0.13.0-beta.5; an earlier kernel refuses the package with
`module.kernel_too_old`) and the kernel features `room-kinds`, `seats`, `folders`,
`folder-supertype` and `query-room` (a kernel without them refuses it with `module.kernel_feature_missing`). CI
checks against the tag v0.13.0-beta.5. What the module uses of the kernel, and what the kernel does not offer yet,
is listed in [docs/developer/pending-kernel-api.md](docs/developer/pending-kernel-api.md). There
is no way back to an earlier version after the update (a room's kind cannot be taken back): back
up the tenant first.

Known limits of this pre-release (the kernel does not offer these yet):

- **No compartments in moved binders:** the kernel does not create the compartments of a folder
  type in binders it moved from 0.7 (announced for kernel 0.13.0-beta.6); `dms:Binder` declares
  no compartments, so nothing is missing today.
- **No uploads into binders:** `intoBinder` is declared, but the kernel does not call it yet.
- **Moves past `file` are not guarded:** the guard below is written, but not declared, because
  the kernel runs no hooks on `place` and `remove` yet; such moves follow the kernel's rights
  alone, as up to 0.7.

### Breaking

- **`channelReaders` is read only.** The rooms the module makes for its channels have the kind
  `dms:channel` with the seats `readers` (profile `dms:readsChannel`; only the module seats, while
  an administrator who may grant memberships at the room, and every holder for itself, can
  unseat) and `einvoice` (profile `dms:readsEInvoices`, accounts, granted directly by an administrator).
  `dms:Channel.channelReaders` is derived by the kernel from the seat `readers`; linking or
  unlinking it is refused by the kernel (`attribute.derived`). Readers are seated and unseated
  with the new operation `setChannelReaders {room, seat: "readers", holder, change: "seat" |
  "unseat"}` -> `{channel, readers, readerCount}` (`readers` lists the seat's holders the caller
  may read, `readerCount` counts all; the form in which the kernel's user interface calls the
  operation of a seat; `add` and `remove` are accepted as the same), for a channel admin who reads
  the room, reads and may write the channel (`write@dms:Channel`, else `dms.channel_managed`) and
  reads the holder, at a channel the module made that is not frozen (`object.frozen`, as up to
  0.7). An unknown room, a room that is no channel's and a room or channel the caller cannot read
  all get `object.not_found` naming the room; a holder the caller cannot read gets
  `object.not_found` (the account of an agent a person invited included: it lies where nobody
  reads it). An agent a person invited as the
  caller is refused by the module: the kernel's `may-caller` is false for such a caller, so the
  operation answers `object.not_found` for the holder (`dms.channel_managed` when the agent is no
  channel admin) and sends no order. Seating twice or unseating a holder not seated writes
  nothing. At adopted channels the field is no longer written.
- **`dms:Binder` is a folder of the kernel** (`extends base:Folder`, same ids). `name` and `items`
  are no attributes of `dms:Binder` any more: the binder's name is the folder's `name`, its
  documents are the folder's `items`. The kernel moves the binders of earlier versions itself
  (see "Update from 0.7"). Filing into a binder protects nothing: whoever may delete a document
  deletes it, and it leaves every binder (only while a kernel transaction holds a pending link of
  the document at `items` is the delete refused, with `lock.held`, until the transaction ends).
  The reverse end `binders` of a document is gone; the kernel's end `_folders` (on every type)
  replaces it. Rights on `dms:Binder` cover the folder part; a right on `base:Folder` covers the
  binders' `items` and `name` too, so whoever holds it refiles and renames binders (it makes no
  clerk: `file` still asks `create@dms:Binder`).
- **Answers without readers:** `deleteChannel` answers `{id, room}` (no `readers`);
  `releaseChannel` answers without `readers`, also in its dry run.
- **`upgradeStock` without the steps `binders`, `readers` and `sourceAssignments`** and without
  the report `deprecatedProfiles`: the step `binders` must have run through under 0.7 before the
  update; what the steps `readers` and `sourceAssignments` did for the readers, the lifecycle
  hook `upgradeChannels` now does by itself (see "Update from 0.7").

### Added

- **Upload into a binder** (not called by the kernel yet): `intoBinder`, called by the kernel only for `POST
  /v1/folders/{id}/upload` (and `cp` in the file manager), only for a binder (`dms:Binder` or a
  type that extends it; another folder is refused with `dms.bad_params`): the file becomes a
  document in every room of the binder where the caller may create documents (the reserved rooms
  and the rooms of channels passed over; none left: the module room; none with the right:
  `rights.denied`), created in the first of them and placed in the others, and the carrier files
  it into the binder. The answer says whether the caller reads it (`readable`).
- **Moves past `file` are guarded** (not declared yet, see the known limits): a hook before `place` and `remove` of a document refuses the
  module's reserved rooms and the rooms of its channels, and a document that is not frozen for an
  identity that may not write it (`write@dms:Document`). The module's carriers pass. Rooms of
  channels other modules adopted (a mailbox) are not refused.
- New profiles `readsChannel` and `readsEInvoices` (the profiles of the two seats, without a fixed
  room); the carrier `system` gets `grant` on `base:GroupMembership` at the module room to seat.

### Changed

- Contains the security changes of 0.7.0-alpha.30, 0.7.0-alpha.31 and 0.7.0-alpha.32 (below).
  The delete check of 0.7.0-alpha.32 holds in the seat model: a channel the module made (decided
  by its room alone: directly under the module room, or of the kind `dms:channel`; readers listed
  at the channel do not count) deleted along with a
  whole is refused for everyone but the module (`dms.channel_managed`, 409), as a direct delete
  is; any other channel deleted along with a whole needs the right to delete it as a whole object
  (`rights.denied` otherwise), a hidden channel and a hook without the part's id are refused (a
  hidden document goes along for a caller who sees it and may delete it, see 0.7.0-alpha.32). The
  reader parts of 0.7.0-alpha.32 (a reader named once, its assignment ending with the last link)
  do not apply: `channelReaders` cannot be linked, and a holder holds the seat once. The reader
  decision of 0.7.0-alpha.30 (no grant at a channel that lists two rooms) holds for the seat:
  `setChannelReaders` seats or unseats only at the room of exactly one channel; a room that lists
  two answers `dms.channel_managed` (`params.what` `channel`) and nothing is written.
- `createChannel` creates the channel's room with the kind `dms:channel`. The upgrade hook
  `upgradeChannels` gives the rooms of the module's channels of earlier versions the kind, as the
  carrier `rooms`, and seats the readers of 0.7 (see "Update from 0.7"). Rooms of adopted channels,
  frozen rooms and the rooms of frozen scan sources get no kind.
- A channel the module made is deleted only through `deleteChannel` (its room goes with it); the
  hook no longer looks at readers. `deleteChannel` and `releaseChannel` no longer end readers'
  links. `deleteChannel` ends the module's own assignments of `dms:channelReader` and
  `dms:sourceReader` that the update kept at the channel's room, as the carrier `readers`, in the
  same order as the delete of the room (it now impersonates `system` and `readers`).
- The deprecated `readerGrantor` reads `base:Account` (for `deactivated`, in the upgrade hook).
- A clerk is asked as `create@dms:Binder` at the room, as before (kernel 0.13.0-beta.5 answers
  `may` for folder types right).
- `dms:channelAdmin` reads the rooms in the module room (`read` on `base:Room` at `dms`), so that
  a channel admin without an administrator's role reads the seats of a channel's room
  (`GET /v1/rooms/{room}/seats`); before, that answered `object.not_found`.

### Deprecated

- `channelReader`, `einvoiceReader`, the carrier `readers` with `readerGrantor`, and the room
  `dms-nobody`: kept with their rights for the assignments the update cannot convert (the hook
  `keepReaders` is gone; the carrier `readers` acts only in the upgrade hook, to read and end the
  former assignments, and in `deleteChannel`, to end those kept at the channel's room); they are
  retired in a later version, together with `sourceReader` and
  `sourceAdmin`.

### Update from 0.7

**Binders.** Before the module's own sync and its hooks in a tenant, the kernel's module sync
(feature `folder-supertype`) makes every existing binder a folder, frozen and deleted ones
included: it adds the parts `base:Folder` and `base:Structure` with the same id, moves the links
of `dms:Binder.items` into `base:Folder.items` and `dms:Binder.name` into `base:Structure.name`
(`itemsFrom` and `nameFrom` in the module's `folderTypes`), and clears the old values in the same
step, in pages of 500 binders. Each binder moved gets a version of the kernel's own (kind
`migration`); a frozen binder keeps its content as it was. What changes for the data:

- the order of a binder's documents is lost: a folder's items are unordered (no rank);
- a document filed twice in one binder is filed once;
- links to documents deleted before the update are dropped, except in frozen binders;
- `base:Folder.items` is a weak reference: filing protects no document (as described above).

The sync report names the move as `types.supertype_added` with `{objects, frozen, items, names}`
(a dry run of the install names `objects` only). The module's code does not move binders and the
upgrade hooks do not touch them. The step `binders` of `upgradeStock` (documents' `concerns` to
binders, from 0.6) must have run through under 0.7, since this version no longer has it.

**Readers.**

**The rule: the update keeps exactly who reads. Nobody loses reading, nobody gains it.** Under 0.7
only an assignment made a reader read a channel's room; a link at `channelReaders` or an entry of
a scan source's former list granted nothing by itself. So only holders of such an assignment are
seated.

The update brings the readers of 0.7 over to the seat by itself, in the lifecycle hook
`upgradeChannels`, before any operation of the new version is answered (in sections; until it is
done the module answers `module.upgrade_pending`). No reader loses access in between: a former
assignment ends only after its holder holds the seat, and the orders of a section commit
together. A live `dms:channelReader` keeps its rights, so the hook converts it whenever it runs:
on an activation and on every update to a higher version (the kernel runs no hook for a sync of
the same version); `dms:sourceReader` only on an update from a version before 0.7.0-alpha.12
(the kernel's `from`), the last in which it granted reading. **Do not assign `dms:channelReader`
by hand after the update** (seat readers with `setChannelReaders`): such an assignment grants
reading past the seat, is missing from `channelReaders`, and is converted only at the next update
to a higher version. **Do not install a newer version while the module answers
`module.upgrade_pending`:** sync the same version again: the kernel then continues a hook that stopped between sections,
and, when a section was refused (the sync is rolled back and the version stays unrecorded), runs
the update again from the version recorded before; a newer version's update no longer converts
`dms:sourceReader`.

1. For each channel the module made (its room directly under the module room, not frozen) whose
   room has no kind yet: the accounts and groups its `channelReaders` linked, and the former list
   `readers` of a scan source of an earlier version, are read; then the room gets the kind
   `dms:channel` (as the carrier `rooms`) and the former list is unlinked (as the carrier
   `system`). Those named so who hold no reader assignment of their own at the room (as in point
   2; they may still read through a group) are not seated, and the answer names them (`named`,
   `namedHolders`). **Review the links and lists before the update:** a reader that should read
   under 0.8 and holds no such assignment is seated by an administrator afterwards
   (`setChannelReaders`).
2. Every assignment made by the module or by hand (no `origin`) of `dms:channelReader`, and, on
   an update from a version before 0.7.0-alpha.12, of `dms:sourceReader` (up to 0.7.0-alpha.11
   it granted reading to every holder, as 0.7's `upgradeStock` converted it), found by a query on
   `profile` as the carrier `readers`, not frozen, without `profileRooms`, with exactly one room,
   that room being one of a channel the module made (it has the kind `dms:channel`) and not
   frozen: its holder is seated (unless it holds the seat), then the assignment ends, but only
   when the seat's holders, read again after the seat order, name the holder (otherwise it is
   kept, `notSeated`). Groups stay groups: a group holds the seat, its members read through it.
3. Only holders that fit the seat are seated: readable by the module's carrier, a group that is
   no seat group, or an account that is no delegated account (the account of an agent a person
   invited); the kernel would refuse any other holder, and with it the order and the whole
   section. A deactivated account (`deactivated` in its part `base:Account`, read as the carrier
   `readers`, which now reads that part) is not seated either: the kernel would seat it, the
   module leaves the decision to an administrator. A holder that does not fit keeps its former
   assignment and keeps reading through it until an administrator ends it; unseating at the seat
   does not end it.
4. Left as they are, and counted (`left`): such assignments of another origin (the copy of an
   invited agent, a rule), every `dms:sourceReader` on an activation or an update from
   0.7.0-alpha.12 on (the profile has had no rights since then, so seating its holder would grant
   reading it did not have), with `profileRooms`, with more than one room, frozen, at a frozen
   room or a room that is no channel room the module made. An administrator seats the holder
   where it belongs (`setChannelReaders`) and ends the assignment.

The hook works in sections of at most 20 channels or assignments, and where the host has a clock
a section also ends after about 4 seconds, handing on the last one it handled. It answers
`readers: {seated, present, ended, left, kept: {unreadable, noCarrier, inactive, invited,
seatGroup, notSeated}, keptHolders, keptAssignments, named, namedHolders}`, but the kernel keeps only `more`
and `state` of a lifecycle hook's answer: the report shows neither in the sync report nor in a
log. A field `report` in a hook's answer, shown in the sync report (`tenants[].report`), is
announced for kernel 0.13.0-beta.6. Until then, what was kept or left shows in the tenant itself:
every assignment of `dms:channelReader` or `dms:sourceReader` still there after the update is one
the hook kept or left (`GET /v1/types/base:Assignment/objects?where=profile in
('dms:channelReader', 'dms:sourceReader')`; see the operator guide, "Upgrading to
0.8.0-alpha.1"). `deleteChannel` ends the module's own kept assignments at the channel's room
(found with the query key `room`, kernel feature `query-room`; up to 500, any further ones end
with the room).
Running the hook again writes nothing for stock already converted and refuses nothing. Should the
kernel still refuse a seat, the update stops (the module stays `module.upgrade_pending` and is
retried) and the error names the room or the holder; an administrator ends that holder's former
assignment, then the module is updated again. The kernel's `adopt` (feature `seat-adopt`) is not
used: it turns one group whose assignments are exactly the seat's profiles at the room into the
seat group, while each reader of 0.7 held its own assignment of a profile the seat does not have.

## 0.7.0-alpha.32 (2026-12-29)

Needs kernel 0.13.0-beta.3 or later (`minKernel` unchanged). No data changes, no change for drones.

### Security

- A channel with readers could be deleted together with a whole it had been linked to as a part
  through a reference that is not the module's own (a kernel folder, say), by someone who cannot
  see the channel at all. The channel went, its room stayed, and its readers kept their
  `dms:channelReader` assignment at that room. The module's delete check left a caller who cannot
  see the channel to the kernel, expecting it to refuse; when a channel goes along with a whole,
  the kernel only checks the rights on the whole. A channel deleted along with a whole is now
  never left to the kernel: a channel with readers is refused for everyone but the module
  (`dms.channel_managed`, 409), as a direct delete is; a channel without readers goes only for a
  caller with the right to delete it as a whole object, as the kernel decides it for a delete by
  name (the right on `*` or on a type the channel has carried since its creation, which includes
  the module that owns an adopted channel; never a type attached later), `rights.denied`
  otherwise. A caller who cannot read the channel gets the kernel's generic refusal of a part's
  delete instead.
- A document deleted along with a whole likewise needs the right to delete it as a whole object;
  the right on the whole, or on a type attached to the document later, does not delete it.
- A hidden channel (one the module's carriers do not see) that goes along with a whole is refused
  for everyone, where before the module left it to the kernel. A hidden document goes along only
  for a caller who sees it (one who may hide it, such as a tenant administrator with `*`) and
  holds the right to delete it as a whole object, as a delete by name; for anyone else it is
  refused. (Corrected in 0.8.0-alpha.1: this entry first said a hidden document was refused for
  everyone.)
- Deleting a document of another module's subtype by name still needs `delete` on one of its own
  types outside `dms` and the task part, as before; a kernel type attached to it (a folder) no
  longer counts as such a type.
- This needs a kernel that runs the delete checks of the parts deleted with a whole, announced
  for the kernel's next pre-release. On earlier kernels such a delete runs no check of the module
  for the parts at all (see 0.7.0-alpha.31, "Known limit").
- Attaching a kernel type (a folder) to a channel and linking the channel as its part cannot be
  refused by the module: the kernel runs no module check for it. The delete check above covers
  what such a link could be used for. Attaches of other modules' types that make a channel a part
  (a task with a parent, for example) are left as they are, since they are used.

### Known limit

- Images, the module's records, binders, channel faults, refused items and scan sources of
  earlier versions have no delete check of the module. Linked as parts of a whole over a
  reference that is not the module's, they go with the whole on the rights on the whole.

### Fixed

- A channel admin could name the same account or group twice in `channelReaders` (two links, also
  in one order). Ending one of the two links took the reader's `dms:channelReader` assignment
  away while the other link still named it. A second link of a reader already named is now
  refused (`dms.channel_managed`, 409, "a reader of the channel already"), and the assignment ends
  only with the last link that names the reader. Two orders running at the same time may still
  link a reader twice; that does no harm, since the assignment ends only with the last link.
  `deleteChannel`, `releaseChannel` and `upgradeStock` handle a reader named twice once.

## 0.7.0-alpha.31 (2026-12-29)

Needs kernel 0.13.0-beta.3 or later (`minKernel` unchanged). No data changes, no change for drones.

### Security

- The kernel deletes a whole together with its parts and does not ask the parts' own delete
  checks. An existing object could be linked as a part of a document (or an image's document)
  and then be deleted along with a throwaway whole, past the module's refusal to delete it (a
  channel with readers, say). An existing object can no longer be attached as a part of a
  document or an image except by the module: a link at `container` of a document or `document`
  of an image is refused with `dms.document_managed` (409) unless the part is new in the same
  order (created or cloned in it, also a `create` with `sameWholeAs`). So a part link made from
  now on through the module's own part references can no longer bring an object into a whole
  whose delete would take it along past the module's checks. Part links made before the upgrade
  stay (see the note for operators).
- A document type (`dms:Document` or a subtype) or the image type can no longer be attached to
  channels, records, rooms or other existing objects of another type (`dms.document_managed`,
  409), except by the module, and by another module's carrier for a type of its own namespace.
  Attaching a subtype to an existing document and attaching other types (a task) to documents
  and images are unchanged. Subtypes of `dms:Image` are guarded on attach as well. A type that
  only brings `dms:Document` along (not a subtype) is not checked at the attach; the link guard
  above still keeps such an object from becoming a part.

### Known limit

- Parts linked through another module's part reference (for example subtasks of a task attached
  to a document) are guarded by that module, not by `dms`. Announced for the kernel's next
  pre-release: a part deleted with its whole runs the delete checks of the modules whose types it
  carries.

### Note for operators

- Part links made before the upgrade stay as they are. To look for parts that are no plain
  documents, list the documents that are parts (for example
  `GET /v1/types/dms:Document/objects?where=container.exists()`) and check the types of each:
  a part that also carries `dms:Channel`, a record type of the module or another module's type it
  was not created with was most likely attached and linked by hand. End such a link (unlink at
  `container`) before the whole is deleted, or detach the document type the object was given.

## 0.7.0-alpha.30 (2026-12-29)

Needs kernel 0.13.0-beta.3 or later (`minKernel` unchanged). No data changes, no change for drones.

### Security

- The kernel counts the targets of a reference end only at the end of an order: a link at an end
  that takes one target and holds one already adds a second one, and the hooks in the same order
  see both. Someone could link a second target, pass a check made against the first, take the
  effect on the second and end the first link before the order ends. The module now refuses a
  link at such an end while it holds a target, for every caller including its own code
  (`dms.channel_managed`, 409): `channel` and `source` of a document, `channelRoom` of a channel
  and a room that is already another channel's room, and `releasedFrom` of a document. The
  module's own operations end the earlier link first, as they did before.
- The deprecated link `source` of a document had no guard: a user who may write documents could
  link a document without a channel to a scan source of an earlier version, and `upgradeStock`
  would then link the document to that channel and file it into the channel's room, past the
  refusal of `file` for channel rooms. Only the module's own code links or unlinks `source` now.
- Decisions that read an end that takes one target (the reader assignments at a channel's room,
  releasing and returning documents, the steps of `upgradeStock`, the tasks of channel faults)
  take none of two targets: the reader hook grants nothing at a channel whose view lists two
  rooms, and a document linked to two channels is not released. A reader removed loses the
  module's assignments at every room the channel's view lists.
- `upgradeStock` no longer links `channel` from `source` at a document that was released from a
  channel (`releasedFrom`): a released document is not filed back into a channel.
- An end the kernel leaves out of an object view as ambiguous counts as taken.

### Note for operators

- A document that still has `source` (stored from a scan source before 0.6.0) but no `channel`
  keeps blocking `deleteChannel` of that scanner channel, and only the module can end `source` now;
  no operation does. Delete those documents (or store their content elsewhere first) before the
  channel is deleted (operator guide, "Upgrading to 0.7.0-alpha.30").

### Operational note

- Kernel 0.13.0-beta.4.1 lifts the 300 s cap on the end of an explicit transaction (it counts
  module code only) and makes the detach of `dms:UnpackPending` independent of the number of
  parts. On that kernel archives of up to 10,000 files unpack inside one transaction again, and
  the close of a large archive without one passes at the first try (drone contract, section 9.4,
  with measurements). On older kernels the note of 0.7.0-alpha.28 still applies.

## 0.7.0-alpha.29 (2026-12-28)

Needs kernel 0.13.0-beta.3 or later (`minKernel` unchanged). No data changes, no change for drones.

### Fixed

- `adoptChannel` refused the room of an object as "the root room" when the room is a folder as
  well (a room with a kind; no released kernel creates such rooms yet). Such a room carries two
  ends named `parent` (`base:Room.parent` and `base:Folder.parent`); a kernel build with room
  kinds may leave the ambiguous end out of the object view (`referencesAmbiguous`), and the
  module took the missing `parent` for the root room. When `parent` is ambiguous, the module now
  takes the room the room lies in as its parent (a room lies in its parent only). The same holds
  for the check whether a room is one the module made under its module room. Kernels
  0.13.0-beta.3 and beta.4 are not affected.

## 0.7.0-alpha.28 (2026-12-28)

Needs kernel 0.13.0-beta.3 or later (`minKernel` unchanged). No data changes. Drones 0.7.4 or
later need no change. An archive now takes about one `finishUnpack` call per 1,000 files plus two;
drones before 0.7.4 allowed only about one call per 5,000 files and may stop on archives of more
than about 1,000 files: update the drones first.

### Fixed

- **The call of `finishUnpack` that ended the count of an archive of 10,000 parts ran out of time
  under load.** It counted the last parts and wrote the log, the table of contents (10,000 lines,
  whose plain text the text hook derives in the same order) and the deletions of earlier parts:
  12.4 s on a busy host, beyond the kernel's 10 s per module call (`module.timeout`). Counting
  steps of 2,000 parts took up to 14 s under the same load.

### Changed

- `finishUnpack` counts 1,000 parts per call (2 query pages of 500; 2,000 before). The hook
  `onUnpackDetached` counts up to 1,000 parts in its one call (2,000 before); from 1,001 parts on
  its log carries the note `count.partial`.
- For an archive of more than 500 parts the call that ends the count no longer writes the log: it
  writes only its deletions of earlier parts and answers `more` with a `next` that carries
  `counted: true`. The call with that `next` counts nothing; it writes the log and the table of
  contents and answers `more` with a `next` that carries `close: true`, as before; the call after
  it only detaches the work type. Such an archive takes one call more than in 0.7.0-alpha.27; an
  archive of 10,000 parts takes 12 calls (10 counting calls, the log, the close). When the call
  that ends the count finds no new part (the previous page was full and this one is empty), it
  writes the log itself, so the answer after an unchanged `counted` always carries `close`.
  Archives of at most 500 parts end in one call, as before.
- A `next` carries exactly one of `after`, `counted: true` and `close: true`; any other `next`, or
  `counted` with another value than `true`, or with `parts` of 500 or fewer, is refused with
  `dms.bad_params` (`param: "next"`).

### Operational note

- The module's limit stays 10,000 parts per archive, with or without a transaction. Current kernels
  cap the end of an explicit transaction at 300 s, the kernel's own work after the hooks included:
  a transaction holding an archive of more than about 3,000 files is expected to fail at its end.
  Unpack such archives without an explicit transaction, where each call is bounded on its own,
  until a kernel release lifts the cap.

## 0.7.0-alpha.27 (2026-12-28)

Needs kernel 0.13.0-beta.3 or later (`minKernel` unchanged). No data changes, no new call shape.

### Fixed

- `finishUnpack` refused the close of every archive of more than 500 parts with `dms.bad_params`
  (`param: "next"`): it compared the time in `next` with the log's `at` as text, and the kernel
  gives the stored time back in its own spelling (`+00:00` instead of `Z`). The close now compares
  the two as instants. Archives that failed for good this way go through after `retry`.

## 0.7.0-alpha.26 (2026-12-28)

**Superseded by 0.7.0-alpha.27:** the close of archives of more than 500 parts is always refused.

Needs kernel 0.13.0-beta.3 or later, as 0.7.0-alpha.25 (`minKernel` unchanged). No data changes,
no new call shape. Archives of more than about 6,000 files need drones 0.7.4 or later: an older
drone allows only about one `finishUnpack` call per 5,000 files and gives up before the close.

### Fixed

- **An archive of 10,000 files gets through `finishUnpack` again.** On a slow host each counting
  call of 5,000 parts took 6 to 10 s, and the last call, which also wrote the log and detached
  `dms:UnpackPending`, ran out of the kernel's 10 s (`module.timeout`) three times in a row. The
  count now takes 2,000 parts per call (4 query pages of 500), and an archive of more than 500
  parts ends in one more call: the call that ends the count writes the log and answers `more` with
  a `next` that carries `close: true`; the call with that `next` only detaches the work type and
  sends no query, so the kernel's checks after the detach have the call's time to themselves. The
  close is bound to the log of its run: the archive must carry the log of its current content
  with the `partCount`, `byteCount` and `at` that `next` names (`parts`, `bytes`, `at`), else
  `dms.bad_params`. A drone that follows `more` and `next` as before needs no change.
- **The end of a transaction of 10,000 parts no longer runs out of time in `checkArchives`.** The
  transaction hook read every document the order changed, so the end of a drone transaction that
  stored 10,000 parts read all of them (in pages of 100) and failed after six to ten minutes. A
  document the order created and that only the module's first carrier wrote in it (the parts of
  `addParts`) is no longer read: the module's own operations arm what they create. Each archive
  judged costs a bounded number of host calls whatever its parts: one read, at most one query for
  the record of an earlier version, at most 5 queries of 10, 50 reads of parts and 50 reads of
  their images for the parts of earlier content. `addParts` orders no longer read their 50 new parts either.

### Changed

- The hook `onUnpackDetached` (the log written when a failure is discarded) counts at most 2,000
  parts in its one call (was 5,000); from 2,001 parts on its log carries the note
  `count.partial`.
- An archive that carries `dms:UnpackPending` and a log of its current content is one whose
  closing call of `finishUnpack` is still due.

### Known limits

- `checkArchives` trusts a document the module's carrier created alone in the order: it is not
  judged there. A clone (written by the cloner as well), an import (created as the caller) and a
  document someone else changed in the same order are judged as before.
- The check of parts of earlier content reads at most 50 parts and 50 of their images one by one;
  a part whose view cuts its images short passes. What lies beyond passes, as the first 50 parts
  did before.
- The kernel's own checks after the detach of `dms:UnpackPending` still grow with the parts of the
  archive; the limit of 10,000 parts per archive stays until they are measured again.

## 0.7.0-alpha.25 (2026-12-28)

Needs kernel 0.13.0-beta.3 or later, as 0.7.0-alpha.24 (`minKernel` unchanged). No migration:
`dms:UnpackLog` gains two optional attributes.

### Fixed

- **A part of earlier content held by a reference no longer stops `finishUnpack`.** In
  0.7.0-alpha.24 the check at the end of the order (`checkArchives`) asked the kernel which parts
  of earlier content are referenced. Inside the transaction hook that question did not find the
  reference of a binder (`dms:Binder.items`) to such a part: `addParts` and `finishUnpack` kept the
  part and named it in `referenced`, and the check then refused the order with
  `dms.archive_earlier_parts` naming exactly that part. The check now asks the kernel nothing:
  `finishUnpack` records in `dms:UnpackLog` the parts of earlier content it leaves in place (an
  open task, a live reference, not proven free, frozen parts inside), and the check lets a part
  pass that is recorded there, or that (or whose image) carries an open task. Every other part of
  earlier content is named, as before. A part kept by `addParts` is still there at `finishUnpack`,
  which looks at it again and records it.
- An archive whose unpacking failed this way still carries `dms:UnpackPending` (the refused order
  was not written): the drone's next attempt goes through. When the kernel attached the failure
  type after the last attempt, a `retry` of the failure in the kernel's failure list (or
  `dms:retry` with `what: "unpack"`) arms the work again, and the next `finishUnpack` writes the
  record.

### Added

- `dms:UnpackLog.unpackKept` (ids, at most 200) and `dms:UnpackLog.unpackKeptMore` (`true` when more
  parts were left in place than `unpackKept` names, or not all of them were read; the check then
  lets every part of earlier content pass). The names carry the prefix `unpack`, as attribute names
  of types that attach to documents are unique across the system. A log written before this version
  has neither and records nothing: there only the open-task check lets a part of earlier content
  pass, so an archive finished before with a part held only by a reference is refused at its next
  change until a `retry` unpacks it again.

### Known limits

- With kernel 0.13.0-beta.3, inside a drone transaction (`on` … `end`) the kernel's answer about
  references does not see a part held only by a protecting reference (such as a binder's): the
  unpacking may replace or delete that part, and the kernel refuses the transaction at `end` with
  `object.referenced`. From drones 0.7.2 on the drone repeats outside a transaction in the same attempt; with an older
  drone, set `--unpack-transaction off` (then `retry` the failure), or remove the reference first.
  Kernel 0.13.0-beta.4 and later answer inside the transaction as well.
- The check looks at the first 50 parts of earlier content of an archive, kept ones included;
  what lies beyond passes.
- The record of kept parts is not refreshed when a reference or task ends: such a part passes
  until the next unpacking writes the record anew.

## 0.7.0-alpha.24 (2026-12-28)

Needs kernel 0.13.0-beta.3 or later, as 0.7.0-alpha.23 (`minKernel` unchanged). No data changes.

### Fixed

- **Unpacking new content again no longer fails on a kept part.** Since 0.7.0-alpha.21,
  `addParts` and `finishUnpack` keep a part of earlier content that carries an open task (or whose
  image carries one), and since 0.7.0-alpha.16 one that a live reference points at; both answer
  200 and name it in `referenced`. The check at the end of the order (`checkArchives`) still
  counted such a part as left over from earlier content and refused the order with
  `dms.archive_earlier_parts`; in a transaction the kernel discarded the whole transaction, and
  after three attempts the archive stood in the failure list with its new content not unpacked.
  The check now plans the deletion as the unpacking does: a part the unpacking keeps passes; a
  part beside it that the next unpacking would delete is still named (`dms.archive_earlier_parts`
  with `part`). The check looks at the first 50 parts of earlier content and shares
  the hook's budget of questions to the kernel; what is not proven free within these limits
  passes, as `finishUnpack` keeps it. A drone changes nothing; an archive stuck this way goes
  through with the next `retry` of its failure in the kernel's failure list.

## 0.7.0-alpha.23 (2026-12-28)

Needs kernel 0.13.0-beta.3 or later (`minKernel` 0.13.0-beta.3; an earlier kernel refuses the
package with `module.kernel_too_old`). No data changes, no new `upgradeStock` step and no change
of profiles or operations; CI checks against the tag v0.13.0-beta.3.

### Changed

- **Runs on the move rule of kernel 0.13.0-beta.3.** Since that kernel `place`, `remove` and
  `move` ask the right on `*` or on one type the object has carried since its creation; types
  attached later, facets and failure types go along without a right of their own. The module's
  carrier holds `place` and `remove` on `*` as before, so every move of the module (`file`, the
  channel's filing rule, the loose objects following their whole, `alignRooms`, moving a channel,
  `upgradeStock`, `deleteChannel`) works as before; which documents it moves is still decided by
  its own checks. For a module that calls `releaseFromChannel`, `returnToChannel` or moves its own
  documents before `alignRooms`, the kernel now asks its carrier for the right on one original
  type of the document (`dms:Document` for a plain document, its own type for its subtype), no
  longer on every explicit type: a right only on a type attached later no longer moves a
  document.
- **`@movesWithHost` is gone from the module's facets** (`dms:UnpackPending`, `dms:UnpackLog`,
  `dms:EInvoicePending`, `dms:EInvoiceLog`): kernel 0.13.0-beta.3 gives the mark no effect, and
  typecat warns about it (`movesWithHost.no_effect`). The facets still move with their document,
  now by the kernel's rule.
- **Named filters with their module.** Kernel 0.13.0-beta.3 answers a lock by filter and the
  events of a filter whose name lacks its module (`@unpack` instead of `@dms:unpack`) with 400
  `filter.unknown`. Every filter the module's code and contracts name on
  these routes, and every condition in its catalog, already carries its module (`@dms:<list>`,
  `@tasks:open`); a test now keeps it so. A module's own short names in its aspects and hook
  declarations (`@needsMd`, `@stored`) are not affected. Drones that lock or
  follow a work list by its short name must use the full name.

## 0.7.0-alpha.22 (2026-12-26)

Needs kernel 0.13.0-beta.2 or later, as 0.7.0-alpha.21 (`minKernel` unchanged). No schema change.

### Changed

- **A module moves its own documents and their parts and images follow.** A module whose
  documents are of its own subtype of `dms:Document` (and that never links them to a channel)
  moves such a document to a new room itself (place in the new room, remove from the old one) and
  then calls `alignRooms {id, from: [old room], room: <new room>}`, following `next` until `more`
  is gone: the parts, images and deeper loose objects follow, as they do for `file`,
  `releaseFromChannel` and `returnToChannel`. Until now `alignRooms` with `from` refused such a
  caller (`rights.denied`: no clerk, no channel) and such a document (`dms.foreign_type`). Now the
  carrier of the module (never `dms`) that owns an explicit, not implied type of the document
  passes for every room of `from` that the carrier of `dms` reads as a room (another entry: `rights.denied`
  with `at`), and the document's types are not refused to it. Types that cannot be read make no
  owner (`rights.denied`, not an error about types). The document
  must have been created as a subtype: a module that only attached a type of its own to a plain
  `dms:Document` owns no document. The kernel's view does not tell a subtype from a type another
  module attached beside it, so on a document of a subtype every module with an explicit type of
  its own counts. `room` is still checked against the document's current rooms (another room is
  replaced by its first), the walk still leaves only rooms the document no longer lies in, and
  for that module the walk goes through followers of its own types (attachments, embedded
  documents; any other type on them of `dms`): they get no movement, are named in
  `followers.skipped` (with `left` and `recover`) while they keep a placement of their own in a
  room of `from`, and the followers of `dms` below them (rendered pages, the parts of an unpacked
  archive, the images of an attachment) move. So the module moves the document and its own-typed
  followers itself, then calls `alignRooms` (the walk follows the ends `parts`, `images`,
  `looseImages` and `looseParts`; a follower hung on the document only through a reference of the
  module's own, such as attachments, is not reached from it and gets an `alignRooms` call by its
  own id, which is not refused as a part); a follower is named only in the call of the chain
  that reaches it, so the module collects `skipped` across the calls. A follower `dms` would have
  to move (a placement of its own in a room of `from`) with a type of a third module is still
  passed over with everything below it; one that lies in the room left only through its whole is
  walked into, and only the objects of `dms` below it move. `file`, `releaseFromChannel`, `returnToChannel`, the
  move of a channel and the other callers of `alignRooms` walk as before. The rights are still
  asked before the types: a caller without rights gets `rights.denied` and learns no type. A part
  as `id` is still refused. The existing rules (a clerk in each room of `from`; the module that
  owns the document's channel in that channel's room and former rooms) are unchanged, and so is
  the answer.

## 0.7.0-alpha.21 (2026-12-26)

Needs kernel 0.13.0-beta.2 or later, as 0.7.0-alpha.20 (`minKernel` unchanged).

### Changed

- **Parts and images follow their document out of a room.** `file` with `from`,
  `releaseFromChannel` and `returnToChannel` take the document's parts and images at every level
  (also those of its loose objects, and the loose parts below the fourth level) out of the room the
  document leaves, in the same order as the document: a part or image with a placement of its own
  there gets one in the document's new room first (`room`, or the channel's room for
  `returnToChannel`), then loses the old one; a loose object below the document's own is placed in
  every room the document will lie in. The walk is the one of the channel move (since
  0.7.0-alpha.19), with its budget of 250 movements, 500 reads and 2.5 s of module time per call.
  The carrier `system` moves the followers; the caller's rights are asked for the document's own
  move as before. The answers add `followers: {placed, removed, left?, skipped?, skippedCount?,
  moreHidden?, recover?}`; what does not fit in the call goes on with `alignRooms` and the answer's `next`,
  which may now carry `from`, `room` and `walk` (the new third form of `alignRooms`, which
  therefore also impersonates the carrier `facets`). That form asks per room of `from`: a clerk
  there, or the carrier of the module that owns the document's channel when the room is the
  channel's room or one of its former rooms (so the `next` of `releaseFromChannel` works for it;
  the `next` of `returnToChannel` goes on for a clerk in its `from`); anyone else gets
  `rights.denied` before the document's types are looked at, and a part as `id` gets
  `dms.part_follows_whole`. A follower the module cannot move (a type of another module, or below
  the deepest level walked) is passed over with everything below it and the rest moves
  (`followers.left: true`, the readable ids in `skipped`, per call); `alignRooms` with
  `followers.recover` (`{id, from, room}`) takes it along once the obstacle is gone. The
  2.5 s count from the start of the call. `returnToChannel` moves the followers only after the
  caller's own `remove` went through. The kernel's view tells no provenance of a placement: a
  part's own placement in a room its document leaves is removed whoever made it, and placements
  in rooms the carrier cannot read stay. This lifts the known limit of
  0.7.0-alpha.19. Parts that earlier versions left behind are not looked for; `alignRooms {id,
  from: [old room], room}` takes them out of a room the document no longer lies in. A document
  placed in a further room without leaving one is not walked.
- **Open tasks keep their objects.** `tasks` lets whoever sees an open task delete its object, and
  the carrier `system` sees tasks in the module's rooms: a runtime test showed `retry` with
  `unpack` deleting a part that carried an open task. A task counts as open with the mark
  `tasks:Open`, or a part `tasks:Task` not `done` or `cancelled` (a task with a role of `dms` is
  the module's own). Per path:
  - `retry` (`render`: images and loose images; `unpack`: parts, loose parts and the images of a
    part) refuses with the new error `dms.open_tasks` (409, `params.objects` the first 10 objects
    the caller may read, `params.count`, `params.moreHidden`, a hint to close or detach the task
    first); nothing of the call is written.
  - `render` (images of the earlier `md`), new content (hook `onContent`), `addParts` (parts to be
    replaced), `finishUnpack` and `upgradeStock` (parts of earlier content) keep such an image or
    part, as a frozen one, and name it in `referenced`: the drone or writer cannot close the task.
  - Unchanged: deleting a document takes its parts and images along (the deleter's decision; the
    rule of `tasks` applies), `onGone` and `sweepRecords` delete the loose objects of a deleted
    document, the module's records and failure marks carry the module's own tasks, and
    `deleteChannel` refuses a foreign task part already (`dms.foreign_task`).

## 0.7.0-alpha.20 (2026-12-26)

Needs kernel 0.13.0-beta.2 or later (`minKernel` 0.13.0-beta.2, kernel feature
`weak-references`): an earlier kernel refuses the package with `module.kernel_too_old`. The CI
checks against the tag v0.13.0-beta.2.

### Added

- **Event lists for the renderers.** The renderers' work lists (`needsMdTextLayer`,
  `needsMdDocling`, `needsMdConvert`, `needsMdText`, `needsMdDoclingAfter`, `needsMdDoclingBacklog`,
  `needsMd`) read the
  document's mark of new content over the reference `document`, so the kernel carries no events
  for them (`GET /v1/filters/{name}/events` answers `filter.not_bindable`). New named filters
  without paths, `needsMdTextLayerEvents`, `needsMdDoclingEvents`, `needsMdConvertEvents`,
  `needsMdTextEvents`, `needsMdDoclingAfterEvents`, `needsMdDoclingBacklogEvents` and
  `needsMdEvents` on `dms:RenderRecord` (each
  its work list without the branches of the mark) and `contentPendingEvents` on `dms:Document`
  (`contentPending.exists()`), carry events: a renderer follows them, locks by the work list, and
  asks the work list in its pauses as a fallback (drone contract, section 4). Not for locking. The
  profile `dms:renderer` reads both types. The CI asks the kernel's model that the event lists are
  bindable and the work lists are not (`tools/catalog-check`).

- **Weak references** (`@weak`): `dms:Channel.channelReaders`, `dms:ScanSource.readers`,
  `dms:Document.concerns`, `dms:RenderRecord.document`, `dms:UnpackRecord.document`,
  `dms:Image.of` and `dms:Document.containerOf` protect no target; the kernel ends their links
  when the target is deleted, in the same order, and runs no link hook for that. `kernelFeatures`
  adds `weak-references`. The CI asks the kernel's model which references of the module are weak
  (`tools/catalog-check`).

### Changed

- Deleting an account or group that reads channels ends its reader links through the kernel, for
  any number of channels; its assignments end with it. A group deleted by cascade (lying in a
  deleted room, or in an account's own room) is covered as well.
- Deleting an object that documents concern is no longer refused for them; the link ends for good
  (only the document's history shows it), also for an object deleted by cascade. `deleteChannel`
  no longer answers `dms.referenced` for a document that concerns the channel; a task that
  concerns it still does.
- A document is never refused for the module's own records, loose images and loose parts, however
  many it has (the limit for large archives of 0.7.0-alpha.16 is gone), and `blockers` on a
  document no longer names its own rendering record (it did for every rendered document, since
  the kernel's trial delete runs no hooks). `onGone` and `sweepRecords` find those objects by
  `documentId` and `looseOf` as before.
- A drone's lock on a record of a document being deleted refuses the delete with the kernel's
  `lock.held` when the kernel ends the record's link, in the deleter's order and without the
  module's hint; for a caller who cannot read the record it comes in a short form, where `expires`
  may be absent. Clients then wait with a back-off (client contract, section 6).
- Deleting a document inside an explicit kernel transaction: the limit of 0.7.0-alpha.16 is
  lifted with kernel 0.13.0-beta.2 (the record's link is weak, and the kernel runs the `leave`
  hooks at the end of a transaction with what was deleted).
- `onGone` no longer ends the links of records past its cap (the kernel ended them); its answer
  counts in `unlinked` only links it still found and ended.
- **Objects deleted earlier in the same order read as gone.** Kernel 0.13.0-beta.2 answers module
  code's `get` of an object that the same order deleted with the object as it was before the
  order, marked `"deleted": true`, where it answered `object.not_found`. The module's reads map
  such an answer to `object.not_found` (`get`, and `ends` of such an object), so every operation and hook (`onGone`,
  `checkArchives`, deletes of records, parts and images followed by reads in the same call) treats
  a deleted object as gone, as before; the unchanged answer stays available to code that needs
  the state before the delete. No change for clients.

### Removed

- The hook `onCarrierGone` of 0.7.0-alpha.16 to 0.7.0-alpha.19 (on `base:Carrier`): the weak reader links replace
  it. Its error `dms.readers_not_released` no longer occurs.

## 0.7.0-alpha.19 (2026-12-26)

Needs kernel 0.13.0-beta.1 or later, as 0.7.0-alpha.18.

### Fixed

- **Moving an adopted channel takes the parts, images and loose objects of its documents along.**
  `addParts` and `render` create parts and images in the first room of their whole, the channel's
  room: besides the placement through the whole they keep one of their own there. When
  `adoptChannel` moved a channel to another room, it ended only the documents' own placements in
  the old room; their parts and images kept theirs (parts are not at `arrivals`), `formerRooms`
  was emptied all the same, and readers of the old room still saw them. Loose images and parts
  stayed there as well until the caller aligned them (`align`). Now, in the same order as the
  document, each part and image at every level that has a placement of its own in a room of
  earlier moves gets one in the channel's new room and loses the old one (it keeps one of its
  own, so unlinking it from its whole later still leaves it a room), and the module's loose
  objects at the document or at any of its parts (also the loose parts below the fourth level)
  are placed in the rooms the document will lie in and taken out of the old ones. This also holds
  for a document whose own placement left the old room in an earlier call: a repeat with the
  channel's room takes its followers out.
  - **Bounded per call:** each call has a budget of 500 reads (the page, the documents, their
    types, the followers), 250 movements and 2.5 seconds of module time (the kernel's deadline of
    10 s also covers its own work on the order). Once it is spent, the call stops before
    the next document or within a document's followers, the movements planned so far go, and
    `next` goes on there: `at` (no longer a multiple of 100) and, within a document, `walk`, where
    the walk stood. Pass `next` unchanged. Size alone never leaves a document. A document counts
    in `moved` once, in the call that ends its walk. A `walk` that no longer leads from the
    document (another object at a position, a position beyond its end) starts the document's walk
    again; a follower deleted between two calls can shift the positions and be passed over by a
    resumed walk, and the closing pass of the move takes it along.
  - **The check before the move is bounded too:** the types of the channel's documents are read
    within the same budget; when it is spent, nothing moves yet and the answer has `more` and
    `next` with the new `checked` (the position checked so far); the call with `next` goes on
    from there. The kernel's own moving of the documents by the filing rule, within the order of
    the move, is outside the module's clock.
  - **Left as it is:** a document one of whose followers carries a type of another module, cannot
    be read in full, is not read by the carrier although it is there, has no `placements` or lies
    deeper than 32 levels (`skipped`; the channel keeps the room in `formerRooms` and the last
    answer says `left: true`). When earlier calls took part of its followers along already, those
    stay in the new room. A part at `arrivals` that its whole takes along in the same call is not
    counted as left. A room of `formerRooms` the document keeps by a placement through its whole,
    or by another module's placement rule, stays a room of its followers.
  - The answer no longer has `align`.
  - **The call that moves the channel only relinks it** (after the check): it writes
    `formerRooms`, relinks the room and answers `more` with `next` (`at: 0`); the calls with
    `next` move the documents and their followers. The kernel moves every document by the filing
    rule, and the parts with their wholes, within the relink's order and outside the module's
    clock; with the first page moved in the same call, a channel with an archive of 1000 parts
    hit the kernel's deadline. For archives of several thousand parts the call that moves the
    channel, or the one that moves that document, can still come near it; the kernel then rolls
    the order back, and the same call can be repeated.
  - Step `movedDocuments` of `upgradeStock` does the same, with 2.5 s of module time per section
    (4 s for the other steps), 500 reads and 250 movements per document; a document whose followers do not get through stays open for the
    next pass (each pass starts its walk anew), and so does a document left (before, it counted
    as unmigratable). While a document of the pass is open, step `movedChannels` keeps
    `formerRooms` of every moved channel (before, it emptied them, and the old room of a document
    left was lost). `movedChannels.documents` counts a document once its move is through,
    `skipped` the documents left in the first pass; `movedChannels.looseLeft` stays 0.
  - Not found: parts that a move by an earlier version left in an old room whose `formerRooms` is
    already empty, and the followers of a document of another module (it is not walked).

### Documentation

- **Loose parts below the fourth level after `file` and `releaseFromChannel`.** The developer
  documentation said that such a loose part lies in every room of the outermost archive. That
  holds when it is created; `file`, `releaseFromChannel` and `returnToChannel` align only the
  loose objects directly at the document they move, so those of an archive at the fourth level
  follow once `alignRooms` is called with that archive's id (a known limit since 0.7.0-alpha.3,
  stated in the operator guide). The developer documentation now says so and how to align them.

## 0.7.0-alpha.18 (2026-12-26)

Needs kernel 0.13.0-beta.1 or later, as 0.7.0-alpha.17.

### Fixed

- **A task on a loose object or a record no longer refuses the caller.** The kernel answers a
  write check without a type for every explicit type of the object, the task part included, so a
  caller that may write the module's part but not an attached `tasks:Task` (even a closed one) was
  refused. The checks now ask for the module's own type: `file` (and `releaseFromChannel`,
  `returnToChannel` with loose parts) asks `write@dms:Image` at a loose image and
  `write@dms:Document` at a loose part instead of `write`: a caller who may write the loose
  object's own part but not a part attached to it (such as a task) got `rights.denied`. Any other
  type attached to a loose object (a task, the module's work types) is left out of the check; loose
  objects follow their whole without the check for another module's type, as in `alignRooms`.
  `render` asks `write@dms:RenderRecord` on the document's rendering record, also for the answer
  `done: "document_gone"` (a renderer whose record carries a task, such as one given up earlier,
  got `rights.denied` or `object.not_found`).

## 0.7.0-alpha.17 (2026-12-26)

Needs kernel 0.13.0-beta.1 or later, as 0.7.0-alpha.16.

### Fixed

- **Moves of documents that carry a type of another module.** Kernel 0.13.0-beta.1 checks `place`
  and `remove` on every explicit type of the object (only `@movesWithHost` facets are exempt). The
  carrier `system` held them only on the module's own types, so every move by the module failed
  (`rights.denied` for the module's own orders, `placement.denied` for the filing rule) once a
  document carried another type, such as an attached task
  (`tasks:Task`, `tasks:Open`, `tasks:Escalation`) or another module's facet: `file`, the filing
  rule `documentsAtChannel` (applied by the kernel as `system`), the loose images and parts placed
  in the rooms of their whole, `alignRooms`, `adoptChannel`, the steps of `upgradeStock` that place
  or move, and the placements `deleteChannel` ends. The profile `keeper` now holds `place` and
  `remove` on every type (`*`) at the root: a right per type of another module cannot be declared
  ahead. The module's code still decides what moves: `file`, `releaseFromChannel`,
  `returnToChannel`, the move of a channel's documents and `upgradeStock` read the document's types
  as the carrier `facets` (which reads every type; `system`'s view shows only its own) and refuse or
  skip a document with another module's type. The filing rule `documentsAtChannel` (the kernel's)
  and the loose objects following their whole (`alignRooms`) may move such documents. The
  operations `file`, `releaseFromChannel`, `returnToChannel` and `upgradeStock` now also act as
  the carrier `facets`.
- **A document with an attached task is filed.** `file`, `releaseFromChannel` and
  `returnToChannel` no longer refuse it with `dms.foreign_type`, and `adoptChannel` no longer counts
  it as a document of another module (`dms.channel_foreign_documents`): the task part and its
  marks do not make a document another module's object. The task moves with the document, and
  where it can be seen follows the document's rooms; no right of the caller on tasks is asked. Any
  other type of another module still refuses, as before (that module moves the document). A
  calling module's carrier (`releaseFromChannel`, `returnToChannel`) needs `place` and `remove` on
  `tasks:Task` too (or on `*`).
- **Moving an adopted channel refuses a document with a facet the caller cannot read.**
  `adoptChannel` with another room read the channel's documents as the caller for
  `dms.channel_foreign_documents`, so a document with a type of a third module that neither the
  caller nor the carrier reads passed the check; the move then skipped it (`skipped`), its own
  placement stayed in the old room and `formerRooms` was emptied. The check now reads every type
  (the carrier `facets`), an attached task excepted, and refuses the move before anything changes.
- **A document a move leaves keeps the old room in `formerRooms`.** A part, or a document the
  carrier cannot read or move, left by `adoptChannel` (`skipped`) no longer lets the last page empty
  `formerRooms`: the rooms stay, so the document's own placement there stays known, as the steps of
  `upgradeStock` already kept them. `next` carries `left`, whether the pass left a document so far
  (the new parameter `left?`), and the last answer says `left: true` when rooms were kept.
- **`dms.moves_pending` names the documents still in the old rooms** (`params.documents`, at most
  10 the caller may read, `count`, `moreHidden?`, `countTruncated?`), and its hint says what frees a
  channel held by a document that stays: `releaseFromChannel`, removing its own placement in the
  old room, or its module removing its type.

## 0.7.0-alpha.16 (2026-12-26)

Needs kernel 0.13.0-beta.1 or later: released only after that kernel is tagged.

### Added

- **Clone rules for the module's types** (kernel 0.13.0-beta.1 clones objects, `{"op": "clone"}`).
  Documents (also other modules' subtypes, with their parts, nested archives included) and binders
  can be cloned; a clone is a new document, rendered, unpacked and read anew. The table per type,
  and who may clone, is in the developer documentation (types, "Cloning").
  - `@notClonable`: `dms:Channel` (a copy cannot work: its room and each released document take one
    channel, its readers' rights come from a link hook a clone does not run, and room, kind and
    ingest lists are the module's; any object carrying a channel, such as another module's
    mailbox, answers `409 object.no_clone`), `dms:Image` (left out of a document's clone, which is
    rendered anew; a clerk may not create images, so a clone carrying them would be refused),
    `dms:RenderRecord`, `dms:UnpackRecord` and `dms:UpgradeFailure` (a second work item or failure
    mark for the same object).
  - `@noClone` on facets: `dms:UnpackLog` (the clone is unpacked anew; a clerk may not create the
    log), `dms:EInvoiceLog` (the data read lies in another module, for the source),
    `dms:Rendition` and `dms:UnpackAttempt` (deprecated state). The work types `dms:UnpackPending`
    and `dms:EInvoicePending` and their failure types are left out by the kernel's default for
    `@noFreeze` facets. A clone of a document or a binder thus needs `create` on `dms:Document` or
    `dms:Binder` only, which a clerk holds.
  - `@noClone` on attributes and references of `dms:Document`: `channel` and `source` (a clone did
    not arrive through a channel; the filing rule does not place it), `contentPending`,
    `containerOf` and `looseOf` (a cloned loose part is a document of its own), `unpackState` and
    `archiveRun` (deprecated). `contentHash` is taken over: another module may keep its key there.
  - No value of the module is unique per room or tenant: a clone into the room of its source does
    not collide; it is stored like every duplicate and is not marked `duplicateOf` its source.
  - A task on a document (module tasks): with tasks up to 0.8.0-alpha.3 it is taken over when the caller can read it
    (the caller then needs `create` on `tasks:Task` and `tasks:Deadline`, the clone carries the open
    task a second time, and an escalated task makes the document unclonable for a clerk); a caller
    who cannot read the task clones the document without it, silently; from tasks 0.8.0-alpha.4 it stays with the original. Take it off
    before cloning with an earlier tasks.
  - A live clone keeps its source from being deleted (`object.referenced` over `clonedFrom`) until
    the clone is deleted or the link is ended.
- **Hook `onCloned`** (after `create` of `dms:Document`; other creates pass at once): the kernel
  runs no content, text or link hook for what a clone takes over, so the hook gives each cloned
  document, in one order, what new content gets without looking for records: a rendering record
  with `hasMd = false` and the taken-over `md` and `mdplain` ended (their images were not cloned;
  a mail keeps its texts), `dms:UnpackPending` for an archive (its unpacking keeps the parts that
  came along and makes no second part of a path; an unpacker that uploads without querying first gets `dms.duplicate_part` for those paths), `dms:EInvoicePending` in the room of a channel
  whose switch is on. It sets `archiveId` at the parts cloned with their archive to the clone of
  the archive and empties `archiveId`, `archiveSha256` and `archivePath` at a clone in no archive.
  A file of an archive cloned without its archive (the kernel would hang the clone at the same
  archive as a second part at the same path; told by the operation's `ref`, which the kernel gives
  only to the object the clone names) is refused with the new error `dms.part_clone` (409);
  `_may.clone` still says `true` for it. A single file is copied by downloading and importing it.
  A clone is one order under the kernel's time budget: measured on kernel 0.13.0-beta.1 at about 45 to 50 ms per part, an archive of up to about 200 parts clones (200 parts in 9.5 s), and from about 300 parts the order fails with `module.timeout` and writes nothing. Clone larger archives by downloading and importing them.
- **Hook `onCarrierGone`** (after a `delete` of `base:Carrier` that the order names, so of an
  account or group deleted on its own): the kernel refuses a delete while a live object points at
  it (`object.referenced`); the hook ends the module's links to the deleted carrier in the same
  order, as the carrier `system`: readers of channels (`channelReaders`) and the former list of
  scan sources (`readers`). One question to the kernel (`blockers`) per delete, a few more only
  when the kernel's answer is longer than a page; when it counts more than 400 references, the hook
  writes nothing and the delete is refused (take the carrier off its channels first). A failing
  unlink fails the delete with the new error `dms.readers_not_released` (409). A channel's room and
  `concerns` still refuse the delete, and so do the reader links of a group deleted along with its
  room (the kernel runs no hook for it): take the group off its channels, or delete it first.
- The CI asks the kernel's model what a clone does with each type (not clonable, left out, the
  marks of attributes and references, no facet of the module taken over) and fails when it differs
  from the documentation (`tools/catalog-check`).

### Changed

- **Kernel pin.** The CI checks the module against the kernel tag v0.13.0-beta.1 (before:
  v0.13.0-alpha.4): `kernel-ref`, the load check and `tools/catalog-check` (the tag's commit) name
  it, and the CI step "Same kernel everywhere" compares it with `minKernel` in full. The WIT of
  the component (`ops/wit/module.wit`) is the tag's, unchanged in its interface (comments only).
- **`kernelFeatures: ["blockers", "clone"]`** in the module declaration: a kernel that does not
  list both features under `GET /v1/version` refuses the package
  (`module.kernel_feature_missing`).

- **Live references protect what they point at.** Kernel 0.13.0-beta.1 refuses a whole order
  (`object.referenced`) that deletes an object a live object outside the order still points at.
  Where the module deletes several objects in one call, it asks the kernel first with the new host
  function `blockers` (as its carrier `system`), leaves the referenced objects in place and deletes
  the rest, instead of having every deletion of the call fail:
  - the deletion of parts (`retry` with `unpack`, the parts `addParts` replaces, the parts of
    earlier content in `finishUnpack`, the step `openRuns` of `upgradeStock`): a page of up to 200
    candidates is asked in one question first (the next page in the same call when it leaves
    nothing to delete, at most 4), a referenced part stays as a frozen one does (its
    own parts go, the parts above it stay, so an archive above a referenced part counts as
    referenced too), the batch of 50 is planned from the rest and asked once more before it goes;
  - images and records in `retry` and `render`, records and loose objects in `sweepRecords`
    (a marked document with a referenced record keeps its mark), images of the earlier content in
    the hook `onContent`, failure marks and unpacking records in `upgradeStock` (a referenced
    unpacking record is not brought over and counts as unmigratable; a later run brings it over
    once the reference ends);
  - the hook `onGone`: a referenced record or loose object of the deleted document is not deleted
    but lets go of the document (its `document`, `of` or `containerOf` link ends), so that the
    deletion of the document goes through; `sweepRecords` takes it later. A referenced failure
    mark stays. Records past the first 20 of a kind and loose objects past the first 50 (up to 400
    more of each) let go of the document the same way, without a question, and `sweepRecords`
    deletes them: a direct delete of a big archive is not refused for the module's own objects
    (new answer field `unlinked`).

  A link of the module's own records to their document does not count when the document has
  content, or when the carrier cannot read it any more (deleted earlier in the same order):
  `onGone`, which runs for documents with content, takes them in the same order. To a live
  document without content it counts like any other reference. References the carrier may not
  read are found by halving the candidates; a single object whose question stays unclear or is
  refused counts as referenced. One call asks at most 16 questions; past them only what was
  proven free is deleted. The first question of a batch refused for another reason leaves the
  delete as before.
- New answer field `referenced: {count, items: [{id}], moreHidden?, more?}` in `retry`,
  `sweepRecords`, `upgradeStock`, `render`, `addParts`, `finishUnpack` and the hooks `onGone` and
  `onContent`: `count` the referenced objects the caller may read, `items` the first 10 of them,
  `moreHidden: true` when the carrier found others, `more: true` when objects were left in place
  without a proof (the budget of questions was spent, or the referenced parts fill the page).
  Neither the referencing objects nor the number of references are named; the hooks name no ids.
  `more` of the parts walk is set only by a call that deleted something, so it never loops on
  references.
- `deleteChannel` refuses a channel or room that live objects point at with the new error
  `dms.referenced` (409, `params.count` the referencing objects the caller may read,
  `params.moreHidden`), instead of the kernel's refusal.
- Drone contract, reading e-invoices (section 10.3): `found` means that an e-invoice was read;
  whether the drone stored its data says the note. Until the target type of the data is settled, a
  drone reports `found` with the note `einvoice.data_not_stored`.
- The component is built against `i3cm:module@0.13.0` (before: `0.11.0`). `minKernel` is
  `0.13.0-beta.1`: an earlier kernel refuses the package with `module.kernel_too_old`.

### Assumptions (to be confirmed)

- Halving, not one question per candidate, for references the carrier may not read; at most 16
  questions per call; a page of 200 candidates for the parts walk.
- A record's link to a document without content counts as a reference (rather than deleting the
  records of such a candidate in the same batch).
- `onGone` ends the link of up to 400 records of each kind and 400 loose objects past its caps.
- Hook answers (`onGone`, `onContent`) name no ids, as it is not certain that they never reach the
  writer.
- A referenced unpacking record in `upgradeStock` stays unmigratable until the reference ends (the
  types are not brought over with an ended link).
- Excluded parts are not carried in a cursor: each call asks its page again.

## 0.7.0-alpha.15 (2026-12-25)

### Added

- **Reading e-invoices, first form** (the calls may still change before 0.7.0). `dms` keeps only the
  state of the work; the drone reads the invoice and writes its data into another module's type
  with its own rights there (no invoice data type in `dms`).
  - `dms:Channel` has the switch `einvoiceDetection` (boolean, off when absent), a parameter of
    `createChannel`.
  - The work type `dms:EInvoicePending` (`einvoiceSha256`; `@noFreeze`, `@retries(3)`, failure context
    `dms:einvoice`, failure type `dms:EInvoicePendingFailure`) is attached by the content hook to a
    document that is not frozen, with content of `application/xml`, `text/xml` or
    `application/pdf`, in a channel whose switch is on (the document links the channel, or lies in
    its room). New content moves it to the new hash, or takes it off when the switch is off or the
    media type is another; a log of the current content stops it.
  - The log `dms:EInvoiceLog` (`einvoiceSha256`, `einvoiceOutcome`: `found` | `none` | `failed`,
    `einvoiceAt`, `einvoiceTool`, `einvoiceToolVersion`, `einvoiceNotes`).
  - **Why the attribute names carry the prefix `einvoice`:** both types attach to every document,
    other modules' subtypes such as mails included, and the kernel resolves an attribute named
    without its type in a filter, view or query at such a type through all attachable types. With
    a plain `outcome` the module mail could not be installed next to this version: its filters
    name its own `outcome` that way, which became ambiguous (`path.ambiguous`), and the filter
    language cannot name the type. So the module's rule is now: attribute names of its attachable
    types are unique across the system, prefixed by the type's purpose (names such as `outcome`,
    `lane`, `importedAt` or `failedAt` never appear there). The parameter `outcome` of
    `finishEInvoice`, its answer and the answer `{id, sha256}` of `retry` keep their names.
  - The named filter `einvoice` (work list), the drone profile `dms:einvoiceReader` and the
    operation `finishEInvoice {id, outcome, contentHash, tool?, toolVersion?, notes?}`, which
    writes the log and takes the work off; a repeat after that is `dms.einvoice_closed` (409,
    final); an id the caller cannot read is `object.not_found`.
  - `retry` with `what: "einvoice"` attaches the work for the current content (whatever the
    switch says), with the new errors `dms.not_einvoice_media` (422) and `dms.einvoice_frozen`
    (409).
  - Turning the switch on gives documents already stored no work; turning it off takes no work
    off. A failure discarded in the kernel's failure list leaves no log.
  - `dismiss` with `what: "einvoice"` takes the work off when no failure is open (no log);
    with an open failure it names the failure list.
  - The profile `dms:einvoiceReader` is declared at the empty room `dms-nobody`: an administrator
    assigns it at the rooms of the channels it reads (or at the root room on purpose). Work a
    clerk started outside those rooms is taken off with `dismiss`.
  - The switch is changed only by a channel admin at a channel `dms` made, or by the carrier of
    the module that owns an adopted channel (`dms.channel_managed` otherwise, also for the intake
    responsible): it decides that the content is read into another module's data.
  - `finishEInvoice` asks `write` on the work type before it answers removed content.
  - New content while a failure stands is not read until the failure is resolved.
  - **Assumptions of this first form, to be confirmed:** a document is in a channel when it links
    the channel or lies in its own room; `retry` does not ask the switch; the outcome `failed` is
    a final result, not a failed attempt; a discard leaves no log; the switch is a channel
    admin's decision; `dms.einvoice_closed` is answered to any reader of a document without the
    work, ahead of the right on the work type.
  - Clerks may delete, and the module's carrier keeps, the new types; `dms:preparationResponsible`
    reads them with their versions and resolves their failures. A module that freezes documents
    of `dms` needs `freeze` on `dms:EInvoiceLog`.

### Upgrade notes

- On kernel 0.13.0-alpha.4 an account of another module that deletes a standalone document of a
  channel whose switch is on needs `delete` on `dms:EInvoicePending`, `dms:EInvoicePendingFailure`
  and `dms:EInvoiceLog` as well (a later kernel no longer counts facets and failure types), as it
  needs `freeze` on `dms:EInvoiceLog` to freeze one.
- Deleting documents: an account that deleted standalone documents without
  `delete@dms:Document`, holding `delete` only on a type attached to them later (such as the
  failure types), is refused now; give it `dms:clerk` (or `delete@dms:Document`) where it is to
  delete. Clerks, the module's carriers and other modules deleting their own subtypes are not
  affected.

### Changed

- **A standalone document is deleted with `delete@dms:Document`** (hook `guardDocument` on
  `delete`): the module's own rule, which holds whatever the kernel's rule for deleting a whole
  object is. Also allowed: the module's carriers, and for another module's subtype of
  `dms:Document` a caller with `delete` on one of its own explicit types (outside `dms` and the
  task part). A right on a type attached to a document later (a facet, a work or failure type,
  such as those `dms:preparationResponsible` resolves) does not delete it. Anyone else gets
  `rights.denied`, status 404 in the module's error (the module's status for a missing right). An
  error of a rights question fails the delete. Assumption, to be confirmed.
- The text of the error `dms.failure_open` names the work in general (it is now answered for
  unpacking and for the reading of e-invoices).

### Documentation

- A document of a channel always stays in the channel's room (placement rule
  `documentsAtChannel`): `file` and the kernel's `move` only add a room, and only a module that
  adopted the channel takes a document out (`releaseFromChannel`).
- The deprecated profiles `dms:sourceReader` and `dms:sourceAdmin` stay declared without rights: a
  module that stops declaring a profile leaves its last rights in force in the kernel, so they are
  not removed (ADR 0022, no. 6).

## 0.7.0-alpha.14 (2026-12-25)

### Fixed

- **Deleting objects with an open task under `tasks` 0.8.** From `tasks` 0.8 an open task, or one
  with a role, carries the marks `tasks:Open` and, once escalated, `tasks:Escalation`; the kernel
  asks `delete` on every type of an object it deletes, the marks included, which the module's
  carrier does not hold. Every delete of the module that can meet a task part (its own task on a
  channel in `deleteChannel`, on rendering and unpacking records, on failure marks of
  `upgradeStock`; and a task anyone attached to a document, a part of an archive or an image) was
  refused, and with it the whole order. Now the same order detaches `tasks:Task` right before the
  delete (the marks go with it; the kernel ends the task's links with the detach, so no unlink is
  ordered, which would be ambiguous at an end such as `concerns` that a document has as well), from
  the object as read immediately before. Nothing else changes: the task went with its object before, and does now. This holds for
  objects in the rooms `dms` and `dms-work`, where the carrier holds `delete` on `tasks:Task`;
  elsewhere (the rooms documents are filed into) the delete of an object with an open task stays
  refused until the task's owner takes the task off, as before. A task with the role of another
  module is not taken off (only that module's carrier may), and `dms` leaves a task with a parent,
  subtasks or a recurrence alone; `deleteChannel` still refuses a channel with a
  task that is not the module's (`dms.foreign_task`). Works with `tasks` 0.7 as well. The counts
  of deleted objects (`deleted`, `partsDeleted`) count deletions only.
- **The marks of a task are no type of another module.** `deleteChannel`, `adoptChannel`,
  `releaseChannel`, `releaseFromChannel` and `returnToChannel` no longer take `tasks:Open` or `tasks:Escalation` on
  an object (as a caller who reads them sees it) for a type by which another module owns it; like
  `tasks:Task`, they belong to the task part.

### Changed

- **Limit of 10,000 parts per archive, with or without a transaction** (drone contract, section
  9.4; was 25,000 without a transaction). The kernel's checks of every part after the last call's
  detach of `dms:UnpackPending` cost more the more parts of other archives the tenant holds: on a
  tenant with about 45,000 such parts, 25,000 parts without a transaction failed three times out
  of three (`module.timeout` in the hook `dms:checkArchives` after 11 to 15 s), 15,000 passed (the
  last call 27.6 s), 10,000 in one transaction passed (its end 170 s). Drones report
  `archive.too_large` beyond 10,000 parts and keep waiting at least 60 s for the last call and at
  least 300 s for the end of a transaction. The limit goes up once the kernel's detach no longer
  checks every part of the whole.

## 0.7.0-alpha.13 (2026-12-25)

### Changed

- **The id lists of `upgradeStock` name only what the caller can open.** `failedIds`,
  `unmarkedIds`, `openIds` and `unmigratableIds` keep only the ids the caller reads (a read as the
  caller, any type; a failed read lists nothing). The counts are unchanged and tenant-wide: an
  object the caller cannot read is counted, not listed. Each list is the first ones the caller
  reads among the first 50 found; at most 200 ids are read per call for this. (0.7.0-alpha.12 did
  this for assignments in `unmigratableIds` only.) This is a convenience, not a boundary: whoever
  may run `upgradeStock` acts tenant-wide through the module's carrier and still sees ids of stock
  objects in `next`, in the errors `dms.upgrade_object_failed` and `dms.upgrade_mark_failed` and
  in the failure marks (`objectId`); the same holds for `sweepRecords` and the `skipped` lists of
  `alignRooms` and `file` (client contract, section 4.3; tenant-admin guide).

- CI checks the module against kernel 0.13.0-alpha.4 (was 0.13.0-alpha.1); `minKernel` stays
  0.13.0.

## 0.7.0-alpha.12 (2026-12-25)

### Changed

- **`dms:sourceReader` and `dms:sourceAdmin` give no rights any more.** Both stay declared,
  deprecated since 0.7.0-alpha.3, now with an empty list of rights; up to 0.7.0-alpha.11 they had
  the rights of `dms:channelReader` and `dms:channelAdmin`. At the sync of a tenant the kernel
  replaces their rights, so every assignment left of them gives nothing, also one of another
  origin (the copy of an invited agent, a rule) that the module may not end. **Before the upgrade,
  assign `dms:channelAdmin` (at the module room) to every holder of `dms:sourceAdmin`**, or they
  lose the administration of channels. **Also before the upgrade, handle every other assignment
  the step `sourceAssignments` leaves** (`sourceAssignments.left`, listed among
  `unmigratableIds`): one of `dms:sourceReader` at another room, at the room of an adopted
  channel, at a frozen channel, with the profile's own rooms or of another origin. No run of
  `upgradeStock` migrates these, and their holders stop reading there with the upgrade: give each
  holder what it needs instead (a reader link at the right channel, or `dms:reader` at the room),
  then end the old assignment. The tenant administration finds them all through the named filter
  `dms:upgradeSourceAssignments` on `base:Assignment`. A holder of `dms:sourceReader` at a
  channel's room that `upgradeStock` has not replaced yet stops reading there until the step
  names it as a reader of the channel (run `upgradeStock` before the upgrade; a run after it
  heals the same way). A later version stops declaring both profiles.

### Added

- **`upgradeStock` counts what is left of the deprecated profiles.** The last answer of a run has
  `deprecatedProfiles: {sourceReader, sourceAdmin, ids?}`: the assignments of both profiles still
  there, counted as the module's carrier sees them, and `ids`, the first 50 of them the caller can
  read (one the caller cannot read is counted, not listed). The count belongs to the step that
  reports, only reads, and goes over calls like the count of the failure marks (at most 1,000
  objects read per call; `next` carries `deprecated` while it runs). The administration of the
  tenant ends what is listed.

### Fixed

- **`unmigratableIds` of `upgradeStock` lists no assignment the caller cannot read.** The step
  `sourceAssignments` finds assignments as the module's carrier; the last answer listed their ids
  whatever the caller could read. Such an assignment is still counted in `unmigratable`, but no
  longer listed.

### Unchanged

- `dms:ScanSource` and `dms:Document.source` stay declared and only read: frozen documents carry
  only `source`, and a frozen reference cannot move to `channel`.

## 0.7.0-alpha.11 (2026-12-25)

### Fixed

- **`finishUnpack` finishes large archives.** It ran into the kernel's 10 s limit for module code
  (`module.timeout`) from about 1,500 parts on, with and without a transaction: to find the parts
  of earlier content it read every part of the archive one by one (one `get` per part, the bulk of
  the time), and it counted the parts in one call (at most 10,000, then the note `count.partial`).
  Without a transaction the parts stayed without a log, and after three attempts the archive went
  to the kernel's failure list. Now the parts of earlier content are found by a query on
  `archiveId` and `archiveSha256`, and only they are read; the count goes in steps of 5,000 parts
  (10 queries of 500) per call, answered `{id, more: true, next, counted}` until the last call,
  which writes the log and detaches `dms:UnpackPending`. A call with `next` writes nothing until
  then, so a repeat after a lost answer gives the same answer, and inside a transaction the calls
  add no objects but the deletions, the log, `md` and the detach. Every part is counted: no
  `count.partial` any more (drone contract, section 9.4). **Limit: 25,000 parts per archive.**
  The last call's detach of `dms:UnpackPending` makes the kernel (up to 0.13.0-alpha.3) check every
  part again: one step counts against the 10 s of the request, a second adds wall time after it.
  Measured 33 s of wall time at 30,000 parts, `module.timeout` at 50,000. Drones report
  `archive.too_large` beyond 25,000 parts (10,000 inside a transaction) and wait at least 60 s for
  the last call.
- **`addParts` reads only the parts it replaces**, not every part of the archive: replacing a
  part of earlier content in a large archive no longer runs out of time.
- **`upgradeStock` (step of open runs of earlier versions) finds the parts to delete by query** on
  `archiveId`, as `finishUnpack` does, instead of reading every part of the archive.
- **The hook `onUnpackDetached`** (a discard in the kernel's failure list) counts at most 5,000
  parts in its one call and notes `count.partial` beyond.

### Changed

- **Update unpacking drones before the module.** A drone that does not know the answer `more` of
  `finishUnpack` takes it as done and releases its lock; the archive comes back in the list
  `unpack` and the drone takes it again and again, without a failure the kernel counts.
- **`partsDeleted` of `finishUnpack`** is, in the last answer, the sum over the calls with
  `next`; the calls with `partsMore` before them name their own.
- **`partsKept` of `finishUnpack`** counts the frozen parts of earlier content of the archive
  itself (found by `archiveId`, at most 500), in the last answer. Before, it counted the frozen
  parts the walk met in that call, frozen parts inside a part of earlier content included.

## 0.7.0-alpha.10 (2026-12-25)

### Security

- **An unknown id and an object the caller cannot read get one answer.** Several operations
  answered an id that names nothing differently from an existing object the caller may not read,
  so a caller could tell that the object exists. Now every operation reads the object as the
  caller first, and both get the same answer (error id, status, params and hint) before any right
  or state of the object is looked at, for every account; nothing is written. For documents the
  answer is `object.not_found` (404) with the id only. Fixed were:
  - `retry` and `dismiss` answered an unknown id with `rights.denied` (or `done: "document_gone"`
    to a clerk in the module room) and an unreadable document with `object.not_found`;
  - `render` added the hint `check the id` to an unknown id;
  - `addParts` and `finishUnpack` answered an unknown id `done: "document_gone"`, even to an
    account without the unpacker profile, and an unreadable archive `object.not_found`; a gone
    archive is now always `object.not_found`. They ask `derive` before telling the archive's state
    (`dms.not_an_archive`, `dms.unpack_closed`, `dms.failure_open`, `done: "no_content"`), and
    `write` on `dms:UnpackPending` once the archive carries the type (the kernel answers that
    right `false` at an archive without it, so a closed archive stays `dms.unpack_closed` for the
    unpacker);
  - `import` answered a channel the caller can neither read nor deliver into with `rights.denied`
    or the channel's type, and an unknown one with `dms.bad_channel`; it now answers
    `dms.bad_channel` for both;
  - `import` with `room` told any caller whether the room is a channel's or a reserved room. The
    room is now checked as the carrier after the caller's create, in the same order, and the
    refusal takes the create back: a caller the kernel does not let create there gets the
    kernel's refusal of the create (as for a room that does not exist), not `dms.channel_room` or
    `dms.reserved_room`;
  - `retry` and `dismiss` on a document the caller reads but the module's carrier cannot read
    answer `object.not_found` (before: the kernel's error of the carrier's read);
  - `acceptFailure` accepted a failure mark the caller cannot read; it now answers as for an id
    that is no mark.
  `file`, `alignRooms`, `releaseFromChannel`, `returnToChannel` and `deleteChannel` answer with
  the module's `object.not_found` instead of passing the kernel's error on. A test runs every
  operation that takes an id with an unknown id and with an unreadable object, with and without
  the operation's profile, under the kernel's read rule, and compares the answers.

### Fixed

- **`done: "document_gone"` only for the renderer or clerk whose work it ends.** It is answered
  when the caller cannot read the document but reads its own work item: the renderer a rendering
  record it may write (`render`), a clerk in the module room or the preparation responsible a
  record of the document (`retry`, `dismiss`). Records are deleted only when the module's carrier
  does not see the document either, so such a caller can tell a deleted document from an
  unreadable one by the healing; the record names the document anyway. Otherwise a deleted
  document answers `object.not_found`, and `addParts` and `finishUnpack` always do; drones with
  their profile read every document and read that 404 as `done` (drone contract, section 4,
  "Gone documents").
- **`deleteChannel` says "not a channel" before asking `write@dms:Channel`**, which the kernel
  answers `false` for an object without the type.
- **`object.not_found` raised by the module carries status 404** in its error (400 before).

## 0.7.0-alpha.9 (2026-12-25)

### Fixed

- **`adoptChannel` adopts an existing object of another module on kernels from 0.13.0-alpha.2.**
  These kernels let only a reader of an object change its types (`object.not_found` otherwise),
  and the carrier `system` reads no type of another module: its attach of `dms:Channel` to an
  object that carried no type of `dms` failed, and with it the call. Only an object created in the
  same call, or one that was a channel already, came through. A new carrier `facets` (profile
  `facetKeeper`, `assign: "account"`) now attaches the type. It reads every type, since the module
  cannot know the object's type beforehand, and creates nothing but `dms:Channel`; `system` links
  the room as before. `adoptChannel` impersonates both. The hooks `guardChannel` and
  `guardDocument` let the new carrier through, as they let `system` and `rooms` through (they take
  the list from one place, and a test checks that every carrier writing a guarded type is in it).
  A tenant administrator sees the new carrier and its profile after the update; the profile reads
  the whole tenant and is never to be assigned to a person.

### Changed

- **Drone contract: unpacking in one kernel transaction (docs).** Section 9.2 of the drone contract
  no longer says that module operations cannot join a transaction. On kernel 0.13.0-alpha.3 and
  later a drone may run one archive's unpacking in one kernel transaction (`addParts` and
  `finishUnpack` with `?transaction=<id>`), with no change of the calls; the parts, the log and
  the inner work become visible together. The section gives the rules for it (errors that abort,
  tickets after a lost answer, `fail` only after the end, the object limit, mapping the
  transaction's end to failures, inner archives one after another). The path without a
  transaction stays valid.
- **Documented: invited agents cannot end readers' assignments.** On kernels from 0.13.0-alpha.2
  an order an agent a person invited started may not end assignments. Unlinking a reader of a
  channel, `deleteChannel` of a channel with readers and `releaseChannel` of a channel with
  readers fail in such an order as a whole with 404 `grant.reserved` (`reason: delegated`), and
  linking a reader likewise. The module cannot tell such a caller beforehand; the operations,
  client contract and tenant administration docs say so.

## 0.7.0-alpha.8 (2026-12-25)

### Added

- **`releaseChannel {id, dryRun?}`: a module gives an adopted channel up.** A module that adopted
  its object as a channel (`adoptChannel`) had no way back: `dms:ChannelFault` and
  `dms:RejectedCases` blocked detaching `dms:Channel`, and deleting the object needs `delete` on
  every type, which the module's carrier lacks for the types of `dms`. The carrier of that module
  (writing its own types on the object, at a channel `dms` did not make) now calls
  `releaseChannel`; the channel must be `paused` or `retired` (new error `dms.channel_active`, 409)
  and no document may be linked to it (`dms.source_in_use`, 409). In one order the carrier of
  `dms` ends the readers' links (their assignments end with them), the fault with the module's
  task, the refused items, the links to documents released from the channel and the room link,
  and detaches `dms:Channel`; the object and its room stay. Readers and released documents end
  in pages of 100 per call (`more`, `next`; the calls before the last write only unlinks), the
  rest in the last call. A task part of the module with a parent, subtasks or a recurrence refuses
  the call (`dms.foreign_task`), a scan source of an earlier version too (`dms.bad_params`). The
  answer counts the refused items, readers and released documents; a second call answers
  `released: false`. `dryRun: true` writes nothing and answers the counts and what would refuse
  the call, for the module's delete dialog. A module whose facet type is its only type on the
  object calls `releaseChannel` first and then deletes the object, in the same operation.

### Fixed

- **`dms.source_in_use` and `dms.channel_foreign_documents` answer 409.** The client contract named
  both as conflicts (409); the module gave them status 400.

## 0.7.0-alpha.7 (2026-12-25)

### Fixed

- **An attached type no longer brings back values of an earlier attach.** Kernels before
  0.13.0-alpha.2 keep the values of a detached type and revive every one a later `attach` leaves
  out. A part whose log was detached and that was unpacked again got its old notes (such as
  `archive.recursive`) back in the fresh `dms:UnpackLog`; a channel attached again could get its
  old fault fields and rooms back. Every `attach` of the module's types (`dms:UnpackLog`,
  `dms:UnpackPending`, `dms:Channel`, `dms:ChannelFault`, `dms:RejectedCases`) now names each
  optional attribute, `null` where it is not set, which clears it on every kernel.
- **A stale `archive.recursive` log is judged again.** A part whose content was that of the archive
  or of an archive above it carries a log with the note `archive.recursive` instead of the work.
  When the archive above got new content and `addParts` kept the part for it (same path, same
  bytes), the log stayed and described a circle that was gone. The confirmation now judges the
  log again: no longer recursive, the log is detached and the part gets `dms:UnpackPending` for its
  content, as a fresh archive does; while the circle holds, the log stays; when another note holds,
  the log is rewritten and work armed meanwhile ends. Only archive parts that show a log are read
  again. The content hook does the same when the part's content is written again. Known limit:
  parts deeper inside a kept part are not judged again; a clerk's `dms:retry` gives them their
  work.
- **An archive at the nesting limit gets a log at once.** An archive with 32 archives or more
  above it got `dms:UnpackPending` and failed only when the unpacker called `addParts`
  (`dms.nesting_limit`). The content hook now gives it a `dms:UnpackLog` of its content instead
  (tool `unknown`, no parts, the new note `archive.nesting_limit`), and no work; `checkArchives`
  lets it stand. Work armed otherwise (a clerk's `dms:retry`) is still refused with
  `dms.nesting_limit`. `finishUnpack` of the outer archive notes such parts as
  `{code: "archive.nesting_limit", path}`, and parts with the log `archive.recursive` from a circle
  as `archive.recursive`.
- **A circle of archives is an archive that contains itself.** The content hook ended its search
  for an archive that contains itself at a circle (an archive met twice above it) and gave the
  archive its work, which `addParts` then refused with a generic circle error. Such an archive now
  gets the log with the note `archive.recursive`, and `dms.container_chain` says that the archive
  contains itself and carries `params.note: "archive.recursive"`. The walk that deletes parts
  answers a tree deeper than 32 levels with `dms.nesting_limit` now (before: `dms.container_chain`,
  whose message named both cases); a circle stays `dms.container_chain`. Both are final.
- **`upgradeStock` passes the time on.** The content hook that `upgradeStock` runs for a document
  whose content was replaced before 0.6.0-alpha.3 wrote a log at the document's creation time; it
  now bears the time of the call (`upgrade_stock_at`).

## 0.7.0-alpha.6 (2026-12-25)

### Fixed

- **Moving an adopted channel takes its documents out of the old room.** `adoptChannel` with
  another room (`rehomed: true`) moved `channelRoom`, and the filing rule placed the documents in
  the new room, but each document kept the placement of its own that `import` gave it in the old
  room, so readers of the old room still read it. The move now ends those placements: each
  document at `arrivals` with an own placement in the old room is placed in the new room first
  (where it has no own placement there), then removed from the old one, frozen documents too.
  Placements of the filing rule and of a whole, placements in other rooms and released documents
  are not touched; an own placement in the old room is ended whoever made it while the move is
  under way. Parts, documents with a type of another module and unreadable ones are left
  (`skipped`, at most 50 named, `skippedCount`); every moved document with loose images or parts
  is named in `align` (for `alignRooms`). One page of 100 documents per call, in one order (a page
  fails as a whole when one document cannot be moved; repeat the call); `more` and `next` (the
  same parameters with `at` and `clean`) go on, in passes from position 0: `formerRooms` is emptied
  only after a pass that found nothing to move or a pass of a single page. The move and its
  repeats hold the channel before they read `arrivals`; `import` reads the channel's room again
  after its hold. `releaseFromChannel` during a move also ends the document's own placements in
  the rooms of the move.

### Added

- **`dms:Channel.formerRooms`** (managed, written by the module's carriers only): the rooms of a
  move whose documents are not through yet; emptied by the last page.
- **`adoptChannel` takes `at` and `clean`** (from `next`): the position in `arrivals` and whether
  the pass found nothing to move so far.
- **`dms.moves_pending`** (409): a move of a channel with 10 unfinished moves is refused.
- **`upgradeStock` steps `movedDocuments` and `movedChannels`** (counted as `movedChannels`:
  `documents`, `skipped`, `looseLeft`, `channels`): they finish what a move left and empty
  `formerRooms`; a second run writes nothing. Channels moved before this version kept no record
  of their old room and are not caught up.

### Documentation

- `state` is required, besides `name` and `kind`, when another module creates `dms:Channel`
  together with an object of its facet type.

## 0.7.0-alpha.5 (2026-12-25)

### Fixed

- **`adoptChannel` never adopts a channel `dms` made.** Another module's carrier could attach a
  facet type of its own to a channel of `createChannel` and then call `adoptChannel` with the
  channel's current room: it passed the check that it writes its own types and reached the repeat
  path, which set `ingestTypes` and `ingestRooms` and so opened the channel to that module's
  ingesters. An object that is a channel already and whose room lies directly under the module
  room is now refused with `dms.bad_params` (`param` `id`) on every path, before anything is
  written; a room the carrier cannot read fails the call. The former refusal "the room of a
  channel made by dms does not change" (`param` `room`) is gone with it. Legitimate adoptions are
  unchanged: they never link such a room.
- **`deleteChannel` names a type of another module.** A channel of `createChannel` that carries
  another module's type could not be deleted, and the call answered with the kernel's bare
  `rights.denied`: the kernel asks `delete` on every explicit type both to delete an object and
  to detach a type, and the module's carrier holds it on no type of another module. The call now
  answers `dms.channel_foreign_type` (409, new) with the type and a hint: a tenant administrator,
  or the module that owns the type, detaches it, then `deleteChannel` again.
- **`alignRooms` after `releaseFromChannel` in the same order.** The filing rule's placement in
  the channel's room ends only at the end of the order, so the loose objects of a released
  document stayed in the channel's room. A channel's room in which only the filing rule holds a
  document that no longer links to that channel no longer counts.
- `guardChannel` documents that attaching another module's facet type to an existing channel
  runs no hook of `dms:Channel` (the kernel runs the create hooks of the attached type only);
  the operations above close the gap instead.

## 0.7.0-alpha.4 (2026-12-25)

### Added

- **`releaseFromChannel {id, room}` and `returnToChannel {id, channel, from}`.** The module that
  adopted a channel takes a document that arrived through it out of the channel into a room of
  its choice (a confidential room), and puts it back. Only the carrier of a module other than
  `dms` calls them, from its own operation on its carrier's handle (over REST they always answer
  `rights.denied`), and only at a channel that carries an explicit type of that module (not implied, not the
  task part) and that the module adopted (its room is not one `dms` made; a type attached to a
  channel made by `createChannel` names no owner; `rights.denied` otherwise). The caller places the document in `room` (release) and
  removes it from `from` (return) in its own identity, so the kernel checks `place` and `remove`
  there on every explicit type of the document that does not move with its host
  (`dms:Document`, `dms:Rendition`, `dms:UnpackAttempt`, `dms:UnpackPendingFailure`); the profile
  `dms:clerk` is not needed. The module's carrier ends or makes the link `channel`, takes the
  document out of the channel's room or into it, and carries loose parts along as `file` does.
  Frozen documents are neither released nor returned (`dms.frozen_in_channel`). The rooms of
  channels and the reserved rooms are refused (`dms.reserved_room`); a retired channel takes no
  document back (`dms.channel_retired`), a paused one does.
- **`dms:Channel.channelReleased`** (the document's end `releasedFrom`): the documents released
  from a channel, linked by `releaseFromChannel` and ended by `returnToChannel`, which returns a
  document only to the channel it was released from (`dms.not_released`). The channel holds the
  link, so a channel takes any number of released documents and a released document frozen later
  blocks neither the link nor the channel's delete (which ends the link). Only the module's
  carriers link it (hook `guardChannel` at both ends). A document is released at most once
  before it is returned.
- New errors (409): `dms.not_in_channel`, `dms.in_channel`, `dms.not_released`,
  `dms.frozen_in_channel`, `dms.no_placements` (a kernel view without `placements`). A released
  document no longer counts for the channel's last delivery, no longer blocks `deleteChannel`
  (`dms.source_in_use`), and the channel's readers no longer read it. See
  [docs/developer/operations.md](docs/developer/operations.md#releasefromchannel-and-returntochannel-since-070-alpha4).

## 0.7.0-alpha.3 (2026-12-25)

Requires kernel 0.13.0, as 0.7.0-alpha.2. Two changes: unpacking has no business nesting limit
any more (only a technical one), and the scan source becomes the channel: a scanner is a
channel of kind `scanner` like any other. Switch the scanner stations from `source` to `channel`
first (taken since 0.6.0-alpha.1), then upgrade, then run `upgradeStock` (see the upgrade notes below and
[docs/operator/README.md](docs/operator/README.md#upgrading-to-070-alpha3); why:
[ADR 0022](docs/decisions/0022-scan-sources-become-channels.md)).

### Removed

- **`createScanSource` and `deleteScanSource`.** A scanner is created with `createChannel`
  (`kind: "scanner"`, no longer refused) and deleted with `deleteChannel`, which now also takes a
  scan source of an earlier version (write right on the channel; its own `room` counts when it has
  no `channelRoom`).
- **The parameter `source` of `import`.** A call that sends it is refused with `dms.bad_params`
  (`params.param: "source"`) and stores nothing; send the same id as `channel`.
- **The view `sources`**, its icon and texts; `dms:ScanSource` has no default view any more.
- **Rights on `dms:ScanSource`** in `channelAdmin` and in the module's carrier `readers`; the
  guard on creating channels refuses `dms:ScanSource` as an extra type. `dms:reader` and the
  module's carrier `system` keep theirs (frozen documents, the lifecycle hook `upgradeChannels`).
- The hook `keepReaders` no longer makes assignments of `dms:sourceReader`: every reader of a
  channel, a scan source too, gets `dms:channelReader`.

### Changed

- **`dms:sourceReader` and `dms:sourceAdmin` are deprecated**, not to be assigned, with exactly
  the rights of `dms:channelReader` and `dms:channelAdmin` (none on scan sources). They stay
  declared so that no reader loses access to documents with the upgrade (a holder of `dms:sourceReader` at the room of a scan source frozen before 0.6.0, which never became a channel, no longer reads that scan-source object unless it holds `dms:reader`); a later version removes them.
- **`dms:ScanSource` and `dms:Document.source` are deprecated and only read**; frozen documents
  still show their channel through `source`.
- `keepReaders`: a link at `channelReaders` also ends the holder's assignments of
  `dms:sourceReader` at the channel's room made by the module or by an administrator (one of
  another origin, such as the copy of an invited agent or a rule, is left); an unlink ends only
  the `channelReader` and `sourceReader` assignments the module made there.
- **No business nesting limit of the module when unpacking.** The kernel nests parts at most four levels
  below the outermost archive. `addParts` now stores the files of an archive at the fourth level
  (or deeper) as loose parts: `containerOf` the archive they came from, `looseOf` its id, created
  and placed in the rooms of the outermost archive, so that its readers read them. The level is
  counted once per call along `container` up to the first `containerOf` or the outermost archive;
  a loose part is a whole of its own, so the files of an archive among them are parts again.
  `dms.too_deep` should no longer occur; the mapping of the kernel's `partOf.too_deep` stays as a
  safety net. The calls of the unpacker are unchanged (drone contract 9.3 and 8).
- **`dms.container_chain` means a circle only; new `dms.nesting_limit`.** An archive met twice in
  the chain of archives above an archive is refused with `dms.container_chain` as before (final),
  in `addParts` and `finishUnpack`. A chain deeper than 16 is no longer refused; instead an archive
  with 32 or more archives above it (counted along `container` and `containerOf`) is refused with
  the new final error `dms.nesting_limit` (422, `params.length`, `params.max`). That is a technical
  limit, not a business one: the walk that deletes the parts of an archive (when parts are
  replaced, in `finishUnpack`, `retry` and `upgradeStock`) follows at most 32 levels, and each loose
  part on the way costs the kernel one of its 16 rounds of hooks when the outermost archive is
  deleted.
- **An archive that contains itself is not unpacked again.** A new part whose content is that of
  the archive or of an archive above it gets no `dms:UnpackPending`; the content hook gives it a
  `dms:UnpackLog` of its content instead (tool `unknown`, no parts, the note `archive.recursive`),
  so `checkArchives`, `upgradeStock` and `retry` see its state. `finishUnpack` of the outer archive
  adds the note `{code: "archive.recursive", path}` for each such part, after a `count.partial` of
  its own (drone contract 9.3 and 9.4).

### Added

- **Step `sourceAssignments` of `upgradeStock`** (after `readers`; named filter
  `dms:upgradeSourceAssignments` on `base:Assignment`): each assignment of `dms:sourceReader` at
  the room of a channel `dms` made becomes one of `dms:channelReader` (the holder is linked at the
  channel's `channelReaders`, the hook does the rest). Assignments of `dms:sourceAdmin`, and those
  of `dms:sourceReader` it cannot place or may not end (another room, a frozen channel, a holder
  gone, another origin such as the copy of an invited agent or a rule), are left and listed as
  unmigratable. Repeatable: a second
  run writes nothing. The answer carries `sourceAssignments: {assignments, replaced, admin, left}`.

### Documentation

- The tenant administrator's guide warns that `reader`, `clerk` and `preparationResponsible`
  assigned without a room act at the root room and read every document of the tenant, also in
  confidential rooms of other modules: assign them at a branch of rooms for ordinary readers and
  clerks; rights at the root room are for administrators.

### Known limits

- **Filing the outermost archive leaves its deep loose parts behind.** After `file` moves it, the
  loose parts below the fourth level stay readable in the old rooms and are not visible in the new
  ones, until `alignRooms` is called with the id of each archive at the fourth level they came from.
- **Deleting the outermost archive deletes its deep loose parts a step later and only 50 at a
  time.** The kernel does not delete them with it; the hook `onGone` deletes them when the archive
  they came from goes, at most 50 per archive and call; the rest stays until a
  clerk runs `sweepRecords`. Both limits go once the kernel offers it in a later version (operator
  guide, known limits).

### Upgrade notes

1. Switch every scanner station from `source` to `channel` (same id) before the upgrade: `import`
   takes `channel` since 0.6.0-alpha.1, so intake never stops. After the upgrade a station that
   still sends `source` is refused.
2. Upgrade the module; the sync gives the deprecated profiles their new rights.
3. Run `upgradeStock` until it answers without `more`. Replace by hand what it lists as
   unmigratable: assign `dms:channelAdmin` instead of `dms:sourceAdmin`, name the holder of a
   remaining `dms:sourceReader` as a reader of the right channel, then end the old assignment.

## 0.7.0-alpha.2 (2026-12-24)

Requires kernel 0.13.0, as 0.7.0-alpha.1. Nothing to run when upgrading from 0.7.0-alpha.1: the
`upgrade` hook finds nothing to change, and `upgradeStock` has nothing new to bring over.

### Fixed

- **`upgradeStock` no longer turns free text into a note's code.** The step `unpackLogs` (and the
  steps `unpackAttempts`/`unpackStates`) took the free-text `unpackNote` of an unpacking record up
  to the first `:` or `;` as the code of a note of `dms:UnpackLog`, so a note that started with a name
  from the archive (as for a damaged archive) put that name into the code. Now a note whose
  leading word is a reason of earlier versions (`archive.encrypted`, `archive.limit`) keeps it as
  the code; any other note (`frozen` included) becomes the code `legacy.note`. The text itself is not carried over:
  the log has no field for free text, and the record that held it is deleted by the step. Logs
  that 0.7.0-alpha.1 already wrote keep the code they got (a code that is not one of the fixed
  codes, for example with `/` or white space, carries an entry name).
  A note written by `dismiss` (`dismissed: …; earlier: …`) gives the note `dismissed` and, when
  the oldest earlier note was a known reason, that reason; no `legacy.note`. `finishUnpack` adds
  the code of `note` only when it is not already among `notes`.
- **`finishUnpack` no longer turns free text into a note's code.** The deprecated free-text
  parameter `note` became a note of `dms:UnpackLog` whose code was the text up to the first `:` or
  `;`, so a drone that put a name or path from the archive there put it into the code. It now goes
  the same way as in `upgradeStock`: `archive.encrypted` or `archive.limit` when the text starts
  with that reason, else `legacy.note`; the text is not kept. Drones send fixed codes in `notes`
  instead (drone contract 9.4).

### Changed

- **Drone contract 9, failure codes:** `dms.container_chain` is listed with the fixed codes (final),
  `archive.too_large` covers the nesting depth too, a 404 on reading the content means: release the
  lock and report nothing; notes are fixed codes of the drone, for example `archive.zero_blocks`.
- **New content of an archive waits for its unpacker** (since 0.7.0-alpha.1, documented now). The
  unpacker's lock lies on the archive itself, because its work type `dms:UnpackPending` is a part
  of the archive. Writing new content to an archive while it is being unpacked is answered
  `lock.held` until the unpacking ends or the lock expires; afterwards the new content is handled
  as usual (the work type moves to the new hash, a drone still on the earlier content gets
  `dms.content_changed`, and the next unpacking keeps the parts with the same bytes and replaces
  the others). This replaces the behaviour of 0.6.0-alpha.5, where new content
  did not wait for an unpacker. Client contract sections 3.0, 6 and 8; drone contract 6, 9.5 and 8.

### Known limits

- New content of an archive that is being unpacked gets `lock.held` (see above): writers wait
  until `params.expires` and repeat.
- **No parts below the fourth level.** The kernel nests parts at most four levels below the
  outermost archive; an archive at the fourth level ends with `dms.too_deep`, a final failure of
  the unpacker. This version stores no loose parts in their place; loose parts below the fourth
  level come in a later version (drone contract 9.3 corrected).
- **Upgrading with old drones:** pausing the unpackers is not enough before `upgradeStock`; a lock
  an old drone holds on an unpacking record (also of an aborted attempt) stays until it expires,
  and the step reports such records as `open` (`openIds`). Run the operation again once the locks
  have expired (operator guide, upgrading to 0.7.0-alpha.1).

## 0.7.0-alpha.1 (2026-12-24)

Requires kernel 0.13.0 (a pre-release 0.13.0-alpha.1 counts).

### Changed (duplicates and channel times) — contract change for ingesters

- **Every duplicate is stored.** `import` no longer refuses a file whose content was already
  imported through the same channel or scan source: it stores the document and links it with
  `duplicateOf` to the oldest original, as it always did for other channels. **`dms.duplicate`
  (409) is no longer answered.** Ingesters that relied on it to drop repeats now store them; a
  repeat of one call within 24 hours is still caught by the kernel's replay of the
  `Idempotency-Key`. Adapters keep mapping `dms.duplicate` to `duplicate` for older versions of
  `dms`. A duplicate stored in a channel with a fault takes the fault off like any import.
  `dms.duplicate_part` of `addParts` is unchanged. Client contract: sections 3.2, 4.1 (`import`),
  7 and 8; decision [0021](docs/decisions/0021-every-duplicate-is-stored.md), which supersedes
  point 2 of 0005.
- **Imports into one channel are held one after the other by the kernel's `hold`** (`{"op":
  "hold", "id": <channel>}`), taken by the carrier before anything is written, instead of an
  update of `lastImportAt`: no version of the channel per import, no hook. It keeps the choice of
  the original stable when the same file arrives twice at once **within one channel**; the same
  file arriving at once through two channels, or through `room` or the module room (no hold), can
  still give two documents without `duplicateOf`, and later imports point to the older one. A
  waiting import or report gets 409 `order.retry` after the kernel's 5 s lock wait and one repeat
  of the server (wait, repeat with the same key); ingesters deliver into one channel one item at a
  time.
- **Channels keep no times.** `lastImportAt` and `lastSeenAt` of `dms:Channel` and `lastImportAt`
  of `dms:ScanSource` are no longer declared (the kernel drops nothing; nothing is to be carried
  over). `reportChannel` still checks `imported` but no longer keeps it and writes no time: a
  success at a channel without a fault writes nothing. The lifecycle hook no longer copies a scan
  source's last import to its channel, and the step `channelFaults` takes the channel's creation as
  the time of a legacy fault that names none. The views `channels` and `sources` drop the fields
  `lastImport` and `lastSeen`; the documents' tabs show the column `arrived` (`_createdAt`, sortable)
  instead, so the newest document is the last delivery.

### Changed (unpacking on the archive itself)

- **The state of an unpacking lies at the archive.** An archive that is not frozen and has content
  carries the new work type `dms:UnpackPending {sha256}` until it is unpacked; `finishUnpack`
  writes the new `dms:UnpackLog` (`sha256`, `tool`, `toolVersion`, `at`, `partCount`, `byteCount`,
  `total`, `notes`) and detaches the work type. Parts carry the new `archiveSha256`, the archive's
  content they belong to. The module creates no unpacking records any more.
- **Work list `unpack`** on `dms:UnpackPending` replaces `needsUnpack`; unpackers lock archives,
  not records. The profile `dms:unpacker` reads and writes `dms:UnpackPending` and reads
  `dms:UnpackLog` instead of unpacking records. **Drones must switch with the module.**
- **Failures are the kernel's.** A failed attempt is reported with `POST /v1/objects/{id}/fail`
  (`type: "dms:UnpackPending"`, `final` for an archive that cannot be read); the kernel counts three
  attempts and attaches `dms:UnpackPendingFailure`, resolved in its failure list. `finishUnpack`
  refuses `failed` and `skipped` (`dms.unpack_outcome`); `dismiss` with `what: "unpack"` is refused
  with a hint to the failure list; `retry` refuses an open failure (`dms.failure_open`).
- **`addParts` and `finishUnpack`** require `contentHash`; parts are kept, confirmed, replaced or
  deleted by `archiveSha256` instead of runs; `finishUnpack` takes `notes`, counts the parts and
  bytes itself and answers without `tries`.
- **No waiting, no tree limits.** An archive inside another gets its own work at once; the limits of
  10,000 parts and 4 GiB per tree and the errors `dms.too_many_parts`, `dms.archive_waiting`,
  `dms.outermost_*`, `dms.container_in_progress`, `dms.unpack_stale` are no longer answered.
- **Frozen archives are not unpacked**; `retry` refuses them (`dms.archive_frozen`).
- **Transaction hook `checkArchives`** refuses an order that leaves an archive with content without
  its unpacking (`dms.archive_without_work`) or without its work type but with parts of earlier
  content (`dms.archive_earlier_parts`).
- **`upgradeStock`** gets the steps `archiveHashes`, `openRuns`, `unpackPending` and `unpackLogs`
  (named filters `upgradeArchiveHashes`, `upgradeOpenRuns`, `upgradeUnpackPending`,
  `upgradeUnpackLogs`; counters `unpackTypes`; run after the task steps of records), step
  `missingRecords` gives archives without any unpacking state `dms:UnpackPending`, and the steps
  `unpackAttempts`/`unpackStates` give an archive that is not frozen its types directly instead of
  a record. Parts left over from earlier content (`stale`) get no `archiveSha256`. Pause the
  unpacking drones before the run.
- Deprecated, still declared: `dms:UnpackRecord`, `dms:UnpackAttempt`, `unpackState`, `archiveRun`.
- **Rights:** clerks gain `delete` on `dms:UnpackPending`, `dms:UnpackLog` and
  `dms:UnpackPendingFailure` (deleting a document checks every explicit type; it also lets a clerk
  resolve such failures in the kernel's failure list), the carrier `delete` on
  `dms:UnpackPendingFailure`.
- `addParts` answers a frozen part with the same bytes `kept` for an upload as for a query.
- **Known limit:** module operations cannot join transactions in kernel 0.13.0; drones check the
  whole package before their first `addParts` (drone contract 9.2). Parts of a failed attempt stay
  visible until a retry of the drone completes the unpacking. A discard in the failure list deletes
  nothing: the parts stay under the log with the note `discarded`; only a clerk's `retry` (which
  starts the unpacking again) or deleting the archive removes them. A clerk who detaches
  `dms:UnpackPending` directly (with the right to delete it) discards the unpacking the same way:
  the module writes the `discarded` log, and nothing appears in the failure list. A failure for good stays when the
  archive gets new content; it is resolved in the kernel's failure list. An order that creates an
  archive and freezes it at once is refused (`object.no_freeze`).
- Removed error ids (raised by no operation): `dms.unpack_stale`, `dms.archive_waiting`,
  `dms.outermost_in_progress`, `dms.container_in_progress`, `dms.outermost_not_unpacked`,
  `dms.too_many_parts`.
- The version is 0.7.0-alpha.1 (there was no 0.6.0-alpha.6; what earlier notes called
  0.6.0-alpha.6 is part of this version).
- Drone contract 0.7.0: [docs/drones/contract.md](docs/drones/contract.md), section 9; decision
  [0020](docs/decisions/0020-unpacking-state-at-the-archive.md).

### Added

- **`count` in unpacking notes.** A note of `dms:UnpackLog.notes` and of `finishUnpack` is
  `{code, path?, id?, count?}`; `count` is a non-negative integer (anything else is
  `dms.bad_params`); the limit of 100 notes stays. A drone with more notes sends one summary note
  `{code: "link.skipped.more", count: n}`.
- **Drone contract 9** documents: which documents are offered (archive media types only, by media
  type and not by extension); `lock.held` from any lock of another holder on the archive or an outer
  archive is never reported (release, wait until `expires`); `dms.duplicate_part` for a frozen part with other bytes refuses the whole
  `addParts` call, the drone sends the rest again and notes `part.kept_other_bytes` for the
  paths a query found as frozen parts; `done: "no_content"` for an archive whose content was
  removed (the work type stays while a failure of the kernel is open); `dms.bad_params` and
  `dms.unpack_payload` after parts were stored end in a failure without `final` and stop the
  whole drone, `rights.denied` stops the drone; the `message` of a failure reported to the kernel
  carries only fixed codes (`archive.too_large`, `archive.encrypted`, `archive.unknown_method`,
  `archive.damaged`, `archive.unsupported`, `archive.hash_mismatch`,
  `unpack.crashed`, `unpack.killed`, `unpack.timeout`, `unpack.read_refused`, `unpack.bad_work`,
  `unpack.interrupted`, `upload.staging_full`, `dms.too_deep`, `dms.container_chain`), details go into `log`.
- **7z archives.** `application/x-7z-compressed` is an archive media type like ZIP, tar and gzip:
  a document of that type gets `dms:UnpackPending` and is offered in `unpack`, and `addParts` and
  `finishUnpack` take it; `upgradeStock` (step `missingRecords`) gives 7z documents stored before
  the work type. `dms` knows archives by their media type only; an unpacker that cannot read 7z
  reports a final failure to the kernel, as for any other archive it cannot open. Deploy an
  unpacker that reads 7z before running `upgradeStock`; otherwise the earlier 7z documents end in
  the kernel's failure list. `retry` with `unpack` takes an earlier 7z document, and a 7z file
  inside an archive is an inner archive with its own work type.
- **Hook `onUnpackDetached`** (after a detach on documents): when the kernel's failure list
  discards a failure (failure type and `dms:UnpackPending` detached in one order), the module
  writes `dms:UnpackLog` of the current content with the note `discarded`, so that later orders on
  the archive are not refused.
- **`dms.too_deep`** (422) from `addParts`: the kernel refused parts nested more than four levels
  below the outermost archive (`partOf.too_deep`); the unpacker reports a final failure. Loose
  parts below that level follow in a later version.
- **Channel faults as types of their own.** What goes wrong at a channel no longer lies in its
  state and attributes but in two types attached to it, written by the module only:
  `dms:ChannelFault` (`code`, `text`, `since`, `lastAt`, `reportedBy`, `run`: the run of errors
  ingesters report) and `dms:RejectedCases` (`cases`, `open`, `reportedAt`: items refused for good,
  at most 1,000 cases kept, `open` counts on). `reportChannel` with `error` attaches the fault or
  counts it on; `reportChannel` with `ok` and an `import` into the channel that stores its
  document take it off (an import refused as a duplicate leaves it). **Refused items are no longer lost with a success:** `dms:RejectedCases` stays when the
  stream works again, until `intakeResponsible` or a channel admin clears it (removes the type, or
  empties `cases` and sets `open` to 0).
- **`resolveChannel {channel}`** declares a channel's fault resolved: the carrier takes the fault
  and its intake task off; refused items stay. For callers who may write the channel (as
  `setChannelState`). Answer `{channel, resolved, task?}`.
- **Step `channelFaults` of `upgradeStock`** (named filter `upgradeChannelFaults`), before
  `tasks`: each channel with the state `failing` or a fault field of an earlier version gets its
  `dms:ChannelFault` (at least three errors for a `failing` one, so that its task stays) and
  `dms:RejectedCases`, the fields emptied and `failing` turned into `active`, in one order bound
  to the channel's version; counted in `channelFaults: {channels, faults, rejectedCases,
  activated}`. A channel the step has not reached (also one with refused cases but without
  `rejectedOpen`, which its filter cannot find) is brought over by its next `reportChannel`,
  `setChannelState`, `resolveChannel` or `import`.
- Views `channelFaults` and `rejectedCases`; the profiles that read channels read both types,
  `intakeResponsible`, `channelAdmin` and `sourceAdmin` also clear refused items.
- Both types require `dms:Channel`. `dms` has no operation to give up an adopted channel. While a
  fault or refused items are attached, the kernel refuses to detach `dms:Channel`. Someone with
  `dms:intakeResponsible` (or a channel admin) first stops the ingester, resolves the fault
  (`resolveChannel`) and removes the refused items; then the owning module detaches `dms:Channel` or
  deletes its object. The ingester is stopped first because `reportChannel` still attaches a fault
  or refused items on a paused or retired channel. Deleting the object needs `delete` on `*` in its rooms, or else `delete` on every type it carries, so a module that holds `delete` only on its own types cannot delete it either while a fault or refused items are attached.

### Changed

- A report never changes a channel's state any more: a channel with errors stays `active` and
  carries a fault; `errorRun` in the answer of `reportChannel` is the fault's `run` (0 without
  one). The intake task follows the fault: attached at the third error in a row while the channel
  is `active`, taken off with the fault; `setChannelState` to `paused` or `retired` takes it off
  and leaves the fault, `active` again brings it back while the fault stands. `setChannelState`
  with `active` no longer resets the error count (use `resolveChannel`).
- The view `channels` no longer shows the last error, the errors in a row and the refused items.

### Deprecated

- The state `failing` of `dms:Channel` and its attributes `failingSince`, `lastErrorAt`,
  `lastError`, `lastErrorText`, `lastErrorBy`, `errorRun`, `rejectedCases`, `rejectedOpen` and
  `lastRejectedAt`. They stay declared, read only, so that the step `channelFaults` can read them
  and its named filter may name `failing` (the kernel refuses a filter literal that is no value of
  the enumeration); the module no longer writes them. A later version removes them.

## 0.6.0-alpha.5

Requires kernel 0.12.7 or later and the module `tasks` 0.7.0-alpha.11 or later, as 0.6.0-alpha.4.
A pre-release on the way to 0.6.0.

### Added

- **Upload only missing parts.** An entry of `addParts` without `ticket` is a query: `path`,
  `sha256` (required), `size`, `mediaType`, `filename?`. It is answered `{path, id, kept: true}`
  when the archive has a part at that path with those bytes (a part of an earlier run, after new
  content, is confirmed for the current run and counted; a part of this run or a frozen one is
  only reported), else `{path, needsUpload: true}`; nothing is created or deleted for it. A call
  may mix queries and uploads, at most 50 entries in all. At `finishUnpack` every part confirmed
  or uploaded in the current run stays, the rest of earlier runs goes as before. A confirmation
  of an older run does not count. An older `dms` refuses a query with `dms.bad_params`, `param`
  `ticket`: that is how a drone tells the versions apart. See the drone contract, section 4.
- `contentPending` on `dms:Document` (the media type of new content its records have not caught
  up with) and `caughtUp` on `dms:RenderRecord` and `dms:UnpackRecord`, both set by the module.
  A hook `guardDocument` (phase `before`, on `create` and `update` of a document) keeps
  `contentPending` to the module's carriers: anyone else who sets or empties it gets
  `dms.document_managed` (409).
- `sweepRecords` settles documents with the mark last (`next: "pending:"`): records of a kind the
  new media type no longer has are deleted (an unpacking record whose archive has parts is set
  `stale`), and the mark is emptied once no record is left on earlier content (`marksCleared`).
  A record whose end `document` was ended while its document is there gets the link back
  (`relinked`), unless the document has another record of the kind: the work lists see the mark
  only through it. At most one marked document is written per call (a refused order fails the
  whole call: a drone's lock on one of its records fails that call with `dms.sweep_locked`, 409,
  with `params.next` past the document; `skip: true` passes over it as well). Retry about three
  times, then go on. A kernel that refuses the query for an empty end is served
  by a full scan (`fullScan: true`). `upgradeStock` has the settling as the step `contentPending` (counts `documents`, `removed`,
  `staled`, `cleared`), before the step `tasks`.
- `done: "content_changed"` from `render` and `done: "archive_waiting"` from `addParts` and
  `finishUnpack` (see Changed).

### Changed

- **New content no longer waits for a drone's lock.** The content hook writes no record that
  exists: it creates missing records, marks the document with `contentPending` and does the rest
  on the document as before (`md` ended, images of the earlier `md` deleted, `duplicateOf` ended).
  A record whose `inputSha256` (or, for a record of an earlier version, the document's deprecated
  `contentHash`) differs from the document's current content, or whose document carries the mark,
  is stale. A drone still on the earlier content gets `dms.content_changed` from `render`,
  `addParts` or `finishUnpack`, as before; the next call with the current content resets the
  record in its first write (with its result), deletes the record of a kind the new media type no
  longer has (an unpacking record whose archive still has parts is set `stale` for a clerk), and
  empties the mark once no record is left on earlier content; `retry` does the same. A record
  that caught up while the mark stays says `caughtUp`, and the work lists go by its own fields
  again; emptying the mark empties `caughtUp` too. A document frozen before that keeps the mark,
  and its records say `caughtUp`. The text hook leaves a record of a marked document alone unless
  it says `caughtUp`.
- A mark that stands follows the current media type on every content write, also when the content
  is the records' again (earlier content back before they caught up: what was derived from it is
  ended, so they are reset all the same); a mark without records is emptied.
- A stale record taken by the mark for a tool family that does not handle the current media type is
  caught up instead of refused: `render` answers `done: "content_changed"` (nothing stored), not
  `dms.stage_mismatch`, so no drone stops on a stale mark. A stale archive inside an archive that
  is not finished is reset with `unpackState = waiting` (as a new one would be) and answered
  `done: "archive_waiting"`.
- A rendering or unpacking given up whose document's new content is of a media type without that
  kind loses its task (`dms:preparationResponsible`) with the record, at the next sweep or
  `upgradeStock` run; the step `tasks` detaches it as well.
- `caughtUp` counts only for the content it was caught up to (the record's `inputSha256` is the
  current hash), and a record the content hook creates while marking says `caughtUp` at once, so
  the sweep and the step `contentPending` can empty a mark.
- Catching up re-reads the document and binds the order that empties the mark to the document's
  version. What the caller's own record gets (`caughtUp`) goes into the caller's first write; only
  the other records and the document are written as the carrier.
- A part confirmed by an `addParts` query counts with its stored size in `unpackBytes`, not with
  the query's `size`. A call of queries that changes nothing (repeated, or only `needsUpload`
  answers, on an open attempt) writes nothing, so the record keeps its version.
- **Work lists.** A filter cannot compare the record's `inputSha256` with the document's content
  hash, so the lists read the mark: while it stands, a record is offered by the mark's media type
  in the list of the family that starts it (`needsMdTextLayer` for a PDF, `needsMdDocling`,
  `needsMdConvert`, `needsMdText`, `needsUnpack` for an archive; `needsMd` for all), whatever its
  own fields say, and by no list on its own fields; `needsMdDoclingAfter` and
  `needsMdDoclingBacklog` leave it out. So a drone that crashed on the earlier content is replaced
  once its lock expires.
- The step `inputSha256` of `upgradeStock`, for content replaced before 0.6.0-alpha.3: it marks the
  document as the content hook does and fills the record with the earlier hash, instead of
  resetting the record.
- `addParts` checks `contentHash` against the archive's current content; a record on other content
  is no longer a refusal but caught up.

### Fixed

- The known limit of 0.6.0-alpha.4 is gone: uploading new content while a renderer or unpacker
  holds the lock on the document's record no longer fails with `lock.held`. (This holds before
  0.7.0 only for unpackers: since 0.7.0-alpha.1 an unpacker locks the archive itself, and new
  content of an archive being unpacked gets `lock.held` again, see 0.7.0-alpha.2.)

### Known limits

- A channel on another module's object (for example a mailbox) that lies in a room outside the
  module's rooms gets no intake task (`dms:intakeResponsible`) when it fails: the module's carrier
  may not attach `tasks:Task` there. Error counting, the state `failing` and the channel views work
  as usual; only the task is missing. A kernel change is planned to lift this.
- `skip` of `sweepRecords` applies only to its last part (`pending:`); in the other parts it is
  ignored.
- Two records of the same kind of one document whose end `document` was ended are never relinked
  (the sweep relinks only a document's single record of a kind) and are looked at again by every
  sweep; a clerk's `retry` on the document deletes the second, and the next sweep relinks the
  one left.

## 0.6.0-alpha.4

Requires kernel 0.12.7 or later and **the module `tasks` 0.7.0-alpha.11 or later** (was 0.7.0-alpha.9):
`tasks` 0.7.0-alpha.11 ends `series`, `occurrences`, `current` and `currentOf` links of tasks with
a role in an upgrade step and refuses them from then on (`tasks.role_not_allowed`); `dms` never
sets them and still ends every link of its task before the detach.
A pre-release on the way to 0.6.0.

### Breaking

- The view `dms:inbox` is now `dms:unfiled`, titled "To file" ("Zu ordnen"; was "Document inbox",
  "Dokumenteneingang"), so that it is not taken for the frame's inbox of tasks. Links with
  `#a=dms:inbox`, file-system paths under the old view name and agents that read `dms:inbox` must
  use the new name. The view shows the same documents.

### Added

- `dismiss {id, what: "render" | "unpack", note?}` accepts a rendering or unpacking given up
  without trying again, for the callers of `retry`: the record is closed as `skipped` (tries kept)
  with the note `dismissed`, the caller's note (one line, at most 500 characters) and the earlier
  note, so no work list takes it and its task comes off. The flag `dismissed`, new on both records,
  sets a dismissal apart from a tool's `skipped`; every reset (`retry`, new content, `md` ended)
  and every later result of a drone (`render`, `addParts`, `finishUnpack`) empties it. Who
  dismissed and when is in the record's version list (see below). The
  update is bound to the record's version (`version.changed` with a hint to read it again). A
  second `dismiss` of a record dismissed already answers the same and writes nothing. Work not
  given up is `dms.not_given_up` (409); a document without a record of that kind is
  `dms.no_record` (404).
- `acceptFailure {id}` accepts a final failure mark of `upgradeStock` without trying again, for
  the callers of `upgradeStock`: the mark gets the new attribute `acceptedAt`, stays (the object is
  still passed over and counted in `failed`), and its task comes off. The named filter `acceptedFailures` lists accepted marks. A mark below three tries is
  `dms.not_final` (409). The step `tasks` and its named filter `upgradeTaskMarks` leave accepted
  marks out. `retryFailed` deletes accepted marks as well.
- Who dismissed a record or accepted a mark, and when, is not stored twice: the kernel's version
  list of the object (`GET /v1/objects/{id}/versions`) names `at` and `account` of each version,
  and for a module operation `account` is the calling person, not the carrier. It needs `history`
  on the object and cannot be filtered by account. `clerk` and `stockResponsible` gain `history` on
  `dms:UpgradeFailure` (both read the marks already); `preparationResponsible` has `history` on the
  records already. `clerk` gets no `history` on the records: the module recognises
  `preparationResponsible` by that right in `retry` and `dismiss`.
- Every task of `dms` now has a way to settle its object without fixing the cause: `setChannelState`
  with `paused` or `retired` for a failing channel (as before), `dismiss` for records, and
  `acceptFailure` for marks.
- The text `dms-module-title` ("Document management", "Dokumentenverwaltung") names the module
  beside its pages.
- Profiles say who they are meant for (`assign`): `channelReader` and `sourceReader` are `data`
  (assigned by the module from a channel's readers), `renderer`, `unpacker`, `importer` and the
  carriers' profiles `keeper`, `roomMaker` and `readerGrantor` are `account`; the rest are for
  persons (the default).

### Changed

- A task with a role ends only by its detach: `tasks` refuses `done` and `cancelled` on it. A task
  of the module closed under an earlier `tasks` while its object is still open is no longer left
  closed but opened again (`status: "open"`, with its subject brought up to date), and it is
  detached once the object is settled. The outcome `leftClosed` is gone from the answers and from
  the counts of the step `tasks` of `upgradeStock`; such tasks count as `updated`.
- The carrier `system` holds `write` on `dms:UpgradeFailure` as well: it updates a mark's count of
  failures and writes `acceptedAt`.

### Fixed

- `retry` by a caller who reads the document but is no clerk in its rooms (the role responsible for
  the preparation) answered `rights.denied` when the document has no record of that kind, because
  the role is recognised on the record. It now answers `dms.no_record` (404), as `dismiss` does.

### Known limits

- Parts left over from an archive whose unpacking record was deleted are not marked `stale` when
  content that is not an archive arrives. A clerk runs `retry` on the document.
- While a drone holds the lock on a document's rendering or unpacking record, uploading new content
  for that document fails with `lock.held` (409): the content hook resets the locked record and the
  kernel refuses the whole order. New content can be stored once the drone finishes or its lock
  expires; drones rarely meet `dms.content_changed`. The drone contract asks drones to keep locks
  short and to release them on `dms.content_changed`.

## 0.6.0-alpha.3

Requires kernel 0.12.7 or later (`minKernel`), the module interface `i3cm:module@0.11.0` and
**the module `tasks` 0.7.0-alpha.9 or later** (`requires: ["base", "tasks"]`; the module
declaration has no field for the smallest version of a required module, so this note names it).
The module relies on the attribute `role` of `tasks:Task`, which since 0.7.0-alpha.7 only the
carrier of the module whose type the object carries may write, checked right after each
operation; on the named filter `tasks:open` (neither `done` nor `cancelled`); on `tasks`
refusing links under a task with a role; and, since 0.7.0-alpha.8, on `tasks` refusing `done` and
`cancelled` on tasks with a role (`tasks.status_reserved`): the module only ever writes `open`.
A pre-release on the way to 0.6.0.

### Added

- **Tasks for the three responsible roles.** The module attaches a task (`tasks:Task`, status
  `open`, a one-line `subject`, a `role`, no assignees, no due date) where its process needs a
  person, and takes it off (`detach`) when the need is gone:
  - a **failing channel** whose room `dms` made: role `dms:intakeResponsible`; the subject names
    the channel, since when it fails (`failingSince`, new), the errors in a row, the last error
    code and the items refused; `reportChannel` keeps it current. It comes off when the channel
    leaves `failing` (`reportChannel` with `ok`, or `setChannelState` to `active`, `paused` or
    `retired`). Adopted channels get none: the module that owns them runs their process;
  - a **rendering or unpacking given up** (the third failed try at the last stage): role
    `dms:preparationResponsible`, at the `dms:RenderRecord` or `dms:UnpackRecord`, never at the
    document; the subject names the document's id and the stage. It comes off with `retry`, a
    later success, or `md` written another way; a record deleted (`sweepRecords`, `onGone`) takes
    its task part with it;
  - a **final failure mark** of `upgradeStock` (`dms:UpgradeFailure`, three failures): role
    `dms:stockResponsible`, at the mark; the subject names the step and the object's id. A mark
    deleted (`retryFailed`, the object came through, the object deleted) takes its task part with
    it.

  Subjects carry ids, never document titles or file names. Each task write is its own order,
  computed from the object as it is right before it, after the module's own write. **Only the
  role of its kind is the module's**: a task part with any other role (another module's, one
  attached by hand, or one whose role someone rewrote) is never changed or taken off, none is
  attached beside it, and it is counted (`foreign`). The same for a task with a parent, subtasks
  or a recurrence (`blocked`). **Nobody closes a task with a role**: `tasks` 0.7.0-alpha.8 and
  later refuse `done` and `cancelled` on it (`tasks.status_reserved`); it ends when the module
  detaches it. A task closed under an earlier `tasks` while its object is still open stays closed
  (`leftClosed`); it comes off when the object is settled, and a later problem gets a fresh task. A task write the module's carrier may not make (no right on
  `tasks:Task`, or the module `tasks` missing) is skipped and counted (`denied`): the module's own
  write is kept. **Decided:** a task write that `tasks` refuses all the same (unexpected after
  these checks) fails the operation, and with it the report or result that opened the task; the
  kernel has no sub-order a module could catch. The attach writes the task's type with its role in
  one operation and names every other attribute of `tasks:Task` empty: up to kernel 0.12.8 a
  task attached again brings back the values of the earlier one (its `doneAt`, for example). The
  detach ends every link of the task part first (`assignees`, `escalateTo`, `concerns` and the
  other ends of `tasks:Task`, which people may link): up to kernel 0.12.8 the kernel refuses to
  detach a type that still has links (`reference.type_lost`). CI compares both lists with the
  pinned catalog of `tasks`. An update writes only `subject`, never
  `role`. Answers of the operations that write a task name what happened (`task`: `attached`,
  `updated`, `detached`, `leftClosed`, `foreign`, `blocked`, `denied`).
- **Named filters** `dms:intakeTasks`, `dms:preparationTasks` and `dms:stockTasks`: the open tasks
  (by `@tasks:open`) of each role. The views "Open" and "By role" of `tasks` list them as well.
- **The hash of the content a record's work is on** (`inputSha256` at `dms:RenderRecord` and
  `dms:UnpackRecord`), written when the record is created, reset and with each result.
  `onContent` compares it with the kernel's hash: the same bytes written again start nothing. A
  record of an earlier version (without `inputSha256`) is compared through the document's
  deprecated `contentHash`, so that content replaced before `upgradeStock` ran is not missed.
  **Decided, interim:** `inputSha256` holds the content hash, so a redaction names it too; it is
  dropped once the kernel passes the earlier hash to the content hook (planned for kernel 0.12.9).
- **Parts reconciled by the next unpacking.** New content of an archive counts the unpacking
  record's `unpackRun` up; parts stored in a run carry it as `archiveRun`. `addParts` takes an
  optional `sha256` per part: a part of an earlier run with the same path and hash is kept
  (`kept: true`, no new part), one with other bytes is replaced (`replaced`); more than 50 to
  delete take several calls (`partsDeleted`, `partsMore`: the same call again). A frozen part of an
  earlier run is a duplicate, also with the same bytes. `finishUnpack` (not `failed`) deletes the
  parts of earlier runs the attempt neither kept nor replaced, 50 per call (`partsDeleted`,
  `partsKept`; `partsMore` asks for the same call again, the record waits for the last one).
  Until then the parts of the earlier content stay readable. Known limit: `sha256` is the
  unpacker's word, not checked against the stored bytes (an unpacker can store any parts anyway).
- **Unpackers name the content** (decided): `contentHash` is required in `addParts` and
  `finishUnpack` (`dms.bad_params`), and must be the archive's current content and the content its
  record's work is on (`dms.content_changed`), as in `render`.
- **Steps of `upgradeStock`:**
  - `inputSha256` (parts `inputRenderRecords`, `inputUnpackRecords`), before `contentHash`: fills
    `inputSha256` of the records, bound to the record's version. Where the document's deprecated
    `contentHash` differs from its current content, the content was replaced before this version:
    the step does the content hook's work for new content instead (`inputSha256.replaced`);
    otherwise it takes the work to be on the current content (`filled`). Records of documents
    without content or gone are counted (`withoutContent`), not as unmigratable;
  - `contentHash`: removes the deprecated `contentHash` (`sha256:…`) from documents that are not
    frozen, budgeted (50 per call) and counted in `contentHash.cleared`; a key of another method
    is left and counted (`contentHash.otherMethod`), not as unmigratable. Only the current
    version changes: earlier versions and backups keep the old value until a redaction removes it;
  - `tasks` (parts `taskChannels`, `taskRenderRecords`, `taskUnpackRecords`, `taskMarks`): gives
    the stock's failing channels, records given up and final marks their task; counted in
    `tasks`. Every step is repeatable; the lifecycle hook writes no tasks.
- **Operator guide: redacting documents.** What a redaction of a document must name at once (the
  texts `md` and `mdplain`, `contentHash`, `inputSha256` at its records, and the images and parts
  as objects of their own), and that it freezes the document and its parts for good.
- **Rights.** The carrier `system` (profile `keeper`) reads, creates, writes and deletes
  `tasks:Task` in `dms` and `dms-work`; `intakeResponsible` reads and writes it in `dms`,
  `preparationResponsible` and `stockResponsible` in `dms-work`. Deleting an object that carries a
  task part needs `delete` on `tasks:Task` as well.

### Changed

- **Duplicates by the kernel's content hash.** `import` finds documents with the same content by
  the kernel's field `_content.sha256` (hex), which a redaction that replaces the content rewrites,
  instead of the attribute `contentHash`, a second copy that a redaction left in place. Mails are
  left out as before. The search reads every document the carrier reads, those of other modules
  with a type of `dms` included. The module no longer writes `contentHash` (not in `import`, not
  in `onContent`); the attribute stays declared, is **deprecated** and goes in a later version.
- **New content.** `onContent` no longer deletes parts. New bytes end `md` and `mdplain`, delete
  the images of the earlier `md` (decided: they are derived; a frozen one is kept, `imagesKept`), end `duplicateOf`, and reset the
  records; parts are reconciled by the next unpacking (above) and stay readable until then, or
  until a clerk acts (`stale`, or an unpacking given up). An archive with parts whose new content
  is no archive keeps its record, or gets one (only when the content was replaced), with
  `unpackState = stale` for a clerk's `retry`. Known limits: the same bytes under a changed media
  type reconcile neither the unpacking record nor the parts; tree counts may count too little
  after a reconciliation, by at most the kept subtree; an archive that flips and flips back while
  an unpacker without the lock is at work can end `ok` with fewer parts. A media type that changes with the same bytes resets the rendering record and ends `md`.
  Known limit: a document without a record (none was ever made, or it was deleted) keeps its old
  `md` when its content is replaced, until the kernel passes the earlier hash to the hook.
- **Which channel is adopted is decided by its room**: a channel whose room `dms` did not make is
  adopted. `adoptChannel` checks the documents at a channel being moved as the calling carrier
  sees them, and answers a room of another channel the object does not lie in like any room it
  does not lie in. A task part does not make a channel another module's.
- **`deleteChannel`** refuses a channel that carries a task part that is not the module's
  (`dms.foreign_task`, 409), and a channel without a room (`dms.bad_params`).
- The step `channels` of `upgradeStock` no longer counts `foreignTypes`: a document the filing rule
  cannot place is refused by the kernel and marked, like any other failure.

### Fixed

- **`adoptChannel` of existing objects of another module.** The check that the object lies in
  `room` read the object only as the carrier of `dms`, which does not see an object that carries
  no type of `dms` yet: adopting an existing mailbox failed with `dms.bad_params` (`param`
  `room`), and the calling module's upgrade stayed pending. The check now takes a room listed by
  the caller's view or the carrier's; when neither lists it, the carrier attaches `dms:Channel`
  first, reads the object again with all its rooms, and fails the call (taking the attach back)
  when the object does not lie in the room. Only a missing object counts as not listed; other
  read errors fail the call. The calling carrier needs no right on rooms.
- `write_mark` of `upgradeStock` counts a failure mark it could not read as failed.
- The step `inputSha256` fills the record of a mail whose `contentHash` differs (the mail's content
  is the mail module's), instead of counting it as replaced on every run. A version conflict while
  filling is retried in the next pass, not counted as a failure.
- A rendering record with `hasMd` unset is no longer taken for given up (the code now agrees with
  the filter the step `tasks` of `upgradeStock` reads).

### Known limits

- Parts left over from an archive that is no longer one (its unpacking record is gone and content
  that is not an archive arrives) are not marked `stale`. A clerk runs `retry` on the document.
- A task part from stock older than `tasks` 0.7.0-alpha.5 may hold links of `parent`, `subtasks`
  or the series ends that the carrier can neither see nor write. Taking such a part off fails and
  aborts the write around it; the step `tasks` of `upgradeStock` shows it as a failure mark.
- A reference of another module whose target is `tasks:Task`, linked to a task part of `dms`,
  makes taking that part off fail until kernel 0.12.9, which ends a type's links on detach. With
  `minKernel` 0.12.9 the module's own unlinks before a detach go.

## 0.6.0-alpha.2

Requires kernel 0.12.7 or later (`minKernel`) and the module interface `i3cm:module@0.11.0`.
A pre-release on the way to 0.6.0.

### Added

- **Readers as assignments.** Each account or group in a channel's `channelReaders` gets an
  assignment of `dms:channelReader` (`dms:sourceReader` at a scan source) at the channel's room,
  made by the module's new carrier `readers` (profile `readerGrantor`) in the hook `keepReaders`
  after every link or unlink of `channelReaders`. A reader removed loses the assignment the module
  made (origin `module:dms`); one made by hand stays and is not made twice. Naming a reader grants,
  so only a channel admin names readers, and only on channels with a room made by `dms`; who reads
  an adopted channel is answered by the module that owns the object (its `channelReaders` stay
  empty).
- **Filing rule `documentsAtChannel`.** A document with `channel` lies in its channel's room and
  leaves the module room; when `channel` ends, a document without another room goes back to `dms`.
  `channelRoom` is now a room end of the kernel, linked only by the module's code, and so is the
  link `channel` of a document. Documents of other modules' types are never linked to a channel
  (the rule could not place them): `import` refuses `types`.
- **`deleteScanSource {id}`** and **`deleteChannel {id}`** delete a scan source, or a channel the
  module made, with its room and the readers' assignments in one order; one from which documents
  came is refused (`dms.source_in_use`). A channel with readers cannot be deleted directly
  (`dms.channel_managed`), because nothing could end the assignments afterwards.
- **Upgrade.** The kernel applies the filing rule to the stock; `upgradeStock` has two more steps:
  `readers` names the readers each scan source kept at its channel and grants every reader its
  assignment (`readers.{channels, granted}`; the lifecycle hook grants nothing), and `rooms`
  catches the documents the rule left (`rooms.{placed, withoutRoom}`). The step `channels` leaves
  documents whose channel has no room or that carry another module's type
  (`channels.{withoutRoom, foreignTypes}`).
- **Facet types of other modules can be created new:** another module's carrier may create an
  object of its own type together with `dms:Channel` (name, kind, state, description, location
  only), and `adoptChannel` then links the room of a channel that has none (`adopted: true`).
  `adoptChannel` with another room moves an adopted channel with its object (`rehomed: true`); it
  refuses the root room and the rooms of `dms`, and reads the object's rooms as the module's
  carrier.

### Changed

- `retry` is accepted from `dms:preparationResponsible` (it reads the history of the records) and
  `upgradeStock` from `dms:stockResponsible` (it creates failure marks in the work room), besides
  clerks: rights no other profile shipped carries, so granting them grants the operation.
- `dms:channelAdmin` and `dms:sourceAdmin` no longer delete channels or scan sources directly.
- `dms:intakeResponsible` no longer names readers.
- `createScanSource` writes its `readers` only to the channel; the upgrade moves the scan source's
  former `readers` once, and a reader removed from the channel leaves that list too, so no later
  run names it again. Readers left on adopted channels are unlinked (`readers.removedAdopted`).
- `adoptChannel` refuses rooms `dms` made for its channels; rehoming does not rewrite
  `ingestRooms`; documents of another module's type block it (`dms.channel_foreign_documents`).
- The local names of `import` and `createChannel` are unique in the order, so another module may
  import twice in one order.

## 0.6.0-alpha.1

Requires kernel 0.12.7 or later (`minKernel`) and the module interface `i3cm:module@0.11.0`.
A pre-release on the way to 0.6.0; not tagged.

### Added

- **Inbound channels.** The type `dms:Channel` (never frozen) is one stream through which
  documents arrive: name, kind, location, description, room (`channelRoom`), readers
  (`channelReaders`), state (`active`, `paused`,
  `failing`, `retired`), the last import, report and error, the run of errors, the refused items
  of the ingester, and `ingestTypes`/`ingestRooms` for channels of other modules. A document points
  to its channel at `channel` (opposite end `arrivals`). The view `dms:channels` lists channels by
  kind with their documents.
- **Operations:** `createChannel`, `setChannelState`, `reportChannel` (three error reports in a row
  make an active channel `failing`, a success makes it `active` again; refused items merged by
  code and ref; a report that changes nothing writes nothing), `myChannels` (the channels the
  caller may deliver into, without any read right; `truncated` past 1,000), and, between modules,
  `mayIngest` and `adoptChannel` (a module carrier makes an object of its module a channel, at a
  room the object lies in that belongs to no other channel; objects of `dms` are refused).
- **A guard on channels:** only the module's carriers link or unlink a channel's room
  (`channelRoom`), set its `kind`, `ingestTypes` and `ingestRooms` (an update repeating the
  current value passes), attach `dms:Channel` to an existing object, or create a channel with
  other types or of the kind `mailbox` (`scanner` only with `dms:ScanSource`), answering
  `dms.channel_managed` (409), so that no writer of channels can change who may deliver into one.
  A channel a writer creates directly has no room and takes nothing.
- **Rights asked before the guard answers:** a caller who may neither read nor write a channel
  nor create channels where it lies is left to the kernel, which answers as for an unknown object
  (`object.not_found`, 404). A caller who may create channels where the object lies but cannot
  read it still gets `dms.channel_managed` and so learns that the id is a channel; this is accepted,
  because passing it on would let a creator link a channel's room with the create right alone.
  `adoptChannel` asks the caller's write right for the object's types
  outside `dms` only, so the same carrier can adopt an object again (to change `ingestRooms`).
- **The ends of a channel are `channelRoom` and `channelReaders`**, not `room` and `readers`: one
  object carries `dms:Channel` together with a facet type (a scan source, another module's
  mailbox) that has ends of its own named `room` or `readers`, and the kernel names a link hook's
  end by its bare name. Facet types must not reuse `channelRoom` or `channelReaders`. Only
  `channelRoom` makes a room a channel's room; a scan source's `room` and `readers` stay one more
  version, shown but deciding nothing.
- **A load check in CI:** the job `kernel-model` loads the module's part into the model of the
  kernel it requires (tag v0.12.7) with the small checker in `tools/catalog-check`, so that the
  kernel's model checks (hook ends among them) run on every push. The job also checks that
  `minKernel`, the kernel refs in CI and the checker's kernel commit agree.
- **`import` with `channel`:** stores into the channel's room, links `channel`, sets the channel's
  `lastImportAt`; `dms.channel_paused` (409, wait), `dms.channel_retired` (409, stop),
  `dms.bad_channel` (404). `source` stays accepted as an alias. The duplicate rule is "same
  channel", by `channel` or, for documents stored earlier, by `source`.
- **Profiles:** `channelReader`, `channelAdmin`, and the roles `intakeResponsible`,
  `preparationResponsible` and `stockResponsible` with the read rights their tasks will need. No
  tasks are created yet: the task module offers no facet for them.
- **Upgrade:** the lifecycle hook `upgradeChannels` (on activate and upgrade) makes every scan
  source a channel of kind `scanner` with the same id and copies its attributes, room and readers;
  frozen scan sources are left (the kernel lists them in `requiresUnmet`; create a new channel for
  such a scanner); a refusal names the scan source. `upgradeStock` has a step `channels` that sets
  `channel` from `source` at documents that are not frozen.

### Changed

- **Breaking for readers of `source`:** new imports link only `channel`, not `Document.source`,
  also when the alias `source` is sent. `ScanSource.lastImportAt` and the view `dms:sources` are
  no longer kept current; the old attributes of scan sources and the view `sources` are removed in
  the next version. Use `channel` (or `channel = X or source = X`) and the view `channels`.
- `dms:reader` no longer reads channels (their error texts and refused items); `channelReader`,
  `sourceReader` and `intakeResponsible` do.
- `import` with `channel` checks the right to deliver before the channel's state; a create right
  that holds only under a condition counts as not given there, as in `myChannels`.
- `file` and `import` refuse the room of any channel as `room` (and `file` as `from`) with
  `dms.reserved_room`: a channel's documents come through `channel`.
- `dms:ScanSource` is a facet that requires `dms:Channel`; `createScanSource` creates both types
  in one object and therefore needs `create` on both (`sourceAdmin` and `channelAdmin` have it).
  `sourceReader` reads channels as well. An import into a scan source sets `lastImportAt` of the
  channel, not of the scan source.
- **Test tenants of earlier 0.6.0-alpha.1 builds:** the untagged builds before the renamed ends
  linked a channel's room and readers at `dms:Channel.room` and `dms:Channel.readers`; those links
  are lost with the new catalog, and the upgrade hook skips objects that are channels already.
  Reset such tenants (or delete their channels and let the tenant sync again). Tenants coming from
  0.5.x are not affected.
- `import` no longer refuses a document because more than 10,000 documents share its content: it
  is stored without `duplicateOf` (`dms.too_many_duplicates` is no longer answered by `import`).

## 0.5.4

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.3.

### Fixed

- **`addParts` and `finishUnpack` at an archive without content** answer
  `{"id", "done": "no_content"}` and delete the archive's unpacking records (never a rendering
  record) instead of the error `dms.no_content`. The error took back the whole order and counted no
  try, so the record stayed in `needsUnpack` and unpackers came back to it again and again. The
  parts stored before and the texts stay; none of the call's parts is stored. Parameters,
  rights and a gone archive are checked first, as before; new content of an archive media type
  gives the archive a new record. `render` has answered this way since 0.5.0.

### Docs

- The duration of `upgradeStock` is measured and given in place of "not measured yet"
  (operator guide, operations reference, decision 0018, README, planned work).
- The upgrade's steps find their work by search; only the step for `mdplain` reads every
  document with `md` (operator guide, README).
- Decision 0018 has an addendum for 0.5.3; its item on the cursor is marked superseded.
- The comment on `upgradeStock` in `i3cm/module.ts` names the parameters and rules of 0.5.3
  (no change to the catalog).
- The operations reference, the guide for renderers and unpackers and the README describe the
  answer `done: "no_content"` of `addParts` and `finishUnpack`; the header of the operations
  reference names the module version again.

## 0.5.3

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.2.

### Added

- **`upgradeStock {"skipMdplain": true}`** leaves the step for `mdplain` out of the run, in every
  pass. On large stocks that step takes hours (it reads two texts per document and writes
  `mdplain` where it differs, which updates the full-text index); `mdplain` from 0.4.3 stays
  usable meanwhile.
- **`upgradeStock {"only": "mdplain"}`** runs that step alone, to catch up later in the
  background; it ends with the usual report.
- Both options are carried in `next`, and may be given together with a `next` (also one of
  0.5.2) to switch a paused run.

### Changed

- **Smaller calls in the step for `mdplain`:** at most 10 documents and 2 MiB of `md` and
  `mdplain` per call (50 objects and 8 MiB elsewhere).
- **A time budget:** a call that has handled an object ends with `more` after 4 s of wall time
  (WASI monotonic clock), in every step.
- **Fewer rewrites of `mdplain`:** a stored text that differs from the new cut only in a byte
  order mark, line endings, white space at line ends or blank lines is not written again.

## 0.5.2

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.1.

### Added

- **Default views.** Documents and binders now have a default view, so the default search (and
  the UI's search field) finds them. Scan sources have one as well. Each brings an icon
  (`i3cm/ui/icons/`), the views that show it (documents: `filing`, `senders`, `inbox`; binders:
  `binders`; scan sources: `sources`) and a short description in English and German. Images,
  the records, the upgrade marks and the attachable types have none and stay out of the default
  search.

### Changed

- **`upgradeStock` finds its work by search.** Each step queries a named filter of the catalog
  that finds what is not brought over yet (`dms:upgradeRendition`, `dms:upgradeUnpackAttempt`,
  `dms:upgradeUnpackState`, `dms:upgradeMissingRecord`, `dms:upgradeMdplain`,
  `dms:upgradeBinder`); an object brought over drops out. Frozen documents with their new record
  are no longer found again, so a second run counts them no more. A frozen document whose old
  record or state gets no new one (a frozen mail, for example) is still found and counted in
  `frozen` on every run; the last answer lists such objects as `unmigratable`
  (`unmigratableIds`).
- **Passes instead of a list of objects to skip.** A failed call's `next` starts where the call
  began and names the object to stop at (`until`): the next call redoes the work the abort took
  back, passes the object over as open and ends. When a pass ends, another starts if it left
  objects open and made progress, over the steps that left objects open only; the run ends at a
  pass that left objects open but made no progress, or after ten passes. Progress is a write
  that brings an object over or a real failure counted below three; rewriting `mdplain` is none.
  The last answer lists what the last pass left open (`open`, an upper bound, and `openIds`) and
  the number of passes (`passes`).
- **A document whose old record is still attached gets no fresh record** in the step for
  missing records (it was left open, for example by a lock); its own record, with the fields of
  the old one, comes in a later pass. A mark that cannot be deleted in a run with `retryFailed`
  is not marked in turn.
- **A lock is no failure.** `lock.held`, `lock.expired`, `version.changed`, `order.retry` and
  `tenant.busy` leave the object open for the next pass; nothing is marked. In 0.5.1 every
  locked object was marked and passed over until a run with `retryFailed`.
- **Only real failures are marked.** Any other error is counted at the object's mark, which gets
  the attribute `tries`; the count travels through the aborted order in `next` (`failure`), and
  the next call writes only the mark. Below three the object is tried again in the next pass and
  the mark goes when it comes through; the third failure makes the mark final. `failed` and
  `failedIds` of the last answer name the final marks. A mark of 0.5.1 counts no tries.
- `next` is checked strictly; a `next` of 0.5.1 is `dms.bad_params`.

## 0.5.1

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.0. Planned
for 0.6.0 (see [docs/planned.md](docs/planned.md)): the setup pages, icons and colours; readers of
scan sources as assignments and the filing rule for scan sources; bringing the readers and rooms
of the stock over.

### Changed

- **`upgradeStock` keeps its failures as marks, not in `next`.** In 0.5.0 an object whose write
  failed was passed over through `skip` in `next`; an object that failed again in a later step
  cost another failed call each time, and `next` refused more than 50 entries, which could stop a
  run over a large stock. Now the call that passes a failed object over marks it with a
  `dms:UpgradeFailure` in the work room (`objectId`, `step`, `cause`) and ends there, so that the
  mark is written even if a later object fails too. Every step passes a marked object over, in
  this run and in later ones; `next` carries only the objects of the one failed call before. A
  run always ends; each failure costs one call.
- **A failure names the holder of the failed write.** A link at a binder's `items` that fails (a
  lock on the binder) names and marks the binder, which is passed over as a whole; ending a
  document's `concerns` names the document. In 0.5.0 a lock on a binder was charged to each of
  its documents.
- **The report is a step of its own.** The last answer of a run (without `more`) lists every
  marked object: `failed` (the number of marks), `failedIds` (the first 50, was 20). It comes from
  a last step `report` that only reads, in a call of its own after the call that handled the last
  objects, at most 1000 marks per call, with the count carried in `next`. Every answer has
  `failures: {marked, cleared, unmarked}`.
- **`retryFailed`.** A run from the beginning passes marked objects over again. A run started with
  `{"retryFailed": true}` first deletes the marks (step `clearFailures`) and then tries those
  objects again; an object that fails again is marked again. Together with `next` it is ignored.
- Entries of `skip` carry the kernel's `error_id` as `cause`.

### Added

- The type `dms:UpgradeFailure` in the work room: `keeper` reads, creates and deletes it, `clerk`
  reads it. The module update brings the new type in; nothing to do by hand.
- The error `dms.upgrade_mark_failed` (409): writing the mark failed too. Its `next` passes the
  object over without a mark (`unmarked` in `skip`); that call counts it in `failures.unmarked`
  and lists it in `unmarkedIds`.
- The hook `onGone` deletes the marks of a deleted document.

## 0.5.0

First release for kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`. Same
content as 0.5.0-rc.4; the entries below, from 0.5.0-alpha.1 on, are the changes since 0.4.3. A
tenant moves from 0.4.3 in one step and brings its stock over with `upgradeStock`.

## 0.5.0-rc.4 (release candidate)

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.0-rc.3.

### Fixed

- **New content of a document with `md` but no rendering record failed with
  `order.duplicate_ref`.** Ending `md` runs the module's hook on `md` within the order, and the
  hook creates a missing record of a renderable document itself; the content hook then created
  the same record again. The content hook now creates or resets the rendering record before it
  ends `md`, so the hook finds it (as `retry` already did).
- **`alignRooms` and `file` refused objects of a subtype of `dms:Document`** (a mail attachment)
  with `dms.not_a_document`. The kernel lists the attached subtype in `types`, not `dms:Document`;
  the part of `dms:Document` is in `parts`. An object counts as a document when it carries
  `dms:Document` or a part of it (also in `upgradeStock`'s binder step).

### Changed

- Filing needs the right to write the document as a `dms:Document`; rights on other types of the
  object (a mail's own type, the attached types of earlier versions) are not asked.
- The test host runs the record creation of the hook on `md` when `md` is ended in a call, and
  answers `write@ns:Type` for an object of a known subtype.

## 0.5.0-rc.3 (release candidate)

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.0-rc.2.

### Fixed

- **`order.duplicate_ref` when one call created more than one record.** All orders and hooks of
  one kernel call share one namespace of local names, but the module named every new rendering
  record `rr` and every unpacking record `ur`. An order that wrote the content of two documents,
  `addParts` with two or more parts, and `upgradeStock` from its second new record on failed.
  New records are now named by their document (`dms-rr-<id>`, `dms-ur-<id>`), and the other local
  names of the module carry its prefix and, where a call creates several, the id of the object
  they belong to (parts, images).
- **`text.none` on `retry` with `what: "render"` and on new content of a document with `md`.**
  The module ended `md` and then `mdplain`, but ending `md` runs the module's hook on `md` within
  the same order, and the hook already ends `mdplain`. Now only `md` is ended when there is one,
  and `mdplain` alone only when there is no `md` (`retry` of unpacking too).
- **`file` refused a document that still carries an attached record type of 0.4**
  (`dms:Rendition`, `dms:UnpackAttempt`) with `rights.denied`, although the clerk could change it:
  the check asked for `write` on every explicit type of the object. It now asks for
  `write@dms:Document`. Such documents can be filed before `upgradeStock` reached them.
- **The full-text search found documents by words in `md`** (image links, markup).
  `dms:Document` now carries `@noSearch("md")`: of `md` and `mdplain` only `mdplain` is in the
  search. The texts of a mail (`txt`, `html`) stay in it.

### Changed

- The test host checks, within a call, that every local name is used once across all orders, that
  an ended text exists (ending `md` ends `mdplain` with it, as the hook does), and answers `write`
  for every explicit type of an object.
- The docs of `file` state that a document already in `room` is no error with `from`: it only
  leaves `from`.

## 0.5.0-rc.2 (release candidate)

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.0-rc.1.

### Fixed

- **`createScanSource` failed on kernel 0.12.4** with `rights.denied` (`art: create`,
  `type: dms:ScanSource`): the carrier `rooms` linked the new source to its room, and that link is
  a write of the source, for which the carrier had no right. The steps are now: the carrier `rooms`
  creates the room below `dms` and links its parent; the caller creates the source directly in
  that room, with its readers; the carrier `system` links the source to its room. The operation
  now also acts as the carrier `system`.

### Changed

- The profile `roomMaker` lost its rights on scan sources (read, place, remove); it only creates
  and reads rooms. No operation moves a scan source any more.
- The test host checks the rights of every step of an order for the identity that orders it, with
  objects created earlier in the same call counted as new, as the kernel does, when a test gives
  the identity its rights. The other operations were reviewed for steps that the ordering identity
  may not take (`import`, `file`, `addParts`, loose images in `render`, the records, `retry`,
  `upgradeStock`): none was found.

## 0.5.0-rc.1 (release candidate)

Requires kernel 0.12.4 or later and the module interface `i3cm:module@0.11.0`, as 0.5.0-alpha.7.
The candidate for 0.5.0: everything built in 0.5.0-alpha.1 to alpha.7. The readers and filing
rule of scan sources, their upgrade, and the setup page with icons and colours follow in 0.5.1.

### Changed

- **`upgradeStock` passes a failing object over instead of stopping at it.** A write the module
  cannot foresee (someone holds a lock on a document) still takes back the whole call, since the
  kernel has no savepoints; the call now answers `dms.upgrade_object_failed` (409) with the object
  (`params.id`, `params.step`, `params.cause`) and a `params.next` that starts from the same
  position and names the object in `skip`. The call with that `next` passes the object over,
  counts it in the new counter `failed` and lists it in `failedIds` (at most 20), and goes on past
  it. Before, the next call met the same object again and the stock after it never came over.
- The docs of `upgradeStock` name the kernel's limit for one call: 10 s for an order of module
  code (`ORDER_TIMEOUT`, `module.timeout`); the budget is not measured against it yet.

### Notes

- **A text-layer renderer is required for PDFs** (since 0.5.0-alpha.7): a fresh PDF reaches
  docling only through its text layer (`needsMdTextLayer`). Without such a renderer no PDF is
  rendered.

## 0.5.0-alpha.7 (unreleased)

Requires kernel 0.12.4 or later (built and checked against kernel commit
`c724210081d655490b0b381c47086f7e47af9273`, release 0.12.4) and the module interface
`i3cm:module@0.11.0`. Every PDF and every image now goes to docling. Still an intermediate step,
not meant for production tenants.

### Breaking

- **No OCR stage.** docling renders every PDF and image and does its own OCR. The lists
  `needsMdOcr` and `needsMdOcrFirst` are gone, and `render` refuses `stage: "ocr"` with the new
  error `dms.bad_stage` (422): OCR renderers get no work any more; replace them by docling.
- **Module interface 0.11.0.** The component is built against `i3cm:module@0.11.0` and needs kernel
  0.12.4 or later. The module uses none of the new functions; `may` takes the kernel's new third
  parameter (the fallback room), which the module leaves empty, as it asks `create@…` only at
  rooms.

### Changed

- **Images go to docling at once** (`needsMdDocling`); docling is their only and last stage.
- **A text-layer renderer is required for PDFs:** a fresh PDF reaches docling only after its text
  layer (`needsMdTextLayer`), so a deployment needs a renderer for the family `text` beside
  docling.
- **The text layer of a PDF gives a provisional text, whatever its outcome.** `poor` with `md` at
  the text layer is now stored like `ok` (before it was refused with `dms.poor_not_final`, which
  is gone). A PDF with a provisional `md` is in `needsMdDoclingAfter`; a PDF whose text layer left
  no `md` (any outcome but a failure below three tries) is in `needsMdDocling`. docling replaces
  the provisional text when it delivers `ok`; any other outcome leaves it.
- **Records of the former family `ocr`** stay readable. Without `md` they are in `needsMdDocling`,
  whatever their outcome (also after three failures); with `md` judged `ok` or `poor` (PDFs and
  images) in `needsMdDoclingAfter`. `retry` resets them like any other record.
- `needsMd` follows the new lists. `needsMdDoclingBacklog` is unchanged; `upgradeStock` marks for
  the backlog what docling after an earlier stage would take as current work, as before.
- **Release.** A tag `v<x.y.z>` now packs the module in CI and publishes a signed package; the
  shared workflows are pinned to a commit.

## 0.5.0-alpha.6 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. The stock
of earlier versions comes over through a repeatable operation. Still an intermediate step, not meant
for production tenants.

### Added

- **Operation `upgradeStock {next?}`** (for a clerk in the module room, as the carrier `system`;
  each call one order of at most 50 objects and 8 MiB of `md` and `mdplain`, continued with `next`
  while the answer has `more: true`; counters in each answer): attached `dms:Rendition` and
  `dms:UnpackAttempt` and `unpackState` become records (`dms:RenderRecord`, `dms:UnpackRecord`;
  `started` without an attempt becomes `stale`) and are detached; documents and archives without a
  record get one, PDFs and images with `md` but without a record with `mdNote = "stage unknown"`;
  `mdplain` is cut again from every `md`; documents filed into binders through `concerns` are linked
  at `Binder.items` and the old link is ended, a large binder over several calls. A mail or a
  document of a media type no tool family handles only loses its old record (`withoutRecord`).
  Records of PDFs and images with `md` from their text layer or OCR are marked `doclingBacklog` and
  fill `needsMdDoclingBacklog`. It is repeatable (a run from the beginning over a stock brought over
  writes nothing). The module declares no lifecycle hook: the new version comes in at once, and old
  documents work as before until they are reached. See README, "Upgrading from 0.4".
- The carrier's profile `keeper` reads and writes `dms:Binder`, to link documents at `items`.

### Changed

- **Frozen stock stays as it is.** At a document frozen before the upgrade the old record,
  `unpackState` and the link `concerns` stay for good; the document gets its new record and is put
  into its binders' `items` all the same. A binder frozen under 0.4.3 stays frozen and keeps its
  documents at `concerns` (reachable at its end `documents`, not in the view `binders`). Each answer
  counts all of it (`frozenSkipped`).
- **`file` counts only the module's own loose objects.** Objects that others link to a document by
  `of` or `containerOf` no longer count towards the limit of 500 (`dms.too_many_loose`) and no
  longer make the answer carry `placed`, `removed` and `skipped`; they never block `file`.

### Limits

- Each call of `upgradeStock` runs under the kernel's time limit for an order (10 s); the budget is
  not measured on a large tenant yet. A call that exceeds it is taken back whole and meets the same
  work again from the same `next`. The readers of scan sources and documents in source rooms are not
  brought over yet.

## 0.5.0-alpha.5 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. Frozen
documents get their images and archive files as loose objects of their own. Still an intermediate
step, not meant for production tenants.

### Breaking

- **Loose images and parts at frozen documents.** A frozen document takes no new parts, so
  `render` now creates its images as loose images (`dms:Image` with `of` instead of `document`,
  the document's end `looseImages`) and `addParts` the files of a frozen archive as loose parts
  (`dms:Document` with `containerOf` instead of `container`, end `looseParts`). Both carry
  `looseOf`, the id of the whole, set by the module; do not change it. The module places each in
  every room of its whole. Only objects the module's carrier created with a matching `looseOf`
  count as loose objects of a whole: anything else linked by `of` or `containerOf` (also objects
  created under another account before this version) is never moved or deleted as loose, and is
  no `dms.bad_binding` however it is bound. `Image.document` is optional now; an image carries
  `document` or `of`, a part at most one of `container` and `containerOf` (`dms.bad_binding`
  otherwise).
- **Renderers send images for frozen documents** as for any other. `md` links them as
  `loose-images/<name>/<name>`: the module rewrites the image links of the renderer's `md` (only
  image links, only names of the call). `render` no longer answers `imagesOmitted` and no longer
  adds `images omitted: frozen` to `mdNote`; a call that stores `md` empties `imagesPending`.
- **Frozen archives are unpacked.** `addParts` and `finishUnpack` no longer answer
  `done: "frozen_archive"` or close the record of a frozen archive; an empty list of `parts` is
  `dms.bad_params` at every archive.
- **Modules that move frozen documents of `dms`** by their own rules or operations (mail with its
  attachments) must call `dms:alignRooms` afterwards and repeat it on `more`; otherwise loose
  images and parts stay readable in the old rooms and are missing in the new ones.
- **`file` takes loose objects along.** At a document with loose images or parts, the caller
  needs the right to write each of them, unless the caller is a clerk in a room the document lies
  in already; otherwise at most 500 are checked one by one (`dms.too_many_loose` above). `file`
  moves the document and up to 50 movements of its loose objects in one order and answers
  `placed`, `removed`, `skipped` and `more` with `next`; align the rest with `alignRooms` and
  `next`.
- **`sweepRecords`** goes on after the unpacking records with loose images (`next: "image:"`) and
  loose parts (`next: "part:"`), and answers `kept` for frozen loose objects whose whole is gone.

### Added

- Operation `alignRooms {id, at?} | {ids, at?}` → `{placed, removed, more?, next?, skipped?}`: puts
  the loose objects of each document named into its rooms and out of others; for any reader of
  the documents, at most 50 ids, 50 movements and 500 objects read per call, `next` to go on from
  where a call stopped. Objects that are no loose objects of the document, gone meanwhile or bound
  in both forms are passed over and named in `skipped`; an id that is not a document is
  `dms.not_a_document`. `{id}` aligns only the loose objects directly at `id`.
- The hook `onGone` deletes the loose images and parts of a deleted document (at most 50,
  frozen ones left out); `sweepRecords` deletes loose objects whose whole is gone, only by their
  mark `looseOf`.
- `retry` deletes the loose images of a frozen document (`render`) and the loose parts of a frozen
  archive (`unpack`). Records that 0.5.0-alpha.2 to alpha.4 left with `imagesPending`, and frozen
  archives they closed with the note `frozen`, are caught up this way.
- Views: a frozen document shows its loose images in a folder `loose-images`.
- Errors `dms.bad_binding` and `dms.too_many_loose` (409).
- The chain of archives, the counts of the tree and the check of paths in `addParts` and the hook
  `onContent` follow `containerOf` as well as `container`.

### Changed

- Documentation: an ADR update on images and parts of frozen documents; `docs/planned.md` says
  that a binder frozen under 0.4.3 stays frozen and keeps its `concerns` links.

## 0.5.0-alpha.4 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. Binders
hold their documents themselves, so frozen documents can still be put into binders. Still an
intermediate step, not meant for production tenants.

### Breaking

- **Binders hold their documents in `items`.** `dms:Binder` declares `items`
  (`Ref<Document, "binders">[]`); a document is put into a binder with a `link` at
  `dms:Binder.items` (from the binder to the document), which needs the right to write the binder
  and to read the document, also a frozen one. The view `binders` counts and lists `items`
  (attribute `documentCount`, folder and tab `documents`), and a file dropped into a binder's
  folder is linked there: the drop now needs the right to write the binder (and to create
  documents), where reading the binder was enough before. A binder named in a document's
  `concerns` no longer counts as holding it; existing links of that kind do not show in `binders`
  until the upgrade hook moves them.
- **The hook `checkSourceLink` is removed**, with its operation. `source` is a datum of the
  document, and the kernel asks for the right to write the document before linking it; an account
  that only reads a document cannot tie it to a scan source, as before. The module no longer
  declares the operation `dms:checkSourceLink`.
- **Binders are never frozen** (`@noFreeze`): a frozen binder would fix `items` and keep every
  document in it from being deleted.

### Added

- Every document shows the binders holding it in a tab `binders`, next to `concerns`.
- README: the section "Frozen documents" says what still works on a frozen document and what
  does not.

### Changed

- The description of `poor` without `md` at the last stage: only an image after OCR stays in a
  work list (it goes on to docling); at the other last stages the record stays closed.

## 0.5.0-alpha.3 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. docling
renders PDFs and images once more after their text layer or OCR and replaces `md` when it
succeeds. Still an intermediate step, not meant for production tenants.

### Breaking

- **The family docling handles images** (TIFF, JPEG, PNG, WebP, BMP, GIF). `render` takes
  `stage: "docling"` for them instead of answering `dms.stage_mismatch`. A fresh image still goes
  to OCR first.
- **`needsMdDocling` and `needsMd` hold images whose OCR found no text** (`mdOutcome = empty`), and
  images after a failed docling try (fewer than three).
- **`render` with `stage: "docling"` at a document with `md`** is taken while the record is in
  `needsMdDoclingAfter` or `needsMdDoclingBacklog` (before: always `dms.md_present`). Only `ok`
  carries texts and images there; another outcome with `md` or images is
  `dms.render_payload_without_ok`, also `poor`. The answer's `tries` is then the count of docling
  tries after an earlier stage.

### Added

- **docling after an earlier stage.** Named filters `needsMdDoclingAfter` (current work: PDFs and
  images with `md` from their text layer or OCR judged `ok`, images with `md` from OCR judged
  `poor`) and `needsMdDoclingBacklog` (records marked `doclingBacklog`). A docling renderer takes
  from the backlog only while the current list is empty. `ok` replaces `md` and the images and sets
  `mdStage = docling`, `mdOutcome = ok`; any other outcome leaves `md`, `mdStage` and `mdOutcome`.
- Fields of `dms:RenderRecord`: `doclingOutcome`, `doclingTries`, `doclingBacklog` and
  `doclingNote` (tool, version and note of the last try of docling after an earlier stage without
  `ok`; `ok` empties it). Nothing marks a record for the backlog yet; the upgrade hook will.
- The view `rendering` shows the four fields (`untextured` lists records without `md`, where
  they are empty, and does not show them).
- `render` keeps a frozen image of an earlier `md` instead of deleting it, and counts it in
  `imagesKept` (as `retry` does); the limit of 500 earlier images per call counts only the images
  to delete.

### Changed

- `retry` (`what: "render"`), new content and an ended `md` also empty `doclingOutcome`,
  `doclingTries`, `doclingBacklog` and `doclingNote`.
- `poor` without `md` at the last stage of a media type (OCR of an image, docling of a PDF, the
  only family of other types such as docling for Office Open XML or conversion for OpenDocument)
  is booked as `empty`, with `poor without md` in `mdNote`: an image then goes on to docling
  instead of dropping out of every work list; at the other last stages the record stays closed as
  it did with `poor`. At an earlier stage `poor` without `md` stays `poor`.
- `dms.md_present` from a docling call carries a hint to release the lock (another renderer was
  faster, or docling is not due).

## 0.5.0-alpha.2 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. The
records of rendering and unpacking become objects of their own. Still an intermediate step, not
meant for production tenants; existing records are not moved yet (no upgrade hook).

### Breaking

- **Work lists deliver records instead of documents.** The named filters of renderers
  (`needsMdTextLayer`, `needsMdOcr`, `needsMdOcrFirst`, `needsMdDocling`, `needsMdConvert`,
  `needsMdText`, `needsMd`) select `dms:RenderRecord`, `needsUnpack` selects `dms:UnpackRecord`.
  Agents lock records and read the document through `documentId`; `render`, `addParts` and
  `finishUnpack` still take the document's id.
- **`render` requires `contentHash`** (`sha256:<hex>` of the content rendered); other content gives
  `dms.content_changed` (409).
- **`mdplain` is refused** as a parameter of `render` and `finishUnpack` (`dms.bad_params`): the
  module cuts it from `md` on every way `md` is written. `ok` needs `md` only.
- **`derive`.** `render`, `addParts` and `finishUnpack` require the right `derive` on the document
  and the write right on its record. The profiles `renderer` and `unpacker` hold both; other
  callers get `rights.denied`.
- **Settled matters answer with success and `done`** instead of an error: `document_gone` (the
  document was deleted; its records are deleted), `md_present` (`render`: `md` was there while the
  record said otherwise; the record is corrected), `frozen_archive` (`addParts`, `finishUnpack`).
  `dms.md_present` remains for a record that already says `hasMd`.
- **Frozen documents are in the work lists again.** `render` stores `md` for them without images:
  it answers `imagesOmitted` (the number of images given, unused; at every frozen document, also
  0) and sets `imagesPending` at the record when it stores `md`. A frozen archive is not unpacked:
  `addParts` (an empty list suffices) and `finishUnpack` close its record with `skipped`, note
  `frozen`.
- **Leftover parts are `stale`.** An archive whose parts of earlier content are not all deleted has
  its record marked `stale` (formerly `unpackState` `started` at the document); `addParts` and
  `finishUnpack` refuse it with `dms.unpack_stale` (409) until a clerk clears it with `retry`.
- **Profiles.** `clerk` reads the records and no longer writes them (it uses `retry`); `reader` and
  `sourceReader` no longer read records; `renderer` and `unpacker` read and write only their
  records in the work room and hold `derive` on documents.
- **Removed:** the operation `setMdplain`, the filter `needsMdplain`, the errors
  `dms.mdplain_present` and `dms.no_md`; `addParts` no longer sets `unpackState` at the archive.
- **Documents of 0.5.0-alpha.1 have no record.** Existing documents without `md` stay out of the
  work lists until they get new content or a clerk calls `retry` for them; `render` refuses them
  with `dms.not_renderable`, whose hint names `retry`.
- **`render` without content** answers `done: "no_content"` and deletes the rendering record
  instead of `dms.no_content`; `retry` with `what: "render"` does the same.
- **`clerk` no longer creates images.** It writes and deletes them; images come from the
  renderers through `render`.

### Added

- Types `dms:RenderRecord` and `dms:UnpackRecord`: one record per document and kind, objects of
  their own in the new work room `dms-work`, found by `documentId`, never frozen (`@noFreeze`).
- Room `dms-work` (a second room below the root room; the kernel has no room paths yet). `file` and
  `import` refuse it (`dms.reserved_room`).
- `@derivedTexts("md", "mdplain")` on `dms:Document`.
- Operation `retry {id, what}`: starts rendering or unpacking of a document again, for a clerk in a
  room of the document; deletes parts in batches of 50 (`more: true`).
- Operation `sweepRecords {after?}`: deletes records whose document is gone, for a clerk in the
  module room, one page of 50 per call.
- Hooks `onText` (cuts `mdplain` from `md`, keeps the record in step) and `onGone` (deletes the
  records of a deleted document, through the new named filter `stored`). `onContent` creates and
  resets records.
- Errors `dms.not_renderable` (409) and `dms.unpack_stale` (409).
- `lock.held` from the hooks (`onContent` included), `retry` and `sweepRecords` carries a hint of
  the module: new content and `retry` fail while a renderer or unpacker holds the lock on a
  record.

### Changed

- The views `rendering` and `untextured` show rendering records, each with its document.
- New content resets the records instead of detaching them; records attached by earlier versions
  (`dms:Rendition`, `dms:UnpackAttempt`) are only read, and detached by new content and `retry`.
- The counts of an archive tree stand only at the record of the outermost archive.
- A part is linked to its archive before its content is attached, so that an archive among the
  parts gets its record with `waiting` at once.

## 0.5.0-alpha.1 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. It does
not load on kernel 0.11.3; 0.4.3 remains the version for that kernel. This is an intermediate step:
scan sources still need assignments by hand (see below), and it is not meant for production tenants.
Coming from 0.4.3: see [docs/operator/README.md](docs/operator/README.md#coming-from-043).

### Breaking

- **Files are pickup tickets.** `import` takes `ticket` instead of `upload`, and so do the entries
  of `images` in `render` and of `parts` in `addParts`. A call with `upload` is refused with
  `dms.bad_params` and a hint. If a call fails, the ticket stays valid.
- **Profiles without conditions.** Kernel 0.12 refuses rights with conditions.
  - `sourceReader` reads documents, rendering and unpacking records, images and scan sources at
    the room it is assigned at. Its fixed room is the new empty room `dms-nobody`: assigned without
    a room it reads nothing. An administrator assigns it per scan source at the source's room
    (`POST /v1/assignments` with `room`). `readers` of a scan source no longer gives a right by
    itself.
  - `clerk` no longer has `place` and `remove`; it places and moves documents through the new
    operation `file`. It reads rooms (`read` on `base:Room`).
  - `renderer` no longer creates images; `render` creates them as the module's carrier.
- **Readers of a scan source** read only what lies in the source's room. Documents imported into a
  source stay in its room in this version (`file` refuses the source's room as `from`); a clerk
  can file them into further rooms. Documents of a source that 0.4.3 kept elsewhere are no longer
  read by the source's readers.
- **`createScanSource`** takes `parent` only when it is the module room `dms`
  (`dms.bad_parent`, 422).
- **`import`** refuses the module's reserved rooms and the rooms of scan sources as `room`
  (`dms.reserved_room`, 409); documents of a source come with `source`.
- **Frozen documents** are left out of all work lists (`_frozen = false`) until the module can
  record their rendering.

### Added

- Operation `file {id, room, from?} -> {id, rooms}`: places a document in one more room, or moves
  it from `from` to `room`. The caller must read the document, be a clerk in `room` (and in
  `from`), and, for a document that is not frozen, be able to write it. Parts, objects of other
  modules, `dms-nobody` and the rooms of scan sources are refused.
- Room `dms-nobody`: an empty placeholder room, the fixed room of `sourceReader`.
- Errors `dms.bad_parent`, `dms.part_follows_whole`, `dms.foreign_type`, `dms.reserved_room`,
  `dms.not_a_part`, `dms.not_a_document`.

### Changed

- The module's carrier deletes documents without a condition in its profile; the code deletes only
  parts bound to the archive it works on (`dms.not_a_part` otherwise).
- New content of an archive deletes at most 50 of its parts per order, the innermost first; frozen
  parts are kept. If parts are left over, the archive keeps (or gets) `unpackState` `started` and
  stays off the unpackers' list until a clerk has deleted the leftovers and ended `unpackState`.
- `file` with `from` also works when the document lies in `room` already: it takes the document
  out of `from`, the way to leave one of several rooms.
- The module interface is `i3cm:module@0.8.0`.

### Removed

- The error `dms.no_work_room` (it was never answered by a released version).

## 0.4.3

For kernel 0.11.3 and the module interface `i3cm:module@0.6.6`. Earlier versions are described in
the release notes of their tags.
