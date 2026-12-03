import type { ProfileDef, FilterDef, CarrierDef, OperationDef, HookDef } from "@i3cm/lib";

export const module = { name: "dms", requires: ["base"], mandatory: true };
export const rooms: string[] = ["dms"];
export const profiles: ProfileDef[] = [
  { name: "reader", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Rendition", "dms:UnpackAttempt", "dms:Image", "dms:ScanSource", "dms:Binder"], room: "root" } ] },
  /** Files documents; may remove a rendition record to have a document rendered again, and the parts, record and `unpackState` of an archive to have it unpacked again. */
  { name: "clerk", includes: ["dms:reader"],
    selfService: "administers all documents and their images; assigning a document to a scan source or an image to a document is filing work and opens them to that source's readers by design",
    rights: [
    { sign: "+", art: ["write", "create", "delete"], types: ["dms:Document", "dms:Image", "dms:Binder"], room: "root" },
    /** a move checks every part of the object, so also the attached rendering record */
    { sign: "+", art: ["place", "remove"], types: ["dms:Document", "dms:Rendition", "dms:UnpackAttempt", "dms:Image", "dms:Binder"], room: "root" },
    { sign: "+", art: ["write", "delete"], types: ["dms:Rendition", "dms:UnpackAttempt"], room: "root" } ] },
  /**
   * Reads the documents (with their rendering records and images) of the scan sources that name the
   * account or one of its groups in `readers`, also after a document was filed into another module's
   * room: the right follows the source. Reads those scan sources themselves in the module room.
   */
  { name: "sourceReader", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document", "dms:Rendition", "dms:UnpackAttempt"], room: "root", when: "source.readers = %me" },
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
   * For unpackers that take the files out of archives: read documents everywhere (also attachments
   * in other modules' rooms), record attempts. Cannot create or change documents; the parts are
   * stored through the module's operations.
   */
  { name: "unpacker", rights: [
    { sign: "+", art: ["read"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["read", "create", "write"], types: ["dms:UnpackAttempt"], room: "root" } ] },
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
   * `contentHash`, the texts of renderers, deleting the images of an earlier `md` when a document is
   * rendered again, and discarding derived results when the content is replaced; creates the parts
   * of archives and deletes them with new content of their archive (documents with a `container`
   * only). Creating is unconditional: the core checks a conditional create of a carrier at the end
   * of the order against the caller, who may not create documents.
   */
  { name: "keeper",
    selfService: "held only by the module's carrier, which writes only inside the module's operations and hooks",
    rights: [
    { sign: "+", art: ["read", "write"], types: ["dms:Document", "dms:ScanSource"], room: "root" },
    { sign: "+", art: ["read", "delete"], types: ["dms:Image"], room: "root" },
    { sign: "+", art: ["create"], types: ["dms:Document"], room: "root" },
    { sign: "+", art: ["delete"], types: ["dms:Document"], room: "root", when: "container.exists()" },
    { sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition"], room: "root" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:UnpackAttempt"], room: "root" },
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
 *   outcome `ok`, or `poor` with texts at the last stage of the media type, images left from an
 *   earlier `md` are deleted first;
 * - `setMdplain {id, mdplain}` stores `mdplain` for a document that has `md` but none (filter
 *   `needsMdplain`), for renderers and clerks;
 * - `addParts {id, parts: [{upload, mediaType, path, size, filename?}], contentHash?, tool?, toolVersion?}` stores
 *   up to 50 files of an archive as its parts (filter `needsUnpack`, profile `unpacker`); a path the
 *   archive has a part for already refuses the call (`dms.duplicate_part`); the archive gets
 *   `unpackState` `started` and leaves the list, archives inside wait (`waiting`);
 * - `finishUnpack {id, outcome, contentHash?, tool?, toolVersion?, total?, note?, md?, mdplain?}` closes the
 *   attempt: `ok`, `empty` (not with parts), `skipped` or `failed`, with the table of contents as
 *   `md`, and releases the archives inside;
 * - `createScanSource {name, parent?, location?, description?, readers?}` creates a scan source
 *   with its own room under `parent` (by default the module room `dms`);
 * - `onContent` is the content hook.
 */
export const operations: OperationDef[] = [
  { name: "import", impersonates: ["system"] },
  { name: "render", impersonates: ["system"] },
  { name: "setMdplain", impersonates: ["system"] },
  { name: "addParts", impersonates: ["system"] },
  { name: "finishUnpack", impersonates: ["system"] },
  { name: "createScanSource", impersonates: ["rooms"] },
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
 * tried yet, or whose family failed fewer than three times. A PDF climbs a ladder: its text layer
 * first (family `text`), OCR after the text layer was judged `poor` or `empty`, docling after OCR
 * was judged `poor` or `empty`. Media types are compared as stored, without parameters. Mails carry
 * `md` from their import and never match.
 */
export const filters: Record<string, FilterDef> = {
  /** DOCX, PPTX, XLSX; PDFs after OCR judged them `poor` or `empty`. */
  needsMdDocling: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and ((_content.mediaType in ('application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet') and mdStage.empty())
      or (_content.mediaType = 'application/pdf' and mdStage = 'ocr' and mdOutcome in ('poor', 'empty'))
      or (_content.mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet') and mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3))` },
  /** The text layer of PDFs not tried yet; recorded as family `text`. */
  needsMdTextLayer: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType = 'application/pdf'
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  /** Images (TIFF, JPEG, PNG, WebP, BMP, GIF), and PDFs after their text layer was judged `poor` or `empty`. */
  needsMdOcr: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and ((_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif') and mdStage.empty())
      or (_content.mediaType = 'application/pdf' and mdStage = 'text' and mdOutcome in ('poor', 'empty'))
      or (_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf') and mdStage = 'ocr' and mdOutcome = 'failed' and mdTries < 3))` },
  /** ODT, ODS, ODP, DOC, XLS, PPT, RTF. */
  needsMdConvert: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf')
    and (mdStage.empty() or (mdStage = 'convert' and mdOutcome = 'failed' and mdTries < 3))` },
  /** Plain text, HTML, CSV, Markdown, and text parts of mails: delivery reports, headers, calendar entries, AMP. */
  needsMdText: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty() or (mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3))` },
  /**
   * Like needsMdOcr, but also PDFs not tried yet: for an OCR renderer where no text layer renderer
   * runs. It overlaps needsMdTextLayer on fresh PDFs; a renderer takes them by lock, so none is done
   * twice.
   */
  needsMdOcrFirst: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and ((_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf') and mdStage.empty())
      or (_content.mediaType = 'application/pdf' and mdStage = 'text' and mdOutcome in ('poor', 'empty'))
      or (_content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf') and mdStage = 'ocr' and mdOutcome = 'failed' and mdTries < 3))` },
  /**
   * The documents of the first five lists in one condition (their union would exceed the kernel's
   * limit of terms): overview and figures, not meant for locking.
   */
  needsMd: { type: "dms:Document", where: `_content.exists() and _texts.md.empty()
    and _content.mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf', 'text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html')
    and (mdStage.empty()
      or (_content.mediaType = 'application/pdf' and mdStage in ('text', 'ocr') and mdOutcome in ('poor', 'empty'))
      or (mdOutcome = 'failed' and mdTries < 3
        and ((mdStage = 'docling' and _content.mediaType in ('application/pdf', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'application/vnd.openxmlformats-officedocument.presentationml.presentation', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'))
          or (mdStage = 'ocr' and _content.mediaType in ('image/tiff', 'image/jpeg', 'image/png', 'image/webp', 'image/bmp', 'image/gif', 'application/pdf'))
          or (mdStage = 'convert' and _content.mediaType in ('application/vnd.oasis.opendocument.text', 'application/vnd.oasis.opendocument.spreadsheet', 'application/vnd.oasis.opendocument.presentation', 'application/msword', 'application/vnd.ms-excel', 'application/vnd.ms-powerpoint', 'application/rtf', 'text/rtf'))
          or (mdStage = 'text' and _content.mediaType in ('text/plain', 'text/html', 'text/csv', 'text/markdown', 'message/delivery-status', 'text/rfc822-headers', 'text/calendar', 'application/ics', 'text/x-amp-html', 'application/pdf')))))` },
  /** Documents with md but without mdplain (the searched text); stored with setMdplain. */
  needsMdplain: { type: "dms:Document", where: "_texts.md.exists() and _texts.mdplain.empty()" },
  /**
   * Work list of the unpackers: archives (ZIP, tar, gzip) not unpacked yet, or failed fewer than
   * three times before they had parts. An archive with parts (`unpackState` `started`) leaves the
   * list for good: a lock takes an object with all its parts, and a lock on more objects than an
   * account may hold would fail for the whole list. An archive inside another waits (`waiting`)
   * until that one is finished.
   */
  needsUnpack: { type: "dms:Document", where: `_content.exists()
    and _content.mediaType in ('application/zip', 'application/x-zip-compressed', 'application/x-tar', 'application/gzip', 'application/x-gzip', 'application/x-gtar', 'application/x-compressed-tar')
    and unpackState.empty()
    and (unpackOutcome.empty() or (unpackOutcome = 'failed' and unpackTries < 3))` },
};
