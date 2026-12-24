# Parity audit 23 (backlog): skills and effects

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`: `model/skill/Skill.java` (`getAttachedSkill`, `applyEffectScope`, `checkCondition`), `model/actor/Player.java` (`useMagic`, `checkPlayerSkills`, `rewardSkills`, `giveAvailableSkills`, `regiveTemporarySkills`, `restoreEffects`, `sendSkillList`), `model/actor/Creature.java` (`addSkill`, `doCast`), `model/actor/holders/creature/EffectList.java`, `model/skill/SkillCaster.java`, `model/stats/Formulas.java` (`calcCrit`, `calcCancelStealEffects`, `calcMagicAffected`), `model/skill/SkillOperateType.java`, `ai/PlayerAI.java` (`thinkCast`), `taskmanagers/AutoPlayTaskManager.java`, `taskmanagers/AutoUseTaskManager.java`, `model/zone/type/{EffectZone,SwampZone}.java`, `model/actor/instance/Trap.java`, `model/actor/Summon.java`, and the handlers under `dist/game/data/scripts/handlers/skill/` named below (`effects/{CallSkill,ClassChange,MaxHp,AddSkillBySkill,RecoverVitalityInPeaceZone,StealAbnormal,TargetMe,ImmobilePetBuff,RealDamage,Lethal}`, `targets/affectscope/Dead*`, `chat/commands/voiced/AutoPlay`).
Port = `crates/gameserver/src`: `data/skill_data/{parse,build/mod}.rs`, `data/zone_data.rs`, `model/skill/mod.rs`, `model/{player_buffs,player_load,npc_stats}.rs`, `model/components/{skills,space}.rs`, `game_loop/skills/{instant,affect,conditions,trap}.rs`, `game_loop/skills/cast/{request,reuse,consequences}.rs`, `game_loop/skills/effects/{mod,continuous,damage,dispel,aggro,ticks,triggers,vitals}.rs`, `game_loop/combat/death/progression.rs`, `game_loop/character/subclass.rs`, `game_loop/client/lobby.rs`, `game_loop/admin/skills.rs`, `game_loop/automation/{play,use_items}.rs`, `game_loop/space/{effect_zones,zones}.rs`, `game_loop/tasks.rs`, `scheduler.rs`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means; marked "J, fixed" in the code).
Outcome: **F** = fixed in this pass, **C** = compared and matches (or unreachable on this dist), otherwise "Left:" and the reason.

The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round23_backlog_skills_tests.rs`.

## Entries

1. **M: magic crit rolled once per cast for every skill.** Java rolls `calcCrit` inside each damage/heal effect, right before its damage. **F** `CastCtx.can_crit` + `CastCtx::roll_mcrit`: each handler (`magical_attack`, `…_by_abnormal`, `…_by_abnormal_slot`, `soul_attack`, `attack_range` after the shield, `hp_drain`, `death_link`, `magical_attack_mp`, `scaled_heal`) rolls where Java does; a buff-only cast spends no roll. Left: for a non-magic skill carrying a magic damage effect Java's `calcCrit` uses the physical skill-crit formula; the port spends the roll but never crits.
2. **M: checkPlayerSkills not compared.** Java skips a GM (`isGM()`) both at delevel and at login (`filter_skills_on_select`). **F** both gates. Left: the community-board delevel (HomeBoard) path was not compared.
3. **M: GM grants, clan social-class gating, regiveTemporarySkills, giveAvailableAutoGetSkills.** GM grants (`admin/flags.rs`), clan gating (`member_qualifies_for_clan_skill`) and the auto-get grants: **C**. `regiveTemporarySkills` → `setNobleLevel` puts the noble skills (minus the dual-class ones) back on a class switch; the port banked them with the outgoing class. **F** in `subclass.rs`.
4. **M: Ertheia race skill.** **C** `race_skill_grants` grants 30400-30402 to race ERTHEIA at 85.
5. **M: RealDamage to 0 HP in the Olympiad.** Java leaves a player in a match standing at 0 HP. **F** `real_damage` skips the death for `olympiad::in_match`.
6. **M: Lethal's message to a summon caster.** `Summon.sendPacket` forwards to the owner. **F** the caster client falls back to the owner's.
7. **M: StealAbnormal effector, getBuffCount hidden.** The stolen copy is `new BuffInfo(effected, effector, …)`: the victim is its effector. **F** the stolen buff's `effector_oid` and `BuffCasters` entry name the victim. `getBuffCount` subtracts hidden buffs: **F** in `magical_attack_by_abnormal` (the buff cap already did).
8. **M: ChangeBody/Transformation on NPCs.** Left: needs an NPC transform state (template swap, collision, `NpcInfo`).
9. **M: BlockActions' allowed list on raids.** `isRaid()` refuses every skill whatever the list says. **F** `refused_by_conditional_block`.
10. **M: DisableSkill with no list.** **C** all three dist carriers have `<disable>`; an absent list disables nothing, as in Java.
11. **M: Heal mcrit order.** **F** with 1: the heal rolls inside `scaled_heal`.
12. **M: cancel duration.** `calcCancelStealEffects` reads `BuffInfo.getTime()` (time left). **F** `cancel_steal_effects` carries the buff's remaining time into the chance.
13. **V: attachSkillList.** **F** parse (`attach_toggle_group_id`, `attach_skills`); `use_magic_on` casts the attached variant (`attached_skill`, Java's `getAttachedSkill`) under the stance whose toggle group matches; auto use's `canUseMagic` holds the base skill back while the attached one is on reuse or on the caster. The buff loop's ATTACH_SEARCH swap is **C**: only the A1 attack skills carry the list. Test `elemental_spike_carries_its_attach_list`.
14. **M: NPC buff stacking.** **F** `apply_buff_to_npc` applies `stacking_verdict` (hide / replace / refuse) and `unhide_buffs`; `npc_modifiers` skips parked buffs; the refusal pre-check covers NPCs.
15. **M: the same skill from two casters.** Left: the buff list, `BuffExpire` and `handle_buff_expire` are keyed by skill id (subordination POISON 94, BLEEDING 106, …); an architectural change.
16. **M: transform auto-get raise.** **F** a raise of an id the transform shadows goes to the saved level (`TransformGrantedSkills::learn_under`). Test `a_raise_under_a_transform_survives_the_untransform`.
17. **M: setInUse hideStartMessage.** Left: needs a new `ActiveBuff` field threaded through 26 constructors; message only.
18. **M: buffing a flagged summon.** Java's `SkillCaster.callSkill` flags the caster for a good skill on a flagged or red playable, summons included. **F** `consequences.rs` reads the summon owner's flag and reputation.
19. **M: TimeStamp item reuse / getRemaining.** **C** (100 ms tick quantisation; 0 where Java returns −1, every caller tests `> 0`).
20. **M: EffectType mapping.** **C** Salvation has no dispel-by-type; the uses are `hasEffectType` checks, each ported where it is read.
21. **M: EffectFlag RELAXING, CONDITIONAL_BLOCK_ACTIONS, DOUBLE_CAST, ATTACK_BEHIND, PROTECTION_BLESSING.** **C** RELAXING in `sit_stand::stop_relaxing`; CONDITIONAL folded into BLOCK_ACTIONS plus the allowed list; DOUBLE_CAST never set (no `DoubleCast` effect on the dist); ATTACK_BEHIND never read in Java; PROTECTION_BLESSING in `pvp::protection_blessing_blocks`.
22. **M: raid curse leg.** **C** RaidBoss/GrandBoss `_useRaidCurse`, a minion defers to its master.
23. **M: useMagic reuse messages.** **C** with a J: the FUD shield reuse message condition is marked "J, fixed" in `reuse.rs`.
24. **M: findFistsWeaponItem.** Left: 35 `getActiveWeaponItem` sites; the fist template's stats would need a synthetic unequipped weapon.
25. **M: OpResurrection double message.** J: Java sends `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS` twice, the port once; marked "J, fixed" on `send_refusal_lines`.
26. **M: started_skills gated passives on PASSIVE conditions.** `addSkill` → `applyEffects(…, passive)` → `EffectList.addPassive` starts every effect unchecked; only the stat pump checks. **F** the gate is gone from `started_skills`. Test `a_passive_with_failing_conditions_is_still_started`.
27. **M: CallSkill passives 22175/22176.** **C** `CallSkill` is instant, and a passive's `applyEffectScope(GENERAL, info, false, true)` never runs instant effects, so Java never calls the skill either. Datapack as written.
28. **M: nextAction CAST.** J: Java sets the CAST intention, and `PlayerAI.thinkCast` → `doCast` → `SkillCaster.castSkill` never asks `checkCondition` again, so the 12 carriers go off past the condition that refused them. The port leaves the refused cast refused ("J, fixed" in `request.rs`).
29. **M: getAttachedSkill.** **F** with 13.
30. **M: DOUBLE_CAST queueing.** **C** unreachable: no skill on the dist has a `DoubleCast` effect.
31. **M: no queueing of item skills.** **C** `etc_item.rs` refuses an item skill while casting or attacking, Java's "do not queue skill if called by an item".
32. **M: restoreEffects.** Buff half **C** (`restore_persisted_buffs`, stored time as `abnormalTime`). The reuse half re-armed any time left; Java re-arms only `time > 10` ms. **F** `restore_reuses`.
33. **M: TargetMe on a summon.** **F** `aggro::target_me` locks a summon too (its `canAttack` then answers `FAILED_TO_CHANGE_ENMITY`); a summon holds no `TargetRef`, so the swap half has nothing to set. Test `target_me_locks_a_summon`.
34. **M: ImmobilePetBuff gate.** **C** the only carrier, 1299, is `targetType SUMMON`, which resolves to the caster's own servitor; the gate cannot fail.
35. **M: Trap.isVisibleFor in the Olympiad.** Java hides the trap from a competitor on the **other** side (`getOlympiadSide() != owner side`). **F** `can_be_seen` compares the sides.
36. **M: NPC transforms.** Left: with 8.
37. **M: SkillOperateType.isActive and DA3/CA2.** **C** Java reads it in item/option equip code and in `calcMagicAffected`; none of the 22 DA3/CA2 skills is an item, option or armour-set skill, and the `calcMagicAffected` carriers are all A1.
38. **M: giveAvailableSkills and running toggles.** **F** `stop_replaced_toggles`: a running non-necessary toggle the grant replaces is stopped, in the auto-learn `reward_skills` branch and the admin grant. Test `a_granted_toggle_level_stops_the_running_one`.
39. **M: MaxHp/MaxMp/MaxCp heal delay.** **F** `max_vital_heal` schedules `ScheduledTask::MaxVitalHeal` 100 ms out; `run_max_vital_heal` writes it then (refused on a dead bearer, as `setCurrentHp/Mp/Cp` are). Round 13's four heal tests advance a tick.
40. **M: ClassChange 500 ms and isSubclassLocked.** **F** the effect schedules `ScheduledTask::ClassChange` 500 ms out. `isSubclassLocked` is **C**: Java holds the lock only inside `setActiveClass`/`addSubClass`/`modifySubClass`, which finish within one tick here. Test `class_change_waits_half_a_second`.
41. **M: display id; SkillList debounce.** Display id **C**: no dist skill sets `displayId`/`displayLevel`, so they equal id/level. Left: the 300 ms `sendSkillList` debounce — every `SkillList` sender and the tests that read it at once would move.
42. **M: AddSkillBySkill recalc + broadcast.** **C** `recompute_conditioned_passives` folds the raised book into the same pass and returns the change, so callers broadcast `UserInfo`; only Java's 100 ms delay is not kept.
43. **J: Inner Rhythm (428) TargetMyParty.** The port passes it, as the skill means; marked "J, fixed" on `passive_stat_gate`.
44. **J: Dead\* scopes and summons.** The port takes players only, as a mass resurrection means; marked "J, fixed" on `sweep_dead_group`.
45. **J: RecoverVitalityInPeaceZone onExit bonus.** Fixed: the carriers promise it ("When the buff expires, you also receive a fixed boost regardless of zone", Noelle's Gift 16423). **F** `handle_buff_finish` pays `amount × 100` (capped) when the buff runs its course, not when it is removed. Tests `the_vitality_bonus_is_paid_when_the_buff_runs_out`, `a_removed_vitality_buff_pays_no_bonus`.
46. **M: auto play FOLLOW and servitor assist.** **F** servitor assist: idle servitors (not the pet) are sent at an auto-attackable target, ahead of the auto-attack check (`assist_with_servitors`). Left: FOLLOW on the leader — no player follow intention.
47. **M: auto use servitor/pet skills and actions.** Actions **C**: the voiced page adds only action 2 (attack), which `play.rs` models. Left: servitor/pet skills — the page lister, the toggle lookup and both cast loops need a summon caster path.
48. **M: EffectZone and SwampZone.** **F** EffectZone asks `checkCondition` before casting (Aqua Elf Transformation 2994's `CanTransform`, Leaking Magic 16734's `OpTargetPc`/`OpResurrection`; no zone sets `bypassSkillConditions`). `unitTick` and `maxDynamicSkillCount`: **C** no zone sets them (only commented out). **F** SwampZone `eventId`: parsed, and `OnEventTrigger` on/off is sent on the swamp edges. Left: the summon slowdown.

## Left

- 1: physical-formula crit for a non-magic skill with a magic damage effect.
- 2: the HomeBoard delevel path.
- 8 / 36: NPC transforms (needs an NPC transform state).
- 15: the same skill from two casters (buffs keyed by skill id).
- 17: `hideStartMessage` on un-parked restored buffs (new `ActiveBuff` field).
- 24: `findFistsWeaponItem`.
- 41: the 300 ms `SkillList` debounce.
- 46: auto play FOLLOW on the leader (no player follow intention).
- 47: auto use of servitor/pet skills.
- 48: the swamp slowdown for summons.
