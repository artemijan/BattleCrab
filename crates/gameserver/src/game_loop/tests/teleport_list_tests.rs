//! The client teleport window: `ExRequestTeleport`, the favorites, the raid
//! window, and the Teleport skill's `TeleportToTeleportLocation`.

use super::*;
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::space::teleport_list;
use crate::model::components::combat::Casting;
use crate::model::components::player::{
    FAVORITE_TELEPORTS, LAST_FREE_RAID_TELEPORT_TIME, PlayerVariables, TeleportState,
};
use crate::model::skill::condition::SkillCondition;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 3101;
const DION: i32 = 7;
const DION_LOC: (i32, i32, i32) = (15689, 142953, -2696);
/// Inner Orc Barracks: special, 200 L-Coins.
const SPECIAL: i32 = 475;
/// Tiger King Kata in the raid list: 10 L-Coins.
const RAID: i32 = 25125;

/// Teleport (60018) as the dist writes it: a 4 s self cast under
/// `OpCanEscape` that lands with `TeleportToTeleportLocation`.
fn teleport_skill() -> Skill {
    let mut s = passive_clan_test_skill(60018);
    s.operate_type = OperateType::Active;
    s.magic_type = 4;
    s.hit_time = 4000;
    s.conditions = vec![SkillCondition::CanEscape];
    s.effects = vec![SkillEffect::TeleportToTeleportLocation];
    s
}

fn tp_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4E00_0000..0x4E00_0100;
    world.data.skill_data.insert_for_test(teleport_skill());
    world.cfg.character.max_free_teleport_level = 75;
    world.cfg.character.teleport_while_player_in_combat = true;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level(&mut world, PLAYER, 80);
    // The landing re-checks HP.
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = 100.0;
    (world, rx)
}

fn id_body(id: i32) -> Vec<u8> {
    id.to_le_bytes().to_vec()
}

fn count(world: &World, item_id: i32) -> i64 {
    crate::game_loop::character::inventory::count_of(world, PLAYER, item_id)
}

fn state(world: &World) -> TeleportState {
    world
        .objects
        .get_component::<TeleportState>(&PLAYER)
        .copied()
        .unwrap_or_default()
}

fn pos(world: &World) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y, p.z)
}

fn vars(world: &mut World) -> &mut PlayerVariables {
    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
}

/// Past the free level a plain teleport costs its price less 1 % in adena;
/// the window's auto play goes off, the Teleport skill is cast, and its
/// landing makes the jump and clears the stored location.
#[test]
fn a_paid_teleport_casts_and_lands() {
    let (mut world, mut rx) = tp_world();
    give_item(&mut world, PLAYER, 0x4E00_1000, ADENA_ID, 5000);
    drain(&mut rx);

    teleport_list::handle_request_teleport(&mut world, 1, &id_body(DION));
    assert_eq!(count(&world, ADENA_ID), 5000 - 990);
    let cast = world.objects.get_component::<Casting>(&PLAYER).unwrap();
    assert_eq!(cast.0.skill_id, 60018);
    assert_eq!(state(&world).location, Some(DION_LOC));
    assert!(state(&world).casting_skill_until_ms > commons::util::now_millis() + 4000);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, opcodes::EX_AUTOPLAY_SETTING)));

    advance_ticks(&mut world, 60);
    assert_eq!(pos(&world), (DION_LOC.0, DION_LOC.1, DION_LOC.2 + 5));
    assert_eq!(state(&world).location, None);
}

/// At or under `MaxFreeTeleportLevel` nothing is charged.
#[test]
fn a_low_level_teleport_is_free() {
    let (mut world, _rx) = tp_world();
    set_level(&mut world, PLAYER, 75);
    give_item(&mut world, PLAYER, 0x4E00_1000, ADENA_ID, 5000);
    teleport_list::handle_request_teleport(&mut world, 1, &id_body(DION));
    assert_eq!(count(&world, ADENA_ID), 5000);
    assert!(world.objects.has_component::<Casting>(&PLAYER));
}

/// A special location costs L-Coins; without them nothing happens.
#[test]
fn a_special_teleport_wants_l_coins() {
    let (mut world, mut rx) = tp_world();
    give_item(&mut world, PLAYER, 0x4E00_1000, LCOIN_ID, 199);
    drain(&mut rx);
    teleport_list::handle_request_teleport(&mut world, 1, &id_body(SPECIAL));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS
    ));
    assert!(!world.objects.has_component::<Casting>(&PLAYER));
    assert_eq!(state(&world).location, None);

    give_item(&mut world, PLAYER, 0x4E00_1001, LCOIN_ID, 1);
    teleport_list::handle_request_teleport(&mut world, 1, &id_body(SPECIAL));
    assert_eq!(count(&world, LCOIN_ID), 0);
    assert_eq!(state(&world).location, Some((-93255, 109021, -3696)));
}

/// The refusals: dead, negative reputation (`AltKarmaPlayerCanUseGK` is off),
/// and combat when `TeleportWhilePlayerInCombat` is off.
#[test]
fn the_refusals() {
    let (mut world, mut rx) = tp_world();
    drain(&mut rx);

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .reputation = -1;
    teleport_list::handle_request_teleport(&mut world, 1, &id_body(DION));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW
    ));
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .reputation = 0;

    world.cfg.character.teleport_while_player_in_combat = false;
    combat::refresh_attack_stance(&mut world, PLAYER);
    teleport_list::handle_request_teleport(&mut world, 1, &id_body(DION));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_COMBAT
    ));

    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .dead = true;
    teleport_list::handle_request_teleport(&mut world, 1, &id_body(DION));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::DEAD_CHARACTERS_CANNOT_USE_TELEPORTATION
    ));
    assert!(!world.objects.has_component::<Casting>(&PLAYER));
}

/// The favorites: add, no duplicate, delete, and the list echo with the
/// toggle's flag.
#[test]
fn favorites_add_delete_and_list() {
    let (mut world, mut rx) = tp_world();
    let add_del = |enable: u8, id: i32| [vec![enable], id.to_le_bytes().to_vec()].concat();
    teleport_list::handle_favorites_add_del(&mut world, 1, &add_del(1, DION));
    teleport_list::handle_favorites_add_del(&mut world, 1, &add_del(1, SPECIAL));
    teleport_list::handle_favorites_add_del(&mut world, 1, &add_del(1, DION));
    // An id outside the list is refused.
    teleport_list::handle_favorites_add_del(&mut world, 1, &add_del(1, 999_999));
    assert_eq!(
        vars(&mut world).get_int_list(FAVORITE_TELEPORTS),
        vec![DION, SPECIAL]
    );
    teleport_list::handle_favorites_add_del(&mut world, 1, &add_del(0, DION));
    assert_eq!(
        vars(&mut world).get_int_list(FAVORITE_TELEPORTS),
        vec![SPECIAL]
    );

    drain(&mut rx);
    teleport_list::handle_favorites_ui_toggle(&mut world, 1, &[0]);
    let out = drain(&mut rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_TELEPORT_FAVORITES_LIST))
        .unwrap();
    assert_eq!(
        &p[3..],
        &[&[0u8][..], &1i32.to_le_bytes(), &SPECIAL.to_le_bytes()].concat()[..]
    );
    teleport_list::handle_favorite_list(&mut world, 1);
    let out = drain(&mut rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_TELEPORT_FAVORITES_LIST))
        .unwrap();
    assert_eq!(p[3], 1);
}

fn raid_info(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<i32> {
    drain(rx)
        .iter()
        .find(|p| is_ex(p, opcodes::EX_RAID_TELEPORT_INFO))
        .map(|p| i32::from_le_bytes([p[3], p[4], p[5], p[6]]))
}

/// The raid window: the day's first trip is free and stamps the variable,
/// the next one costs L-Coins; `ExRaidTeleportInfo` reports the free trip
/// as spent.
#[test]
fn raid_teleport_free_then_paid() {
    let (mut world, mut rx) = tp_world();
    register_npc_vitals(&mut world, RAID, "GrandBoss", 50, 100.0, 50.0);
    world.grand_bosses.insert(
        RAID,
        model::grand_boss::GrandBoss {
            boss_id: RAID,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    give_item(&mut world, PLAYER, 0x4E00_1000, LCOIN_ID, 15);
    drain(&mut rx);
    teleport_list::handle_raid_teleport_info(&mut world, 1);
    assert_eq!(raid_info(&mut rx), Some(0));

    teleport_list::handle_teleport_to_raid_position(&mut world, 1, &id_body(RAID));
    assert_eq!(count(&world, LCOIN_ID), 15);
    assert!(vars(&mut world).get_long(LAST_FREE_RAID_TELEPORT_TIME, 0) > 0);
    assert_eq!(raid_info(&mut rx), Some(1));
    assert_eq!(state(&world).location, Some((135519, -17294, -2576)));

    world.objects.remove_component::<Casting>(&PLAYER);
    teleport_list::handle_teleport_to_raid_position(&mut world, 1, &id_body(RAID));
    assert_eq!(count(&world, LCOIN_ID), 5);
}

/// A grand boss not at status 0, and a raid boss that is not up, refuse.
#[test]
fn raid_teleport_needs_the_boss_up() {
    let (mut world, mut rx) = tp_world();
    register_npc_vitals(&mut world, RAID, "RaidBoss", 50, 100.0, 50.0);
    drain(&mut rx);
    teleport_list::handle_teleport_to_raid_position(&mut world, 1, &id_body(RAID));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW
    ));
    assert_eq!(
        vars(&mut world).get_long(LAST_FREE_RAID_TELEPORT_TIME, 0),
        0
    );
}

/// `showTeleportList` and the town gatekeepers open the window.
#[test]
fn gatekeepers_open_the_window() {
    let (mut world, mut rx) = tp_world();
    add_test_npc(&mut world, 0x4E00_2000, 30080, "Teleporter", 70, 0, 0, 0);
    drain(&mut rx);
    assert!(crate::game_loop::npc::teleporter::handle_bypass(
        &mut world,
        1,
        PLAYER,
        0x4E00_2000,
        "showTeleportList",
    ));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_SHOW_TELEPORT_UI))
    );
}
