# Parity audit, round 8: stats and formulas (2026-12-23)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, read through `git show`.
Port = `crates/gameserver/src`. Java paths are under
`java/org/l2jmobius/gameserver/model/`.
Severity: V = visible in ordinary play, M = minor or edge case, J = Java's own bug (the port does
what Java means). **F** = fixed in this round.

Nothing was compiled or run while this audit was written. The main agent builds and tests after
merging.

## Units covered

- `stats/Formulas.java`, the arms PLAN S6 did not retranscribe: blow and lethal, reflect, counter,
  cancel and dispel, attack speed and cast time, shield block, fall damage, karma and PvP.
- All 29 `stats/finalizers/*`.
- `stats/BaseStat.java`, `stats/Stat.java`, `stats/IStatFunction.java`, `stats/TraitType.java`,
  `stats/BasicPropertyResist.java`.
- `actor/stat/CreatureStat.java`.

## 1. NPC magic critical rate was 0 (V)

Java `stats/finalizers/MCritRateFinalizer.java:38-48`: the base is `calcWeaponPlusBaseValue`,
which for an NPC is the template's `baseMCritRate`. `CreatureTemplate` defaults that to 5 and
`NpcData` never sets it. The result is `5 × WIT bonus × 10` per mille, followed by the buff
`mul`/`add`, and only a playable is capped. The port (`game_loop/npc/mod.rs`, `npc_combat_stats`)
hard-coded `m_crit_hit: 0.0`, so no monster, servitor or pet could land a magic crit, and an
NPC's `MagicCriticalRate` buffs did nothing.

**F**: `npc_base_m_crit_rate` (`game_loop/npc/mod.rs:213`) supplies the base.
`npc_finalized_stats` (`model/npc_stats.rs:144`) finalizes it with the buffs, capped for playables
at `MaxMCritRate + ADD_MAX_MAGIC_CRITICAL_RATE`. One existing test relied on the old 0 and could
fail about 1 run in 20: `servitor_tests/shots.rs` `a_spiritshot_doubles_a_summons_magic_damage`.
Its crit roll is now pinned.

## 2. NPC and summon magic accuracy and magic evasion were 0 (V)

Java `MAccuracyFinalizer.java:43` gives `sqrt(WIT)·3 + level·2` to every creature.
`MEvasionRateFinalizer.java:51-55`, NPC branch: the same value plus `(level−69)+2` above level 69,
capped at `MaxEvasion` for playables. The port set both to 0 for every NPC. A servitor's PvP magic
went through the magic-accuracy branch of `calcMagicSuccess` with 0 accuracy, and `PetSummonInfo`
showed 0.

**F**: new helpers `npc_base_magic_accuracy` and `npc_base_magic_evasion`
(`game_loop/npc/mod.rs:196-210`), finalized with the buffs in `npc_finalized_stats`.

## 3. NPC accuracy, evasion and attack speeds were rounded before the buffs (M)

Java `PAccuracyFinalizer`, `PEvasionRateFinalizer`, `PAttackSpeedFinalizer` and
`MAttackSpeedFinalizer` carry the fraction through `Stat.defaultValue`, and the `(int)` getters
truncate once at the end. The port rounded the unbuffed value with `.round()` and then applied the
buffs to the rounded integer. Example: DEX 21, level 85 gives 126.91 accuracy. Java uses 126; the
port used 127.

**F**: `npc_combat_stats` truncates. `npc_finalized_stats` finalizes from the unrounded bases
(`npc_base_accuracy` / `npc_base_evasion`, and the template speed × DEX/WIT bonus × champion) and
truncates last.

## 4. The NPC defence floor used the level-scaled base (M)

Java `PDefenseFinalizer.java:108` (`MDefenseFinalizer` is the same):
`max(base·mul + add, getTemplate().getBaseValue(stat, 0) × 0.2)`. The floor is the raw template
value. The port floored at a fifth of the level-scaled value, which is 1.74 times higher for a
level-85 mob, so heavy P.Def debuffs on high-level mobs stopped too early.

**F**: `model/npc_stats.rs:182-183` uses `t.base_p_def * 0.2` and `t.base_m_def * 0.2`.

## 5. NPC attack range did not go through its finalizer (M)

Java `PRangeFinalizer`: `Stat.defaultValue` over the template range. The port copied the template
range and ignored `PhysicalAttackRange` modifiers on NPCs, for example servitor range passives.

**F**: `npc_finalized_stats` finalizes `atk_range`.

## 6. Critical-rate percents compounded instead of adding (M)

Java `Stat.java:133`: `CRITICAL_RATE` is declared with `MathUtil::add` as its mul function. The
`CriticalRate` handler merges `amount / 100` in PER mode, so the stacked multiplier is
`1 + Σ amount/100`. With +30 % and +20 %, Java gives ×1.5 and the port gave ×1.56. This is visible
on crit-buff stacks.

**F**: `model/stat_finalize.rs:186`, a `Per` arm for `Stat::CriticalRate` that adds.

## 7. The mother-tree regen bonus was added after the level and CON/MEN factors (M)

Java `RegenHPFinalizer.java:139-159` and `RegenMPFinalizer.java` apply, in order: the residence
factors, then `baseValue += motherTreeBonus`, then the movement factor, then
`baseValue *= getLevelMod() × CON bonus` (MEN for MP). So the zone's +2 HP / +1 MP is scaled like
the rest of the rate. The port added the bare bonus after those factors.

**F**: `game_loop/stats/regen.rs` `player_hp_regen` (`:202`) and the MP path in `regen_player` (`:411`) follow Java's
order.

## 8. The ×1.5 siege-flag HP regen was missing (V)

Java `RegenHPFinalizer.java:72-76, 175-209`: a player regenerates HP ×1.5 when all of these hold:
- it is in a clan;
- it stands in the zone of a siege in progress;
- its clan is registered as an attacker;
- it is within `checkIfInRange(200, player, flag, true)` (3D, plus both collision radii) of one of
  its clan's headquarters flags.

The port had no such term.

**F**: `siege_regen_modifier` (`game_loop/stats/regen.rs:124`), folded into the residence HP
multiplier in `player_regen_inputs`.

## 9. A Mana Burst (`DC_MOD`) or HP-blocked target could have its cast broken (V)

Java `Formulas.java:439-468` `calcAtkBreak` returns false when:
- the target has `AbnormalType.DC_MOD` (Mana Burst 11068, "eliminates magic cancel during magic
  use");
- the target is HP-blocked;
- the target is channeling.

The port checked only that the cast was not yet launched (`game_loop/combat/damage.rs:1347`), so
Mana Burst did nothing against interruption.

**F**: `breakable` also requires no `DC_MOD` abnormal and no HP block. Channeling is already
covered, because a channel starts at the launch.

## 10. Time-to-hit ignored bows and dual weapons (V)

Java `Formulas.java:1500-1530` `calculateTimeToHit(totalAttackTime, attackType, twoHanded, secondHit)`:

| Weapon | When the hit lands |
|---|---|
| Bow or crossbow | 0.95 of the swing |
| Dual weapon | 0.2726 for the first hit, 0.6 for the second |
| Other two-handed | 0.735 |
| Other one-handed | 0.644 |

The port (`model/formulas/timing.rs`) had only the last two cases, for every weapon. Bow damage
landed too early, and both dual hits landed together at 0.735.

**F**: `calculate_time_to_hit` takes the attack type and `second_hit`.
- `game_loop/combat/attack.rs` schedules a dual swing's second hit at the second time.
- `game_loop/combat/intent.rs` (door swings) passes the attack type.

## 11. NPC and pet regen ignored HpRegen/MpRegen modifiers (M)

Java: both regen finalizers end in `Stat.defaultValue(creature, stat, baseValue)` for every
creature. The port's `npc_regen` returned the bare template or pet-row rate, so NPC regen buffs
and passives did nothing.

**F**: `npc_regen` (`game_loop/stats/regen.rs:580`) finalizes through the new `npc_modifiers`
(`model/npc_stats.rs:55`): template passives plus buffs.

## 12. The summon run-speed cap applied only to pets (M)

Java `SpeedFinalizer.java:66`: every summon is held to `[1, MaxRunSpeedSummon]` (350). The port
clamped only pets, in `game_loop/servitor/stats.rs`, so a hasted servitor could pass 350.

**F**: the clamp moved into the shared `npc_finalized_stats` speed closure for every playable NPC.
The pet-only clamp was removed (comment at `game_loop/servitor/stats.rs:210`).

## 13. NPC shields never blocked (M)

Java `Formulas.java:593-596` `calcShldUse` accepts any non-sigil `Armor` in the target's secondary
weapon slot, which for an NPC is the template's left-hand item. The rates come from
`SHIELD_DEFENCE(_RATE)`, whose base for a non-playable is the template's `baseShldDef` /
`baseShldRate` (`<defence shield shieldRate>`). On the dist, 209 templates declare a `shieldRate`.
The port did not parse those attributes, and `combat::shield_stats` returned no shield for
anything without a player's `BaseStats`.

**F**:
- `data/npc_data.rs` parses `shield` / `shieldRate` into `base_shld_def` / `base_shld_rate`.
- `npc_shield_stats` (`game_loop/combat/mod.rs:587`) checks the left-hand item: an armour piece
  that is not a sigil. The rate is scaled by the template's CON bonus, like a player's.

## Left as they are

- **NPC cast break on hit (M, not this unit).** Java `Creature.java:5075` runs `calcAtkBreak` for
  every non-raid target. The port has the break only on the player-damage path, so a casting NPC
  is never interrupted by damage. This belongs to `Creature.doAttack`, which another agent audits
  this round, so it was not changed here.
- **BasicPropertyResist window (J).** `BasicPropertyResist.increaseResistLevel` sets the
  15-second end time only when a chain starts; a later debuff just increments the level. The
  field's comment says the window is "15 seconds after last mesmerizing debuff", and the port
  refreshes the end time on each landed debuff. That follows the stated intent, so it is kept.
- **Fixed values (M, admin only).** A `CreatureStat` fixed value skips `validateValue` in Java.
  The port's callers clamp after `finalize`. Only admin commands set fixed values.
- **Counter attack with damage ≤ 0 (M).** It returns before the messages. The case cannot come up
  with dist data.
- **Pet defence floor (M).** Java floors a pet's defence at its NPC template base × 0.2. The port
  uses the pet row's base. Both are far below any reachable debuffed value.
- **NPC regen and raids (M).** `npc_regen` decides "raid" from the template type name, not from
  the instance's raid flag, so a raid minion uses the normal multiplier. Both multipliers are 1 on
  this dist, so there is no effect.
- **NPC move-type regen term.** NPCs carry no `StatByMoveType` skills on the dist.
- **Rnd consumption.** Counter and reflect skip their roll when the chance is ≤ 0, where Java
  still consumes it. This does not change any outcome.
- **Cancel duration.** Cancel uses the skill's `abnormal_time` rather than the `BuffInfo` time.
  That is round-7 territory and not changed here.
- **Karma for summons.** An earlier J fix is kept.

## Compared and found matching

- `BaseStatFinalizer` (clamp 1..200); `BaseStat` bonus lookups (value < 1 → 1.0).
- `MaxHpFinalizer`, `MaxMpFinalizer`, `MaxCpFinalizer`.
- `PAttackFinalizer`, `MAttackFinalizer` (the 2.2072 power), and player `PDefenseFinalizer` /
  `MDefenseFinalizer` (body-part bonuses, the 0.5 mul floor).
- `PAttackSpeedFinalizer`, `MAttackSpeedFinalizer` (0.7 floor, caps).
- `PCriticalRateFinalizer`, `MCritRateFinalizer` (player), `PSkillCritRateFinalizer`.
- Player `PAccuracyFinalizer`, `MAccuracyFinalizer`, `PEvasionRateFinalizer`,
  `MEvasionRateFinalizer`, including the level ladders and the enchant bonus.
- `SpeedFinalizer` (player, swamp), `PRangeFinalizer` (player), `RandomDamageFinalizer`.
- `ShieldDefenceFinalizer` / `ShieldDefenceRateFinalizer` (player), `ShotsBonusFinalizer`,
  `AttributeFinalizer`.
- `RegenCPFinalizer`, and the castle, fort and clan-hall branches of the HP/MP regen finalizers.
- `IStatFunction` enchant tables and `calcWeaponPlusBaseValue` / `calcEnchantBodyPart`.
- `Stat` mul/add merge functions (other than `CRITICAL_RATE`, fixed above) and
  `Stat.defaultValue`.
- `TraitType` enum and groups, and the `calc*Trait` arms (round 7).
- `CreatureStat` `resetStats` (mul 1, add 0), `getValue`, the trait tables (attack 1 / defence 0
  defaults), and the position and move-type maps.
- `Formulas`:
  - `calcHitMiss` (int truncation equivalent), `calcShldUse` (player), `calcBlowDamage`,
    `calcBlowSuccess`.
  - `calcAtkSpd`, `calcAtkSpdMultiplier`, `calcMAtkSpdMultiplier`, `calcSkillTimeFactor`,
    `calcSkillCancelTime`, `calculateTimeBetweenAttacks`, `calculateReuseTime`.
  - `calcBuffDebuffReflection`, `calcFallDam`, `calculateKarmaLost`, `calculateKarmaGain`,
    `calcCancel` (round 7), and the `calcAtkBreak` rate math.
  - `getBasicPropertyResistBonus` (1 / 0.6 / 0.3 / 0).

## Not reached

- Transform base values for accuracy and evasion, and `calcAtkSpdMultiplier` under a transform.
- `ADD_MAX_PHYSICAL_CRITICAL_RATE`: not in the port, and no dist skill uses it.
- `SPEED_LIMIT`: no dist skill uses it.
- The Olympiad enchant limits: all -1 on the dist.
- `VampiricChanceFinalizer`, `MpVampiricChanceFinalizer`, and `Formulas.calcLethal`: not
  compared line by line.
