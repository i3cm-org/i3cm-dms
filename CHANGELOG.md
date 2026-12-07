# Changelog

All notable changes to the `dms` module. Versions follow semantic versioning; pre-releases
(`-alpha.N`) are steps towards the next version and are not tagged.

## 0.5.0-alpha.1 (unreleased)

Requires kernel 0.12 (built and checked against kernel commit
`d0e1f6e1a032326c355c2c20806d331bcb7b3d8b`) and the module interface `i3cm:module@0.8.0`. It does
not load on kernel 0.11.3; 0.4.3 remains the version for that kernel. This is an intermediate step:
scan sources still need assignments by hand (see below), and it is not meant for production tenants.
Coming from 0.4.3: see [docs/operator/README.md](docs/operator/README.md#coming-from-043).

### Breaking

- **Files are pickup tickets.** `import` takes `ticket` instead of `upload`, and so do the entries
  of `images` in `render` and of `parts` in `addParts`. A call with `upload` is refused with
  `dms.bad_params` and a hint. If a call fails, the ticket stays valid.
- **Profiles without conditions.** Kernel 0.12 refuses rights with conditions.
  - `sourceReader` reads documents, rendering and unpacking records, images and scan sources at
    the room it is assigned at. Its fixed room is the new empty room `dms-nobody`: assigned without
    a room it reads nothing. An administrator assigns it per scan source at the source's room
    (`POST /v1/assignments` with `room`). `readers` of a scan source no longer gives a right by
    itself.
  - `clerk` no longer has `place` and `remove`; it places and moves documents through the new
    operation `file`. It reads rooms (`read` on `base:Room`).
  - `renderer` no longer creates images; `render` creates them as the module's carrier.
- **Readers of a scan source** read only what lies in the source's room. Documents imported into a
  source stay in its room in this version (`file` refuses the source's room as `from`); a clerk
  can file them into further rooms. Documents of a source that 0.4.3 kept elsewhere are no longer
  read by the source's readers.
- **`createScanSource`** takes `parent` only when it is the module room `dms`
  (`dms.bad_parent`, 422).
- **`import`** refuses the module's reserved rooms and the rooms of scan sources as `room`
  (`dms.reserved_room`, 409); documents of a source come with `source`.
- **Frozen documents** are left out of all work lists (`_frozen = false`) until the module can
  record their rendering.

### Added

- Operation `file {id, room, from?} -> {id, rooms}`: places a document in one more room, or moves
  it from `from` to `room`. The caller must read the document, be a clerk in `room` (and in
  `from`), and, for a document that is not frozen, be able to write it. Parts, objects of other
  modules, `dms-nobody` and the rooms of scan sources are refused.
- Room `dms-nobody`: an empty placeholder room, the fixed room of `sourceReader`.
- Errors `dms.bad_parent`, `dms.part_follows_whole`, `dms.foreign_type`, `dms.reserved_room`,
  `dms.not_a_part`, `dms.not_a_document`.

### Changed

- The module's carrier deletes documents without a condition in its profile; the code deletes only
  parts bound to the archive it works on (`dms.not_a_part` otherwise).
- New content of an archive deletes at most 50 of its parts per order, the innermost first; frozen
  parts are kept. If parts are left over, the archive keeps (or gets) `unpackState` `started` and
  stays off the unpackers' list until a clerk has deleted the leftovers and ended `unpackState`.
- `file` with `from` also works when the document lies in `room` already: it takes the document
  out of `from`, the way to leave one of several rooms.
- The module interface is `i3cm:module@0.8.0`.

### Removed

- The error `dms.no_work_room` (it was never answered by a released version).

## 0.4.3

For kernel 0.11.3 and the module interface `i3cm:module@0.6.6`. Earlier versions are described in
the release notes of their tags.
