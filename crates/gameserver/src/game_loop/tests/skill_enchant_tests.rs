//! The Essence star skill enchant: `RequestExEnchantSkill`'s flat fee and
//! star-table roll, the exp pool's failure ladder, the step validation,
//! `RequestExSkillEnchantCharge`, and the enchanted variant reaching the cast
//! pipeline and the load path.

use super::*;

use crate::data::skill_enchant_data::{EnchantItemExp, EnchantStar, SkillEnchantEntry};
use crate::model::components::player::{PlayerVariables, SKILL_ENCHANT_STAR, SKILL_TRY_ENCHANT};
use crate::model::components::skills::SkillEnchants;
use crate::model::components::stats::Vitals;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::{OperateType, TargetType};

const CASTER: i32 = 2001;
const CID: u32 = 1;
const SKILL: i32 = 9500;
const ADENA: i32 = 57;
const TABLET: i32 = 90045;
const TABLET_OID: i32 = 990_101;
const FEE: i64 = 1_000_000;

/// The test skill at level 40 with +1…+3 on `power`, listed at star 0 with
/// the dist's odds (+1 50, +2 30, +3 10).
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
            abnormals: Vec::new(),
            abnormal_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(base.clone());
    for sub in 1001..=1003 {
        world.data.skill_data.insert_enchanted_for_test(Skill {
            sub_level: sub,
            // A big, visible power step so the cast test can tell +N landed.
            effects: vec![SkillEffect::MagicalDamage {
                power: 1.0 + (sub - 1000) as f64 * 10.0,
                debuff_modifier: 1.0,
                races: Vec::new(),
                race_modifier: 1.0,
                abnormals: Vec::new(),
                abnormal_modifier: 1.0,
                repeat_count: 1,
                chance_to_repeat: 0,
            }],
            ..base.clone()
        });
    }
    let data = &mut world.data.skill_enchant;
    data.insert_skill_for_test(
        SKILL,
        SkillEnchantEntry {
            star_level: 0,
            max_enchant_level: 3,
        },
    );
    data.insert_star_for_test(EnchantStar {
        level: 0,
        exp_max: 900_000,
        exp_on_fail: 90_000,
        fee_adena: 1_000,
    });
    for (level, chance) in [(0, 70), (1, 50), (2, 30), (3, 10), (4, 5)] {
        data.insert_chance_for_test(level, chance);
    }
    data.insert_item_for_test(
        0,
        EnchantItemExp {
            id: TABLET,
            exp: 10_000,
            star_level: 0,
        },
    );
}

/// A player who knows the skill, with adena and magic tablets.
fn enchanter(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let out = ingame_caster(world, CID, CASTER, 0, 0);
    install_enchant_data(world);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(SKILL, 40);
    world
        .objects
        .add_components(&CASTER, PlayerVariables::default());
    give_item(world, CASTER, TABLET_OID, TABLET, 100);
    give_item(world, CASTER, 990_102, ADENA, 10_000_000);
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

/// The star-0 pool's (exp, tries).
fn star0(world: &World) -> (i32, i32) {
    let v = world
        .objects
        .get_component::<PlayerVariables>(&CASTER)
        .unwrap();
    (
        v.get_int(&format!("{SKILL_ENCHANT_STAR}0"), 0),
        v.get_int(&format!("{SKILL_TRY_ENCHANT}0"), 1),
    )
}

fn enchant(world: &mut World, sub: i16, roll: i32) {
    world.clear_forced_rolls();
    world.force_roll(roll);
    enchant::handle_request_enchant_skill(world, CID, &enchant_body(0, SKILL, 40, sub));
    world.clear_forced_rolls();
}

fn charge(world: &mut World, items: &[(i32, i64)]) {
    let mut w = PacketWriter::new();
    w.write_i32(SKILL);
    w.write_i32(40);
    w.write_i32(0);
    w.write_i32(items.len() as i32);
    for &(oid, count) in items {
        w.write_i32(oid);
        w.write_i64(count);
    }
    enchant::handle_request_skill_enchant_charge(world, CID, &w.into_bytes());
}

/// The +1 happy path: the flat fee is paid, the sub-level lands, the pool
/// resets, the window refreshes, and the next cast fires the enchanted
/// variant (its beefed-up power shows in the damage).
#[test]
fn a_successful_enchant_applies_and_casts_stronger() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 100, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&mob).unwrap();
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    let adena_before = count_of(&world, CASTER, ADENA);

    // Baseline damage at +0 (pinned RNG tape, same as the attribute tests).
    let hp0 = world.objects.get_component::<Vitals>(&mob).unwrap().cur_hp;
    world.force_rolls([0, 0, 0, 0]);
    let plain = world.data.skill_data.get(SKILL, 40).unwrap().clone();
    effects::apply_skill_effects(&mut world, CASTER, mob, &plain);
    world.clear_forced_rolls();
    let base_damage = hp0 - world.objects.get_component::<Vitals>(&mob).unwrap().cur_hp;

    drain(&mut out);
    enchant(&mut world, 1001, 50); // roll 50 <= 50 → success
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "+1 landed");
    assert_eq!(count_of(&world, CASTER, ADENA), adena_before - FEE);
    assert_eq!(star0(&world), (0, 1), "a success empties the pool");
    let info = find_ex_opcode(&mut out, 0x33F).expect("ExSkillEnchantInfo");
    let int_at = |i: usize| i32::from_le_bytes(info[i..i + 4].try_into().unwrap());
    assert_eq!(int_at(3), SKILL);
    assert_eq!(int_at(7), 1001);
    assert_eq!(int_at(19), 3000, "the +2 odds (30) ×100");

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

/// Each failure keeps the step, sets the pool to 90000 × tries and counts
/// the try; a failure on a pool above 900000 empties it instead.
#[test]
fn failures_climb_the_exp_ladder() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    enchant(&mut world, 1001, 51); // 51 > 50 → failure
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "the step is kept");
    assert_eq!(star0(&world), (90_000, 2));
    enchant(&mut world, 1001, 99);
    assert_eq!(star0(&world), (180_000, 3));

    world
        .objects
        .get_component_mut::<PlayerVariables>(&CASTER)
        .unwrap()
        .set_int(&format!("{SKILL_ENCHANT_STAR}0"), 900_001);
    enchant(&mut world, 1001, 99);
    assert_eq!(star0(&world), (0, 3), "a full pool empties, the tries stay");
}

/// Once enchanted a skill only advances by exactly one, refused before the
/// fee; an unenchanted skill takes any step (Java checks only from +1 on).
#[test]
fn the_step_check_starts_at_plus_one() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    enchant(&mut world, 1002, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1002, "0 → +2 goes through");

    let adena = count_of(&world, CASTER, ADENA);
    enchant(&mut world, 1001, 0);
    assert_eq!(
        sub_of(&world, CASTER, SKILL),
        1002,
        "a step back is refused"
    );
    assert_eq!(
        count_of(&world, CASTER, ADENA),
        adena,
        "nothing was charged"
    );
}

/// A skill `SkillEnchantData` doesn't list is refused, and so is a player
/// short of the fee.
#[test]
fn unlisted_skills_and_short_purses_are_refused() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    world.data.skill_enchant = crate::data::skill_enchant_data::SkillEnchantData::empty();
    enchant(&mut world, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "not enchantable");

    install_enchant_data(&mut world);
    let adena = count_of(&world, CASTER, ADENA);
    inventory::take_items(&mut world, CID, CASTER, ADENA, adena - FEE + 1);
    enchant(&mut world, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "short of the fee");
    assert_eq!(count_of(&world, CASTER, ADENA), FEE - 1);
}

/// Charging tablets credits their exp, destroys them and pays the star fee;
/// the pool is capped at `expMax`.
#[test]
fn charging_fills_the_pool() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    let adena = count_of(&world, CASTER, ADENA);
    drain(&mut out);
    charge(&mut world, &[(TABLET_OID, 5)]);
    assert_eq!(star0(&world).0, 50_000);
    assert_eq!(count_of(&world, CASTER, TABLET), 95);
    assert_eq!(
        count_of(&world, CASTER, ADENA),
        adena - 5_000,
        "5 × the star fee"
    );
    let pkts = drain(&mut out);
    assert!(pkts.iter().any(|p| is_ex(p, 0x340)), "ExSkillEnchantCharge");
    assert!(pkts.iter().any(|p| is_ex(p, 0x33F)), "ExSkillEnchantInfo");

    charge(&mut world, &[(TABLET_OID, 95)]);
    assert_eq!(star0(&world).0, 900_000, "capped at expMax");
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

    let pkt = crate::network::enter_world::skill_list(
        &player.skills,
        &player.skill_enchants,
        &model::components::skills::ClanSkills::default(),
        &model::components::skills::OptionSkills::default(),
        &model::components::skills::ReplacedSkills::default(),
        false,
        0,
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
    // The trailing byte is `CanEnchant`: the test skill isn't listed.
    assert_eq!(bytes[bytes.len() - 5], 0);
}

/// The transaction-only busy refusals (`RequestExEnchantSkill.runImpl`):
/// a sell-buff store and a transformation both bounce the enchant with
/// nothing charged, and the same request goes through once the player is
/// idle again.
#[test]
fn enchant_refused_while_busy() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    let adena = count_of(&world, CASTER, ADENA);

    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .selling_buffs = true;
    enchant(&mut world, 1001, 0); // the roll would succeed if it got that far
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "sell-buff store refusal");
    assert_eq!(count_of(&world, CASTER, ADENA), adena, "nothing charged");

    {
        let p = world.objects.get_component_mut::<Player>(&CASTER).unwrap();
        p.selling_buffs = false;
        p.transform_id = 101;
    }
    enchant(&mut world, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "transformed refusal");

    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .transform_id = 0;
    enchant(&mut world, 1001, 0);
    assert_eq!(
        sub_of(&world, CASTER, SKILL),
        1001,
        "goes through once idle"
    );
}

/// Java carries a running cooldown over to the new sub-level
/// (`addTimeStamp(enchantedSkill, reuse)`), so an enchant doesn't reset it.
#[test]
fn enchant_keeps_the_running_cooldown() {
    use crate::model::components::skills::Reuses;

    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    let until = world.tick + 1_000;
    let mut map = std::collections::HashMap::new();
    map.insert(
        SKILL,
        model::SkillReuse {
            skill_level: 40,
            until_tick: until,
            total_ms: 60_000,
        },
    );
    world.objects.add_components(&CASTER, Reuses(map));
    enchant(&mut world, 1001, 0);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001);
    assert!(
        world
            .objects
            .get_component::<Reuses>(&CASTER)
            .is_some_and(|r| r.0.contains_key(&SKILL)),
        "the cooldown survives the enchant"
    );
}

const L_COIN: i32 = 91663;
const COUPON_PLUS_2: i32 = 100679;

/// Stackable templates for the L-Coins and the +2 coupon, which the
/// extraction checks for.
fn insert_coin_templates(world: &mut World) {
    for (item_id, name) in [(L_COIN, "L-Coin"), (COUPON_PLUS_2, "Guaranteed +2")] {
        world
            .data
            .item_data
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: crate::data::item_data::kinds::ItemKind::Etc,
                is_stackable: true,
                type2: 5,
                ..crate::data::item_data::template::ItemTemplate::for_test()
            });
    }
}

fn extract(world: &mut World, sub: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(SKILL);
    w.write_i32(40);
    w.write_i32(sub);
    w.write_i32(L_COIN);
    enchant::handle_request_extract_skill_enchant(world, CID, &w.into_bytes());
}

fn confirm(world: &mut World, coupon: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(SKILL);
    w.write_i32(coupon);
    w.write_i32(L_COIN);
    enchant::handle_request_skill_enchant_confirm(world, CID, &w.into_bytes());
}

/// Extracting a +2 pays 97020 L-Coins and 3000000 adena, returns the skill
/// to +0 and hands over the +2 coupon; spending that coupon pays 41580
/// L-Coins and 2000000 adena and puts the +2 back.
#[test]
fn a_plus_two_extracts_into_its_coupon_and_back() {
    let (mut world, _db, _l) = cast_test_world();
    let mut out = enchanter(&mut world);
    insert_coin_templates(&mut world);
    // Object ids for the coupon the extraction mints.
    world.id_pool = 0x2000_0000..0x2000_0010;
    give_item(&mut world, CASTER, 990_103, L_COIN, 200_000);
    world
        .objects
        .get_component_mut::<SkillEnchants>(&CASTER)
        .unwrap()
        .0
        .insert(SKILL, 1002);
    let adena = count_of(&world, CASTER, ADENA);
    drain(&mut out);

    extract(&mut world, 1002);
    assert_eq!(sub_of(&world, CASTER, SKILL), 0, "back to +0");
    assert_eq!(
        world
            .objects
            .get_component::<SkillBook>(&CASTER)
            .unwrap()
            .0
            .get(&SKILL),
        Some(&40),
        "the skill stays known"
    );
    assert_eq!(count_of(&world, CASTER, COUPON_PLUS_2), 1);
    assert_eq!(count_of(&world, CASTER, L_COIN), 200_000 - 97_020);
    assert_eq!(count_of(&world, CASTER, ADENA), adena - 3_000_000);
    let result = find_ex_opcode(&mut out, 0x38E).expect("ExExtractSkillEnchant");
    assert_eq!(result[3], 0, "success");

    confirm(&mut world, COUPON_PLUS_2);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1002, "+2 again");
    assert_eq!(count_of(&world, CASTER, COUPON_PLUS_2), 0);
    assert_eq!(count_of(&world, CASTER, L_COIN), 200_000 - 97_020 - 41_580);
    assert_eq!(count_of(&world, CASTER, ADENA), adena - 5_000_000);
    let result = find_ex_opcode(&mut out, 0x38F).expect("ExRequestSkillEnchantConfirm");
    assert_eq!(result[3], 0, "success");
}

/// Extraction checks the known sub-level, the L-Coins and combat; each
/// refusal charges nothing.
#[test]
fn extraction_refusals_charge_nothing() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = enchanter(&mut world);
    insert_coin_templates(&mut world);
    world
        .objects
        .get_component_mut::<SkillEnchants>(&CASTER)
        .unwrap()
        .0
        .insert(SKILL, 1001);
    let adena = count_of(&world, CASTER, ADENA);

    extract(&mut world, 1001);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "no L-Coins");

    give_item(&mut world, CASTER, 990_103, L_COIN, 200_000);
    extract(&mut world, 1002);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "a sub-level not known");

    crate::game_loop::combat::refresh_attack_stance(&mut world, CASTER);
    extract(&mut world, 1001);
    assert_eq!(sub_of(&world, CASTER, SKILL), 1001, "in combat");
    assert_eq!(count_of(&world, CASTER, ADENA), adena);
    assert_eq!(count_of(&world, CASTER, L_COIN), 200_000);
}
