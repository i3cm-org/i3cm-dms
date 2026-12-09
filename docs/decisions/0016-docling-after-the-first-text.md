# 0016 — docling runs after the first text and replaces it

- Status: accepted
- Date: 2026-12-07

## Context

The text layer and OCR give a document a searchable text within seconds, but they lose structure such as tables. docling keeps tables but is slow. Before, docling ran only when the earlier stages judged their result poor.

## Decision

1. The text layer or OCR stays as the quick first text, so a new document can be found at once.
2. docling then runs on every PDF and scan. If it succeeds, its `md` replaces the first one, and `mdplain` follows.
3. Documents already in a tenant go through docling as well, at a limited rate.

## Alternatives considered

- **Drop the text-layer stage and send PDFs straight to docling:** simpler, but a document has no text until docling is done, which takes hours to days for a large mail archive.

## Consequences

Every PDF is rendered twice. Search works from the start, and tables arrive later.

## Update for 0.5.0-alpha.3

Built as follows:

1. **Which documents.** PDFs and images (TIFF, JPEG, PNG, WebP, BMP, GIF) whose `md` came from
   their text layer or OCR judged `ok`, and images whose OCR was judged `poor`: an image keeps a
   poor OCR text as `md`, because OCR is its last stage on the ladder. A PDF judged `poor` or
   `empty` has no `md` and reaches docling on the ladder, as before; so does an image whose OCR
   found no text.
2. **One condition, three places.** A function of the module decides whether docling is due for a
   rendering record, and two named filters say the same: `needsMdDoclingAfter` (current work) and
   `needsMdDoclingBacklog` (records marked `doclingBacklog`: documents that already had `md` when
   the tenant was upgraded). A unit test runs the same cases against the function and the filters,
   and no record is in both.
3. **Replacing.** `render` with `stage: "docling"` at a document with `md` is taken exactly when
   the record is in one of the two lists; otherwise it is `dms.md_present`. `ok` replaces `md`
   (and so `mdplain`) and the images; any other outcome leaves `md` and counts the try in
   `doclingTries`. After three failures, or any other outcome, the record leaves both lists.
4. **Not a rate but an order of precedence.** Point 3 of the decision said existing documents go
   through docling "at a limited rate". The module sets no rate: it keeps existing documents in a
   list of their own, and a docling renderer takes from that list only while the current list is
   empty. New documents always come first, the backlog runs in every idle time, and the load is
   limited by the renderer's parallelism. A scheduled release of the backlog in batches, considered
   before, was dropped as more machinery for the same effect.
5. **Starting again** (`retry`, new content, `md` ended) empties the docling fields and the backlog
   mark; the document then runs like a new one.

Marking existing documents for the backlog belongs to the upgrade of the stock (`upgradeStock`,
0.5.0-alpha.6); until then the backlog list stays empty.

## Update for 0.5.0-alpha.7

With the OCR stage gone (see the addendum of
[0009](0009-renderings-per-tool-family-and-a-ladder.md)), the first text of a PDF comes from its
text layer only, and it is provisional whatever its outcome. `needsMdDoclingAfter` therefore holds
PDFs with `md` from their text layer judged `ok` or `poor`, and PDFs and images with `md` from OCR
of an earlier version judged `ok` or `poor`. Images get no first text: they go to docling at once.
The backlog list and the upgrade of the stock are unchanged.
