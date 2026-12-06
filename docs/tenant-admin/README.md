# Setting up documents in a tenant

> Describes the released module 0.4.3 (kernel 0.11.3), which is also the interface on `main`. With kernel 0.12 rights act at rooms only; see [../planned.md](../planned.md).

The module is mandatory: it is active in every tenant from its creation, with its room `dms` under the root room. A tenant administrator decides who may do what by assigning the module's profiles to accounts and groups, and sets up scan sources for scanners and watched folders.

## Assigning profiles

Profiles are assigned like those of any module, through the kernel (`POST /v1/assignments` with `{"profile": "dms:clerk", "carrier": "<group or account>"}`, or the administration pages of the UI). Assign profiles to groups rather than to single accounts.

A typical tenant uses:

| Who | Profile |
|---|---|
| everyone who works with documents | `dms:clerk` |
| people who only look documents up | `dms:reader` |
| people who read the documents of one scanner or folder | `dms:sourceReader`, and named in the source's `readers` |
| a renderer agent (text layer, OCR, docling, conversion) | `dms:renderer` |
| an unpacker agent for archives | `dms:unpacker` |
| a scan importer (an agent that watches a scanner or a folder) | `dms:importer` |
| the person who manages scanners and folders | `dms:sourceAdmin` |

`renderer` and `unpacker` see the documents of every room, also attachments in the rooms of other modules: give them to the tenant's own agents only. `unpacker` can create many documents through `addParts` (see [the operations](../developer/operations.md#addparts)); give it to trusted unpackers only.

## Profiles

Rights apply everywhere unless a profile is limited to the module room `dms`
(with the rooms below it, such as the rooms of scan sources).

| Profile | Rights |
|---|---|
| `reader` | reads documents, rendering and unpacking records, images, scan sources and binders |
| `clerk` | `reader`, plus: writes, creates and deletes documents, images and binders, and moves them between rooms (`place`, `remove`, also on the attached rendering and unpacking records, since a move checks every part of the object); writes and deletes rendering and unpacking records (to have a document rendered again; to have an archive unpacked again, also delete its parts and end its `unpackState`) |
| `sourceReader` | reads documents, rendering and unpacking records and images of the scan sources that name the account or one of its groups in `readers`, in every room (the right follows the source, also after a document was filed elsewhere); reads those scan sources in the module room. Parts of an archive from a source are read through the archive; their images, rendering and unpacking records are not (a path from them to the source would take more steps than a right may follow) |
| `renderer` | reads documents and images, creates and writes rendering records, creates images; cannot change a document's attributes, content or texts (results go through `render`) |
| `unpacker` | reads documents, creates and writes unpacking records; cannot create or change documents (parts go through `addParts`); it writes unpacking records, the counts of the limits included, so give it only to trusted unpackers |
| `importer` | creates documents in the module room (so in the scan sources); reads nothing |
| `sourceAdmin` | reads, writes, creates and deletes scan sources in the module room and names their readers; reads accounts and groups. The readers read the source's documents in every room; only `import` and accounts that may write a document (`clerk`) tie a document to a source |

A move checks place and remove for every part of the object: moving a
rendered document needs these rights also on its rendering record, which
`clerk` has in every room.

`keeper` and `roomMaker` belong to the module's own identities, the carriers
`system` and `rooms`, which act only inside the operations below. They are not
meant for accounts.

## Scan sources

A scan source stands for one scanner or watched folder. It has its own room below the module room, and its documents lie there.

1. A `sourceAdmin` creates it with the operation `createScanSource` (`{name, location?, description?, readers?}`), which also creates its room. `location` is shown only; credentials never belong there, they stay in the importer's configuration.
2. `readers` names the accounts and groups that may read the documents of this source. Assign `dms:sourceReader` to the same accounts or groups: the profile alone reads nothing, and neither does an entry in `readers` without the profile. Name a group instead of many accounts. (Planned for 0.5: the module creates the assignment from `readers` itself; then `sourceReader` is not assigned by hand.)
3. The importer agent gets `dms:importer` and calls `import` with `source` set to the id of the scan source. Imports into one source run one after the other; a file imported twice from the same source is refused as a duplicate.
4. A `clerk` files documents onward, into another room or a binder. The readers of the source keep reading them, because the right follows the source.

A `sourceAdmin` may delete a scan source. Its documents stay in the source's room, and its readers lose access to them. Move or delete the documents first; the room stays behind and is removed by a tenant administrator once it is empty. An operation that removes a source together with its room and its readers is planned (see [../planned.md](../planned.md)).

## Rooms

The module owns the room `dms`. Documents imported without a room, and the rooms of scan sources, lie there. Documents may lie in the rooms of other modules too: a mail attachment lies where its mail lies. Rights limited to `dms` reach the rooms below it, not the rooms of other modules.
