use super::*;

use crate::game_loop::skills::enchant_sub_level;
use data::enchant_skill_groups::EnchantSkillCost;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{OperateType, TargetType};

const CASTER: i32 = 2001;
const CID: u32 = 1;
const SKILL: i32 = 9500;
const CODEX: i32 = 30297;
const ADENA: i32 = 57;

fn install_enchant_data(world: &mut World) {
    let base = Skill {
        id: SKILL,
        level: 40,
        name: "Test Nuke".into(),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        effect_point: -100,
        magic_type: 1,
        effects: vec![SkillEffect::MagicalDamage {
            power: 1.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(base.clone());
    for sub in 1001..=1005 {
        world.data.skill_data.insert_enchanted_for_test(Skill {
            sub_level: sub,
            effects: vec![SkillEffect::MagicalDamage {
                power: 1.0 + f64::from(sub - 1000) * 10.0,
                debuff_modifier: 1.0,
                races: Vec::new(),
                race_modifier: 1.0,
            }],
            ..base.clone()
        });
    }
    world
        .data
        .skill_data
        .insert_route_for_test(SKILL, 40, (1001, 1005));
    for step in 1..=5 {
        let mut cost = EnchantSkillCost {
            level: step,
            enchant_fail_level: 3,
            ..Default::default()
        };
        cost.sp.insert("NORMAL".into(), 1000);
        cost.sp.insert("BLESSED".into(), 1000);
        cost.chance.insert("NORMAL".into(), 90);
        cost.chance.insert("BLESSED".into(), 90);
        cost.items
            .insert("NORMAL".into(), vec![(CODEX, 1), (ADENA, 500)]);
        cost.items
            .insert("BLESSED".into(), vec![(CODEX, 1), (ADENA, 500)]);
        world.data.enchant_skill_groups.insert_for_test(cost);
    }
}

fn enchanter(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    enchanter_of(world, "SIXTH_CLASS_GROUP")
}

fn enchanter_of(world: &mut World, class_group: &str) -> UnboundedReceiver<bytes::Bytes> {
    let out = ingame_caster(world, CID, CASTER, 0, 0);
    install_enchant_data(world);
    let class_id = world.player(CASTER).class_id;
    world
        .data
        .categories
        .insert_for_test(class_group, &[class_id]);
    world.comp_mut::<SkillBook>(CASTER).0.insert(SKILL, 40);
    world.player_mut(CASTER).sp = 100_000;
    give_item(world, CASTER, 990_101, CODEX, 10);
    give_item(world, CASTER, 990_102, ADENA, 100_000);
    out
}

fn enchant_body(ty: i32, skill_id: i32, level: i16, sub: i16) -> Vec<u8> {
    packet_body(&[&ty, &skill_id, &level, &sub])
}

fn enchant(world: &mut World, ty: i32, sub: i16, roll: i32) {
    world.clear_forced_rolls();
    world.force_roll(roll);
    enchant::handle_request_enchant_skill(world, CID, &enchant_body(ty, SKILL, 40, sub));
    world.clear_forced_rolls();
}

#[test]
fn a_successful_enchant_applies_and_casts_stronger() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 100, 0, 0);
    set_hp_pool(&mut world, mob, 100_000.0, 100_000);
    let sp_before = world.player(CASTER).sp;
    let adena_before = count_of_item(&world, CASTER, ADENA);

    let hp0 = world.vitals(mob).cur_hp;
    world.force_rolls([0, 0, 0, 0]);
    let plain = world.data.skill_data.get(SKILL, 40).unwrap().clone();
    effects::apply_skill_effects(&mut world, CASTER, mob, &plain);
    world.clear_forced_rolls();
    let base_damage = hp0 - world.vitals(mob).cur_hp;

    enchant(&mut world, 0, 1001, 0);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1001, "+1 landed");
    assert_eq!(
        count_of_item(&world, CASTER, CODEX),
        9,
        "one codex consumed on the +1 step"
    );
    assert_eq!(
        count_of_item(&world, CASTER, ADENA),
        adena_before - 500,
        "the adena holder too"
    );
    assert_eq!(world.player(CASTER).sp, sp_before - 1000, "SP paid");

    let hp1 = world.vitals(mob).cur_hp;
    world.force_rolls([0, 0, 0, 0]);
    use_magic_on(&mut world, CID, CASTER, SKILL, false, false, Some(mob));
    advance_ticks(&mut world, 12);
    world.clear_forced_rolls();
    let enchanted_damage = hp1 - world.vitals(mob).cur_hp;
    assert!(
        enchanted_damage > base_damage * 5.0,
        "the +1 variant's power 11 beats the base power 1: {enchanted_damage} vs {base_damage}"
    );
}

#[test]
fn every_step_takes_the_codex_and_the_adena() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(count_of_item(&world, CASTER, CODEX), 9);
    let adena_after_first = count_of_item(&world, CASTER, ADENA);
    drain(&mut out);

    enchant(&mut world, 0, 1002, 0);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1002);
    assert_eq!(
        count_of_item(&world, CASTER, CODEX),
        8,
        "the +2 step takes a codex too"
    );
    assert_eq!(
        count_of_item(&world, CASTER, ADENA),
        adena_after_first - 500,
        "and the row's adena, nothing more"
    );
    let pkts = drain(&mut out);
    assert!(
        has_sm(&pkts, server_packets::sm_ids::S1_DISAPPEARED),
        "the codex's disappear message"
    );
    assert!(
        has_sm(&pkts, server_packets::sm_ids::S1_ADENA_DISAPPEARED),
        "the fee's adena message"
    );
}

#[test]
fn a_missing_item_refuses_a_later_step() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    let left = count_of_item(&world, CASTER, CODEX);
    assert!(crate::game_loop::character::inventory::take_items(
        &mut world, CID, CASTER, CODEX, left
    ));
    let adena_before = count_of_item(&world, CASTER, ADENA);
    let sp_before = world.player(CASTER).sp;
    drain(&mut out);

    enchant(&mut world, 0, 1002, 0);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1001, "still +1");
    assert_eq!(
        count_of_item(&world, CASTER, ADENA),
        adena_before,
        "no adena taken"
    );
    assert_eq!(world.player(CASTER).sp, sp_before, "no SP taken");
    let pkts = drain(&mut out);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ALL_OF_THE_ITEMS_NEEDED_TO_ENCHANT_THAT_SKILL
    ));
    assert!(
        !pkts.iter().any(|p| is_ex(p, 0xA8)),
        "no ExEnchantSkillResult: the attempt never happened"
    );
}

#[test]
fn the_window_is_refreshed_after_an_attempt() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    drain(&mut out);

    enchant(&mut world, 0, 1001, 0);
    let pkts = drain(&mut out);
    let pos = |sub: i16| pkts.iter().position(|p| is_ex(p, sub));
    let (result, info, detail) = (pos(0xA8), pos(0x2A), pos(0x5F));
    assert!(result.is_some(), "ExEnchantSkillResult");
    assert!(result < info, "ExEnchantSkillInfo follows the result");
    assert!(info < detail, "ExEnchantSkillInfoDetail follows the info");

    let info = &pkts[info.unwrap()];
    assert_eq!(i32::from_le_bytes(info[3..7].try_into().unwrap()), SKILL);
    assert_eq!(i16::from_le_bytes([info[7], info[8]]), 40);
    assert_eq!(i16::from_le_bytes([info[9], info[10]]), 1001, "now +1");

    let detail = &pkts[detail.unwrap()];
    assert_eq!(i32::from_le_bytes(detail[3..7].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(detail[7..11].try_into().unwrap()), SKILL);
    assert_eq!(i16::from_le_bytes([detail[11], detail[12]]), 40);
    assert_eq!(
        i16::from_le_bytes([detail[13], detail[14]]),
        1002,
        "the next step"
    );
    assert_eq!(
        i64::from_le_bytes(detail[15..23].try_into().unwrap()),
        1000,
        "its SP price"
    );
    assert_eq!(i32s(&detail[23..31]), [90, 2], "the chance, codex + adena");
}

#[test]
fn the_refreshed_detail_stops_at_the_last_step() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    for step in 0..5 {
        enchant(&mut world, 0, 1001 + step, 0);
    }
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1005);
    let pkts = drain(&mut out);
    let detail = pkts.iter().rev().find(|p| is_ex(p, 0x5F)).unwrap();
    assert_eq!(i16::from_le_bytes([detail[13], detail[14]]), 1005);
}

fn info_detail(
    world: &mut World,
    out: &mut UnboundedReceiver<bytes::Bytes>,
    ty: i32,
    sub: i16,
) -> Option<Vec<u8>> {
    let body = enchant_body(ty, SKILL, 40, sub);
    enchant::handle_request_enchant_skill_info_detail(world, CID, &body);
    drain(out).into_iter().find(|p| is_ex(p, 0x5F))
}

#[test]
fn info_detail_answers_untrain_and_unknown_steps() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    drain(&mut out);

    // UNTRAIN (ordinal 2) lists nothing: SP 0, chance 100, no items.
    let detail = info_detail(&mut world, &mut out, 2, 1002).expect("answered");
    assert_eq!(i32::from_le_bytes(detail[3..7].try_into().unwrap()), 2);
    assert_eq!(i64::from_le_bytes(detail[15..23].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(detail[23..27].try_into().unwrap()), 100);
    assert_eq!(i32::from_le_bytes(detail[27..31].try_into().unwrap()), 0);

    let detail = info_detail(&mut world, &mut out, 0, 1009).expect("answered");
    assert_eq!(detail.len(), 15, "opcode + type, skill id, level, sub");

    assert_eq!(info_detail(&mut world, &mut out, 5, 1002), None);
}

#[test]
fn an_immortal_failure_has_no_message() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    drain(&mut out);

    // No IMMORTAL chance row means 100; only a roll above it fails.
    enchant(&mut world, 4, 1002, 101);
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        1001,
        "the step is kept"
    );
    let pkts = drain(&mut out);
    assert!(pkts.iter().any(|p| is_ex(p, 0xA8)), "the result is sent");
    assert!(!has_sm(
        &pkts,
        server_packets::sm_ids::SKILL_ENCHANT_FAILED_CURRENT_LEVEL_OF_ENCHANT_SKILL_S1_WILL_REMAIN_UNCHANGED
    ));
    assert!(!has_sm(
        &pkts,
        server_packets::sm_ids::SKILL_ENCHANT_FAILED_THE_SKILL_WILL_BE_INITIALIZED
    ));
}

fn step_after(world: &mut World, ty: i32, sub: i16, roll: i32) -> i32 {
    enchant(world, ty, sub, roll);
    enchant_sub_level(world, CASTER, SKILL)
}

#[test]
fn failure_modes_normal_resets_blessed_keeps() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    for step in 0..4 {
        enchant(&mut world, 0, 1001 + step, 0);
    }
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        1004,
        "worked up to +4"
    );

    assert_eq!(
        step_after(&mut world, 0, 1005, 99),
        1003,
        "NORMAL fail drops to the fail step"
    );

    assert_eq!(step_after(&mut world, 0, 1004, 0), 1004);
    assert_eq!(
        step_after(&mut world, 1, 1005, 99),
        1004,
        "BLESSED fail keeps the step"
    );
}

#[test]
fn only_the_next_step_of_a_route_is_accepted() {
    const NORMAL: i32 = 0;
    const CHANGE: i32 = 3;
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    for (label, ty, target, step, codices) in [
        ("+0 to +3", NORMAL, 1003, 0, 10),
        ("a change at +0", CHANGE, 1001, 0, 10),
        ("+0 to +1", NORMAL, 1001, 1001, 9),
        ("+1 to +4", NORMAL, 1004, 1001, 9),
    ] {
        enchant(&mut world, ty, target, 0);
        assert_eq!(
            enchant_sub_level(&world, CASTER, SKILL),
            step,
            "{label}: the step"
        );
        let left = count_of_item(&world, CASTER, CODEX);
        assert_eq!(left, codices, "{label}: the codices left");
    }
}

#[test]
fn sp_is_checked_before_the_items_are_taken() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    world.player_mut(CASTER).sp = 10;
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 0, "no enchant");
    assert!(has_sm(
        &drain(&mut out),
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_ENCHANT_THAT_SKILL
    ));
    assert_eq!(
        count_of_item(&world, CASTER, CODEX),
        10,
        "the codex is kept"
    );
    assert_eq!(
        count_of_item(&world, CASTER, ADENA),
        100_000,
        "the fee is kept"
    );
    assert_eq!(world.player(CASTER).sp, 10, "SP untouched");
}

#[test]
fn a_roll_at_the_chance_fails() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    assert_eq!(
        step_after(&mut world, 0, 1001, 90),
        0,
        "90 is not below the chance of 90"
    );
    assert_eq!(step_after(&mut world, 0, 1001, 89), 1001);
}

/// A failed route change resets like a NORMAL failure: the sub-level becomes
/// the bare `enchantFailLevel` (3).
#[test]
fn a_failed_route_change_drops_to_the_fail_step() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    for sub in 2001..=2005 {
        let mut skill = world.data.skill_data.get(SKILL, 40).unwrap().clone();
        skill.sub_level = sub;
        world.data.skill_data.insert_enchanted_for_test(skill);
    }
    world
        .data
        .skill_data
        .insert_route_for_test(SKILL, 40, (2001, 2005));
    for step in 1..=5 {
        let mut cost = world
            .data
            .enchant_skill_groups
            .cost_for(step)
            .unwrap()
            .clone();
        cost.chance.insert("CHANGE".into(), 50);
        world.data.enchant_skill_groups.insert_for_test(cost);
    }
    for step in 0..4 {
        enchant(&mut world, 0, 1001 + step, 0);
    }
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1004);
    drain(&mut out);

    enchant(&mut world, 3, 2004, 50);
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        1003,
        "route base + fail level"
    );
    assert!(has_sm(
        &drain(&mut out),
        server_packets::sm_ids::SKILL_ENCHANT_FAILED_THE_SKILL_WILL_BE_INITIALIZED
    ));
    enchant(&mut world, 3, 2003, 0);
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        2003,
        "a change still works"
    );
}

#[test]
fn the_class_gate_refuses_lower_classes() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter_of(&mut world, "FOURTH_CLASS_GROUP");
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 0);
    assert_eq!(count_of_item(&world, CASTER, CODEX), 10, "nothing consumed");
}

#[test]
fn enchants_survive_the_load_path() {
    let (world, _db, _l) = cast_test_world();
    let mut chr = dummy_char(CASTER, "Enchanted");
    chr.skills = vec![(SKILL, 40, 1003), (1177, 1, 0)];
    let player = Player::from_char(&world.data, &chr);
    assert_eq!(player.skills.0.get(&SKILL), Some(&40));
    assert_eq!(player.skill_enchants.0.get(&SKILL), Some(&1003));

    let pkt = network::enter_world::skill_list(
        &player.skills,
        &player.skill_enchants,
        &model::components::skills::ClanSkills::default(),
        &model::components::skills::OptionSkills::default(),
        false,
        &world.data,
    );
    // Entry layout: d passive, h level, h sub, d id, …: find the skill's id and
    // read the sub two bytes back.
    let bytes = pkt.as_slice();
    let mut found = false;
    for i in 0..bytes.len().saturating_sub(4) {
        if bytes[i..i + 4] == SKILL.to_le_bytes() {
            let sub = i16::from_le_bytes([bytes[i - 2], bytes[i - 1]]);
            assert_eq!(sub, 1003, "SkillList carries the +3");
            found = true;
        }
    }
    assert!(found, "the skill is in the list");
}

#[test]
fn enchant_refused_while_busy() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);

    world.player_mut(CASTER).selling_buffs = true;
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        0,
        "sell-buff store refusal"
    );
    assert_eq!(count_of_item(&world, CASTER, CODEX), 10, "nothing consumed");

    {
        let p = world.player_mut(CASTER);
        p.selling_buffs = false;
        p.transform_id = 101;
    }
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        0,
        "transformed refusal"
    );

    world.player_mut(CASTER).transform_id = 0;
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(
        enchant_sub_level(&world, CASTER, SKILL),
        1001,
        "goes through once idle"
    );
}

#[test]
fn enchant_carries_the_running_cooldown() {
    use data::model::components::skills::Reuses;

    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);

    let until = world.tick + 1_000;
    let arm_reuse = |world: &mut World| {
        let mut map = rustc_hash::FxHashMap::default();
        map.insert(
            SKILL,
            model::SkillReuse {
                skill_level: 40,
                until_tick: until,
                total_ms: 600_000,
            },
        );
        world.objects.add_components(&CASTER, Reuses(map));
    };
    let reuse = |world: &World| {
        world
            .objects
            .get_component::<Reuses>(&CASTER)
            .and_then(|r| r.0.get(&SKILL).copied())
            .map(|r| (r.until_tick, r.total_ms))
    };
    let carried = Some((until, 100_000));

    arm_reuse(&mut world);
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1001);
    assert_eq!(reuse(&world), carried, "success carries the cooldown");

    arm_reuse(&mut world);
    enchant(&mut world, 1, 1002, 95);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1001);
    assert_eq!(
        reuse(&world),
        Some((until, 600_000)),
        "a BLESSED failure touches nothing"
    );

    enchant(&mut world, 0, 1002, 95);
    assert_eq!(enchant_sub_level(&world, CASTER, SKILL), 1003);
    assert_eq!(
        reuse(&world),
        carried,
        "a NORMAL failure carries the cooldown to the reset skill"
    );
}
