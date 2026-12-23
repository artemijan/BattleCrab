# Parity audit 13: skill objects (cubics, traps, transforms; core-model batch 12)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`: `cubic/{Cubic,CubicSkill,CubicTargetType,ICubicConditionHolder}.java`, `cubic/conditions/{HealthCondition,HpCondition,RangeCondition}.java`, `actor/templates/CubicTemplate.java`, `actor/instance/{Trap,EffectPoint,Decoy,Doppelganger}.java`, `actor/tasks/npc/trap/{TrapTask,TrapTriggerTask,TrapUnsummonTask}.java`, `actor/tasks/player/{ResetChargesTask,ResetSoulsTask}.java`, `actor/transform/{Transform,TransformTemplate}.java`, `skill/{AbnormalType,AbnormalVisualEffect,SkillOperateType}.java`, `skill/holders/SkillLearn.java`, with the parts of `Player.java` (`doDie`, `getSkillList`), `Creature.java` (`transform`), `RequestMagicSkillUse.java`, `handlers/effecthandlers/SummonNpc.java`, `data/xml/SkillTreeData.java` and `data/xml/TransformData.java` they touch. Port = `crates/gameserver/src`: `game_loop/skills/{cubic,trap,effect_point}.rs`, `game_loop/npc/{decoy,doppelganger}.rs`, `game_loop/admin/transforms.rs`, `game_loop/skills/cast/request.rs`, `game_loop/skills/effects/{summoning,souls,mod}.rs`, `data/{cubic_data,transform_data,skill_tree}.rs`, `model/skill/abnormal.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. The pass was built and passed clippy and `cargo dupes check`; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round13_skill_objects_tests.rs`; `cubic_tests.rs` was updated.

## 1. Cubics

Java `Cubic.java`, `CubicSkill.java`, `CubicTemplate.java`, the three conditions vs `game_loop/skills/cubic.rs`, `data/cubic_data.rs`.

1. **V: a cubic struck whatever its owner had selected.** `tryToUseSkill` resolves the target through `skill.getTarget(_owner, target, false, false, false)`, so an `ENEMY` skill refuses a friendly player, a Folk NPC or a corpse. The port cast at any live target. **F** `try_to_use_skill` goes through `resolve_handler_target`. Test `a_cubic_does_not_strike_a_friendly_player`; `cubic_tests.rs` test skill given `TargetType::Enemy`, `a_dead_target_is_not_cast_at`.
2. **V: `HpCondition` read the owner.** `HpCondition.test(owner, target)` reads `target.getCurrentHpPercent()`, so an attack cubic's `<hp type="GREATER" percent="33"/>` spares a weak target; the port gated on its owner's HP. **F** `conditions_ok` reads the target, with `getCurrentHpPercent`'s int truncation (`helpers::current_hp_percent`, which also covers doors). Test `the_hp_condition_reads_the_target` (rewritten from the owner test).
3. **M: `RangeCondition` measured in 3D.** Java uses `calculateDistance2D`. **F** `within_2d`. Test `the_range_condition_is_two_dimensional`.
4. **M: a door target was not gated.** `tryToUseSkill` refuses a door unless `skill.canBeUsedOnStaticObjects()` (`CubicSkill`). **F**
5. **M: the cubic ignored the owner's reuse and set none.** `activateCubicSkill` returns while `_owner.hasSkillReuse(skill.getReuseHashCode())` and calls `_owner.addTimeStamp(skill, skill.getReuseDelay())` after the cast. **F** in `cast`. Test `a_cubic_skill_on_reuse_is_not_cast_again`.
6. **V: the port expired a cubic after `maxCount` actions.** Java reads `maxCount` into the template and never consults it; the cubic lives out its `duration`. **F** `remaining_count` removed from `ActiveCubic` (the template field stays). Tests `a_cubic_ignores_its_max_count`, `a_cubic_outlives_its_max_count`.
7. **M: the last action could land up to one `delay` past the duration.** Java's expiry task runs on its own timer; the port's next action is scheduled at `min(now + delay, expires_at)` and the handler removes an expired cubic first. **F** `handle_cubic_action`. Test `a_cubic_goes_at_its_duration_not_a_delay_later`.
8. **V: cubics survived their owner's death.** `Player.doDie` "Unsummon Cubics". **F** `stop_cubics` in `player_death`. Test `the_owners_death_drops_the_cubics`.
9. **M: the caster entities leaked on logout.** `on_owner_leave_world` dropped the list but not the stats-only caster entities. **F** Test `a_cubic_leaving_with_its_owner_takes_its_caster_entity`.
10. **V: `actionHeal` ignored summons and party summons.** In a party Java takes each member within `ALT_PARTY_RANGE` and their summons; alone, the owner's servitors and pet; then the owner. **F** `heal_target`. Test `a_heal_cubic_tends_the_owners_servitor`.
11. **J: `actionHeal` could pick a corpse.** Java's candidate loop never checks `isDead()`, so a dead party member at 0 % wins every time and the heal is wasted. **F** (J, fixed) the dead are skipped.
12. **M: `actionHeal` kept walking the skills after the first candidate.** Java returns after the first skill that found a target, cast or not. **F**
13. **M: the cubic's `MagicSkillUse` is broadcast from the owner and has no display id.** Java broadcasts from `_caster` (the cubic). Left: the client draws the same animation; the cubic has no visible object of its own on the port.

Compared and matching: `CubicTargetType` (`TARGET`, `BY_SKILL`, `HEAL`, `MASTER`), the trigger roll over the skill list (`actionToCurrentTarget`, `actionToTargetBySkill`), `CubicSkill`'s `successRate`/`triggerRate`/`targetDebuff`, `HealthCondition`'s band, the `power` stat, slots and `summon_cubic`'s replace-by-slot.

## 2. Traps and symbol totems

Java `Trap.java`, `TrapTask.java`, `TrapTriggerTask.java`, `TrapUnsummonTask.java`, `EffectPoint.java` vs `game_loop/skills/trap.rs`, `game_loop/skills/effect_point.rs`, `game_loop/combat/target.rs`.

1. **M: a click on a symbol totem selected it.** `EffectPoint.onAction` and `onActionShift` only send `ActionFailed`, for a GM too. **F** in `handle_action`. Test `a_symbol_totem_answers_a_click_with_action_failed`.
2. **M: Olympiad visibility.** Java's `Trap.isVisibleFor` lets an Olympiad player see the trap when on the other side (`getOlympiadSide() != owner side`); the port hides an armed trap from every in-match viewer except its owner. Left: no Olympiad trap play on the port.

Compared and matching: the trap's life and `TrapTask` tick (1 s, the life countdown, `checkTarget` on visible creatures within the trigger skill's radius), `TrapTriggerTask`'s cast after 500 ms and `TrapUnsummonTask` at hit time + 300 ms, `triggerTrap`'s owner message, `setDetected`, `canBeSeen`'s detect and party rules, the totem's own aura task and life (round 12 §SummonNpc).

## 3. Decoy and Doppelganger

Java `Decoy.java`, `Doppelganger.java`, `SummonNpc.java` vs `game_loop/npc/decoy.rs` (new), `game_loop/npc/doppelganger.rs`, `game_loop/skills/effects/summoning.rs`, `game_loop/space/visibility.rs`.

1. **V: Confusion Decoy summoned a plain NPC.** `SummonNpc`'s `case "Decoy"` builds a `Decoy`: owner's look (`CharInfo` under the decoy's id), owner's heading, life `despawnDelay` or 20 s, its template's `decoy_skill` cast at itself after 100 ms and then every `cast time − 0.1 s` / 2 s, and the hate skill 5272 (level `displayId − 13070`, capped at the skill's max) every 5 s from 2 s. The port spawned an ordinary NPC that stood there for ever. Reachable on this dist: Confusion Decoy (10775, Yul Moonlight Sentinel) summons Decoy 13328. **F** `npc::decoy` with `ScheduledTask::DecoyTick`. Test `confusion_decoy_summons_a_decoy_that_leaves_after_twenty_seconds`.
2. **V: `Decoy.isAutoAttackable` is its owner's.** **F** the Doppelganger hook in `is_auto_attackable` covers the decoy. Test `a_decoy_is_attackable_as_its_owner`.
3. **J: a decoy of a player in a boat showed the owner's boat seat.** Java's `CharInfo(Decoy)` writes the owner's vehicle seat when the owner is aboard, putting the decoy on the boat. **F** (J, fixed) the decoy's `CharInfo` has no vehicle.
4. **M: `Decoy.sendPacket` forwards to the owner.** Left: nothing sends to a decoy on the port.
5. **M: Doppelganger copies the owner's pvp flag and team at spawn.** Java reads them live through `getPvpFlag`/`getTeam`. Left: the clone lives a few seconds.
6. **M: Doppelganger's 3-arg `reduceCurrentHp` damage message.** Left: the message is for its owner and already sent by the damage path.

Compared and matching: Doppelganger's follow/attack AI, its owner-only `isAutoAttackable`, death on the owner's death (round 12).

## 4. Transform

Java `Transform.java`, `TransformTemplate.java`, `Creature.transform`, `RequestMagicSkillUse.java`, `TransformData.java` vs `game_loop/admin/transforms.rs`, `game_loop/skills/cast/request.rs`, `game_loop/helpers/send.rs`, `data/transform_data.rs`.

1. **V: a collection skill was refused in a form without weapon stats.** `Transform.onTransform` adds the player's collection skills (`SkillTreeData.getCollectSkillTree`) as transform skills, so `RequestMagicSkillUse`'s `hasTransformSkill` gate lets them through. **F** `transform_skill_ids` (moved from `helpers/send.rs` to `admin/transforms.rs`) adds the known collect-tree skills; the cast gate and the skill list use it. Test `a_transform_keeps_the_collection_skills_castable`. (Carry-over from round 11 player-d §3.)
2. **V: a flying form could be taken anywhere.** `Creature.transform` refuses a flying form when `getX() > World.GRACIA_MAX_X`, and a riding form inside an active siege unless `AllowRideMountsDuringSiege`. **F** Test `a_flying_transform_is_refused_outside_gracia`; `movement_tests.rs` `a_flying_transform_flies` moved into Gracia.
3. **M: `onTransform` did not abort the attack and cast, dismount, or stop toggles.** **F** `abort_attack`, `abort_cast`, `dismount`, `stop_all_toggles` (made `pub(super)`).
4. **M: the player was not lifted.** "Get player a bit higher so he doesn't drops underground": `z + getCollisionHeight`. **F** Test `a_transform_lifts_the_player_by_the_forms_height`.
5. **M: `onUntransform` did not abort the attack and cast or send `ExUserInfoEquipSlot`.** **F**
6. **M: the visual refresh sent no `SkillCoolTime` for a form with skills.** **F** in `refresh_transform_visuals`.
7. **M: NPC transforms.** Java's `Transform` also applies to NPCs (`isNpc` branches). Left: no NPC transforms on the port.

Compared and matching: `TransformTemplate`'s stats, base defences, collision per gender, `levelMods` (per row, already J-fixed), additional skills by level, items and actions; `TransformType` (`COMBAT`, `NON_COMBAT`, `MODE_CHANGE`, `RIDING_MODE`, `FLYING`, `PURE_STAT`, `CURSED`); `onUntransform`'s skill restore; `setName`/`setTitle` (no data uses them).

## 5. Abnormal ids, operate types, skill learns, reset tasks

Java `AbnormalType.java`, `AbnormalVisualEffect.java`, `SkillOperateType.java`, `SkillLearn.java`, `SkillTreeData.java`, `ResetChargesTask.java`, `ResetSoulsTask.java` vs `model/skill/abnormal.rs`, `data/skill_data/build/mod.rs`, `data/skill_tree.rs`, `game_loop/skills/effects/{mod,souls}.rs`.

1. **J: `SkillLearn` read `column` from `row`.** `_column = set.getInt("row", 0)`, so every ability skill sat in column = row. **F** (J, fixed) `new_learn` reads `column`. Test `an_ability_skill_keeps_its_column`.
2. **M: `SkillOperateType.isActive`.** Java excludes `DA3` (and `CA2` is not active either); the port's `Active` covers `DA3`. Left: only item and option code reads it, outside this batch.

Compared and matching: every `AbnormalType` id (550) and `AbnormalVisualEffect` client id (324 names, 234 with ids), checked by script; `SkillOperateType`'s continuous/toggle/channeling/aura/self-continuous sets; `SkillLearn`'s required items, skills, races, social class, residence and dual-class flags; `ResetChargesTask` and `ResetSoulsTask` (10 minutes, the charges and souls cleared and the info sent).
