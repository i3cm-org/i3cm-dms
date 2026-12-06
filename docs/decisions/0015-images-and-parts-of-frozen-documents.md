# 0015 — Images and parts of frozen documents are left out in 0.5

- Status: proposed
- Date: 2026-12-06

## Context

A frozen document's content and its parts are fixed. Images of `md` and the files of an archive would be new parts of it.

## Decision

1. In 0.5, `render` on a frozen document writes `md` and `mdplain` only; its images are recorded as pending.
2. A frozen archive is not unpacked; its attempt is closed as `skipped`.
3. Separate objects with an ordinary reference to the frozen document are an optional later step.

## Alternatives considered

- **Separate image and part objects now:** they need their own rights and must follow the document's rooms; the rules for this are not decided.

## Consequences

For frozen mail attachments this is less than 0.4.3 offers. Whether the later step comes is an open question (see [../planned.md](../planned.md#open-questions)).
