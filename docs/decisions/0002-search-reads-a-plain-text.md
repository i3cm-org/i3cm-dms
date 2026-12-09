# 0002 — Search reads one plain text per document, and images are linked, never embedded

- Status: accepted
- Date: 2026-11-28

## Context

Full-text search, `grep` and agents reading files all need text. Markdown from renderers may contain images, and images embedded as data would make texts large and searches noisy.

## Decision

1. A document has four texts: `txt` and `html` (the verbatim parts of a mail), `md` (the best Markdown of the content) and `mdplain` (`md` without images).
2. Only `mdplain` is searched.
3. Images are separate objects, parts of their document, and `md` links to them by name (`images/<name>/<name>`). Texts with `data:` URIs are refused.

## Alternatives considered

- **Search `md` directly:** image links and markup would be found as text.
- **Embed images in `md`:** large texts, slow searches, and no way to show or replace one image.

## Consequences

Search results and `grep` stay small and readable. A view shows the images as files next to the text. Whoever writes `md` must also provide `mdplain`; with kernel 0.12 the module will cut it itself (see [../planned.md](../planned.md)).

## Addendum (0.5.0-rc.3)

With kernel 0.12 the type says so itself: `dms:Document` carries `@noSearch("md")`, which keeps
`md` out of the kernel's full-text search (independent of `@noGrep`). Before, `md` was only kept
out of `grep`, and a search found documents by words in the image links of `md`. `txt` and `html`,
the texts of a mail that the mail module writes, stay in the full-text search: a mail has no `md`
of this module, so leaving them out would take mails out of the search.
