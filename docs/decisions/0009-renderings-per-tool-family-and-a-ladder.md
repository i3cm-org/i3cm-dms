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

## Addendum for 0.5.0-alpha.7: a ladder without OCR

The OCR stage is gone. docling renders every PDF and every image and does its own OCR, so a
separate OCR stage only delayed the better text. Points 1 and 2 change as follows; the rest of
this record stands.

- **PDFs.** A PDF goes to its text layer first, then to docling, whatever the text layer's outcome.
  The text layer gives only a provisional text: `ok` and `poor` with `md` store it, so the document
  can be found at once, and docling replaces it as soon as it delivers `ok`. A PDF whose text
  layer left no `md` goes to docling through `needsMdDocling`, one with a provisional `md` through
  `needsMdDoclingAfter` (see [0016](0016-docling-after-the-first-text.md)). The text layer is no
  last stage, but its `poor` text is kept, not discarded; the error `dms.poor_not_final` is gone.
- **Images** go to docling at once; docling is their only and last stage.
- **docling is the last stage** of every PDF and image. If docling does not deliver `ok`, a
  provisional text stays; without one, `poor` with `md` is kept (a weak text beats none).
- **Lists.** `needsMdOcr` and `needsMdOcrFirst` are gone; `needsMdDocling`, `needsMdDoclingAfter`
  and `needsMd` take their documents. Office formats, conversion and plain text are unchanged.
- **Records of earlier versions** with the family `ocr` stay readable. Without `md` they go to
  docling whatever their outcome, with `md` judged `ok` or `poor` to docling after an earlier
  stage; a clerk's `retry` resets them like any other.
- **`render`** refuses the stage `ocr` with `dms.bad_stage`. This breaks OCR renderers: they get
  no work any more and must be replaced by docling.
