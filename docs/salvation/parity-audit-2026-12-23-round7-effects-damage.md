# Parity audit 7: damage, trigger, trait and dispel effects

Java = L2J_Mobius 368d1d560b0,
`L2J_Mobius_05.0_Salvation/dist/game/data/scripts/handlers/skill/effects/`,
with `Formulas.java`, `Skill.java`, `EffectList.java` and `CreatureStat.java`
for the helpers they call. Port = `crates/gameserver/src/game_loop/`.
Severity: V visible in ordinary play, M minor/edge, J Java's own bug (the port
does what Java means).

**Effects covered (37).** Batch 1 of `coverage/scripts-handlers.md`:

- Damage (20): Backstab, DeathLink, EnergyDamage, FatalBlow, HpDrain, Lethal,
  MagicalAbnormalDispelDamage, MagicalDamage, MagicalDamageByAbnormal,
  MagicalDamageByAbnormalSlot, MagicalDamageMp, MagicalDamageRange,
  MagicalSoulDamage, PhysicalDamage, PhysicalDamageHpLink,
  PhysicalDamageSaveHp, PhysicalDamageWeaponBonus, PhysicalSoulDamage,
  RealDamage, SoulBlow.
- Triggers (8): TriggerSkillByAvoid, ByDamageDealt, ByDamageReceived,
  ByDeathBlow, ByKill, ByMagicType, BySkill, BySkillDamage.
- Dispel (7): AbnormalTimeChange, DispelAll, DispelByCategory, DispelBySlot,
  DispelBySlotMyself, DispelBySlotProbability, StealAbnormal.
- Traits (2): AttackTrait, DefenceTrait.

Every handler was read line by line against its port: the `calcSuccess` gates,
the order of every `Rnd` call, the formula terms and the `doAttack` /
`reduceCurrentHp` arguments, the messages. Findings: **1 V, 15 M, 1 J**, all
fixed. Nothing was compiled or run in this round; the tests named below are
new and unrun.

## The damage family: shared

1. **M: no `isAlikeDead` gate.** Java opens `instant` with
   `if (effector.isAlikeDead()) return;` in sixteen handlers
   (`PhysicalDamage.java:82`, `FatalBlow.java:60`, `Backstab.java:42`,
   `SoulBlow.java:46`, `MagicalDamageMp.java:68`, and DeathLink, HpDrain,
   MagicalDamage, MagicalDamageByAbnormal(Slot), MagicalSoulDamage,
   PhysicalDamageHpLink/SaveHp/WeaponBonus, PhysicalSoulDamage); only
   MagicalAbnormalDispelDamage had it in the port. A caster that died, or
   started faking death, between launch and hit still landed the damage.
   **F**: `effects/mod.rs:200` `refuses_alike_dead_caster` skips those
   effects after the evasion check (`:663`); the blows check it after their
   land roll (`skills/instant.rs:597`) and `MagicalDamageMp` after
   `calcMagicAffected` (`instant.rs:396`), Java's order. EnergyDamage,
   MagicalDamageRange, Lethal and RealDamage have no such line and get none.
   Test: `skill_shield_tests::an_alike_dead_caster_lands_no_damage`.

2. **M: the skill shield roll blocked from every angle, said nothing, and
   missed NPC archers.** `Formulas.calcShldUse` (`Formulas.java:593`) returns
   0 for an attacker more than 60° off the target's facing unless the target
   is `PHYSICAL_SHIELD_ANGLE_ALL` (`:609`), raises the rate by 30 % for
   `attacker.getAttackType().isRanged()` (`:604`, the template type for an
   NPC), and messages a shielding player (`:631`). The port's
   `defence_after_shield` (physical family, blows, EnergyDamage) and
   `magical_attack_mp` passed `from_behind = false`, sent no message and read
   the ranged flag off the equipped weapon only; `magical_attack_range` used
   the melee FRONT/SIDE/BACK bands (a side attack was blocked). **F**: one
   `combat::roll_shield_use` (`combat/mod.rs:485`) for all of them, with
   `outside_shield_arc` (`:510`) measuring Java's 120° arc. Java takes
   `abs(direction - heading)` without wrapping, so a target facing 10° does
   not block an attacker at 350°; that is a Java bug (J), and the port
   measures around the circle. Tests:
   `skill_shield_tests::a_shield_only_blocks_inside_its_front_arc`,
   `a_skill_block_tells_the_blocker`, `an_npc_archer_counts_as_ranged_for_a_skill`.

3. **M: an NPC archer's physical skill used the melee formula.**
   `PhysicalDamage.java:145` takes `weaponMod` 70 and the `attack + power`
   ranged bonus from `effector.getAttackType()`; the port's `physical_attack`
   read the equipped weapon, which an NPC never has. `PhysicalDamageWeaponBonus`
   looked its bonus up the same way, so an NPC was always `FIST`. **F**: both
   use `ranged::attack_type` (`effects/damage.rs:897`, `effects/mod.rs:952`);
   the now-unused `ranged::attacker_is_ranged` is removed. Test:
   `skill_shield_tests::an_npc_archer_counts_as_ranged_for_a_skill`.

## FatalBlow / Backstab / SoulBlow

1. **V: a perfect block was not doubled.** `FatalBlow.java:88` and
   `Backstab.java:56` double whatever `calcBlowDamage` returned when
   `calcCrit` succeeds, the perfect block's 1 included. Port `instant.rs`
   `blow` skipped the doubling when the block was perfect, with a comment
   saying Java never reached the crit. **F**: the doubling no longer looks at
   the block (`instant.rs:648`). Test:
   `skill_shield_tests::a_perfect_block_still_doubles_a_fatal_blow`.

2. **M: CP soaked a Backstab.** `Backstab.java:61` calls
   `doAttack(damage, effected, skill, false, true, true, false)`;
   `directlyToHp = true`, so `PlayerStatus.reduceHp` skips the CP pool.
   The port's skill hit had no way to carry the flag. **F**: `DamageHit`
   and `SkillHit` carry `direct_to_hp` (`combat/damage.rs`, `effects/damage.rs:403`);
   `apply_skill_damage` builds one `DamageHit` and hands it to the new
   `combat::apply_attack_hit` (`combat/damage.rs:239`), and
   `apply_physical_damage` passes the flag to `player_receive_damage_ex`
   (`:540`). Only Backstab sets it (`instant.rs:676`). Test:
   `skill_shield_tests::a_backstab_skips_the_victims_cp`.

## Lethal

1. **M: the chance was truncated.** `Lethal.java:61` and `:79` compare
   `Rnd.get(100) < _fullLethal * chanceMultiplier` as `double`; the port cast
   the product to `i32` first, so a 5.5 % strike lost on a roll of 5. **F**:
   `instant.rs:799` and the half-kill line compare in `f64`. Test:
   `skills_tests::debuffs::a_fractional_lethal_chance_keeps_its_fraction`.

2. **M: any NPC lost its HP.** Java cuts HP only for
   `effected.isMonster() || effected.isSummon()` (`:71`, `:89`); the port
   cut it on every NPC, a guard included. **F**: `hp_target`
   (`instant.rs:745`). The caster still hears the strike, as in Java. Test:
   `skills_tests::debuffs::a_lethal_leaves_a_non_monster_npcs_hp_alone`.

3. **M: `canGiveDamage` not checked.** `Lethal.java:27` returns for a player
   caster whose access level has `giveDamage="false"`; the port said it was
   not modelled, but `AccessLevel::give_damage` exists. **F**: the gate opens
   `lethal` (`instant.rs:701`). Test:
   `skills_tests::debuffs::a_caster_without_give_damage_cannot_lethal`.

## MagicalDamageMp

1. **M: no `stopEffectsOnDamage`.** `MagicalDamageMp.java:82` ends the
   target's `removedOnDamage` effects once the drain is positive; the port did
   not, so a sleeping target slept through Mana Burn. **F**: `instant.rs:478`.

2. **M: the wrong failure roll.** `calcManaDam` (`Formulas.java:825`) makes
   **one** `calcMagicSuccess` roll after the perfect-block return, halves only
   for a player attacker, and says `DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC`
   to the caster and `C1_WEAKLY_RESISTED_C2_S_MAGIC` to a player target
   (`:864`, `:873`). The port ran `calcMagicDam`'s two-roll failure with its
   messages, rolled it even on a perfect block, and sent `M_CRITICAL` on a
   perfect block. **F**: `effects/support.rs:347` `roll_mana_failure`, called
   only when the block is not perfect (`instant.rs:434`); `M_CRITICAL` only
   off a perfect block. Test for both:
   `mana_drain_tests::a_resisted_mana_drain_rolls_once_and_wakes_its_target`.

## MagicalDamage family (calcMagicDam)

1. **M: the half-damage message.** Salvation's `calcMagicDam`
   (`Formulas.java:198`) sends `YOUR_ATTACK_HAS_FAILED` when the second roll
   halves the hit. The port sent 2280, `calcManaDam`'s line, carried over
   from an older chronicle. **F**: `effects/support.rs:301`; a drain keeps
   `DRAIN_WAS_ONLY_50_PERCENT_SUCCESSFUL`. Test:
   `skills_tests::damage::a_half_failed_nuke_says_the_attack_failed`.

## TriggerSkillByDamageReceived

1. **M: `hpPercent` compared a fraction.** `TriggerSkillByDamageReceived.java:71`
   reads `getCurrentHpPercent()`, which is `(int) (curHp * 100 / maxHp)`
   (`Creature.java:5239`); the port compared the unrounded share, so a bearer
   at 50.9 % failed an `hpPercent` of 50. **F**: `effects/triggers.rs:673`
   truncates. Test:
   `trigger_skill_tests::a_received_trigger_reads_the_hp_percent_as_an_int`.

## DispelByCategory / DispelBySlot / DispelBySlotProbability

1. **M: raids were dispelled.** All three open on `effected.isRaid()`
   (`DispelByCategory.java:29`, `DispelBySlot.java:39`,
   `DispelBySlotProbability.java:33`); none of the ports did. **F**:
   `effects/dispel.rs:94`, `instant.rs` `dispel_by_slot` and
   `dispel_by_slot_probability`. Test:
   `skills_tests::dispel::dispel_by_category::a_raid_boss_shrugs_off_every_dispel`.

2. **M: the Bane's rolls.** `DispelBySlotProbability.normalCancel` filters
   with `!irreplaceable && Rnd.get(100) < _rate && listed`, so every
   replaceable active effect spends a roll, listed or not; the port rolled
   only for listed types. It also walked passives, which Java keeps out of
   `_actives` (`EffectList.java:636`). **F**: `instant.rs:1856` rolls in
   Java's order and `buffs_on` (`:1747`) skips passives (DispelBySlot walks
   the same list). Test:
   `resist_tests::a_probability_dispel_rolls_for_unlisted_buffs_too`.

## DispelByCategory / StealAbnormal: canBeStolen

1. **M: protected buffs were taken.** `calcCancelStealEffects`
   (`Formulas.java:1109`, `:1128`) takes only `Skill.canBeStolen()` buffs:
   not debuff, not irreplaceable, not a hero or GM tree skill, not static
   (`magicType` 2) unless Caravan's Secret Medicine 2341, and dispellable
   (`Skill.java:1625`). The port checked `canBeDispelled` alone, so
   Cancellation and Steal took scroll, cooking and hero buffs. **F**:
   `effects/dispel.rs:191` `can_be_stolen` (the GM tree matched by id, where
   Java hashes id and level). Test:
   `skills_tests::dispel::dispel_by_category::cancellation_leaves_static_buffs_but_takes_caravans_medicine`.

## DefenceTrait

1. **M: a vulnerability vanished with a resistance.**
   `CreatureStat.removeDefenceTrait` (`CreatureStat.java:686`) forgets the
   trait only when the sum is exactly 0. The port dropped any sum at or below
   1e-9, so a negative remainder (the dist has 187 negative `DefenceTrait`
   values, e.g. `<HOLD>-11</HOLD>`) was lost when a resistance on top of it
   ended. **F**: `effects/traits.rs:523` drops only `|sum| < 1e-9`. Test:
   `resist_tests::a_vulnerability_outlives_the_resistance_on_top_of_it`.

## Compared and found matching

- **Triggers:** TriggerSkillByAvoid, ByDamageDealt (the crit equality, the
  skill/normal/reflect flags, weapon mask, chance roll), ByDeathBlow, ByKill,
  ByMagicType, BySkill, BySkillDamage; ByDamageReceived past `hpPercent`
  (attacker type, level window, min damage, the no-roll certain trigger, the
  caster choice by target type).
- **Damage:** HpDrain's drain share and heal; DeathLink's HP scaling;
  MagicalDamage's debuff and race modifiers; MagicalDamageByAbnormal(Slot);
  MagicalSoulDamage's soul mAtk scaling; MagicalAbnormalDispelDamage;
  PhysicalSoulDamage; PhysicalDamageSaveHp; PhysicalDamageHpLink;
  EnergyDamage's formula and charge spend; MagicalDamageRange's shield term
  (apart from finding 2 above); RealDamage; SoulBlow's soul boost; the order
  of terms in `calcMagicDam` and `calcManaDam`; `calcCrit` for physical
  skills; `calcBlowSuccess`; `calcBlowDamage`.
- **Dispel:** DispelAll, DispelBySlotMyself, DispelBySlot past `isRaid`
  (abnormal level, transform), `calcCancelSuccess`, StealAbnormal's gates and
  remaining-time copy, AbnormalTimeChange.
- **Traits:** AttackTrait's merge and unmerge; DefenceTrait's merge and the
  invulnerable (≥ 100) branch.

## Not reached

- **CancelReturn** (`CancelReturnConfig`, off by default) in DispelByCategory
  and DispelBySlotProbability: not ported.
- **ClassBalance** multipliers in the damage formulas: not ported.
- **RealDamage at 0 HP in the Olympiad:** the port's `player_do_die` ends the
  match; Java leaves the player standing at 0 HP. Left for the Olympiad audit.
- **Lethal's message to a summon caster:** Java's `effector.sendPacket` on a
  summon forwards to the owner; the port sends to player casters only.
- **StealAbnormal's effector identity** on the stolen copy, and
  `getBuffCount`'s hidden-buff subtraction: not checked.
- **AttackTrait with an `<amount>` key:** Java throws on load; the port merges
  a harmless NONE.
- **MagicalDamageRange and FatalBlow `power` with no default:** Java throws
  on a missing key; every dist skill sets it.
- **EnergyDamage `criticalChance` read with `getInt`:** every dist value is a
  whole number.
- **Shield rolls without a shield:** the port spends both rolls where Java
  returns before them (port-wide RNG shape, also on the swing).
- **The swing's shield arc** (`combat/attack.rs` `roll_landed_hit`) still uses
  the FRONT/SIDE/BACK bands; it is the auto-attack path, outside this batch.
- **Kept fixes:** AbnormalTimeChange (F28) and PhysicalDamageSaveHp (F33) keep
  their earlier deviations from Java's bugs.

## Added at merge

- **J, Giants Particle Dissolver (16626).** `DispelBySlotProbability` refuses
  every raid, and Helios is one, so in Java the dissolver item (47129), whose
  only use is to break Helios' Pranarach shield, never works. The port
  exempts that one skill from the raid refusal (`instant.rs`
  `dispel_by_slot_probability`); `helios_falls_in_three_forms` covers it.
