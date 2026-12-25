# Parity audit 2026-12-24, round 42 backlog: follow tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/World.java` (`removeVisibleObject`), `model/actor/Creature.java` (`onDecay`, `isMoving`), `model/actor/Npc.java` (`onDecay`, `deleteMe`), `ai/AbstractAI.java` (`setIntention`, `stopFollow`), `taskmanagers/CreatureFollowTaskManager.java` (`follow`), `ai/PlayerAI.java` (`changeIntention`, `saveNextIntention`, `onActionReadyToAct`, `onActionFinishCasting`, `onIntentionMoveTo`), `network/clientpackets/MoveToLocation.java`.

Port files (under `crates/gameserver/src/`): `game_loop/combat/intent.rs` (`players_forget_object`, `player_follow_pass`, `player_combat_tick`, `run_queued_action`), `game_loop/npc/mod.rs` (`withdraw_npc`, the NPC teleport), `game_loop/items/ground_items.rs` (caller), `game_loop/space/position.rs` (`handle_move_to_location`'s busy branch), `game_loop/admin/editchar.rs` (`player_intention_name`, now `pub(crate)` with its module, for the test).

Tests: `game_loop/tests/round42_backlog_ai_tests.rs`; `movement_tests.rs`'s `move_click_mid_swing_defers_to_swing_end` now expects the attack intention to stand until the replay. Built with clippy; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

The backlog line (**M**, round41-backlog-ai §Left) holds four items; one entry each.

1. A despawned NPC cast target is forgotten by every holder (Java: only those in view, an out-of-view follower keeps walking).
   **F.** `Npc.deleteMe` / `onDecay` → `Creature.onDecay` → `decayMe` → `World.removeVisibleObject(this, oldRegion)`, which sends `FORGET_OBJECT` only to the creatures in `oldRegion.getSurroundingRegions()` (any instance: the region sets are shared). A CAST intention aimed at the NPC from farther away keeps it in `_castTarget`, at the coordinates it decayed at; the walk-to-cast follow goes on to that spot (with its 3000 give-up), and `doCast` refuses the gone target there.
   Port: `players_forget_object` takes the region the object leaves from (`Some` for an NPC's despawn/decay and its teleport, `None` for a ground item). A player whose CAST intention aims at the NPC, standing in a region not adjacent to it and not casting at it, gets the NPC's spot as `CastTargetLastSeen` and no forget; every other holder forgets as before. On an NPC teleport the out-of-view holder keeps the live object (as Java, whose `_castTarget` is the same object), and `CastTargetLastSeen` is not read while the object has a position. Test `a_despawned_npc_is_forgotten_only_by_casters_in_view`.
   The last spot is taken as standing: an NPC despawned mid-walk keeps its `_move` in Java (`decayMe` does not stop it), so `startFollow` would shrink the offset by 100 for it. Decay after death, the usual case, is standing in both.

2. `player_follow_pass` gives up past 3000 without stopping the walk.
   **F.** `CreatureFollowTaskManager.follow`: `ai.getTarget() == null` and `!isInsideRadius3D(followTarget, 3000)` both run `ai.setIntention(IDLE)`, which stops the follow and the walk (`onIntentionIdle` → `clientStopMoving`) and forgets `_nextIntention`. The port only removed the `Intent`; both branches now call `set_player_idle_intention`. Tests `a_follow_given_up_past_3000_stops_the_walk`, `a_follow_whose_target_left_stops_the_walk`.

3. `//editchar`'s intention name treats "moving" as MOVE_TO.
   **F.** `player.getAI().getIntention().name()` is the AI's `_intention`. `player_intention_name` now reads, in order: a cast in flight (`Casting`) as `CAST` (`useMagic` → `setIntention(CAST)`; the port keeps the intention the cast resumes as the `Intent`), the standing `Intent`, `is_move_to_intention` as `MOVE_TO`, sitting as `REST`, else `IDLE`. The "any `Movement`" and "any `Following`" rows are gone: a walk or follow no intention ordered (a follow left running after its intention, a charge, a forced move) is not an intention of its own. Test `editchar_intention_name_reads_the_intention_not_the_walk`.

4. A move click mid-swing/cast drops the standing `Intent` (Java leaves it).
   **F** mid-swing, **C** mid-cast. `MoveToLocation` → `setIntention(MOVE_TO, loc)`: `stopFollow()` first, then `PlayerAI.onIntentionMoveTo`, which for `isAllSkillsDisabled() || isCastingNow() || isAttackingNow()` sends `ActionFailed`, `saveNextIntention(MOVE_TO)` and returns, leaving `_intention` as it was. Mid-swing that is ATTACK, kept until `onActionReadyToAct` replays the move (`setIntention(MOVE_TO)` replaces it) and only then thinks. Mid-cast `_intention` is CAST; the port has no CAST `Intent` during a cast (`do_cast` removes it) and keeps the intention the cast would resume as the `Intent` — Java's `_nextIntention`, which the saved move overwrites, so removing it there was already Java's.
   Port: the busy branch keeps the `Intent` mid-swing (removes it mid-cast as before) and runs `stop_follow` in both cases. `run_queued_action`'s move replay runs `stop_follow` and drops the `Intent` before `intention_move_to` (`changeIntention(MOVE_TO)`). `player_combat_tick` does not think about an intention while a saved move waits out the swing, and replays the move before the think once the swing is over, so the attack's target dying with the swing does not drop the move (`target_is_dead` → IDLE would have cleared it). Test `a_move_clicked_mid_swing_survives_the_swing_killing_its_target`; `move_click_mid_swing_defers_to_swing_end` updated.

## Left

- Out-of-view holders of an NPC through an attack, interact, follow or pick-up intention (or a running cast at it) still forget it on its despawn wherever they stand. Java keeps it for them too and lets their next think drop it (`checkTargetLostOrDead`: a decayed NPC is dead), which for a dead NPC ends the same way; a live NPC deleted out of view (`deleteMe` of a living spawn) would be walked toward in Java. Not on this line.
- `onIntentionMoveTo` also saves the move for `isAllSkillsDisabled()` (stun, sleep, paralysis, skill block): Java's stunned player has the click replayed at the next `onActionReadyToAct`. The port's `handle_move_to_location` answers every movement-disabled player with `StopMove` + `ActionFailed` ahead of the busy branch and keeps nothing; for a rooted (movement-disabled, not all-skills-disabled) player Java changes the intention to MOVE_TO, aborts the attack and `moveTo` refuses with `ActionFailed` only. Not on this line.
- A despawned NPC that was walking is taken as standing at its last spot (entry 1).
