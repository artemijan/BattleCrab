# Parity audit 29: backlog, AI/quest leftovers

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Read: `model/actor/Creature.java` (`moveToLocation`'s offset/`distance < 1` gate, `moveToNextRoutePoint`), `ai/AbstractAI.java` (`notifyAction`'s ARRIVED case, `moveToPawn`, `moveTo`, `clientStoppedMoving`), `ai/CreatureAI.java` (`onActionArrived`), `managers/WalkingManager.java` (`onArrived`), `model/script/Quest.java` (`addKillId`), `quests/Q00493_KickingOutUnwelcomeGuests/Q00493_KickingOutUnwelcomeGuests.java`.

Port = `crates/gameserver/src/` (paths below are relative to it): `game_loop/npc/ai/{mod,movement}.rs`, `game_loop/space/visibility.rs`, `model/movement.rs`, `game_loop/npc/walkers.rs` (read), `game_loop/quests/dispatch.rs` (read), `scripts/quests/seal_of_shilen_missions.rs`.

Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; **C** compared and matches; "Left:" with the reason otherwise.

Built with `cargo check` and clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round29_backlog_leftovers_tests.rs`.

## Entries

1. **M** A chase whose target is already inside the offset does nothing; Java sends ARRIVED at once — round28-backlog-combat §Left.
   **F** `npc/ai/movement.rs` `chase`: when `pawn_destination` gives `None`, the new `chase_arrived_in_place` runs Java's sequence. `moveToPawn` stores `_target` and the offset (`NpcAi.target`, `pawn_offset`); `moveToLocation`'s gate (movement disabled, speed ≤ 0) returns before anything else; then `notifyAction(ARRIVED)` (the in-place arrival of entry 2, which now also cancels a leg under way and sends `StopMove` through `clientStoppedMoving`); then `moveToPawn`'s tail still announces the move: `broadcastMoveToLocation()` with the offset zeroed when the NPC is still on a geodata route (its route went on in `moveToNextRoutePoint`), `MoveToPawn` otherwise. The `MoveToPawn` broadcast is now the shared `broadcast_move_to_pawn` (moved out of `begin_npc_move`). `chase` is `pub(crate)` for the test.
   Test `a_chase_already_in_reach_arrives_at_once`.

2. **M** A sub-unit NPC arrival skips `moveToNextRoutePoint` / `clientStoppedMoving` / the walker-node bookkeeping — round28-backlog-combat §Left.
   **F** `npc/ai/mod.rs` `on_npc_arrived_in_place` is now `CreatureAI.onActionArrived` in full:
   - `notifyAction`'s ARRIVED case does nothing while the NPC casts (before: only the think was skipped; the zone revalidate, MOVE_TO → ACTIVE and the event ran).
   - `moveToNextRoutePoint` (new `move_to_next_route_point`): a move on a geodata route with a point left goes on to that point from where the NPC stands (`model::movement::advance_route`, now `pub(crate)`) and is announced (`visibility::announce_route_point`, split out of the movement tick's route-advance loop unchanged); nothing else of the arrival runs, as Java returns. Any other move under way (a plain leg, or a route the NPC can no longer walk) is dropped server-side, without a `StopMove` (`_move = null`). Before, the leg ran on. The round 28 audit's "leaves the leg running, as Java's early return does" was wrong: the early return in `moveToLocation` keeps the old `_move`, but `onActionArrived` then cancels it.
   - `clientStoppedMoving` (new `client_stopped_moving`): a `moveToPawn` offset still set is zeroed and `StopMove` broadcast.
   - `WalkingManager.onArrived`: the port's walker sweep (`walkers::walker_tick`, every tick) already is that code, keyed on a travelling walker with no `Movement` left. With the leg now cancelled, an in-place arrival of a walker on its way reaches it on the next tick: the node-arrived event, the 10-unit node check (or the 10 s walk check), the delay and the chat. **J, fixed:** Java's `onArrived` also runs for a walker waiting out a node's delay (an in-place arrival then) and calls `calculateNextNode` a second time, skipping a node; the sweep only ends a leg the walker is on. Comment in `on_npc_arrived_in_place`.
   Tests `a_sub_unit_move_drops_a_plain_leg_under_way`, `a_sub_unit_move_on_a_route_goes_on_to_the_next_point`.

3. **M** Q493 sends the NPC log list on every kill that does not finish the step; Java's `actionForEachPlayer` sends nothing itself (check `Quest.notifyKill`) — round28-backlog-misc §Left.
   **F** `Quest.addKillId`'s listener runs `onKill`, then `if (!getNpcLogList(player).isEmpty()) sendNpcLogList(player)` for the killer only; the port's `quests::dispatch::notify_kill` already has that tail. Q493's `on_kill` (`scripts/quests/seal_of_shilen_missions.rs`) no longer sends the list per party member, so the killer gets one list per kill (it had two) and a party mate none (it had one). The `setCond(2)` that finishes the step still sends its list through `QuestState.setCond`, as in Java.
   Test `q493_kill_sends_the_log_list_to_the_killer_once`.

## Behaviour changes other tests may see

- A plain NPC move to a point under one unit away now cancels a leg still under way (it ran on before), and an NPC on a geodata route skips to its next route point instead of arriving.
- An in-place arrival of an NPC with a `moveToPawn` offset set broadcasts `StopMove`.
- An NPC casting ignores an in-place arrival entirely (its MOVE_TO is kept, no `ON_NPC_MOVE_FINISHED`).
- A chase of a target already in reach drops the NPC's leg, sends `StopMove` and `MoveToPawn`.
- Q493 kills send one `ExQuestNpcLogList` to the killer, none to party mates.

## Left

- New: the movement tick's ordinary arrival (`visibility::movement_tick`'s `arrived` loop) has no `clientStoppedMoving` either: Java's `onActionArrived` broadcasts `StopMove` at the end of every direct chase leg (offset still set), the port sends nothing. Not changed here (outside this slice; it would add a packet to every chase arrival).
- New: the ordinary arrival also runs the zone revalidate, MOVE_TO → ACTIVE and `ON_NPC_MOVE_FINISHED` for a casting NPC, where Java's `notifyAction` skips the whole `onActionArrived`.
