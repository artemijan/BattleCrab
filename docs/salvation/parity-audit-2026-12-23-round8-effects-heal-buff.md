# Parity audit 8: heal, restore, buff and over-time effects

Java = L2J_Mobius 368d1d560b0,
`L2J_Mobius_05.0_Salvation/dist/game/data/scripts/handlers/skill/effects/`,
with `Player.java`, `LocationUtil.java`, `SystemMessageId.java` and
`SkillData`'s `getSkill` for the helpers they call. Port =
`crates/gameserver/src/`. Severity: V visible in ordinary play, M minor/edge,
J Java's own bug (the port does what Java means).

**Effects covered (46).** Batch 3 of `coverage/scripts-handlers.md`:

- Heals, restores, buffs (`build/support.rs`, 32): AbsorbDamage,
  AddPcCafePoints, AddTeleportBookmarkSlot, AttackBehind, CallTargetParty,
  CheatDeath, Cp, CpHeal, CpHealPercent, CreateCommonItem,
  DetectHiddenObjects, Feed, FlipBlock, GiveItemByExp, Heal, HealEffect,
  HealPercent, Hp, HpByLevel, HpCpHeal, HpCpHealCritical, ManaHeal,
  ManaHealByLevel, ManaHealPercent, Mp, ProtectDeathPenalty, RebalanceHP,
  Recovery, RemoveEquipPenalty, Restoration, RestorationRandom,
  TeleportToPlayer.
- Over-time (`build/ticks.rs`, 11): CallSkillOnActionTime, ChameleonRest,
  DamOverTime, DamOverTimePercent, HealOverTime, MagicalDamageOverTime,
  ManaDamOverTime, ManaHealOverTime, Relax, SkillTurningOverTime, Synergy.
- The three `support.rs` effects earlier audits left "Not reached":
  ChangeFishingMastery, RebalanceHPSummon, SacrificeSummon.

Every handler was read line by line against its port: the parameters and
their defaults, the opening gates, the heal arithmetic (shot terms,
`HEAL_EFFECT`/`_ADD`, the crit, the recoverable caps, the int truncations),
who gets which system message with which parameters, the tick bodies and
their `return` values, and the item grants. Findings: **1 V, 14 M, 1 J**, all
fixed. Nothing was compiled or run in this round; the tests named below are
new and unrun.

## Heal

1. **M: no opening gate.** `Heal.java:73` returns for `effected.isDead() ||
   isDoor() || isHpBlocked()`. The port's `instant::heal` had none: a dead
   player took HP back, and a target under an HP block (`DamageBlock`
   `block_hp`) was healed. **F**: `instant::heal_refused` (`instant.rs:1742`)
   is that gate; `heal` (`:1458`) opens with it, and `hp_cp_heal`,
   `restore_cp` (CpHeal/CpHealPercent), `vitals::cp` and `hp_effect_refused`
   (Hp/HealPercent, plus `isRaid`) now share it instead of each spelling it.
   Test: `abnormal_tests::vitals::a_dead_target_takes_no_heal`.

2. **M: an NPC's or summon's heal named its caster.** `Heal.java:149`
   sends `S2_HP_HAS_BEEN_RESTORED_BY_C1` only for `effector.isPlayer() &&
   effector != effected`; any other effector's heal reads as the plain
   `S1_HP_HAS_BEEN_RESTORED`. The port named every other effector (a healing
   servitor's owner read "… restored by Unicorn"). HealPercent and Hp do name
   any other effector (`effector.getObjectId() != effected.getObjectId()`),
   and still do. **F**: `notify_heal` takes a `HealLine` (`instant.rs:1202`);
   `heal` picks it, `restored_line` (`:1209`) serves HealPercent and Hp.

3. **M: Cubic Heal's line.** `Heal.java:143`: for skill 4051 the healed
   player reads `REJUVENATING_HP` (id 25) instead of a count. The port had no
   such branch, nor the id. **F**: `sm_ids::REJUVENATING_HP = 25` (checked
   against `SystemMessageId.java:125`) and the `HealLine::Rejuvenating` arm.
   Test (with 2 and 3):
   `abnormal_tests::vitals::an_npc_heal_reads_as_a_plain_restore_and_cubic_heal_rejuvenates`.

4. **M: the effector's name went out as a pc name.** Java writes it with
   `addString` (parameter type 0, text) in Heal, HealPercent, Hp and HpCpHeal;
   the port used `SmParam::PlayerName` (type 12) there, while CpHeal already
   used text. **F**: `SmParam::Text` in `notify_heal` and both `hp_cp_heal`
   lines.

Compared and matching: `power` default 0; the potion bonus ahead of the shot
terms; `calc_heal`'s three caster arms and the weapon-grade start; the order
`HEAL_EFFECT` × then `HEAL_EFFECT_ADD` + then ×3 crit with `M_CRITICAL` and
both `ExMagicAttackInfo` popups; the clamp to `getMaxRecoverableHp()`; the
FACEOFF skip at the dispatch.

## HealPercent, Hp

Compared and matching: the five-way gate with `isRaid`; `power == 100` as the
full pool; `HEAL_EFFECT` applied only above 1 and `HEAL_EFFECT_ADD` only above
0, and only for a positive amount; Hp's `int basicAmount` with the truncating
`+=` and the int `PER` division; the negative branch as `reduceCurrentHp`
plus the caster's damage line; the message sent even for 0. Only finding 4
applied.

## HpByLevel

5. **M: silent at full HP, and the pool took a truncated sum.**
   `HpByLevel.java:38` sets HP to `absorb` (the untruncated `cur + power`,
   capped at `getMaxHp()`) and always sends `S1_HP_HAS_BEEN_RESTORED` with
   `(int) (absorb - cur)`, 0 included. The port added the truncated count
   and returned early when it was 0, so a full-HP Life Scavenge said nothing.
   **F**: `vitals::hp_by_level` (`vitals.rs:347`). Test:
   `abnormal_tests::vitals::hp_by_level_at_full_hp_still_reports`.

## Cp

6. **V: no message at all.** `Cp.java:57`: a change of zero or more tells
   the effected `S2_CP_HAS_BEEN_RESTORED_BY_C1` (any other effector, named)
   or `S1_CP_HAS_BEEN_RESTORED`; a loss is silent. The port's `vitals::cp`
   never messaged, so a CP Potion (2166), the Elixirs of CP and Ritual of Life
   restored CP without a word. **F**: `vitals::cp` (`vitals.rs:395`) takes the
   caster and sends the line for a gain.

7. **M: `PER` in floating point.** Java computes `(getMaxCp() *
   basicAmount) / 100` in ints. With 999 max CP, Touch of Death's `-50 PER`
   is −499 in Java and was −499.5 here. **F**: the same int arithmetic. Test
   (6 and 7): `abnormal_tests::vitals::a_cp_change_reports_a_gain_and_truncates_a_percent`.

## CpHeal, CpHealPercent, HpCpHeal, HpCpHealCritical

Compared and matching: the three-way gate (now `heal_refused`); the potion
`ADDITIONAL_POTION_CP`; the clamp `max(min(amount, maxRecCp − cur), 0)`; the
line sent even for 0. HpCpHeal: the shared heal tail, the crit forced by
`HPCPHEAL_CRITICAL` under `isMagic()`, the HP part clamped to
`getMaxRecoverableHp()` and the remainder spilled into CP, the potion bonuses
trimmed to each cap and sent only with a non-zero part, the HP line naming
only a player effector and the CP line any other one, the closing
`broadcastStatusUpdate`. HpCpHealCritical is the flag alone.

## ManaHeal, ManaHealByLevel, ManaHealPercent, Mp

8. **M: a static ManaHeal took `MANA_CHARGE`.** `ManaHeal.java:45` skips
   the recipient's `MANA_CHARGE` for `skill.isStatic()`. The port assumed no
   ManaHeal skill is static; the Mana Potion (26030), Fantasy Mana Potion
   (22743) and Stone of Mana (2793) are `isMagic 2`, so Higher Mana Gain's
   flat bonus rode on them. **F**: `ManaHealKind::Flat` (`vitals.rs:279`)
   checks `skill.is_static()`. Test:
   `abnormal_tests::vitals::a_static_mana_heal_skips_mana_charge`.

9. **M: a negative `Mp` restored 0.** `Mp.java:68`: a negative amount goes
   to `reduceCurrentMp(-amount)` without a message. Drain (4218, `-274`),
   Destruction of the Soul (5863, 14403) and HP/MP Drain (6689) carry
   one; the port clamped it to 0 and said "0 MP has been restored". **F**:
   `vitals::mp_restore` (`vitals.rs:307`) drains through `spend_mp` and
   broadcasts. Test: `abnormal_tests::vitals::a_negative_mp_amount_drains_mp`.

10. **M: `Mp`'s `PER` in floating point.** As 7: `(getMaxMp() *
    basicAmount) / 100` in ints. **F**: in `mp_restore`.

11. **M: no door in the MP gate.** All four open with `isDead() || isDoor()
    || isMpBlocked()`; `restore_mp` had no door term (unreachable: no door
    holds MP). **F**: `mp_effect_refused` (`vitals.rs:111`), used by
    `restore_mp` and `mp_restore`.

Compared and matching: ManaHealByLevel's `MANA_CHARGE` then the level ladder
(`recharge_level_penalty` is the ladder exactly) and no static check;
ManaHealPercent's `power == 100` and its missing FACEOFF check; the overheal
clamps to `getMaxRecoverableMp()`; the self/other lines.

## RebalanceHP, RebalanceHPSummon

12. **M: Balance Life measured its range from the centres.**
    `LocationUtil.checkIfInRange(range, effector, member, true)` widens the
    range by both collision radii (`LocationUtil.java:168`). RebalanceHPSummon
    used `within_3d_collision`; RebalanceHP used a bare point distance, so a
    member on the edge of 1000 was left out. **F**: `rebalance_party_hp`
    uses `within_3d_collision` too (`vitals.rs:152`).

Compared and matching: the player and party gates; each member, pet and
servitor alive and in range, in both passes; `percent = cur / full`; the
heal-direction cap (keep HP above the recoverable cap, else clamp to it) and
the unconditional write for a loss; RebalanceHPSummon's servitors plus the
effector. The carriers (1335, 11762, 26120, 27351, 28084, 28096, 11299) all
have `affectRange 1000`.

## SacrificeSummon, CallTargetParty, TeleportToPlayer

Compared and matching. SacrificeSummon: `canStart` wants a summon effected;
each of the effector's servitors dies by its own hand; the effector reads
`YOUR_SERVITOR_HAS_VANISHED…`. CallTargetParty: a player effected with a
party; every other member gated by `checkSummonTargetStatus` (which refuses
the effector itself) and teleported to the effected. TeleportToPlayer: the
effector's player target, the same gate (the port's `isOnEvent` term is
F40's deliberate fix, kept), then the effector moves.

## CheatDeath, AbsorbDamage

13. **J: CheatDeath's percent legs.** `CheatDeath.java:105`:
    `getMaxRecoverableHp() * (_hpPercent / 100)` divides two ints, so any
    share under 100 is 0. The Phoenix Cubic (10042) carries 70 % for HP, MP
    and CP, and in Java it saves its owner at 0 HP, 0 MP, 0 CP. The port had
    copied that. **F**: `triggers::cheat_death` (`triggers.rs:981`) takes
    `max × pct / 100`. Test:
    `absorb_damage_tests::a_partial_cheat_death_restores_its_share`.

Compared and matching: the six `-1` defaults, `removed` true by default, the
`id[,level]` trigger list; the fixed legs' `> 0` / `> -1` thresholds; the
trigger casts on the player; the removal unless passive. AbsorbDamage: `DIFF`
pool keyed by object, damage past the pool goes through and an empty pool
ends the buff; `PER` cuts by the percentage; both skip DoT ticks; the
listener ends with the buff.

## Restoration, RestorationRandom, GiveItemByExp, CreateCommonItem

14. **M: RestorationRandom ignored `RateExtractable`.**
    `RestorationRandom.java:73`: `itemCount = (long) (count *
    RATE_EXTRACTABLE)`. The port granted the raw count; the config was
    parsed and read nowhere. 1 on this dist, so invisible until changed.
    **F**: `give_item_random` (`support.rs:107`). Test:
    `items_tests::granting::give_item_random_scales_counts_by_rate_extractable`.

Compared and matching: Restoration's playable gate, the
`THERE_WAS_NOTHING_FOUND_INSIDE` refusal for a bad id or count (all 237
carriers name both), the enchant only above 0; RestorationRandom's single
`100 × nextDouble()` against cumulative `[from, from + chance]` slices, the
inclusive `Rnd.get(min, max)` enchant per created item, the three obtained
lines. GiveItemByExp: one tally per player shared by every carrier, reset on
reaching `exp`, cleared on exit, gains below 1 ignored. CreateCommonItem and
CreateItem set the craft level to `value`, equal to the skill level on this
dist (read off the skill book, R2).

## Over-time effects

15. **M: an enchanted aura pulsed the plain pulse.**
    `CallSkillOnActionTime.java:33` holds `SkillHolder(skillId, skillLevel,
    skillSubLevel)`. The four knight auras (Paladin's 10108, Avenger's 10109,
    Guardian 10110, Templar's 10111) set `skillSubLevel` to `{1000 +
    subIndex}` / `{2000 + subIndex}`, so an enchanted aura pulses the
    enchanted pulse. The port did not read the param and always pulsed
    sub-level 0. **F**: `SkillEffect::CallSkillOnActionTime` carries
    `skill_sub_level` (parsed in `build/ticks.rs:114`), and
    `call_skill_on_action_time` (`triggers.rs:1184`) resolves it through
    `skill_variant`, Java's `getSkill(id, level, subLevel)`. Test:
    `affect_tests::an_enchanted_aura_pulses_the_enchanted_pulse`.

16. **M: ChameleonRest stopped a non-toggle on empty MP.**
    `ChameleonRest.java:47` returns `false` when the tick costs more than the
    MP left, and `BuffInfo` honours that only for a toggle; the port expired
    the buff whatever it was. Both carriers (296, 39102) are toggles, so this
    was unreachable. **F**: `deactivate_toggle |= is_toggle` (`ticks.rs`).

Compared and matching: `HealOverTime`'s dead/door stop, the
`getMaxRecoverableHp()` ceiling, the two asymmetric early outs (the drain one
never fires, as in Java), the potion `/ ticks` share, the floor at 1 for a
drain, `ExRegenMax` on start for an `HP_RECOVER` player with the positive
potion share; `ManaHealOverTime`'s `return true` early outs (no toggle stop);
`ManaDamOverTime`'s toggle-only stop with its message and the 0-floored
`reduceCurrentMp`; `Relax`'s sitting stop, the `cur + 1 > maxRecoverableHp`
toggle stop with its own message, the MP stop, and both rests seating the
holder on start; `DamOverTime`/`DamOverTimePercent`/`MagicalDamageOverTime`'s
`cur − 1` threshold, the toggle cancel with `YOUR_SKILL_HAS_BEEN_CANCELED…`,
the `canKill` clamp and the `≤ 1 HP` skip, `doAttack` as a DoT; the
`DamOverTime` magic-crit ×10 burst on a landed non-toggle magic DoT;
`MagicalDamageOverTime`'s `calcMagicDam` without shots or crit;
`CallSkillOnActionTime`'s dead-effector stop, the synergy self-application,
the per-creature `getTarget` and `triggerCast`, the `onStart` strip and block
of the pulsed abnormal type; `Synergy`'s required/optional slot counts, the
`min(count − 1, scaleTo)` level, the stop when the held buff's abnormal level
is not `count − 1`, the stop below `minSlot`; `SkillTurningOverTime`'s
self/raid refusal and the `staticChance` split. `ticks` is `getTicks() ×
EffectTickRatio / 1000` as Java's `getTicksMultiplier`. The parsers require
`power`/`ticks` where Java's defaults differ (HealOverTime, ManaHealOverTime,
Relax, ChameleonRest, ManaDamOverTime default `power` to 0); every carrier on
this dist names both, so nothing is lost.

## Compared and found matching

- **HealEffect**: `AbstractStatEffect(HEAL_EFFECT, HEAL_EFFECT_ADD)`, `PER`
  to the multiplier, `DIFF` to the addend (`stat_mod_by_mode`).
- **AddPcCafePoints**: player only; `setPcCafePoints` capped at
  `PC_CAFE_MAX_POINTS`; `YOU_EARNED_S1_PA_POINT_S` with the amount. Java's
  `ExPCCafePointInfo(currentPoints, upgradePoints, 1)` passes the old total
  as the points and the new total as the change (J); the port sends the new
  total and the amount, which is what the packet means.
- **AddTeleportBookmarkSlot**: player only, `setBookMarkSlot` (with its
  `ExGetBookMarkInfo`) then the slots-increased line.
- **Feed**: the pet branch (`normal × PetFoodRate`, through
  `servitor::feeding`) and the mounted player's `wyvern`/`ride` branch.
- **FlipBlock**: a Block effected and a player effector in an arena, the team
  and colour pairs, then `changeColor`.
- **Recovery**: a player's Shilen's Breath drops one level.
- **AttackBehind, ProtectDeathPenalty, HpCpHealCritical, ChangeFishingMastery**:
  flags or empty bodies, as in Java; `PROTECT_DEATH_PENALTY` is read by
  `shilens_breath`, `ATTACK_BEHIND` by nothing in Java either.
- **RemoveEquipPenalty**: the Expertise passive's `grade` table is D…R99 for
  levels 1…10, the same ladder `expertise_level` reads off the skill level.
- **DetectHiddenObjects**: reveals a `stealth` door; no door in
  `DoorData.xml` is stealth, so there is nothing to reveal.
- Java's `PLAYER_HEALING_SKILL_MULTIPLIERS` term in Heal/HpCpHeal (which would
  throw for a summon effector, `asPlayer()`): every entry is 1 on this dist,
  so the port's 1 is the same number.

## Not reached

- Restoration on a **pet** effected (`effected.getInventory().addItem` plus
  `PetItemList`): no item that carries Restoration is usable by a pet here;
  the port grants to the effected's own inventory only.
- RestorationRandom's per-`Item` aggregation of the obtained lines (two
  entries of one stackable item in one group read as one line in Java, two
  here): no group on this dist lists an item twice.
- Relax's and ChameleonRest's NPC branch (`setIntention(REST)`): no NPC
  carries either.
- The `Heal` magic-crit roll is taken for every skill (round 7's note on the
  single per-cast roll); its order against other rolls was not re-audited.
