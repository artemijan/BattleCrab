# Parity audit 2026-12-24, round 34 backlog: talk-stop intention tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `dist/game/data/scripts/handlers/actions/click/NpcClick.java` (`onAction`), `ai/AbstractAI.java` (`setIntention`, `clientStopMoving`, `clientStopAutoAttack`, `stopFollow`), `ai/CreatureAI.java` (`onIntentionIdle`, `onIntentionActive`, `onActionArrived`, `onActionArrivedBlocked`, `onActionForgetObject`, `checkTargetLost*`), `ai/PlayerAI.java` (`onIntentionActive`, `changeIntention`), `ai/NextAction.java`, `model/actor/Creature.java` (`doAutoAttack`, `teleToLocation`, `doCast`), `model/actor/holders/player/Duel.java` (`stopFighting`), `model/actor/status/PlayerStatus.java` (duel defeat).

Port files (under `crates/gameserver/src/`): `game_loop/combat/intent.rs` (new `set_player_idle_intention`), `game_loop/combat/mod.rs`, `game_loop/combat/target.rs`, `game_loop/combat/attack.rs`, `game_loop/combat/ranged.rs`, `game_loop/combat/damage.rs`, `game_loop/combat/duel.rs`.

Tests: `game_loop/tests/round34_backlog_tail_tests.rs`. Built with clippy; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** The talk-to-NPC stop of a moving player does only `clientStopMoving`; Java's `setIntention(ACTIVE)` also sets ACTIVE, clears the cast target and runs `clientStopAutoAttack` (nothing if already ACTIVE) — round33-backlog-tail §Left.
   **F.** The line read `CreatureAI.onIntentionActive`, but a player never runs it: `PlayerAI.onIntentionActive` is `setIntention(IDLE)`, so there is no already-ACTIVE early return and no region check for a player, and its AI is never ACTIVE (as `admin::editchar::player_intention_name` already notes). A player's `setIntention(ACTIVE)` is therefore: `stopFollow()` (twice, once per `setIntention`), `CreatureAI.onIntentionIdle` — `changeIntention(IDLE)` (the intention and its args go; `PlayerAI.changeIntention` sets `_nextIntention = null`, the move held back mid-swing/mid-cast), `setCastTarget(null)`, `clientStopMoving(null)`, `clientStopAutoAttack()` — and the `NextAction` drop for an IDLE/ACTIVE action (none is ever queued with those). `clientStopAutoAttack` for a player only re-adds the attack-stance task when the AI is auto-attacking, which the port's stance timer already covers (as `start_follow_intent` / `start_pickup_intent` note).
   The port had no single helper for this; several sites dropped the `Intent` component and some called `stop_movement`. New `combat::intent::set_player_idle_intention`: `stop_follow`, drop `Intent` (which carries a cast's target, so this is also `setCastTarget(null)`), drop a `QueuedAction::Move` (`_nextIntention`; a `QueuedAction::Skill` is `_queuedSkill`, which `changeIntention` does not touch), `stop_movement`. The talk stop of a moving player now calls it.
   The same gap, fixed at the other player sites Java routes through `setIntention(ACTIVE)` / `IDLE` that already had a port counterpart:
   - `combat::target` item click within reach (`setIntention(IDLE)`): had no `stopFollow` and kept a held-back move.
   - `combat::intent::chase_goes_idle` (`moveToLocation`'s IDLE): its own copy replaced by the helper.
   - `combat::attack::refuses_swing` (`doAutoAttack`: target outside the surrounding regions / dead target for a player / target in a peace zone) and the line-of-sight refusal: a player only lost its `Intent`; now goes IDLE (walk and follow stop). A summon attacker (`acting_player` is its owner) keeps the old order-only drop.
   - `combat::ranged::report_refusal` out of arrows (`checkAndEquipAmmunition` fail): same.
   - `combat::damage` duel defeat (`PlayerStatus`: `attacker.getAI().setIntention(ACTIVE)`): stopped the walk only when an `Intent` was dropped, from the CreatureAI early-return reading; now always IDLE.
   - `combat::duel::stop_fighting` (`Duel.stopFighting`): each duellist only lost its `Intent`; now IDLE.
   Tests `talking_while_moving_goes_idle`, `talking_while_standing_keeps_the_queue`, `a_swing_refused_for_the_region_stops_the_walk`.

## Left

- `CreatureAI.onActionArrivedBlocked` (`handle_cannot_move_anymore`): Java sets ACTIVE for MOVE_TO **or** CAST; for a player that IDLE's `clientStopMoving(null)` stops the walk at the *server* position, so the following `clientStopMoving(location)` finds nothing moving and the client's reported stop point is never applied. The port clears only a CAST intent and lands a plain walk on the client's point. Not changed: it moves where a blocked player ends up and wants its own comparison.
- `CreatureAI.checkTargetLost` / `checkTargetLostOrDead` (thinkAttack / thinkCast / thinkInteract / thinkPickUp, and the moving-player `canMoveToTarget` / `canSeeTarget` legs of `checkTargetLost`), `onActionForgetObject`, `onActionArrived` (MOVE_TO → ACTIVE, which for a player also drops a follow and a held-back move), `Creature.teleToLocation` and `Creature.doCast`'s failed cast for a player: each port counterpart drops its intent in its own way; not checked one by one against the helper here. Candidates for `set_player_idle_intention`.
- `doAutoAttack`'s non-attack weapon (fishing rod, flags): Java sends the message and `ActionFailed` and keeps the ATTACK intention; the port drops the `Intent` (so the loop does not re-send the message every think). A divergence outside this line.
- `doAutoAttack`'s LOS refusal for an NPC attacker: Java's `setIntention(ACTIVE)` puts the NPC AI back to its scan (`set_active_intention`, as `refuses_swing` does); the port's LOS path does nothing for an NPC.
