import type { ProfileDef, FilterDef, CarrierDef, OperationDef, HookDef } from "@i3cm/lib";

export const module = { name: "dms", requires: ["base"], mandatory: true };
export const rooms: string[] = ["dms"];
export const profiles: ProfileDef[] = [
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Rendition", "dms:VisionAttempt", "dms:Image", "dms:ScanSource", "dms:Binder"], room: "root" } ] },
  /** Files documents; may remove a rendition or vision record to have a document rendered or described again. */
  { name: "clerk", includes: ["dms:reader"],
    selfService: "administers all documents and their images; assigning a document to a scan source or an image to a document is filing work and opens them to that source's readers by design",
    rights: [
    { sign: "+", art: ["write", "create", "delete"], types: ["dms:Document", "dms:Image", "dms:Binder"], room: "root" },
    /** a move checks every part of the object, so also the attached records */
    { sign: "+", art: ["place", "remove"], types: ["dms:Document", "dms:Rendition", "dms:VisionAttempt", "dms:Image", "dms:Binder"], room: "root" },
    { sign: "+", art: ["write", "delete"], types: ["dms:Rendition", "dms:VisionAttempt"], room: "root" } ] },
  /**
   * Reads the documents (with their rendering records and images) of the scan sources that name the
   * account or one of its groups in `readers`, also after a document was filed into another module's
   * room: the right follows the source. Reads those scan sources themselves in the module room.
   */
  { name: "sourceReader", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Rendition", "dms:VisionAttempt"], room: "root", when: "source.readers = %me" },
    { sign: "+", art: ["read"], types: ["dms:Image"], room: "root", when: "document.source.readers = %me" },
    { sign: "+", art: ["read"], types: ["dms:ScanSource"], room: "dms", when: "readers = %me" } ] },
  /**
   * For renderers that produce `md` from the content: read documents and images everywhere (also
   * attachments in other modules' rooms), record attempts. Cannot change a document's attributes,
   * content or texts; results are stored through the module's operation.
   */
  { name: "renderer", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Image"], room: "root" },
    { sign: "+", art: ["create", "write"], types: ["dms:Rendition"], room: "root" },
    { sign: "+", art: ["create"], types: ["dms:Image"], room: "root" } ] },
  /**
   * For the drone of a vision model (work list `needsVision`): read documents everywhere and lock
   * them by recording jobs. Cannot change a document; the text `vision` is stored through the
   * module's operations.
   */
  { name: "visionRenderer", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["create", "write"], types: ["dms:VisionAttempt"], room: "root" } ] },
  /** For scan importers: may create documents in the scan sources, reads nothing. */
  { name: "importer", rights: [
    { sign: "+", art: ["create"], types: ["dms:Document"], room: "dms" } ] },
  /** Manages scan sources and names their readers. */
  { name: "sourceAdmin",
    selfService: "naming the readers of a scan source is the purpose of this administering profile; they read the documents of the source in every room, and only the import or a clerk ties a document to a source",
    rights: [
    { sign: "+", art: ["read", "write", "create", "delete"], types: ["dms:ScanSource"], room: "dms" },
    { sign: "+", art: ["read"], types: ["base:Carrier"], room: "root" } ] },
  /**
   * Only for the module's carrier `system`: acts inside the module's operations and hooks, which
   * check what callers may do: duplicate search, `lastImportAt`, links to sources and originals,
   * `contentHash`, the texts of renderers and of the vision model, deleting the images of an earlier `md` when a document is
   * rendered again, and discarding derived results when the content is replaced.
   */
  { name: "keeper",
    selfService: "held only by the module's carrier, which writes only inside the module's operations and hooks",
    rights: [
    { sign: "+", art: ["read", "write"], types: ["dms:Document", "dms:ScanSource"], room: "root" },
    { sign: "+", art: ["read", "delete"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition", "dms:VisionAttempt"], room: "root" },
    /** the rooms of scan sources, so that `get` on a source shows its end `room` */
    { sign: "+", art: ["read"], types: ["base:Room"], room: "dms" } ] },
  /** Only for the module's carrier `rooms`: gives each scan source its own room under the module room. */
  { name: "roomMaker", rights: [
    { sign: "+", art: ["create"], types: ["base:Room"], room: "dms" },
    { sign: "+", art: ["read"], types: ["base:Room"], room: "root" },
    { sign: "+", art: ["read", "remove", "place"], types: ["dms:ScanSource"], room: "dms" } ] },
];

/** The module's own identities for its operations and hooks. */
export const carriers: CarrierDef[] = [
  { name: "system", profiles: ["keeper"] },
  { name: "rooms", profiles: ["roomMaker"] },
];
/**
 * Code in `ops/` (WebAssembly component):
 * - `import {upload, mediaType, filename?, source?, room?, title?, documentDate?, sender?, concerns?}`
 *   stores a file as a document in a scan source (its room), a room or the module room; refuses a file already
 *   imported from the same source (`dms.duplicate`), otherwise links duplicates to the original;
 * - `render {id, stage, outcome, tool, toolVersion?, pages?, chars?, tables?, note?, md?, mdplain?,
 *   images?}` stores a renderer's result: rendering record, images, `md` and `mdplain`; with the
 *   outcome `ok`, images left from an earlier `md` are deleted first;
 * - `setMdplain {id, mdplain}` stores `mdplain` for a document that has `md` but none (filter
 *   `needsMdplain`), for renderers and clerks;
 * - `createScanSource {name, parent?, location?, description?, readers?}` creates a scan source
 *   with its own room under `parent` (by default the module room `dms`);
 * - `visionJob {id}`, `storeVision {id, status: "done", texts: {vision}, metrics?, toolVersion?}` and
 *   `failVision {id, status: "failed" | "retry", errorId, description, hint?}`: the job contract of
 *   the drones for the work list `needsVision` (input, result, fault);
 * - `onContent` is the content hook.
 */
export const operations: OperationDef[] = [
  { name: "import", impersonates: ["system"] },
  { name: "render", impersonates: ["system"] },
  { name: "setMdplain", impersonates: ["system"] },
  { name: "createScanSource", impersonates: ["rooms"] },
  { name: "visionJob", impersonates: ["system"] },
  { name: "storeVision", impersonates: ["system"] },
  { name: "failVision", impersonates: ["system"] },
  { name: "onContent", impersonates: ["system"] },
  { name: "checkSourceLink" },
];
export const hooks: HookDef[] = [
  /** New content of a document (also of subtypes): new `contentHash`, derived results discarded. */
  { type: "dms:Document", on: "content", phase: "after", op: "onContent" },
  /**
   * Linking a document to a scan source opens it to the source's readers in every room: needs the
   * right to write the document (the carrier when importing, clerks when filing).
   */
  { type: "dms:Document", on: "link", end: "source", phase: "before", op: "checkSourceLink" },
];

/**
 * Work lists of the renderers, one per tool family; a renderer locks documents by them. Each holds
 * documents with content but without `md` whose media type the family handles and that were not
 * tried yet, or whose family failed fewer than three times. A PDF judged `poor` or `empty` by docling
 * moves on to OCR. Media types are compared as stored, without parameters. Mails carry `md` from
 * their import and never match.
 */
export const filters: Record<string, FilterDef> = {
  /** PDF, DOCX, PPTX, XLSX. */
  needsMdDocling: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet')
    and (mdStage.empty() or (mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3))` },
  /** Images (TIFF, JPEG, PNG, WebP, BMP, GIF), and PDFs after docling judged them `poor` or `empty`. */
  needsMdOcr: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and ((_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage.empty())
      or (_content.mediaType = 'application/pdf' and mdStage = 'docling' and mdOutcome in ('poor', 'empty'))
      or (_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf') and mdStage = 'ocr' and mdOutcome = 'failed' and mdTries < 3))` },
  /** ODT, ODS, ODP, DOC, XLS, PPT, RTF. */
  needsMdConvert: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf')
    and (mdStage.empty() or (mdStage = 'convert' and mdOutcome = 'failed' and mdTries < 3))` },
  /** Plain text, HTML, CSV, Markdown. */
  needsMdText: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown')
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  /**
   * Like needsMdOcr, but also PDFs not tried yet: for an OCR renderer where no docling renderer
   * runs. The two lists overlap on fresh PDFs; a renderer takes them by lock, so none is done twice.
   */
  needsMdOcrFirst: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and ((_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf') and mdStage.empty())
      or (_content.mediaType = 'application/pdf' and mdStage = 'docling' and mdOutcome in ('poor', 'empty'))
      or (_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf') and mdStage = 'ocr' and mdOutcome = 'failed' and mdTries < 3))` },
  /** All of them: overview and figures, not meant for locking. */
  needsMd: { type: "dms:Document", where: "@needsMdDocling or @needsMdOcr or @needsMdConvert or @needsMdText" },
  /** Documents with md but without mdplain (the searched text); stored with setMdplain. */
  needsMdplain: { type: "dms:Document", where: "_texts.md.exists() and _texts.mdplain.empty()" },
  /**
   * Work list of the vision drone: PDFs and images (PNG, JPEG, TIFF) with `md` but without `vision`,
   * not given up yet (no job, or the last one is to be retried).
   */
  needsVision: { type: "dms:Document", where: `_content.exists() and _texts.md.exists() and _texts.vision.empty()
    and _content.mediaType in ('application/pdf', 'image/png', 'image/jpeg', 'image/tiff')
    and (visionOutcome.empty() or visionOutcome = 'retry')` },
};
