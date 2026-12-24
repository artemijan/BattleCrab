# Parity audit 26: backlog, movement

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Read: `model/actor/Creature.java` (`moveToLocation`, `moveToNextRoutePoint`, `updatePosition`, `broadcastMoveToLocation`, `doCast`, `setTarget`), `ai/{AbstractAI,CreatureAI,AttackableAI}.java` (`moveToPawn`, `moveTo`, `notifyAction`, `onActionArrivedRevalidate`, `startFollow`, `setTarget`, the `doCast` call sites), `model/WorldRegion.java` (`areNeighborsActive`), `taskmanagers/GameTimeTaskManager.java`.
Port = `crates/gameserver/src/` (paths below are relative to it): `game_loop/npc/ai/{movement,mod}.rs`, `game_loop/combat/{intent,mod}.rs`, `game_loop/space/{position,visibility}.rs`, `game_loop/npc/cast.rs`, `model/{movement,npc}.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; **C** compared and matches; "Left:" with the reason otherwise.

Built with `cargo check` and clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round26_backlog_movement_tests.rs`.

## Entries

1. **M** `moveToLocation` skips the geodata block for a `FriendlyNpc` and moves off geodata when the mover's region has no active neighbours; the port always clamps and pathfinds — round25-backlog-npc-ai §Left.
   **F** `npc_geo_move` enters the geodata block only when the NPC's region has active neighbours (`GridsAlwaysOn`, or `region_active`, the port's `areNeighborsActive`), and skips the clamp and the search for a `FriendlyNpc` template (`!(this instanceof FriendlyNpc)`). Tests `an_npc_in_an_inactive_region_moves_off_the_geodata`, `a_friendly_npc_moves_off_the_geodata`.
2. **M** The player attack chase's direct move is clamped by `getValidLocation` in Java; `chase_pawn` sets the pawn destination unclamped — round25-backlog-npc-ai §Left.
   **F** `chase_pawn` now runs the player half of the geodata block (`chase_geodata`). The attack chase (`directMove`) is clamped (x, y; the player keeps z) and never searches. Then "Verify destination" (under 3000, not a fall) takes `getValidLocation`'s x, y and z. A leg the clamps leave under 1 unit sets the intention to IDLE (Intent and follow dropped, walk stopped, `ActionFailed`), as `moveToLocation` does for a player. Flying, swimming and in-vehicle chases skip the block. `stop_at_obstacles` still runs on top, as Java's `updatePosition` head does. Test `the_player_attack_chase_is_clamped`.
3. **M** `ARRIVED_REVALIDATE` is armed only by the player chase leg; Java arms it for every move longer than 3 s (player clicks, NPC moves) — round25-backlog-other §Left.
   **F** `combat::arm_arrived_revalidate` (`ticksToMove > 30` → the task 20 ticks later) is called from every leg start: the player chase (`begin_chase_move`), `start_move` (player clicks and every routed start, player or NPC), `begin_npc_move` (every direct NPC move, on `(int)(10·distance/speed)`, 3D for a floating mover), and each route point (`movement_tick`'s route advance, `moveToNextRoutePoint`). When it fires, an NPC still moving thinks (`on_npc_arrived_revalidate`: `isMoving()` → `onActionThink`, with its region gate). A player still only marks a running follow (the port's player thinks every tick otherwise, and PlayerAI's think does nothing for MOVE_TO). Test `every_long_leg_arms_the_revalidate`.
4. **M** `Creature.doCast` refuses a moving attackable; not checked whether NPC script casts do the same — round25-backlog-bosses §Left.
   **C** Every NPC cast reaches `npc::cast::start_cast` (the AI ladder through `cast_at`, scripts through `cast_skill`/`cast_checked`/`QuestCtx::npc_cast`/`npc_do_cast`, and the direct callers: traps, decoys, effect points, Frintezza's Scarlet, the mob behaviours, Four Sepulchers). `start_cast` opens with the `isAttackable() && isMoving()` refusal. No other code puts an NPC in the `Casting` slot (`begin_cast` is reached only from `start_cast` and the player's `start_casting`). The one difference is the return value: `cast_checked` reports `true` for a refused cast, where Java's `doCast` is void; no caller reads it to mean "landed".
5. **M** The player's non-attack chases (cast, follow, pick-up, talk) never pathfind (`chase_pawn` sets `geo_path: None`), so Java's search and its 2 s geodata re-aim timeout never apply; the attack chase is Java's `directMove` and matches — chase re-aim check 2026-12-24, round23-backlog-npc-ai §36, round25-backlog-npc-ai §9.
   **F** A non-attack chase is clamped (unless over 3000 away or a fall) and asks the path worker (`playable: true`) when the clamp cut more than 30 units off and control is not blocked, the same way the click and the NPC moves request paths. While the search is in flight, a chase toward the same pawn at the same offset sends no second request (the player thinks every tick; Java's search is synchronous). `MoveToPawnState` is written before the move, as `moveToPawn` sets its AI data first, and a click (`intention_move_to`, Java `moveTo`) zeroes its offset. So `handle_path_result` tells a chase's reply from a click's by a non-zero offset (`take_chase_path_reply`):
   - with a route, the route move starts on `MoveToLocation` and the offset goes to 0 (`_clientMovingToPawnOffset = 0`), which is what holds a changed-offset re-aim back 2 s on a route;
   - with none, the chase goes straight through "Verify destination" and announces `MoveToPawn` with its offset.
   The re-aim onto the route's own cell is refused with `ActionFailed` and leaves the route otherwise (`isOnGeodataPath` / `geoPathGtx`). Tests `a_pick_up_chase_searches_and_goes_straight_without_a_path`, `a_routed_chase_zeroes_the_pawn_offset`.
6. **M** Movement: NPCs and summons hold no `_target`, so `pawn_target` stands in for it in the arrival sync and the collision term; a plain `moveTo` during ATTACK clears it, and the port then announces `MoveToLocation` where Java sends `MoveToPawn` (offset 0) and takes the NPC's own radius instead of the target's — round8-creature §8.9, round25-backlog-other §3.
   **F** `NpcAi.pawn_target` is gone; `NpcAi.target` (round 25's `AbstractAI._target`, which `AttackableAI.setTarget` mirrors onto the actor) takes its place. The NPC chase (`moveToPawn`) sets it to the pawn and the offset (floored at 10, as `moveToPawn` does); `moveTo` zeroes only the offset and keeps the target. Readers moved:
   - `broadcast_move_to_location` (arrival sync and resend): ATTACK or FOLLOW with a target → `MoveToPawn` at `pawn_offset` (0 after a `moveTo`) unless on a route;
   - a `moveTo`'s own announcement (`begin_npc_move`) now goes through that same `broadcastMoveToLocation`, so an NPC walking in ATTACK sends `MoveToPawn` at offset 0;
   - `updatePosition`'s collision term: the target's radius in ATTACK;
   - the once-a-second resend: `isAttackable() && target != null`, whatever the move;
   - the no-path straight move (`npc_no_path_move`): a chase is told by a non-zero offset.
   Test `a_move_to_in_attack_announces_move_to_pawn_at_offset_zero`.

## Behaviour changes other tests may see

- An NPC with no player in its 3×3 regions (and `GridsAlwaysOn` off) moves without clamp or search; a `FriendlyNpc` always does.
- A player attack chase is clamped short of walls; a point-blank blocked one drops the attack intention.
- Player cast, follow, pick-up and talk chases ask the path worker when a wall cuts the line; the move then starts on the reply.
- Every NPC and player leg over 3 s schedules an `ArrivedRevalidate` task; a moving NPC thinks once more 2 s in (this can consume forced rolls in tests).
- An attackable keeps resending its move once a second while it has an AI target, not only while chasing; an NPC `moveTo` during ATTACK announces `MoveToPawn` (offset 0).
- The NPC chase offset is floored at 10.

## Left

- New: a player chase walking a route re-aims every second once the 2 s window is over (the port's player think runs every tick, Java's on events), and a re-aim onto the route's own cell answers `ActionFailed` each time. Java sends the same packet, only at its rarer think moments.
- New: `AttackableAI` also points the actor's target at its heal and buff targets (`setTarget(healTarget)`, `setTarget(buffTarget)`); the port's cast ladder does not write `NpcAi.target`, so the move broadcast and the resend keep the old target during such a cast.
- New: Java's NPC `moveToLocation` ends in `setIntention(IDLE)` when the geodata block leaves nothing to walk; the port's NPC move just returns.
- New: the NPC half has no `isOnGeodataPath` same-cell check (Java refuses a re-path to the cell its route already heads for and otherwise leaves the route).
