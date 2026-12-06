# Planned: the module on kernel 0.12

> **Status: in progress.** Nothing on this page is released. The released module is 0.4.3 for
> kernel 0.11.3, and its interface is what the other pages describe. Version 0.5.0 will run on
> kernel 0.12 only, and a tenant moves to it in one step. Details may change until 0.5.0 is tagged.

Kernel 0.12 changes how rights, frozen objects and files work. The module follows these changes in
small steps. Each step is a commit on `main` and is reviewed before the next one starts.

| Step | Content | State |
|---|---|---|
| logic without kernel dependency | `mdplain` cut by the module, rooms of an object as a list, deleting the parts of an archive in batches, reconciling records, checks for `file` and `retry` | done on `main`, not yet exposed through operations |
| rooms and rights | rooms `dms` and `dms/work`, profiles without conditions, readers of a scan source as assignments at its room, `file`, `deleteScanSource` | planned; needs the kernel's filing rules |
| records as objects | rendering and unpacking records become objects of their own in `dms/work`; `retry`, `sweepRecords` | planned |
| frozen documents, references, tickets | derived texts on frozen documents, files passed as pickup tickets | planned |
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
- **`file`** (new) files a document into one more room, or moves it from one room to another, for
  a caller who may read the document and write documents in the target room (and in the room it
  leaves when moving). It acts as the module's carrier, so people's profiles no longer carry the
  kernel's `place` and `remove` rights. Parts of archives, objects of other modules and the
  module's own work room are refused.
- **`deleteScanSource`** (new) removes a scan source in steps: it stops new imports, ends the
  readers' assignments, moves the documents back to `dms` in batches, then deletes the source and
  its room when that room is empty. A source with frozen documents cannot be deleted.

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

- The module cuts `mdplain` from `md` itself when `md` is written. `render` and `finishUnpack` no
  longer take `mdplain`, and `setMdplain` is removed.
- On a frozen document, a renderer can still add `md` and `mdplain` as derived texts (the right
  for this is still to be decided). Images are left out and a frozen archive is not unpacked; both
  are recorded for later. Images and parts as separate objects next to a frozen document are an
  optional later step and not promised.

## Files

- Operations take files as pickup tickets (`ticket`, values `tk_…`) instead of upload handles
  (`upload`). This applies to `import`, to `images[]` in `render` and to `parts[]` in `addParts`.
  A call with `upload` is refused with `dms.bad_params` and a hint.
- If an order fails, the ticket stays valid and can be used again.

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
