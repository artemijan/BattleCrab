# Parity audit 2026-12-24, round 30 backlog: arrival/UserInfo tail

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `taskmanagers/MovementTaskManager.java`, `ai/AbstractAI.java` (`notifyAction`'s ARRIVED case, `clientStopMoving`, `clientStoppedMoving`), `ai/CreatureAI.java` (`onActionArrived`), `ai/SummonAI.java`, `ai/PlayerAI.java` (neither overrides `onActionArrived`), `model/actor/Creature.java` (`removeSkill`, `broadcastModifiedStats`), `model/actor/holders/creature/EffectList.java` (`updateEffectList`), `model/actor/Player.java` (`refreshOverloaded`, `refreshExpertisePenalty`, `removeSkill`, `updateUserInfo`), `model/script/Quest.java` (`giveItems` with an `AttributeType`), `model/item/instance/Item.java` (`setAttribute`), `network/clientpackets/RequestExEnchantItemAttribute.java`, `RequestExRemoveItemAttribute.java`, `attributechange/RequestChangeAttributeItem.java`, `dist/game/data/scripts/handlers/chat/commands/admin/AdminSkill.java`, `dist/game/data/stats/skills/06200-06299.xml` (6209).

Port files (under `crates/gameserver/src/`): `game_loop/npc/ai/mod.rs`, `game_loop/space/visibility.rs`, `game_loop/skills/expertise.rs`, `game_loop/stats/weight.rs`; read: `game_loop/items/attributes.rs`, `game_loop/admin/skills.rs`, `game_loop/skills/mod.rs`, `game_loop/character/player_info.rs`, `model/movement.rs`.

Tests: `game_loop/tests/round30_backlog_tail_tests.rs`. Built with `cargo check` / clippy; the tests were not run (the main agent runs the suite after the merge).

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** The ordinary movement-tick NPC arrival has no `clientStoppedMoving` (Java broadcasts StopMove at the end of a direct chase leg) and still runs for a casting NPC (Java skips `onActionArrived` while casting) — round29-backlog-leftovers §Left.
   **F** `MovementTaskManager` runs `updatePosition()` and, on arrival, `notifyAction(ARRIVED)`, the same `CreatureAI.onActionArrived` the in-place arrival reaches. Round 29's `on_npc_arrived_in_place` body is now `npc/ai/mod.rs` `on_npc_action_arrived`, shared by both:
   - not while casting (the whole arrival is skipped: zone revalidate, MOVE_TO → ACTIVE, the event, the think);
   - `revalidateZone(true)`;
   - `moveToNextRoutePoint` (for a movement-tick arrival the tick has already stepped the route and dropped the move, so it finds nothing);
   - `clientStoppedMoving`: a `moveToPawn` offset still set is zeroed and `StopMove` broadcast, after `updatePosition`'s arrival `MoveToLocation` / `MoveToPawn`;
   - MOVE_TO → ACTIVE and the think (region-gated, not from inside the NPC's own think).
   It returns whether the arrival ran to its end. The movement tick (`visibility::movement_tick`) calls it for every NPC/summon arrival and then sends `ON_NPC_MOVE_FINISHED` right away, as before. The in-place arrival queues it. The old `on_npc_arrived` (the think only) is folded in. Players keep their own arrival hooks (couple action, sit, keyboard flag), unchanged.
   **J, fixed:** Java's casting gate also stops `moveToNextRoutePoint` for a mover casting at a route point, so it would stand there with its `_move` still set and never arrive. The port's movement tick still walks it on along its route. Comment in `movement_tick`'s route-advance loop.
   Tests `a_chase_leg_ending_on_the_movement_tick_sends_stop_move`, `a_casting_npc_ignores_its_movement_tick_arrival`.

2. **M** Not compared for masked UserInfo: the quest attribute item path (`items/attributes.rs`), admin `removeSkill` outside the passive pump, and the self-only UserInfo of the expertise and weight refreshes — round29-backlog-userinfo §Left.
   - **Quest attribute item — C.** `Quest.giveItems(player, id, count, AttributeType, value)` runs `recalculateStats(true)` only `if (item.isEquipped())` on an item `addItem` has just added. No Salvation script calls this overload (`git grep` over `dist/game/data/scripts`), and the port has no such quest API, so there is nothing to port. The attribute services in `items/attributes.rs` match their Java tails. Neither `Item.setAttribute` nor `clearAttribute` recalculates. `RequestExEnchantItemAttribute` ends in `updateUserInfo()` (a full self-only `UserInfo`) then the `InventoryUpdate`. `RequestExRemoveItemAttribute` sends `updateUserInfo()` then the `InventoryUpdate`. `RequestChangeAttributeItem` sends the `InventoryUpdate` then `broadcastUserInfo()`. The port's `refresh` (`send_user_info`) and `handle_change_attribute_item` (`broadcast_user_info`) send the same packets in the same order.
   - **Admin `removeSkill` — C.** `//remove_skill` → `Player.removeSkill(skill)` → `Creature.removeSkill(id, true)`: `stopSkillEffects(REMOVED)` (→ `updateEffectList` → `recalculateStats(true)`), then its own `recalculateStats(true)`. That is two `broadcastModifiedStats`, the second empty unless a passive keyed on the skill flips. The port's `skills::remove_player_skill` is `handle_buff_expire` (masked since round 27) plus `refresh_world_gated_passives` (masked since round 29). `//remove_all_skills` ends in Java's `broadcastUserInfo()` (full) and the port's `broadcast_user_info`. `//get_skills` and `//reset_skills` send no UserInfo of their own in either. No admin path sends a stray full `UserInfo`.
   - **Expertise refresh — F.** `refreshExpertisePenalty` changes the penalty through `addSkill` / `removeSkill` (→ `recalculateStats(true)` → `broadcastModifiedStats`: the masked `UserInfo` and `CharInfo`), then sends `sendSkillList()` and `EtcStatusUpdate`, with no full `UserInfo`. `skills::expertise::refresh_expertise_penalty` sent the skill list, `EtcStatusUpdate` and a full self-only `UserInfo`. It now snapshots before the penalty swap and sends `broadcast_modified_stats` (the inner `refreshExpertisePenalty` finds the penalty just stored and does nothing), then the skill list and `EtcStatusUpdate`. Java recalculates once per penalty skill. The port swaps both in one recompute, so a weapon and armor change at once send one mask with both blocks, not two.
   - **Weight refresh — F.** `refreshOverloaded(true)`: the 4270 `addSkill` / `removeSkill` (→ masked `UserInfo` + `CharInfo`), then `EtcStatusUpdate` and `broadcastUserInfo()`, which sends the full `UserInfo` and `CharInfo` to onlookers. `stats::weight::refresh_weight_penalty` sent `EtcStatusUpdate` and a full self-only `UserInfo`. It now snapshots before the swap and sends `broadcast_modified_stats`, then `EtcStatusUpdate`, then `broadcast_user_info`.
   Tests `a_grade_penalty_sends_the_masked_user_info`, `a_weight_band_sends_the_masked_then_the_full_user_info`.

## Behaviour changes other tests may see

- A direct NPC chase leg (one announced with `MoveToPawn`, offset set) that ends on the movement tick now broadcasts `StopMove` after the arrival `MoveToLocation` / `MoveToPawn`.
- An NPC or summon casting when its leg ends ignores the arrival: no zone revalidate, its MOVE_TO is kept, no think and no `ON_NPC_MOVE_FINISHED`.
- A grade-penalty change sends a masked `UserInfo` (before the skill list) and schedules `CharInfo` (`char_info_pending`), where it sent a full self-only `UserInfo` after `EtcStatusUpdate`.
- A weight-band change sends a masked `UserInfo`, `EtcStatusUpdate`, then the full `UserInfo`, and schedules `CharInfo`. Before, it sent `EtcStatusUpdate` and one full self-only `UserInfo`.

## Left

- New: players get no `clientStoppedMoving` either. `PlayerAI` / `PlayableAI` keep `CreatureAI.onActionArrived`, so a player's `moveToPawn` leg (attack, cast or pick-up chase, announced with `MoveToPawn` by `combat::intent`) ends in `StopMove` in Java. The port's player arrival sends none, and the port keeps no player-side pawn offset. Not changed (outside this slice: player arrival).
- New: Java's `clientStopMoving` (the AI stop) zeroes `_clientMovingToPawnOffset`; the port's `position::stop_movement` leaves `NpcAi.pawn_offset` set. No StopMove comes of it today: every NPC move that can arrive later sets the offset afresh (`npc_geo_move`, routed chases), and the re-path rebroadcast keeps it on purpose.
- New: Java's `Player.load` runs `refreshOverloaded(false)` / `refreshExpertisePenalty()` before the player is online (`broadcastModifiedStats` returns on `!isOnline()`, and `broadcast` is false), so a login sends none of these packets. The port runs both refreshes from `EnterWorld` once the player is registered (`client/lobby.rs`), so a login with a penalty sends them. Not compared further.
