# Architecture

`dms` is the document module of i3cm. Every file that enters a tenant becomes a document: a scan,
an uploaded file, a mail, an attachment, a file taken out of an archive. This page explains how the
module is built and how a document travels from import to search. The why is in
[decisions/](decisions/README.md). Terms of the kernel (object, room, profile, carrier, order,
lock, named filter, view) are explained in the
[kernel's documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs).

> Describes module 0.5.4 (requires kernel 0.12.4 or later); not every later change is worked
> in (some are marked "since" with their version); all are listed in [../CHANGELOG.md](../CHANGELOG.md). The current version is
> 0.8.0-alpha.2 (requires kernel 0.13.0-beta.5 or later); where this page and its code differ, the
> code decides. The plan for 0.5 and 0.6 (historical) is in [planned.md](planned.md).

```mermaid
flowchart LR
  subgraph In["Ways in"]
    Imp["Scan importer<br/>(import)"]
    Mail["Mail module<br/>(attachments are documents)"]
    View["Views and file system<br/>(drop a file)"]
  end
  subgraph Dms["Module dms"]
    Decl["Declarative part i3cm/<br/>types, profiles, filters,<br/>views, texts, UI"]
    Ops["Component ops/<br/>operations and hooks"]
  end
  subgraph Work["External agents"]
    R["Renderers<br/>text layer, docling,<br/>convert, text"]
    U["Unpackers<br/>ZIP, tar, gzip, 7z"]
  end
  Core[("i3cm kernel<br/>objects, versions, rights,<br/>full text, file system")]
  Imp --> Ops
  Mail --> Core
  View --> Core
  Ops --> Core
  Decl --> Core
  R -- "lists of records (named filters)" --> Core
  R -- "render" --> Ops
  U -- "addParts, finishUnpack" --> Ops
```

## Two parts

- **Declarative part (`i3cm/`).** Types, profiles, named filters, views, translations and the UI
  template, written in TypeScript and compiled by the kernel into its catalog. It decides what a
  document is, who may do what, and how documents are shown.
- **Component (`ops/`).** A WebAssembly component (`wasm32-wasip2`) with the operations and hooks.
  The logic lives in `ops/logic` and is tested against an in-memory host. `ops/component` only
  binds it to the kernel's module interface. The kernel runs the component. It cannot read files or
  open connections: it only sends orders to the kernel.

The module stores nothing itself. Content, texts, versions, full-text search, `grep` and the file
system are functions of the kernel. The module uses them and does not rebuild them.

## A document's way

1. **In.** A file arrives through `import` (into a channel: a scanner, a watched folder, an upload; files passed as pickup tickets), as a mail attachment from the
   mail module, or as a file dropped into a folder of a view. The hook `onContent` keeps
   `contentHash` in step with the content (`import` uses it to find duplicates) and creates the
   document's **record**: a rendering record (`dms:RenderRecord`) when a tool family handles the
   media type, an unpacking record (`dms:UnpackRecord`) for an archive. Records are objects of
   their own in the work room `dms-work`; they are never frozen.
2. **Into a list.** A record whose document has no `md` appears in the work list of the tool
   family that handles the media type; an archive's record appears in the unpackers' list. Frozen
   documents are in the lists too.
3. **Rendered.** A renderer locks the record, renders the document and stores the result through
   `render`: the record, the text `md` (Markdown, images only as links) and the images as parts of
   the document; a frozen document takes no new parts, so its images are loose images, objects of
   their own that the module places in the document's rooms. The hook
   `onText` cuts `mdplain` (the same without images) from `md`, on every way `md` is written.
   Every PDF and every image goes to docling, which does its own OCR: an image at once, a PDF
   after its text layer. A PDF whose text layer left a provisional `md` (or a document whose `md`
   came from OCR of an earlier version) appears in a second list: docling renders it once more
   and replaces `md` when it succeeds; documents of the backlog wait
   until no new document does.
4. **Unpacked.** An unpacker locks an archive's record and stores the files through `addParts` as
   documents that are parts of the archive (loose parts of a frozen archive). They take the same way from step 1 on; an archive
   inside waits until the outer one is finished.
5. **Found.** The kernel's full-text search reads `mdplain` only. Views show documents by date, by
   sender, in binders and by channel. In the file system each document is a folder with its
   content, `text.md`, `text.plain.md` and its images.
6. **Changed.** New content of a document discards what was derived from the old content: texts,
   images, and for an archive its parts; the record is reset and the document goes back into its
   list. A clerk does the same by hand with `retry`. When a document is deleted, the hook `onGone`
   deletes its records; `sweepRecords` clears records left by ways that run no hooks.

## Identities

Every operation first checks what the caller may do, in the caller's identity. Steps the caller may
not do itself are done as one of the module's carriers. A carrier is an account the kernel creates
for the module. The module has these carriers:

- `system` (profile `keeper`): duplicate search, links to sources and originals, `contentHash`, the
  texts and images of renderers (with `derive`, also on frozen documents), the parts of archives,
  the loose images and parts of frozen documents (placed in the rooms of their whole, aligned by
  `file` and `alignRooms`, deleted with the whole), the records of rendering and unpacking,
  discarding derived results on new content and with `retry`, placing and moving documents for
  `file`, and the link from a new channel to its room.
- `rooms` (profile `roomMaker`): the rooms of channels; it has no right on channels, the
  caller creates the channel directly in the new room.
- `readers` (profile `readerGrantor`): the assignments of a channel's readers at its room.
- `facets` (profile `facetKeeper`): attaches `dms:Channel` to an object of another module
  (`adoptChannel`). The kernel lets only a reader of an object change its types, and `system` reads
  no type of another module, so this carrier reads every type; it writes nothing else.

Carriers act only inside the module's operations and hooks. Their profiles are not meant for people
or agents.

## Orders

Each call of an operation is one order of the kernel: either everything is written, or nothing.
Orders that depend on a version read before (a renderer's result, the next group of parts) are
bound to the version of the record read before. A concurrent change makes them fail with
`version.changed` instead of overwriting. Agents lock the records they work on, and pass the lock
with each call. The kernel has no savepoints: an error takes back the whole call, so an operation
that finds its work settled corrects the record and answers with success and a marker `done`
instead of an error.

## Errors

Every error is a JSON object with an id, a description, parameters, a hint naming the next step,
and the HTTP status. The module's errors start with `dms.`. Errors of the kernel are passed through
unchanged. The list is in [developer/operations.md](developer/operations.md#errors).
