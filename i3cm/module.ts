import type { ProfileDef, FilterDef, CarrierDef, OperationDef, HookDef, RoomKindDef, FolderTypeDef } from "@i3cm/lib";

/**
 * Requires kernel 0.13.0 (a pre-release 0.13.0-alpha.1 counts as 0.13.0): transaction hooks
 * (`checkArchives`), work types that hold an object open for freezing (`@noFreeze` on
 * `dms:UnpackPending`) and processing types with failures counted by the kernel (`@retries`,
 * `dms:UnpackPendingFailure`).
 * Since kernel 0.12.7: a facet added to a type with objects is checked only where an order
 * changes the object's types (`dms:ScanSource` required `dms:Channel` from 0.6.0 to
 * 0.8.0-alpha.4; no longer, so that it counts as the original type of a channel made from a scan
 * source, which deleting the channel needs).
 * Since 0.7.0-alpha.16 the code asks the kernel what stands in the way of a delete (`blockers`,
 * WIT `i3cm:module@0.13.0`), which kernels from 0.13.0-beta.1 offer; since 0.7.0-alpha.20 it marks
 * references `@weak`, which kernels from 0.13.0-beta.2 honour; since 0.7.0-alpha.23 it relies on
 * the rule of kernel 0.13.0-beta.3 for moving an object (`place` and `remove` on `*` or on one type
 * the object has carried since its creation; types attached later, facets and failure types go
 * along without a right of their own, so `@movesWithHost` is gone from the module's facets):
 * `minKernel` names that pre-release (the kernel compares in SemVer order and refuses the package
 * on an earlier one with `module.kernel_too_old`). `kernelFeatures` names what the module relies on by the kernel's
 * feature names (`GET /v1/version`): `blockers` (the host function and references that protect
 * their target), `clone` (the hook `onCloned` and the clone marks of its types) and, since
 * 0.7.0-alpha.20, `weak-references` (`@weak` on the readers of channels and scan sources, on
 * `concerns`, and on the links of records and loose objects to their document: the kernel ends
 * them when the target is deleted, and they protect nothing); a kernel that lacks one refuses the
 * package with `module.kernel_feature_missing`.
 * Since 0.8.0 the module relies on the kernel's rooms with kinds, seats and folders: the rooms of
 * its channels have the kind `dms:channel` with the seats `recipients` and `einvoiceProcessor`
 * (`roomKinds`; up to 0.8.0-alpha.4 `readers` and `einvoice`),
 * `dms:Binder` is a folder type (`folderTypes`, `extends base:Folder`), `channelReaders` is derived
 * from the seat (`@seat`, read with the host functions `seat-holders` and `may-caller`), and
 * `intoBinder` is called by the kernel only (`kernelOnly`). The kernel features `room-kinds`,
 * `seats` and `folders` gate this, and `folder-supertype` the move of existing binders (the
 * module sync adds `base:Folder` over `dms:Binder` and moves their name and items), and
 * `query-room` the query of a room's assignments in `deleteChannel`: a kernel
 * without them refuses the package. Since 0.8.0-alpha.4 the module asks whether a room is
 * protected against writing (host function `room-protection`, kernel feature
 * `host-room-protection`): it answers the kernel's `room.protected` where its own checks would
 * refuse a write in a protected room, and the update passes over protected channel rooms.
 * `minKernel` names 0.13.0-beta.6, the first kernel release with that function (and the first with
 * every feature above). Not used yet, because the kernel does
 * not offer it: hooks on `place` and `remove` (the guard `guardPlacement` is written but not
 * declared; moves past `file` follow the kernel's rights alone, as up to 0.7) and uploads into
 * folders (`intoBinder` is declared, the kernel does not call it yet).
 * Requires the module `tasks` 0.7.0-alpha.11 or later (the attribute `role` of `tasks:Task`, set
 * only by the carrier of the module whose type the object carries, and its checks right after
 * each operation; the named filter `tasks:open` without `done` and `cancelled`; the refusal of
 * links under a task with a role): the module attaches `tasks:Task` to channels with a fault, records
 * given up and final failure marks. The kernel's module declaration has no field for the smallest version of a required
 * module; the release notes name it.
 */
export const module = { name: "dms", requires: ["base", "tasks"], mandatory: true, version: "0.8.0-alpha.7", minKernel: "0.13.0-beta.6", kernelFeatures: ["blockers", "clone", "weak-references", "room-kinds", "seats", "folders", "folder-supertype", "query-room", "get-with", "host-room-protection"] };
/**
 * `dms`: the module room. `dms-work`: the work room; only the records of rendering (and of
 * unpacking, from versions before 0.7.0) and the failure marks of `upgradeStock` lie there (a second room under the root room until the
 * kernel knows room paths such as `dms/work`). `dms-nobody`: an empty placeholder room, the fixed room of the deprecated
 * `channelReader` and `einvoiceReader`, so that an assignment of them without a room reads nothing; it is retired
 * together with them. No code of the module puts
 * documents into the work room or the placeholder room, and `file` and `import` refuse both.
 */
export const rooms: string[] = ["dms", "dms-work", "dms-nobody"];
export const profiles: ProfileDef[] = [
  /**
   * Reads documents, images and binders everywhere. `dms:ScanSource` stays readable (deprecated, no
   * longer created): a frozen document of an earlier version shows its scan source through `source`,
   * and a scan source frozen before 0.6.0 never became a channel.
   */
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:ScanSource", "dms:Binder"], room: "root" } ] },
  /**
   * Files documents; edits and deletes images but creates none (the renderers' images are
   * created by the module); reads the records of rendering and unpacking and starts the work again
   * through the operation `retry` (no write right on records). Places documents in rooms and
   * moves them through the operation `file` (no `place` or `remove` of its own); reads rooms, so
   * that the module can ask whether the account is a clerk in a room.
   */
  { name: "clerk", includes: ["dms:reader"],
    selfService: "administers all documents and their images; reading follows rooms: a document is read by the readers of a channel while it lies in the channel's room, and filing it into another room with dms:file opens it to that room's readers by design",
    rights: [
    { sign: "+", art: ["write", "create", "delete"], types: ["dms:Document", "dms:Binder"], room: "root" },
    { sign: "+", art: ["write", "delete"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" },
    /**
     * the unpacking of an archive: to do, its failure, the last one that came through. `delete`:
     * deleting a document checks every explicit type it carries, so a clerk who may delete an
     * archive needs it on all three; with it a clerk may also resolve the failure of such a
     * document in the kernel's failure list (`retry`, `discard`), which is intended
     */
    { sign: "+", art: ["read", "delete"], types: ["dms:UnpackPending", "dms:UnpackPendingFailure", "dms:UnpackLog"], room: "root" },
    /** the reading of an e-invoice, as for unpacking: deleting a document checks all three */
    { sign: "+", art: ["read", "delete"], types: ["dms:EInvoicePending", "dms:EInvoicePendingFailure", "dms:EInvoiceLog"], room: "root" },
    /** `history`: who accepted a failure, and when, is in the mark's version list */
    { sign: "+", art: ["read", "history"], types: ["dms:UpgradeFailure"], room: "dms-work" } ] },
  /**
   * Deprecated since 0.8.0, do not assign: replaced by `readsChannel`, the profile of the seat
   * `recipients`. It keeps its rights until it is retired, so that the assignments of earlier versions
   * read on until the upgrade hook `upgradeChannels` has seated their holders at the seat `recipients`
   * of the channel's room and ended them (an assignment it cannot convert is left for an
   * administrator). This version still declares it, deprecated, as it does the profiles
   * `sourceReader`, `sourceAdmin`, `einvoiceReader` and the room `dms-nobody`. Read the
   * documents (with their images) of one inbound channel and the channel itself, assigned at the
   * room of the channel; an assignment without a room acts at the empty placeholder room
   * `dms-nobody` and reads nothing.
   */
  { name: "channelReader", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:Channel", "dms:ChannelFault", "dms:RejectedCases"], room: "dms-nobody" } ] },
  /**
   * Deprecated (since 0.7.0-alpha.3), do not assign: the former profile of the readers of a scan
   * source. Since 0.7.0-alpha.12 it gives no rights: an assignment left of it reads nothing. Up to
   * 0.7.0-alpha.11 it had the rights of `channelReader`; up to 0.7 `upgradeStock` replaced its assignments at the rooms of channels by `channelReader`. It
   * stays declared without rights until it is retired: the kernel keeps a profile a module no
   * longer declares, with its last rights and assignments.
   */
  { name: "sourceReader", assign: "data", rights: [] },
  /**
   * For renderers that produce `md` from the content: read documents and images everywhere (also
   * attachments in other modules' rooms) and the rendering records, their work items, which they
   * lock and write. `derive` lets them have the derived texts `md` and `mdplain` written, also on
   * frozen documents; they cannot change a document's attributes, content or other texts and
   * create no images. Results are stored through the module's operation `render`.
   */
  { name: "renderer", assign: "account", rights: [
    { sign: "+", art: ["read", "derive"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["read", "write"], types: ["dms:RenderRecord"], room: "dms-work" } ] },
  /**
   * For unpackers that take the files out of archives: read documents everywhere (also attachments
   * in other modules' rooms) and their work type `dms:UnpackPending`, through which they lock an
   * archive (named filter `unpack`) and report a failed attempt to the kernel (`write` on the work
   * type: `POST /v1/objects/{id}/fail`); `derive` for the table of contents; read the last
   * unpacking (`dms:UnpackLog`). Cannot create or change documents; the parts are stored through the
   * module's operations.
   */
  { name: "unpacker", assign: "account", rights: [
    { sign: "+", art: ["read", "derive"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read", "write"], types: ["dms:UnpackPending"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:UnpackLog"], room: "root" } ] },
  /** For importers: may create documents in the module room and the rooms of the channels below it, reads nothing. */
  { name: "importer", assign: "account", rights: [
    { sign: "+", art: ["create"], types: ["dms:Document"], room: "dms" } ] },
  /**
   * Deprecated since 0.8.0, do not assign: replaced by `readsEInvoices`, the profile of the seat
   * `einvoiceProcessor` (or assigned directly). It keeps its rights until it is retired. Since
   * 0.8.0-alpha.5 the upgrade hook converts its assignments made by a person (no mask, one room,
   * no `profileRooms`): at a channel's room with the kind the holder takes the seat
   * `einvoiceProcessor`, elsewhere (the root, the module room, an adopted channel's room) it gets
   * `readsEInvoices` at the same room; then the assignment ends. One without a room given
   * (`profileRooms`) acts at `dms-nobody`, reads nothing and is left.
   * For drones that read e-invoices (since 0.7.0-alpha.15, first form): read documents and their
   * work type `dms:EInvoicePending`, through which they lock a document (named filter `einvoice`)
   * and report a failed attempt to the kernel (`write` on the work type); read the last reading
   * (`dms:EInvoiceLog`). Writes no document; the reading is closed through `finishEInvoice`. The
   * data read is written into another module's type with the drone's rights in that module.
   * Declared at the empty placeholder room `dms-nobody`: an administrator assigns it at the room
   * of each channel whose switch is on (an adopted channel's room lies in its module) or at the
   * module room, with the room given; an assignment without a room given (what
   * `POST /v1/assignments` makes at the root room, also with the root's id) reads nothing.
   */
  { name: "einvoiceReader", assign: "account", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document"], room: "dms-nobody" },
    { sign: "+", art: ["read", "write"], types: ["dms:EInvoicePending"], room: "dms-nobody" },
    { sign: "+", art: ["read"], types: ["dms:EInvoiceLog"], room: "dms-nobody" } ] },
  /** Manages the inbound channels in the module room (also those of kind `scanner`) and seats their readers (`setChannelReaders`). */
  { name: "channelAdmin",
    selfService: "seating the readers of a channel is the purpose of this administering profile; the readers read the channel's room through the seat recipients of the room, which the module fills through dms:setChannelReaders",
    rights: [
    { sign: "+", art: ["read", "write", "create"], types: ["dms:Channel"], room: "dms" },
    /** the fault of a channel (resolved through `resolveChannel`) and its refused items, which a person clears */
    { sign: "+", art: ["read"], types: ["dms:ChannelFault"], room: "dms" },
    { sign: "+", art: ["read", "write", "delete"], types: ["dms:RejectedCases"], room: "dms" },
    /** the rooms of the channels (they lie in the module room), so that the seats of a channel's room can be read */
    { sign: "+", art: ["read"], types: ["base:Room"], room: "dms" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /**
   * Deprecated (since 0.7.0-alpha.3), do not assign: the former name of `channelAdmin`. Since
   * 0.7.0-alpha.12 it gives no rights: a holder administers channels only through `channelAdmin`.
   * Up to 0.7.0-alpha.11 it had the rights of `channelAdmin`. The module does not replace its
   * assignments (its carriers may not hand on those rights); up to 0.7 the report of
   * `upgradeStock` counted them, and an administrator assigns `channelAdmin` instead and
   * ends them. It stays declared without rights for good, as `sourceReader`.
   */
  { name: "sourceAdmin", rights: [] },
  /**
   * The role responsible for the inbound channels: reads every channel (also those other modules
   * adopted, whose rooms lie outside the module room) and the accounts and groups named as its
   * readers; writes its description and location; reports, pauses and retires it through
   * `setChannelState`; reads its fault (`dms:ChannelFault`) and resolves it through
   * `resolveChannel`; reads the items refused at it (`dms:RejectedCases`) and clears them by
   * detaching the type or emptying `cases` and `open`. Seating readers grants them and is for channel admins; the room
   * (`channelRoom`), the kind and what an ingester must be allowed to do (`ingestTypes`,
   * `ingestRooms`) are written by the module only (hook `guardChannel`).
   */
  { name: "intakeResponsible",
    selfService: "pausing and retiring channels and resolving their tasks; it seats no readers, which grants rights and is for channel admins",
    rights: [
    { sign: "+", art: ["read", "write"], types: ["dms:Channel"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:ChannelFault"], room: "root" },
    { sign: "+", art: ["read", "write", "delete"], types: ["dms:RejectedCases"], room: "root" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" },
    /** the tasks of channels with a fault the module made (named filter `intakeTasks`) */
    { sign: "+", art: ["read", "write"], types: ["tasks:Task"], room: "dms" } ] },
  /**
   * The role responsible for rendering, unpacking and the reading of e-invoices: reads the records in the work room, with
   * their earlier versions (`history`, by which `retry` recognises the role), and the documents
   * (with their images) they belong to, wherever these lie; starts the work again with `retry`.
   * For unpacking: reads the work type, its failures (the kernel's failure list, context
   * `dms:unpack`) and the last unpacking with their versions (`history` on the work type and the
   * log, by which `retry` recognises the role), and resolves failures through the kernel
   * (`delete` on the failure type: `POST /v1/failures/{id}/dms:UnpackPending/retry` or `…/discard`).
   */
  { name: "preparationResponsible", rights: [
    { sign: "+", art: ["read", "history"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" },
    { sign: "+", art: ["read", "history"], types: ["dms:UnpackPending", "dms:UnpackLog"], room: "root" },
    { sign: "+", art: ["read", "history", "delete"], types: ["dms:UnpackPendingFailure"], room: "root" },
    /** the reading of e-invoices, as for unpacking (failure context `dms:einvoice`) */
    { sign: "+", art: ["read", "history"], types: ["dms:EInvoicePending", "dms:EInvoiceLog"], room: "root" },
    { sign: "+", art: ["read", "history", "delete"], types: ["dms:EInvoicePendingFailure"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image"], room: "root" },
    /** the tasks at records given up (named filter `preparationTasks`) */
    { sign: "+", art: ["read", "write"], types: ["tasks:Task"], room: "dms-work" } ] },
  /**
   * The role responsible for the stock upgrade: reads the failure marks of `upgradeStock` and runs
   * it (also with `retryFailed`). Recognised by `create` on the marks in the work room, a right no
   * other profile shipped holds (at a room the kernel answers only `create`); granting this
   * profile grants `upgradeStock`. Its holders may also create failure marks themselves, and the
   * upgrade passes over every object that has a mark (until `retryFailed`).
   */
  { name: "stockResponsible", rights: [
    { sign: "+", art: ["read", "create", "history"], types: ["dms:UpgradeFailure"], room: "dms-work" },
    /** the tasks at final failure marks (named filter `stockTasks`) */
    { sign: "+", art: ["read", "write"], types: ["tasks:Task"], room: "dms-work" } ] },
  /**
   * Only for the module's carrier `system`: acts inside the module's operations and hooks, which
   * check what callers may do: duplicate search, holding a channel during an import, links to
   * sources and originals,
   * removing the deprecated `contentHash` (`dms:upgradeStock`), the texts and images of renderers (`derive` for the texts of frozen documents),
   * deleting the images of an earlier `md` when a document is rendered again, and discarding
   * derived results when the content is replaced; creates the parts of archives and deletes them
   * with new content of their archive or with `retry` (the code deletes only documents bound to
   * the archive by `container` or `containerOf`); creates the loose images and parts of frozen
   * documents, places them in the rooms of their whole and deletes them with it (only objects the
   * carrier created whose `looseOf` names the whole; anything else linked by `of` or
   * `containerOf` is never moved or deleted); keeps the records of rendering and unpacking; places and
   * moves documents for `file`, which checks the caller first. The attached records of earlier
   * versions are only read and detached. In the operation `upgradeStock` it brings the stock of earlier
   * versions over: records from the attached ones; marks the objects it passes over because
   * writing them failed, and deletes those marks for `retryFailed`. Seats and unseats the readers of
   * a channel (`setChannelReaders`), stores the files uploaded into a binder and files them
   * (`intoBinder`, `items` of the binder's folder part: read and write on binders).
   */
  { name: "keeper", assign: "account",
    selfService: "held only by the module's carrier, which writes only inside the module's operations and hooks",
    rights: [
    /**
     * `dms:ScanSource` (deprecated, only read): the upgrade hook reads it to make a scan source of a
     * version before 0.6.0 a channel
     */
    { sign: "+", art: ["read", "write"], types: ["dms:Document", "dms:ScanSource"], room: "root" },
    /**
     * channels: links a new one to its room, holds one during an import into it (`hold` needs
     * `write`), keeps what ingesters report, and
     * attaches `dms:Channel` to scan sources (upgrade), wherever these lie; the objects of other
     * modules get it from the carrier `facets` (`adoptChannel`)
     */
    { sign: "+", art: ["read", "create", "write"], types: ["dms:Channel"], room: "root" },
    /**
     * the fault of a channel and its refused items: attached, kept and taken off by
     * `reportChannel`, `import` and `resolveChannel`, brought over from the fields of earlier
     * versions (`upgradeStock`), deleted with their channel (`deleteChannel`)
     */
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:ChannelFault", "dms:RejectedCases"], room: "root" },
    /**
     * `adoptChannel` takes only module carriers as callers: agent accounts with `base:Registered`
     * (rights hold per part of an object, so both parts need their own right)
     */
    { sign: "+", art: ["read"], types: ["base:AgentAccount"], room: "root" },
    { sign: "+", art: ["read"], types: ["base:Registered"], room: "root" },
    { sign: "+", art: ["derive"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["create"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["delete"], types: ["dms:Document"], room: "root" },
    /**
     * moves: `file`, the filing rule `documentsAtChannel` (the kernel applies it as this carrier),
     * the loose objects placed in the rooms of their whole, `alignRooms`, `adoptChannel` and the
     * steps of `upgradeStock`, and `deleteChannel` ending placements. Since kernel 0.13.0-beta.3
     * the kernel checks `place` and `remove` on `*` or on one type the object has carried since its
     * creation (types attached later, facets and failure types go along); the documents the
     * carrier moves include other modules' subtypes of `dms:Document`, whose types cannot be
     * declared ahead, so the carrier holds them on every type (`*`). The module's code still decides what moves: documents and
     * their own loose objects, and (since 0.7.0-alpha.19, when a channel moves; since
     * 0.7.0-alpha.21 also with `file` with `from`, `releaseFromChannel`, `returnToChannel` and
     * `alignRooms` with `from`) the parts and images of a document at every level, after its own
     * checks (`file`: a clerk in
     * the rooms involved; a document with another module's type, read as `facets`, is moved by
     * that module; the filing rule and the loose objects following their whole may move such
     * documents).
     */
    { sign: "+", art: ["place", "remove"], types: ["*"], room: "root" },
    { sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition", "dms:UnpackAttempt"], room: "root" },
    /**
     * the unpacking of archives: the work type attached with new content, by `retry` and the stock
     * upgrade, detached by `finishUnpack`; the log written by `finishUnpack`; the failure type read
     * (written by the kernel alone)
     */
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:UnpackPending", "dms:UnpackLog"], room: "root" },
    /** deleting an archive with its failure (`onGone`, `retry`, the deletion of parts) */
    { sign: "+", art: ["read", "delete"], types: ["dms:UnpackPendingFailure"], room: "root" },
    /**
     * the reading of e-invoices: the work type attached with new content in a channel whose switch
     * is on and by `retry`, detached by `finishEInvoice`; the log written by `finishEInvoice`; the
     * failure type read (written by the kernel alone) and deleted with its document
     */
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:EInvoicePending", "dms:EInvoiceLog"], room: "root" },
    { sign: "+", art: ["read", "delete"], types: ["dms:EInvoicePendingFailure"], room: "root" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:UpgradeFailure"], room: "dms-work" },
    { sign: "+", art: ["read", "write"], types: ["dms:Binder"], room: "root" },
    /** the rooms of scan sources and channels (`get` shows their ends `room` and `channelRoom`) and every room a document lies in (`file`) */
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" },
    /** the holders of the seats `recipients` and `readers` (`setChannelReaders`) and the module carriers `adoptChannel` takes */
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" },
    /**
     * since 0.8.0-alpha.6: the part `base:Group` of groups, where the kernel marks a seat group
     * (`seat`); the right on `base:Carrier` shows a group as a group but not that part. Seating,
     * assigning and the update tell a seat group by it (a seat group holds no seat or assignment,
     * and the kernel's refusal would take back the whole order); read only, at the root, as groups
     * lie anywhere
     */
    { sign: "+", art: ["read"], types: ["base:Group"], room: "root" },
    /** `deleteChannel`, after its checks: the channel (with the scan source of an earlier version on it) and its room */
    { sign: "+", art: ["delete"], types: ["dms:Channel", "dms:ScanSource"], room: "root" },
    { sign: "+", art: ["delete"], types: ["base:Room"], room: "dms" },
    /**
     * seats the readers of the channels' rooms (`setChannelReaders`): the kernel asks `grant` on
     * memberships at the room and the rights of the seat's profile `readsChannel`, which the
     * carrier holds at the root room; at the module room it covers every channel room below it
     */
    { sign: "+", art: ["grant"], types: ["base:GroupMembership"], room: "dms" },
    /**
     * the tasks of the module's processes: attached to channels with a fault in the rooms the module
     * made (under `dms`), and to records given up and final failure marks (in `dms-work`); kept
     * up to date and detached again; before deleting an object with a task part (also one someone
     * else attached to a document, part or image in these rooms) the same order detaches it
     */
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["tasks:Task"], room: "dms" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["tasks:Task"], room: "dms-work" } ] },
  /**
 * Only for the module's carrier `rooms`: gives each channel its own room of kind `dms:channel`
 * under the module room (`createChannel`), and sets that kind once at the rooms of the channels of
 * earlier versions (upgrade hook `upgradeChannels`, or, on a kernel with the feature
 * `room-kind-later`, `upgradeStock` with `roomKindLater` at a room this carrier created; the
 * kernel asks the right to create a room at the parent for both). The caller creates the channel directly in that room, and the carrier
 * `system` links the channel to it, so this profile has no rights on channels.
 */
  { name: "roomMaker", assign: "account", rights: [
    { sign: "+", art: ["create"], types: ["base:Room"], room: "dms" },
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" } ] },
  /**
   * Deprecated since 0.8.0: the profile of the module's carrier `readers`, which made and ended the
   * assignments of `channelReader` up to 0.7 (hook `keepReaders`, gone). Since 0.8.0 only the
   * upgrade hook `upgradeChannels`, `deleteChannel` and (since 0.8.0-alpha.4, for what the hook
   * passed over in protected rooms) `upgradeStock` act as that carrier: the hook reads the
   * assignments of `channelReader` and `sourceReader` (a query on `profile`) and ends each one
   * once its holder holds the seat `recipients` of the channel's room; `deleteChannel` ends the
   * module's own ones the update kept at the channel's room. It also reads the part
   * `base:Account` of the holders (`deactivated`): a deactivated account is not seated, its
   * assignment stays. On an update from before 0.7.0-alpha.12 it also turns an assignment of
   * `sourceReader` outside a channel's room (the root, the module room, another room) into one of
   * `dms:reader` of the same holder at the same room, then ends the old one; it holds every right
   * of `dms:reader` (`read` on documents, images, scan sources and binders at the root) because
   * nobody grants more than they hold. Since 0.8.0-alpha.5 it also converts the assignments of
   * `einvoiceReader`: at a channel's room with the kind its holder takes the seat
   * `einvoiceProcessor` (seated by `system`), elsewhere it gets `readsEInvoices` at the same room,
   * which needs the rights of that profile. Both stay declared until they are retired with `channelReader`.
   */
  { name: "readerGrantor", assign: "account",
    selfService: "held only by the module's carrier, which ends the reader assignments of earlier versions in the upgrade hook once their holders hold the seat recipients, and with their channel in deleteChannel",
    rights: [
    { sign: "+", art: ["grant", "read"], types: ["base:Assignment"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:Channel", "dms:ChannelFault", "dms:RejectedCases"], room: "root" },
    { sign: "+", art: ["read"], types: ["base:Carrier", "base:Account", "base:Room"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:ScanSource", "dms:Binder"], room: "root" },
    /**
     * since 0.8.0-alpha.5: the rights of `readsEInvoices`, so that the update can give the holder of
     * an assignment of `einvoiceReader` outside a channel's room the same rights at the same room
     * (nobody grants more than they hold); `read` on documents it holds above
     */
    { sign: "+", art: ["read", "write"], types: ["dms:EInvoicePending"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:EInvoiceLog"], room: "root" } ] },
  /**
   * Only for the module's carrier `facets`: attaches `dms:Channel` to an object of another module
   * (`adoptChannel`, after its checks). The kernel lets only a reader of an object change its
   * types, and an object of another module carries no type the carrier `system` reads before the
   * attach; the module cannot know the object's type beforehand, so this profile reads every type.
   * Since 0.7.0-alpha.17 it also reads the types of a document before the module moves it (`file`,
   * `releaseFromChannel`, `returnToChannel`, the move of a channel's documents, `upgradeStock`):
   * `system` sees only the types it reads, and a document with another module's type is moved by
   * that module. It writes nothing else: `system` links the channel's room and does the rest.
   */
  { name: "facetKeeper", assign: "account",
    selfService: "held only by the module's carrier, which attaches the module's types to objects of other modules inside the module's operations, after their checks, and reads the types of documents the module moves",
    rights: [
    { sign: "+", art: ["read"], types: ["*"], room: "root" },
    { sign: "+", art: ["create"], types: ["dms:Channel"], room: "root" } ] },
  /**
   * The profile of the seat `recipients` of a channel's room (kind `dms:channel`, since 0.8.0): reads
   * the documents (with their images) of the channel and the channel itself, with its fault and
   * refused items, in the room of the seat. No fixed room: the seat gives it at its room. Seated
   * only by the module (`setChannelReaders`); an administrator may also assign it directly at a
   * room, which gives the same rights without making the holder a reader of the channel
   * (`channelReaders` names only the seat's holders). Meant for persons (`assign` left at its
   * default `person`); a group of persons holds it as well. The kernel's `assign` has no value for
   * groups: it refuses a group only at a seat whose profiles are for accounts.
   */
  { name: "readsChannel", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:Channel", "dms:ChannelFault", "dms:RejectedCases"] } ] },
  /**
   * The profile of the seat `einvoiceProcessor` of a channel's room (since 0.8.0; up to
   * 0.8.0-alpha.4 the seat `einvoice`), for drones that read
   * e-invoices: reads documents and their work type `dms:EInvoicePending`, through which they lock
   * a document (named filter `einvoice`) and report a failed attempt to the kernel (`write` on the
   * work type), and the last reading (`dms:EInvoiceLog`). Accounts only. Seated by whoever may
   * grant at the room (a tenant administrator). Also assigned directly at a room, with the room
   * given: at the module room it reads the e-invoices of every channel the module made. Its rights
   * name no room (a seat's profile may not), so an assignment without a room given
   * (`profileRooms`, which `POST /v1/assignments` without `room` or with the root's id and
   * `POST /v1/drones` make) acts nowhere and reads nothing.
   */
  { name: "readsEInvoices", assign: "account", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document"] },
    { sign: "+", art: ["read", "write"], types: ["dms:EInvoicePending"] },
    { sign: "+", art: ["read"], types: ["dms:EInvoiceLog"] } ] },
];

/**
 * The kind of the rooms the module makes for its channels (`createChannel`), since 0.8.0. Not a
 * folder: only the filing rule fills the room, and the channel's view shows its documents. Seats:
 * - `recipients` (up to 0.8.0-alpha.4 `readers`): accounts and groups that read the channel
 *   (`readsChannel`), seated only by the
 *   module through `setChannelReaders {room, seat, holder, change}`, which checks that the caller
 *   is a channel admin who may write the channel and reads the holder (`fill` governs seating
 *   only: an administrator who may grant memberships at the room unseats too, and a holder may
 *   leave); `channelReaders` of the channel shows them;
 * - `einvoiceProcessor` (up to 0.8.0-alpha.4 `einvoice`): accounts of drones that read e-invoices
 *   (`readsEInvoices`), seated by whoever may grant at the room.
 * This version still declares the former seats `readers` and `einvoice`, deprecated: the
 * upgrade hook moves their holders to the new seats (and `upgradeStock`, step `catchUpSeats`, in
 * rooms that were protected during the update); a holder the kernel would not seat stays and
 * reads on through the former seat.
 * The upgrade hook `upgradeChannels` gives the rooms of the channels of earlier versions the kind,
 * once, and seats the readers of earlier versions (the holders of the assignments of
 * `channelReader`, and of `sourceReader` the module made, at the room; a link at `channelReaders`
 * alone granted nothing and is not seated), ending those assignments after the seat is held; rooms
 * of adopted channels belong to their module and get none.
 */
export const roomKinds: RoomKindDef[] = [{
  name: "channel",
  title: { de: "Kanalraum", en: "Channel room" },
  serves: { type: "dms:Channel", via: "channelRoom" },
  seats: [
    { name: "recipients", title: { de: "Empfänger", en: "Recipients" },
      profiles: ["readsChannel"], fill: "operation", operation: "dms:setChannelReaders",
      operationTitle: { de: "Empfänger setzen", en: "Set recipients" } },
    { name: "einvoiceProcessor", title: { de: "E-Rechnungs-Verarbeiter", en: "E-invoice processors" },
      profiles: ["readsEInvoices"], fill: "grant" },
    /** deprecated since 0.8.0-alpha.5, the former name of `recipients`: kept declared so that the update can move its holders (only the kernel ends a seat group, and a seat no longer declared cannot be unseated); `setChannelReaders` takes its name as an alias and seats `recipients` */
    { name: "readers", title: { de: "Leser (veraltet)", en: "Readers (deprecated)" },
      profiles: ["readsChannel"], fill: "operation", operation: "dms:setChannelReaders",
      operationTitle: { de: "Empfänger setzen", en: "Set recipients" } },
    /** deprecated since 0.8.0-alpha.5, the former name of `einvoiceProcessor`, kept declared the same way: seat no one here */
    { name: "einvoice", title: { de: "E-Rechnung (veraltet)", en: "E-invoices (deprecated)" },
      profiles: ["readsEInvoices"], fill: "grant" },
  ],
}];

/**
 * `dms:Binder` is a folder type of the kernel since 0.8.0 (`extends base:Folder`), without
 * compartments: only documents are filed in it (`accepts`). `itemsFrom` and `nameFrom` name the
 * reference and the attribute of `dms:Binder` up to 0.7: the kernel's module sync (feature
 * `folder-supertype`) moves them into `base:Folder.items` and `base:Structure.name` of every
 * existing binder, before the module's own sync and hooks; the module moves nothing itself.
 * `upload` names `intoBinder`, which the kernel will run for uploads into a binder once it offers
 * them.
 */
export const folderTypes: FolderTypeDef[] = [
  { type: "dms:Binder", accepts: ["dms:Document"], itemsFrom: "items", nameFrom: "name", upload: "dms:intoBinder" },
];

/** The module's own identities for its operations and hooks. */
export const carriers: CarrierDef[] = [
  { name: "system", profiles: ["keeper"] },
  { name: "rooms", profiles: ["roomMaker"] },
  /** deprecated since 0.8.0: only the upgrade hook (and `upgradeStock` for what the hook passed over in protected rooms) acts as it, ending the reader assignments of earlier versions; retired with `channelReader` */
  { name: "readers", profiles: ["readerGrantor"] },
  { name: "facets", profiles: ["facetKeeper"] },
];
/**
 * Code in `ops/` (WebAssembly component):
 * - `import {ticket, mediaType, filename?, channel?, room?, title?, documentDate?, sender?, concerns?}`
 *   stores a file as a document in an inbound channel (its room; the former parameter `source` is
 *   refused with `dms.bad_params`), a room or
 *   the module room; imports into one channel run one after the other (the carrier holds the channel);
 *   a file whose content is already stored is stored again, also in the same channel, and linked to
 *   the original (none beyond 10,000 documents with the content); a paused channel answers
 *   `dms.channel_paused`, a retired one `dms.channel_retired`; `ticket` is a pickup ticket; the module's
 *   reserved rooms and the rooms of channels are refused as `room` (`dms.reserved_room`);
 * - `render {id, contentHash, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?,
 *   images?: [{ticket, mediaType, name, page?, caption?}]}` stores a renderer's result: the rendering
 *   record (first, bound to its version), images (created by the carrier; loose images of a
 *   frozen document, linked from its `md` as `loose-images/<name>/<name>`) and `md`;
 *   `contentHash` names the content rendered; `mdplain` is cut by the module; a settled matter
 *   answers with success and `done`;
 * - `addParts {id, parts: [{ticket?, mediaType, path, size, filename?, sha256?}], contentHash, tool?, toolVersion?}` stores
 *   up to 50 files of an archive that carries `dms:UnpackPending` (filter `unpack`, profile
 *   `unpacker`) as its parts, each with `archiveSha256` of the archive's content, or confirms an
 *   unchanged part of earlier content; an inner archive gets its own `dms:UnpackPending` at once;
 * - `finishUnpack {id, outcome, contentHash, tool?, toolVersion?, total?, notes?, md?, next?}` closes
 *   the unpacking with `ok` or `empty` (not with parts): deletes the parts of earlier content, counts
 *   the parts 1,000 per call (`more` and `next` until the last call), writes `dms:UnpackLog` and the
 *   table of contents as `md` (for more than 500 parts in a call of its own after the count), and
 *   detaches `dms:UnpackPending` (for more than 500 parts in a call of its own after the log); a failed attempt is reported to the kernel
 *   (`POST /v1/objects/{id}/fail`), not here;
 * - `finishEInvoice {id, outcome, contentHash, tool?, toolVersion?, notes?}` closes the reading of an
 *   e-invoice at a document that carries `dms:EInvoicePending` (filter `einvoice`, profile
 *   `einvoiceReader`) with `found`, `none` or `failed`: writes `dms:EInvoiceLog` and detaches the
 *   work type; repeated after that, `dms.einvoice_closed`; a failed attempt goes to the kernel;
 * - `createChannel {name, kind, parent?, location?, description?, einvoiceDetection?}` creates an inbound channel with its
 *   own room of kind `dms:channel` directly under the module room `dms` (`parent` only that room, else `dms.bad_parent`):
 *   the carrier `rooms` creates the room, the caller creates the channel in it, the carrier `system`
 *   links the channel to its room; a scanner is a channel of kind `scanner`;
 * - `setChannelState {channel, state}` pauses, retires or activates a channel, for a caller who may
 *   write it; `reportChannel {channel, ok | error, imported?, rejected?, ingester?}` records an
 *   ingester's report on the stream, for a caller who may deliver into the channel (`mayIngest`, or
 *   create documents in its room): an error attaches the fault (`dms:ChannelFault`) or counts it
 *   on, `ok` takes it off, refused items go to `dms:RejectedCases`; `resolveChannel {channel}` takes
 *   the fault and its task off, for a caller who may write the channel; an `import` into a channel
 *   takes its fault off as well; `myChannels {kind?}` lists the channels the caller may deliver
 *   into; `mayIngest {channel}` answers whether the caller may (for other modules, which call it
 *   before they import); `adoptChannel {id, kind, name, room, ingestTypes?, ingestRooms?, at?,
 *   clean?, left?, walk?, checked?}` makes an
 *   object of another module a channel with the same id, for a module carrier who may write the
 *   object (another module's operation or upgrade hook, after the object exists), at a room the
 *   object lies in that is no other channel's; `upgradeChannels`, the lifecycle hook, makes every
 *   scan source of a version before 0.6.0 a channel of kind `scanner` (frozen ones are left: the kernel reports them as
 *   unmet requirements), gives the rooms of the module's channels the kind `dms:channel` (as `rooms`) and seats no one; with another room it moves an adopted channel with
 *   its object and ends its documents' own placements in the old room, with their parts, images
 *   and loose objects, within a budget per call (the rest with `next`); `guardChannel`,
 *   a hook, keeps the room, the kind and the ingest lists of a channel to the module's carriers
 *   (another module's carrier may create a new object of its own type with a channel, plain
 *   values only, and adopt it afterwards); `deleteChannel {id}` deletes
 *   a channel the module made (also a scan source of an earlier version) with its room, whose seats
 *   end with it, for a channel admin, while no documents came from it; `setChannelReaders {room,
 *   seat, holder, change}` seats (`seat`) or unseats (`unseat`) an account or group at the seat
 *   `readers` of a channel's room, for a channel admin who reads the holder, at a room the module
 *   made (the kernel refuses an agent a person invited), and answers `{channel, readers}`;
 * - `intoBinder {folder, compartment?, ticket, filename?, mediaType}`, called by the kernel only
 *   for an upload into a binder: stores the file as a document in every room of the binder (not
 *   the reserved rooms or the rooms of channels; else the module room), for a caller who may create
 *   documents in one of them, and files it into the binder as the carrier; answers `{object,
 *   readable, duplicateOf?}`;
 * - `file {id, room, from?}` places a document in a room, or moves it from `from`, for a clerk in
 *   both rooms (a document that is not frozen also needs the write right on it); the carrier moves
 *   and aligns the document's loose images and parts with its rooms;
 * - `releaseFromChannel {id, room}` takes a document out of its channel: the link `channel` ends,
 *   the channel lists it at `channelReleased`, and the document lies in `room` instead of the channel's
 *   room, with its loose parts; `returnToChannel {id, channel, from}` links a released document to
 *   the channel it was released from again (that link ends; not to a retired channel) and
 *   takes it out of `from`; both only for the carrier of the module whose explicit type the channel
 *   carries (an adopted channel), from that module's code, which places in `room` and removes from
 *   `from` in its own identity; frozen documents, the rooms of channels and the reserved rooms are
 *   refused;
 * - `releaseChannel {id, dryRun?}` gives an adopted channel up, for the carrier of the module that
 *   adopted it (writing its own types there), once the channel is paused or retired and no
 *   document is linked to it: the carrier ends the fault with its task, the
 *   refused items, the links to released documents and the room link, and detaches
 *   `dms:Channel`; the object and its room stay; `dryRun` only counts;
 * - `alignRooms {id, at?} | {ids, at?}` puts the loose images and parts of documents into the rooms
 *   of their whole, for any reader of the documents (50 movements and 500 reads per call, `next`
 *   to go on); a module that moves frozen documents of this module calls it afterwards; with
 *   `from`, `room?` and `walk?` (the `next` of `file`, `releaseFromChannel` and `returnToChannel`)
 *   it goes on with the parts and images that keep a placement of their own in the rooms the
 *   document left (since 0.7.0-alpha.21), per room of `from` only for a clerk there or, in the
 *   channel's room and its former rooms, the carrier of the module that owns the document's
 *   channel; since 0.7.0-alpha.22 also, in every room of `from` that the carrier of `dms` reads as
 *   a room, for the carrier of the module whose subtype of `dms:Document` the document is, which
 *   moves its documents and its own-typed followers itself: for that caller the walk passes
 *   through followers of its own types (named in `followers.skipped`, not moved) and moves the
 *   followers of `dms` below them (`rights.denied` otherwise); a part as `id` is refused
 *   (`dms.part_follows_whole`);
 * - `retry {id, what}` starts rendering (`render`), unpacking (`unpack`) or the reading of an
 *   e-invoice (`einvoice`: `dms:EInvoicePending` for the current content) of a document again, for a
 *   clerk in a room of the document or the role responsible for the preparation (unpacking: the parts
 *   go, `dms:UnpackPending` is attached for the current content; since 0.7.0-alpha.21 a part or
 *   image to delete that carries an open task refuses the call with `dms.open_tasks`);
 *   `dismiss {id, what, note?}`,
 *   for the same callers, accepts a rendering given up without trying again: the record
 *   is closed as `skipped` with the note `dismissed`, and its task comes off (an unpacking given up
 *   is resolved in the kernel's failure list); `sweepRecords {after?}` deletes records whose document is gone,
 *   and loose images and parts whose whole is gone, for a clerk in the module room;
 * - `onContent`, `onText` and `onGone` are hooks: new content (an archive gets `dms:UnpackPending`, a
 *   document in a channel whose switch `einvoiceDetection` is on `dms:EInvoicePending`), a
 *   written or ended `md`, a deleted document (its records and its loose images and parts go);
 *   `onCloned`, after a create of a document, acts on a clone only: it refuses the clone of a file
 *   of an archive without its archive (`dms.part_clone`), sets `archiveId` at the parts cloned with
 *   their archive, and gives the clone its records and work as new content gets them;
 *   `checkArchives`, a transaction hook, refuses an order that leaves an archive with content
 *   without its unpacking (`dms:UnpackPending`, its failure, or `dms:UnpackLog` for the current
 *   content), or an archive without `dms:UnpackPending` with parts of earlier content the
 *   unpacking did not leave in place (parts with an open task, and those `finishUnpack` recorded
 *   in `unpackKept` of the log, pass);
 *   `onUnpackDetached`, after a detach, writes `dms:UnpackLog` (note `discarded`) when the work type
 *   leaves an archive without `finishUnpack`, as at a discard in the kernel's failure list;
 * - `upgradeStock {next?, retryFailed?, skipMdplain?, skip?, only?, stepOver?, roomKindLater?}` brings the stock of versions before
 *   0.5 over (records as objects of their own, the backlog of docling, `mdplain`), and sets `channel`
 *   from `source` on the documents of scan sources stored before 0.6.0 that are not frozen (the
 *   steps for binders, readers and the assignments of the deprecated profiles are gone since 0.8.0:
 *   they ran under 0.7 before the update), places documents
 *   into their channel's room, turns the unpacking records of documents that are not frozen into
 *   `dms:UnpackPending` and `dms:UnpackLog` (with `archiveSha256` at their parts) and moves the faults and refused items of channels into
 *   `dms:ChannelFault` and `dms:RejectedCases`, for a clerk in the module room or the role responsible for the
 *   stock, with `more` and `next` to go on. Each step finds its
 *   work through a named filter below (`upgrade…`); a run goes in passes, a later pass only over
 *   the steps that left objects open, and ends at a pass without progress or after ten passes. A
 *   call handles at most 50 objects (in the step for `mdplain` 10 documents and 2 MiB of texts, in
 *   the step `missingRecords`, which reads every document with content in each run, 500; never
 *   more than `limit`, 1 to 50, for that call) and ends after 4 s once it has handled one or read
 *   a page; `channels`, `inputSha256`, `contentHash` and `archiveHashes` go on page after page of
 *   50 within 3 s, up to 500 objects (`missingRecords` too). The steps `channels` and `rooms` write in orders of 25 documents
 *   (fewer once their parts and images reach 100), move a document with more than 100 parts and images in a call of
 *   its own and leave one with more than 250 (`tooManyParts`, unmigratable); the own
 *   placements of its parts and images in the module room end in the same order (those the
 *   module cannot move are counted in `followersLeft`). A lock leaves the object open for the next pass,
 *   unmarked; any other failed write counts at the object's mark (`dms:UpgradeFailure`, `tries`),
 *   final after three, until a run with `retryFailed` clears the marks and tries again.
 *   `acceptFailure {id}`, for the same callers, accepts a final mark without trying again
 *   (`acceptedAt`): the object stays passed over, and the mark's task comes off.
 *   `skip` leaves steps out, `only` runs steps alone (a step name or a list; also the groups
 *   `inputSha256`, `tasks` and `unpackRecords`; `skipMdplain: true` is `skip: "mdplain"`); they
 *   travel in `next`, may switch a paused run, and a `next` of 0.5.2 is taken. A run takes
 *   `movedChannels` only with `movedDocuments`, `contentHash` and `archiveHashes` only with
 *   `inputSha256`, `openRuns`, `unpackPending` and `unpackLogs` only with `archiveHashes`, and
 *   `catchUpReaders` only with `catchUpChannels` (`dms.bad_params` otherwise). `stepOver: true` with `next` passes the next object of the step
 *   (at a step's end, of the steps after it) over and does nothing else (after a call the kernel ended with `module.timeout` on it; `limit:
 *   1` finds that object), and reports it as unmigratable (in `movedDocuments` as open). A stored `mdplain`
 *   that differs from the new cut only in white space, line endings or a byte order mark is not
 *   written again. Repeatable: it writes nothing where the stock is in step and leaves what is
 *   frozen as it is. Not a lifecycle hook: the kernel runs those in one order under its time
 *   limit, and a large tenant would never get through. Since 0.8.0-alpha.4 the steps
 *   `catchUpChannels` and `catchUpReaders` (before `channels`) catch up what the update hook passed
 *   over in protected rooms once the protection is lifted: scan sources that are no channels yet,
 *   and the reader assignments of earlier versions at channels' rooms with the kind, as `readers`
 *   (as every run of the hook, also a `channelReader` made by hand since); answered in `caughtUp`
 *   as counts when they changed something or found work still pending. `stepOver` walks through both steps (a scan source, a
 *   reader assignment; `steppedOver` is `null` for an object the caller cannot read).
 */
export const operations: OperationDef[] = [
  { name: "import", impersonates: ["system"] },
  { name: "render", impersonates: ["system"] },
  { name: "addParts", impersonates: ["system"] },
  { name: "finishUnpack", impersonates: ["system"] },
  { name: "finishEInvoice", impersonates: ["system"] },
  { name: "createChannel", impersonates: ["rooms", "system"] },
  { name: "setChannelState", impersonates: ["system"] },
  { name: "reportChannel", impersonates: ["system"] },
  { name: "resolveChannel", impersonates: ["system"] },
  { name: "myChannels", impersonates: ["system"] },
  { name: "mayIngest", impersonates: ["system"] },
  { name: "adoptChannel", impersonates: ["system", "facets"] },
  { name: "file", impersonates: ["system", "facets"] },
  { name: "releaseFromChannel", impersonates: ["system", "facets"] },
  { name: "returnToChannel", impersonates: ["system", "facets"] },
  { name: "releaseChannel", impersonates: ["system"] },
  { name: "retry", impersonates: ["system"] },
  { name: "dismiss", impersonates: ["system"] },
  { name: "sweepRecords", impersonates: ["system"] },
  { name: "alignRooms", impersonates: ["system", "facets"] },
  { name: "onContent", impersonates: ["system"], hookOnly: true },
  { name: "onText", impersonates: ["system"], hookOnly: true },
  { name: "onGone", impersonates: ["system"], hookOnly: true },
  { name: "onCloned", impersonates: ["system"], hookOnly: true },
  /** transaction hook: runs as the first carrier, `system`, and only reads */
  { name: "checkArchives", hookOnly: true },
  { name: "onUnpackDetached", impersonates: ["system"], hookOnly: true },
  /** as `readers` it catches up the reader assignments the update passed over in protected rooms;
   * as `rooms` it gives their channel rooms the kind later (`roomKindLater`) */
  { name: "upgradeStock", impersonates: ["system", "facets", "readers", "rooms"] },
  { name: "acceptFailure", impersonates: ["system"] },
  /**
   * lifecycle hook: runs as the first carrier, `system`, which seats the readers of earlier
   * versions; sets the kind of the channels' rooms as `rooms`; reads and ends the former reader
   * assignments as `readers`
   */
  { name: "upgradeChannels", hookOnly: true, impersonates: ["rooms", "readers"] },
  { name: "deleteChannel", impersonates: ["system", "readers"] },
  /** the operation of the seat `recipients` of a channel's room: seats and unseats as `system` */
  { name: "setChannelReaders", impersonates: ["system"] },
  /** the upload into a binder: called by the kernel only, with the caller in the context */
  { name: "intoBinder", impersonates: ["system"], kernelOnly: true },
  { name: "guardChannel", hookOnly: true, impersonates: ["system", "rooms", "facets"] },
  { name: "guardDocument", hookOnly: true, impersonates: ["system", "rooms", "facets"] },
];
export const hooks: HookDef[] = [
  /** New content of a document (also of subtypes): records, derived results discarded when it replaces earlier content. */
  { type: "dms:Document", on: "content", phase: "after", op: "onContent" },
  /** `md` written or ended, on every way: `mdplain` cut from it, the rendering record in step. */
  { type: "dms:Document", on: "text", textType: "dms:md", phase: "after", op: "onText" },
  /** A document with content deleted (also parts deleted with their whole): its records and its loose images and parts go. */
  { filter: "@stored", on: "leave", op: "onGone" },
  /**
   * A clone (the kernel runs the create hooks for each object of a clone, with `clonedFrom`, but no
   * content, text or link hook for what it takes over): a file of an archive only with its archive,
   * the archive's id at the cloned parts, and the records and work new content gets (a clone is
   * rendered and unpacked anew). Other creates pass at once.
   */
  { type: "dms:Document", on: "create", phase: "after", op: "onCloned" },
  /**
   * Once at the end of every order that changed documents: an archive with content that is not
   * frozen carries its unpacking (`dms:UnpackPending`, its failure type, or `dms:UnpackLog` for the
   * current content), and one without `dms:UnpackPending` has no part of earlier content
   * (`archiveSha256`). Archives from versions before 0.7.0 that still have their unpacking record
   * or the attached state of an earlier version pass until `upgradeStock` brought them over.
   */
  { type: "dms:Document", phase: "transaction", on: ["create", "content", "attach", "detach", "part"], op: "checkArchives" },
  /**
   * After a detach on a document: when `dms:UnpackPending` leaves an archive without
   * `finishUnpack` (the kernel's failure list discards a failure: failure type and work type go in
   * one order), the module writes `dms:UnpackLog` of the current content with the note
   * `discarded`, so that the archive keeps a state `checkArchives` takes.
   */
  { type: "dms:Document", on: "detach", phase: "after", op: "onUnpackDetached" },
  /**
   * Every scan source of a version before 0.6.0 becomes a channel of kind `scanner` with the same
   * id. `activate` as well: a tenant that ran the module before it had lifecycle hooks may get
   * `activate` at its first sync. Kept while such tenants may still come over.
   */
  { on: "activate", op: "upgradeChannels" },
  { on: "upgrade", op: "upgradeChannels" },
  /**
   * The ends that take one target (`channel` and `source` of a document, `channelRoom` of a channel
   * and the room's end `channel`, `releasedFrom` of a document): the kernel counts their targets
   * only at the end of an order, so `guardChannel` refuses a link at such an end that holds a
   * target already, for every caller, the module's carriers included (which end the earlier link
   * first).
   *
   * Room, kind and ingest lists of a channel decide who may deliver into it: only the module's
   * carriers set them (in createChannel, adoptChannel and the upgrade), not every writer of channels.
   * The room's end is called `channelRoom`, not `room`: the kernel names a link hook's end by its
   * bare name, and a facet type carried by the same object (a scan source) has an end `room`.
   * The readers (`channelReaders`) are derived from the seat `recipients` of the room since 0.8.0;
   * `setChannelReaders` holds the checks that the hooks on that end held up to 0.7.
   */
  { type: "dms:Channel", on: "create", phase: "before", op: "guardChannel" },
  { type: "dms:Channel", on: "update", phase: "before", op: "guardChannel" },
  { type: "dms:Channel", on: "link", end: "channelRoom", phase: "before", op: "guardChannel" },
  { type: "dms:Channel", on: "unlink", end: "channelRoom", phase: "before", op: "guardChannel" },
  /**
   * A channel the module made is deleted through `deleteChannel`, which deletes its room in the
   * same order: a direct delete would leave the room behind with its seats held.
   */
  { type: "dms:Channel", on: "delete", phase: "before", op: "guardChannel" },
  /**
   * The link of a document to its channel decides the document's room (the filing rule): only the
   * module's carriers make or end it (`import`, `upgradeStock`, `releaseFromChannel`, `returnToChannel`).
   */
  { type: "dms:Document", on: "link", end: "channel", phase: "before", op: "guardChannel" },
  { type: "dms:Document", on: "unlink", end: "channel", phase: "before", op: "guardChannel" },
  /**
   * The documents released from a channel (`channelReleased`, the document's end `releasedFrom`)
   * decide where a document may return: only the module's carriers link them, guarded at both ends.
   */
  { type: "dms:Channel", on: "link", end: "channelReleased", phase: "before", op: "guardChannel" },
  { type: "dms:Channel", on: "unlink", end: "channelReleased", phase: "before", op: "guardChannel" },
  { type: "dms:Document", on: "link", end: "releasedFrom", phase: "before", op: "guardChannel" },
  { type: "dms:Document", on: "unlink", end: "releasedFrom", phase: "before", op: "guardChannel" },
  /**
   * The deprecated link `source` of a document: `upgradeStock` links `channel` from it, which
   * places the document in the channel's room. No operation links it any more; only the module's
   * carriers may link or unlink it.
   */
  { type: "dms:Document", on: "link", end: "source", phase: "before", op: "guardChannel" },
  { type: "dms:Document", on: "unlink", end: "source", phase: "before", op: "guardChannel" },
  /**
   * The mark of new content (`contentPending`) is set and emptied by the module's carriers only: a
   * forged mark would put the records back in the work lists, an emptied one would leave them on
   * earlier content.
   */
  { type: "dms:Document", on: "create", phase: "before", op: "guardDocument" },
  { type: "dms:Document", on: "update", phase: "before", op: "guardDocument" },
  /**
   * Deleting a document (also of a subtype), the module's own rule whatever the kernel's: a
   * standalone document is deleted with `delete@dms:Document` or by the module's carriers; a right
   * on a type attached later (a facet, a work or failure type, such as those the preparation
   * responsible resolves) does not delete it. Another module's subtype is deleted with `delete` on
   * one of its own explicit types. Anyone else gets `rights.denied`.
   */
  { type: "dms:Document", on: "delete", phase: "before", op: "guardDocument" },
  /**
   * The kernel deletes a whole with its parts without their delete hooks, so what becomes a part of
   * the module's wholes is guarded when it is linked: at the part's end of `container` (a document)
   * and `document` (an image) a part new in the order (created or cloned in it, also the links the
   * kernel makes for `sameWholeAs` and clones) is linked by anyone the kernel lets link; an existing
   * object only by the module's carriers. Unlinking a part is left to the kernel. The create hook
   * above (for an attach of `dms:Document` or a subtype) and the attach hook of `dms:Image` (for an
   * attach to an image, or of the type or a subtype; the object is read to tell which) let a
   * document or image type be attached to an existing object only where it carries that type
   * already, by the module's carriers, or by another module's carrier for a type of its own. A type
   * that only brings `dms:Document` along (`@brings`, no subtype) runs neither hook at the attach;
   * the link guard keeps such an object from becoming a part all the same.
   */
  { type: "dms:Document", on: "link", end: "container", phase: "before", op: "guardDocument" },
  { type: "dms:Image", on: "link", end: "document", phase: "before", op: "guardDocument" },
  { type: "dms:Image", on: "attach", phase: "before", op: "guardDocument" },
  /*
   * Moving a document past `file`: the guard `guardPlacement` (no placement in or out of the
   * module's reserved rooms and the rooms of its channels; `write@dms:Document` for a document
   * that is not frozen; the module's carriers pass) waits for hooks on `place` and `remove`, which
   * the kernel does not run yet. Until then such moves follow the kernel's rights alone.
   */
];

/**
 * The filing rule: a document of a channel lies in the channel's room, and leaves the module room
 * `dms` for it (an import into a channel creates it there already). While `channel` is set the
 * kernel holds it there; when `channel` ends, the rule's placement ends and a document without
 * another room goes back to `dms`. The rule makes `channelRoom` a room end: only the module's own
 * code links it.
 */
export const placements = [
  { name: "documentsAtChannel", type: "dms:Document", on: "channel", action: "place", target: "channel.channelRoom", leave: "@dms", fallback: "@dms" },
];

/**
 * Work lists of the renderers, one per tool family, on the rendering records (`dms:RenderRecord`):
 * a renderer locks records by them and reads the document through `document` or `documentId`.
 * Each holds records of documents without `md` (`hasMd = false`) whose media type the family
 * handles and that were not tried yet, or whose family failed fewer than three times. docling
 * renders every PDF and image and does its own OCR. A PDF climbs a ladder: its text layer first
 * (family `text`), which gives only a provisional text, then docling, whatever the text layer's
 * outcome. An image goes to docling at once. A PDF whose text layer left `md` comes to docling
 * through needsMdDoclingAfter, a record without `md` through needsMdDocling; records of the former
 * family `ocr` go to docling as well. Media types are copies of the document's, lower case without
 * parameters. Mails have no record. Frozen documents are in the lists like any other: their
 * derived texts are written with `derive`.
 *
 * New content: a filter cannot compare the record's `inputSha256` with the document's content, so
 * the content hook marks the document instead (`contentPending`, the new media type) and leaves
 * the records alone (a drone may hold the lock on one). While the mark stands, a record is offered
 * by the mark, not by its own fields, which are of the earlier content: in the list of the family
 * that starts the new media type (a PDF with its text layer), whatever its outcome and tries, also
 * while another drone's lock on it has not expired yet (a lock by filter skips it until then). The
 * operation that next works on it with the current content resets it; the mark is emptied once no
 * record is left on earlier content. A record that caught up while the mark stays (a frozen
 * document keeps it) says `caughtUp`, and the lists go by its own fields again.
 */
export const filters: Record<string, FilterDef> = {
  /**
   * DOCX, PPTX, XLSX and images not tried yet; PDFs after their text layer left no `md` (any
   * outcome but a failure below three tries); records of the former family `ocr` without `md`
   * (any outcome); docling failed fewer than three times.
   */
  needsMdDocling: { type: "dms:RenderRecord", where: `((document.contentPending.empty() or caughtUp = true)
    and hasMd = false
    and ((mediaType in ('application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage.empty())
      or (mediaType = 'application/pdf' and mdStage = 'text' and not(mdOutcome = 'failed' and mdTries < 3))
      or (mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr')
      or (mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3)))
    or (document.contentPending in ('application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and caughtUp.empty())` },
  /** The text layer of PDFs not tried yet; recorded as family `text`. */
  needsMdTextLayer: { type: "dms:RenderRecord", where: `((document.contentPending.empty() or caughtUp = true)
    and hasMd = false
    and mediaType = 'application/pdf'
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3)))
    or (document.contentPending in ('application/pdf') and caughtUp.empty())` },
  /** ODT, ODS, ODP, DOC, XLS, PPT, RTF. */
  needsMdConvert: { type: "dms:RenderRecord", where: `((document.contentPending.empty() or caughtUp = true)
    and hasMd = false
    and mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf')
    and (mdStage.empty() or (mdStage = 'convert' and mdOutcome = 'failed' and mdTries < 3)))
    or (document.contentPending in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf') and caughtUp.empty())` },
  /** Plain text, HTML, CSV, Markdown, and text parts of mails: delivery reports, headers, calendar entries, AMP. */
  needsMdText: { type: "dms:RenderRecord", where: `((document.contentPending.empty() or caughtUp = true)
    and hasMd = false
    and mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3)))
    or (document.contentPending in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html') and caughtUp.empty())` },
  /**
   * The documents of the first four lists in one condition (their union would exceed the kernel's
   * limit of terms): overview and figures, not meant for locking.
   */
  needsMd: { type: "dms:RenderRecord", where: `((document.contentPending.empty() or caughtUp = true)
    and hasMd = false
    and mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf', 'text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty()
      or (mediaType = 'application/pdf' and mdStage = 'text')
      or (mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr')
      or (mdOutcome = 'failed' and mdTries < 3
        and ((mdStage = 'docling' and mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif'))
          or (mdStage = 'convert' and mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf'))
          or (mdStage = 'text' and mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html'))))))
    or (document.contentPending in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf', 'text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html') and caughtUp.empty())` },
  /**
   * docling after an earlier stage, current work: PDFs with `md` from their text layer (a
   * provisional text, whatever the outcome that left it), and PDFs and images with `md` from OCR
   * of an earlier version judged `ok` or `poor`; not yet tried by docling, or failed fewer than
   * three times. A call of `dms:render` with stage `docling` and outcome `ok` replaces `md`; any
   * other outcome leaves it. Records of the backlog are not here.
   */
  needsMdDoclingAfter: { type: "dms:RenderRecord", where: `hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and ((mediaType = 'application/pdf' and mdStage = 'text')
      or (mdStage = 'ocr' and mdOutcome in ('ok', 'poor')))
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))
    and doclingBacklog.empty()
    and (document.contentPending.empty() or caughtUp = true)` },
  /**
   * docling after an earlier stage, backlog: records marked `doclingBacklog` (documents that had
   * `md` already when the module was upgraded), whatever their stage; not yet tried by docling, or
   * failed fewer than three times. The docling renderer takes from this list only while
   * needsMdDoclingAfter is empty, so that new documents come first.
   */
  needsMdDoclingBacklog: { type: "dms:RenderRecord", where: `hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and doclingBacklog = true
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))
    and (document.contentPending.empty() or caughtUp = true)` },
  /**
   * Event lists of the renderers (since 0.7.0-alpha.20): the work lists above reach the document
   * over the reference `document` (`document.contentPending`), so the kernel carries no events for
   * them (`GET /v1/filters/{name}/events` answers `filter.not_bindable`). Each list here is its work
   * list without the branches of the mark of new content: the record's own fields only, no path,
   * no `%me`, no time, no `first`. A renderer follows the events of its list here and of
   * `contentPendingEvents` (documents with the mark), then locks by its work list, which decides;
   * an event may name a record the work list does not offer (yet), and the work list may offer a
   * record no event named (the mark set or emptied at its document), so a renderer still asks its
   * work list in its pauses. Not for locking.
   */
  needsMdTextEvents: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  needsMdTextLayerEvents: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType = 'application/pdf'
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  needsMdDoclingEvents: { type: "dms:RenderRecord", where: `hasMd = false
    and ((mediaType in ('application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage.empty())
      or (mediaType = 'application/pdf' and mdStage = 'text' and not(mdOutcome = 'failed' and mdTries < 3))
      or (mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr')
      or (mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3))` },
  needsMdConvertEvents: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf')
    and (mdStage.empty() or (mdStage = 'convert' and mdOutcome = 'failed' and mdTries < 3))` },
  needsMdDoclingAfterEvents: { type: "dms:RenderRecord", where: `hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and ((mediaType = 'application/pdf' and mdStage = 'text')
      or (mdStage = 'ocr' and mdOutcome in ('ok', 'poor')))
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))
    and doclingBacklog.empty()` },
  needsMdDoclingBacklogEvents: { type: "dms:RenderRecord", where: `hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and doclingBacklog = true
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))` },
  needsMdEvents: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf', 'text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty()
      or (mediaType = 'application/pdf' and mdStage = 'text')
      or (mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr')
      or (mdOutcome = 'failed' and mdTries < 3
        and ((mdStage = 'docling' and mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif'))
          or (mdStage = 'convert' and mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf'))
          or (mdStage = 'text' and mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')))))` },
  /** Documents with the mark of new content: events for the renderers, beside the lists above (not for locking). */
  contentPendingEvents: { type: "dms:Document", where: "contentPending.exists()" },
  /**
   * Work list of the unpackers, on the work type `dms:UnpackPending` (only archives carry it: ZIP,
   * tar, gzip, 7z): an unpacker locks archives by it (`POST /v1/locks {"filter": "@dms:unpack"}`).
   * The kernel leaves out an archive with an open failure or in its waiting time after a failed
   * attempt; a lock by this filter that expires while the work type hangs counts an attempt.
   * Replaces the work list on unpacking records of versions before 0.7.0.
   */
  unpack: { type: "dms:UnpackPending", where: "sha256.exists()" },
  /**
   * Work list of the drones that read e-invoices (since 0.7.0-alpha.15), on the work type
   * `dms:EInvoicePending`: a drone locks documents by it (`POST /v1/locks {"filter": "@dms:einvoice"}`),
   * as the unpackers do by `unpack`.
   */
  einvoice: { type: "dms:EInvoicePending", where: "einvoiceSha256.exists()" },
  /**
   * The steps of `upgradeStock`, each finding what is not brought over yet (an object brought over
   * drops out): documents with an attached `dms:Rendition` (step 1), with an attached
   * `dms:UnpackAttempt` (step 2) or with `unpackState` (step 2), a frozen one only while it has no
   * record yet; documents with content and without the record they need (step 3; a document with
   * `md` needs a rendering record only as a PDF or an image); documents with `md`, whose `mdplain`
   * the step compares (step 4). A query may follow
   * reference ends only through a named filter alone, so these are named filters. Documents of a scan
   * source that are not frozen and have no `channel` yet (step 5); channels and documents of
   * steps 5 and 6 below.
   */
  upgradeRendition: { type: "dms:Document", where: "mdStage.exists() and not(_frozen = true and renderRecord.exists())" },
  upgradeUnpackAttempt: { type: "dms:Document", where: "unpackOutcome.exists() and not(_frozen = true and unpackRecord.exists())" },
  upgradeUnpackState: { type: "dms:Document", where: "unpackState.exists() and not(_frozen = true and unpackRecord.exists())" },
  /**
   * Step 3 (`missingRecords`) since 0.8.0-alpha.2: every document with content, the module decides
   * per document what it needs, from the views of the page. A filter of what is missing (an OR of
   * record ends, media types, `_texts` and `_freezable`, which walks the parts) finds few documents
   * in a large stock, and the kernel reads every document of the type to find them: on a large
   * stock one page took longer than a call may. This filter finds a page at once, and the time
   * budget bounds a call; each run reads every document with content once in this step.
   */
  upgradeMissingRecord: { type: "dms:Document", where: "_content.exists()" },
  upgradeMdplain: { type: "dms:Document", where: "_texts.md.exists()" },
  upgradeChannel: { type: "dms:Document", where: "source.exists() and channel.empty() and not(_frozen = true)" },
  /** Documents of a channel that lie in no channel's room, not frozen (step 6). */
  upgradeRoom: { type: "dms:Document", where: "channel.exists() and not(_room.channel.exists()) and not(_frozen = true)" },
  /**
   * Documents of a channel that keeps rooms of earlier moves (step 6a, `movedDocuments`): their own
   * placements there end, frozen documents too; then the channels themselves (step 6b,
   * `movedChannels`): `formerRooms` is emptied once step 6a left nothing open.
   */
  upgradeMovedDocuments: { type: "dms:Document", where: "channel.formerRooms.exists()" },
  upgradeMovedChannels: { type: "dms:Channel", where: "formerRooms.exists()" },
  /**
   * The unpacking of 0.7.0 (steps 12a to 12d, between the tasks of records and those of marks): parts not frozen without `archiveSha256` (step
   * `archiveHashes`); unpacking records of a run that was open (`partial`, `waiting`) or of leftover
   * parts (`stale`) (step `openRuns`); records not tried yet or failed (step `unpackPending`); records
   * closed with a result (step `unpackLogs`). A record of a frozen document stays in its filter and
   * is counted as unmigratable.
   */
  upgradeArchiveHashes: { type: "dms:Document", where: "archiveId.exists() and archiveSha256.empty() and not(_frozen = true)" },
  upgradeOpenRuns: { type: "dms:UnpackRecord", where: "unpackOutcome = 'partial' or unpackState in ('waiting', 'stale')" },
  upgradeUnpackPending: { type: "dms:UnpackRecord", where: "unpackState.empty() and not(unpackOutcome in ('partial', 'ok', 'empty', 'skipped'))" },
  upgradeUnpackLogs: { type: "dms:UnpackRecord", where: "unpackState.empty() and unpackOutcome in ('ok', 'empty', 'skipped')" },
  /** Records without the hash of the content their work is on (step 7, `inputSha256`). */
  upgradeInputRender: { type: "dms:RenderRecord", where: "inputSha256.empty()" },
  upgradeInputUnpack: { type: "dms:UnpackRecord", where: "inputSha256.empty()" },
  /**
   * Documents that still carry the deprecated `contentHash` of this module (`sha256:…`), not
   * frozen (step 8, `contentHash`, after step 7 read it). Since 0.8.0-alpha.7 only values with the
   * prefix `sha256:`: a hash another module wrote there is its own and stays, so such a document
   * would otherwise be walked again in every run.
   */
  upgradeContentHash: { type: "dms:Document", where: "contentHash.startsWith('sha256:') and not(_frozen = true)" },
  /** Documents with the mark of new content (step 9, `contentPending`): settled, records of a kind the media type no longer has removed. */
  upgradeContentPending: { type: "dms:Document", where: "contentPending.exists()" },
  /**
   * Channels with the state `failing` or a fault field of an earlier version (step 10,
   * `channelFaults`): their fault and refused items go to `dms:ChannelFault` and
   * `dms:RejectedCases`, the fields are emptied. The list of structures `rejectedCases` cannot be
   * filtered; earlier versions wrote it only together with `rejectedOpen`, which finds it.
   */
  upgradeChannelFaults: { type: "dms:Channel", where: "state = 'failing' or failingSince.exists() or lastErrorAt.exists() or lastError.exists() or lastErrorText.exists() or lastErrorBy.exists() or errorRun.exists() or rejectedOpen.exists() or lastRejectedAt.exists()" },
  /**
   * The step `tasks` of `upgradeStock` (step 11): channels with a room and a fault of three errors
   * in a row or more, or still `failing` from an earlier version (the code passes over adopted
   * ones and channels that are not active), rendering records given up (no `md`, failed three times at the last stage of
   * their media type: not a PDF's text layer, not the former family `ocr`), unpacking records
   * given up, final failure marks.
   */
  upgradeTaskChannels: { type: "dms:Channel", where: "((run.exists() and not(run < 3)) or state = 'failing') and channelRoom.exists()" },
  upgradeTaskRenderRecords: { type: "dms:RenderRecord", where: `hasMd = false and mdOutcome = 'failed' and not(mdTries < 3)
    and mdStage in ('docling', 'convert', 'text') and not(mdStage = 'text' and mediaType = 'application/pdf')` },
  upgradeTaskUnpackRecords: { type: "dms:UnpackRecord", where: `unpackState.empty() and unpackOutcome = 'failed' and not(unpackTries < 3)` },
  upgradeTaskMarks: { type: "dms:UpgradeFailure", where: "tries.exists() and not(tries < 3) and acceptedAt.empty()" },
  /** Failure marks accepted with `acceptFailure` (`acceptedAt`): objects the upgrade passes over by decision, for the role responsible for the stock. */
  acceptedFailures: { type: "dms:UpgradeFailure", where: "acceptedAt.exists()" },
  /**
   * The tasks the module attached, open (the named filter `tasks:open`: neither `done` nor
   * `cancelled`), per responsible role, beside the views "Open" and "By role" of the module `tasks`. The module sets neither assignees nor a due date on them.
   * Each holder of the role reads the tasks in the rooms its profile names.
   */
  intakeTasks: { type: "tasks:Task", where: "role = 'dms:intakeResponsible' and @tasks:open" },
  preparationTasks: { type: "tasks:Task", where: "role = 'dms:preparationResponsible' and @tasks:open" },
  stockTasks: { type: "tasks:Task", where: "role = 'dms:stockResponsible' and @tasks:open" },
  /** Every document with content; only to learn when one is deleted (hook `onGone`). */
  stored: { type: "dms:Document", where: "_content.exists()" },
};
