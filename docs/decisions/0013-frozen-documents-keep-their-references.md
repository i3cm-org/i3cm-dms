# 0013 — Frozen documents keep their references; later links are held by the linking side

- Status: proposed
- Date: 2026-12-06

## Context

With kernel 0.12 a frozen object keeps every reference attribute it carries itself. Links whose attribute lies on the other object stay free.

## Decision

1. On a frozen document, `concerns`, `source` and `duplicateOf` are fixed, and their targets cannot be deleted while the document exists.
2. Binders hold their documents themselves (`Binder.items`), so documents can still be filed into binders after freezing.
3. There is no separate filing type and no link operation of the module.

## Alternatives considered

- **A filing object of the module between document and target:** a third mechanism next to `concerns` and `items`, and it could not be created by the module's carrier.

## Consequences

Modules that want to relate objects to frozen documents later need an attribute on their own side. Existing links to binders move to `items` in the upgrade.

## Update for 0.5.0-alpha.2

The records of rendering and unpacking are objects of their own and never frozen (see
[0017](0017-records-are-objects-of-their-own.md)), so a frozen document still has its rendering
recorded. In that version the points of this record were not built yet; see the update for
0.5.0-alpha.4.

## Update for 0.5.0-alpha.4

Points 1 to 3 are built. `dms:Binder` declares `items` (`Ref<Document, "binders">[]`), a datum of
the binder: putting a document into a binder needs the right to write the binder and to read the
document, also when the document is frozen, and gives only the binder a new version. The view
`binders` counts and lists `items`, and a file dropped into a binder's folder is linked there; each
document shows its binders in a tab next to `concerns`. Binders are never frozen (`@noFreeze`):
a frozen binder would fix `items` and keep every document in it from being deleted. The hook
`checkSourceLink` is removed: the kernel itself asks for the right to write the document before
`source` is linked, as `source` is a datum of the document. Moving existing `concerns` links to binders into `items` is done by the
operation `upgradeStock` (see [0018](0018-the-stock-moves-in-one-repeatable-hook.md)).
