# 0003 — External agents render and unpack, working from lists

- Status: accepted
- Date: 2026-11-28 (extended 2026-12-02 for unpackers)

## Context

Turning PDFs, images, Office files and archives into text needs heavy tools (OCR, docling, converters) that change often. Module code runs inside the kernel as WebAssembly and should stay small and safe.

## Decision

1. The module does not read file contents. Renderers and unpackers are external agents.
2. The module publishes their work lists as named filters, one per tool family and one for archives. Agents lock documents by filter.
3. Results come back only through the module's operations (`render`, `addParts`, `finishUnpack`), which check them before writing.

## Alternatives considered

- **Rendering inside the module:** module code runs as WebAssembly inside the kernel and holds no workers and no text recognition; heavy native tools stay outside.
- **Job operations of the module (one call to request work, one to deliver it):** the lists already follow from the documents' state; a separate job object could drift from it.

## Consequences

New tools can be added without a module release. A document stays in its list until a family succeeds or failed three times. The profiles `renderer` and `unpacker` read documents in every room, so they belong to the tenant's own agents.

## Update for 0.5.0-alpha.2

Agents lock records, not documents: the lists select the rendering and unpacking records, which are
objects of their own (see [0017](0017-records-are-objects-of-their-own.md)). `render` also takes
`contentHash`, and the module cuts `mdplain` itself; agents send `md` only.
