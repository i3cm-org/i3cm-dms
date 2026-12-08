# 0009 — Renderings are recorded per tool family, and a PDF climbs a ladder

- Status: accepted
- Date: 2026-11-30

## Context

Different tools suit different files, and the same PDF may need more than one try: its text layer may be missing or poor, OCR may be poor on a born-digital file. Renderers should not repeat each other's work forever.

## Decision

1. One rendering record per document names the tool family (`docling`, `ocr`, `convert`, `text`), the outcome (`ok`, `poor`, `empty`, `skipped`, `failed`) and the tries of that family, counted by the module.
2. A PDF goes to its text layer first, then to OCR if the text layer is judged `poor` or `empty`, then to docling if OCR is judged so. `failed` moves nothing up the ladder; after three failures of a family the document leaves its list.
3. `render` refuses a family that does not handle the media type (`dms.stage_mismatch`). `poor` with texts is accepted only at the last stage, so a weak text is kept for search.

## Alternatives considered

- **docling first for PDFs (the order of 0.2):** replaced by the ladder from the renderers' experience with scans: text layer, then OCR, then docling. The module cannot tell a scan from a born-digital PDF by its media type, so the ladder applies to every PDF.

## Consequences

Each family has its own list, and the record shows what was tried. A PDF with a usable text layer ends at the text layer and is not passed to docling. With 0.5 the ladder stays as the quick first text, and docling runs afterwards on every PDF and scan and replaces `md` when it succeeds (see [0016](0016-docling-after-the-first-text.md)).

## Update for 0.5.0-alpha.2

The rendering record is an object of its own (`dms:RenderRecord`) and the work lists select it (see
[0017](0017-records-are-objects-of-their-own.md)); families, outcomes, tries and the ladder are
unchanged. Frozen documents are on the ladder like any other.

## Update for 0.5.0-alpha.3

Images join the ladder after OCR: OCR stays their last stage (`poor` with `md` is kept), and an
image in which OCR found no text (`empty`) goes on to docling through `needsMdDocling`. The family
docling therefore handles images (TIFF, JPEG, PNG, WebP, BMP, GIF); `render` takes
`stage: "docling"` for them. A fresh image still goes to OCR first. docling after a successful
first text (see [0016](0016-docling-after-the-first-text.md)) is not a stage of the ladder: it
has its own lists and its own count of tries (`doclingOutcome`, `doclingTries`), so the record's
`mdStage`, `mdOutcome` and `mdTries` keep telling what the ladder did until docling succeeds.
