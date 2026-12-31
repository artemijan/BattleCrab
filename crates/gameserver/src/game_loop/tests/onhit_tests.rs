use super::*;

use data::model::components::stats::{PlayerVitals, StatModifiers};
use data::model::stats::Stat;

const ATTACKER: i32 = 4001;
const CID: u32 = 1;

fn set_hp(world: &mut World, oid: i32, value: f64) {
    world.vitals_mut(oid).cur_hp = value;
}

fn hp_after_a_swing(world: &mut World, mob: i32, hp_before: f64, roll: i32) -> f64 {
    set_hp(world, ATTACKER, hp_before);
    world.force_rolls([roll]);
    combat::apply_attack_damage(world, ATTACKER, mob, 40.0, false, false, None, 0);
    hp(world, ATTACKER)
}

fn onhit_world() -> (World, i32) {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    let npc_oid = 0x4000_0222;
    spawn_monster(&mut world, npc_oid, 40, 0, 1_000_000);
    world
        .objects
        .add_components(&npc_oid, StatModifiers::default());
    drain(&mut a_rx);
    // `Npc::for_test`'s 1 000 000 HP pool is clamped by the damage path's
    // recalc, so start from the template's real max.
    let max = f64::from(world.vitals(npc_oid).max_hp);
    set_hp(&mut world, npc_oid, max);
    (world, npc_oid)
}

fn vampire_world(vampiric_sum: f64) -> (World, i32) {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    set_add_modifier(&mut world, ATTACKER, Stat::VampiricSum, vampiric_sum);
    (world, mob)
}

/// The drain is capped by the max recoverable HP and multiplied by the victim's
/// `ABSORB_DAMAGE_DEFENCE`, so "Blood Siphon Resistance" makes its owner better
/// to drain.
#[test]
fn the_vampiric_cap_is_recoverable_hp_and_the_victim_scales_it() {
    let (mut world, mob) = vampire_world(5_000.0);

    let after = hp_after_a_swing(&mut world, mob, 10.0, 0);
    assert_eq!(after, 30.0, "20 absorbed");

    if let Some(m) = world
        .objects
        .get_component_mut::<data::model::components::stats::StatModifiers>(&ATTACKER)
    {
        m.mul.insert(Stat::MaxRecoverableHp, 0.7);
    }
    let max_hp = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&ATTACKER)
        .map(|v| f64::from(v.max_hp))
        .expect("attacker");
    let ceiling = (max_hp * 0.7).floor();
    assert_eq!(
        hp_after_a_swing(&mut world, mob, ceiling - 9.0, 0),
        ceiling,
        "the drain stops at the recoverable ceiling ({ceiling} of {max_hp}), not at max HP"
    );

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
    let after = hp_after_a_swing(&mut world, mob, 10.0, 0);
    assert_eq!(after, 40.0, "20 x 1.5 = 30 absorbed");
}

#[test]
fn a_ranged_weapon_absorbs_hp_too() {
    let (mut world, mob) = vampire_world(5_000.0);
    world.data.item_data = dist::items_owned();
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&ATTACKER).unwrap();
        let oid = inv.add_item(&data.item_data, 0x5200_0001, 13, 1);
        inv.equip_item(
            &data.item_data,
            oid,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }

    let after = hp_after_a_swing(&mut world, mob, 10.0, 0);
    assert_eq!(after, 30.0, "a bow feeds the vampire too");
}

#[test]
fn a_skill_hit_absorbs_only_when_the_config_lets_it() {
    let (mut world, mob) = onhit_world();
    world.cfg.character.vampiric_attack_works_with_skills = false;
    set_add_modifier(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    set_add_modifier(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0);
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

#[test]
fn the_absorb_never_overheals_and_is_capped_by_the_victim() {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 1.0);
    set_add_modifier(&mut world, ATTACKER, Stat::VampiricSum, 10_000.0);

    let max = f64::from(world.vitals(ATTACKER).max_hp);
    set_hp(&mut world, ATTACKER, max - 3.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 100.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), max, "no overheal");

    set_hp(&mut world, ATTACKER, 10.0);
    set_hp(&mut world, mob, 2.0);
    world.force_rolls([0]);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 100.0, false, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), 12.0, "capped at the victim's HP");
}

/// Earth Skin (1775, a custom rule): magic that drains its wearer hurts but
/// heals the caster nothing; a melee vampire still drinks and nothing is
/// reflected.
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
        world.comp_mut::<PlayerVitals>(oid).cur_cp = 0.0;
    }
    let touch = world.data.skill_data.get(1147, 1).unwrap().clone();
    // The pool is set each time: a buff landing or ending recalculates it.
    let reset = |world: &mut World| {
        for oid in [ATTACKER, WEARER] {
            let vitals = world.vitals_mut(oid);
            vitals.max_hp = 100_000;
            vitals.cur_hp = 5_000.0;
        }
    };
    let drain_life = |world: &mut World, from: i32, to: i32| {
        reset(world);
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

    set_add_modifier(&mut world, ATTACKER, Stat::AbsorbDamagePercent, 0.5);
    set_add_modifier(&mut world, ATTACKER, Stat::VampiricSum, 5_000.0);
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

#[test]
fn a_shielded_target_reflects_damage_at_its_attacker() {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 25.0);
    let before = hp(&world, ATTACKER);

    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(
        before - hp(&world, ATTACKER),
        10.0,
        "25% of the 40 damage came back"
    );
}

#[test]
fn an_hp_blocked_target_reflects_nothing() {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 25.0);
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

#[test]
fn a_reflected_hit_does_not_bounce_back() {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 50.0);
    set_add_modifier(&mut world, ATTACKER, Stat::ReflectDamagePercent, 50.0);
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

#[test]
fn a_dead_target_and_a_dot_reflect_nothing() {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 50.0);

    let before = hp(&world, ATTACKER);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 20.0, true, false, None, 0);
    assert_eq!(hp(&world, ATTACKER), before, "a DoT tick never reflects");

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
    assert!(world.vitals(mob).dead, "the mob died");
    assert_eq!(
        hp(&world, ATTACKER),
        before,
        "a corpse reflects nothing, however big the blow"
    );
}

#[test]
fn the_reflected_amount_is_capped_by_the_reflectors_defence() {
    use data::model::components::stats::CombatStats;

    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 100.0);
    let (p_def, m_def) = {
        let cs = world.comp::<CombatStats>(mob);
        (cs.p_def, cs.m_def)
    };
    assert!(
        p_def > 0.0 && m_def > 0.0,
        "the mob has defences to cap with"
    );

    let before = hp(&world, ATTACKER);
    combat::apply_attack_damage(&mut world, ATTACKER, mob, 100_000.0, false, false, None, 0);
    assert_eq!(before - hp(&world, ATTACKER), p_def.trunc());

    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 100.0);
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

#[test]
fn the_reflect_percentage_is_clamped_by_its_config_limit() {
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::ReflectDamagePercent, 400.0);
    world.cfg.character.non_player_reflect_percent_limit = 50.0;
    let before = hp(&world, ATTACKER);

    combat::apply_attack_damage(&mut world, ATTACKER, mob, 40.0, false, false, None, 0);
    assert_eq!(
        before - hp(&world, ATTACKER),
        20.0,
        "400% was clamped to the 50% limit"
    );
}

#[test]
fn the_vampiric_switches_are_read_from_their_own_file() {
    let files = [
        (
            "config/Player.ini",
            "VampiricAttackWorkWithSkills = False\n\
             MpVampiricAttackWorkWithMelee = True\n\
             PlayerReflectPercentLimit = 70\n\
             NonPlayerReflectPercentLimit = 40\n\
             VampiricAttackAffectsPvP = False\n\
             MpVampiricAttackAffectsPvP = False\n",
        ),
        (
            "config/PVP.ini",
            "VampiricAttackAffectsPvP = True\n\
             MpVampiricAttackAffectsPvP = True\n\
             VampiricAttackWorkWithSkills = True\n\
             MpVampiricAttackWorkWithMelee = False\n",
        ),
    ];
    let cfg = data::dist::with_datapack_files(
        &files,
        data::config::character::CharacterConfig::load_from,
    );
    assert!(!cfg.vampiric_attack_works_with_skills);
    assert!(cfg.mp_vampiric_attack_work_with_melee);
    assert!(cfg.vampiric_attack_affects_pvp);
    assert!(cfg.mp_vampiric_attack_affects_pvp);
    assert_eq!(cfg.player_reflect_percent_limit, 70.0);
    assert_eq!(cfg.non_player_reflect_percent_limit, 40.0);
}

#[test]
fn the_absorb_rolls_its_chance() {
    let (mut world, mob) = vampire_world(2_500.0);

    // A forced `roll_f64` value reads as `v / 1_000_000`.
    let after = hp_after_a_swing(&mut world, mob, 10.0, 600_000);
    assert_eq!(after, 10.0, "the roll was lost");
    let after = hp_after_a_swing(&mut world, mob, 10.0, 400_000);
    assert_eq!(after, 30.0, "and won on the next swing");
}

#[test]
fn reflect_magic_turns_a_magic_skill_back_on_its_caster() {
    use crate::game_loop::skills::effects::{SkillHit, apply_skill_damage};
    let (mut world, mob) = onhit_world();
    set_add_modifier(&mut world, mob, Stat::VengeanceSkillMagicDamage, 50.0);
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

    let (mob_hp, caster_hp) = (hp(&world, mob), hp(&world, ATTACKER));
    world.force_rolls([60]);
    apply_skill_damage(&mut world, ATTACKER, mob, hit(1177));
    assert!(hp(&world, mob) < mob_hp);
    assert_eq!(hp(&world, ATTACKER), caster_hp);

    let (mob_hp, caster_hp) = (hp(&world, mob), hp(&world, ATTACKER));
    world.force_rolls([10]);
    apply_skill_damage(&mut world, ATTACKER, mob, hit(1177));
    assert_eq!(hp(&world, mob), mob_hp);
    assert_eq!(caster_hp - hp(&world, ATTACKER), 40.0);

    assert_eq!(dist::skills().get(3, 1).unwrap().magic_type, 0);
    let mob_hp = hp(&world, mob);
    world.force_rolls([0]);
    apply_skill_damage(&mut world, ATTACKER, mob, hit(3));
    assert!(hp(&world, mob) < mob_hp);
}
