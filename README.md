# i3cm-dms

Due to limitations in my Claude plan, work on the next milestone is paused: this repo contains the current implementation plus the spec and decisions for the next milestone; its implementation will be delivered soon.

**i3cm brings agentic work to systems of record.** AI agents are fast, flexible and productive. Business software has to be traceable, true to its data and reliable. i3cm joins the two. Every change is a transaction and creates a new version, nothing is overwritten, and every state can be traced and restored. That makes it safe to let agents work directly on the data a business depends on. The same base scales from one person's knowledge store to replacing an ERP.

**Agents work the way they already do.** Today's agents are at home with Unix tools and file systems: `ls`, `cat`, `grep`, `find`, editors and pipes. i3cm meets them there instead of inventing a protocol of their own. The data appears as a file system, and Unix tools read and write it, with the same rights and the same versioning as the API. Agents need no adapter and no training on a new interface, so they work at full speed; our current tests confirm this.

**From notes to an application — if you want one.** Agents like to work in plain Markdown files: notes, decisions, task lists. In i3cm such a working folder is data from the first line — every file is an object with a type and a history — and it can stay that way: flexible, changed by agents and people as the work requires. When a way of working has proven itself, it can be turned into an application with rights, checks and a user interface, while the files remain the same objects. An existing wiki is brought in with one tool, and a mere pile of documents is first turned into such a wiki the way agents already do well.

**Quickstart.** One command starts i3cm on your machine: `podman run --rm -it -v $XDG_RUNTIME_DIR/podman/podman.sock:/run/podman.sock ghcr.io/i3cm-org/i3cm-start:<version> up single`. Details, Docker, macOS and Windows, and the start prompts for agents are in [i3cm-start](https://github.com/i3cm-org/i3cm-start) ([start prompts](https://github.com/i3cm-org/i3cm-start/tree/main/prompts)).

**Under heavy development.** i3cm is young and moves fast. Interfaces, data formats and module contracts are not stable yet, and by design they will change until 1.0. Pin exact versions and expect breaking changes.

**Built with agentic software engineering.** Agents write most of the code, tests and documentation. People set the direction, make the decisions and are responsible for the result. Agents built on other models than the one that wrote a change review it, and every design decision is recorded.

**Free as a base, open for business.** We believe that base software like this should be free: it opens up many possibilities and leaves users in control of their own systems. That is why i3cm is open source under Apache-2.0. We invite everyone to contribute general-purpose modules as open source too, and we also want specialised software on top of i3cm to be offered under commercial licenses. Apache-2.0 allows both, and its explicit patent grant protects everyone who uses or contributes to i3cm.

**Contributions welcome.** Ideas, questions, bug reports and code are all welcome. Topics where help is especially wanted are collected in the [Discussions](https://github.com/i3cm-org/i3cm-base/discussions). The [documentation](https://github.com/i3cm-org/i3cm-base/tree/main/docs) explains the concepts.

**This repository** is the `dms` module of [i3cm](https://github.com/i3cm-org/i3cm-base). Modules bring the business functions, such as tasks, documents and mail. The kernel provides objects, versions, rights and the interfaces for people and agents.

## Overview

Document management module for i3cm (namespace `dms:`): documents with content,
media type, versions and texts, filing in rooms and views, search and preview.
It is the common base of the import chain: scans, files, mails and mail
attachments are all documents.

This repository holds the declarative part of the module (`i3cm/`: types,
profiles, named filters, views, translations in German and English, UI
templates) and its operations as a WebAssembly component (`ops/`). It builds on
the storage, full-text search and file-system functions of the i3cm core.

**Version and kernel.** This branch holds module version `0.5.0-alpha.1`
(unreleased), which **requires kernel 0.12** and the module interface
`i3cm:module@0.8.0`. The released version 0.4.3 runs on kernel 0.11.3 only, and
0.4.3 does not load on kernel 0.12. `0.5.0-alpha.1` is an intermediate step
towards 0.5.0: what is still missing is listed in [docs/planned.md](docs/planned.md),
the changes in [CHANGELOG.md](CHANGELOG.md).

The module requires `base`, is mandatory (every tenant has it) and owns two
rooms: the module room `dms`, and `dms-nobody`, an empty placeholder room (see
[Profiles](#profiles)). Each scan source has its own room directly below `dms`.
Rights act at rooms: the readers of a scan source read what lies in the
source's room, through an assignment of `dms:sourceReader` at that room, which
an administrator makes by hand in this version.

The reference documentation is in [docs/](docs/README.md):

| Page | Content |
|---|---|
| [architecture.md](docs/architecture.md) | how a document travels from import to search |
| [developer/types.md](docs/developer/types.md) | types, named filters, views |
| [developer/operations.md](docs/developer/operations.md) | operations, hooks, errors |
| [developer/renderers-and-unpackers.md](docs/developer/renderers-and-unpackers.md) | the loop of a renderer or an unpacker |
| [operator/README.md](docs/operator/README.md) | versions, installing, running |
| [tenant-admin/README.md](docs/tenant-admin/README.md) | profiles, scan sources, rooms |
| [decisions/](docs/decisions/README.md) | why the module is built this way |
| [planned.md](docs/planned.md) | what is still to come for kernel 0.12 |
| [CHANGELOG.md](CHANGELOG.md) | changes per version |

## At a glance

- **Types:** `dms:Document` (content, media type, texts `txt`, `html`, `md`, `mdplain`), `dms:Image`
  (images of `md`), `dms:Rendition` and `dms:UnpackAttempt` (records of rendering and unpacking),
  `dms:ScanSource` (a scanner or watched folder with its own room), `dms:Binder` (a file folder).
- **Operations:** `import`, `render`, `setMdplain`, `addParts`, `finishUnpack`, `createScanSource`,
  `file`; hooks `onContent` and `checkSourceLink`.
- **Profiles:** `reader`, `clerk`, `sourceReader`, `renderer`, `unpacker`, `importer`,
  `sourceAdmin`.

## Profiles

No profile carries a condition (kernel 0.12 refuses them). A right holds in the
room an assignment names and in the rooms below it; without a room in the
assignment, it holds in the profile's own fixed room. The full table is in
[docs/tenant-admin/](docs/tenant-admin/README.md#profiles).

| Profile | In short |
|---|---|
| `reader` | reads documents, records, images, scan sources and binders |
| `clerk` | `reader`, plus writing, creating and deleting documents, images and binders; files documents into rooms through `file` (no `place` or `remove` of its own); reads rooms |
| `sourceReader` | reads the documents, records and images of one scan source and the source itself, when assigned at the source's room |
| `renderer`, `unpacker` | read documents everywhere and record their attempts; results only through `render`, `addParts`, `finishUnpack` |
| `importer` | creates documents in the module room and the rooms of scan sources; reads nothing |
| `sourceAdmin` | manages scan sources and names their readers |

**Assign `sourceReader` per scan source, by hand, at the source's room.**
`createScanSource` answers the id of the source's room as `room` (for an
existing source: `GET /v1/objects/<source id>/ends/room`, and its readers at
`…/ends/readers`; the object view shows no ends, but its `rooms` field names the
source's room, as the source lies in its own room). Carrier and
room are ids (UUIDs). Then:

```sh
curl -X POST "$I3CM/v1/assignments" -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"profile": "dms:sourceReader", "carrier": "<account or group id>", "room": "<room id of the source>"}'
# answers {"id": "<assignment id>"}; list with GET /v1/assignments?carrier=<id>,
# end with DELETE /v1/assignments/<assignment id>
```

- An assignment **without `room`** acts at the placeholder room `dms-nobody`
  and reads nothing.
- Naming an account or group in the source's `readers` gives no right in this
  version, and removing it from `readers` does **not** end its assignment: end
  the assignment as well.
- **Never put anything into `dms-nobody`.** The module keeps it empty: no code of
  the module puts anything there, and `file` and `import` refuse it. That does
  not make it impossible: the module's carrier and `clerk` hold their rights at
  the root room, which covers `dms-nobody` too, so a clerk could create a
  document there through the kernel's API. Whatever lies there would be read by
  every account with an assignment of `sourceReader` without a room. `file`
  cannot take it out again: delete it, or move it with an account that holds
  `place` and `remove` for each explicit type of the object (`dms:Document`, and
  `dms:Rendition` or `dms:UnpackAttempt` when a record is attached); in practice
  the tenant administrator holds them. The call is
  `POST /v1/objects/<id>/move` with `Content-Type: application/json` and
  `{"room": "<room id>", "from": "<dms-nobody id>"}`.
- Compared with 0.4.3, readers of a scan source lose the documents of the
  source that do not lie in the source's room (in 0.4.3 the right followed the
  source into every room). Documents are imported into the source's room and
  stay there in this version: `file` refuses the source's room as `from`, so a
  clerk can file such a document into further rooms but not take it out.
- Assign `sourceReader` only at rooms of scan sources: at any other room it
  reads every document there.

## Operations

All operations take their files as pickup tickets (`ticket`, values `tk_…`,
answered by the kernel's upload: `POST /v1/upload-tokens`, then the file to the
upload URL with `Authorization: Upload <token>`, in one request up to 64 MiB,
larger files through an upload session; see the kernel's
[Uploads](https://github.com/i3cm-org/i3cm-base/blob/main/docs/developer/api.md#uploads));
the former parameter `upload` is refused with `dms.bad_params`. A ticket can be
attached once; if a call fails, its tickets stay valid. Details and an example:
[docs/developer/operations.md](docs/developer/operations.md).

- **`import`** stores a file as a document in a scan source (its room), a room,
  or the module room. The reserved rooms `dms-nobody` and (later) the work room,
  and the rooms of scan sources, are refused as `room` (use `source`).
- **`render`** stores a renderer's result. The images are created by the
  module's carrier; renderers no longer create images, but whoever may call
  `render` thereby has images created. `mdplain` is still required with `md`
  in this version.
- **Frozen documents** are left out of the work lists in this version:
  `render`, `addParts`, `finishUnpack` and `setMdplain` would fail on them
  with `object.frozen`.
- **`file {id, room, from?}`** places a document in one more room, or moves it
  from `from` to `room`. The caller must read the document and be a clerk in
  `room` (and in `from`); for a document that is not frozen, the caller must
  also be able to write it, because placing it gives it every right that holds
  in the target room. `file` asks "is the caller a clerk here" as
  `create@dms:Binder` at the room: of the module's profiles only `clerk` may
  create binders. A profile that may create documents but not binders
  therefore cannot use `file`. Parts of archives, objects of other modules,
  `dms-nobody` and the rooms of scan sources are refused (as `room` and as
  `from`).
- **No moving through the kernel.** `POST /v1/objects/{id}/move` and `place`,
  `remove` or `move` in orders now give a clerk `rights.denied`: filing goes
  only through the operation `dms:file`. The UI has nothing for this yet.
- **`createScanSource`** creates a scan source with its own room directly below
  `dms`; `parent` is taken only when it is the module room.
- **New content of an archive** deletes at most 50 of its parts per order, the
  innermost first; frozen parts are kept. If parts are left over, the archive
  keeps `unpackState` `started` and stays off the unpackers' list: a clerk finds
  the leftovers by `archiveId = <archive id>`, deletes them and ends
  `unpackState`. Frozen leftovers cannot be deleted in this version.
- **Deleting a scan source** (`sourceAdmin`) deletes only the source. End the
  assignments of `sourceReader` at its room first; the room stays and a tenant
  administrator removes it once it is empty.

## Errors

Errors are JSON objects with `error_id`, `description`, `params`, `hint` and
`status`. New in this version:

| Error id | Status | Meaning |
|---|---|---|
| `dms.bad_parent` | 422 | `createScanSource`: `parent` is not the module room |
| `dms.reserved_room` | 409 | `file`, `import`: the room is `dms-nobody`, the work room, or the room of a scan source |
| `dms.part_follows_whole` | 409 | `file`: a part lies where its whole lies |
| `dms.foreign_type` | 409 | `file`: the object has a type of another module, which moves it |
| `dms.not_a_document` | 409 | `file`: only documents are filed |
| `dms.not_a_part` | 409 | new content of an archive: a document to delete is not a part of it; nothing is written, so the new content is refused. A clerk unlinks `container` at the named document, or deletes it, then writes the content again |

`dms.bad_params` also answers `upload` (now `ticket`). Passed through from the
kernel: `ticket.invalid`, `placement.owned`, `object.last_room`. The full list
is in [docs/developer/operations.md](docs/developer/operations.md#errors).

## Build and test

```sh
cd ops && cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

Every push runs lint, the kernel's `typecat check` (against the kernel 0.12
commit named in `.github/workflows/ci.yml`), clippy, build and unit tests in
continuous integration.

## License

Apache License 2.0, see [LICENSE](LICENSE).
