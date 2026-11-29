//! The magic lamp (`MagicLampManager`).

use super::*;
use crate::data::magic_lamp_data::Lamp;
use crate::game_loop::character::magic_lamp;
use crate::model::components::stats::StatModifiers;
use crate::model::stats::Stat;
use crate::network::server_packets::opcodes;

const ME: i32 = 5701;
const OTHER: i32 = 5702;

fn lamp_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.cfg.magic_lamp = crate::config::MagicLampConfig {
        enabled: true,
        ..Default::default()
    };
    world.id_pool = 0x5200_0000..0x5200_4000;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    at_level_30(&mut world, ME);
    (world, rx)
}

/// Level 30 with its exp, so an exp grant keeps the level.
fn at_level_30(world: &mut World, oid: i32) {
    let exp = world.data.experience.exp_for_level(30);
    let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
    p.level = 30;
    p.exp = exp;
}

fn charge(world: &World, oid: i32) -> i32 {
    crate::game_loop::helpers::player_var_int(world, oid, magic_lamp::MAGIC_LAMP_EXP, 0)
}

fn set_charge(world: &mut World, oid: i32, exp: i32) {
    crate::game_loop::helpers::set_player_var_int(world, oid, magic_lamp::MAGIC_LAMP_EXP, exp);
}

fn exp_of(world: &World, oid: i32) -> i64 {
    world.objects.get_component::<Player>(&oid).unwrap().exp
}

fn int_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

fn green_only(world: &mut World) {
    world.data.magic_lamp.set_for_test(vec![Lamp {
        // Small enough to keep the level.
        grade: 4,
        exp: 10,
        sp: 5,
        chance: 100.0,
        from_level: 1,
        to_level: 99,
    }]);
}

#[test]
fn the_lamps_load_by_level_range() {
    let data = dist::game_data_owned().magic_lamp;
    assert_eq!(data.lamps().len(), 20);
    assert_eq!(
        data.lamps()[0],
        Lamp {
            grade: 1,
            exp: 800_000,
            sp: 27_000,
            chance: 20.0,
            from_level: 1,
            to_level: 44,
        }
    );
    assert_eq!(data.lamps()[19].to_level, 999);
}

#[test]
fn a_kill_charges_at_least_the_levels_share() {
    let (mut world, mut rx) = lamp_world();
    drain(&mut rx);
    // Level 30: 3% of 10,000,000 beats the kill's 1,000 exp; a mob two
    // levels up adds 20%; the charge rate takes a tenth.
    magic_lamp::add_lamp_exp(&mut world, ME, 1_000.0, 32, true);
    assert_eq!(charge(&world, ME), 360_000);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_MAGICLAMP_INFO).expect("info");
    assert_eq!(int_at(&pkt, 3), 36_000, "the charge over 10");

    // A mob five levels down takes the whole charge away.
    magic_lamp::add_lamp_exp(&mut world, ME, 1_000.0, 25, true);
    assert_eq!(charge(&world, ME), 360_000);

    // Off, nothing.
    world.cfg.magic_lamp.enabled = false;
    magic_lamp::add_lamp_exp(&mut world, ME, 1_000.0, 32, true);
    assert_eq!(charge(&world, ME), 360_000);
}

#[test]
fn a_full_lamp_fires_one_lamp_and_keeps_the_rest() {
    let (mut world, mut rx) = lamp_world();
    green_only(&mut world);
    set_charge(&mut world, ME, 9_900_000);
    let before = exp_of(&world, ME);
    drain(&mut rx);
    magic_lamp::add_lamp_exp(&mut world, ME, 1_000.0, 30, true);
    assert_eq!(charge(&world, ME), 200_000);
    assert_eq!(exp_of(&world, ME) - before, 10);
    let out = drain(&mut rx);
    let result = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_MAGICLAMP_RESULT))
        .expect("result");
    assert_eq!(i64::from_le_bytes(result[3..11].try_into().unwrap()), 10);
    assert_eq!(int_at(result, 11), 4, "green");
    let infos: Vec<i32> = out
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_MAGICLAMP_INFO))
        .map(|p| int_at(p, 3))
        .collect();
    assert_eq!(infos, vec![990_000, 20_000], "the old charge, then the new");

    // Twice the full lamp still fires once.
    set_charge(&mut world, ME, 9_900_000);
    let before = exp_of(&world, ME);
    magic_lamp::add_lamp_exp(&mut world, ME, 15_000_000.0, 30, false);
    assert_eq!(charge(&world, ME), 4_900_000);
    assert_eq!(exp_of(&world, ME) - before, 10);
}

#[test]
fn the_rate_effect_shows_but_never_charges() {
    let (mut world, mut rx) = lamp_world();
    // Blessed by Sayha, level 4: three adds.
    let skill = world.data.skill_data.get(45408, 4).cloned().unwrap();
    let stats: Vec<Stat> = skill
        .effects
        .iter()
        .filter_map(|e| match e {
            crate::model::skill::effects::SkillEffect::StatModifier(m) => Some(m.stat),
            _ => None,
        })
        .collect();
    assert_eq!(
        stats,
        vec![
            Stat::MagicLampExpRate,
            Stat::LampBonusExp,
            Stat::LampBonusBuffsCount
        ]
    );

    {
        let mods = world
            .objects
            .get_component_mut::<StatModifiers>(&ME)
            .unwrap();
        mods.add.insert(Stat::MagicLampExpRate, 100.0);
        mods.add.insert(Stat::LampBonusExp, 100.0);
        mods.add.insert(Stat::LampBonusBuffsCount, 1.0);
    }
    magic_lamp::add_lamp_exp(&mut world, ME, 1_000.0, 30, true);
    assert_eq!(charge(&world, ME), 300_000, "getMul reads no add");

    drain(&mut rx);
    magic_lamp::on_stats_recomputed(&world, ME);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_MAGICLAMP_INFO).expect("pump's info");
    assert_eq!(
        (int_at(&pkt, 3), int_at(&pkt, 7), int_at(&pkt, 11)),
        (30_000, 1, 100),
        "charge / 10, buff count, bonus"
    );
}

#[test]
fn modify_points_charges_without_the_rate() {
    let (mut world, _rx) = lamp_world();
    magic_lamp::modify_points(&mut world, ME, 10);
    assert_eq!(charge(&world, ME), 3_000_000);
}

#[test]
fn a_party_kill_charges_each_member_who_earned_exp() {
    let (mut world, _rx) = lamp_world();
    let _rx2 = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    at_level_30(&mut world, OTHER);
    let mut t = crate::data::npc_data::default_template(20002);
    t.type_name = "Monster".into();
    t.level = 30;
    world.data.npc_data.insert_for_test(t.clone());
    crate::game_loop::party::distribute_xp_and_sp(
        &mut world,
        &[(ME, 30), (OTHER, 30)],
        30,
        200.0,
        0.0,
        &t,
        None,
        false,
    );
    assert_eq!(charge(&world, ME), 300_000);
    assert_eq!(charge(&world, OTHER), 300_000);
}

/// `calculateExpSpPartyCutoff` (HIGHFIVE): a member outside every gap is
/// granted no exp, yet Java still returns the unscaled value, so the lamp (and
/// the other `exp > 0` legs) charge for them anyway.
#[test]
fn a_member_outside_every_highfive_gap_still_charges_the_lamp() {
    let (mut world, _rx) = lamp_world();
    let _rx2 = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    at_level_30(&mut world, OTHER);
    world.cfg.character.party_xp_cutoff_method = "highfive".into();
    world.cfg.character.party_xp_cutoff_gaps = vec![(0, 3)];
    world.cfg.character.party_xp_cutoff_gap_percents = vec![100];
    let mut t = crate::data::npc_data::default_template(20002);
    t.type_name = "Monster".into();
    t.level = 30;
    world.data.npc_data.insert_for_test(t.clone());
    let exp_before = world
        .objects
        .get_component::<crate::model::Player>(&OTHER)
        .unwrap()
        .exp;
    crate::game_loop::party::distribute_xp_and_sp(
        &mut world,
        &[(ME, 30), (OTHER, 10)], // OTHER is 20 below the top: no gap
        30,
        200.0,
        0.0,
        &t,
        None,
        false,
    );
    let exp_after = world
        .objects
        .get_component::<crate::model::Player>(&OTHER)
        .unwrap()
        .exp;
    assert_eq!(exp_after, exp_before, "no exp granted outside the gaps");
    assert!(charge(&world, OTHER) > 0, "the lamp still charges");
    assert!(charge(&world, ME) > 0);
}
