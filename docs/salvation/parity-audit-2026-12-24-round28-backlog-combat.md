# Parity audit 28: backlog, combat/AI

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Read: `ai/AttackableAI.java` (`changeIntention`, `thinkActive`'s return home, `thinkAttack`'s AggroDistanceCheck leash and attack timeout, `onActionThink`, `onActionAttacked`, `onActionAggression`), `model/actor/Attackable.java` (`returnHome`, `canReturnToSpawnPoint`), `model/actor/Creature.java` (`moveToLocation`), `network/clientpackets/{AttackRequest,Action}.java`, `model/actor/instance/Pet.java` (`getActiveWeaponInstance`/`getActiveWeaponItem`), `model/stats/IStatFunction.java` (`calcWeaponBaseValue`), the `P/MAttack`, `P/MAttackSpeed`, `PCriticalRate`, `PRange` and `RandomDamage` finalizers, `model/item/ItemTemplate.java` (`getStats`), and the pet weapons in `stats/items` (e.g. 3903 Mithril Canine).

Port = `crates/gameserver/src/` (paths below are relative to it): `game_loop/combat/{intent,target,attack}.rs`, `game_loop/npc/ai/{mod,movement,think}.rs`, `game_loop/servitor/stats.rs`, `game_loop/skills/{conditions,instant}.rs`, `game_loop/skills/effects/traits.rs`, `game_loop/items/item_skills.rs`, `game_loop/tasks.rs`, `scheduler.rs`, `model/npc.rs`.

Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; **C** compared and matches; "Left:" with the reason otherwise.

Built with `cargo check` and clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round28_backlog_combat_tests.rs`.

## Entries

1. **M** A pet's weapon is still read through the `Inventory` for its weapon stats (`calcWeaponBaseValue`), blow crit, dragon weapon, on-crit procs and weapon conditions (Java's `Pet.getActiveWeaponInstance`) — round27-backlog-npc-combat §Left.
   **F** Every consumer now asks `combat::attack::active_weapon_id` (made `pub(crate)`), which is `getActiveWeaponItem()`: a pet's own `PET_EQUIP` weapon from the owner's `PetInventory`.
   - `calcWeaponBaseValue`'s pet branch: `baseVal + (weapon != null ? weapon.getStats(stat, baseVal) : 0)`, `baseVal` being the pet level's P./M.Atk or the template base. `servitor/stats.rs` `add_pet_weapon_bases` adds the weapon to the substituted template's bases for P.Atk, M.Atk, P.Atk speed, M.Atk speed, critical rate, attack range and random damage (the seven finalizers that call it), before the shared NPC finalizer runs.
   - **J, fixed:** `ItemTemplate.getStats(stat, baseVal)` returns `baseVal` for a stat the weapon does not carry, so Java adds the base a second time. Every pet weapon on this dist lacks `mAtkSpd`, so in Java a pet's casting speed doubles while it wears one. The port adds nothing for a missing stat.
   - `calcBlowSuccess`'s `weaponCritical` (`skills/instant.rs`), `calculatePvpPveBonus`'s dragon weapon (`skills/effects/traits.rs`), `onHitTarget`'s `ON_CRITICAL_SKILL` procs (`items/item_skills.rs` `apply_conditional_skills`, which also serves `ON_MAGIC_SKILL`), and the weapon-type skill conditions (`skills/conditions.rs` `weapon_mask`; `passive_equipment_gate` keeps its inventory-only form for the pre-world player load).
   - Player-only reads (`RequestMagicSkillUse`'s weapon-skills gate, `ChangeWeapon`) are unchanged: a pet never reaches them.
   Test `a_pet_weapon_adds_to_the_pet_bases`.

2. **M** Follow Java (user decision 2026-12-24): the AttackableAI leash walks the mob home (MOVE_TO the spawn) instead of teleporting it — round23-backlog-npc-ai §10.
   **F** `npc/ai/movement.rs` `leash_send_home` is now Java's block: HP/MP restored when `AggroDistanceCheckRestoreLife` is on (once, when the leash fires), `abortAttack()`, `clearAggroList()` + `getAttackByList().clear()` (one structure here), `setIntention(MOVE_TO, spawn)`. The escort does the same to the leader's spawn. What follows is the existing MOVE_TO machinery, checked against Java:
   - No `setWalking`: the leash keeps the gait (a fighting mob runs home). The old teleport set walking and ACTIVE.
   - On the way, the 1 s think does nothing (`onActionThink` has no MOVE_TO case), so no aggro scan and no chase. A hit sets ATTACK (`onActionAttacked`), and so does an aggression (`onActionAggression`), as for any intention; if the mob is still past the leash, the next `thinkAttack` sends it home again.
   - On arrival `onEvtArrived` sets ACTIVE and thinks (`visibility.rs` arrival branch); `changeIntention(ACTIVE)` then follows Java's IDLE rule.
   - `isReturningToSpawnPoint` does not exist at this revision (`thinkActive` has it commented out, "sometimes it stops movement"); `returnHome` is only `clearAggroList` + MOVE_TO, which the drift-home branch already does (round 23 §19).
   - The AI-less `teleToLocation` branch is not reachable in the port (every spawned monster has its AI). The attack-timeout `teleToLocation(spawn)` stays: it is Java's.
   - A player holding the mob keeps it selected (no `decayMe`), and viewers see a `MoveToLocation`.
   Tests: `mob_leash_tests.rs` rewritten for the walk (`a_mob_dragged_past_the_leash_walks_home_at_full_hp`, the raid, restore-life-off and escort tests, and `a_leashed_mob_stays_selected_while_it_walks_home`, which replaces the teleport's selection-ring test); new `a_leashed_mob_walks_to_its_spawn_and_arrives_active`, `a_hit_on_the_way_home_turns_the_mob_back`.

3. **M** A routed plain chase (ground item, door) tests "in range" every tick; Java only at its think moments — round27-backlog-npc-combat §Left.
   **F** `combat/intent.rs` `maybe_move_to_pawn`: for a non-followable pawn the `waits_on_route` gate (a routed `Movement` on this chase, no pending `RouteRevalidate`) now runs before the in-range test, so between the 2 s revalidate and the route's end the think does not look at the range at all; the gate's old call site below is gone. Test `a_routed_pick_up_chase_does_not_stop_in_reach_mid_route`.

4. **M** An off-geodata NPC move under 1 unit returns; Java walks the tiny leg and arrives next tick — round27-backlog-npc-combat §Left.
   **F**, but Java does not walk the leg: `moveToLocation`'s first gate, `if ((offset > 0) || (distance < 1))` … `if ((distance < 1) || ((distance - offset) <= 0)) { getAI().notifyAction(ARRIVED); return; }`, runs before the geodata block, so a plain move of under one unit (2D) arrives at once, on or off the geodata, with no `MoveData` (the later `distance < 1` → IDLE is only for a move the geodata clamp shortened). A flying vertical-only move measures its dz and is exempt.
   `npc_geo_move` now has that gate for a plain move (a chase's offset half lives in `pawn_destination`) and calls the new `npc/ai/mod.rs` `on_npc_arrived_in_place`: `revalidateZone(true)`, MOVE_TO → ACTIVE, the think, and `ON_NPC_MOVE_FINISHED`. Java's `_thinking` flag is now `NpcAi::thinking` (set around `think`), so a sub-unit move made inside the NPC's own think does not think again, as in Java; nothing else reads the flag. The event is delivered after the call (new `ScheduledTask::NpcMoveFinished`, due the same tick), as Java's dispatcher does, so a script answering it with another move cannot recurse.
   Round 27's `an_npc_move_with_nothing_to_walk_goes_idle` keeps its assertions (the arrival think finds no one to hate and sets ACTIVE); its comment is updated. New test `an_npc_move_under_one_unit_arrives_at_once`.

5. **M** Follow Java (user decision 2026-12-24): AttackRequest on an unselected target only selects it (`target.onAction`); the second request attacks — round10-combat-packets §2.8.
   **F** `combat/intent.rs` `handle_attack_request`: after `onActionRequest`, `if (player.getTarget() != target) target.onAction(player)` and return; the forced attack runs only on the selected target. `target.onAction` is the new `combat/target.rs` `on_action` (the body of `handle_action` from the click handlers on, split out unchanged), called as an interact click: an NPC, player, door or static object is selected, a ground item starts the walk to pick it up (`ItemAction`), a trap or decoy is selected, a terrain object or effect point answers `ActionFailed`, and the confused/locked-target refusals apply. A ground item held through `ItemTargetRef` counts as the target.
   The attacker's dead/blocked/attack-muted refusals now come after the select (Java reaches them inside `onForcedAttack`), so a dead player's request still selects, as a click does.
   Tests updated: `ctrl_click_opcode_0x01_selects_then_attacks` (was `…_switches_target_and_attacks`), `shift_attack_request_chases_because_java_discards_the_flag`, `forced_attack_on_folk_follows_alt_attackable_npcs`, `forced_attack_never_reaches_an_artefact` (combat_tests/attack.rs); `a_seated_player_cannot_cast_attack_or_move_once_the_animation_lapses`, `an_attack_click_during_a_cast_is_refused_not_kept`, `a_low_level_player_cannot_attack_a_cursed_weapon_wielder` (movement_tests.rs); `an_olympiad_spectator_cannot_attack` (round23_backlog_other_a_tests.rs) select the target first; `force_attack_mid_cast_switches_target_but_does_not_swing_after_cast` (skills_tests/targeting.rs) keeps its assertions, comment updated. New tests `an_attack_request_selects_first_and_attacks_second`, `an_attack_request_on_a_ground_item_walks_to_pick_it_up`.

## Behaviour changes other tests may see

- A leashed mob is not on its spawn point after the leash think; it holds MOVE_TO, keeps running, and a player's selection of it stays.
- A forced attack (`AttackRequest`) on anything not already selected selects it and starts nothing.
- A plain NPC move to a point under one unit away arrives at once: MOVE_TO becomes ACTIVE, the NPC thinks (unless the move came from its own think), and `ON_NPC_MOVE_FINISHED` fires on the next task drain. Before, inside the geodata block it went IDLE/stopped and off it nothing happened.
- A pet wearing a weapon has higher P./M.Atk, attack speed, critical rate, range and random damage, and its weapon drives blow crit, dragon defence, on-crit procs and weapon-type skill conditions.

## Left

- New: a chase whose target is already inside the offset (`pawn_destination` → `None`) does nothing in the port; Java's same gate sends `ARRIVED` (the think at once). Reached only when the think chases a target already in reach, which the range gate ahead of it normally prevents.
- New: `on_npc_arrived_in_place` does not run `CreatureAI.onActionArrived`'s `moveToNextRoutePoint`/`clientStoppedMoving` or `WalkingManager.onArrived`: a sub-unit move by a walker or by an NPC already on a leg leaves the leg running, as Java's early return does, but the walker-node bookkeeping is not repeated.
- New (possible J, not changed): `calcWeaponBaseValue` adds a pet weapon's P.Atk speed, critical rate, range and random damage on top of the template's (Mithril Canine: P.Atk speed +277 on the pet's own), where a player's weapon replaces the base. Ported as written; only the missing-stat doubling was treated as a bug.
