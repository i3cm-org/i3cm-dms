# Running the module

> Describes the released module 0.4.3 (kernel 0.11.3), which is also the interface on `main`.

`dms` is a mandatory module of i3cm. Every tenant has it active from its creation. An operator
installs a version of it on the server, keeps it in step with the kernel, and runs the agents that
render and unpack documents.

## Versions and compatibility

| Module | Kernel | Module interface |
|---|---|---|
| 0.4.3 | 0.11.3 | `i3cm:module@0.6.6` |
| 0.5.0 (in progress, see [../planned.md](../planned.md)) | 0.12 | `i3cm:module@0.8.0` (planned; depends on the kernel release) |

A module version runs only on the kernel it names. Version 0.5.0 needs the interface of kernel
0.12. Version 0.4.3 no longer loads on kernel 0.12: its `sourceReader` profile uses conditions in
rights, which kernel 0.12 refuses (`module.conditions_unsupported`). Upgrade the kernel and the module together. A tenant moves from
0.4.3 to 0.5.0 in one step, through the module's upgrade hook (planned: the tenant is locked during the upgrade, and its duration is not measured yet).

Tenants that still hold the texts `plain` and `ocr` from the first releases keep them as read-only leftovers; the module does not migrate them.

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
- **Its room.** The module room `dms` is created with the tenant. If it is missing, operations fail
  with `dms.no_module_room`.
- **Agents for the content.** Without renderers documents are stored and found by title, date and
  sender, but not by their text. Without unpackers archives stay closed. Give each agent an account
  with the profile `dms:renderer` or `dms:unpacker` (see
  [../developer/renderers-and-unpackers.md](../developer/renderers-and-unpackers.md)).
- **Time for large archives.** New content of an archive deletes its parts in the same order. An
  archive with thousands of parts may exceed the time limit of one order.

## Watching it

In 0.4.3 (the views change with 0.5.0, see [../planned.md](../planned.md)):

- The view `rendering` shows rendering records by outcome and tool family. `untextured` shows
  documents that are still waiting for `md`.
- A document that failed three times with one tool family leaves its list. It stays visible in
  `rendering` with outcome `failed`.

## Building from source

```sh
cd ops
cargo test -p dms-logic
cargo build --release --target wasm32-wasip2 -p dms-ops   # target/wasm32-wasip2/release/dms_ops.wasm
```

The declarative part is checked with the kernel's `typecat check`. Every push runs lint, `typecat`,
clippy, build and tests in continuous integration.
