//! A worn weapon's `ON_CRITICAL_SKILL` / `ON_MAGIC_SKILL` procs
//! (`Weapon.applyConditionalSkills`), on the real items and skills.

use super::*;
use crate::game_loop::items::item_skills::apply_conditional_skills;
use crate::game_loop::skills::effects::maybe_buff_level;
use data::item_data::template::{ItemSkill, ItemSkillType};
use network::server_packets::sm_ids;

const PLAYER: i32 = 7531;
const HUMAN: i32 = 0;
const SORCERER: i32 = 12;

/// Staff of Evil Spirits — Magic Focus: Focus 1077 lv3, 20 % on a magic skill.
const STAFF_OF_EVIL_SPIRITS_FOCUS: i32 = 4900;
const FOCUS: i32 = 1077;
/// A good magic skill and a bad one to trigger it.
const BLESSED_BODY: i32 = 1045;
const WIND_STRIKE: i32 = 1177;

fn proc_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level_race_class(&mut world, PLAYER, 60, HUMAN, SORCERER);
    grant_and_equip(&mut world, PLAYER, 1, STAFF_OF_EVIL_SPIRITS_FOCUS);
    (world, rx)
}

fn skill(world: &World, id: i32, level: i32) -> data::model::skill::Skill {
    world.data.skill_data.get(id, level).cloned().unwrap()
}

#[test]
fn a_magic_proc_needs_its_chance_and_a_like_trigger() {
    let (mut world, mut rx) = proc_world();
    let good = skill(&world, BLESSED_BODY, 1);
    let bad = skill(&world, WIND_STRIKE, 1);

    // 20 %: a 20 misses.
    world.force_rolls([20]);
    apply_conditional_skills(
        &mut world,
        PLAYER,
        PLAYER,
        Some(&good),
        ItemSkillType::OnMagicSkill,
    );
    assert_eq!(maybe_buff_level(&world, PLAYER, FOCUS), None);

    // A bad trigger never fires a good proc, whatever the roll.
    world.force_rolls([0]);
    apply_conditional_skills(
        &mut world,
        PLAYER,
        PLAYER,
        Some(&bad),
        ItemSkillType::OnMagicSkill,
    );
    assert_eq!(maybe_buff_level(&world, PLAYER, FOCUS), None);
    world.clear_forced_rolls();

    drain(&mut rx);
    world.force_rolls([19]);
    apply_conditional_skills(
        &mut world,
        PLAYER,
        PLAYER,
        Some(&good),
        ItemSkillType::OnMagicSkill,
    );
    assert_eq!(maybe_buff_level(&world, PLAYER, FOCUS), Some(3));
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_HAS_BEEN_ACTIVATED));
}

#[test]
fn a_critical_proc_fires_without_a_trigger_or_a_message() {
    let (mut world, mut rx) = proc_world();
    // The staff's line, retyped to a critical proc at 100 %.
    let mut staff = world
        .data
        .item_data
        .get(STAFF_OF_EVIL_SPIRITS_FOCUS)
        .cloned()
        .unwrap();
    staff.typed_skills = vec![ItemSkill {
        skill_id: FOCUS,
        level: 3,
        sub_level: 0,
        kind: ItemSkillType::OnCriticalSkill,
        chance: 100,
        value: 0,
    }];
    world.data.item_data.insert_for_test(staff);

    // The magic procs are gone with the retype.
    let good = skill(&world, BLESSED_BODY, 1);
    world.force_rolls([0]);
    apply_conditional_skills(
        &mut world,
        PLAYER,
        PLAYER,
        Some(&good),
        ItemSkillType::OnMagicSkill,
    );
    assert_eq!(maybe_buff_level(&world, PLAYER, FOCUS), None);
    world.clear_forced_rolls();

    drain(&mut rx);
    apply_conditional_skills(
        &mut world,
        PLAYER,
        PLAYER,
        None,
        ItemSkillType::OnCriticalSkill,
    );
    assert_eq!(maybe_buff_level(&world, PLAYER, FOCUS), Some(3));
    assert!(!has_sm(&drain(&mut rx), sm_ids::S1_HAS_BEEN_ACTIVATED));
}

#[test]
fn no_weapon_no_proc() {
    let (mut world, _rx) = proc_world();
    let staff = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .paperdoll_item(data::model::inventory::PaperdollSlot::RHand)
        .unwrap()
        .object_id;
    world
        .objects
        .get_component_mut::<data::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .unequip_item(staff);
    let good = skill(&world, BLESSED_BODY, 1);
    world.force_rolls([0]);
    apply_conditional_skills(
        &mut world,
        PLAYER,
        PLAYER,
        Some(&good),
        ItemSkillType::OnMagicSkill,
    );
    assert_eq!(maybe_buff_level(&world, PLAYER, FOCUS), None);
}

/// Soul Berserker 10328, a toggle that needs a sword or a blunt.
const SOUL_BERSERKER: i32 = 10328;
const SHORT_SWORD: i32 = 1;
const WOODEN_GAITERS: i32 = 2386;

#[test]
fn unequipping_stops_a_toggle_whose_conditions_fail() {
    let (mut world, _rx) = proc_world();
    let sword = grant_and_equip(&mut world, PLAYER, 1, SHORT_SWORD);
    let gaiters = grant_and_equip(&mut world, PLAYER, 1, WOODEN_GAITERS);
    let toggle = skill(&world, SOUL_BERSERKER, 1);
    world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(SOUL_BERSERKER, 1);
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &toggle);
    assert_eq!(maybe_buff_level(&world, PLAYER, SOUL_BERSERKER), Some(1));

    // Armor off: the sword still holds the toggle up.
    items::use_equipable_item(&mut world, 1, PLAYER, gaiters);
    assert_eq!(maybe_buff_level(&world, PLAYER, SOUL_BERSERKER), Some(1));

    items::use_equipable_item(&mut world, 1, PLAYER, sword);
    assert_eq!(maybe_buff_level(&world, PLAYER, SOUL_BERSERKER), None);
}

/// Stormbringer — Critical Anger: a passive 3026 among its `NORMAL` skills.
const STORMBRINGER_CRITICAL_ANGER: i32 = 4681;
const CRITICAL_ANGER_PASSIVE: i32 = 3026;

fn option_skill(world: &World, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::components::skills::OptionSkills>(&PLAYER)
        .and_then(|o| o.0.get(&id).copied())
}

#[test]
fn over_grade_gear_still_gives_its_passives_and_takes_them_back() {
    let (mut world, _rx) = proc_world();
    // A level-1 sorcerer has no expertise: the listener grants nothing.
    set_level_race_class(&mut world, PLAYER, 1, HUMAN, SORCERER);
    let weapon = grant_and_equip(&mut world, PLAYER, 1, STORMBRINGER_CRITICAL_ANGER);
    assert_eq!(option_skill(&world, CRITICAL_ANGER_PASSIVE), Some(1));
    items::use_equipable_item(&mut world, 1, PLAYER, weapon);
    assert_eq!(option_skill(&world, CRITICAL_ANGER_PASSIVE), None);
}

/// XP Rune III 30 % and 50 %: passive 26046 at levels 3 and 5, from the bag.
const XP_RUNE_30: i32 = 20335;
const XP_RUNE_50: i32 = 20336;
const XP_RUNE_SKILL: i32 = 26046;

fn sweep(world: &mut World) {
    crate::game_loop::items::item_skills::sync_rune_skills_sweep(world);
}

#[test]
fn runes_in_the_bag_hold_their_passives() {
    let (mut world, _rx) = proc_world();
    sweep(&mut world);
    assert_eq!(option_skill(&world, XP_RUNE_SKILL), None);

    give_item(&mut world, PLAYER, 990_200, XP_RUNE_30, 1);
    sweep(&mut world);
    assert_eq!(option_skill(&world, XP_RUNE_SKILL), Some(3));

    // The better rune wins; dropping it falls back to the other.
    give_item(&mut world, PLAYER, 990_201, XP_RUNE_50, 1);
    sweep(&mut world);
    assert_eq!(option_skill(&world, XP_RUNE_SKILL), Some(5));
    world
        .objects
        .get_component_mut::<data::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .remove_by_object_id(990_201, 1);
    sweep(&mut world);
    assert_eq!(option_skill(&world, XP_RUNE_SKILL), Some(3));

    world
        .objects
        .get_component_mut::<data::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .remove_by_object_id(990_200, 1);
    sweep(&mut world);
    assert_eq!(option_skill(&world, XP_RUNE_SKILL), None);
}

// ---------------------------------------------------------------------------
// F136: only a single-target cast sets off the weapon
// ---------------------------------------------------------------------------

const CURSED_STAFF_MAGIC_HOLD: i32 = 4873;
const DRYAD_ROOT: i32 = 1201;
const SHADOW_SNARE: i32 = 11058;
/// Whisper of Fear, the snare's zone.
const WHISPER_OF_FEAR: i32 = 13323;

/// A cast at one creature procs; a ground skill (whatever its scope) and an
/// area skill do not.
#[test]
fn only_a_single_target_cast_procs_the_weapon() {
    use data::model::skill::target::{AffectScope, TargetType};
    for (target_type, affect_scope, procs) in [
        (TargetType::Enemy, AffectScope::Single, true),
        (TargetType::Self_, AffectScope::Single, true),
        (TargetType::Ground, AffectScope::Single, false),
        (TargetType::Ground, AffectScope::PointBlank, false),
        (TargetType::Enemy, AffectScope::Range, false),
    ] {
        let skill = data::model::skill::Skill {
            target_type,
            affect_scope,
            ..Default::default()
        };
        assert_eq!(
            skill.procs_weapon_skills(),
            procs,
            "{target_type:?} {affect_scope:?}"
        );
    }
}

/// Shadow Snare's only "target" is its caster, standing in for the point.
/// With a Magic Hold staff and every roll won, the caster still does not
/// root themselves.
#[test]
fn shadow_snare_does_not_root_its_caster() {
    let (mut world, mut rx) = proc_world();
    set_level(&mut world, PLAYER, 99);
    grant_and_equip(&mut world, PLAYER, 1, CURSED_STAFF_MAGIC_HOLD);
    let snare = skill(&world, SHADOW_SNARE, 1);
    learn_skill(&mut world, PLAYER, &snare);
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_mp = 10_000.0;
    drain(&mut rx);

    world.force_rolls([0; 64]);
    let mut body = Vec::new();
    for v in [300i32, 0, 0, SHADOW_SNARE, 0] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    body.push(0);
    handle_request_magic_skill_use_ground(&mut world, 1, &body);
    advance_ticks(&mut world, 30);
    world.clear_forced_rolls();

    assert_eq!(
        npc_count(&mut world, WHISPER_OF_FEAR),
        1,
        "the snare was cast"
    );
    assert!(
        !has_sm(&drain(&mut rx), sm_ids::S1_HAS_BEEN_ACTIVATED),
        "no proc"
    );
    assert_eq!(
        maybe_buff_level(&world, PLAYER, DRYAD_ROOT),
        None,
        "not rooted"
    );
}
