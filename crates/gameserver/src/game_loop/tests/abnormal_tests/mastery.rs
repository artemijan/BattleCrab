//! Skill mastery: the cooldown it collapses, the duration it doubles, and
//! the continuous chance it rolls.

use super::*;
use commons::number::ToNumber;

/// `SkillMastery` (330 STR / 331 INT) + `SkillMasteryRate` (Focus Skill
/// Mastery 334): a chance for a cast's cooldown to collapse to 100 ms,
/// announced with "A skill is ready to be used again".
///
/// The chance is `BaseStat` bonus × rate against `Rnd.nextDouble() * 100`, a
/// **continuous** draw: `roll(100) < chance`, the shape the port used, rounds
/// every fractional chance up, and off a per-point curve nearly all are.
///
/// The stat stores the **`BaseStat` ordinal**, not a magnitude, and Java's enum
/// order (`STR, INT, DEX, …`) differs from this port's (`Str, Dex, Con, Int, …`)
/// — copying Java's number across would make Skill Mastery 331 read DEX instead
/// of INT. Asserted by driving both stats.
#[test]
fn skill_mastery_rolls_a_continuous_chance_off_the_stat_it_names() {
    use data::model::components::stats::{BaseStats, StatModifiers};
    use data::model::stats::BaseStat;
    const RATE: f64 = 10.0;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    // `calcSkillMastery` draws `roll_f64() * 100`, and `roll_f64` quantizes a
    // forced value by 1e-6: a percentage is forced as itself × 10,000.
    let fires = |world: &mut World, stat: BaseStat, rate: f64, percent: f64| {
        set_add_modifier(world, CASTER, Stat::SkillMastery, f64::from(stat as i32));
        set_mul_modifier(world, CASTER, Stat::SkillMasteryRate, rate);
        world.clear_forced_rolls();
        world.force_roll((percent * 10_000.0).to_i32());
        effects::rolls::calc_skill_mastery(world, CASTER)
    };

    // The stub table answers 1.0 for every stat, so the rate *is* the chance.
    for (percent, expected) in [(30.4, true), (30.6, false)] {
        assert_eq!(
            fires(&mut world, BaseStat::Int, 30.5, percent),
            expected,
            "{percent} % against 30.5 %: an integer roll cannot tell these apart"
        );
    }

    // The **real** `statBonus` table and a lopsided spread make "which
    // BaseStat" observable, with a roll halfway between the two chances.
    world.data.stat_bonus = data::StatBonus::load_from(data::DIST_GAME).into();
    let base = world.comp_mut::<BaseStats>(CASTER);
    (base.int_, base.dex) = (99, 1);
    let int_chance = world.data.stat_bonus.bonus(BaseStat::Int, 99) * RATE;
    let dex_chance = world.data.stat_bonus.bonus(BaseStat::Dex, 1) * RATE;
    assert!(
        int_chance > dex_chance + 2.0,
        "the fixture has to separate the two stats: INT {int_chance}, DEX {dex_chance}"
    );
    let between = f64::midpoint(int_chance, dex_chance);
    assert!(fires(&mut world, BaseStat::Int, RATE, between), "INT 99");
    assert!(
        !fires(&mut world, BaseStat::Dex, RATE, between),
        "DEX 1 does not — so the ordinal really selects the stat"
    );

    // With no `SKILL_MASTERY` at all there is no proc, whatever the rate.
    let mods = world.comp_mut::<StatModifiers>(CASTER);
    mods.add.remove(&Stat::SkillMastery);
    world.clear_forced_rolls();
    world.force_roll(0);
    assert!(
        !effects::rolls::calc_skill_mastery(&mut world, CASTER),
        "Java's `getAdd(SKILL_MASTERY, -1) == -1` bail"
    );
}

/// `calcEffectSuccess` is gated on **`activateRate != -1` alone**, not on
/// `isBad()`:
///
/// ```java
/// // Skill.applyEffects
/// addContinuousEffects = !passive && (isToggle() || (isContinuous() && Formulas.calcEffectSuccess(effector, effected, this)));
/// // Formulas.calcEffectSuccess
/// if (activateRate == -1) return true;
/// ```
///
/// Veil (106) sits in the gap an `isBad()` gate opens: a debuff with an
/// `activateRate` and no `<effectPoint>`.
#[test]
fn a_continuous_skill_rolls_to_land_even_when_its_effect_point_is_not_negative() {
    const TARGET: i32 = 4713;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _t = ingame_caster(&mut world, 2, TARGET, 0, 0);

    // Veil's shape: activateRate 70, no lvlBonusRate, effectPoint absent (0).
    let mut veil = cc_skill(106, SkillEffect::Passive, "TURN_PASSIVE");
    veil.effect_point = 0;
    veil.is_debuff = true;
    veil.activate_rate = 70;
    veil.lvl_bonus_rate = 0;
    veil.magic_level = 40;
    veil.abnormal_time = 120;
    assert!(!veil.is_bad(), "an `isBad()` gate would skip its roll");
    world.data.skill_data.insert_for_test(veil.clone());

    // `baseMod = (magicLevel - targetLevel + 3) * 0 + 70 + 30 = 100`, clamped to
    // the config ceiling of 90. Java resists on `finalRate <= Rnd.get(100)`.
    world.clear_forced_rolls();
    world.force_roll(89);
    assert!(
        effects::apply_continuous_effects(&mut world, CASTER, TARGET, &veil, None),
        "89 < 90 — it lands"
    );
    world.clear_forced_rolls();
    world.force_roll(90);
    assert!(
        !effects::apply_continuous_effects(&mut world, CASTER, TARGET, &veil, None),
        "90 is not below 90 — resisted, which an `isBad()` gate would never allow"
    );

    // The `-1` sentinel still short-circuits, and consumes no roll.
    let mut always = veil.clone();
    always.activate_rate = -1;
    world.clear_forced_rolls();
    world.force_roll(0);
    assert!(
        effects::apply_continuous_effects(&mut world, CASTER, TARGET, &always, None),
        "`activateRate == -1` returns true before any roll"
    );
}

/// `Heal.instant` asks **`isPlayer() && isMageClass()`**, not "is it a player":
///
/// ```java
/// if (((sps || bss) && (effector.isPlayer() && effector.getActingPlayer().isMageClass())) || effector.isSummon())
/// {
///     staticShotBonus = skill.getMpConsume();   // ← the mage arm's whole point
///     mAtkMul = bss ? 4 * shotsBonus : 2 * shotsBonus;
/// }
/// ```
///
/// A **fighter** with a spiritshot charged falls through to the grade arm and
/// gets no static bonus at all. The port had stood `isPlayer()` in for the
/// class test, which handed every fighter the mage's `mpConsume` bonus.
///
/// `MAGE_GROUP` is `ClassId.isMage()` exactly for every id this chronicle can
/// reach — the two sets differ only at ids ≥ 143 (Ertheia and the awakened
/// classes), which no character here holds.
#[test]
fn only_a_mage_class_gets_the_spiritshot_heal_bonus() {
    const MP_CONSUME: i32 = 200;
    // 15 = cleric, 1 = warrior — one on each side of `MAGE_GROUP`.
    const CLERIC: i32 = 15;
    const WARRIOR: i32 = 1;

    let (mut world, _db, _l) = cc2_world();
    // The **real** `CategoryData.xml`: the claim under test is that its
    // `MAGE_GROUP` is Java's per-`ClassId` `isMage` flag, so a stub category
    // would assert nothing.
    world.data.categories = data::CategoryData::load_from(data::DIST_GAME).into();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    assert!(
        world.data.categories.contains("MAGE_GROUP", CLERIC)
            && !world.data.categories.contains("MAGE_GROUP", WARRIOR),
        "the fixture's two class ids have to straddle the category"
    );

    let mut heal = cc_skill(9393, SkillEffect::Heal { power: 10.0 }, "NONE");
    heal.effect_point = 100;
    heal.is_debuff = false;
    heal.magic_type = 1;
    heal.mp_consume = MP_CONSUME;
    world.data.skill_data.insert_for_test(heal);

    let healed_as = |world: &mut World, class_id: i32| -> f64 {
        if let Some(p) = world.objects.get_component_mut::<model::Player>(&CASTER) {
            p.class_id = class_id;
            p.charge_shot(data::model::ShotType::Spiritshots);
        }
        set_hp_pool(world, CASTER, 1.0, 100_000);
        land(world, CASTER, CASTER, 9393);
        hp(world, CASTER) - 1.0
    };

    let mage = healed_as(&mut world, CLERIC);
    let fighter = healed_as(&mut world, WARRIOR);
    // Both arms reach `mAtkMul = 2` (the grade arm's `1 + 1`, the mage arm's
    // `2 · shotsBonus` with an unenchanted weapon), so the sqrt terms cancel and
    // the whole difference is the static bonus.
    assert!(
        (mage - fighter - f64::from(MP_CONSUME)).abs() < 1e-6,
        "the mage's spiritshot is worth exactly the skill's mpConsume more \
         ({mage} vs {fighter})"
    );
}

/// `Formulas.calcEffectAbnormalTime` — a **Skill Mastery proc doubles a buff's
/// duration**, and does so on a roll entirely separate from the one that
/// collapses the cooldown.
///
/// ```java
/// // BuffInfo(…) constructor
/// _abnormalTime = Formulas.calcEffectAbnormalTime(effector, effected, skill);
/// // Formulas
/// int time = … skill.getAbnormalTime();
/// if (!skill.isStatic() && calcSkillMastery(caster, skill)) time *= 2;
/// ```
///
/// The cooldown proc (`apply_reuse`) is gated to `operateType A1`, which
/// excludes every buff; this one is gated only on `isStatic()`. That difference
/// is the mechanic: an Eva's Saint who learns Skill Mastery 331 at 77 rolls it
/// on each buff they land and sometimes gets twice the duration.
#[test]
fn skill_mastery_doubles_a_buffs_duration() {
    use data::model::skill::effects::StatModifierEffect;
    use data::model::stats::{BaseStat, Stat, StatModifierType};

    const TARGET: i32 = 4711;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _t = ingame_caster(&mut world, 2, TARGET, 0, 0);

    let skill = Skill {
        id: 1085,
        level: 1,
        abnormal_type: "MAGIC_ATTACK_UP".into(),
        abnormal_time: 1200,
        // Not `isStatic()` — `magicType == 2` is what would exempt it.
        magic_type: 1,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::MagicalAttack,
            mode: StatModifierType::Diff,
            amount: 25.0,
            ..Default::default()
        })],
        ..Default::default()
    };

    world.data.skill_data.insert_for_test(skill.clone());

    let duration = |world: &mut World| {
        // Re-applying the same abnormal type replaces the live buff in place,
        // so the freshest entry is always the one just landed.
        assert!(
            effects::apply_continuous_effects(world, CASTER, TARGET, &skill, None),
            "the buff has to land for the duration to mean anything"
        );
        let start = world.tick;
        world
            .objects
            .get_component::<Buffs>(&TARGET)
            .and_then(|b| b.0.last().map(|x| x.expires_at_tick - start))
            .expect("the buff landed")
    };

    // No Skill Mastery stat at all → `getAdd(SKILL_MASTERY, -1) == -1` bails
    // before any roll, so this is the plain 1200 s.
    assert_eq!(duration(&mut world), 12_000, "1200 s at 10 ticks/s");

    // Give the caster mastery off INT, with a rate that makes the proc certain
    // for a roll of 0 and impossible for a roll of 99.
    set_add_modifier(
        &mut world,
        CASTER,
        Stat::SkillMastery,
        f64::from(BaseStat::Int as i32),
    );
    set_mul_modifier(&mut world, CASTER, Stat::SkillMasteryRate, 50.0);

    // Forced rolls read as `v / 10_000` percent (see `calcSkillMastery`), so
    // 90 % loses against the fixture's 50 % chance and 0 % wins.
    world.clear_forced_rolls();
    world.force_roll(900_000);
    assert_eq!(
        duration(&mut world),
        12_000,
        "a losing mastery roll leaves the duration alone"
    );

    world.clear_forced_rolls();
    world.force_roll(0);
    assert_eq!(
        duration(&mut world),
        24_000,
        "the proc doubles it — 1200 s becomes 2400 s"
    );

    // A **static** skill is exempt in Java even on a proc.
    let static_skill = Skill {
        magic_type: 2,
        ..skill.clone()
    };
    world.data.skill_data.insert_for_test(static_skill.clone());
    world.clear_forced_rolls();
    world.force_roll(0);
    effects::apply_continuous_effects(&mut world, CASTER, TARGET, &static_skill, None);
    let start = world.tick;
    assert_eq!(
        world
            .objects
            .get_component::<Buffs>(&TARGET)
            .and_then(|b| b.0.last().map(|x| x.expires_at_tick - start))
            .expect("the buff landed"),
        12_000,
        "`isStatic()` skips the doubling"
    );
}

/// `SkillCaster.startCasting`'s mastery exclusions name `getReferenceItemId()`,
/// which reads `.referenceId` — never set on this dist — so a skill that
/// consumes an item (a reagent) is mastered like any other, and the reuse it
/// arms is the one `MagicSkillUse` is handed.
#[test]
fn an_item_consuming_skill_is_mastered_too() {
    use data::model::stats::BaseStat;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    set_add_modifier(
        &mut world,
        CASTER,
        Stat::SkillMastery,
        f64::from(BaseStat::Int as i32),
    );
    set_mul_modifier(&mut world, CASTER, Stat::SkillMasteryRate, 1000.0);

    let mut reagent = cc_skill(9460, SkillEffect::Root, "NONE");
    reagent.reuse_delay = 5000;
    reagent.item_consume_id = 3031;
    reagent.item_consume_count = 1;
    world.clear_forced_rolls();
    world.force_roll(0);
    assert_eq!(
        crate::game_loop::skills::cast::set_skill_reuse(&mut world, CASTER, &reagent),
        100,
        "mastered: the cooldown collapses to 100 ms"
    );
}
