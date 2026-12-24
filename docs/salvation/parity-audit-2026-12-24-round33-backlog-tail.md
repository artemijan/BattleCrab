# Parity audit 2026-12-24, round 33 backlog: talk-stop/offline-trader tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `dist/game/data/scripts/handlers/actions/click/NpcClick.java` (`onAction`), `model/actor/Creature.java` (`isMoving`, `stopMove`), `ai/CreatureAI.java` (`onIntentionActive`), `data/sql/OfflineTraderTable.java` (`restoreOfflineTraders`), `model/actor/Player.java` (`load`, `restore`).

Port files (under `crates/gameserver/src/`): `game_loop/space/position.rs`, `game_loop/combat/target.rs`, `game_loop/client/lobby.rs` (visibility only), `game_loop/commerce/offline_trade.rs`.

Tests: `game_loop/tests/round33_backlog_tail_tests.rs`. Built with clippy; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** `combat::target`'s talk-to-NPC stop checks only `Movement`, not a path search still out (`PathWait`) — round32-backlog-tail §Left.
   **F.** `NpcClick.onAction`'s in-reach talk does two separate things: `if (player.isMoving() && npc.isInsideRadius3D(player, INTERACTION_DISTANCE)) player.getAI().setIntention(ACTIVE)` (whose `clientStopMoving(null)` stops a moving player), then `if (npc.isMoving()) player.stopMove(null)`. `isMoving()` is `_move != null`, and Java's path search runs inside `moveToLocation`, so a creature with a search still out is moving. The port tested only `Movement` on both sides and called `stop_movement` for either.
   The moving test now lives in one place: `position::is_moving` (`Movement` or `PathWait`), used by `stop_movement`, by `handle_cannot_move_anymore` (which had an exact copy of it, now removed) and by the talk stop. The talk stop is split as Java's is: a moving player gets `stop_movement` (the search is dropped, the reply lands stale); a moving NPC gets the player `stopMove(null)`, which is unconditional in Java, so the player's search is dropped and `StopMove` is broadcast even when the player stands still (the port sent nothing then). The distance term needs no check here: the branch is only reached after `can_interact`, which already requires `INTERACTION_DISTANCE` in 3D.
   Tests `talking_during_a_path_search_drops_it`, `talking_to_an_npc_mid_search_stops_the_player`, `talking_while_both_stand_sends_no_stop`.

2. **M** The offline-trader restore (`offline_trade`) never runs `restore_char_data`, so offline traders get no item, option or agathion skills (pre-existing) — round32-backlog-tail §Left.
   **F.** `OfflineTraderTable.restoreOfflineTraders` builds each shop with `Player.load(charId)`, the same `Player.restore` the login path runs (inventory restore with its equip listeners, `restoreCharData`, `recalculateStats(false)`, the penalty refreshes), then spawns it, sits it down and calls `restoreEffects()`. `offline_trade::restore_one` now calls `lobby::restore_char_data` (made `pub(crate)`) right after `spawn_into`, in place of the bare `refresh_conditioned_passives` it ran before (which `restore_char_data` includes), and before `restore_persisted_buffs`, the same order as EnterWorld. The shop has no client, so nothing it does is sent.
   Test `a_restored_offline_trader_has_its_item_skills`.

## Left

- New: the talk stop's player branch stands for `setIntention(ACTIVE)` with only its `clientStopMoving`; Java's `onIntentionActive` also changes the intention to ACTIVE, clears the cast target and runs `clientStopAutoAttack` (and does nothing at all if the intention was already ACTIVE). Not compared here; not in this slice.
