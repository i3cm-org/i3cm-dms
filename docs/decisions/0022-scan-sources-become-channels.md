# 0022 — Scan sources become channels, and their profiles leave in two steps

- Status: accepted; no. 6 refined for 0.7.0-alpha.12 and carried out for the profiles in
  0.7.0-alpha.14 (see the notes there)
- Date: 2026-12-24

## Context

Since 0.6.0-alpha.1 every scan source is a channel of kind `scanner` with the same object id
([0019](0019-inbound-channels.md)). What was kept alongside for one release still stood in
0.7.0-alpha.2: the operations `createScanSource` and `deleteScanSource`, the view `sources`, the
parameter `source` of `import` as an alias of `channel`, the scan-source rights in the reader and
admin profiles, and the profiles `dms:sourceReader` and `dms:sourceAdmin`, whose assignments the
module itself still made for the readers of a scan source. Two ways led to the same result, and
every change to channels had to be made twice.

Three facts of the kernel shape how the rest can go:

- **A profile the module no longer declares is kept.** At the sync of a tenant the kernel keeps
  such a profile with the rights it had last, and every assignment of it stays in force. Dropping
  `sourceReader` from the module would therefore leave its rights, scan-source rights included,
  with every holder for good, and nothing in the module could end them any more.
- **Creating and ending an assignment both need every right of the profile.** The module's
  carrier `readers` holds the rights of `channelReader`; it can end an assignment of
  `sourceReader` only if that profile carries no right beyond those.
- **Frozen documents keep their references.** A document frozen before 0.6.0 has `source` and no
  `channel`; it cannot take a new reference value. `source` points to the same object as the
  channel, but only as long as `dms:Document.source` and the type `dms:ScanSource` are declared.

## Decision

1. **One way to make a scanner.** `createScanSource` and `deleteScanSource` are removed; a
   scanner is a channel created with `createChannel` (`kind: "scanner"`, which it no longer
   refuses) and deleted with `deleteChannel` (which now also takes a scan source of an earlier
   version). The view `sources` and its icon go.
2. **`import` refuses `source`.** A call that sends it is answered `dms.bad_params` naming
   `source`, and nothing is stored. The value would be the same as `channel`; refusing it makes a
   scanner station that was not switched fail loudly, instead of storing into the module room or
   being accepted for one more release that nobody notices.
3. **The type and the reference stay, deprecated and only read.** `dms:ScanSource` keeps its
   declaration (without a default view) and `dms:Document.source` stays, so that frozen documents
   still show where they came from and the lifecycle hook `upgradeChannels` can still make the scan
   sources of a tenant from before 0.6.0 channels. `dms:reader` and the module's carrier keep their
   read rights on scan sources for that; no other profile has a right on them any more.
4. **The profiles leave in two steps.** In this version `dms:sourceReader` and `dms:sourceAdmin`
   stay declared, deprecated, with exactly the rights of `dms:channelReader` and
   `dms:channelAdmin` (none on scan sources). No reader loses access to documents with the
   upgrade, the scan-source rights end at the sync, and the carrier `readers` can end
   `sourceReader`. A holder of `sourceReader` at the room of a scan source frozen before 0.6.0,
   which never became a channel, no longer reads that scan-source object unless it holds
   `dms:reader`. The
   module no longer makes assignments of either.
5. **`upgradeStock` replaces the assignments.** A new step `sourceAssignments` finds every
   assignment of the two profiles through a named filter on `base:Assignment`. For one of
   `sourceReader` at the room of a channel `dms` made, it links the holder at the channel's
   `channelReaders`; the hook `keepReaders` then makes the holder's `channelReader` at the room
   and ends the holder's `sourceReader` there made by the module or by an administrator. A replaced
   assignment drops out of the search, so the step is safe to run again and writes nothing the
   second time. Assignments of `sourceAdmin`, and those of `sourceReader` the step cannot place
   (another room, a frozen channel, a holder that is gone, an assignment with the profile's own
   rooms) or may not end (one of another origin, such as the copy of an invited agent or a rule,
   which only its person, a tenant administrator or the kernel may end: the module's order would
   be refused), are left, counted and listed as unmigratable: the module's carriers may not grant
   the rights of `channelAdmin`, and a reader outside a channel's room needs a person's judgement.
   The hook leaves assignments of another origin alone as well.
6. **Removal later.** A later version removes the two profiles, `dms:ScanSource` and
   `dms:Document.source`, once the stock of the tenants is through. The operator's upgrade notes
   name the order: switch the scanner stations to `channel` first (taken since 0.6.0-alpha.1, so
   intake never stops), then upgrade, then run `upgradeStock`.

   *Note (0.7.0-alpha.12):* the removal itself goes in steps, for the same reason as in no. 4.
   Since 0.7.0-alpha.12 `dms:sourceReader` and `dms:sourceAdmin` stay declared with an empty list
   of rights. At the sync the kernel replaces a declared profile's rights with the new ones, so
   every assignment left of the two, also one of another origin that the module may not end, gives
   nothing from then on. The report of `upgradeStock` counts what is left of them
   (`deprecatedProfiles`) for the administration of the tenant to end; it writes nothing. A later
   version stops declaring the two profiles: the kernel then keeps them, without rights. Holders of
   `sourceAdmin` lose the administration of channels unless an administrator assigned them
   `dms:channelAdmin` first; the operator's upgrade notes say so. `dms:ScanSource` and
   `dms:Document.source` stay declared and only read for as long as frozen documents need them:
   dropping them would take the origin of a frozen document out of the API, and a frozen reference
   cannot be moved to `channel`.

   *Note (0.7.0-alpha.14):* the module no longer declares `dms:sourceReader` and
   `dms:sourceAdmin`. At the sync the kernel keeps both, with the empty rights of 0.7.0-alpha.12,
   and every assignment of them, and warns that the profile "is no longer defined by the module
   (kept)". The step `sourceAssignments` and its named filter go with them, and the hook
   `keepReaders` no longer ends assignments of `sourceReader`. The report of `upgradeStock` still
   counts what is left (`deprecatedProfiles`, by the profile's name); a tenant administrator ends
   those assignments (the kernel lets an account with `grant` on assignments at the room end
   them, since the profile asks no right of its own). A tenant must have run 0.7.0-alpha.12 or
   later first: only that version emptied the rights, and the kernel keeps a profile's last
   rights once the module stops declaring it.

## Alternatives considered

- **Drop the two profiles now.** The kernel would keep them with their old rights, scan-source
  rights included, and every assignment in force, with nothing left in the module to end them.
- **Keep the profiles and leave their assignments alone.** Holders would keep reading, but
  through a profile no screen explains, and the profiles could never be removed.
- **Replace the assignments in the lifecycle hook.** The hook runs in the one order that records
  the new version, under its time limit; a tenant with many readers would answer
  `module.upgrade_pending` for good. The stock moves through `upgradeStock` for this reason
  ([0018](0018-the-stock-moves-in-one-repeatable-hook.md)).
- **Keep `source` in `import` as an alias for another release.** It costs nothing in code, but a
  station still sending it never learns that it must change, and the alias would have to go
  later with the same break.
- **Grant `channelAdmin` for each `sourceAdmin` in the step.** The module's carriers do not hold
  the rights of `channelAdmin` and must not: they would then be able to hand on administration.

## Consequences

- A tenant upgrades without a gap: readers keep reading documents through the deprecated profile
  until the step has replaced it; they no longer read the deprecated scan-source part of the
  object, and a scan source frozen before 0.6.0 is read only through `dms:reader`.
- An administrator has a short list of assignments to replace by hand (`sourceAdmin`, and readers
  outside channel rooms), named in the answer of `upgradeStock`.
- A scanner station that still sends `source` stops working until it is switched to `channel`;
  switched before the upgrade, none does.
- The holder of a replaced `sourceReader` is now named as a reader of the channel, which it was in
  effect; removing it there ends its reading, as for any reader.
- The step depends on the kernel answering a module's named filter on `base:Assignment`; if a
  kernel refuses it, the step fails like any step whose search fails, and the assignments stay.
- One more release carries a type, a reference and two profiles that nothing writes.
