# Documentation

Where to start, by what you want to do. The current module version is 0.8.0-alpha.2, a pre-release
that requires kernel 0.13.0-beta.5 or later and the module `tasks` 0.7.0-alpha.11 or later; the
latest release that is not a pre-release is 0.5.4, which requires kernel 0.12.4 or later. Each page
names in its header the version it describes; what came later is marked "since" with its version. Module
0.4.3 for kernel 0.11.3 is described at the tag `v0.4.3`.
The historical plan for 0.5 and 0.6 is in [planned.md](planned.md), the changes per version
in [../CHANGELOG.md](../CHANGELOG.md).

| You want to | Read |
|---|---|
| Understand how the module works | [architecture.md](architecture.md), then [decisions/](decisions/README.md) for why |
| Look up types, named filters and views | [developer/types.md](developer/types.md) |
| Call an operation, handle an error | [developer/operations.md](developer/operations.md) |
| Write a renderer or an unpacker | [developer/renderers-and-unpackers.md](developer/renderers-and-unpackers.md) |
| Write an HTTP client that brings documents in, or an admin client: requests, answers, outcome classes (**draft**) | [clients/contract.md](clients/contract.md) |
| Write a drone (renderer, unpacker): work lists, results, outcome classes (**draft**) | [drones/contract.md](drones/contract.md) |
| Install and run the module | [operator/README.md](operator/README.md) |
| Give people and agents rights, set up scanners | [tenant-admin/README.md](tenant-admin/README.md) |
| See the historical plan for 0.5 and 0.6 | [planned.md](planned.md) |

The kernel's documentation explains objects, rooms, rights, views, the API and the file system that
this module builds on: [i3cm-base/docs](https://github.com/i3cm-org/i3cm-base/tree/main/docs).
