# Parity audit 27: backlog, NPC/combat

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`. Read: `model/actor/Creature.java` (`doAutoAttack`, `generateAttackTargetData`, `generateHit`, `onHitTimeNotDual`, `onHitTarget`, `getAttackType`, `stopTransformation`, `moveToLocation`, `isOnGeodataPath`, `broadcastMoveToLocation`), `model/actor/{Npc,Summon}.java` and `model/actor/instance/Pet.java` (`getActiveWeaponItem`/`getActiveWeaponInstance`), `model/actor/stat/{CreatureStat,NpcStat,PlayableStat}.java`, `model/stats/Formulas.java` (`calcAtkBreak`, `calcAtkSpdMultiplier`, `calcBlowSuccess`, `calcAutoAttackDamage`, `calculateReuseTime`, `calculatePvpPveBonus`), `model/stats/IStatFunction.java`, `model/stats/finalizers/AttributeFinalizer.java`, `ai/{AbstractAI,CreatureAI,PlayerAI,SummonAI,AttackableAI}.java` (`moveToPawn`, `moveTo`, `maybeMoveToPawn`, `setIntention`, `onIntentionIdle`, `changeIntention`, `onActionThink`, `onActionArrived`, `onActionArrivedRevalidate`, `thinkAttack`'s cast ladder).

Port = `crates/gameserver/src/` (paths below are relative to it): `game_loop/combat/{attack,ranged,intent}.rs`, `game_loop/admin/transforms.rs`, `game_loop/npc/cast.rs`, `game_loop/npc/ai/movement.rs`, `model/components/space.rs`.

Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** fixed in this round; **C** compared and matches; "Left:" with the reason otherwise.

Built with `cargo check` and clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round27_backlog_npc_combat_tests.rs`.

## Entries

1. **M** `combat::attack::active_weapon_id` still returns an NPC's template `rhand` (Java's `Npc.getActiveWeaponItem()` is null): NPC archers wait out a bow reload, and it feeds the arrow-behind-cover block, the cancel-by-hit bow branch, the polearm sweep weapon id and the soulshot grade — round26-backlog-skills §Left.
   **F** `active_weapon_id` is now Java's `getActiveWeaponItem()`: a player's right hand, a pet's own weapon (`Pet.getActiveWeaponInstance`: the `PET_EQUIP` right/both-hand item, read from the owner's `PetInventory`), and 0 (null) for an NPC or a servitor (`Npc`/`Summon` return null). Every Java consumer, checked one by one:
   - `doAutoAttack`'s `weaponItem != null` block (non-attack weapon, the ranged reload gate, arrows, MP): never entered by an NPC; an NPC archer's `BOW` attack type swings without a reload. Its case `BOW` still sets `_disableRangedAttackEndTime`, but only the `weaponItem != null` gate reads it, so the port arms no `RangedReload` for an NPC.
   - `getAttackType()`: the weapon's type, else the template's base type (or the transform's). `ranged::attack_type` now asks `active_weapon_id`, so a pet's weapon type counts; for an NPC it was already the template's (round 25).
   - `isTwoHanded` (`weaponItem != null && LR_HAND`): `wields_two_handed` reads the `Inventory` only — false for an NPC, as in Java. **C**.
   - `generateHit`'s `ssGrade` (`shotConsumed && weapon != null ? weapon.getItemGrade()`): 0 for an NPC and a servitor, the pet weapon's grade for a pet.
   - `calcAutoAttackDamage`'s `isRanged` (`weapon != null && isRanged()`): the swing's `ranged_weapon` is false for an NPC, so an NPC archer's hit uses the 77 weapon mod and the full crit mod, not 154 and 0.5.
   - `onHitTimeNotDual`'s arrow-behind-cover block (`weapon != null && isRanged()`): never for an NPC.
   - `onHitTarget`'s `ON_CRITICAL_SKILL` procs (`weapon != null`): `apply_conditional_skills` reads the `Inventory`, none for an NPC. **C**.
   - `calcAtkBreak`'s `ALT_GAME_CANCEL_BOW` branch (`target.getActiveWeaponItem()` a BOW): never for an NPC target.
   - Polearm sweep: Java's sweep does not read the weapon at all (`ATTACK_COUNT_MAX`, `PHYSICAL_POLEARM_TARGET_SINGLE`, `getPhysicalAttackRadius/Angle`); the radius and angle are `NpcStat`'s (40, template `<attack width>`) for an NPC and `PlayableStat`'s (the weapon's, else 40 and 0) for a playable. `sweep_radius_angle` now takes a pet's weapon too (the NPC-oid guard that kept a pet off the template `rhand` is gone).
   - `calcAtkSpdMultiplier` → `Stat.weaponBaseValue` → `calcWeaponBaseValue`: the template's base attack speed for an NPC (the weapon is read for a pet and a player only); the port's NPC stats never read `rhand`. **C**.
   - `CreatureStat.getAttackElement` (`getActiveWeaponInstance`), `AttributeFinalizer` (playables only), `ShotsBonusFinalizer` (players only): null for an NPC; the port's NPC elements are the template's. **C**.
   - `calcBlowSuccess`'s `weaponCritical`, `calculatePvpPveBonus`'s dragon weapon, the conditions (`ConditionUsingItemType` etc.), `SkillCaster`'s weapon reads: the port reads the `Inventory` for each, which is 0 for an NPC. **C** for NPCs; for a pet, see Left.
   - `Npc.doDie`'s `_killingBlowWeaponId` (`killer.getActiveWeaponItem()`): no script on this dist reads `getKillingBlowWeapon()`; not ported. **C**.
   Test `an_npc_archer_never_waits_out_a_reload`; the G20 test `an_npc_archer_waits_out_its_reload` (`ranged_tests.rs`), which asserted the old behaviour, is removed.

2. **M** Transformed summons: `stopTransformation`'s THINK waits for the summon AI's next tick (the summon AI has no out-of-band think) — round25-backlog-skills §Left.
   **F** `remove_transform_state`'s summon branch ends with `npc::ai::on_npc_attacked_think`, the out-of-band think entry the other summon AI events take (`on_npc_attack_ready`, `on_npc_arrived`, `on_npc_arrived_revalidate` all reach `think`, whose `ServitorOf` branch is the port's `SummonAI` think). Its region gate holds wherever the owner stands. Test `an_untransformed_summon_thinks_at_once`. See Left for the `attackable_ai` gate that `think` puts ahead of that branch.

3. **M** A player chase on a geodata route re-aims every second after the 2 s window (the player think runs every tick), so the ActionFailed on a same-cell re-aim is sent more often than in Java — round26-backlog-movement §Left.
   Java's `maybeMoveToPawn` sends a creature chase (attack, cast, talk to a live creature) through `startFollow`, and the follow task re-aims it (`moveToPawn`) every 500 ms, so a creature chase on a route does re-aim once a second after the 2 s window in Java too — the port's follow task path matches. **C** for those. A plain `moveToPawn` chase (a ground item, a door) has no follow task: Java re-aims it only when the player's AI thinks — the 2 s `ARRIVED_REVALIDATE` of a leg, the arrival at the route's end, and the other AI events.
   **F** `maybe_move_to_pawn`'s plain-chase branch skips the re-aim while the player walks the route its chase found (`waits_on_route`: a routed `Movement`, `MoveToPawnState` on the same pawn), unless an `ARRIVED_REVALIDATE` fired since the last think: `arrived_revalidate` marks a routed player (`RouteRevalidate`), and the next think re-aims once (an onto-the-same-cell re-aim answers `ActionFailed`, as in Java). Test `a_routed_pick_up_chase_re_aims_only_on_the_revalidate`.

4. **M** The NPC cast ladder does not point `NpcAi.target` at its heal/buff target (`AttackableAI.setTarget(healTarget/buffTarget)`) — round26-backlog-movement §Left.
   **F** `npc::cast::cast_at` takes a `Rung`: the heal and buff rungs (`Rung::Support`) set `NpcAi.target` to the selected creature once `checkSkillTarget` passes, ahead of the cast, and skip `allowsParameterizedCast`; every other rung (`Rung::Offensive`) runs `allowsParameterizedCast` and leaves the target. The next `thinkAttack` points it back at the most hated, as Java's does. Test `the_heal_rung_points_the_ai_target_at_the_healed`.

5. **M** When the geodata block leaves an NPC nothing to walk, Java sets IDLE; the port returns; the NPC move has no `isOnGeodataPath` same-cell check — round26-backlog-movement §Left.
   **F** `npc_geo_move`:
   - `isOnGeodataPath(currentMove)` (inside `PATHFINDING > 0 && !FriendlyNpc`, for a mover whose region has active neighbours, not flying or swimming): a destination in the cell the running route heads for (`gtx`/`gty`) is refused and the route walks on; any other leaves the route (`geo_path = None`) before the new move. The refused re-path still runs `moveToPawn`'s/`moveTo`'s tail: on a route, `broadcastMoveToLocation()` (its once-a-second throttle on `last_broadcast_tick`) and `_clientMovingToPawnOffset = 0`.
   - "No distance to go through" inside the geodata block (`PATHFINDING > 0 || isPlayable()`): `setIntention(IDLE)`. For an NPC that is the port's `give_up` (follow stopped, ACTIVE — Java's `AttackableAI.changeIntention` turns IDLE into ACTIVE while players are around, and the port has no detached-AI state) plus `onIntentionIdle`'s `clientStopMoving` (`stop_npc`); for an owned summon whose AI target is not its owner, `summon_idle` (`setFollowStatus(false)` + IDLE); one heading for its owner keeps following ("Do not break following owner").
   Tests `an_npc_on_a_route_ignores_a_re_path_to_the_same_cell`, `an_npc_move_with_nothing_to_walk_goes_idle`.

## Behaviour changes other tests may see

- NPC archers no longer arm a `RangedReload` and swing at their attack speed; their hits use the melee weapon mod (77) and the full crit mod. NPC hits carry soulshot grade 0.
- A pet with a weapon worn: its attack type, polearm radius/angle, ranged gate and soulshot grade follow that weapon.
- A summon's untransform runs its think at once (a follow step can start inside the effect removal).
- A pick-up (or door) chase on a route no longer sends a per-second `ActionFailed` between revalidates.
- An NPC move asked for a point it already stands on drops an ATTACK intention to ACTIVE; a re-path onto a running route's cell keeps the route.

## Left

- New: `think` returns at the `attackable_ai` gate (monster, guard, `FriendlyMob`) before its `ServitorOf` branch, and summon templates are `Servitor`/`Pet` typed, so a real summon never reaches the port's `SummonAI` think on any entry (the 1 s tick, attack-ready, arrival, revalidate, and now the untransform) — its follow and its ordered attack think are not driven. The tests use `Monster` templates for summons, which hides it. Needs a decision on how summon AI is scheduled (ordering the `ServitorOf` branch ahead of the gate would turn the summon AI on everywhere).
- New: a pet's weapon is read by `getActiveWeaponItem()` in Java for more than the swing: `calcWeaponBaseValue` (its pAtk/mAtk/attack speed), `calcBlowSuccess`'s `weaponCritical`, `calculatePvpPveBonus`'s dragon weapon, `onHitTarget`'s `ON_CRITICAL_SKILL` procs and the weapon conditions. The port reads the `Inventory` for those (none on a pet), and `servitor/stats.rs` folds only the pet's armour.
- New: the routed plain chase still tests "in range" every tick (`maybe_move_to_pawn` runs before the route gate), where Java's think only looks at its event moments; a picker crossing into reach mid-route stops there in the port and walks on to the route's next think in Java.
- New: off the geodata block (no active neighbours, flying, swimming) an NPC move under 1 unit returns; Java starts the sub-unit leg and arrives on the next tick (`ARRIVED` think).
