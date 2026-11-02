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

// ---------------------------------------------------------------------------
// Shared locations
// ---------------------------------------------------------------------------

const OTHER: i32 = 3102;

fn share_body(text: &str, chat_type: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(text);
    w.write_i32(chat_type);
    w.write_u8(1); // share location
    w.into_bytes()
}

/// The `c 1, h id` slot of a sharing `CreatureSay`, `None` for `d 0`.
fn shared_id(pkt: &[u8]) -> Option<i16> {
    let n = pkt.len();
    (pkt[n - 8] == 1).then(|| i16::from_le_bytes([pkt[n - 7], pkt[n - 6]]))
}

fn say_of(out: &[Vec<u8>]) -> Option<&Vec<u8>> {
    out.iter()
        .find(|p| p[0] == crate::network::server_packets::opcodes::SAY2)
}

fn share_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, rx) = tp_world();
    world.cfg.general.share_location_lcoin_cost = 50;
    world.cfg.general.teleport_share_location_lcoin_cost = 400;
    let rx2 = ingame_player(&mut world, 2, OTHER, 100, 0, 0);
    (world, rx, rx2)
}

/// A sharing general line costs the fee once, and each listener gets a shared
/// location of its own (Java takes a new id each time the packet is written),
/// at the speaker's spot.
#[test]
fn a_shared_line_gives_each_listener_an_id() {
    let (mut world, mut rx, mut rx2) = share_world();
    give_item(&mut world, PLAYER, 0x4E00_1000, LCOIN_ID, 60);
    drain(&mut rx);
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &share_body("here", 0));
    assert_eq!(count(&world, LCOIN_ID), 10);
    let a = shared_id(say_of(&drain(&mut rx)).unwrap()).unwrap();
    let b = shared_id(say_of(&drain(&mut rx2)).unwrap()).unwrap();
    assert_ne!(a, b);
    for id in [a, b] {
        let t = world.shared_teleports.get(i32::from(id)).unwrap();
        assert_eq!(
            (t.name.as_str(), t.location, t.count()),
            ("P3101", (0, 0, 0), 5)
        );
    }

    // A plain line keeps `d 0`.
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("plain", 0, None));
    assert_eq!(shared_id(say_of(&drain(&mut rx2)).unwrap()), None);
}

/// Without the fee, or from a place it cannot be shared from, the line is
/// not said at all.
#[test]
fn a_shared_line_refusals() {
    let (mut world, mut rx, mut rx2) = share_world();
    give_item(&mut world, PLAYER, 0x4E00_1000, LCOIN_ID, 49);
    drain(&mut rx);
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &share_body("here", 0));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS
    ));
    assert!(say_of(&drain(&mut rx2)).is_none());

    give_item(&mut world, PLAYER, 0x4E00_1001, LCOIN_ID, 1);
    world.objects.add_components(
        &PLAYER,
        crate::model::components::space::InMovie {
            movie_id: 1,
            escapable: true,
        },
    );
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &share_body("here", 0));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::LOCATION_CANNOT_BE_SHARED_SINCE_THE_CONDITIONS_ARE_NOT_MET
    ));
    assert_eq!(count(&world, LCOIN_ID), 50);
}

fn shared_body(id: i32) -> Vec<u8> {
    (id * 256 + 1).to_le_bytes().to_vec()
}

/// The shared teleport: the window, a 400 L-Coin jump that uses one of the
/// five trips, no jump to oneself, and the limit.
#[test]
fn a_shared_teleport() {
    let (mut world, mut rx, mut rx2) = share_world();
    world
        .objects
        .get_component_mut::<Vitals>(&OTHER)
        .unwrap()
        .cur_hp = 100.0;
    let id = world.shared_teleports.next_id("P3101", (500, 600, 700));

    teleport_list::handle_shared_location_teleport_ui(&mut world, 2, &shared_body(id));
    let out = drain(&mut rx2);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_SHARED_POSITION_TELEPORT_UI))
    );

    teleport_list::handle_shared_location_teleport(&mut world, 2, &shared_body(id));
    assert!(has_sm(
        &drain(&mut rx2),
        sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS
    ));

    give_item(&mut world, OTHER, 0x4E00_1000, LCOIN_ID, 400);
    teleport_list::handle_shared_location_teleport(&mut world, 2, &shared_body(id));
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, OTHER, LCOIN_ID),
        0
    );
    let p = world.objects.get_component::<Position>(&OTHER).unwrap();
    assert_eq!((p.x, p.y, p.z), (500, 600, 705));
    assert_eq!(world.shared_teleports.get(id).unwrap().count(), 4);

    drain(&mut rx);
    teleport_list::handle_shared_location_teleport(&mut world, 1, &shared_body(id));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_TELEPORT_TO_YOURSELF
    ));

    for _ in 0..4 {
        world
            .shared_teleports
            .get_mut(id)
            .unwrap()
            .decrement_count();
    }
    teleport_list::handle_shared_location_teleport(&mut world, 2, &shared_body(id));
    assert!(has_sm(
        &drain(&mut rx2),
        sm_ids::TELEPORTATION_LIMIT_FOR_THE_COORDINATES_RECEIVED_IS_REACHED
    ));
}

/// The share window carries the fee.
#[test]
fn the_sharing_window() {
    let (mut world, mut rx, _rx2) = share_world();
    drain(&mut rx);
    teleport_list::handle_sharing_location_ui(&mut world, 1);
    let out = drain(&mut rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_SHARED_POSITION_SHARING_UI))
        .unwrap();
    assert_eq!(&p[3..], &50i64.to_le_bytes());
}

/// Alliance chat: refused outside an alliance (465), heard by every clan of
/// the alliance otherwise.
#[test]
fn alliance_chat_reaches_the_allied_clans() {
    let (mut world, mut rx, mut rx2) = share_world();
    drain(&mut rx);
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("hi", 9, None));
    assert!(has_sm(&drain(&mut rx), sm_ids::YOU_ARE_NOT_IN_AN_ALLIANCE));

    for (clan_id, oid) in [(501, PLAYER), (502, OTHER)] {
        let mut clan = test_clan(clan_id, oid);
        clan.ally_id = 501;
        clan.members.push(clan_leader(oid));
        world.clans.insert(clan_id, clan);
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = clan_id;
    }
    crate::game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("hi", 9, None));
    assert!(say_of(&drain(&mut rx)).is_some());
    let (_, chat_type, _, text, _) = parse_creature_say(say_of(&drain(&mut rx2)).unwrap());
    assert_eq!((chat_type, text.as_str()), (9, "hi"));
}
