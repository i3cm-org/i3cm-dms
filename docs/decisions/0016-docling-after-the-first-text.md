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
