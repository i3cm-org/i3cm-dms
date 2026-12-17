import type { ProfileDef, FilterDef, CarrierDef, OperationDef, HookDef } from "@i3cm/lib";

/** Requires kernel 0.12. */
export const module = { name: "dms", requires: ["base"], mandatory: true, version: "0.5.4" };
/**
 * `dms`: the module room. `dms-work`: the work room; only the records of rendering and unpacking
 * and the failure marks of `upgradeStock` lie there (a second room under the root room until the
 * kernel knows room paths such as `dms/work`). `dms-nobody`: an empty placeholder room, the fixed room of `sourceReader`, so that
 * an assignment of that profile without a room reads nothing. No code of the module puts
 * documents into the work room or the placeholder room, and `file` and `import` refuse both.
 */
export const rooms: string[] = ["dms", "dms-work", "dms-nobody"];
export const profiles: ProfileDef[] = [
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
    selfService: "administers all documents and their images; reading follows rooms: a document is read by the readers of a scan source while it lies in the source's room, and filing it into another room with dms:file opens it to that room's readers by design",
    rights: [
    { sign: "+", art: ["write", "create", "delete"], types: ["dms:Document", "dms:Binder"], room: "root" },
    { sign: "+", art: ["write", "delete"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" },
    { sign: "+", art: ["read"], types: ["dms:UpgradeFailure"], room: "dms-work" } ] },
  /**
   * Reads the documents (with their images) of one scan source and the source itself. Assigned by an administrator at the room of the scan source (`room` in the assignment);
   * an assignment without a room acts at the empty placeholder room `dms-nobody` and reads nothing.
   */
  { name: "sourceReader", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:ScanSource"], room: "dms-nobody" } ] },
  /**
   * For renderers that produce `md` from the content: read documents and images everywhere (also
   * attachments in other modules' rooms) and the rendering records, their work items, which they
   * lock and write. `derive` lets them have the derived texts `md` and `mdplain` written, also on
   * frozen documents; they cannot change a document's attributes, content or other texts and
   * create no images. Results are stored through the module's operation `render`.
   */
  { name: "renderer", rights: [
    { sign: "+", art: ["read", "derive"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["read", "write"], types: ["dms:RenderRecord"], room: "dms-work" } ] },
  /**
   * For unpackers that take the files out of archives: read documents everywhere (also attachments
   * in other modules' rooms) and the unpacking records, their work items, which they lock and
   * write; `derive` for the table of contents. Cannot create or change documents; the parts are
   * stored through the module's operations.
   */
  { name: "unpacker", rights: [
    { sign: "+", art: ["read", "derive"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read", "write"], types: ["dms:UnpackRecord"], room: "dms-work" } ] },
  /** For scan importers: may create documents in the module room and the rooms of scan sources, reads nothing. */
  { name: "importer", rights: [
    { sign: "+", art: ["create"], types: ["dms:Document"], room: "dms" } ] },
  /** Manages scan sources and names their readers. */
  { name: "sourceAdmin",
    selfService: "naming the readers of a scan source is the purpose of this administering profile; the readers read the source's room through an assignment of dms:sourceReader made by an administrator",
    rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["dms:ScanSource"], room: "dms" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /**
   * Only for the module's carrier `system`: acts inside the module's operations and hooks, which
   * check what callers may do: duplicate search, `lastImportAt`, links to sources and originals,
   * `contentHash`, the texts and images of renderers (`derive` for the texts of frozen documents),
   * deleting the images of an earlier `md` when a document is rendered again, and discarding
   * derived results when the content is replaced; creates the parts of archives and deletes them
   * with new content of their archive or with `retry` (the code deletes only documents bound to
   * the archive by `container` or `containerOf`); creates the loose images and parts of frozen
   * documents, places them in the rooms of their whole and deletes them with it (only objects the
   * carrier created whose `looseOf` names the whole; anything else linked by `of` or
   * `containerOf` is never moved or deleted); keeps the records of rendering and unpacking; places and
   * moves documents for `file`, which checks the caller first; links a new scan source to its room
   * (`createScanSource`, after the caller created the source). The attached records of earlier
   * versions are only read and detached. In the operation `upgradeStock` it brings the stock of earlier
   * versions over: records from the attached ones, and documents that earlier versions put into a
   * binder through `concerns` into the binder's `items` (read and write on binders); marks the
   * objects it passes over because writing them failed, and deletes those marks for `retryFailed`.
   */
  { name: "keeper",
    selfService: "held only by the module's carrier, which writes only inside the module's operations and hooks",
    rights: [
    { sign: "+", art: ["read", "write"], types: ["dms:Document", "dms:ScanSource"], room: "root" },
    { sign: "+", art: ["derive"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["create"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["delete"], types: ["dms:Document"], room: "root" },
    /** a move checks every explicit type of the object, so also the attached records */
    { sign: "+", art: ["place", "remove"], types: ["dms:Document", "dms:Image", "dms:Rendition", "dms:UnpackAttempt"], room: "root" },
    { sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition", "dms:UnpackAttempt"], room: "root" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" },
    { sign: "+", art: ["read", "create", "delete"], types: ["dms:UpgradeFailure"], room: "dms-work" },
    { sign: "+", art: ["read", "write"], types: ["dms:Binder"], room: "root" },
    /** the rooms of scan sources (`get` on a source shows its end `room`) and every room a document lies in (`file`) */
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" } ] },
  /**
 * Only for the module's carrier `rooms`: gives each scan source its own room under the module room.
 * The caller creates the source directly in that room, and the carrier `system` links the source to
 * it, so this profile has no rights on scan sources.
 */
  { name: "roomMaker", rights: [
    { sign: "+", art: ["create"], types: ["base:Room"], room: "dms" },
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" } ] },
];

/** The module's own identities for its operations and hooks. */
export const carriers: CarrierDef[] = [
  { name: "system", profiles: ["keeper"] },
  { name: "rooms", profiles: ["roomMaker"] },
];
/**
 * Code in `ops/` (WebAssembly component):
 * - `import {ticket, mediaType, filename?, source?, room?, title?, documentDate?, sender?, concerns?}`
 *   stores a file as a document in a scan source (its room), a room or the module room; refuses a file already
 *   imported from the same source (`dms.duplicate`), otherwise links duplicates to the original; `ticket`
 *   is a pickup ticket; the module's reserved rooms and the rooms of scan sources are refused as `room`
 *   (`dms.reserved_room`);
 * - `render {id, contentHash, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?,
 *   images?: [{ticket, mediaType, name, page?, caption?}]}` stores a renderer's result: the rendering
 *   record (first, bound to its version), images (created by the carrier; loose images of a
 *   frozen document, linked from its `md` as `loose-images/<name>/<name>`) and `md`;
 *   `contentHash` names the content rendered; `mdplain` is cut by the module; a settled matter
 *   answers with success and `done`;
 * - `addParts {id, parts: [{ticket, mediaType, path, size, filename?}], contentHash?, tool?, toolVersion?}` stores
 *   up to 50 files of an archive as its parts (record from the filter `needsUnpack`, profile
 *   `unpacker`); the record gets `partial`, archives inside wait (`waiting`); the files of a
 *   frozen archive become loose parts;
 * - `finishUnpack {id, outcome, contentHash?, tool?, toolVersion?, total?, note?, md?}` closes the
 *   attempt: `ok`, `empty` (not with parts), `skipped` or `failed`, with the table of contents as
 *   `md`, and releases the archives inside;
 * - `createScanSource {name, parent?, location?, description?, readers?}` creates a scan source
 *   with its own room directly under the module room `dms` (`parent` only that room, else
 *   `dms.bad_parent`): the carrier `rooms` creates the room, the caller creates the source in it,
 *   the carrier `system` links the source to its room;
 * - `file {id, room, from?}` places a document in a room, or moves it from `from`, for a clerk in
 *   both rooms (a document that is not frozen also needs the write right on it); the carrier moves
 *   and aligns the document's loose images and parts with its rooms;
 * - `alignRooms {id, at?} | {ids, at?}` puts the loose images and parts of documents into the rooms
 *   of their whole, for any reader of the documents (50 movements and 500 reads per call, `next`
 *   to go on); a module that moves frozen documents of this module calls it afterwards;
 * - `retry {id, what}` starts rendering (`render`) or unpacking (`unpack`) of a document again, for a
 *   clerk in a room of the document; `sweepRecords {after?}` deletes records whose document is gone,
 *   and loose images and parts whose whole is gone, for a clerk in the module room;
 * - `onContent`, `onText` and `onGone` are hooks: new content, a written or ended `md`, a deleted
 *   document (its records and its loose images and parts go);
 * - `upgradeStock {next?, retryFailed?, skipMdplain?, only?}` brings the stock of versions before
 *   0.5 over (records as objects of their own, the backlog of docling, `mdplain`, binders over
 *   `items`), for a clerk in the module room, with `more` and `next` to go on. Each step finds its
 *   work through a named filter below (`upgrade…`); a run goes in passes, a later pass only over
 *   the steps that left objects open, and ends at a pass without progress or after ten passes. A
 *   call handles at most 50 objects (in the step for `mdplain` 10 documents and 2 MiB of texts)
 *   and ends after 4 s once it has handled one. A lock leaves the object open for the next pass,
 *   unmarked; any other failed write counts at the object's mark (`dms:UpgradeFailure`, `tries`),
 *   final after three, until a run with `retryFailed` clears the marks and tries again.
 *   `skipMdplain: true` leaves the step for `mdplain` out, `only: "mdplain"` runs it alone; both
 *   travel in `next`, may switch a paused run, and a `next` of 0.5.2 is taken. A stored `mdplain`
 *   that differs from the new cut only in white space, line endings or a byte order mark is not
 *   written again. Repeatable: it writes nothing where the stock is in step and leaves what is
 *   frozen as it is. Not a lifecycle hook: the kernel runs those in one order under its time
 *   limit, and a large tenant would never get through.
 */
export const operations: OperationDef[] = [
  { name: "import", impersonates: ["system"] },
  { name: "render", impersonates: ["system"] },
  { name: "addParts", impersonates: ["system"] },
  { name: "finishUnpack", impersonates: ["system"] },
  { name: "createScanSource", impersonates: ["rooms", "system"] },
  { name: "file", impersonates: ["system"] },
  { name: "retry", impersonates: ["system"] },
  { name: "sweepRecords", impersonates: ["system"] },
  { name: "alignRooms", impersonates: ["system"] },
  { name: "onContent", impersonates: ["system"], hookOnly: true },
  { name: "onText", impersonates: ["system"], hookOnly: true },
  { name: "onGone", impersonates: ["system"], hookOnly: true },
  { name: "upgradeStock", impersonates: ["system"] },
];
export const hooks: HookDef[] = [
  /** New content of a document (also of subtypes): records, new `contentHash`, derived results discarded. */
  { type: "dms:Document", on: "content", phase: "after", op: "onContent" },
  /** `md` written or ended, on every way: `mdplain` cut from it, the rendering record in step. */
  { type: "dms:Document", on: "text", textType: "dms:md", phase: "after", op: "onText" },
  /** A document with content deleted (also parts deleted with their whole): its records and its loose images and parts go. */
  { filter: "@stored", on: "leave", op: "onGone" },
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
 */
export const filters: Record<string, FilterDef> = {
  /**
   * DOCX, PPTX, XLSX and images not tried yet; PDFs after their text layer left no `md` (any
   * outcome but a failure below three tries); records of the former family `ocr` without `md`
   * (any outcome); docling failed fewer than three times.
   */
  needsMdDocling: { type: "dms:RenderRecord", where: `hasMd = false
    and ((mediaType in ('application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage.empty())
      or (mediaType = 'application/pdf' and mdStage = 'text' and not(mdOutcome = 'failed' and mdTries < 3))
      or (mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr')
      or (mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3))` },
  /** The text layer of PDFs not tried yet; recorded as family `text`. */
  needsMdTextLayer: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType = 'application/pdf'
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  /** ODT, ODS, ODP, DOC, XLS, PPT, RTF. */
  needsMdConvert: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf')
    and (mdStage.empty() or (mdStage = 'convert' and mdOutcome = 'failed' and mdTries < 3))` },
  /** Plain text, HTML, CSV, Markdown, and text parts of mails: delivery reports, headers, calendar entries, AMP. */
  needsMdText: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  /**
   * The documents of the first four lists in one condition (their union would exceed the kernel's
   * limit of terms): overview and figures, not meant for locking.
   */
  needsMd: { type: "dms:RenderRecord", where: `hasMd = false
    and mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf', 'text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty()
      or (mediaType = 'application/pdf' and mdStage = 'text')
      or (mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage = 'ocr')
      or (mdOutcome = 'failed' and mdTries < 3
        and ((mdStage = 'docling' and mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif'))
          or (mdStage = 'convert' and mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf'))
          or (mdStage = 'text' and mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')))))` },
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
    and doclingBacklog.empty()` },
  /**
   * docling after an earlier stage, backlog: records marked `doclingBacklog` (documents that had
   * `md` already when the module was upgraded), whatever their stage; not yet tried by docling, or
   * failed fewer than three times. The docling renderer takes from this list only while
   * needsMdDoclingAfter is empty, so that new documents come first.
   */
  needsMdDoclingBacklog: { type: "dms:RenderRecord", where: `hasMd = true
    and mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif')
    and doclingBacklog = true
    and (doclingOutcome.empty() or (doclingOutcome = 'failed' and doclingTries < 3))` },
  /**
   * Work list of the unpackers, on the unpacking records (`dms:UnpackRecord`; only archives have
   * one: ZIP, tar, gzip): not unpacked yet, or failed fewer than three times. While parts are added
   * the record is `partial` and out of the list; an archive inside another waits (`waiting`) until
   * that one is finished; leftover parts of earlier content keep it out (`stale`) until a clerk
   * clears them with `retry`.
   */
  needsUnpack: { type: "dms:UnpackRecord", where: `unpackState.empty()
    and (unpackOutcome.empty() or (unpackOutcome = 'failed' and unpackTries < 3))` },
  /**
   * The steps of `upgradeStock`, each finding what is not brought over yet (an object brought over
   * drops out): documents with an attached `dms:Rendition` (step 1), with an attached
   * `dms:UnpackAttempt` (step 2) or with `unpackState` (step 2), a frozen one only while it has no
   * record yet; documents with content and without the record they need (step 3; a document with
   * `md` needs a rendering record only as a PDF or an image); documents with `md`, whose `mdplain`
   * the step compares (step 4); binders still linked by `concerns` (step 5). A query may follow
   * reference ends only through a named filter alone, so these are named filters.
   */
  upgradeRendition: { type: "dms:Document", where: "mdStage.exists() and not(_frozen = true and renderRecord.exists())" },
  upgradeUnpackAttempt: { type: "dms:Document", where: "unpackOutcome.exists() and not(_frozen = true and unpackRecord.exists())" },
  upgradeUnpackState: { type: "dms:Document", where: "unpackState.exists() and not(_frozen = true and unpackRecord.exists())" },
  upgradeMissingRecord: { type: "dms:Document", where: "_content.exists() and ((renderRecord.empty() and _content.mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf', 'text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html') and (_texts.md.empty() or _content.mediaType in ('application/pdf', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif'))) or (unpackRecord.empty() and _content.mediaType in ('application/zip', 'application/x-zip-compressed', 'application/x-tar', 'application/gzip', 'application/x-gzip', 'application/x-gtar', 'application/x-compressed-tar')))" },
  upgradeMdplain: { type: "dms:Document", where: "_texts.md.exists()" },
  upgradeBinder: { type: "dms:Binder", where: "documents.exists()" },
  /** Every document with content; only to learn when one is deleted (hook `onGone`). */
  stored: { type: "dms:Document", where: "_content.exists()" },
};
