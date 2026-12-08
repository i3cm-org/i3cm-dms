# Running the module

> Describes module 0.5.0-alpha.5 (unreleased, requires kernel 0.12) as built on this branch. What
> is still to come for kernel 0.12 is in [../planned.md](../planned.md); the changes are in
> [../../CHANGELOG.md](../../CHANGELOG.md).

`dms` is a mandatory module of i3cm. Every tenant has it active from its creation. An operator
installs a version of it on the server, keeps it in step with the kernel, and runs the agents that
render and unpack documents.

## Versions and compatibility

| Module | Kernel | Module interface |
|---|---|---|
| 0.4.3 | 0.11.3 | `i3cm:module@0.6.6` |
| 0.5.0-alpha.5 (unreleased, this branch) | 0.12 (checked against the kernel commit named in `.github/workflows/ci.yml`) | `i3cm:module@0.8.0` |
| 0.5.0 (in progress, see [../planned.md](../planned.md)) | 0.12 | `i3cm:module@0.8.0` |

A module version runs only on the kernel it names. Version 0.5.0-alpha.5 needs kernel 0.12; it
loads there because no profile carries a condition any more. Version 0.4.3 no longer loads on kernel 0.12: its `sourceReader` profile uses conditions in
rights, which kernel 0.12 refuses (`module.conditions_unsupported`). Upgrade the kernel and the module together. A tenant moves from
0.4.3 to 0.5.0 in one step, through the module's upgrade hook (planned: the tenant is locked during the upgrade, and its duration is not measured yet).

**0.5.0-alpha.5 is an intermediate step, not for production tenants.** It has no upgrade hook yet:
the readers of scan sources that 0.4.3 knew through `readers` get no assignments, and the
rendering and unpacking records of 0.4.3 stay attached to their documents and are only read;
existing documents get their new records (`dms:RenderRecord`, `dms:UnpackRecord`) only with new
content, a new `md`, or a clerk's `retry`. What readers lose compared with 0.4.3, and how to
assign `sourceReader` by hand at the room of each scan source, is in
[../tenant-admin/README.md](../tenant-admin/README.md#scan-sources). Frozen documents are
rendered (`md` through `derive`) and unpacked; their images and files are loose objects in the
rooms of the document. A tenant that ran 0.5.0-alpha.2 to alpha.4 has frozen documents rendered
without images (`imagesPending` at the record) and frozen archives left unpacked (note `frozen`):
a clerk catches them up with `retry`. Modules that move frozen documents of `dms` (mail with its
attachments) must call `dms:alignRooms` afterwards.
Documents filed into binders by 0.4.3 (through `concerns`) do not show in the view `binders`, which
lists a binder's `items`; the upgrade hook will move these links.

Tenants that still hold the texts `plain` and `ocr` from the first releases keep them as read-only leftovers; the module does not migrate them.

## Coming from 0.4.3

1. **Old assignments of `sourceReader`.** Assignments made for 0.4.3 name no room. They now act at
   the empty placeholder room `dms-nobody` and silently read nothing. End them
   (`GET /v1/assignments?carrier=<id>`, `DELETE /v1/assignments/<id>`) and assign
   `dms:sourceReader` again at the room of each scan source (see
   [../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)).
2. **Finding a source's room and readers.** The object view (`GET /v1/objects/<source id>`) shows
   no ends; ask them one by one: `GET /v1/objects/<source id>/ends/room` answers the source's room,
   `GET /v1/objects/<source id>/ends/readers` the accounts and groups meant to read it (for many
   sources at once: `POST /v1/objects/batch` with `"references": true`). The source lies in its own
   room, so the `rooms` field of its object view names that room as well. Assign each reader at
   that room.
3. **Sources below other sources.** 0.4.3 let `createScanSource` put a source's room below another
   room, also below another source's room. Rights act downwards: an assignment at the upper room
   also reads the documents of the lower source. Check the room tree
   (`GET /v1/rooms/<id>/children`) before assigning.
4. **Workers.** Renderers and unpackers send `ticket` instead of `upload` (in `images[]` and
   `parts[]`), from the kernel's upload route (`POST /v1/upload-tokens`, then the upload URL; see
   [../developer/operations.md](../developer/operations.md#files-and-tickets)). They lock records
   instead of documents, `render` requires `contentHash`, and `render` and `finishUnpack` refuse
   `mdplain` (see [../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md)).
5. **Scripts that moved documents.** `place`, `move` and `remove` in orders, and
   `POST /v1/objects/{id}/move`, give a clerk `rights.denied` now. Call the operation `dms:file`
   instead.
6. **Documents of a source filed elsewhere.** Documents of a source that were filed into other
   rooms under 0.4.3 are no longer read by the source's readers: the right now acts only in the
   source's room. In this version no document leaves a source room either (`file` refuses it as
   `from`). Assign the readers at those other rooms too, where they should keep reading.
7. **Importers that named a source room as `room`.** An importer that called `import` with `room`
   set to a source's room instead of `source` now gets `dms.reserved_room` (409). Pass the source's
   id as `source`.

## Installing

The module is a package `dms-<version>.tar.gz`: the compiled catalog of the declarative part, the
UI template and the WebAssembly component. It is installed like any module (see the kernel's
operator documentation on tenants and modules): from the registry with
`i3cm-server module install dms@<version> --registry <url or file>`, or from a package file with
its signature `<file>.sig` next to it. In production, packages must be signed. Development
instances also accept unsigned packages.

A new version is in force after the next start of the server. The kernel then brings every tenant
to it in a background sync; until then the tenant answers `503 tenant.syncing`.

## What the module needs

- **No configuration of its own.** It reads no settings and opens no connections.
- **Its rooms.** The module room `dms`, the work room `dms-work` and the empty placeholder room
  `dms-nobody` are created by the kernel for the module in every tenant. If `dms` is missing, operations fail with `dms.no_module_room`. Nothing belongs in
  `dms-nobody` (see [../tenant-admin/README.md](../tenant-admin/README.md#scan-sources)).
- **Agents for the content.** Without renderers documents are stored and found by title, date and
  sender, but not by their text. Without unpackers archives stay closed. Give each agent an account
  with the profile `dms:renderer` or `dms:unpacker` (see
  [../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md)).
- **Time for large archives.** New content of an archive deletes at most 50 of its parts in the
  same order, the innermost first. Parts left over mark the archive's record `stale`; a clerk
  clears them with `retry` (50 per call), and until then the archive is not unpacked again.
  Deleting an archive with thousands of parts in one order may exceed the order's time limit:
  empty it with `retry` first.
- **Locks.** Deleting a document fails with `lock.held` while a renderer or unpacker holds the lock
  on its record; locks expire.
- **docling after an earlier stage.** The text layer or OCR gives a PDF or an image its first text
  quickly; a docling renderer then renders it once more and replaces `md` when it succeeds. Run
  one docling renderer (or more) for this work as well as for the ladder; without it, documents
  keep the text of the earlier stage, which is searchable.

## How the backlog runs

docling after an earlier stage has two work lists. `needsMdDoclingAfter` holds the current work:
documents rendered since this version, whose `md` came from their text layer or OCR.
`needsMdDoclingBacklog` holds the backlog: documents that already had `md` before, marked
`doclingBacklog` at their record when the tenant is upgraded (the upgrade hook comes later in 0.5,
see [../planned.md](../planned.md); until then the backlog stays empty).

- **New documents come first.** A docling renderer takes from the backlog only while the current
  list is empty. The backlog therefore runs in every idle time and pauses whenever new documents
  arrive; nothing has to be scheduled.
- **No rate limit in the module.** The module does not limit how many documents per hour go
  through docling. The load is limited by the renderer: run it with as many documents at once as
  the machine can carry. A large mail archive may take days; search works all the time on the
  earlier text.
- **Frozen documents.** A frozen document gets the new `md` of docling (a derived text) and its
  images as loose images, which replace the loose images of the earlier `md`.
- **Each document once.** docling leaves a document's `md` alone unless it succeeds. A document
  leaves both lists after docling tried it (`ok`, `poor`, `empty`, `skipped`) or failed three
  times; the view `rendering` shows `doclingOutcome`, `doclingTries` and `doclingNote` (tool and
  note of the last try without `ok`, so a third failure shows its reason).
- **One document now.** A clerk's `retry` (`what: "render"`) resets a document, the backlog mark
  included: it runs through the ladder again like a new document and then reaches docling through
  the current list.

## Watching it

The views change later in 0.5.0 (see [../planned.md](../planned.md)):

- The view `rendering` shows rendering records by outcome and tool family, each with its
  document. `untextured` shows the records of documents that are still waiting for `md`.
- A document that failed three times with one tool family leaves its list. It stays visible in
  `rendering` with outcome `failed`.
- The records in `rendering` also show docling after an earlier stage: `doclingOutcome`,
  `doclingTries`, `doclingNote` and the backlog mark `doclingBacklog`. To see how much is left,
  count the records of `@dms:needsMdDoclingAfter` and `@dms:needsMdDoclingBacklog`.

## Building from source

```sh
cd ops
cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

The declarative part is checked with the kernel's `typecat check`. Every push runs lint, `typecat`,
clippy, build and tests in continuous integration.
