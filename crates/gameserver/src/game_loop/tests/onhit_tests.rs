//! `VampiricAttack` and `DamageShield` — the two on-hit reactions in Java's
//! `Creature.doAttack` (G20).
//!
//! Both were icon-only markers: Vampiric Rage healed nothing and Reflect Damage
//! bounced nothing. Java `pump`s them as ordinary additive stats, so the port
//! routes them through `stat_modifier_effects` and reads them back where the
//! damage lands.

use super::*;

use data::model::components::stats::{PlayerVitals, StatModifiers, Vitals};
use data::model::skill::effects::SkillEffect;
use data::model::stats::Stat;

const ATTACKER: i32 = 4001;
const CID: u32 = 1;
const DIST: &str = data::DIST_GAME;

fn set_hp(world: &mut World, oid: i32, value: f64) {
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .cur_hp = value;
}

fn add_stat(world: &mut World, oid: i32, stat: Stat, amount: f64) {
    let mods = world
        .objects
        .get_component_mut::<StatModifiers>(&oid)
        .expect("a statted actor");
    *mods.add.entry(stat).or_insert(0.0) += amount;
}

/// A caster plus a mob to hit.
fn onhit_world() -> (World, i32) {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    let npc_oid = 0x4000_0222;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 40, 0, 0, 1_000_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    // A bare fixture mob carries no `StatModifiers`; a real one gets it the
    // moment a buff lands on it, and `reflect_damage` reads the reflect stat
    // from there.
    world
        .objects
        .add_components(&npc_oid, StatModifiers::default());
    drain(&mut a_rx);
    // `Npc::for_test`'s 1 000 000 pool is clamped by the damage path's recalc;
    // start from the template's real max.
    let max = world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .unwrap()
        .max_hp as f64;
    set_hp(&mut world, npc_oid, max);
    (world, npc_oid)
}

// ---------------------------------------------------------------------------
// VampiricAttack
// ---------------------------------------------------------------------------

/// The two halves Java `pump`s: `ABSORB_DAMAGE_PERCENT += amount/100` and
/// `vampiricSum += amount · chance`. Vampiric Rage 1 is `amount 6, chance 80`.
#[test]
fn vampiric_attack_grants_both_of_its_stats() {
    let sd = dist::skills();
    let rage = sd.get(1268, 1).expect("Vampiric Rage");
    let mods = rage.stat_modifier_effects();
    let of = |stat| {
        mods.iter()
            .find(|m| m.stat == stat)
            .map(|m| m.amount)
            .unwrap_or(0.0)
    };
    assert!(
        (of(Stat::AbsorbDamagePercent) - 0.06).abs() < 1e-9,
        "Java stores amount/100"
    );
    assert!(
        (of(Stat::VampiricSum) - 480.0).abs() < 1e-9,
        "amount x chance = 6 x 80"
    );
    // …and the pair reproduces the buff's own chance:
    // min(1, 480 / (0.06 x 100) / 100) = 0.8.
    let chance = (of(Stat::VampiricSum) / (of(Stat::AbsorbDamagePercent) * 100.0) / 100.0).min(1.0);
    assert!((chance - 0.8).abs() < 1e-9, "got {chance}");
}

/// A melee swing under Vampiric Rage heals the attacker for `percent · damage`.
#[test]
fn a_melee_hit_absorbs_hp_for_the_attacker() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0); // chance 1.0
    set_hp(&mut world, ATTACKER, 10.0);

    // The absorb rolls `roll_f64` (< chance); 0 always wins.
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 30.0, "50% of 40 damage came back");
}

/// The two terms of Java's vampiric block that the port used to drop:
///
/// ```java
/// int absorbDamage = (int) Math.min(absorbHpPercent * damage, _stat.getMaxRecoverableHp() - _status.getCurrentHp());
/// absorbDamage = Math.min(absorbDamage, (int) target.getCurrentHp());
/// absorbDamage *= target.getStat().getValue(Stat.ABSORB_DAMAGE_DEFENCE, 1);
/// ```
///
/// The first `min` reads **`getMaxRecoverableHp()`** — so a Noblesse Harmony
/// aura caps what a vampire can drain back, exactly as it caps a heal. And the
/// victim's `ABSORB_DAMAGE_DEFENCE` multiplies the result; its only carrier is
/// *Blood Siphon Resistance* (14765), which sits on four spawned raid bosses.
///
/// Note the direction of that multiplier: a skill named "resistance" makes the
/// target **better** to drain, because Java multiplies rather than divides.
/// That is the shipped behaviour and it is what is ported.
#[test]
fn the_vampiric_cap_is_recoverable_hp_and_the_victim_scales_it() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0); // chance 1.0

    // Baseline: 50 % of 40 damage, uncapped.
    set_hp(&mut world, ATTACKER, 10.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 30.0, "20 absorbed");

    // `LimitHp`-style cap at 70 %: with max 100 the ceiling is 70, so from 60
    // only 10 of the 20 can come back.
    if let Some(m) = world
        .objects
        .get_component_mut::<data::model::components::stats::StatModifiers>(&ATTACKER)
    {
        m.mul.insert(Stat::MaxRecoverableHp, 0.7);
    }
    // Derived from the fixture's own pool rather than hard-coded, so the
    // assertion stays about the *ceiling* and not about a magic number.
    let max_hp = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&ATTACKER)
        .map(|v| v.max_hp as f64)
        .expect("attacker");
    let ceiling = (max_hp * 0.7).floor();
    set_hp(&mut world, ATTACKER, ceiling - 9.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(
        hp(&world, ATTACKER),
        ceiling,
        "the drain stops at the recoverable ceiling ({ceiling} of {max_hp}), not at max HP"
    );

    // The victim's `ABSORB_DAMAGE_DEFENCE` scales the result — ×1.5 here.
    if let Some(m) = world
        .objects
        .get_component_mut::<data::model::components::stats::StatModifiers>(&ATTACKER)
    {
        m.mul.remove(&Stat::MaxRecoverableHp);
    }
    if let Some(m) = world
        .objects
        .get_component_mut::<data::model::components::stats::StatModifiers>(&mob)
    {
        m.mul.insert(Stat::AbsorbDamageDefence, 1.5);
    }
    set_hp(&mut world, ATTACKER, 10.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 40.0, "20 x 1.5 = 30 absorbed");
}

/// **A bow drains like any weapon** — `Creature.doAttack` at this revision has
/// no "Do not absorb if weapon is ranged" gate (older Java had one).
#[test]
fn a_ranged_weapon_absorbs_hp_too() {
    let (mut world, mob) = onhit_world();
    world.data.item_data = dist::items_owned();
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0);
    set_hp(&mut world, ATTACKER, 10.0);
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&ATTACKER).unwrap();
        let oid = inv.add_item(&data.item_data, 0x5200_0001, 13, 1); // Short Bow
        inv.equip_item(
            &data.item_data,
            oid,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }

    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 30.0, "a bow feeds the vampire too");
}

/// `VampiricAttackWorkWithSkills` decides whether a *skill* hit feeds: with it
/// off, one absorbs nothing however big the buff.
#[test]
fn a_skill_hit_absorbs_only_when_the_config_lets_it() {
    let (mut world, mob) = onhit_world();
    world.cfg.character.vampiric_attack_works_with_skills = false;
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0);
    set_hp(&mut world, ATTACKER, 10.0);

    world.force_rolls([0]);
    combat::apply_attack_damage(
        &mut world,
        ATTACKER,
        mob,
        40.0,
        false,
        false,
        Some(false),
        0,
    );
    assert_eq!(hp(&world, ATTACKER), 10.0);

    // Flip the config and the same skill hit does feed.
    world.cfg.character.vampiric_attack_works_with_skills = true;
    world.force_rolls([0]);
    combat::apply_attack_damage(
        &mut world,
        ATTACKER,
        mob,
        40.0,
        false,
        false,
        Some(false),
        0,
    );
    assert_eq!(hp(&world, ATTACKER), 30.0);
}

/// The absorb never overheals, and **never takes more than the victim has
/// left** — you cannot drain more blood than is in the body.
///
/// (Java clamps by the healer's missing HP as well; here that clamp is
/// belt-and-braces, because the HP write clamps to `max_hp` too. It is kept
/// because it is Java's, not because it is separately observable.)
#[test]
fn the_absorb_never_overheals_and_is_capped_by_the_victim() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 1.0);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 10_000.0);

    // Nearly full: only 3 HP missing, so only 3 come back from a 100 drain.
    let max = world
        .objects
        .get_component::<Vitals>(&ATTACKER)
        .unwrap()
        .max_hp as f64;
    set_hp(&mut world, ATTACKER, max - 3.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 100.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), max, "no overheal");

    // Victim down to 2 HP: a 100-damage swing can only take those 2.
    set_hp(&mut world, ATTACKER, 10.0);
    set_hp(&mut world, mob, 2.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 100.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 12.0, "capped at the victim's HP");
}

/// Earth Skin (1775, not Java's): magic that drains its wearer still hurts but
/// heals its caster nothing, be it a life drain skill or a vampiric share of a
/// magic hit. A melee vampire still drinks, nothing is reflected, and the
/// wearer's own life drain works.
#[test]
fn earth_skin_stops_life_drain_magic_from_healing_its_caster() {
    use crate::game_loop::skills::effects::{apply_continuous_effects, apply_skill_effects};
    const WEARER: i32 = 4002;
    let (mut world, _db, _l) = combat_test_world();
    world.cfg.character.vampiric_attack_works_with_skills = true;
    world.cfg.character.vampiric_attack_affects_pvp = true;
    let _a = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    let _b = ingame_caster(&mut world, 2, WEARER, 50, 0);
    for oid in [ATTACKER, WEARER] {
        world
            .objects
            .get_component_mut::<PlayerVitals>(&oid)
            .unwrap()
            .cur_cp = 0.0;
    }
    let touch = world.data.skill_data.get(1147, 1).unwrap().clone();
    // What one attack gives its caster and takes from its target.
    // The pool is set each time: a buff landing or ending recalculates it.
    let reset = |world: &mut World| {
        for oid in [ATTACKER, WEARER] {
            let vitals = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
            vitals.max_hp = 100_000;
            vitals.cur_hp = 5_000.0;
        }
    };
    let drain_life = |world: &mut World, from: i32, to: i32| {
        reset(world);
        // No magic crit, then the `MagicFailures` roll lands.
        world.force_rolls([999_999, 0]);
        apply_skill_effects(world, from, to, &touch);
        (hp(world, from) - 5_000.0, 5_000.0 - hp(world, to))
    };
    let hit = |world: &mut World, skill_magic: Option<bool>| {
        reset(world);
        world.force_rolls([0]);
        combat::apply_attack_damage(world, ATTACKER, WEARER, 40.0, false, false, skill_magic, 0);
        hp(world, ATTACKER) - 5_000.0
    };

    let (healed, bare_damage) = drain_life(&mut world, ATTACKER, WEARER);
    assert!(healed > 0.0 && bare_damage > 0.0, "a bare target feeds it");

    let skin = dist::skills().get(1775, 1).expect("Earth Skin");
    apply_continuous_effects(&mut world, WEARER, WEARER, skin, None);
    let (healed, damage) = drain_life(&mut world, ATTACKER, WEARER);
    assert_eq!(healed, 0.0, "no HP for the caster");
    assert!(damage > 0.0, "it still hurts");
    assert!(
        drain_life(&mut world, WEARER, ATTACKER).0 > 0.0,
        "the wearer's own life drain works"
    );

    // 50 % vampirism, always landing.
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0);
    assert_eq!(hit(&mut world, Some(true)), 0.0, "a magic hit");
    assert_eq!(hit(&mut world, Some(false)), 20.0, "a physical skill");
    assert_eq!(
        hit(&mut world, None),
        20.0,
        "a melee hit, nothing reflected"
    );

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, WEARER, 1775);
    assert!(
        drain_life(&mut world, ATTACKER, WEARER).0 > 0.0,
        "back once the skin is off"
    );
    assert_eq!(hit(&mut world, Some(true)), 20.0);
}

// ---------------------------------------------------------------------------
// DamageShield
// ---------------------------------------------------------------------------

/// Song of Vengeance (305) and friends grant `REFLECT_DAMAGE_PERCENT`, which
/// the target reads when it takes a hit.
#[test]
fn damage_shield_grants_the_reflect_stat() {
    let sd = dist::skills();
    for (id, name, pct) in [
        (305, "Song of Vengeance", 20.0),
        (340, "Riposte Stance", 30.0),
        (86, "Reflect Damage", 10.0),
    ] {
        let s = sd.get(id, 1).unwrap_or_else(|| panic!("{name}"));
        assert!(
            s.effects
                .iter()
                .any(|e| matches!(e, SkillEffect::DamageShield { amount } if *amount == pct)),
            "{name}: {:?}",
            s.effects
        );
        assert!(
            s.stat_modifier_effects()
                .iter()
                .any(|m| m.stat == Stat::ReflectDamagePercent && m.amount == pct),
            "{name} reaches the stat pipeline"
        );
    }
}

/// The target bounces its percentage back at the attacker.
#[test]
fn a_shielded_target_reflects_damage_at_its_attacker() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 25.0);
    let before = hp(&world, ATTACKER);

    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(
        before - hp(&world, ATTACKER),
        10.0,
        "25% of the 40 damage came back"
    );
}

/// `Creature.doAttack`'s reflect gate includes `!target.isHpBlocked()`: a
/// Celestial Shield bearer with a damage shield bounces nothing back.
#[test]
fn an_hp_blocked_target_reflects_nothing() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 25.0);
    world.objects.add_components(
        &mob,
        data::model::components::skills::Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: 1418,
            effect_flags: data::model::skill::effect_flag::HP_BLOCK,
            ..test_buff()
        }]),
    );
    let before = hp(&world, ATTACKER);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), before, "nothing came back");
}

/// **Reflected damage does not reflect again** — the bounce goes through the
/// raw HP-reduction path, so two shielded fighters can't ping-pong forever.
#[test]
fn a_reflected_hit_does_not_bounce_back() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 50.0);
    add_stat(&mut world, ATTACKER, Stat::ReflectDamagePercent, 50.0);
    let attacker_before = hp(&world, ATTACKER);
    let mob_before = hp(&world, mob);

    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(attacker_before - hp(&world, ATTACKER), 20.0, "one bounce");
    assert_eq!(
        mob_before - hp(&world, mob),
        40.0,
        "and the mob took only the original hit, not a re-reflection"
    );
}

/// **A killing blow is not reflected** ("when killing blow is made, the target
/// doesn't reflect"), and neither is a DoT tick.
#[test]
fn a_dead_target_and_a_dot_reflect_nothing() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 50.0);

    // DoT: no bounce.
    let before = hp(&world, ATTACKER);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 20.0, true, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), before, "a DoT tick never reflects");

    // Killing blow: no bounce either.
    combat::apply_attack_damage(
        &mut world,
        ATTACKER,
        mob,
        1_000_000.0,
        false,
        false,
        None,
        0,
    );
    assert!(
        world.objects.get_component::<Vitals>(&mob).unwrap().dead,
        "the mob died"
    );
    assert_eq!(
        hp(&world, ATTACKER),
        before,
        "a corpse reflects nothing, however big the blow"
    );
}

/// The bounce is capped by the reflector's own defence: `pDef` for a melee or
/// physical-skill hit, `mDef · 1.5` for a magic one.
#[test]
fn the_reflected_amount_is_capped_by_the_reflectors_defence() {
    use data::model::components::stats::CombatStats;

    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 100.0);
    let (p_def, m_def) = {
        let cs = world.objects.get_component::<CombatStats>(&mob).unwrap();
        (cs.p_def, cs.m_def)
    };
    assert!(
        p_def > 0.0 && m_def > 0.0,
        "the mob has defences to cap with"
    );

    // A huge physical hit bounces back at most `pDef`.
    let before = hp(&world, ATTACKER);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 100_000.0, false, false, None, 0);
    assert_eq!(before - hp(&world, ATTACKER), p_def.trunc());

    // The same through a *magic* skill caps at `mDef * 1.5` instead.
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 100.0);
    let before = hp(&world, ATTACKER);
    combat::apply_attack_damage(
        &mut world,
        ATTACKER,
        mob,
        100_000.0,
        false,
        false,
        Some(true),
        0,
    );
    assert_eq!(before - hp(&world, ATTACKER), (m_def * 1.5).trunc());
}

/// `PlayerReflectPercentLimit` / `NonPlayerReflectPercentLimit` clamp the
/// percentage before it is applied — 100 each on this dist, and the *mob*
/// branch is the non-player one.
#[test]
fn the_reflect_percentage_is_clamped_by_its_config_limit() {
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::ReflectDamagePercent, 400.0);
    world.cfg.character.non_player_reflect_percent_limit = 50.0;
    let before = hp(&world, ATTACKER);

    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(
        before - hp(&world, ATTACKER),
        20.0,
        "400% was clamped to the 50% limit"
    );
}

/// The dist's own config values, so a change to either ini shows up here.
#[test]
fn the_vampiric_and_reflect_config_is_read_from_the_dist() {
    let cfg = data::config::character::CharacterConfig::load_from(DIST);
    assert!(
        cfg.vampiric_attack_works_with_skills,
        "VampiricAttackWorkWithSkills = True"
    );
    assert!(
        cfg.vampiric_attack_affects_pvp,
        "VampiricAttackAffectsPvP = True — and it lives in PVP.ini"
    );
    assert_eq!(cfg.player_reflect_percent_limit, 100.0);
    assert_eq!(cfg.non_player_reflect_percent_limit, 100.0);
}

/// The absorb is a **roll**, not a certainty: `VampiricChanceFinalizer` turns
/// the buff pair into a chance and `Rnd.nextDouble() < chance` decides. Vampiric
/// Rage's own 80 % is what a single buff produces.
#[test]
fn the_absorb_rolls_its_chance() {
    let (mut world, mob) = onhit_world();
    // absorb 0.5, sum 2500 → chance = 2500 / 50 / 100 = 0.5.
    add_stat(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    add_stat(&mut world, ATTACKER, Stat::VampiricSum, 2_500.0);
    set_hp(&mut world, ATTACKER, 10.0);

    // `roll_f64` reads a forced value as `v / 1_000_000`: 0.6 loses the 0.5 roll.
    world.force_rolls([600_000]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 10.0, "the roll was lost");

    // 0.4 wins it.
    world.force_rolls([400_000]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 30.0, "and won on the next swing");
}

/// Shield Deflect Magic (`ReflectMagic`): a magic skill the target rolls
/// under its `VENGEANCE_SKILL_MAGIC_DAMAGE` for hits the caster instead, and
/// the target takes nothing. A physical skill is never deflected.
#[test]
fn reflect_magic_turns_a_magic_skill_back_on_its_caster() {
    use crate::game_loop::skills::effects::{SkillHit, apply_skill_damage};
    let (mut world, mob) = onhit_world();
    add_stat(&mut world, mob, Stat::VengeanceSkillMagicDamage, 50.0);
    let hit = |skill_id: i32| SkillHit {
        damage: 40.0,
        crit: false,
        is_magic: true,
        over_hit: false,
        is_dot: false,
        skill_id,
        cast_range: 600,
        direct_to_hp: false,
    };
    let wind_strike = dist::skills().get(1177, 1).unwrap().magic_type;
    assert_eq!(wind_strike, 1);

    // A 60 roll loses the 50% chance: the mob takes the hit.
    let (mob_hp, caster_hp) = (hp(&world, mob), hp(&world, ATTACKER));
    world.force_rolls([60]);
    apply_skill_damage(&mut world, ATTACKER, mob, hit(1177));
    assert!(hp(&world, mob) < mob_hp);
    assert_eq!(hp(&world, ATTACKER), caster_hp);

    // A 10 roll wins it: the caster takes the 40 instead.
    let (mob_hp, caster_hp) = (hp(&world, mob), hp(&world, ATTACKER));
    world.force_rolls([10]);
    apply_skill_damage(&mut world, ATTACKER, mob, hit(1177));
    assert_eq!(hp(&world, mob), mob_hp);
    assert_eq!(caster_hp - hp(&world, ATTACKER), 40.0);

    // Power Strike (3) is `magicType 0`: no roll, the mob is hit.
    assert_eq!(dist::skills().get(3, 1).unwrap().magic_type, 0);
    let mob_hp = hp(&world, mob);
    world.force_rolls([0]);
    apply_skill_damage(&mut world, ATTACKER, mob, hit(3));
    assert!(hp(&world, mob) < mob_hp);
}

/// Shield Deflect Magic (916) level 4 grants a 50 % deflect chance.
#[test]
fn shield_deflect_magic_parses_onto_the_vengeance_stat() {
    use data::model::skill::effects::SkillEffect;
    let skills = dist::skills();
    assert!(skills.get(916, 4).unwrap().effects.iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m)
            if m.stat == Stat::VengeanceSkillMagicDamage && m.amount == 50.0
    )));
}
