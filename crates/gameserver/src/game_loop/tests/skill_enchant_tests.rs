//! Skill enchanting slice 2 (PLAN_G19_SKILL_ENCHANT.md): the
//! `RequestExEnchantSkill` transaction — success, the NORMAL/BLESSED failure
//! split, the step validation, the payment (every listed item at every step,
//! SP checked before anything is taken), the window refresh after an attempt, the
//! carried cooldown, and the enchanted variant reaching both the cast pipeline
//! and the load path.

use super::*;

use data::enchant_skill_groups::EnchantSkillCost;
use data::model::components::skills::SkillEnchants;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{OperateType, TargetType};

const CASTER: i32 = 2001;
const CID: u32 = 1;
const SKILL: i32 = 9500;
const CODEX: i32 = 30297;
const ADENA: i32 = 57;

/// The test skill at level 40 with a +1/+2 route on `power`.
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
            // A big, visible power step so the cast test can tell +N landed.
            effects: vec![SkillEffect::MagicalDamage {
                power: 1.0 + (sub - 1000) as f64 * 10.0,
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

/// An awakened caster who knows the skill, with SP and reagents.
fn enchanter(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let out = ingame_caster(world, CID, CASTER, 0, 0);
    install_enchant_data(world);
    // The gate reads `SIXTH_CLASS_GROUP` off CategoryData; the fixture
    // player's class id must be a member.
    let class_id = world
        .objects
        .get_component::<Player>(&CASTER)
        .unwrap()
        .class_id;
    world
        .data
        .categories
        .insert_for_test("SIXTH_CLASS_GROUP", &[class_id]);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(SKILL, 40);
    if let Some(p) = world.objects.get_component_mut::<Player>(&CASTER) {
        p.sp = 100_000;
    }
    {
        let World { objects, data, .. } = world;
        let inv = objects.get_component_mut::<Inventory>(&CASTER).unwrap();
        inv.add_item(&data.item_data, 990_101, CODEX, 10);
        inv.add_item(&data.item_data, 990_102, ADENA, 100_000);
    }
    out
}

fn enchant_body(ty: i32, skill_id: i32, level: i16, sub: i16) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(ty);
    w.write_i32(skill_id);
    w.write_i16(level);
    w.write_i16(sub);
    w.into_bytes()
}

fn sub_of(world: &World, oid: i32, skill: i32) -> i32 {
    world
        .objects
        .get_component::<SkillEnchants>(&oid)
        .and_then(|e| e.0.get(&skill).copied())
        .unwrap_or(0)
}

fn count_of(world: &World, oid: i32, item: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|i| i.count_of(item))
        .unwrap_or(0)
}

fn enchant(world: &mut World, ty: i32, sub: i16, roll: i32) {
    world.clear_forced_rolls();
    world.force_roll(roll);
    enchant::handle_request_enchant_skill(world, CID, &enchant_body(ty, SKILL, 40, sub));
    world.clear_forced_rolls();
}

/// The +1 happy path: codex + adena + SP paid, the sub-level lands, and the
/// next cast fires the enchanted variant (its beefed-up power shows in the
/// damage).
#[test]
fn a_successful_enchant_applies_and_casts_stronger() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 100, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&mob).unwrap();
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    let sp_before = world.objects.get_component::<Player>(&CASTER).unwrap().sp;
    let adena_before = count_of(&world, CASTER, ADENA);

    // Baseline damage at +0 (pinned RNG tape, same as the attribute tests).
    let hp0 = world.objects.get_component::<Vitals>(&mob).unwrap().cur_hp;
    world.force_rolls([0, 0, 0, 0]);
    let plain = world.data.skill_data.get(SKILL, 40).unwrap().clone();
    effects::apply_skill_effects(&mut world, CASTER, mob, &plain);
    world.clear_forced_rolls();
    let base_damage = hp0 - world.objects.get_component::<Vitals>(&mob).unwrap().cur_hp;

    enchant(&mut world, 0, 1001, 0); // NORMAL, roll 0 ≤ 90 → success
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "+1 landed");
    assert_eq!(
        count_of(&world, CASTER, CODEX),
        9,
        "one codex consumed on the +1 step"
    );
    assert_eq!(
        count_of(&world, CASTER, ADENA),
        adena_before - 500,
        "the adena holder too"
    );
    assert_eq!(
        world.objects.get_component::<Player>(&CASTER).unwrap().sp,
        sp_before - 1000,
        "SP paid"
    );

    // The cast pipeline resolves the +1 variant: same tape, bigger hit.
    let hp1 = world.objects.get_component::<Vitals>(&mob).unwrap().cur_hp;
    world.force_rolls([0, 0, 0, 0]);
    use_magic_on(&mut world, CID, CASTER, SKILL, false, false, Some(mob));
    // The nuke has hit_time 0 → launch/finish next ticks.
    advance_ticks(&mut world, 12);
    world.clear_forced_rolls();
    let enchanted_damage = hp1 - world.objects.get_component::<Vitals>(&mob).unwrap().cur_hp;
    assert!(
        enchanted_damage > base_damage * 5.0,
        "the +1 variant's power 11 beats the base power 1: {enchanted_damage} vs {base_damage}"
    );
}

/// Every step takes each item its cost row lists — the codex and the adena
/// — and says so (`destroyItemByItemId(…, sendMessage = true)`).
#[test]
fn every_step_takes_the_codex_and_the_adena() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(count_of(&world, CASTER, CODEX), 9);
    let adena_after_first = count_of(&world, CASTER, ADENA);
    drain(&mut out);

    enchant(&mut world, 0, 1002, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1002);
    assert_eq!(
        count_of(&world, CASTER, CODEX),
        8,
        "the +2 step takes a codex too"
    );
    assert_eq!(
        count_of(&world, CASTER, ADENA),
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

/// A missing item refuses the attempt at any step, with the message and
/// nothing taken.
#[test]
fn a_missing_item_refuses_a_later_step() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    // Spend the rest of the codices.
    let left = count_of(&world, CASTER, CODEX);
    assert!(crate::game_loop::character::inventory::take_items(
        &mut world, CID, CASTER, CODEX, left
    ));
    let adena_before = count_of(&world, CASTER, ADENA);
    let sp_before = world.objects.get_component::<Player>(&CASTER).unwrap().sp;
    drain(&mut out);

    enchant(&mut world, 0, 1002, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "still +1");
    assert_eq!(
        count_of(&world, CASTER, ADENA),
        adena_before,
        "no adena taken"
    );
    assert_eq!(
        world.objects.get_component::<Player>(&CASTER).unwrap().sp,
        sp_before,
        "no SP taken"
    );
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

/// After the attempt the window is refreshed: `ExEnchantSkillResult`, then
/// `ExEnchantSkillInfo` for the skill as now known, then
/// `ExEnchantSkillInfoDetail` for the next step of its route.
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
    assert_eq!(i32::from_le_bytes(detail[23..27].try_into().unwrap()), 90);
    assert_eq!(
        i32::from_le_bytes(detail[27..31].try_into().unwrap()),
        2,
        "codex + adena"
    );
}

/// At the route's last step the refreshed detail stays on that step.
#[test]
fn the_refreshed_detail_stops_at_the_last_step() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    for step in 0..5 {
        enchant(&mut world, 0, 1001 + step, 0);
    }
    assert_eq!(sub_of(&world, CASTER, SKILL), 1005);
    let pkts = drain(&mut out);
    let detail = pkts.iter().rev().find(|p| is_ex(p, 0x5F)).unwrap();
    assert_eq!(i16::from_le_bytes([detail[13], detail[14]]), 1005);
}

/// `RequestExEnchantSkillInfoDetail` answers any in-range type — UNTRAIN
/// included — and sends the bare header when the step has no cost row.
#[test]
fn info_detail_answers_untrain_and_unknown_steps() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    drain(&mut out);

    // UNTRAIN (ordinal 2): the row lists nothing for it — SP 0, chance 100,
    // no items.
    enchant::handle_request_enchant_skill_info_detail(
        &mut world,
        CID,
        &enchant_body(2, SKILL, 40, 1002),
    );
    let pkts = drain(&mut out);
    let detail = pkts.iter().find(|p| is_ex(p, 0x5F)).expect("answered");
    assert_eq!(i32::from_le_bytes(detail[3..7].try_into().unwrap()), 2);
    assert_eq!(i64::from_le_bytes(detail[15..23].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(detail[23..27].try_into().unwrap()), 100);
    assert_eq!(i32::from_le_bytes(detail[27..31].try_into().unwrap()), 0);

    // Step 9 has no cost row here: the four header fields and nothing else.
    enchant::handle_request_enchant_skill_info_detail(
        &mut world,
        CID,
        &enchant_body(0, SKILL, 40, 1009),
    );
    let pkts = drain(&mut out);
    let detail = pkts.iter().find(|p| is_ex(p, 0x5F)).expect("answered");
    assert_eq!(detail.len(), 15, "opcode + type, skill id, level, sub");

    // An ordinal past the enum is not answered.
    enchant::handle_request_enchant_skill_info_detail(
        &mut world,
        CID,
        &enchant_body(5, SKILL, 40, 1002),
    );
    assert!(!drain(&mut out).iter().any(|p| is_ex(p, 0x5F)));
}

/// Only NORMAL and BLESSED failures carry a message; an IMMORTAL failure
/// sends the result alone and leaves the step.
#[test]
fn an_immortal_failure_has_no_message() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    drain(&mut out);

    // No IMMORTAL chance row → 100; only a roll above it fails.
    enchant(&mut world, 4, 1002, 101);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "the step is kept");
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

/// A NORMAL failure drops the route to the row's `enchantFailLevel`; a
/// BLESSED failure keeps the current step.
#[test]
fn failure_modes_normal_resets_blessed_keeps() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    for step in 0..4 {
        enchant(&mut world, 0, 1001 + step, 0);
    }
    assert_eq!(sub_of(&world, CASTER, SKILL), 1004, "worked up to +4");

    // Roll 99, over the 90 % chance: failure. NORMAL: back to the route's
    // step 3 (`enchantFailLevel`).
    enchant(&mut world, 0, 1005, 99);
    assert_eq!(
        sub_of(&world, CASTER, SKILL),
        1003,
        "NORMAL fail drops to the fail step"
    );

    // Back to +4, then fail a BLESSED: the step must survive.
    enchant(&mut world, 0, 1004, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1004);
    enchant(&mut world, 1, 1005, 99);
    assert_eq!(
        sub_of(&world, CASTER, SKILL),
        1004,
        "BLESSED fail keeps the step"
    );
}

/// Step validation: an enchanted skill only advances by exactly one.
#[test]
fn skipping_steps_is_refused() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 0);
    let codex_before = count_of(&world, CASTER, CODEX);

    enchant(&mut world, 0, 1004, 0); // +1 → +4: refused before any payment
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "still +1");
    assert_eq!(
        count_of(&world, CASTER, CODEX),
        codex_before,
        "nothing was charged"
    );
}

/// SP is checked before the reagents are taken (Java takes them first and
/// then refuses, so a broke enchanter loses them for nothing).
#[test]
fn sp_is_checked_before_the_items_are_taken() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    if let Some(p) = world.objects.get_component_mut::<Player>(&CASTER) {
        p.sp = 10; // below the 1000 cost
    }
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "no enchant");
    assert!(has_sm(
        &drain(&mut out),
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_ENCHANT_THAT_SKILL
    ));
    assert_eq!(count_of(&world, CASTER, CODEX), 10, "the codex is kept");
    assert_eq!(count_of(&world, CASTER, ADENA), 100_000, "the fee is kept");
    assert_eq!(
        world.objects.get_component::<Player>(&CASTER).unwrap().sp,
        10,
        "SP untouched"
    );
}

/// An unenchanted skill only goes to the first step of a route, and a route
/// change needs a route (Java skips the step check at +0).
#[test]
fn an_unenchanted_skill_starts_at_the_first_step() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    enchant(&mut world, 0, 1003, 0); // +0 → +3
    enchant(&mut world, 3, 1001, 0); // CHANGE on +0
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "still +0");
    assert_eq!(count_of(&world, CASTER, CODEX), 10, "nothing was charged");
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001);
}

/// The roll succeeds below the listed chance: a roll equal to it fails
/// (Java's `<=` gives one point more).
#[test]
fn a_roll_at_the_chance_fails() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    enchant(&mut world, 0, 1001, 90); // chance 90
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "90 is not below 90");
    enchant(&mut world, 0, 1001, 89);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001);
}

/// A failed route change resets like a NORMAL failure, to the route's fail
/// step (Java sets the bare `enchantFailLevel`, 3, as the sub-level).
#[test]
fn a_failed_route_change_drops_to_the_fail_step() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    // A second route, and a 50% CHANGE row on every step.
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
    assert_eq!(sub_of(&world, CASTER, SKILL), 1004);
    drain(&mut out);

    enchant(&mut world, 3, 2004, 50); // CHANGE, roll 50 of 50: failure
    assert_eq!(
        sub_of(&world, CASTER, SKILL),
        1003,
        "route base + fail level"
    );
    assert!(has_sm(
        &drain(&mut out),
        server_packets::sm_ids::SKILL_ENCHANT_FAILED_THE_SKILL_WILL_BE_INITIALIZED
    ));
    enchant(&mut world, 3, 2003, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 2003, "a change still works");
}

/// Only an awakened class may enchant: a third-class player
/// (`FOURTH_CLASS_GROUP`) is refused outright.
#[test]
fn the_class_gate_refuses_lower_classes() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    install_enchant_data(&mut world);
    let class_id = world
        .objects
        .get_component::<Player>(&CASTER)
        .unwrap()
        .class_id;
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[class_id]);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(SKILL, 40);
    if let Some(p) = world.objects.get_component_mut::<Player>(&CASTER) {
        p.sp = 100_000;
    }
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&CASTER).unwrap();
        inv.add_item(&data.item_data, 990_101, CODEX, 10);
        inv.add_item(&data.item_data, 990_102, ADENA, 100_000);
    }
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0);
    assert_eq!(count_of(&world, CASTER, CODEX), 10, "nothing consumed");
}

/// The load path: `character_skills` rows with a sub-level rebuild both the
/// book and the enchant map, and the `SkillList` packet carries the +N.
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
    // Entry layout: d passive, h level, h sub, d id, … — find our skill's id
    // and read the sub two bytes back.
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

/// The transaction-only busy refusals (`RequestExEnchantSkill.runImpl`):
/// a sell-buff store and a transformation both bounce the enchant with
/// nothing consumed, and the same request goes through once the player is
/// idle again.
#[test]
fn enchant_refused_while_busy() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);

    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .selling_buffs = true;
    enchant(&mut world, 0, 1001, 0); // the roll would succeed if it got that far
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "sell-buff store refusal");
    assert_eq!(count_of(&world, CASTER, CODEX), 10, "nothing consumed");

    {
        let p = world.objects.get_component_mut::<Player>(&CASTER).unwrap();
        p.selling_buffs = false;
        p.transform_id = 101;
    }
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "transformed refusal");

    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .transform_id = 0;
    enchant(&mut world, 0, 1001, 0);
    assert_eq!(
        sub_of(&world, CASTER, SKILL),
        1001,
        "goes through once idle"
    );
}

/// A running cooldown follows the skill through the enchant
/// (`addTimeStamp(enchantedSkill, remaining)`): the end tick stays, and the
/// stamp's full duration becomes the time that was left. A BLESSED failure
/// adds no skill, so it leaves the stamp as it was.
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
    // 1000 ticks of 100 ms left.
    let carried = Some((until, 100_000));

    arm_reuse(&mut world);
    enchant(&mut world, 0, 1001, 0); // NORMAL success: 0 → 1001
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001);
    assert_eq!(reuse(&world), carried, "success carries the cooldown");

    arm_reuse(&mut world);
    enchant(&mut world, 1, 1002, 95); // BLESSED failure: stays at 1001
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001);
    assert_eq!(
        reuse(&world),
        Some((until, 600_000)),
        "a BLESSED failure touches nothing"
    );

    enchant(&mut world, 0, 1002, 95); // NORMAL failure: 1001 → fail level 1003
    assert_eq!(sub_of(&world, CASTER, SKILL), 1003);
    assert_eq!(
        reuse(&world),
        carried,
        "a NORMAL failure carries the cooldown to the reset skill"
    );
}
