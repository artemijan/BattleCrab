use super::*;
use data::model::formulas::land_rate::LandRateBounds;

use data::model::components::skills::Buffs;
use data::model::formulas::land_rate::calc_attribute_bonus;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{OperateType, TargetType};
use data::model::skill::{BuffSlot, Skill};
use data::model::stats::{Element, Stat, StatModifierType};

const CASTER: i32 = 2001;
const CID: u32 = 1;

fn register_mob(world: &mut World, npc_id: i32, fire_res: i32) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Monster".into();
    t.level = 5;
    t.base_hp_max = 100_000.0;
    t.base_mp_max = 100.0;
    t.base_m_def = 300.0;
    t.base_p_def = 300.0;
    t.base_element_res[Element::Fire.index()] = fire_res;
    world.data.npc_data.insert_for_test(t);
}

fn fire_nuke(id: i32) -> Skill {
    Skill {
        id,
        name: format!("Test Fire Nuke {id}"),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        effect_point: -100,
        magic_type: 1,
        attribute_type: Some(Element::Fire),
        attribute_value: 20,
        effects: vec![SkillEffect::MagicalDamage {
            power: 50.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    }
}

fn cast_damage(world: &mut World, caster: i32, target: i32, skill: &Skill) -> f64 {
    let before = hp(world, target);
    world.clear_forced_rolls();
    world.force_rolls([0, 0, 0, 0, 0, 0]);
    effects::apply_skill_effects(world, caster, target, skill);
    world.clear_forced_rolls();
    before - hp(world, target)
}

#[test]
fn attribute_bonus_curve_and_caps() {
    assert_eq!(calc_attribute_bonus(0.0, 0.0), 1.0);
    assert_eq!(calc_attribute_bonus(50.0, 50.0), 1.0);
    assert!((calc_attribute_bonus(20.0, 0.0) - 1.031_324).abs() < 1e-4);
    assert!((calc_attribute_bonus(0.0, 20.0) - 0.968_675).abs() < 1e-4);
    assert_eq!(calc_attribute_bonus(300.0, 0.0), 1.25, "capped above");
    assert_eq!(calc_attribute_bonus(0.0, 300.0), 0.75, "capped below");

    let weak = formulas::land_rate::calc_effect_land_rate(
        40,
        50,
        0,
        40,
        1.0,
        1.2,
        1.0,
        0.0,
        1.0,
        LandRateBounds::default(),
    );
    let strong = formulas::land_rate::calc_effect_land_rate(
        40,
        50,
        0,
        40,
        1.0,
        0.8,
        1.0,
        0.0,
        1.0,
        LandRateBounds::default(),
    );
    assert!(weak > strong);
}

#[test]
fn fire_resistance_reduces_and_surrender_restores() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register_mob(&mut world, 91400, 0);
    register_mob(&mut world, 91401, 60);
    let (neutral, resistant) = (NPC_OID, NPC_OID + 1);
    add_test_npc(&mut world, neutral, 91400, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, resistant, 91401, "Monster", 5, 200, 0, 0);
    for oid in [neutral, resistant] {
        let v = world.vitals_mut(oid);
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    let nuke = fire_nuke(9400);

    let vs_neutral = cast_damage(&mut world, CASTER, neutral, &nuke);
    let vs_resistant = cast_damage(&mut world, CASTER, resistant, &nuke);
    assert!(vs_neutral > 0.0, "sanity: the nuke hurts");
    assert!(
        vs_resistant < vs_neutral,
        "60 fire res beats the nuke's FIRE 20: {vs_resistant} vs {vs_neutral}"
    );

    if let Some(b) = world.objects.get_component_mut::<Buffs>(&resistant) {
        b.0.clear();
    }
    world.objects.add_components(
        &resistant,
        Buffs(vec![ActiveBuff {
            skill_id: 9401,
            abnormal_type: "SURRENDER".into(),
            abnormal_level: 1,
            slot: BuffSlot::Uncapped,
            effects: vec![stat_modifier(Stat::FireRes, StatModifierType::Diff, -80.0)],
            ..test_buff()
        }]),
    );
    let vs_surrendered = cast_damage(&mut world, CASTER, resistant, &nuke);
    assert!(
        vs_surrendered > vs_neutral,
        "net −20 res takes more than neutral: {vs_surrendered} vs {vs_neutral}"
    );
}

#[test]
fn holy_weapon_colors_an_attributeless_skill() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register_mob(&mut world, 91402, 0);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 91402, "Monster", 5, 100, 0, 0);
    set_hp_pool(&mut world, mob, 100_000.0, 100_000);
    let mut nuke = fire_nuke(9402);
    nuke.attribute_type = None;
    nuke.attribute_value = 0;

    let plain = cast_damage(&mut world, CASTER, mob, &nuke);
    set_add_modifier(&mut world, CASTER, Stat::HolyPower, 20.0);
    let blessed = cast_damage(&mut world, CASTER, mob, &nuke);
    assert!(
        blessed > plain,
        "HolyPower 20 elected onto the attribute-less nuke: {blessed} vs {plain}"
    );
}

#[test]
fn an_elemental_buff_reaches_plain_auto_attacks() {
    /// A crit in only one of the two samples would move the ratio far more than
    /// the element does, so both rolls are forced.
    fn damage_of(elemental: bool) -> f64 {
        let (mut world, _db, _l) = combat_test_world();
        let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
        pin_swing_damage(&mut world, CASTER);
        if elemental {
            set_add_modifier(&mut world, CASTER, Stat::FirePower, 60.0);
        }
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 0, 0, 0);
        let v = world.vitals_mut(NPC_OID);
        v.max_hp = 1_000_000;
        v.cur_hp = 1_000_000.0;
        world.force_rolls([0, 999]);
        combat::do_auto_attack(&mut world, CASTER, NPC_OID);
        world.clear_forced_rolls();
        advance_ticks(&mut world, 60);
        1_000_000.0 - hp(&world, NPC_OID)
    }

    let plain = damage_of(false);
    let fiery = damage_of(true);
    assert!(plain > 0.0, "the swing landed");

    let expected = calc_attribute_bonus(60.0, 0.0);
    assert!(expected > 1.0, "the fixture's element must actually pay");
    let ratio = fiery / plain;
    assert!(
        (ratio - expected).abs() < 0.02,
        "an elemental attacker should swing for ×{expected}, got ×{ratio} \
         ({fiery} vs {plain})"
    );
}
