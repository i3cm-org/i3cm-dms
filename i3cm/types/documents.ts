import { ns, hasContent, texts, noGrep, indexed, partOf, inheritsRights, requires, Ref, LocalDate, DateTime, Int, Enum, AnyObject } from "@i3cm/lib";
import { Carrier, Room } from "@i3cm/base";

/**
 * A document: binary content with its media type and file name (`_content.mediaType`,
 * `_content.filename`), versions from the object history, and four texts:
 * - `txt`: the plain-text part of a mail, verbatim (empty for scans and files);
 * - `html`: the HTML part of a mail, verbatim (empty for scans and files);
 * - `md`: the best Markdown of the content; images only as links to the parts in `images`, never
 *   embedded;
 * - `mdplain`: `md` without images, stored together with `md` by the renderer or later with
 *   `setMdplain`. Only this text is searched.
 * A document can be attached to any object through `concerns`; every object then shows its
 * documents at the opposite end `documents`. `contentHash` is the duplicate key with its method as
 * prefix (`sha256:<hex>` for files); `duplicateOf` points to the original with the same content.
 * A file taken out of an archive is a part of it (`container`, its path in `archivePath`): it lies
 * in the rooms of its archive, is read and written with the rights on the archive, moves with it and
 * is deleted with it; `archiveId` repeats the archive's id for searching (queries do not follow
 * references). The `md` of an archive is its table of contents.
 */
@ns("dms") @hasContent()
@texts("txt:text/plain", "html:text/html", "md:text/markdown", "mdplain:text/markdown")
@noGrep("txt", "html", "md")
export class Document {
  @indexed title!: string;
  @indexed documentDate?: LocalDate;
  @indexed sender?: string;
  concerns!: Ref<AnyObject, "documents">[];
  @indexed contentHash?: string;
  source?: Ref<ScanSource, "imports", "0..n">;
  duplicateOf?: Ref<Document, "duplicates", "0..n">;
  @partOf @inheritsRights container?: Ref<Document, "parts", "0..n">;
  @indexed archivePath?: string;
  /** Id of the archive (`container`), kept by the module so that the parts of an archive can be searched. */
  @indexed archiveId?: string;
  /**
   * Of an archive, kept by the module: `started` once it has parts (it then leaves the unpackers'
   * work list for good), `waiting` until the archive it is a part of is finished.
   */
  @indexed unpackState?: Enum<"waiting" | "started">;
}

/**
 * Record of the last attempt to produce `md` for a document, attached to it. Written by the
 * operation that stores the result of a renderer, in the renderer's identity; a clerk removes it to
 * have the document rendered again.
 * - `mdStage`: the tool family of the last attempt (`docling`, `ocr`, `convert`, `text`); the
 *   filters follow it, not the free tool name `mdTool`.
 * - `mdOutcome`: `ok` closes the gap; `poor` and `empty` close it, except that a PDF then climbs
 *   from its text layer (`text`) to OCR and from OCR to docling; `skipped` closes it; `failed`
 *   keeps it open for the same family until the third try. At the last stage `poor` may come with
 *   the texts, which the module then stores for search.
 * - `mdTries`: tries of the family in `mdStage`, counted by the module.
 * - `mdPages`, `mdChars`, `mdTables`: figures of the result, if the renderer reports them.
 */
@ns("dms") @requires(Document)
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
 * Record of unpacking an archive, attached to it. Written by the operations that store what an
 * unpacker takes out, in the unpacker's identity. To have an archive unpacked again, a clerk
 * deletes its parts, removes this record and ends `unpackState`.
 * - `unpackOutcome`: `partial` while parts are being added; `ok`, `empty` and `skipped` (reason in
 *   `unpackNote`) close it; `failed` keeps an archive without parts open until the third try. An
 *   interrupted attempt stays `partial` for a clerk.
 * - `unpackParts`, `unpackBytes`: parts of this archive and their unpacked size, counted by the
 *   module.
 * - `unpackTreeParts`, `unpackTreeBytes`: on an outermost archive, the same for the whole tree of
 *   archives inside it, which the module limits.
 * - `unpackTries`: finished attempts; `unpackTotal`: entries the archive lists, if reported.
 */
@ns("dms") @requires(Document)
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

/** An image taken from a document; part of it and deleted with it. `md` links to it by `name`. */
@ns("dms") @hasContent()
export class Image {
  @partOf document!: Ref<Document, "images">;
  @indexed name!: string;
  page?: Int;
  caption?: string;
}

/**
 * A scan source (a scanner or a watched folder) with its own room directly under the module room;
 * documents imported from it live there. `readers` names the accounts and groups meant to read its
 * documents; the right itself comes from an assignment of `dms:sourceReader` at the source's room.
 * `location` is shown only; it never holds credentials.
 */
@ns("dms")
export class ScanSource {
  @indexed name!: string;
  location?: string;
  description?: string;
  lastImportAt?: DateTime;
  room!: Ref<Room, "scanSource", "0..1">;
  readers!: Ref<Carrier, "readableScanSources">[];
}

/** A binder (file folder) that collects documents; files copied into it become documents. */
@ns("dms")
export class Binder {
  @indexed name!: string;
  description?: string;
}
