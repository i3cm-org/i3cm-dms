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
the storage, full-text search and file-system functions of the i3cm core. The
module requires `base`, is mandatory (every tenant has it) and owns one room,
the module room `dms`.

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
| [planned.md](docs/planned.md) | the rework for kernel 0.12 (in progress) |

## At a glance

- **Types:** `dms:Document` (content, media type, texts `txt`, `html`, `md`, `mdplain`), `dms:Image`
  (images of `md`), `dms:Rendition` and `dms:UnpackAttempt` (records of rendering and unpacking),
  `dms:ScanSource` (a scanner or watched folder with its own room), `dms:Binder` (a file folder).
- **Operations:** `import`, `render`, `setMdplain`, `addParts`, `finishUnpack`, `createScanSource`;
  hooks `onContent` and `checkSourceLink`.
- **Profiles:** `reader`, `clerk`, `sourceReader`, `renderer`, `unpacker`, `importer`,
  `sourceAdmin`.

## Build and test

```sh
cd ops && cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

Status: the released version is 0.4.3, for kernel 0.11.3 and the module interface
`i3cm:module@0.6.6`. `main` is being reworked for kernel 0.12 (see [docs/planned.md](docs/planned.md));
its interface is still that of 0.4.3. Every push runs lint, the kernel's `typecat check`, clippy,
build and unit tests in continuous integration.

## License

Apache License 2.0, see [LICENSE](LICENSE).
