import { ns, hasContent, texts, noGrep, indexed, partOf, requires, Ref, LocalDate, DateTime, Int, Enum, AnyObject } from "@i3cm/lib";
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
 * - `vision`: Markdown describing what the pages or the image show, written by a vision model
 *   (`storeVision`) after `md`; not searched, a model's description must not change the hits.
 * A document can be attached to any object through `concerns`; every object then shows its
 * documents at the opposite end `documents`. `contentHash` is the duplicate key with its method as
 * prefix (`sha256:<hex>` for files); `duplicateOf` points to the original with the same content.
 */
@ns("dms") @hasContent()
@texts("txt:text/plain", "html:text/html", "md:text/markdown", "mdplain:text/markdown", "vision:text/markdown")
@noGrep("txt", "html", "md", "vision")
export class Document {
  @indexed title!: string;
  @indexed documentDate?: LocalDate;
  @indexed sender?: string;
  concerns!: Ref<AnyObject, "documents">[];
  @indexed contentHash?: string;
  source?: Ref<ScanSource, "imports", "0..n">;
  duplicateOf?: Ref<Document, "duplicates", "0..n">;
}

/**
 * Record of the last attempt to produce `md` for a document, attached to it. Written by the
 * operation that stores the result of a renderer, in the renderer's identity; a clerk removes it to
 * have the document rendered again.
 * - `mdStage`: the tool family of the last attempt (`docling`, `ocr`, `convert`, `text`); the
 *   filters follow it, not the free tool name `mdTool`.
 * - `mdOutcome`: `ok` closes the gap; `poor` and `empty` close it, except that a PDF then goes on to
 *   OCR; `skipped` closes it; `failed` keeps it open for the same family until the third try.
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
 * Record of the jobs of a vision model for a document (the text `vision`), attached to it. Written
 * by the operations `storeVision` and `failVision` in the caller's identity; a clerk removes it to
 * have the document described again.
 * - `visionOutcome`: `done` (the text is stored), `retry` (a passing fault; the document stays in
 *   `needsVision`), `failed` (given up: reported so, or the third try).
 * - `visionTries`: jobs reported for the document, counted by the module.
 * - `visionErrorId`, `visionNote`: the fault of the last failed job.
 * - `visionPages`, `visionChars`: figures of the result, if the drone reports them.
 */
@ns("dms") @requires(Document)
export class VisionAttempt {
  @indexed visionOutcome!: Enum<"done" | "retry" | "failed">;
  visionTries!: Int;
  visionTriedAt!: DateTime;
  visionToolVersion?: string;
  visionPages?: Int;
  visionChars?: Int;
  visionErrorId?: string;
  visionNote?: string;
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
 * A scan source (a scanner or a watched folder) with its own room; documents imported from it
 * live there. `readers` are the accounts and groups allowed to read its documents. `location`
 * is shown only; it never holds credentials.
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
