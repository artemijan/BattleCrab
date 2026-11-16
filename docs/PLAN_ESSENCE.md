# Plan — Essence 10.1 Samurai Crow (remaining work)

Branch `essense-samurai-crow` ports L2J Mobius **Essence 10.1 Samurai Crow**
(protocol 542) to Rust, forked from `salvation`. The port is complete against the
Java spec apart from the items below. The milestone history (E0–E14, the E13
coverage batches and the 2026-11-16 client-packet audit) was removed from this
file; it lives in git (`git log -- docs/PLAN_ESSENCE.md`).

**Spec:** `../gitlab/L2J_Mobius/L2J_Mobius_Essence_10.1_SamuraiCrow` (`java/` +
`dist/`), as on disk. Parity is 100%, quirks as written; no business-logic
deviations (ini defaults ship untouched; only infrastructure keys stay Rust-side).

| Appendix | Covers |
|---|---|
| [essence/protocol.md](essence/protocol.md) | Handshake, opcode shifts, changed layouts |
| [essence/engine.md](essence/engine.md) | Classes, formulas, skills, Essence systems |
| [essence/datapack.md](essence/datapack.md) | Datapack inventory, loader formats, config keys |
| [essence/red-tests.md](essence/red-tests.md) | Test baseline notes |

## Open — needs work

1. **Geodata.** Removed in E0; the user supplies Essence geodata. Restore the 8
   geodata tests once it lands.
2. **Salvation merge (D3).** Deliberately not done. If done: keep removed systems
   deleted, then re-run `config_boot_warnings` and `schema_parity`.
3. **Tooling.** An Essence dat-schema for the vendored set needs the Essence
   client files and the l2clientdat schemas; `gen-messages` needs the client
   too. Both wait for the client.

Everything else is done: the E14 handler diff, the 300 top-level and the
sub-package client-packet audits, and the quests (every Java class under
`scripts/quests`, `ai`, `events`, `instances`, `village_master` and `custom` has
a Rust counterpart). The three old E14 doubts were re-read: the reflect gate now
includes `isInvul`, the mana-damage and FatalBlow paths match Java.

## Known deviations (kept on purpose)

- `DlgAnswer` claims the revive answer first (the port's revive prompt is a text
  dialog, so there is no message id to gate on).
- `RequestSendPost` cannot see an offline GM recipient's access level; a package
  to an offline recipient cannot count their stored freight (no table carries it).
- `RequestMoveToLocationInVehicle`: no boats sail on this dist.
- A hidden damage-over-time buff's tick chain is not suspended (its tick is
  skipped through the caster check).
- `onActionRequest` runs before the handler's own guards.
- Show Off social action return value; the login seed of the last server
  position; the out-of-bounds object dispose; the warehouse deposit manager range
  (the port keeps no last-folk NPC); requester-side item extras.
- Select-then-attack in `AttackRequest`.
- Kept from the sub-package audit: `ExPetEquipItem`/`ExPetUnequipItem` do not
  defer while the owner casts or attacks; `RequestFriendInvite` also refuses a
  requester with a pending request and `RequestAnswerFriendInvite` clears the
  request before the already-friends test (the port's request model is shared);
  `RequestShuttleGetOn` adds an instance filter; `RequestKeyMapping` while
  entering answers an empty layout; `RequestGetItemFromPet`'s flood refusal is
  silent (Java says "You get items from pet too fast.").
- `NotifyTrainingRoomEnd`'s teleport to `getLastLocation()`: nothing in Java
  ever sets that location for the camp, so the call has no target; not ported.
- Not diffed line by line: the `RequestCrystallizeEstimate` tail,
  `ExMercenaryCastleWar*` builders, `RequestCompound*Try` internals,
  `enchant/multi`.

## Not ported — no carrier on this dist

Java code nothing on this dist can reach, so it stays unported: `BONUS_RAID_POINTS`,
the commission-manager inventory 80% leg, spheric barrier, `Decoy`/trap spawns,
airships, the servitor `expMultiplier` (inert), cursed weapons, the prime shop's
VIP points, `TimelineManager` (feeds a web server the port lacks), the
Olympiad-match countdown gate, `Incarnation`. Per-system "not ported" notes are in
the git history of this file and in `docs/essence/engine.md`.

## Known flaky tests (re-run alone before blaming a change)

pet-evolve, bound-item flags, Ifrit, Ignis, Keber, recall_menus, Ruip door,
friendly-NPC follow, kickban, skill-retarget, limited-sayha (wall clock). The
shared_zone/kerr tests read the wall clock and fail Fridays after 22:00.

## Status

Last full run: 4776 passed, 2 skipped. `cargo fmt` + `cargo clippy -D warnings`
clean (pre-commit hook).
