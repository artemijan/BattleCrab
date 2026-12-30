//! Attack types and fists, a servitor in a swamp, auto play following the
//! leader and auto use of a servitor's skill.

use super::*;

use data::item_data::kinds::WeaponType;
use data::model::PlayerIntent;
use data::model::components::combat::{Casting, Intent};
use data::model::components::player::AutoUseSettings;
use data::model::components::stats::Speeds;
use data::model::components::summons::{ServitorOf, SummonRef};

const PLAYER: i32 = 3001;
const LEADER: i32 = 3002;
const MOB: i32 = NPC_OID;
const SUMMON: i32 = NPC_OID + 1;

fn following_servitor(owner: i32) -> ServitorOf {
    ServitorOf {
        following: true,
        ..servitor_of(owner)
    }
}

/// A servitor for `PLAYER`, linked both ways.
fn give_servitor(world: &mut World, npc_id: i32) {
    add_test_npc(world, SUMMON, npc_id, "Servitor", 40, 50, 0, 0);
    world.set_summon_owner(SUMMON, following_servitor(PLAYER));
    world.objects.add_components(
        &PLAYER,
        SummonRef {
            servitors: vec![SUMMON],
            pet: None,
        },
    );
}

/// A bare-handed player's `getAttackType()` is its fist template's type,
/// NONE (the fist XML names no `weapon_type`); an NPC keeps its template's.
#[test]
fn a_bare_handed_player_attacks_as_none() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, MOB, 90_001, "Monster", 10, 100, 0, 0);
    assert_eq!(
        crate::game_loop::combat::ranged::attack_type(&world, PLAYER),
        WeaponType::None
    );
    assert_eq!(
        crate::game_loop::combat::ranged::attack_type(&world, MOB),
        WeaponType::Fist
    );
}

/// `Creature.getAttackType` for an NPC: `getActiveWeaponItem()` is always
/// null, so the template's base type answers, whatever its right hand holds.
#[test]
fn an_npc_attacks_with_its_template_type_not_its_weapon() {
    let mut t = data::npc_data::default_template(9_2610);
    t.rhand = 9_2611;
    assert_eq!(t.attack_type(), WeaponType::Fist, "no type named: FIST");
    t.base_attack_type = "BOW".into();
    assert_eq!(t.attack_type(), WeaponType::Bow);
}

/// `setFistsWeaponItem(findFistsWeaponItem(activeClassId))` runs once at
/// restore: a later class change keeps the login class's fist.
#[test]
fn the_fist_stays_the_login_classs() {
    let (world, ..) = test_world();
    let mut chr = dummy_char(PLAYER, "Shaman");
    chr.class_id = 0x31; // Orc Shaman
    let mut bundle = Player::from_char(&world.data, &chr);
    assert_eq!(bundle.player.fists_item_id(), 252, "Orc Shaman Fist");
    bundle.player.class_id = 0x00;
    assert_eq!(
        bundle.player.fists_item_id(),
        252,
        "not the new class's 246"
    );
}

/// `SpeedFinalizer` scales a playable's base speed by the swamp's move bonus:
/// a servitor's recompute now reads its own swamp multiplier.
#[test]
fn a_summon_in_a_swamp_is_slowed() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_servitor(&mut world, 90_002);
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(&mut world, SUMMON);
    let boost = world.data.combat_caps.run_spd_boost;
    let speed = |world: &World| world.comp::<Speeds>(SUMMON).run_spd;
    let dry = speed(&world);
    assert!(dry > boost, "{dry}");

    world.comp_mut::<Speeds>(SUMMON).swamp_multiplier = 0.5;
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(&mut world, SUMMON);
    let wet = speed(&world);
    assert!(
        ((wet - boost) * 2.0 - (dry - boost)).abs() < 1e-6,
        "{dry} → {wet}"
    );
    assert_eq!(
        world.comp::<Speeds>(SUMMON).swamp_multiplier,
        0.5,
        "the multiplier survives the recompute"
    );
}

fn auto_play_world() -> World {
    let (mut world, ..) = test_world();
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    world.cfg.auto_play.assist_leader = true;
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, LEADER, 300, 0, 0);
    make_party(&mut world, &[LEADER, PLAYER], LootRule::FindersKeepers);
    let mut s = crate::game_loop::automation::play::settings(&world, PLAYER).unwrap();
    s.active = true;
    world.objects.add_components(&PLAYER, s);
    world
}

/// With nothing to assist on, an assisting member follows the leader.
#[test]
fn auto_play_follows_a_leader_with_no_target() {
    let mut world = auto_play_world();
    crate::game_loop::automation::play::tick(&mut world);
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&PLAYER),
            Some(Intent(PlayerIntent::Follow {
                target_object_id: LEADER
            }))
        ),
        "{:?}",
        world.objects.get_component::<Intent>(&PLAYER)
    );
}

/// Out of twice `AltPartyRange`, nothing happens.
#[test]
fn auto_play_ignores_a_far_leader() {
    let mut world = auto_play_world();
    world.position_mut(LEADER).x = world.cfg.character.alt_party_range * 2 + 100;
    crate::game_loop::automation::play::tick(&mut world);
    assert!(!matches!(
        world.objects.get_component::<Intent>(&PLAYER),
        Some(Intent(PlayerIntent::Follow { .. }))
    ));
}

const SERVITOR_BUFF: i32 = 4_700;

fn servitor_buff_world() -> World {
    let (mut world, ..) = test_world();
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    world.cfg.auto_play.skill = true;
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.data.skill_data.insert_for_test(Skill {
        id: SERVITOR_BUFF,
        level: 1,
        name: "Servitor Blessing".into(),
        target_type: TargetType::Self_,
        operate_code: "A2".into(),
        hit_time: 1000,
        ..Default::default()
    });
    register_npc_vitals(&mut world, 90_003, "Servitor", 40, 100.0, 50.0);
    let mut t = world.data.npc_data.get(90_003).unwrap().clone();
    t.skill_list = vec![(SERVITOR_BUFF, 1)];
    world.data.npc_data.insert_for_test(t);
    give_servitor(&mut world, 90_003);
    let mut s = crate::game_loop::automation::play::settings(&world, PLAYER).unwrap();
    s.active = true;
    world.objects.add_components(&PLAYER, s);
    world
}

/// A buff the player does not know but its servitor does is cast by the
/// servitor, on itself.
#[test]
fn auto_use_casts_a_servitors_buff() {
    let mut world = servitor_buff_world();
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            buffs: vec![SERVITOR_BUFF],
            ..Default::default()
        },
    );
    crate::game_loop::automation::use_items::tick(&mut world);
    assert!(
        world.objects.has_component::<Casting>(&SUMMON),
        "the servitor casts"
    );
    assert!(!world.objects.has_component::<Casting>(&PLAYER));
    assert_eq!(
        crate::game_loop::automation::use_items::settings(&world, PLAYER).buffs,
        vec![SERVITOR_BUFF],
        "kept, not forgotten"
    );
}

/// The `.playskills` page lists the servitor's skills, so a press files one.
#[test]
fn the_skill_page_lists_servitor_skills() {
    let mut world = servitor_buff_world();
    send(
        &mut world,
        1,
        cop::SAY2,
        say2_body(&format!(".playskills 1 {SERVITOR_BUFF}"), 0, None),
    );
    assert_eq!(
        crate::game_loop::automation::use_items::settings(&world, PLAYER).buffs,
        vec![SERVITOR_BUFF]
    );
}

// --- NPC transforms -----------------------------------------------------------
