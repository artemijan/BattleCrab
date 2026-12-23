# Parity audit 9: skill runtime (core-model batch 4)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `java/org/l2jmobius/gameserver/model/`. Port = `crates/gameserver/src`.
Severity: V = visible in ordinary play, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise the reason it was left.

Line numbers on the port side are from before this pass. Nothing in this pass was compiled or run; the main agent builds and tests after the merge.

Units: `skill/Skill`, `skill/SkillCaster`, `skill/BuffInfo`, `actor/holders/creature/EffectList`, `skill/SkillChannelizer`, `skill/SkillChannelized`, `skill/BuffFinishTask`, `skill/TriggerCastInfo`, `effects/AbstractEffect`, `effects/EffectTickTask`, `effects/EffectFlag`, `effects/EffectType`, `actor/holders/creature/TimeStamp`.

Round 8 already checked the stacking verdict (`EffectList.addActive`'s abnormal-type/level rules) and `control::start_effects`. They were re-read against `EffectList` here and left alone. Effect handlers are out of scope apart from the shared runtime (`continuous.rs`, `ticks.rs`, the `apply_skill_effects` dispatcher).

## 1. `SkillCaster` — start, launch, finish, stop

Java `SkillCaster.java` `startCasting` (≈300-460), `launchSkill` (≈470-520), `finishSkill` (≈530-600), `callSkill` (≈600-760), `stopCasting` vs `game_loop/skills/cast/start.rs`, `lifecycle.rs`, `request.rs`, `reuse.rs`, `npc/bosses/raid_curse.rs`.

1. **V: `MagicSkillUse` carried the raw `reuseDelay`.** Java hands the packet the delay it just armed: `getReuseTime(skill)` (the `Reuse` rates, static reuse) or 100 on a mastery proc. The client's cooldown shade did not match the server's under Arcane Power or a mastery proc. **F** `set_skill_reuse` returns the armed delay and `start_casting` sends it. Test: `a_cast_spends_the_discounted_mp_and_arms_the_shortened_cooldown` now also reads the packet.
2. **M: an item-consuming skill was never mastered.** The port excluded `item_consume_id != 0`, taken from Java's `getReferenceItemId() == 0` clause. That getter reads `.referenceId`, which nothing on this dist sets, so it never excludes. **F** clause removed. Test `an_item_consuming_skill_is_mastered_too`.
3. **V: `MagicSkillLaunched` named only the primary target, and the AoE target list was picked at finish.** Java's `launchSkill` resolves `_targets = getTargetsAffected` and sends them all in `MagicSkillLaunched`. `finishSkill` then lands on that same list, so a mob that walks into the AoE after launch is not hit and one that walks out still is. **F** the targets are picked at launch and stored in `CastState.targets`. The packet lists them, and the finish uses the stored list (or picks one when a cast never launched). Test: `aoe_nuke_damages_the_whole_cluster` now reads the packet.
4. **M: the reagent was consumed after fame and clan reputation.** Java takes the item first (`startCasting`: gauge, then `destroyItemByItemId`, then fame and reputation). **F** order fixed in `start.rs`.
5. **M: the raid curse fired at cast start, over 1500 units, and had no per-target leg.** Java's `callSkill` runs after the skill has landed. It has two legs:
   - Each affected raid target curses the caster when it is a raid with `giveRaidCurse`, more than 8 levels below the caster, and either the skill is negative or the raid is targeting the caster with the caster on its aggro list. A bad skill brings `RAID_CURSE2`, a good one `RAID_CURSE`.
   - The skill-see scan covers 1000 units.

   **F** the start-time call is gone. `raid_curse::on_skill_target` runs per affected target before the effects, and `on_skill_cast_near_raid` (1000 range) runs after them. Test `a_skill_aimed_at_a_raid_boss_curses_by_skill_kind_and_aggro`.
6. **M: Summon Pet (2046) said "You use S1".** Java sends `SUMMONING_YOUR_PET` for that id. **F**
7. **M: MP and HP were checked together at finish, before either was spent.** Java spends the MP before it looks at the HP, so a cast that fails the HP check has still paid its MP. **F** `handle_skill_finish` spends the MP first.
8. **M: the attack stance after a bad skill ignored `withoutAction` and `DOOR_TREASURE`.** **F** both clauses added.
9. **M: a shift-cast still started the next-action attack.** Java's ATTACK arm asks `!_shiftPressed`. **F** `CastState.shift` is set by `use_magic_on`, and `resume_action_after_cast` skips the attack for a shift-cast. Test `a_shift_cast_next_action_attack_does_not_start_the_attack` (the two existing callers of the test hook pass `false`).
10. **M: a toggle's `MagicSkillUse` carried the skill's reuse group and delay.** Java's `triggerCast` path sends `new MagicSkillUse(…, 0, 0)`, which is group -1 and delay 0. **F** in `request.rs`.
11. **J: `abortCast`'s `canAbortCast` is literally `getTarget() == null`** (a cast with a target can never be aborted). The port keeps "not launched yet", which is what Java means. Left.
12. **M: a finish-phase MP or HP shortfall sent an `ActionFailed`.** Java's `finishSkill` returns false after only the system message, and the `stopCasting(false)` that follows sends `ActionFailed` only on the aborted arm. **F** only the message is sent. Test: `finish_phase_mp_shortfall_aborts_quietly` now asserts that no `ActionFailed` follows.

## 2. `Skill.applyEffects` / `activateSkill`

Java `Skill.java:1260-1407` (applyEffects), `1430-1560` (activateSkill) vs `game_loop/skills/effects/mod.rs` (`apply_skill_effects`, `share_with_servitor`), `continuous.rs`, `cast/lifecycle.rs` (`activate_on_target`, `apply_self_effects`).

1. **M: a recovery herb was never shared with the servitor, and a shared buff gave the servitor its instant part too.** Java's sharing guard is `(addContinuousEffects && isContinuous() && !_isDebuff) || _isRecoveryHerb`, and it calls `applyEffects(effector, s, _isRecoveryHerb, 0)`. A herb therefore runs its instant heal on the servitor, while any other buff gives the servitor only its continuous part, rolled afresh. The port had no `isRecoveryHerb` and applied the whole skill. **F** new `Skill.is_recovery_herb` (parsed from `isRecoveryHerb`). `share_with_servitor` runs whether or not the buff landed: a herb gets `apply_skill_effects`, anything else `apply_continuous_effects` behind the `ResistSkill` gate. Test `a_recovery_herb_heals_the_servitor_too`.
2. **M: the SELF scope did not take off the caster's existing copy first.** Java calls `stopSkillEffects(REMOVED, id)` before the self `applyEffects`. **F** `apply_self_effects`.
3. **M: an aura already on was re-added.** Java's `applyEffects`, both target and self branches: "Aura skills reset the abnormal time" (`A5`/`A6`/`AU`). An aura the target already holds has its existing `BuffInfo.resetAbnormalTime` called and is not added again. **F** `Skill::is_aura` and an early branch in `apply_continuous_effects`, which restarts the timer and re-arms the expiry. Test `an_aura_already_on_has_its_clock_reset`.
4. **M, fixed after the merge: the reflection branch.** On `calcBuffDebuffReflection` Java puts the continuous part on the caster (`applyEffects(target, caster, false, 0)`) and still runs the instant part (damage) on the target. The port applies the whole skill to the caster. A fix needs `apply_skill_effects` split into instant and continuous halves. That split runs through the effect dispatcher, outside this pass's scope. **F** (after the merge): `apply_skill_effects` is now `apply_instant_effects` + `apply_continuous_half`; a reflected skill runs the continuous half on the caster (target as effector) and the instant half on the target. Java's code also runs the instant half on the caster, against its own comment (J); the port follows the comment. Test `reflect_tests::a_reflected_debuff_lands_on_the_caster_and_the_damage_on_the_target`.

## 3. `EffectList` — add, limits, remove

Java `EffectList.java` `add` (≈930), `addActive` (≈960-1051), `isLimitExceeded` (681-740), `remove`/`stopEffects`/`stopSkillEffects` vs `continuous.rs`, `model/player_buffs.rs`, `model/skill/mod.rs` (`buff_slot`), `data/mod.rs` (`CombatCaps`).

1. **V: the buff-type ladder lumped triggered buffs and healing potions in with ordinary buffs and left debuffs uncapped.** Java's `getBuffType` checks, in order: triggered → TRIGGER, toggle → TOGGLE, dance → DANCE, `isDebuff` → DEBUFF, `HP_RECOVER` (healing potion) → NONE, anything else → BUFF. `isLimitExceeded` caps TRIGGER at `MaxTriggeredBuffAmount` (12) and DEBUFF at 24. In the port:
   - a weapon proc took one of the 20 buff slots and could evict a real buff;
   - a healing potion did the same;
   - debuffs had no cap at all.

   **F** `BuffSlot` gains `Trigger` and `Debuff` and `buff_slot()` follows Java's ladder. `CombatCaps.max_triggered_buff_count` comes from `MaxTriggeredBuffAmount`, and the debuff cap is a fixed 24. Test `trigger_and_debuff_pools_are_capped_and_a_healing_potion_is_not`.
2. **M: a triggered skill already on was refreshed.** Java: "Fix for stacking trigger skills". A triggered skill whose id is already held at the same or a higher level is not added. **F** in `stacking_verdict`. Test `a_triggered_buff_already_on_is_not_refreshed`.
3. **M: a buff landed on a dead creature.** `EffectList.add` refuses a dead effected unless the skill `isStayAfterDeath`. **F** first gate of `apply_continuous_effects`. Test `a_buff_does_not_land_on_the_dead_unless_it_stays_after_death`.
4. **M, left: the `is7Signs` exemption from limit eviction and the GM `canGiveDamage` debuff gate.** No Seven Signs skill exists on this dist, and the GM gate belongs to the admin-rights work. Listed under Not reached.

## 4. `BuffInfo` — messages, in-use, ticks; `BuffFinishTask`

Java `BuffInfo.java` (`setInUse` 244-266, `initializeEffects` 300-330, `onTick`, `finishEffects` 400-450), `BuffFinishTask.java` vs `effects/ticks.rs`, `continuous.rs`, `tasks.rs`, `effects/triggers.rs`.

1. **V: the port sent none of the buff system messages.** Java tells the bearer:
   - "S1's effect can be felt." when a buff starts, unless the skill is an aura, is not displayed for its bearer, or the buff was restored at login (`hideStartMessage`).
   - "The effect of S1 has been removed." when a buff is taken off (`REMOVED`: dispel, a stacking replacement, limit eviction, action-stops, death).
   - "S1 has worn off." when a buff runs out (`NORMAL`, from `BuffFinishTask`).
   - "S1 has been aborted." for a toggle ending.
   - When a buff is parked or brought back (`setInUse`): "removed" (or "aborted") when an herb or irreplaceable buff hides it, and "felt" when it comes back.
   - Nothing at all for a `SILENT` finish or an `isHidingMessages` skill.

   **F**
   - `ticks.rs` gains `FinishType`, `handle_buff_finish` (with `handle_buff_expire` as its `Removed` form), and `notify_buff_list_change`, which compares the buff list before and after a change.
   - `BuffExpire` finishes `Normal`, and the trigger ladders finish `Silent`.
   - `apply_continuous_effects` announces the landing (not for a restore) along with whatever stacking replaced, hid or brought back.

   Tests `buff_messages_follow_buff_info`, `a_parked_buff_reads_removed_then_felt_again`.
2. **J: a buff that lands already parked (a lower irreplaceable one) is told both "removed" and "felt"** (`setInUse(false)` before `initializeEffects`). The port says nothing for it, which is the intent.
3. **M: a parked damage- or heal-over-time kept ticking.** `BuffInfo.onTick` runs the effect only while `_isInUse`, but the timer keeps going. **F** `handle_dam_over_time_tick` skips a parked buff's effects and re-arms the next tick. Test `a_parked_damage_over_time_does_not_tick`.
4. **M, left: a buff restored at login and later un-parked says "felt"** (Java's `setInUse(true)` honours `hideStartMessage`). The port does not keep that flag on `ActiveBuff`. The case needs a restored buff that was parked behind an herb.

## 5. `SkillChannelizer` / `SkillChannelized`

Java `SkillChannelizer.java:120-240` vs `cast/channeling.rs` `handle_channeling_tick`.

1. **M: the per-target range check ignored collision radii.** Java's `checkIfInRange(effectRange, channelizer, creature, true)` adds both radii. **F** uses `in_cast_range(…, true)`.
2. **M: no `MagicSkillLaunched` per channeled target.** For a `channelingSkillId` skill Java broadcasts a Launched naming each in-range target every tick (`!skill.isToggle()`). **F**
3. **J: `_channelized` is never assigned in Java**, so `stopChanneling` never clears the targets' `SkillChannelized` registry and the channeled buff's level keeps counting departed channelers. The port cleans the registry, which is what Java means. Left as is.
4. **J, left: shots are uncharged per target per tick in Java** (`unchargeShot` inside the target loop). The port matches the per-tick spend. Recorded only.

## Compared and found matching

- `SkillCaster.startCasting`: reuse arming (apart from 1.1), stopping movement, heading, `stopEffectsOnAction` (round 8), initial MP, cast-time scaling, the gauge, and the `START` scope. Talisman mana is dead code (`refId` is always 0).
- `SkillCaster.stopCasting`: the queued skill, then the next action (apart from 1.9).
- `callSkill`: the weapon `ON_MAGIC_SKILL` procs and the option procs per target (F136, earlier), PvP/hate consequences, and the skill-see quest notify with support aggro.
- `EffectList.addActive`: the blocked abnormal slots, debuff block, `DUELIST_FURY`, buff block, the stacking verdict (round 8), and dance and buff caps with `EnlargeAbnormalSlot`. `stopAllEffectsExceptThoseThatLastThroughDeath`, the `stopEffects` predicate family, and `stopSkillEffects` all route through `handle_buff_expire` (REMOVED).
- `BuffFinishTask`: the expiry tick gate on `expires_at_tick` (a stale task from a re-cast is a no-op).
- `buffs_to_save` dropping 0 s remaining (J: Java writes them and they expire on load).
- `effects/AbstractEffect.getTicksMultiplier` = `ticks * EFFECT_TICK_RATIO / 1000` (`dot_tick_damage`), and `EffectTickTask` = one recurring tick every `ticks * EFFECT_TICK_RATIO` ms (`dot_interval_ticks`).
- `effects/EffectFlag`: every flag the port's handlers raise is a bit in `model/skill/effect_flag.rs`. The ordinal is internal and never reaches the client.
- `TriggerCastInfo`: a holder, ported as the `trigger_cast` arguments.

## Not reached

- `EffectList`: the GM `canGiveDamage` debuff refusal, and the `is7Signs` eviction exemption (no such skill on this dist).
- `Skill.applyEffects` reflection split (2.4).
- The PvP flag for buffing a flagged summon (`Skill.activateSkill` → `updatePvPStatus` for a summon target).
- `TimeStamp`: the item-reuse half (shared item reuse groups) and `getRemaining` rounding. The skill half is `SkillReuse` and was only read.
- `effects/EffectType`: the enum is used by dispel-by-type handlers; the mapping was not compared one by one.
- `EffectFlag`: `RELAXING`, `CONDITIONAL_BLOCK_ACTIONS`, `DOUBLE_CAST`, `ATTACK_BEHIND` and `PROTECTION_BLESSING` have no bit. Their handlers model them elsewhere or not at all, which belongs to the handler audits.
- Raid-curse ranges outside `SkillCaster` (`Attackable.reduceCurrentHp` leg) — round 2 territory.
- `Player.useMagic` reuse messages (core-model batch 7).
