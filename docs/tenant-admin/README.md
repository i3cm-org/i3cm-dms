# Setting up documents in a tenant

> Describes module 0.8.0-alpha.7 (requires kernel 0.13.0-beta.6 or later and the module `tasks`
> 0.7.0-alpha.11 or later); what later versions added is marked "since". What is still to come is
> in [../planned.md](../planned.md). In 0.5 the readers of scan sources were assigned by hand (see
> below); from 0.6.0-alpha.2 to 0.7 the module made these assignments from a channel's readers;
> since 0.8.0 readers hold a seat of the channel's room (since 0.8.0-alpha.5 named `recipients`,
> before `readers`).

The module is mandatory: it is active in every tenant from its creation, with its rooms `dms`,
`dms-work` and `dms-nobody` under the root room. A tenant administrator decides who may do what by assigning the
module's profiles to accounts and groups, and sets up channels for scanners and watched folders.

## Assigning profiles

Profiles are assigned like those of any module, through the kernel (`POST /v1/assignments` with
`{"profile": "dms:clerk", "carrier": "<group or account>"}`, or the administration pages of the
UI). Assign profiles to groups rather than to single accounts. With kernel 0.12 an assignment may
name a room (`"room": "<room id>"`): the profile's rights then hold in that room and the rooms below
it. Without a room they hold in the profile's own fixed room (for most profiles the root room, that
is everywhere).

**Mind the root room.** `reader`, `clerk` and `preparationResponsible` assigned without a room act
at the root room: they then read every document of the tenant, also those in confidential rooms of
other modules (a mail attachment lies where its mail lies). For ordinary readers and clerks, assign
them at a branch of rooms (an office or a projects branch, for example), not at the root room.
Rights at the root room are for administrators.

A typical tenant uses:

| Who | Profile |
|---|---|
| everyone who works with documents | `dms:clerk` |
| people who only look documents up | `dms:reader` |
| people who read the documents of one scanner or folder | seated at the seat `recipients` (up to 0.8.0-alpha.4 `readers`) of its channel's room (`setChannelReaders`; the seat gives `dms:readsChannel` at the room; up to 0.7 the module assigned `dms:channelReader` there) |
| a renderer agent (text layer, docling, conversion, plain text) | `dms:renderer` |
| an unpacker agent for archives | `dms:unpacker` |
| an agent that reads e-invoices (since 0.7.0-alpha.15) | since 0.8.0 seated at the seat `einvoiceProcessor` (up to 0.8.0-alpha.4 `einvoice`) of the room of each channel it reads (the seat gives `dms:readsEInvoices` at the room), or `dms:readsEInvoices` assigned directly **with the room given**: at the module room `dms` for every channel `dms` made, or at a channel's room (see "Direct assignments of `readsEInvoices`" below: not at the root room, and not through `POST /v1/drones`); up to 0.7 `dms:einvoiceReader` at those rooms, deprecated since 0.8.0, converted by the update since 0.8.0-alpha.5; plus the rights it needs in the module that keeps the invoice data |
| a scan importer (an agent that watches a scanner or a folder) | `dms:importer` |
| the person who manages scanners and folders | `dms:channelAdmin` |

`renderer` and `unpacker` see the documents of every room, also attachments in the rooms of other modules: give them to the tenant's own agents only. `unpacker` can create many documents through `addParts` (see [the operations](../developer/operations.md#addparts)); give it to trusted unpackers only.

**Who runs the stock operations sees ids tenant-wide.** `upgradeStock` (a clerk in the module room,
or `dms:stockResponsible`) works through the module's carrier across the whole tenant. Its id
lists name only objects the caller can open, but the caller still gets ids, and only ids, of stock
objects it may not read: in `next`, which carries the run's position and the objects it left
open, in the errors `dms.upgrade_object_failed` and `dms.upgrade_mark_failed`, and in the failure
marks (`dms:UpgradeFailure`, attribute `objectId`). The same holds for `sweepRecords` (the id of a
skipped or locked document is its cursor) and for the `skipped` lists of `alignRooms` and `file`.
Give these profiles only to people who may know which objects exist in the tenant.

## Profiles

No profile carries a condition. Rights hold in the fixed room named below, or in the room an
assignment names, and in the rooms below it.

| Profile | Fixed room | Rights |
|---|---|---|
| `reader` | root | reads documents, images, binders and the deprecated scan sources (so that frozen documents still show theirs) |
| `clerk` | root; records in `dms-work` | `reader`, plus: writes, creates and deletes documents and binders; puts documents into binders (`items`), frozen ones too; writes and deletes images but creates none (the renderers' images are created by the module); reads rooms; reads the rendering and unpacking records and the failure marks of `upgradeStock` in `dms-work`. Has a document rendered or an archive unpacked again through the operation `retry`, and clears records of deleted documents through `sweepRecords`; it does not write records itself. Places and moves documents only through the operation `file`: it has no `place` or `remove` of its own |
| `sourceReader` | `dms-nobody` (empty) | **deprecated since 0.7.0-alpha.3, do not assign**: no rights since 0.7.0-alpha.12 (up to 0.7.0-alpha.11 those of `channelReader`, up to 0.7.0-alpha.2 also scan sources). Up to 0.7 `upgradeStock` replaced its assignments at the rooms of channels by `channelReader` and counted what was left (`deprecatedProfiles`); only on an update from a version before 0.7.0-alpha.12 the update seats the holders of its assignments at channel rooms, made by the module or by hand, and otherwise leaves them (see "Seat the readers at the channel's room" below); it goes in a later version |
| `renderer` | root; records in `dms-work` | reads documents and images; `derive` on documents (the derived texts `md` and `mdplain`, also of frozen documents); reads and writes rendering records, its work items. Cannot change a document's attributes, content or other texts and creates no images (results go through `render`) |
| `unpacker` | root; records in `dms-work` | reads documents; `derive` on documents; reads and writes unpacking records. Cannot create or change documents (parts go through `addParts`); it writes unpacking records, the counts of the limits included, so give it only to trusted unpackers |
| `readsEInvoices` | none (the room of the seat or assignment) | since 0.8.0: the profile of the seat `einvoiceProcessor` (up to 0.8.0-alpha.4 `einvoice`) of a channel's room, for accounts only; seated by whoever may grant at the room, or assigned directly at a room with the room given (at the module room for every channel `dms` made). Reads documents; reads and writes the work type `dms:EInvoicePending` (locks it, reports failed attempts to the kernel); reads `dms:EInvoiceLog`. Writes no document; closes the reading through `finishEInvoice`. Replaces `einvoiceReader` |
| `einvoiceReader` | `dms-nobody` (empty) | **deprecated since 0.8.0, do not assign**: replaced by `readsEInvoices`; existing assignments keep their rights until the update converts them (since 0.8.0-alpha.5: the seat `einvoiceProcessor` at a channel's room, `readsEInvoices` at the same room elsewhere; see the operator guide); this version still declares it, deprecated. Since 0.7.0-alpha.15 (first form): meant to be assigned at the room of each channel whose switch is on (an adopted channel's room, such as a mailbox's, lies in its module), with the room given; an assignment without a room given (what `POST /v1/assignments` makes at the root room, also with the root's id) acts at `dms-nobody` and reads nothing. Reads documents; reads and writes the work type `dms:EInvoicePending` (locks it, reports failed attempts to the kernel); reads `dms:EInvoiceLog`. Writes no document; closes the reading through `finishEInvoice`. The invoice data it reads goes into another module, with the rights it holds there |
| `importer` | `dms` | creates documents in the module room and so in the rooms of channels and scan sources (there only through `channel` in `import`); reads nothing |
| `sourceAdmin` | `dms` | **deprecated since 0.7.0-alpha.3, do not assign**: no rights since 0.7.0-alpha.12 (up to 0.7.0-alpha.11 those of `channelAdmin`). Replace its assignments by `channelAdmin` by hand (up to 0.7 `upgradeStock` listed them; since 0.8.0 find them with `GET /v1/types/base:Assignment/objects?where=profile = 'dms:sourceAdmin'`); it goes in a later version |
| `channelAdmin` | `dms` | reads, writes and creates channels (scanners too) and names their readers (which grants them, since 0.6.0-alpha.2); deletes them through `deleteChannel` only; reads accounts and groups, and since 0.8.0 the rooms in `dms` (the channels' rooms with their seats); needed for `createChannel`, `setChannelState` and `resolveChannel` (since 0.7.0-alpha.1; channel admins read faults and read, clear and remove refused items in `dms`). No right on the deprecated scan sources since 0.7.0-alpha.3 |
| `channelReader` | `dms-nobody` (empty) | **deprecated since 0.8.0, do not assign**: reads documents, images and channels at the room it is assigned at. Up to 0.7 the module assigned it at a channel's room from the channel's readers; the update to 0.8 seats those readers at the seat `recipients` and ends these assignments (what it cannot convert is left for an administrator) |
| `intakeResponsible` | root | reads every channel and writes its name, description and location (its readers too until 0.6.0-alpha.1; naming readers grants and is for channel admins since 0.6.0-alpha.2); sets the state through `setChannelState`; reads accounts and groups (since 0.6.0-alpha.1). Room, kind and `ingestTypes`/`ingestRooms` are written by the module only. Since 0.6.0-alpha.3 reads and writes the tasks (`tasks:Task`) in `dms`: those of failing channels. Since 0.7.0-alpha.1 reads the faults of channels (`dms:ChannelFault`), resolves them with `resolveChannel`, and reads, clears and removes their refused items (`dms:RejectedCases`) |
| `preparationResponsible` | root; records in `dms-work` | reads rendering and unpacking records (with their earlier versions), documents and images (since 0.6.0-alpha.1); since 0.6.0-alpha.2 calls `retry` itself for documents with a record of that kind. **It reads every document and image of the tenant**, in every room: give it only to people who may see all documents. Since 0.6.0-alpha.3 reads and writes the tasks (`tasks:Task`) in `dms-work`: those of renderings and unpackings given up |
| `stockResponsible` | `dms-work`; `dms` | reads the failure marks of `upgradeStock` (since 0.6.0-alpha.1); since 0.6.0-alpha.2 calls `upgradeStock` itself; the module recognises it by `create` on the failure marks in `dms-work`, which no other profile shipped carries: whoever holds that right may run the upgrade. Its holders may also create failure marks, and the upgrade passes over every object that has one. Since 0.6.0-alpha.3 reads and writes the tasks (`tasks:Task`) in `dms-work`: those of final failure marks |

`keeper`, `roomMaker`, `readerGrantor` and `facetKeeper` belong to the module's own identities, the
carriers `system`, `rooms`, `readers` and `facets`, which act only inside the module's operations and
hooks. They are not meant for other accounts. `facetKeeper` (since 0.7.0-alpha.9) **reads every
object of the tenant**: `adoptChannel` attaches `dms:Channel` to an object of another module, and
the kernel lets only a reader of an object change its types. It creates nothing but that type.
**Never assign `facetKeeper` to a person or another account**: whoever holds it reads everything
in the tenant, in every room.

**Invited agents and channel readers**: since 0.8.0 the readers are the holders of the seat
`readers` of the channel's room, seated only through `setChannelReaders`; an agent a person invited
seats and unseats no one (`object.not_found` for the holder, or `dms.channel_managed`). Do these
steps as a person. (Up to 0.7, with kernel 0.13.0-alpha.2 and later, such an agent could neither
link nor remove a reader nor delete or give up a channel that had readers.)

**Who a profile is meant for** (`assign`, since 0.6.0-alpha.4; a hint for user interfaces, the
kernel does not enforce it): the deprecated `channelReader` and `sourceReader` are `data`; up to 0.7
the module assigned `channelReader` from a channel's readers, never by hand, and since 0.8.0 no one
assigns either (seat readers at the channel's room instead; `readsChannel` is the seat's profile); `renderer`,
`unpacker`, `readsEInvoices`, the deprecated `einvoiceReader` and `importer` (drones and importers) and `keeper`, `roomMaker`, `readerGrantor` and
`facetKeeper` (the module's carriers) are `account`; every other profile is for persons. A generic user administration
offers only the profiles for persons.

**Assignments at a room and the records.** An assignment that names a room lets all rights of the
profile act there. The records lie in `dms-work`, directly below the root room: a `clerk`,
`renderer` or `unpacker` assigned at another room (also at `dms`) does not reach them. Such a
clerk does not read the records; `retry` still works for documents in its rooms, `sweepRecords`
only when assigned at `dms` or above. Renderers and unpackers need the records: assign them
without a room, or at the root room.

### Starting work again

A clerk has a document rendered again with `POST /v1/modules/dms/ops/retry` and `{"id": "<document
id>", "what": "render"}`, and an archive unpacked again with `"what": "unpack"` (repeat while the
answer says `more: true`; at most 50 parts go per call). The clerk must be a clerk in a room of the
document. `retry` also gives a document without a record one: documents stored under 0.5.0-alpha.1
have none and stay out of the work lists until they get new content or `retry`. While a renderer or
unpacker holds the lock on the record, `retry` fails with `lock.held`; try again when the lock is
released. Frozen images and parts are kept; the loose images and parts of a frozen document are
replaced like any other. Records that 0.5.0-alpha.2 to alpha.4 marked `imagesPending`, and frozen
archives they closed with the note `frozen`, are caught up the same way. After redacting a document's content or `md`, call
`retry` as well: redacting runs no hooks of the module. Records of documents deleted without hooks
are cleared with `sweepRecords` (`{}` first, then `{"after": "<next>"}` until the answer has no
`next`), by a clerk in the module room; it also deletes loose images and parts whose whole is
gone. Nothing schedules it: a clerk, an agent or the operator's periodic job calls it. When a call
answers `dms.sweep_locked` (a drone works on that document), call again with the same `after` a
few times, then go on with `params.next` (or the same `after` and `skip: true`); the document is
settled in the next full pass. `skip` applies only to the last part (`pending:`) and is ignored
elsewhere. Two records of the same kind of one document whose link to it was ended are not
relinked and come up in every sweep; `retry` on the document deletes the second, and the next
sweep relinks the one left. Details:
[../developer/operations.md](../developer/operations.md#retry).

**Direct assignments of `readsEInvoices`.** The profile's rights name no room, because it is the
profile of a seat (the kernel refuses a fixed room there). So only an assignment with a room
given reads: at the module room `dms` it covers every channel `dms` made (their rooms lie below
it; an adopted channel's room lies in its module and needs the seat or an assignment there), at a
channel's room that channel. The kernel treats an assignment at the root room without a room
given as "each right at the room the profile names", which for this profile is nowhere: that is
what `POST /v1/assignments` makes at the root (with `room` left out or set to the root's id) and
what the `profiles` of `POST /v1/drones` make. Such an assignment reads nothing. For a new drone,
create it without this profile (or with it, to no effect), then seat it at `einvoiceProcessor` of
each channel room, or assign `dms:readsEInvoices` with `room` set to the module room.

**After the update to 0.8.0-alpha.5: invited agents.** The update converts the retired profiles
itself (see [../operator/README.md](../operator/README.md#upgrading-to-080-alpha5)), except the
copies of invited agents, which only the inviting person (or a tenant administrator, or the
kernel) may change. An invited agent that held `dms:sourceReader` outside a channel's room has
read nothing there since 0.7.0-alpha.12, and keeps reading nothing. The inviting person gives it
what it needs with `POST /v1/agent-invitations/{id}/assignments`: `dms:reader` at the room, or
`dms:readsChannel` at a channel's room (an invited agent cannot hold a seat).

**Reading e-invoices** (since 0.7.0-alpha.15, first form). A channel whose `einvoiceDetection` is
`true` (set with `createChannel`, or changed at the channel by a channel admin; at an adopted
channel by its module) has the e-invoices in its documents read by an agent that holds the seat
`einvoiceProcessor` of the channel's room (`dms:readsEInvoices`, since 0.8.0; up to 0.8.0-alpha.4
the seat `einvoice`; or that profile assigned directly with the room given, or the deprecated
`dms:einvoiceReader` where it is still assigned): each new content of the media type `application/xml`, `text/xml` or
`application/pdf` gets the work. It is off by default. **Turn it on only with an e-invoice agent
running** and seated or assigned at the channel's room: otherwise the work waits at every such document, and
a document cannot be frozen while it waits. Work the agent cannot reach (a document a clerk started
with `retry` outside the agent's rooms), or that should not be done, a clerk takes off with
`dismiss` and `"what": "einvoice"`. Turning
it on does not reach documents stored before: a clerk starts them one by one with `retry` and
`"what": "einvoice"`. Turning it off stops only new content; work already attached stays until the
agent finishes it. The agent writes what it reads into the module that keeps invoice data; `dms`
keeps only the last outcome (`dms:EInvoiceLog`: `found`, `none` or `failed`). A reading that failed
for good stands in the kernel's failure list (context `dms:einvoice`).

A rendering or unpacking given up can also be accepted as it is with `dismiss` (since
0.6.0-alpha.4, see [Tasks](#tasks-since-060-alpha3)).

**New content while a drone works** (since 0.6.0-alpha.5). Uploading a new version of a
document's content goes through also while a renderer or unpacker works on the document. The
document then carries `contentPending` (the new media type) until its records caught up: the drone
on the earlier version stops, and the next drone takes the document with the new content, also
when the earlier one crashed (once its lock expires). A clerk's `retry` catches the records up at
once. Records of a kind the new media type no longer has go with `sweepRecords` (its last part)
or the step `contentPending` of `upgradeStock`, which also empty the mark once no record is left
on earlier content; a rendering or unpacking of such a record that was given up loses its task
(`dms:preparationResponsible`) with that record, at the next sweep or upgrade run (not at the
upload itself: the upload never writes a record a drone may hold). An unpacking record whose archive is none any more but
still has parts is set `stale` for a clerk's `retry` (`what: "unpack"`), which clears the parts.
Only the module sets or empties `contentPending` (`dms.document_managed` for anyone else).

**Known limit:** when an archive's unpacking record is gone (deleted, or never made) and content
that is not an archive replaces the archive's, the parts of the earlier content stay and nothing
marks them `stale`. A clerk runs `retry` with `"what": "unpack"` on the document to clear them.

### Filing documents into rooms

`POST /v1/objects/{id}/move` and `place`, `remove` or `move` in orders need the kernel's rights
`place` and `remove`. No profile for people has them, so a clerk gets `rights.denied` there; the UI
has nothing for filing yet. A clerk files documents with the operation
`file` (`POST /v1/modules/dms/ops/file` with `{"id", "room", "from"?}`): the caller must be a clerk
in the target room (and in `from`), and for a document that is not frozen also able to write it.
The module asks "is the caller a clerk in this room" as the right to create binders
(`create@dms:Binder`) there. A profile of another module that may create documents but not binders
therefore cannot use `file`. A clerk who may not read every room of a document can still file it;
taking a document out of a room (`from`) takes it away from the readers of that room. The rooms
of channels and scan sources and `dms-nobody` are refused, also as `from`. A frozen document takes its loose
images and parts along: the caller must be able to write them, which a clerk in a room the
document lies in already can; `file` aligns up to 50 of them and answers `more` when some are
left, and `alignRooms {"id"}` aligns the rest. Loose objects are not frozen: a clerk in one of
their rooms may change and delete them. Room ids come from the kernel:
`GET /v1/rooms` names the module rooms and `root`, `GET /v1/rooms/{id}/children` lists the rooms
below one.

**A document of a channel always stays in the channel's room.** The placement rule
`documentsAtChannel` holds every document with `channel` in that channel's room. `file` (also with
`from`) and the kernel's `move` therefore only add another room: the document lies in both rooms
afterwards, and the channel's readers keep reading it. This is by design. Only a module that adopted
the channel can take a document out of it, with `releaseFromChannel`.

## Scan sources

Since 0.7.0-alpha.3 a scanner or watched folder is a channel of kind `scanner`, like any other
channel; the scan source of earlier versions (`dms:ScanSource`) is deprecated and only read. Each
scan source of 0.5 became a channel with the same id in 0.6.0-alpha.1 (below), so its id, room,
readers and documents stay as they are.

1. A `channelAdmin` creates the channel with `createChannel`
   (`{name, kind: "scanner", location?, description?}`), which also creates its room directly
   below the module room and answers its id as `room`. `location` is shown only; credentials never
   belong there, they stay in the importer's configuration. The former operation
   `createScanSource` is gone.
2. **Seat the readers at the channel's room** (since 0.8.0): the channel's room has the kind
   `dms:channel` with the seats `recipients` and `einvoiceProcessor` (up to 0.8.0-alpha.4
   `readers` and `einvoice`; the update moves their holders, and `setChannelReaders` accepts
   `readers` as an alias in 0.8.0-alpha.5). A channel admin seats each account or
   group with `setChannelReaders {room, seat: "recipients", holder, change: "seat"}` (and unseats it
   with `change: "unseat"`); the holder gets the profile `dms:readsChannel` at the room. Only the
   module seats; an administrator who may grant memberships at the room can also unseat, and a
   holder may leave on its own. The seat
   `einvoiceProcessor` (profile `dms:readsEInvoices`, accounts only) is granted directly. An agent a person
   invited seats no one. `channelReaders` shows the seat's holders and cannot be linked any more.
   Up to 0.7 readers were linked at `channelReaders` and the module's carrier `readers` made
   assignments of `dms:channelReader`. The update to 0.8 seats them by itself (lifecycle hook
   `upgradeChannels`) and keeps exactly who reads at a channel's room: nobody loses reading,
   nobody gains it (a `dms:sourceReader` elsewhere becomes a `dms:reader`, see below). Every
   holder of an assignment of `dms:channelReader` (made by the module or by hand) at the
   channel's room holds the seat afterwards (on an update from a version before 0.7.0-alpha.12
   also of `dms:sourceReader` made by the module or by hand, which granted reading to every
   holder until then), and
   those assignments end once the seat is held, so no reader loses access in between. Groups stay
   groups. A reader only linked at `channelReaders` or listed at a scan source, without a reader
   assignment of its own at the room, is not seated (it may still read through a group): **review the links before the update** and seat
   such a reader by hand afterwards if it should read. Left for an administrator: such
   assignments of another origin (the copy of an invited agent, a rule), every
   `dms:sourceReader` on an update from 0.7.0-alpha.12 on (it grants nothing), with the
   profile's own rooms, with more than one room, at a frozen room, at a room that is no channel room
   the module made (except a `dms:sourceReader` on an update from before 0.7.0-alpha.12, see
   below), or of a holder that does not fit the seat (one the module cannot read, a
   deactivated account, an invited agent's account, a seat group, or one the seat did not take).
   Such a holder keeps reading
   through its assignment until an administrator ends it (unseating does not end it;
   `deleteChannel` ends the module's own ones at the channel's room). **Do not assign
   `dms:channelReader` by hand after the update;** seat readers with `setChannelReaders`. Such an
   assignment grants reading past the seat and is missing from `channelReaders` until the next
   update of `dms` to a higher version converts it (a sync of the same version runs no update).
   The update's own counts show in the sync report on kernel 0.13.0-beta.7 and later (feature
   `hook-report` in `GET /v1/version`; the hook's `report`, since dms 0.8.0-alpha.7, counts
   without ids), and nowhere on an earlier kernel: find the holders themselves as the assignments of `dms:channelReader` or
   `dms:sourceReader` still there after the update (`GET /v1/types/base:Assignment/objects?where=profile
   in ('dms:channelReader', 'dms:sourceReader')`); seat their holders by hand where they belong,
   then end the assignment.
   **A `dms:sourceReader` outside a channel's room** (an assignment without `profileRooms` at the
   root, the module room or another room, made by the module or by hand, for example by hand at
   the root room under 0.5, where it read every document of the tenant) becomes, on an update from a version before 0.7.0-alpha.12 (since
   0.8.0-alpha.3), an assignment of `dms:reader` of the same holder at the same room, then the old
   one ends. `dms:reader` reads documents, images, scan sources and binders there. Coming from 0.5
   or 0.6 (the old profile read documents, images and scan sources) the holder gains binders;
   coming from 0.7.0-alpha.3 to 0.7.0-alpha.11 (it read documents, images, channels, channel faults
   and refused cases) it gains scan sources and binders and no longer reads channels, channel
   faults and refused cases through it: assign what it needs. A deactivated account gets it too,
   as it held the old one. Kept with the reason, for you: a holder the module cannot read, an
   invited agent's account, another module's agent or drone account and a seat group (the kernel
   would refuse them the assignment). A frozen assignment, one of another origin and one at a
   frozen room are left. Up to 0.8.0-alpha.2 these
   assignments were left and granted nothing under 0.8: after such an update, check for
   `dms:sourceReader` still there and assign `dms:reader` (or seat the holder) by hand.
   An assignment of `dms:sourceReader` with `profileRooms` (what `POST /v1/assignments` makes at
   the root without a room) acted at the profile's room `dms-nobody` and read nothing: it is left
   as it is, a dead assignment, until a later version retires the profile. The update's counts
   (`readers.converted`) show in the sync report on kernel 0.13.0-beta.7 and later (feature `hook-report` in `GET /v1/version`): find what is left as the assignments of `dms:sourceReader` still
   there (`GET /v1/types/base:Assignment/objects?where=profile = 'dms:sourceReader'`).
3. The importer agent gets `dms:importer` and calls `import` with `channel` set to the id of the
   channel (for a scan source of an earlier version: its id, the same object). The document is
   created in the channel's room. Imports into one channel run one after the other. A file
   imported twice is stored twice, the second document pointing to the first with `duplicateOf`.
   The former parameter `source` is refused with `dms.bad_params` since 0.7.0-alpha.3: switch
   scanner stations to `channel` before the upgrade (see
   [../operator/README.md](../operator/README.md#upgrading-to-070-alpha3)).
4. A `clerk` files documents into further rooms with `file`; they stay in the channel's room as
   well (the module's filing rule holds a document of a channel in the channel's room while its
   `channel` is set). A document goes into a binder through the binder's reference `items`
   (writing the binder, reading the document; also a frozen document), not through `file`.

**The deprecated profiles `dms:sourceReader` and `dms:sourceAdmin`.** (What follows on
`upgradeStock`, its step `sourceAssignments`, its named filter and `deprecatedProfiles` describes
the versions up to 0.7; since 0.8.0 they are gone, and the update to 0.8 converts the assignments
of `dms:sourceReader` (made by the module or by hand) only from a version before 0.7.0-alpha.12,
see "Seat the readers at the channel's room" below.) Up to 0.7.0-alpha.2 the
readers of a scan source held `dms:sourceReader` at its room, and `dms:sourceAdmin` was the former
name of `dms:channelAdmin`. Both stay declared in 0.7.0-alpha.3 with the rights of
`dms:channelReader` and `dms:channelAdmin`, so that no reader loses access to documents with the upgrade (a holder of `dms:sourceReader` at the room of a scan source frozen before 0.6.0, which never became a channel, no longer reads that scan-source object unless it holds `dms:reader`); do not
assign them. The step `sourceAssignments` of `upgradeStock` replaces every assignment of
`dms:sourceReader` at the room of a channel by `dms:channelReader` (the holder is named as a
reader of the channel); it leaves, and lists as unmigratable, the assignments of
`dms:sourceAdmin`, those of `dms:sourceReader` elsewhere, and those of another origin (the copy of
an invited agent, a rule), which only their person, a tenant administrator or the kernel may end. Replace these by hand: assign
`dms:channelAdmin` (at the module room `dms`) instead of `dms:sourceAdmin`, and name the holder of
a `dms:sourceReader` at another room where it belongs, then end the old assignment
(`DELETE /v1/assignments/<assignment id>`). All assignments of both profiles are those the module's
named filter `dms:upgradeSourceAssignments` (on `base:Assignment`) finds; `unmigratableIds` and
`deprecatedProfiles.ids` list only the first 50 the calling account can read.

**Since 0.7.0-alpha.12 both profiles are empty: never assign `dms:sourceReader` or
`dms:sourceAdmin`.** An assignment of them reads and administers nothing, so a holder of
`dms:sourceAdmin` without `dms:channelAdmin` no longer administers channels; assign
`dms:channelAdmin`, name a reader at the channel, or assign `dms:reader` instead. Up to 0.7 the last answer of `upgradeStock` counted what was
left of both (`deprecatedProfiles: {sourceReader, sourceAdmin, ids?}`; `ids` are the first 50 the
calling account can read); end those assignments. Both profiles stay declared, without rights: a
module that stops declaring a profile leaves its last rights in force in the kernel, so they are
not removed.

**Warnings for this version:**

- **An assignment of `channelReader` without `room` reads nothing.** It acts at the placeholder
  room `dms-nobody`. The module always names the channel's room.
- **Never put anything into `dms-nobody`.** The module keeps the room empty: none of its code puts
  anything there, and `file` and `import` refuse it. That is a rule of the module, not a lock of the
  kernel: the module's carrier and `clerk` hold their rights at the root room, which includes
  `dms-nobody`, so a clerk could still create a document there through the kernel's API or a view.
  Whatever lies in `dms-nobody` is read by every account with an assignment of `channelReader`
  (or the deprecated `sourceReader`) without a room. If something ends up there, `file` cannot
  take it out (it refuses `dms-nobody` as `from`): a clerk deletes it, or an account that holds
  `place` and `remove` on `*` or on one type the object was created with (`dms:Document`; since
  kernel 0.13.0-beta.3 attached types such as an old record go along) moves it; in practice the
  tenant administrator holds them. The call is `POST /v1/objects/{id}/move` with
  `Content-Type: application/json` and `{"room": "<room id>", "from": "<dms-nobody id>"}`.
- **Never put anything but the records into `dms-work`.** The module keeps only its records and
  the failure marks of `upgradeStock` (`dms:UpgradeFailure`) there,
  and `file` and `import` refuse it. As with `dms-nobody` this is a rule of the module, not a lock
  of the kernel: a clerk at the root room could create a document there through the kernel's API.
  Whatever lies there is read by every account that reads the records there (clerks at the root
  room, renderers, unpackers). Delete it, or move it out as described for `dms-nobody`.
- **Readers read what lies in the channel's room.** Documents imported into the channel stay
  there (`file` refuses the channel's room as `from`), so a clerk can file them into further
  rooms but not take them away from the readers. Documents of a scan source that lie elsewhere
  (filed out under 0.4.3) are not read by them.
- **Frozen documents of a scan source** stored before 0.6.0 keep only `source`, which points to
  their channel (the same object); readers of the channel follow it there. A scan source frozen
  before 0.6.0 never became a channel and takes no imports (`dms.bad_channel`): create a new
  channel for that scanner.

## Channels after the upgrade to 0.6.0-alpha.1

Each scan source becomes a channel of kind `scanner` with the same id when the tenant syncs; the
module answers `module.upgrade_pending` until that is done. A frozen scan source stays as it is
(the kernel reports it as an unmet requirement) and takes no more imports (`dms.bad_channel`):
create a new channel for that scanner and give the importer its id. After the sync, a clerk in the
module room runs `upgradeStock` once more, so that older documents show at their channel. The
view `channels` replaces `sources` (gone since 0.7.0-alpha.3). `dms:reader` no longer reads
channels (they carry the ingesters' error texts and refused items): give `channelReader` at a
channel's room or `intakeResponsible` to those who look after channels.

A channel's room and readers are its ends `channelRoom` and `channelReaders`; the upgrade links
them from the scan source's `room` and `readers`, which decide nothing.
Only the module links or unlinks a channel's room (`dms.channel_managed` for anyone else): make
channels with `createChannel`, not by creating `dms:Channel` objects directly, which get no room
and take nothing. Readers are named by channel admins.

## Tasks (since 0.6.0-alpha.3)

The module hands the work of its three responsible roles to the module `tasks` (0.7.0-alpha.11 or
later, which the tenant must have): it attaches a task (`tasks:Task`) to the object that needs a
person and takes it off when the need is gone. A task names a **role**, not a person:

| Task | Role | Attached to | Subject (example) | Taken off when |
|---|---|---|---|---|
| a channel made by `dms` is failing (its fault counts three error reports in a row) | `dms:intakeResponsible` | the channel | `Channel "Scanner 2" failing since 2026-12-18T10:00:00Z; 4 errors in a row, last imap.auth at …` | the fault ends: the channel works again (`reportChannel` with `ok`, or an `import` that stores its document) or someone calls `resolveChannel`; also while the channel is `paused` or `retired` (`setChannelState`; `active` again brings the task back while the fault stands). Up to 0.6.0-alpha.5 also `setChannelState` with `active` |
| a rendering given up (the last stage failed three times) | `dms:preparationResponsible` | the document's rendering record | `Rendering of document <id> given up: stage docling failed 3 times` | `retry`, `dismiss` (since 0.6.0-alpha.4), a later success, `md` written another way, or the record goes with its document |
| an unpacking given up (failed three times) | `dms:preparationResponsible` | the archive's unpacking record | `Unpacking of document <id> given up: failed 3 times` | `retry`, `dismiss` (since 0.6.0-alpha.4), a later success, or the record goes with its archive |
| an object `upgradeStock` passes over for good (failed three times) | `dms:stockResponsible` | the failure mark | `Stock upgrade passes over <id> in step binders after 3 failures: rights.denied` | `retryFailed`, `acceptFailure` (since 0.6.0-alpha.4), or the mark is deleted |

Subjects name ids, never a document's title or file name: a task may be read by people who may not
read the document. The subject of a failing channel follows each error report. Retiring a channel
while it fails takes its task off: a retired channel needs no one.

**Faults and refused items** (since 0.7.0-alpha.1). What goes wrong at a channel lies in two types
of their own on it, which the module writes:

- `dms:ChannelFault`: the stream reports errors (the last error's code and text, since when, how
  many in a row). It comes with the first error report and goes when the stream works again or
  someone calls `resolveChannel {channel}`. The view `dms:channelFaults` lists the channels that
  have one.
- `dms:RejectedCases`: items the system refused for good (a message naming an object the importer
  cannot read, say). They **stay when the stream works again**, until a person has looked at them:
  `intakeResponsible` or a channel admin clears them by removing the type from the channel (or
  emptying `cases` and setting `open` to 0). The view `dms:rejectedCases` lists them. An open
  intake task keeps naming the refused items in its subject until the channel's next report.

The state `failing` is gone: a channel with errors stays `active` and carries a fault. Channels
`failing` under an earlier version become `active` with a fault through `upgradeStock` (step
`channelFaults`) or at their next report. A channel adopted from another
module gets no task of `dms`: the module that owns it runs its process and may attach its own task.
`dms` has no operation to give up an adopted channel. While a fault or refused items are attached,
the kernel refuses to detach `dms:Channel`. Someone with `dms:intakeResponsible` (or a channel
admin) first stops the ingester, resolves the fault (`resolveChannel`) and removes the refused
items; then the owning module detaches `dms:Channel` or deletes its object. The ingester is
stopped first because `reportChannel` still attaches a fault or refused items on a paused or
retired channel. Deleting the object needs `delete` on `*` in its rooms, or else `delete` on every type it carries, so a module that holds `delete` only on its own types cannot delete it either while a fault or refused items are attached.

**Known limit:** a channel on another module's object (for example a mailbox) that lies in a room
outside the module's rooms gets no intake task when it fails, because the module's carrier may not
attach `tasks:Task` there. Error counting, the fault and the channel views work as usual;
find such channels in the view `dms:channelFaults`. A kernel change is planned to lift this.

**Only the module's own role is the module's.** A task part whose role is not the one of its kind
(another module's, one attached by hand, or one whose role someone changed) is left as it is,
nothing is attached beside it (an object has one task part), and `upgradeStock` counts it
(`tasks.foreign`). The same for a task someone gave a parent, subtasks or a recurrence. A channel
made by `dms` that carries such a task cannot be deleted with `deleteChannel`
(`dms.foreign_task`): whoever attached the task takes it off first.

**Who sees them, and how far the rights reach.** Assign the role profiles as before; each now
reads and writes the tasks where its objects lie:

- `intakeResponsible` in `dms`, which includes the rooms of channels below it. There it reads and
  writes every task part, also one another module or a person attached to a document lying in a
  channel's room, not only those of failing channels.
- `preparationResponsible` and `stockResponsible` both in `dms-work`. Each reads and writes the
  other's tasks as well: only the named filters below separate them, not the rights. Give both
  roles to people who may see the other's work.

Holders find their tasks in the views "Open" and "By role" of the module `tasks`, and through the
named filters of `dms`: `@dms:intakeTasks`, `@dms:preparationTasks` and `@dms:stockTasks` (each
lists the open tasks of its role, as the named filter `@tasks:open` of `tasks` says: neither
`done` nor `cancelled`), for example
`GET /v1/types/tasks:Task/objects?where=@dms:intakeTasks`.

**Deleting an object with a task.** Deleting an object that carries a task part needs `delete` on
`tasks:Task` too. The module's carrier has it; a person who may delete a record or a failure mark
but holds no `delete` on `tasks:Task` there gets `rights.denied` for one that carries a task. Use
`retry`, `retryFailed` or `sweepRecords`, which delete as the module.

**When a task cannot be taken off.** Two cases make taking a task of `dms` off fail, and with it
the write that settles its object (the channel's report, the rendering's result, `retryFailed`):
a task from before `tasks` 0.7.0-alpha.5 that still has a parent, subtasks or series links the
module cannot see, and, until kernel 0.12.9, a task another module's reference is linked to.
`upgradeStock` shows such tasks as failure marks of its step `tasks`. Whoever made the links ends
them; then repeat the call.

**No assignee and no due date.** Until the kernel lets a view filter on the profiles a person
holds, the module sets neither `assignees` nor a due date on these tasks; a holder of the role may
assign one to a person through `tasks`. **Nobody closes these tasks**: from `tasks`
0.7.0-alpha.8 on, `done` and `cancelled` on a task with a role are refused
(`tasks.status_reserved`). A holder works on the task (`in_progress`, `waiting`, notes) and fixes
the cause; the module takes the task off once the object is settled, and a later problem of the
same object gets a fresh, open task. Since 0.6.0-alpha.4 a task closed under an earlier `tasks`
while its object is still open is opened again (`open`), and comes off the same way.

**Accepting a problem without fixing it** (since 0.6.0-alpha.4). Each task has an operation that
settles its object and so takes the task off, without fixing the cause:

- a failing channel: `resolveChannel {channel}` (since 0.7.0-alpha.1: the fault is declared
  resolved; a new error starts a new one), or `setChannelState` with `paused` (to look at it
  later) or `retired` (the channel is given up), for `intakeResponsible` or a channel admin;
- a rendering or unpacking given up: `dismiss {id, what, note?}` (`id` the document's, `what`
  `render` or `unpack`), for `preparationResponsible` or a clerk in a room of the document. The
  record is closed as `skipped` with the note `dismissed`, the caller's note and the flag
  `dismissed`; the document stays without text, or without its parts, until someone runs `retry`;
- a final failure mark: `acceptFailure {id}` (`id` the mark's), for `stockResponsible` or a clerk
  in the module room. The mark stays, with `acceptedAt`, and the named filter
  `@dms:acceptedFailures` lists such marks: the upgrade keeps passing the object over
  and counts it in `failed`, until a run with `retryFailed` deletes the marks and tries again.

Who dismissed or accepted, and when, is in the object's version list
(`GET /v1/objects/<record or mark id>/versions`: `at` and `account` of each version; for these
operations `account` is the person who called them). Reading it needs `history`: on the records
`preparationResponsible` has it, on the marks `stockResponsible` and `clerk` (since
0.6.0-alpha.4). The list cannot be filtered by account.

**After the upgrade** to 0.6.0-alpha.3, a run of `upgradeStock` gives what is already open its task
(see [../operator/README.md](../operator/README.md#upgrading-to-060-alpha3)).

## Rooms

The module owns three rooms:

- `dms`: documents imported without a room, and the rooms of channels, lie there. Rights
  limited to `dms` reach the rooms below it, not the rooms of other modules.
- `dms-work`: the work room; only the records of rendering and unpacking and the failure marks of
  `upgradeStock` (`dms:UpgradeFailure`, see
  [../operator/README.md](../operator/README.md#upgrading-from-04)) lie there, created and deleted
  by the module. Nothing else belongs there; `file` and `import` refuse it.
- `dms-nobody`: an empty placeholder room, the fixed room of `channelReader` and `sourceReader`
  (see the warnings above).

Documents may lie in several rooms, also in the rooms of other modules: a mail attachment lies
where its mail lies. `file` refuses `dms-nobody`, `dms-work` and the rooms of channels as targets: a
document comes into a channel's room only through `import` with `channel`.

## Protected rooms (since 0.8.0-alpha.4)

The kernel can protect a room against writing. Reading, earlier versions and `derive` stay
possible there: renderers and unpackers still read documents and derive texts from them, and a
render whose record lies in an unprotected room still comes through. What writes in the room is
refused with `room.protected`, which names the protecting room (`params.room`): filing into or out
of it, importing into a channel there, setting a channel's readers, deleting a channel, and
writing a document, record or work type whose every room is protected, or that the kernel marks
write-protected (kernel 0.13.0-beta.7: its own placements all lie in protected rooms, whatever
room its whole or a placement rule adds; otherwise one that also lies in an unprotected room is
written through that one).

An update of the module passes over protected channel rooms, instead of failing: their readers
are not moved to the seat `recipients`, holders of the former seats are not moved to the new
ones, and a protected room gets no kind. After the protection is
lifted, run `upgradeStock` (see
[../operator/README.md](../operator/README.md#upgrading-to-080-alpha4)): its steps
`catchUpChannels`, `catchUpSeats` (since 0.8.0-alpha.5) and `catchUpReaders` catch up what the update passed over, and, as every update
does, seat the holders of hand-made `dms:channelReader` assignments at channels' rooms and end
those assignments. A room that got no kind gets it at the module's next activation or update, or,
on kernel 0.13.0-beta.7 and later (feature `room-kind-later` in `GET /v1/version`), from a run of `upgradeStock` with
`roomKindLater: true` once its protection is lifted; its readers keep their former assignments
until then.

## Deleting a scan source or channel (since 0.6.0-alpha.2)

`channelAdmin` calls `deleteChannel` with `{id}` for a channel the module made, also a scan source
of an earlier version (`deleteScanSource` is gone since 0.7.0-alpha.3); the profile does not delete
channels directly, and a channel with
readers is refused for a direct delete (`dms.channel_managed`). Readers are named only on channels
whose room the module made; a channel another module adopted (a mailbox) has no readers here: its
own module answers who reads it, and deletes it. It ends the readers' links and with them the assignments the module
made, then deletes the channel and its room in one order. A channel from which documents came is
refused with `dms.source_in_use`: file or delete its documents first. An assignment made by hand at
the room, or anything else left there, makes the kernel refuse the deletion: end it and call
again. Since 0.7.0-alpha.5 a channel the module made that carries a type of another module (that
module's carrier attached it) answers `dms.channel_foreign_type` (409, naming `type`): the module
may neither detach nor delete that type. A tenant administrator detaches it from the channel, then
calls `deleteChannel` again. Such a type gives the other module no hold on the channel:
`adoptChannel` refuses every channel the module made (`dms.bad_params`, `param` `id`).
