# Planned: the module on kernel 0.12

> **Status: in progress.** Except the rows marked done below, nothing on this page is built yet.
> The released module is 0.5.4 for kernel 0.12.4 or later, which the
> other pages describe (0.4.3 for kernel 0.11.3 is the tag `v0.4.3`). **Version 0.5 holds the steps marked done below;** the steps marked for
> 0.6.0 are planned for that version. Version 0.5 runs on kernel 0.12.4 or later only, and a tenant
> moves to it in one step. Open questions are marked and collected at the end.

Kernel 0.12 changes how rights, frozen objects and files work. The module follows these changes in
small steps, each a pre-release `0.5.0-alpha.N` on a branch, reviewed before the next one starts.

| Step | Content | State |
|---|---|---|
| logic without kernel dependency | `mdplain` cut by the module, rooms of an object as a list, deleting the parts of an archive in batches, reconciling records, checks for `file` and `retry` | done |
| runs on kernel 0.12 (0.5.0-alpha.1) | profiles without conditions, room `dms-nobody`, `sourceReader` assigned by hand at a source's room, pickup tickets, images created by the carrier, `file`, scan-source rooms directly below `dms`, module interface 0.8.0 | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| records as objects (0.5.0-alpha.2) | rendering and unpacking records as objects of their own in the work room `dms-work`; work lists on records; `retry`, `sweepRecords`; hooks `onText` and `onGone`; `mdplain` cut by the module; `contentHash` in `render`; `derive` and derived texts on frozen documents (without images and unpacking yet) | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| readers and filing rule for scan sources | readers of a scan source as assignments the module makes at its room; documents follow their source's room; `import` per source, `deleteScanSource` | planned for 0.6.0; needs the kernel's filing rules and assignments from module code |
| docling after the first text (0.5.0-alpha.3) | docling once more on PDFs and images after their text layer or OCR, replacing `md` on success; images reach docling also after OCR found no text; current work before the backlog | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| frozen documents, references (0.5.0-alpha.4) | binders hold their documents (`items`); the hook `checkSourceLink` goes | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| images and parts of frozen documents (0.5.0-alpha.5) | loose images and parts next to the frozen document (`of`, `containerOf`, mark `looseOf`), in all its rooms; `alignRooms`; `file` aligns them; `onGone` and `sweepRecords` delete them; `retry` catches up what 0.5.0-alpha.2 to alpha.4 left | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| upgrade of the stock (0.5.0-alpha.6) | the operation `upgradeStock`, called until done: records of earlier versions as objects, missing records, the docling backlog, `mdplain`, binders over `items`; repeatable, frozen stock counted | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md); one budgeted order per call |
| every PDF and image to docling (0.5.0-alpha.7) | no OCR stage: images go to docling at once, a PDF's text layer gives a provisional text (`ok` or `poor`) that docling replaces; the OCR lists are gone, the stage `ocr` is refused, records of the former OCR go to docling; module interface 0.11.0 (kernel 0.12.4) | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| failures of the upgrade kept as marks (0.5.1) | `upgradeStock` marks an object whose write failed (`dms:UpgradeFailure` in the work room) and passes it over in every step and later run; a run always ends and reports the marked objects; `retryFailed` clears the marks and tries again | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| the upgrade finds its work by search (0.5.2) | every step of `upgradeStock` finds what is not brought over yet through a named filter, in passes until a pass moves nothing; a lock is no failure (the object stays open and the next pass tries it again); only real failures are marked, final after three | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| archives without content (0.5.4) | `addParts` and `finishUnpack` answer `done: "no_content"` and delete the unpacking record instead of `dms.no_content`, so the archive leaves the work list | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| `mdplain` apart, measured calls (0.5.3) | `skipMdplain` and `only: "mdplain"`; the step for `mdplain` at most 10 documents and 2 MiB per call; a time budget of 4 s per call; `mdplain` that differs only in white space is not written again; a `next` of 0.5.2 is taken | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| upgrade of readers and rooms | the readers of scan sources get their assignments and documents move into their source's room, in the same budgeted way, with a measured duration | planned for 0.6.0; needs the kernel's filing rules and assignments from module code |
| inbound channels (0.6.0-alpha.1) | `dms:Channel` for every inbound stream, scan sources as channels of kind `scanner` with the same ids (lifecycle hook), `channel` at documents (step `channels` of `upgradeStock`), `createChannel`, `setChannelState`, `reportChannel`, `myChannels`, `mayIngest`, `adoptChannel`, `channel` in `import`, profiles `channelReader`, `channelAdmin`, `intakeResponsible`, `preparationResponsible`, `stockResponsible`, the view `dms:channels`; kernel 0.12.7 (see [decisions/0019-inbound-channels.md](decisions/0019-inbound-channels.md)) | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md) |
| room link guarded by a hook | once the kernel lets a link hook name its end by reference (`dms:Channel.room`), the module guards the room link with a hook and drops the managed attribute `roomId` in two steps: first no longer read, then removed | planned; needs the kernel |
| tasks of channels, preparation and upgrade | the task facet at channels, records and failure marks, for the three roles | planned for 0.6.0; needs a task facet of the task module, which its released versions do not offer |
| duplicate limit (0.6.0-alpha.1) | `import` stores a document even when more than 10,000 documents share its content, without `duplicateOf` | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md) |
| pages, icons, colours | a setup page per level, colours of the types (the icons of the default views came with 0.5.2) | planned for 0.6.0 |

## Rights act at rooms

Kernel 0.12 drops conditions from rights: a right holds in a room and in the rooms below it. The
module changes accordingly.

Already built in 0.5.0-alpha.1: profiles without conditions, the placeholder room `dms-nobody`,
scan-source rooms directly below `dms` (`dms.bad_parent`), and `file` (see
[developer/operations.md](developer/operations.md#file)). Still to come:

- **Rooms.** The work room is `dms-work`, a second room of the module below the root room,
  because the kernel has no room paths yet; with room paths it would become `dms/work` below
  `dms`.
- **Readers of a scan source.** Naming an account or group in `readers` creates an assignment of
  the profile `sourceReader` at the source's room. Removing it ends that assignment. With this
  step `sourceReader` loses its fixed room `dms-nobody`. Until then an administrator assigns
  `sourceReader` by hand at the source's room (see
  [tenant-admin/README.md](tenant-admin/README.md#scan-sources)).
- **Documents from a scan source** lie in the source's room. A filing rule of the module moves a
  document there when its `source` is set, and back to `dms` when it is removed.
- **`import` with `source`** creates the document in the module room `dms` and lets the filing
  rule move it; the right to create documents is checked per source.
- **`deleteScanSource`** (new) removes a scan source in steps: it stops new imports, ends the
  readers' assignments, moves the documents back to `dms` in batches, then deletes the source and
  its room when that room is empty. A source with frozen documents cannot be deleted.
- `dms` is the fallback room of the filing rule. The filing rule needs
  a kernel feature that is not available yet; the parts of this step that need it come later.

## Records of rendering and unpacking

Built in 0.5.0-alpha.2 (see [developer/types.md](developer/types.md#records)). Still to come:

- Built in 0.5.0-alpha.6: `upgradeStock` moves the records attached by earlier versions
  (`dms:Rendition`, `dms:UnpackAttempt`) to the new records. At documents frozen before the
  upgrade the old records stay attached for good; they are only read.
- **One record per document.** The kernel cannot make `documentId` unique yet; a second record
  is deleted when an operation or hook meets it.

## Texts

- Built in 0.5.0-alpha.3: docling after an earlier stage. The text layer or OCR gives a PDF or an
  image a first text quickly; docling then renders it once more and replaces `md` when it
  succeeds. Built in 0.5.0-alpha.7: **every PDF and every image goes to docling**, which does its
  own OCR; there is no OCR stage any more. An image goes to docling at once, a PDF after its text
  layer, whose text (judged `ok` or `poor`) is only provisional (lists `needsMdDoclingAfter` and `needsMdDoclingBacklog`, see
  [developer/renderers-and-unpackers.md](developer/renderers-and-unpackers.md#docling-after-an-earlier-stage)).
  Built in 0.5.0-alpha.6: **the backlog.** `upgradeStock` marks the records of documents that
  already have `md` (`doclingBacklog`): records moved from earlier versions of a PDF with `md` from
  its text layer (any outcome) or of a PDF or an image with `md` from OCR judged `ok` or `poor`,
  and PDFs and images with `md` but without a record
  (their stage is unknown). Documents already in a tenant then go through docling whenever no new
  document waits; the module sets no rate, the renderer's parallelism limits the load.

- Built in 0.5.0-alpha.2: the module cuts `mdplain` from `md` itself, `setMdplain` is removed, and
  frozen documents get `md` and `mdplain` through `derive`.

## Search

- The module builds no search of its own. Today it marks `txt`, `html` and `md` so that `grep`
  skips them, which leaves `mdplain` as the only searched text of a document.
- Kernel 0.12 adds a full-text index over texts and attributes of all objects, with ranking, a search
  endpoint and a rights check per hit. The module will use that index; documents are then also
  found by `title`, `sender` and their other attributes.
- *Open question:* whether the kernel's index follows the same marks, so that `md` (with its image
  links) stays out of the results and `mdplain` remains the searched text.

## Frozen documents and references

- Built in 0.5.0-alpha.4: binders hold their documents themselves (`items`), so a frozen document
  can still be put into a binder, and the hook `checkSourceLink` is gone (see
  [../README.md](../README.md#frozen-documents)). Built in 0.5.0-alpha.6: `upgradeStock` moves
  existing `concerns` links to binders to `items`.
- A binder frozen under 0.4.3 stays frozen: `@noFreeze` keeps binders from being frozen from now
  on, but does not thaw one. Such a binder refuses `link` at `items` with `object.frozen`, and the
  upgrade leaves its `concerns` links in place (and counts them): the view `binders` does not show
  its documents; they stay reachable through the binder's end `documents` only
  (`GET /v1/objects/<binder id>/ends/documents`).
- Built in 0.5.0-alpha.5: images and parts that arise after freezing (page images, files of an
  archive) are loose objects of their own with an ordinary reference to the frozen document and
  the mark `looseOf` (see
  [developer/operations.md](developer/operations.md#loose-images-and-parts)). The module places
  each of them in every room of the document; `file` keeps them in step when it moves a document,
  and a module that moves frozen documents by its own rules (such as mail with its attachments)
  calls `alignRooms` afterwards, with the ids of the moved documents in calls of at most 50.
- *To be measured at runtime:* the time `file` needs to check 500 loose objects one by one, and
  what `onGone` adds to the delete of an archive with many loose parts.

## Limits and behaviour to expect

- `upgradeStock` runs one budgeted order per call (at most 50 objects and 8 MiB of `md` and
  `mdplain`; in the step for `mdplain` 10 documents and 2 MiB; at most 4 s once an object is
  handled), each under the kernel's limit of 10 s for an order of module code (`ORDER_TIMEOUT`).
  Measured: calls of 50 objects took about 0.3 to 0.7 s on a test tenant (at most 0.72 s over 600
  documents in 30 calls); on a large stock of mails the step for `mdplain` before 0.5.3 took a
  median of 10.6 s per call and timed out, since rewriting `mdplain` updates the kernel's text and
  search indexes, hence the smaller sections, the time budget and `skipMdplain` of 0.5.3. With
  `skipMdplain`, a paused run on that stock finished in one call. *Planned, if the kernel offers it:* running
  the stock in budgeted orders on its own after an upgrade (for example a lifecycle hook that may
  hand on to later orders), so that no clerk has to call it.

- The cost per deleted document of a large archive is not measured yet.
- Operations that change many objects work in batches of at most 50.
- `import` with `source` checks the right to create documents in that source's room. An importer
  that holds it only at the source's room cannot pass `concerns`.
- The kernel's own check of `source` is to be confirmed on the released kernel 0.12.
- Since 0.6.0-alpha.1: `import` accepts a document even when more than 10,000 documents share its
  content. It is stored without `duplicateOf` instead of being refused with
  `dms.too_many_duplicates`, because a limit of the module is never a reason to refuse an item.

## Other changes for agents and administrators

- The views `rendering` and `untextured` are replaced by a setup page.
- Records that 0.5.0-alpha.2 to alpha.4 left with `imagesPending`, and frozen archives they closed
  with the note `frozen`, are listed on the setup page, so that a clerk catches them up with
  `retry`.
- `sourceAdmin` no longer deletes scan sources directly; `deleteScanSource` does it.

## Open questions

- Whether the kernel's full-text index skips the texts that `grep` skips.
- Whether a view's sub-node can show two ends in one folder; then `md` of a frozen document could
  link its loose images as `images/…` like any other, and the folder `loose-images` would go.
