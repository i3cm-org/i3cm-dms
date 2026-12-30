# Planned: the module on kernel 0.12

> **Status: historical plan for 0.5 and 0.6; not kept up to date since.** Much of what it lists as
> planned has since been built; the CHANGELOG is authoritative for what each version brings (the
> current version is 0.8.0-alpha.2 for kernel 0.13.0-beta.5 or later). At the time of writing the
> released module was 0.5.4 for kernel 0.12.4 or later (0.4.3 for kernel 0.11.3 is the tag `v0.4.3`). **Version 0.5 holds the steps marked done below;** the steps marked for
> 0.6.0 are planned for that version. Version 0.5 runs on kernel 0.12.4 or later only, and a tenant
> moves to it in one step. Open questions are marked and collected at the end.

Kernel 0.12 changes how rights, frozen objects and files work. The module follows these changes in
small steps, each a pre-release `0.5.0-alpha.N` on a branch, reviewed before the next one starts.

| Step | Content | State |
|---|---|---|
| logic without kernel dependency | `mdplain` cut by the module, rooms of an object as a list, deleting the parts of an archive in batches, reconciling records, checks for `file` and `retry` | done |
| runs on kernel 0.12 (0.5.0-alpha.1) | profiles without conditions, room `dms-nobody`, `sourceReader` assigned by hand at a source's room, pickup tickets, images created by the carrier, `file`, scan-source rooms directly below `dms`, module interface 0.8.0 | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| records as objects (0.5.0-alpha.2) | rendering and unpacking records as objects of their own in the work room `dms-work`; work lists on records; `retry`, `sweepRecords`; hooks `onText` and `onGone`; `mdplain` cut by the module; `contentHash` in `render`; `derive` and derived texts on frozen documents (without images and unpacking yet) | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| readers and filing rule for scan sources (0.6.0-alpha.2) | readers of every channel (a scan source too) as assignments the module makes and ends at its room (hook `keepReaders`, carrier `readers`); documents follow their channel's room (placement rule `documentsAtChannel`); `deleteScanSource`, `deleteChannel`; `retry` and `upgradeStock` for the responsible roles | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md); `import` still creates a channel's documents in the channel's room directly |
| docling after the first text (0.5.0-alpha.3) | docling once more on PDFs and images after their text layer or OCR, replacing `md` on success; images reach docling also after OCR found no text; current work before the backlog | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| frozen documents, references (0.5.0-alpha.4) | binders hold their documents (`items`); the hook `checkSourceLink` goes | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| images and parts of frozen documents (0.5.0-alpha.5) | loose images and parts next to the frozen document (`of`, `containerOf`, mark `looseOf`), in all its rooms; `alignRooms`; `file` aligns them; `onGone` and `sweepRecords` delete them; `retry` catches up what 0.5.0-alpha.2 to alpha.4 left | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| upgrade of the stock (0.5.0-alpha.6) | the operation `upgradeStock`, called until done: records of earlier versions as objects, missing records, the docling backlog, `mdplain`, binders over `items`; repeatable, frozen stock counted | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md); one budgeted order per call |
| every PDF and image to docling (0.5.0-alpha.7) | no OCR stage: images go to docling at once, a PDF's text layer gives a provisional text (`ok` or `poor`) that docling replaces; the OCR lists are gone, the stage `ocr` is refused, records of the former OCR go to docling; module interface 0.11.0 (kernel 0.12.4) | done on this branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| failures of the upgrade kept as marks (0.5.1) | `upgradeStock` marks an object whose write failed (`dms:UpgradeFailure` in the work room) and passes it over in every step and later run; a run always ends and reports the marked objects; `retryFailed` clears the marks and tries again | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| the upgrade finds its work by search (0.5.2) | every step of `upgradeStock` finds what is not brought over yet through a named filter, in passes until a pass moves nothing; a lock is no failure (the object stays open and the next pass tries it again); only real failures are marked, final after three | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| archives without content (0.5.4) | `addParts` and `finishUnpack` answer `done: "no_content"` and delete the unpacking record instead of `dms.no_content`, so the archive leaves the work list | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| `mdplain` apart, measured calls (0.5.3) | `skipMdplain` and `only: "mdplain"`; the step for `mdplain` at most 10 documents and 2 MiB per call; a time budget of 4 s per call; `mdplain` that differs only in white space is not written again; a `next` of 0.5.2 is taken | done, see [../CHANGELOG.md](../CHANGELOG.md) |
| upgrade of readers and rooms (0.6.0-alpha.2) | the readers of channels get their assignments (step `readers` of `upgradeStock`) and documents move into their channel's room (the kernel's run of the new rule, and step `rooms` of `upgradeStock`), in the same budgeted way, with a measured duration | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md) |
| inbound channels (0.6.0-alpha.1) | `dms:Channel` for every inbound stream, scan sources as channels of kind `scanner` with the same ids (lifecycle hook), `channel` at documents (step `channels` of `upgradeStock`), `createChannel`, `setChannelState`, `reportChannel`, `myChannels`, `mayIngest`, `adoptChannel`, `channel` in `import`, profiles `channelReader`, `channelAdmin`, `intakeResponsible`, `preparationResponsible`, `stockResponsible`, the view `dms:channels`; kernel 0.12.7 (see [decisions/0019-inbound-channels.md](decisions/0019-inbound-channels.md)) | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md) |
| tasks of channels, preparation and upgrade (0.6.0-alpha.3) | `tasks:Task` at failing channels made by `dms`, at rendering and unpacking records given up and at final failure marks, for the roles `intakeResponsible`, `preparationResponsible` and `stockResponsible`; the named filters `intakeTasks`, `preparationTasks`, `stockTasks`; the step `tasks` of `upgradeStock`; requires `tasks` 0.7.0-alpha.9 or later | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md) |
| channel faults as types (0.7.0-alpha.1) | `dms:ChannelFault` and `dms:RejectedCases` at the channel instead of the state `failing` and its fields; `resolveChannel`; the step `channelFaults` of `upgradeStock`; the views `channelFaults` and `rejectedCases`. Removing the deprecated state and fields follows in a later version, once the stock is through | done on the branch of 0.6, see [../CHANGELOG.md](../CHANGELOG.md) |
| scan sources become channels (0.7.0-alpha.3) | `createScanSource`, `deleteScanSource`, the view `sources` and the parameter `source` of `import` go; a scanner is a channel of kind `scanner` made by `createChannel`; `dms:ScanSource`, `Document.source` and the profiles `sourceReader` and `sourceAdmin` stay deprecated; the step `sourceAssignments` of `upgradeStock` replaces the assignments of `sourceReader` (see [decisions/0022](decisions/0022-scan-sources-become-channels.md)) | done on a branch, see [../CHANGELOG.md](../CHANGELOG.md) |
| emptying the deprecated profiles (0.7.0-alpha.12) | `sourceReader` and `sourceAdmin` stay declared without rights; `upgradeStock` counts what is left of their assignments (`deprecatedProfiles`) | built |
| removing the deprecated profiles (after 0.7.0-alpha.12) | not done: the deprecated profiles stay declared without rights; a module that stops declaring a profile leaves its last rights in force in the kernel, so they are not removed (a tenant that jumped from 0.7.0-alpha.11 or earlier would keep the old rights for good). They stay declared, empty, as long as `dms:ScanSource` and `Document.source` stay, which stay declared and only read while frozen documents carry `source` | dropped |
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
- **Readers of a channel** (built in 0.6.0-alpha.2). Naming an account or group in
  `channelReaders` creates an assignment of `channelReader` (`sourceReader` at a scan source) at
  the channel's room. Removing it ends that assignment. The profiles keep their fixed room
  `dms-nobody`: it counts only for an assignment with the profile's own rooms, which reads
  nothing. A scan source's own `readers` decide nothing.
- **Documents of a channel** (built in 0.6.0-alpha.2) lie in the channel's room. The filing rule
  of the module places a document there while its `channel` is set, and a document left without
  a room goes back to `dms` when it is removed. `dms` is the fallback room of the rule.
- **`import` into a channel** still creates the document in the channel's room directly; the
  right to create documents is checked there by the kernel.
- **`deleteScanSource`** (gone since 0.7.0-alpha.3) and **`deleteChannel`** (built in 0.6.0-alpha.2) end the readers' links (and with them their
  assignments), then deletes the source and its room, in one order. A source from which documents
  came is refused (`dms.source_in_use`): moving its documents back to `dms` in batches is left
  for later; until then they are filed or deleted first.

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
- Built in 0.7.0-alpha.3: the files of an archive at the fourth level below the outermost archive
  (the kernel nests parts at most four levels deep) are loose parts in the rooms of the outermost
  archive. *Planned, once the kernel offers it in a later version:* deleting them with the
  outermost archive through the kernel itself and keeping them in its rooms when it moves; until
  then the hook `onGone` deletes them when the archive they came from goes, and `alignRooms`
  aligns them by that archive's id.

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
- `sourceAdmin` no longer deletes scan sources directly; `deleteScanSource` does it (gone since
  0.7.0-alpha.3, with `deleteChannel` in its place).

## Open questions

- Whether the kernel's full-text index skips the texts that `grep` skips.
- Whether a view's sub-node can show two ends in one folder; then `md` of a frozen document could
  link its loose images as `images/…` like any other, and the folder `loose-images` would go.
