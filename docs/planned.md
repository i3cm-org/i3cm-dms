# Planned: the module on kernel 0.12

> **Status: in progress.** Nothing on this page is released. The released module is 0.4.3 for
> kernel 0.11.3, and its interface is what the other pages describe. Version 0.5.0 will run on
> kernel 0.12 only, and a tenant moves to it in one step. Details may change until 0.5.0 is tagged. Open questions are marked and collected at the end.

Kernel 0.12 changes how rights, frozen objects and files work. The module follows these changes in
small steps. Each step is a commit on `main` and is reviewed before the next one starts.

| Step | Content | State |
|---|---|---|
| logic without kernel dependency | `mdplain` cut by the module, rooms of an object as a list, deleting the parts of an archive in batches, reconciling records, checks for `file` and `retry` | done on `main`, not yet exposed through operations |
| records as objects | rendering and unpacking records become objects of their own in `dms/work`; `retry`, `sweepRecords` | planned, next |
| rooms and rights | rooms `dms` and `dms/work`, profiles without conditions, readers of a scan source as assignments at its room, `file` | planned |
| filing rule for scan sources | documents follow their source's room; `import` per source, `createScanSource`, `deleteScanSource` | planned; needs the kernel's filing rules |
| docling after the first text | docling on every PDF and scan, replacing `md` on success; existing documents at a limited rate | planned |
| frozen documents, references, tickets | derived texts on frozen documents, files passed as pickup tickets | planned |
| images and parts of frozen documents | objects of their own next to the frozen document, in all its rooms; `alignRooms` | planned |
| upgrade of existing tenants | one hook that moves records, rights and rooms of a tenant | planned |
| pages, icons, colours | a setup page per level, icons and colours of the types | planned |

## Rights act at rooms

Kernel 0.12 drops conditions from rights: a right holds in a room and in the rooms below it. The
module changes accordingly.

- **Rooms.** The module owns `dms` and a new work room `dms/work` for the records of rendering and
  unpacking. Scan sources keep a room of their own, always directly below `dms`.
- **Readers of a scan source.** Naming an account or group in `readers` creates an assignment of
  the profile `sourceReader` at the source's room. Removing it ends that assignment.
- **Documents from a scan source** lie in the source's room. A filing rule of the module moves a
  document there when its `source` is set, and back to `dms` when it is removed.
- **`file`** (new) files a document into one more room, or moves it from one room to another. The
  caller must be able to read the document and to write documents in the target room (and in the
  room it leaves when moving). For a document that is not frozen the caller must also be able to
  write the document itself, because placing a document in a room gives it every right that holds
  there. It acts as the module's carrier, so
  people's profiles no longer carry the kernel's `place` and `remove` rights. Parts of archives,
  objects of other modules, the work room `dms/work` and the rooms of scan sources are refused.
- **`deleteScanSource`** (new) removes a scan source in steps: it stops new imports, ends the
  readers' assignments, moves the documents back to `dms` in batches, then deletes the source and
  its room when that room is empty. A source with frozen documents cannot be deleted.
- Scan-source rooms lie directly below `dms`, and `dms` is the fallback room. The filing rule needs
  a kernel feature that is not available yet; the parts of this step that need it come later.

## Records of rendering and unpacking

The records `dms:Rendition` and `dms:UnpackAttempt`, today types attached to a document, become
objects of their own (`RenderRecord`, `UnpackRecord`) in the work room. The reason is freezing: a
frozen document keeps all its types unchanged, but its rendering may still be recorded.

- The work lists of renderers and unpackers (named filters) select records instead of documents.
- **`retry`** (new) puts a document back into its work list, and empties the parts of an archive in
  batches when it is unpacked again.
- **`sweepRecords`** (new) removes records whose document is gone.
- Hooks keep records in step: on new content, when `md` is written or ended, and when a document is
  deleted, also as a part of an archive or as an attachment deleted with its mail.

## Texts

- **Rendering ladder.** The text layer or OCR gives a document a first text quickly, so it can be
  found at once. docling then runs on every PDF and scan as well; when it succeeds, its `md`
  replaces the first one, tables included. Documents already in a tenant go through docling too,
  at a limited rate.

- The module cuts `mdplain` from `md` itself when `md` is written. `render` and `finishUnpack` no
  longer take `mdplain`, and `setMdplain` is removed.
- On a frozen document, a renderer can still add `md` and `mdplain` as derived texts. The kernel's
  right `derive` covers exactly this; the renderer and unpacker profiles hold it.
- `md` larger than 4 MiB is not cut into `mdplain`; the text is ended and the record names the
  reason.

## Files

- Operations take files as pickup tickets (`ticket`, values `tk_…`) instead of upload handles
  (`upload`). This applies to `import`, to `images[]` in `render` and to `parts[]` in `addParts`.
  A call with `upload` is refused with `dms.bad_params` and a hint.
- If an order fails, the ticket stays valid and can be used again.

## Search

- The module builds no search of its own. Today it marks `txt`, `html` and `md` so that `grep`
  skips them, which leaves `mdplain` as the only searched text of a document.
- Kernel 0.12 adds a full-text index over texts and attributes of all objects, with ranking, a search
  endpoint and a rights check per hit. The module will use that index; documents are then also
  found by `title`, `sender` and their other attributes.
- *Open question:* whether the kernel's index follows the same marks, so that `md` (with its image
  links) stays out of the results and `mdplain` remains the searched text.

## Frozen documents and references

- On a frozen document, `concerns`, `source` and `duplicateOf` are fixed, and the objects they point
  to cannot be deleted while the document exists (this includes its scan source). Later links must
  be held by the linking side.
- `dms:Binder` gets the reference itself (`items`), so a frozen document can still be put into a
  binder; existing `concerns` links to binders are moved to `items` by the upgrade hook. Whether
  dropping a file into a binder's folder keeps working depends on the kernel (*open question*).
- Images and parts that arise after freezing (page images, files of an archive) become objects of
  their own with an ordinary reference to the frozen document. The module places each of them in
  every room of the document, so its readers read them too. `file` keeps them in step when it
  moves a document; a module that moves frozen documents by its own rules (such as mail with its
  attachments) calls an operation `alignRooms`.

## Limits and behaviour to expect

- Deleting a document can fail with `lock.held` while a renderer or unpacker holds its record's
  lock; this also holds for an archive with that part and a mail with that attachment. Locks
  expire.
- Deleting an archive with very many parts in one order can exceed the order's time limit. Empty it
  first in batches with `retry`. The cost per deleted document is not measured yet.
- Operations that change many objects work in batches of at most 50.
- `import` with `source` checks the right to create documents in that source's room. An importer
  that holds it only at the source's room cannot pass `concerns`.
- File parameters and the kernel's own check of `source` are to be confirmed on the released
  kernel 0.12.

## Other changes for agents and administrators

- `render` requires `contentHash` of the document as read.
- An archive whose parts could not all be deleted in one order is marked `stale` and emptied in
  batches through `retry`; the state `started` goes away.
- The views `rendering` and `untextured` are replaced by a setup page.
- `sourceAdmin` no longer deletes scan sources directly; `deleteScanSource` does it.
- Scan sources lie directly below `dms` only.

## Removed

- `setMdplain` and the filter `needsMdplain`: the module cuts `mdplain` itself.
- The hook `checkSourceLink`: from kernel 0.12 on, the kernel itself checks who may set a
  document's `source`.

## Open questions

- Whether the kernel's full-text index skips the texts that `grep` skips.
- Whether dropping a file into a binder's folder works with `items`.
- Whether `alignRooms` is called per attachment or per mail (to be agreed with the mail module).
