use super::*;

use crate::game_loop::skills::effects::{
    calc_attack_trait_bonus, calc_general_trait_bonus, calc_weakness_bonus,
    calc_weapon_trait_bonus, merge_attack_traits, merge_defence_traits, remove_attack_traits,
    remove_defence_traits,
};
use data::model::skill::effects::SkillEffect;
use data::model::skill::traits::{TraitType, WeaknessTrait, WeaponTrait};

const ATTACKER: i32 = 5001;
const TARGET: i32 = 5002;

fn two_players() -> World {
    with_two_casters(combat_test_world().0, ATTACKER, TARGET, 0).0
}

const SHORT_SWORD: i32 = 1;
const SHORT_BOW: i32 = 13;

fn wield(world: &mut World, weapon: i32) {
    let World { objects, data, .. } = world;
    let inv = objects.get_component_mut::<Inventory>(&ATTACKER).unwrap();
    let oid = inv.add_item(&data.item_data, 0x5300_0001, weapon, 1);
    inv.equip_item(
        &data.item_data,
        oid,
        data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
}

fn armed_beside_a_mob(weapon: i32, hp: i32) -> World {
    let (mut world, _db, _l) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, ATTACKER, 0, 0);
    world.data.item_data = dist::items_owned();
    add_test_npc(&mut world, NPC_OID, 40001, "Monster", 5, 40, 0, 0);
    let v = world.vitals_mut(NPC_OID);
    v.max_hp = hp;
    v.cur_hp = f64::from(hp);
    wield(&mut world, weapon);
    world
}

#[test]
fn attack_traits_merge_onto_an_identity_of_one() {
    let mut world = two_players();
    let beast = TraitType::Weakness(WeaknessTrait::Beast);

    assert_eq!(
        calc_weakness_bonus(&world, ATTACKER, TARGET, TraitType::None),
        1.0
    );

    merge_attack_traits(&mut world, ATTACKER, &[(beast, 0.30)]);
    let traits = world.comp::<model::components::stats::AttackTraits>(ATTACKER);
    assert!((traits.values[&beast] - 1.30).abs() < 1e-9, "1.0 + 30/100");

    merge_attack_traits(&mut world, ATTACKER, &[(beast, 0.20)]);
    assert!(
        (world
            .comp::<model::components::stats::AttackTraits>(ATTACKER)
            .values[&beast]
            - 1.50)
            .abs()
            < 1e-9
    );
    remove_attack_traits(&mut world, ATTACKER, &[(beast, 0.20)]);
    remove_attack_traits(&mut world, ATTACKER, &[(beast, 0.30)]);
    assert!(
        !world
            .comp::<model::components::stats::AttackTraits>(ATTACKER)
            .values
            .contains_key(&beast),
        "back at 1.0 → the entry goes, so `hasAttackTrait` is false again"
    );
}

#[test]
fn an_attack_trait_buff_brings_its_traits_and_takes_them_back() {
    const DETECT: i32 = 9851;
    let beast = TraitType::Weakness(WeaknessTrait::Beast);
    let dragon = TraitType::Weakness(WeaknessTrait::Dragon);
    let mut world = two_players();
    merge_defence_traits(&mut world, TARGET, &[(beast, -0.15), (dragon, 0.25)]);
    let bonus = |world: &World| calc_weakness_bonus(world, ATTACKER, TARGET, TraitType::None);
    assert_eq!(bonus(&world), 1.0);

    let detect = Skill {
        id: DETECT,
        is_continuous: true,
        effect_point: 100,
        abnormal_time: 600,
        effects: vec![SkillEffect::AttackTrait {
            traits: vec![(beast, 0.30), (dragon, 0.50)],
        }],
        ..cast_test_base_skill()
    };
    world.data.skill_data.insert_for_test(detect.clone());
    assert!(effects::apply_continuous_effects(
        &mut world, ATTACKER, ATTACKER, &detect, None
    ));
    // (1.30 + 0.15) x (1.50 - 0.25).
    assert!(
        (bonus(&world) - 1.45 * 1.25).abs() < 1e-9,
        "got {}",
        bonus(&world)
    );

    effects::handle_buff_expire(&mut world, ATTACKER, DETECT);
    assert_eq!(bonus(&world), 1.0, "gone with the buff");
}

#[test]
fn a_weapon_defence_trait_scales_that_weapons_hits() {
    let mut world = two_players();
    world.data.item_data = dist::items_owned();
    let bow = TraitType::Weapon(WeaponTrait::Bow);
    let fist = TraitType::Weapon(WeaponTrait::Fist);
    let bonus = |world: &World| calc_weapon_trait_bonus(world, ATTACKER, TARGET);
    assert_eq!(bonus(&world), 1.0);
    merge_defence_traits(&mut world, TARGET, &[(fist, 0.25)]);
    assert_eq!(bonus(&world), 1.0, "a FIST defence");
    remove_defence_traits(&mut world, TARGET, &[(fist, 0.25)]);

    merge_defence_traits(&mut world, TARGET, &[(bow, 0.40)]);
    assert_eq!(bonus(&world), 1.0, "an unarmed swing is not an arrow");
    wield(&mut world, SHORT_BOW);
    assert!((bonus(&world) - 0.60).abs() < 1e-9, "1 - 0.40");
    remove_defence_traits(&mut world, TARGET, &[(bow, 0.40)]);

    merge_defence_traits(&mut world, TARGET, &[(bow, -0.10)]);
    assert!(
        (bonus(&world) - 1.10).abs() < 1e-9,
        "a negative trait multiplies damage up"
    );

    merge_defence_traits(&mut world, TARGET, &[(bow, 0.9)]);
    merge_defence_traits(&mut world, TARGET, &[(bow, 0.9)]);
    assert!(
        (bonus(&world) - 0.22).abs() < 1e-9,
        "1 - 1.7 floors at 0.22, got {}",
        bonus(&world)
    );
}

#[test]
fn a_weakness_needs_both_sides_and_is_not_the_skills_own_trait() {
    let beast = TraitType::Weakness(WeaknessTrait::Beast);
    let mut world = two_players();
    let bonus =
        |world: &World, skill_trait| calc_weakness_bonus(world, ATTACKER, TARGET, skill_trait);

    merge_attack_traits(&mut world, ATTACKER, &[(beast, 0.30)]);
    assert_eq!(bonus(&world, TraitType::None), 1.0, "attacker side only");

    // max(attackTrait - defenceTrait, 0.05) = 1.30 - (-0.15) = 1.45.
    merge_defence_traits(&mut world, TARGET, &[(beast, -0.15)]);
    assert!(
        (bonus(&world, TraitType::None) - 1.45).abs() < 1e-9,
        "the race skill's -15 vulnerability plus the Hunter's +30"
    );
    assert_eq!(
        bonus(&world, beast),
        1.0,
        "a BEAST_WEAKNESS skill does not count BEAST_WEAKNESS twice"
    );

    remove_attack_traits(&mut world, ATTACKER, &[(beast, 0.30)]);
    assert_eq!(bonus(&world, TraitType::None), 1.0, "target side only");
}

#[test]
fn ignore_resistance_short_circuits_the_resistable_group() {
    let mut world = two_players();
    merge_defence_traits(&mut world, TARGET, &[(TraitType::Shock, 0.30)]);

    assert!(
        (calc_general_trait_bonus(&world, ATTACKER, TARGET, TraitType::Shock, false) - 0.70).abs()
            < 1e-9,
        "the landing roll still sees the resistance"
    );
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER, TARGET, TraitType::Shock, true),
        1.0,
        "the damage formulas do not"
    );
    merge_defence_traits(&mut world, TARGET, &[(TraitType::Hold, 1.0)]);
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER, TARGET, TraitType::Hold, true),
        0.0
    );
}

#[test]
fn the_auto_attack_trait_bonus_multiplies_weapon_and_weakness() {
    let mut world = two_players();
    world.data.item_data = dist::items_owned();
    wield(&mut world, SHORT_BOW);
    let bow = TraitType::Weapon(WeaponTrait::Bow);
    let beast = TraitType::Weakness(WeaknessTrait::Beast);

    assert_eq!(calc_attack_trait_bonus(&world, ATTACKER, TARGET), 1.0);

    merge_defence_traits(&mut world, TARGET, &[(bow, 0.40), (beast, -0.15)]);
    merge_attack_traits(&mut world, ATTACKER, &[(beast, 0.30)]);
    // 0.60 (Deflect Arrow) x 1.45 (beast weakness) = 0.87.
    assert!(
        (calc_attack_trait_bonus(&world, ATTACKER, TARGET) - 0.87).abs() < 1e-9,
        "got {}",
        calc_attack_trait_bonus(&world, ATTACKER, TARGET)
    );
}

#[test]
fn a_real_auto_attack_is_softened_by_the_weapon_trait() {
    const MAX_HP: i32 = 10_000_000;
    let swing = |trait_pct: Option<f64>| {
        let mut world = armed_beside_a_mob(SHORT_SWORD, MAX_HP);
        if let Some(pct) = trait_pct {
            merge_defence_traits(
                &mut world,
                NPC_OID,
                &[(TraitType::Weapon(WeaponTrait::Sword), pct)],
            );
        }
        // Every roll the swing takes is forced, so the two swings differ only
        // by the trait. Order: miss(1000), shield rate(100), shield
        // perfect(100), crit(100).
        let stats = world.comp_mut::<CombatStats>(ATTACKER);
        stats.random_dmg = 0;
        stats.p_atk = 100_000.0;
        world.force_rolls([0, 99, 99, 99]);
        combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
        let taken = |world: &World| f64::from(MAX_HP) - world.vitals(NPC_OID).cur_hp;
        for _ in 0..40 {
            advance_ticks(&mut world, 1);
            if taken(&world) > 0.0 {
                break;
            }
        }
        taken(&world)
    };

    let plain = swing(None);
    let deflected = swing(Some(0.40));
    assert!(plain > 1000.0, "the swing landed: {plain}");
    assert!(
        (deflected - plain * 0.60).abs() <= 1.0,
        "the sword resistance multiplied it by 0.60: {deflected} vs {plain}"
    );
}

#[test]
fn a_physical_skill_is_softened_by_the_weapon_trait_too() {
    let hit = |with_trait: bool| {
        let mut world = armed_beside_a_mob(SHORT_BOW, 1_000_000);
        world.comp_mut::<CombatStats>(ATTACKER).random_dmg = 0;
        if with_trait {
            merge_defence_traits(
                &mut world,
                NPC_OID,
                &[(TraitType::Weapon(WeaponTrait::Bow), 0.40)],
            );
        }

        let mut skill = world.data.skill_data.get(1160, 1).expect("fixture").clone();
        skill.id = 9800;
        skill.magic_type = 0;
        skill.activate_rate = -1;
        skill.effects = vec![SkillEffect::PhysicalDamage {
            power: 50.0,
            p_atk_mod: 1.0,
            p_def_mod: 40.0,
            critical_chance: 0.0,
            ignore_shield_defence: true,
            abnormals: Vec::new(),
            abnormal_damage_mod: 1.0,
            abnormal_power_mod: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }];

        let max = f64::from(world.vitals(NPC_OID).max_hp);
        world.vitals_mut(NPC_OID).cur_hp = max;
        world.force_rolls([0, 50]);
        effects::apply_skill_effects(&mut world, ATTACKER, NPC_OID, &skill);
        max - world.vitals(NPC_OID).cur_hp
    };

    let plain = hit(false);
    let deflected = hit(true);
    assert!(plain > 0.0, "the skill landed: {plain}");
    assert!(
        (deflected - plain * 0.60).abs() < 1e-6,
        "the weapon trait multiplied it by 0.60: {deflected} vs {plain}"
    );
}
