import { ns, defaultView, hasContent, texts, derivedTexts, noGrep, noSearch, noFreeze, noClone, notClonable, weak, retries, failureContext, indexed, searchable, partOf, inheritsRights, requires, seat, Ref, LocalDate, DateTime, Int, Enum, Struct, AnyObject } from "@i3cm/lib";
import { Carrier, Room, Folder } from "@i3cm/base";

/**
 * A document: binary content with its media type and file name (`_content.mediaType`,
 * `_content.filename`), versions from the object history, and four texts:
 * - `txt`: the plain-text part of a mail, verbatim (empty for scans and files);
 * - `html`: the HTML part of a mail, verbatim (empty for scans and files);
 * - `md`: the best Markdown of the content; images only as links to the parts in `images`, never
 *   embedded;
 * - `mdplain`: cut from `md` by the module whenever `md` is written, on every way: without images,
 *   image placeholders, HTML comments and raw HTML; links keep their text; control characters
 *   other than newline and tab go. Ended with `md`. Of `md` and `mdplain`, only this text is in
 *   the full-text search (`md` is left out with `@noSearch`); the texts of a mail stay in it.
 * `md` and `mdplain` are derived texts: they stay writable with the right `derive` when the
 * document is frozen; `txt` and `html` are content and freeze with it.
 * A document can be attached to any object through `concerns`; every object then shows its
 * documents at the opposite end `documents`. `duplicateOf` points to the original with the same
 * content, found by the kernel's content hash (`_content.sha256`).
 * `contentHash` is deprecated (since 0.6.0-alpha.3): the module no longer writes it, the step
 * `contentHash` of `dms:upgradeStock` removes it from documents that are not frozen, and it goes in
 * a later version. Earlier versions kept the duplicate key there (`sha256:<hex>` for files), a copy
 * of the content's hash that a redaction of the content does not rewrite; a value with another
 * prefix belongs to the module that wrote it.
 * `channel` is the inbound channel the document arrived through (`dms:Channel`, its end
 * `arrivals`). `source` is deprecated (since 0.7.0-alpha.3), only read: documents of a scan source
 * stored before 0.6.0 that are frozen have only `source`, which points to the same object as their
 * channel, since a scan source is a channel with the same id (`dms:upgradeStock` sets `channel` on
 * the others). No operation sets it any more (`dms:import` refuses the parameter `source`); it goes
 * in a later version, when frozen documents can do without it.
 * `releasedFrom` (an end of `dms:Channel.channelReleased`, since 0.7.0-alpha.4) is the channel a
 * document was released from by `dms:releaseFromChannel`: set when `channel` ends there, ended when
 * `dms:returnToChannel` links `channel` again, which takes only this channel.
 * A file taken out of an archive is a part of it (`container`, its path in `archivePath`): it lies
 * in the rooms of its archive, is read and written with the rights on the archive, moves with it and
 * is deleted with it; `archiveId` repeats the archive's id for searching (queries do not follow
 * references). The `md` of an archive is its table of contents.
 * A file taken out of a frozen archive cannot become a part of it; it is a loose part instead
 * (`containerOf`, the archive's end `looseParts`): an object of its own that the module places in
 * the rooms of the archive, read with the rights on documents in those rooms, not frozen with the
 * archive. `looseOf` is the archive's id, set by the module when it creates the loose part and
 * never to be changed: it tells the module which loose part to delete when the archive is gone.
 * The module moves and deletes only loose parts it created itself with a matching `looseOf`.
 * The kernel nests parts at most four levels below the outermost archive: the files of an archive
 * at the fourth level are loose parts too, placed in the rooms of the outermost archive; a loose
 * part is a whole of its own, so the files of an archive among them are parts again.
 * A document is bound to an archive by at most one of `container` and `containerOf`.
 * A clone of a document shares its content by hash and takes over its values, texts, links and
 * parts, but not `channel`, `source`, `contentPending`, `containerOf`, `looseOf` and the deprecated
 * `unpackState` and `archiveRun` (`@noClone`), nor its images (`dms:Image` is `@notClonable`); the
 * hook `onCloned` gives it its own records and work (it is rendered and unpacked anew) and sets
 * `archiveId` at its parts. A file of an archive is cloned only with its archive.
 */
@ns("dms") @hasContent()
@texts("txt:text/plain", "html:text/html", "md:text/markdown", "mdplain:text/markdown")
@derivedTexts("md", "mdplain")
@noGrep("txt", "html", "md")
@noSearch("md")
@defaultView({ icon: "document.svg", views: ["dms:filing", "dms:senders", "dms:unfiled"] })
export class Document {
  @indexed title!: string;
  @indexed documentDate?: LocalDate;
  @indexed sender?: string;
  @weak concerns!: Ref<AnyObject, "documents">[];
  @indexed contentHash?: string;
  @noClone source?: Ref<ScanSource, "imports", "0..n">;
  @noClone channel?: Ref<Channel, "arrivals", "0..n">;
  duplicateOf?: Ref<Document, "duplicates", "0..n">;
  @partOf @inheritsRights container?: Ref<Document, "parts", "0..n">;
  @indexed archivePath?: string;
  /** Id of the archive (`container`), kept by the module so that the parts of an archive can be searched. */
  @indexed archiveId?: string;
  /**
   * Of a part (also a loose part): the hex SHA-256 of the archive's content it was stored or
   * confirmed for, set by the module. A part whose value differs from the archive's current content
   * (or that has none, as parts stored before 0.7.0 may) belongs to earlier content: the next
   * unpacking keeps it when it is unchanged and deletes it otherwise.
   */
  @indexed archiveSha256?: string;
  /**
   * Deprecated (since 0.7.0), only read: the unpacking run a part was stored or confirmed in, as
   * versions before 0.7.0 wrote it. The step `archiveHashes` of `dms:upgradeStock` turns it into
   * `archiveSha256` and empties it; it goes in a later version.
   */
  @noClone archiveRun?: Int;
  /** Loose part of a frozen archive: the archive. */
  @noClone @weak containerOf?: Ref<Document, "looseParts", "0..n">;
  /** Of a loose part: the id of its archive, set by the module; never changed. */
  @noClone @indexed looseOf?: string;
  /**
   * Deprecated. Of an archive, written by versions before 0.5.0-alpha.2: `started` once it had
   * parts, `waiting` until the archive it is a part of was finished. Only read and ended now; since
   * 0.7.0 `dms:UnpackPending` and `dms:UnpackLog` carry the state of an unpacking.
   */
  @noClone @indexed unpackState?: Enum<"waiting" | "started">;
  /**
   * Set by the module: the media type (lower case, without parameters) of new content the
   * document's rendering or unpacking records have not caught up with yet. The content hook sets it
   * instead of writing the records (a renderer or unpacker may hold the lock on one); the work
   * lists offer the records by it; the operation that next works on a record with the current
   * content resets the record, and the mark is emptied once no record is left on earlier content
   * (also by a clerk's `dms:retry`, `dms:sweepRecords` and `dms:upgradeStock`). Only the module's
   * carriers set or empty it. A document frozen before that keeps it; its records then say
   * `caughtUp`.
   */
  @noClone @indexed contentPending?: string;
}

/**
 * Record of producing `md` for one document: the renderers' work item, an object of its own in the
 * work room, for frozen documents as for any other. Created with the document's content by the
 * module, one per document whose media type a tool family handles; a renderer locks it through a
 * named filter and stores its result with `dms:render`. Never frozen.
 * - `document`: the document (optional and weak, so that a record never holds up a delete: the
 *   kernel ends the link when the document is deleted); `documentId` repeats its id and stays
 *   when the document is gone.
 * - `mediaType`, `hasMd`: copies of the document's media type (lower case, without parameters)
 *   and of whether it has `md`, kept by the module for the filters.
 * - `mdStage`: the tool family of the last attempt (`docling`, `convert`, `text`; `ocr` only in
 *   records of earlier versions, which then go to docling), empty before the first; the filters
 *   follow it, not the free tool name `mdTool`.
 * - `mdOutcome`: `ok` closes the gap; `poor` and `empty` close it, except that a PDF goes on from
 *   its text layer (`text`) to docling whatever the outcome; `skipped` closes it; `failed` keeps it
 *   open for the same family until the third try. `poor` may come with `md`, which the module then
 *   stores: as the text at the last stage, as a provisional text at a PDF's text layer; `poor`
 *   without `md` at the last stage is booked as `empty` (with `poor without md` in `mdNote`).
 * - `mdTries`: tries of the family in `mdStage`, counted by the module; 0 before the first.
 * - `mdPages`, `mdChars`, `mdTables`: figures of the result, if the renderer reports them.
 * - `imagesPending`: `md` was stored for a frozen document without its images, by a version
 *   before the loose form; `dms:retry` renders it again with its images. Every call that stores
 *   `md` now empties it.
 * - `doclingOutcome`, `doclingTries`: docling after an earlier stage, for PDFs whose `md` came
 *   from their text layer and PDFs and images whose `md` came from OCR of an earlier version
 *   (named filter `needsMdDoclingAfter`): the outcome of
 *   its last try and the tries, counted by the module. `ok` replaced `md` (then `mdStage` is
 *   `docling`); any other outcome left `md`, `mdStage` and `mdOutcome` as the earlier stage did;
 *   `failed` keeps the record in the list until the third try. Empty before the first try.
 * - `doclingBacklog`: the document had `md` already when the module was upgraded; docling after an
 *   earlier stage takes it from the backlog (named filter `needsMdDoclingBacklog`), after the
 *   current work. Only ever `true` or empty.
 * - `doclingNote`: tool, version and note of the last try of docling after an earlier stage without
 *   `ok` (`<tool> <toolVersion>: <note>`), which `mdTool` and `mdNote` (of the stage the `md` is
 *   from) do not take. Each try overwrites it; `ok` empties it, as does every reset of the record.
 *
 * - `inputSha256`: the hex hash of the content the work is on (the kernel's `_content.sha256`),
 *   written when the record is created or reset and with each result. The content hook compares
 *   it with the document's to tell new content from the same bytes written again; a record on
 *   other content is stale, and the next operation on it resets it first. Empty in records made
 *   before the content, and in records of earlier versions until `dms:upgradeStock` fills it.
 * - `dismissed`: true when someone accepted the rendering given up with `dms:dismiss` instead of
 *   trying again; the outcome is then `skipped`. Set only by `dms:dismiss`, so a dismissal is told
 *   from a tool's `skipped`; who and when is in the record's version list. Emptied by every reset
 *   and every later result.
 * - `caughtUp`: true when the record caught up with new content while its document still carries
 *   the mark `contentPending` (another record is still on earlier content, or the document was
 *   frozen before the mark could be emptied: a frozen document cannot be written); the work lists
 *   then go by the record's own fields again. Emptied with the mark. Only ever `true` or empty.
 *
 * Every way of starting again (new content, `md` ended, `dms:retry`) empties all fields of an
 * attempt, the docling fields, the backlog mark and the dismissal included.
 */
@ns("dms") @noFreeze @notClonable
export class RenderRecord {
  @weak document?: Ref<Document, "renderRecord", "0..1">;
  @indexed documentId!: string;
  @indexed mediaType!: string;
  @indexed hasMd!: boolean;
  @indexed mdStage?: Enum<"docling" | "ocr" | "convert" | "text">;
  @indexed mdOutcome?: Enum<"ok" | "poor" | "empty" | "skipped" | "failed">;
  mdTries!: Int;
  mdTriedAt?: DateTime;
  mdTool?: string;
  mdToolVersion?: string;
  mdPages?: Int;
  mdChars?: Int;
  mdTables?: Int;
  mdNote?: string;
  @indexed imagesPending?: boolean;
  @indexed doclingOutcome?: Enum<"ok" | "poor" | "empty" | "skipped" | "failed">;
  doclingTries?: Int;
  @indexed doclingBacklog?: boolean;
  doclingNote?: string;
  inputSha256?: string;
  dismissed?: boolean;
  @indexed caughtUp?: boolean;
}

/**
 * Deprecated (since 0.7.0): versions before 0.7.0 kept the unpacking of an archive in this record.
 * Since 0.7.0 an archive carries `dms:UnpackPending` while it is to be unpacked and `dms:UnpackLog`
 * once it was; the module creates no record any more, and the steps `openRuns`, `unpackPending` and
 * `unpackLogs` of `dms:upgradeStock` turn the records of documents that are not frozen into those
 * types and delete them. The record of a frozen document stays as it is and is only read. As
 * versions before 0.7.0 described it:
 * Record of unpacking one archive: the unpackers' work item, an object of its own in the work
 * room. Created with the archive's content by the module; an unpacker locks it through the named
 * filter `needsUnpack` and stores parts with `dms:addParts` and `dms:finishUnpack`. Never frozen.
 * - `document`, `documentId`: as at `dms:RenderRecord`.
 * - `unpackState`: `waiting` while the archive it lies in is not finished; `stale` while parts of
 *   earlier content are still to be cleared (`dms:retry`): the new content is no archive.
 * - `unpackOutcome`: `partial` while parts are being added; `ok`, `empty` and `skipped` (reason in
 *   `unpackNote`; `frozen` for a frozen archive that a version before the loose form did not
 *   unpack, which `dms:retry` unpacks now) close it; `failed` keeps an archive without parts
 *   open until the third try. An interrupted attempt stays `partial` for a clerk.
 * - `unpackParts`, `unpackBytes`: parts of this archive and their unpacked size, counted by the
 *   module.
 * - `unpackTreeParts`, `unpackTreeBytes`: only at the record of an outermost archive, the same for
 *   the whole tree of archives inside it, which the module limits.
 * - `unpackTries`: finished attempts; `unpackTotal`: entries the archive lists, if reported.
 * - `inputSha256`: as at `dms:RenderRecord`.
 * - `unpackRun`: counts the new contents of the archive; parts carry the run they were stored or
 *   confirmed in (`archiveRun`), so that the next unpacking keeps the unchanged parts of earlier
 *   content and deletes the others (not when it fails or stops at the limit, `archive.limit`).
 * - `dismissed`: as at `dms:RenderRecord`, for an unpacking given up.
 * - `caughtUp`: as at `dms:RenderRecord`.
 */
@ns("dms") @noFreeze @notClonable
export class UnpackRecord {
  @weak document?: Ref<Document, "unpackRecord", "0..1">;
  @indexed documentId!: string;
  @indexed unpackState?: Enum<"waiting" | "stale">;
  @indexed unpackOutcome?: Enum<"partial" | "ok" | "empty" | "skipped" | "failed">;
  unpackParts!: Int;
  unpackBytes!: Int;
  unpackTreeParts?: Int;
  unpackTreeBytes?: Int;
  unpackTries!: Int;
  unpackTriedAt?: DateTime;
  unpackTool?: string;
  unpackToolVersion?: string;
  unpackTotal?: Int;
  unpackNote?: string;
  inputSha256?: string;
  unpackRun?: Int;
  dismissed?: boolean;
  @indexed caughtUp?: boolean;
}

/**
 * Mark of an object whose writing failed in the operation `upgradeStock` for a reason other than a
 * lock or a version conflict (those are no failures: the object stays open and a later pass tries
 * it again). It lies in the work room, written by the module's carrier; clerks read it.
 * - `objectId`: the id of the object (a document or a binder);
 * - `step`: the step in which writing it failed last (`renderRecords`, `binders`, ...);
 * - `cause`: the kernel's `error_id` of the last failure, if known;
 * - `tries`: the real failures counted. Below 3 the object is tried again in the next pass, and the
 *   mark goes when it comes through in that step; at 3 the mark is final: every step passes the
 *   object over, also in later runs, until a run with `retryFailed` deletes the marks. A mark of
 *   0.5.1, without `tries`, counts none.
 * - `acceptedAt`: when the final failure was accepted with the operation `acceptFailure` instead
 *   of trying again (who: the mark's version list): the object is still passed over, and the mark
 *   carries no task.
 * When it was marked first is the object's own creation time.
 */
@ns("dms") @noFreeze @notClonable
export class UpgradeFailure {
  @indexed objectId!: string;
  @indexed step!: string;
  cause?: string;
  tries?: Int;
  acceptedAt?: DateTime;
}

/**
 * Record of the last attempt to produce `md` for a document, attached to it by versions before
 * 0.5.0-alpha.2. Only read and detached now: no filter reads it and no code writes it; a frozen
 * document keeps it for good. Its successor is `dms:RenderRecord`.
 * - `mdStage`: the tool family of the last attempt (`docling`, `ocr`, `convert`, `text`); the
 *   filters follow it, not the free tool name `mdTool`.
 * - `mdOutcome`: `ok` closes the gap; `poor` and `empty` close it, except that a PDF then climbs
 *   from its text layer (`text`) to OCR and from OCR to docling; `skipped` closes it; `failed`
 *   keeps it open for the same family until the third try. At the last stage `poor` may come with
 *   the texts, which the module then stores for search.
 * - `mdTries`: tries of the family in `mdStage`, counted by the module.
 * - `mdPages`, `mdChars`, `mdTables`: figures of the result, if the renderer reports them.
 */
@ns("dms") @requires(Document) @noClone
export class Rendition {
  @indexed mdStage!: Enum<"docling" | "ocr" | "convert" | "text">;
  @indexed mdOutcome!: Enum<"ok" | "poor" | "empty" | "skipped" | "failed">;
  mdTries!: Int;
  mdTriedAt!: DateTime;
  mdTool!: string;
  mdToolVersion?: string;
  mdPages?: Int;
  mdChars?: Int;
  mdTables?: Int;
  mdNote?: string;
}

/**
 * Deprecated: record of unpacking an archive, attached to it by versions before 0.5.0-alpha.2. Only
 * read and detached now; its successor was `dms:UnpackRecord`, which is in turn replaced by
 * `dms:UnpackPending` and `dms:UnpackLog` since 0.7.0. A frozen document keeps it for good.
 * - `unpackOutcome`: `partial` while parts are being added; `ok`, `empty` and `skipped` (reason in
 *   `unpackNote`) close it; `failed` keeps an archive without parts open until the third try. An
 *   interrupted attempt stays `partial` for a clerk.
 * - `unpackParts`, `unpackBytes`: parts of this archive and their unpacked size, counted by the
 *   module.
 * - `unpackTreeParts`, `unpackTreeBytes`: on an outermost archive, the same for the whole tree of
 *   archives inside it, which the module limits.
 * - `unpackTries`: finished attempts; `unpackTotal`: entries the archive lists, if reported.
 */
@ns("dms") @requires(Document) @noClone
export class UnpackAttempt {
  @indexed unpackOutcome!: Enum<"partial" | "ok" | "empty" | "skipped" | "failed">;
  unpackParts!: Int;
  unpackBytes!: Int;
  unpackTreeParts?: Int;
  unpackTreeBytes?: Int;
  unpackTries!: Int;
  unpackTriedAt!: DateTime;
  unpackTool?: string;
  unpackToolVersion?: string;
  unpackTotal?: Int;
  unpackNote?: string;
}

/**
 * Work to do: unpack the archive whose content has the hex SHA-256 `sha256`. Attached by the module
 * to an archive (ZIP, tar, gzip, 7z) that is not frozen, when its content arrives or is replaced, by
 * `dms:retry` and by `dms:upgradeStock`; detached by `dms:finishUnpack` once the parts are stored.
 * An unpacker finds the archives to unpack through the named filter `unpack` and locks them there.
 * While it hangs at an archive, or at a part of one, the archive cannot be frozen. The kernel counts
 * the failed attempts (reported with `POST /v1/objects/{id}/fail`, or a lock by the filter that
 * expired): after three, or at once for an attempt reported as final, it attaches the failure type
 * `dms:UnpackPendingFailure` (failure context `dms:unpack`), and the archive leaves the filter until
 * the failure is resolved through the kernel's failure list.
 */
@ns("dms") @requires(Document) @noFreeze @retries(3) @failureContext("unpack")
export class UnpackPending {
  @indexed sha256!: string;
}

/**
 * The last unpacking of an archive that came through (`dms:finishUnpack`), written by the module;
 * freezes with the archive.
 * - `sha256`: the hex SHA-256 of the content unpacked. An archive with content carries
 *   `dms:UnpackPending`, its failure type, or an `UnpackLog` with the hash of its current content.
 * - `tool`, `toolVersion`: the unpacker; `at`: when the unpacking was finished.
 * - `partCount`, `byteCount`: the parts (also loose parts) stored or confirmed for that content and
 *   their size in bytes, counted by the module; `total`: the entries the archive lists, if reported.
 * - `notes`: what the unpacker or the module noted, each with a `code` (such as `link.skipped`,
 *   `name.shortened`, `dismissed`, `archive.recursive` for a part whose content is that of the
 *   archive or of an archive above it, which is not unpacked again and carries a log of its own
 *   with that note and no parts; the same for an archive whose chain of archives above runs in a
 *   circle; `archive.nesting_limit` in such a log of an archive with 32 archives or more above it,
 *   which is not unpacked either; the log of the outer archive names each such part with its
 *   `path` under the same code) and optionally the `path` in the archive, the `id` of a part and
 *   a `count` (such as the entries a summary note `link.skipped.more` stands for). A log brought
 *   over by `upgradeStock` from an unpacking record of an earlier version carries the record's
 *   free-text note as `archive.encrypted` or `archive.limit` when it named one of them, else as
 *   `legacy.note`; the text itself is not kept.
 * - `unpackKept` (since 0.7.0-alpha.25): the ids of the parts of earlier content (another
 *   `archiveSha256`) that the unpacking left in place on purpose: an open task on them or their
 *   images, a live reference, not proven free of references, frozen parts inside them. At most 200;
 *   `unpackKeptMore: true` when there are more or not all were read. The transaction check of
 *   archives lets these parts pass. A log written before 0.7.0-alpha.25 has neither: nothing
 *   recorded.
 */
@ns("dms") @requires(Document) @noClone
export class UnpackLog {
  sha256!: string;
  tool!: string;
  toolVersion?: string;
  at!: DateTime;
  partCount!: Int;
  byteCount!: Int;
  total?: Int;
  notes?: Struct<{ code: string; path?: string; id?: string; count?: Int }>[];
  unpackKept?: string[];
  unpackKeptMore?: boolean;
}

/**
 * Work to do (since 0.7.0-alpha.15, first form): read the e-invoice in the content whose hex
 * SHA-256 is `einvoiceSha256`. Attached by the module to a document that is not frozen, with content of
 * the media type `application/xml`, `text/xml` or `application/pdf`, in a channel whose switch
 * `einvoiceDetection` is on, when its content arrives or is replaced, and by `dms:retry` with
 * `what: "einvoice"`; detached by `dms:finishEInvoice`. A drone finds the documents through the
 * named filter `einvoice` and locks them there. The data the drone reads is no type of this module:
 * the drone writes it into another module's type with its own rights there. While the work hangs at
 * a document, the document cannot be frozen. The kernel counts the failed attempts (reported with
 * `POST /v1/objects/{id}/fail`, or a lock by the filter that expired): after three, or at once for
 * an attempt reported as final, it attaches the failure type `dms:EInvoicePendingFailure` (failure
 * context `dms:einvoice`), and the document leaves the filter until the failure is resolved
 * through the kernel's failure list.
 * The attribute names of this type and of `dms:EInvoiceLog` carry the prefix `einvoice`: both
 * attach to every document, other modules' subtypes included, and a condition that names an
 * attribute without its type resolves it through all attachable types, so the names are unique
 * across the system.
 */
@ns("dms") @requires(Document) @noFreeze @retries(3) @failureContext("einvoice")
export class EInvoicePending {
  @indexed einvoiceSha256!: string;
}

/**
 * The last reading of an e-invoice that came through (`dms:finishEInvoice`), written by the module;
 * freezes with the document.
 * - `einvoiceSha256`: the hex SHA-256 of the content read; new content with the same hash gets no
 *   work.
 * - `einvoiceOutcome`: `found` (an e-invoice was read), `none` (the content holds none, such as a
 *   PDF without an embedded invoice) or `failed` (it holds one that cannot be read).
 * - `einvoiceAt`: when the reading was finished; `einvoiceTool`, `einvoiceToolVersion`: the drone.
 * - `einvoiceNotes`: what the drone noted, each with a `code` (such as `einvoice.none`,
 *   `einvoice.invalid`) and optionally a `path`, an `id` and a `count`.
 */
@ns("dms") @requires(Document) @noClone
export class EInvoiceLog {
  einvoiceSha256!: string;
  @indexed einvoiceOutcome!: Enum<"found" | "none" | "failed">;
  einvoiceAt!: DateTime;
  einvoiceTool!: string;
  einvoiceToolVersion?: string;
  einvoiceNotes?: Struct<{ code: string; path?: string; id?: string; count?: Int }>[];
}

/**
 * An image taken from a document. Of a document that is not frozen, it is a part (`document`),
 * deleted with it, and `md` links to it as `images/<name>/<name>`. Of a frozen document, it is a
 * loose image (`of`, the document's end `looseImages`): an object of its own that the module
 * places in the rooms of the document and deletes with it, and `md` links to it as
 * `loose-images/<name>/<name>`. `looseOf` is the document's id, set by the module when it creates
 * the loose image and never to be changed; the module moves and deletes only loose images it
 * created itself with a matching `looseOf`. An image carries `document` or `of`, not both.
 * Never cloned (`@notClonable`): a clone of a document leaves its images out and is rendered anew;
 * an image cloned alone would be a second image of the same name at the same document.
 */
@ns("dms") @hasContent() @notClonable
export class Image {
  @partOf document?: Ref<Document, "images">;
  /** Loose image of a frozen document: the document. */
  @weak of?: Ref<Document, "looseImages", "0..n">;
  /** Of a loose image: the id of its document, set by the module; never changed. */
  @indexed looseOf?: string;
  @indexed name!: string;
  page?: Int;
  caption?: string;
}

/**
 * An inbound channel: one stream through which documents arrive (a scanner, a watched folder, an
 * upload gateway, a mailbox of another module). Never frozen.
 * - `name`, `kind`: a display name and the kind of stream, a free string of lowercase letters,
 *   digits and `-` (at most 32; documented: `scanner`, `folder`, `upload`, `mailbox`, `phone`).
 *   Views group only by attributes of their entry type, hence the kind here and not only as a
 *   facet type.
 * - `description`, `location`: shown only; `location` never holds credentials.
 * - `channelRoom`: the channel's own room; directly under the module room for a channel made by
 *   `dms:createChannel`, wherever it lies for a channel another module adopted. Linked by the
 *   module only. The ends of a channel carry the prefix `channel` because one object carries
 *   `dms:Channel` together with a facet type (`dms:ScanSource`, another module's mailbox) whose
 *   own ends may be called `room` or `readers`; a facet type must not reuse `channelRoom` or
 *   `channelReaders`.
 * - `ingestTypes`, `ingestRooms`: what an ingester must be allowed to do to deliver into the
 *   channel: create an object of every type in `ingestTypes` (empty: `dms:Document`) in every room
 *   in `ingestRooms` (room ids; empty: `channelRoom`). No read right is needed. Set by `dms:adoptChannel`.
 * - `channelReaders` (read only since 0.8.0): the accounts and groups on the seat `recipients` of
 *   the channel's room (kind `dms:channel`; since 0.8.0-alpha.5, with those still on its former
 *   name `readers`, which the update moves over), derived by the kernel from the seats (`@seat`); the right
 *   comes from the seat's profile `dms:readsChannel`. Seated and unseated through
 *   `dms:setChannelReaders`; a link or unlink is refused by the kernel (`attribute.derived`). At a
 *   channel whose room has no kind of `dms` (an adopted channel, a scan source of an earlier
 *   version) the kernel does not write it, and at a frozen channel it shows the holders when the
 *   channel was frozen. Weak, as before.
 * - `state`: `active`, `paused` (an administrator stopped the inbound direction) or `retired` (out
 *   of use; its documents stay). `failing` is deprecated (since 0.7.0-alpha.1): versions up to
 *   0.6.0-alpha.5 set it at three error reports in a row; the module no longer sets it, the step
 *   `channelFaults` of `dms:upgradeStock` turns it into `active` with a `dms:ChannelFault`, and it
 *   goes in a later version.
 * - A fault of the stream lies in `dms:ChannelFault`, items refused for good in
 *   `dms:RejectedCases`, both attached to the channel. A channel whose room the module made carries
 *   a task (`tasks:Task`, role `dms:intakeResponsible`) while it is `active` and its fault counts
 *   three errors in a row or more; see the module's developer documentation.
 * - The channel carries no times of its own (since 0.7.0-alpha.1; `lastImportAt` and `lastSeenAt`
 *   are no longer declared): its last delivery is the newest document at its end `arrivals`.
 * - Deprecated (since 0.7.0-alpha.1), only read: `failingSince`, `lastErrorAt`, `lastError`,
 *   `lastErrorText`, `lastErrorBy`, `errorRun` (the last error and the error reports in a row) and
 *   `rejectedCases`, `rejectedOpen`, `lastRejectedAt` (the items refused), as versions up to
 *   0.6.0-alpha.5 kept them. The module no longer writes them; the step `channelFaults` of
 *   `dms:upgradeStock` moves them into `dms:ChannelFault` and `dms:RejectedCases` and empties them.
 *   They go in a later version.
 * Every document that arrived through the channel points to it with `channel` (end `arrivals`).
 * - `channelReleased` (since 0.7.0-alpha.4): the documents released from the channel by
 *   `dms:releaseFromChannel` (their end `releasedFrom`, at most one channel per document), until
 *   `dms:returnToChannel` takes them back. Held by the channel, which is never frozen, so that a
 *   released document frozen later blocks neither the link's end nor the channel's delete; deleting
 *   the channel ends the links. Linked and unlinked by the module's carriers only.
 * - `einvoiceDetection` (since 0.7.0-alpha.15, first form): when true, documents of the channel
 *   (linked at `channel`, or lying in `channelRoom`) with content of the media type
 *   `application/xml`, `text/xml` or `application/pdf` get `dms:EInvoicePending` with each new
 *   content, for a drone that reads e-invoices. Off when absent. Set by `dms:createChannel`;
 *   changed only by a channel admin at a channel the module made, or by the carrier of the module
 *   that owns an adopted channel (hook `guardChannel`): it decides that the content is read into
 *   another module's data. Turning it on attaches nothing to
 *   documents already stored (`dms:retry` with `what: "einvoice"` does, per document); turning it
 *   off detaches nothing: work attached stays until it is finished or started again.
 * - Never cloned (`@notClonable`): the room takes one channel and each released document one, the
 *   readers are the seat of the room, and room, kind and ingest lists are the module's.
 * - `formerRooms` (since 0.7.0-alpha.6): the rooms an adopted channel lay in before
 *   `dms:adoptChannel` moved it, while documents of the channel may still lie there by a placement
 *   of their own (from `dms:import`); emptied once they are through (`dms:adoptChannel` with `next`,
 *   or the steps `movedDocuments` and `movedChannels` of `dms:upgradeStock`). Written by the
 *   module's carriers only.
 */
@ns("dms") @noFreeze @notClonable @defaultView({ icon: "channel.svg", views: ["dms:channels"] })
export class Channel {
  @indexed @searchable name!: string;
  @indexed @searchable kind!: string;
  description?: string;
  location?: string;
  channelRoom?: Ref<Room, "channel", "0..1">;
  ingestTypes?: string[];
  ingestRooms?: string[];
  formerRooms?: string[];
  einvoiceDetection?: boolean;
  @seat("channel", ["recipients", "readers"]) @weak channelReaders!: Ref<Carrier, "readableChannels">[];
  channelReleased!: Ref<Document, "releasedFrom", "0..1">[];
  @indexed state!: Enum<"active" | "paused" | "failing" | "retired">;
  failingSince?: DateTime;
  lastErrorAt?: DateTime;
  @indexed lastError?: string;
  lastErrorText?: string;
  lastErrorBy?: string;
  errorRun?: Int;
  rejectedCases?: Struct<{ code: string; ref: string; at?: DateTime; ingester?: string }>[];
  rejectedOpen?: Int;
  lastRejectedAt?: DateTime;
}

/**
 * The fault of an inbound channel: the run of errors its ingesters report (`dms:reportChannel`
 * with `error`), attached to the channel at the first error and written by the module only.
 * - `code`, `text`, `reportedBy`: the last error reported (its code, searchable; its text, never
 *   credentials; the reporting ingester, if named).
 * - `since`: the first error of the run; `lastAt`: the last one.
 * - `run`: the error reports in a row. From three on, a channel whose room the module made carries
 *   the task of `dms:intakeResponsible` while it is `active`.
 * Taken off, with its task, by a report that the stream works (`ok`), by an import into the channel
 * that comes through, and by `dms:resolveChannel`.
 */
@ns("dms") @requires(Channel)
export class ChannelFault {
  @indexed code!: string;
  text?: string;
  since!: DateTime;
  lastAt!: DateTime;
  reportedBy?: string;
  run!: Int;
}

/**
 * The items ingesters reported as refused for good at an inbound channel (`dms:reportChannel` with
 * `rejected`), attached to the channel and written by the module.
 * - `cases`: the items (`code`, the sender's key `ref`, never content; `at` and `ingester` if
 *   reported), merged by `code` and `ref`, at most 1,000; beyond, `open` counts on.
 * - `open`: the number of items open; `reportedAt`: when the last one was reported.
 * It stays when the stream works again: a person clears it by detaching the type, or by emptying
 * `cases` and setting `open` to 0.
 */
@ns("dms") @requires(Channel)
export class RejectedCases {
  cases?: Struct<{ code: string; ref: string; at?: DateTime; ingester?: string }>[];
  open!: Int;
  reportedAt?: DateTime;
}

/**
 * Deprecated (since 0.7.0-alpha.3), only read: a scan source (a scanner or a watched folder) of a
 * version before 0.6.0, a facet of the inbound channel of kind `scanner` on the same object. The
 * channel's attributes count (`dms:Channel`: `name`, `location`, `channelRoom`, `channelReaders`,
 * ...); the attributes below are those of 0.5, kept so that the upgrade can copy them to the
 * channel and so that frozen documents still show where they came from (`source`, end `imports`).
 * No operation creates a scan source any more: a scanner is a channel of kind `scanner`
 * (`dms:createChannel`). The type has no default view (the view `sources` is gone); its channels
 * are found under `channels`. It goes in a later version, with `dms:Document.source`.
 * Since 0.8.0-alpha.5 it no longer `@requires(Channel)`: a type with `@requires` is a facet, and
 * the kernel counts neither a facet nor a type attached later (`dms:Channel`, attached by the
 * upgrade) as an original type of an object, which deleting a whole needs (`delete` on `*` or on
 * an original type the deleter reads). A channel made from a scan source of 0.5 had no original
 * type then, and `deleteChannel` was refused. Every scan source that is not frozen carries
 * `dms:Channel` since the upgrade to 0.6.
 */
@ns("dms")
export class ScanSource {
  @indexed name!: string;
  location?: string;
  description?: string;
  room!: Ref<Room, "scanSource", "0..1">;
  @weak readers!: Ref<Carrier, "readableScanSources">[];
}

/**
 * A binder (file folder) that collects documents: since 0.8.0 a folder type of the kernel
 * (`extends base:Folder`, `folderTypes` in `module.ts`), with the same ids as before. Its name is
 * the folder's `name` and its documents are the folder's `items`, a datum of the binder: filing a
 * document needs the right to write the binder and to read the document, also when the document is
 * frozen. The filing protects nothing: whoever may delete a document deletes it, and it leaves
 * every binder. Every object shows its folders at the kernel's end `_folders` (the end `binders` of
 * a document is gone). The kernel's module sync moves the binders of earlier versions (kernel
 * feature `folder-supertype`): it gives each the folder part and moves `name` and `items` into it
 * (`itemsFrom` and `nameFrom` in `module.ts`). An upload into a
 * binder will go to `dms:intoBinder` once the kernel offers uploads into folders. Rights on
 * `dms:Binder` cover its folder part. A binder is never frozen.
 */
@ns("dms") @noFreeze @defaultView({ icon: "binder.svg", views: ["dms:binders"] })
export class Binder extends Folder {
  description?: string;
}
