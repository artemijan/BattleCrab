//! `RankingPowerManager`: Leader's Power, the ranking leader's clone and its
//! buff zone.

use super::*;
use crate::game_loop::upkeep::{global_vars, ranking_power};
use crate::model::components::skills::Buffs;
use crate::model::components::space::ZoneFlags;
use crate::model::ranking::LeaderDecoy;
use crate::network::server_packets::{opcodes, sm_ids};

const LEADER: i32 = 5301;
const NEAR: i32 = 5302;
const FAR: i32 = 5303;
const NOW: i64 = 1_800_000_000_000;
const LEADER_POWER: i32 = 52018;

fn power_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_4000;
    let rx = ingame_player(&mut world, 1, LEADER, 83400, 148600, -3400);
    let near_rx = ingame_player(&mut world, 2, NEAR, 83500, 148600, -3400);
    let _ = ingame_player(&mut world, 3, FAR, 83800, 148600, -3400);
    (world, rx, near_rx)
}

fn in_peace(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<ZoneFlags>(&oid)
        .unwrap()
        .mask = crate::data::zone_data::ZoneKind::Peace.bit();
}

fn spawn(world: &mut World, now: i64) {
    ranking_power::handle_spawn_request_at(world, 1, now);
}

fn has_power(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|b| b.skill_id == LEADER_POWER))
}

#[test]
fn the_power_needs_no_cooldown_a_peace_zone_and_the_adena() {
    let (mut world, mut rx, _) = power_world();
    spawn(&mut world, NOW);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_LEADER_S_POWER_HERE
    ));
    in_peace(&mut world, LEADER);
    spawn(&mut world, NOW);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION
    ));
    global_vars::set(&mut world, "RANKING_POWER_COOLDOWN", NOW + 1);
    spawn(&mut world, NOW);
    assert!(has_sm(&drain(&mut rx), sm_ids::LEADER_POWER_COOLDOWN));
    assert!(world.ranking_power.decoy.is_none());
}

#[test]
fn the_power_leaves_a_clone_and_a_statue_that_buff_the_players_beside() {
    let (mut world, mut rx, mut near_rx) = power_world();
    in_peace(&mut world, LEADER);
    crate::game_loop::character::inventory::add_inventory_item(
        &mut world,
        LEADER,
        crate::data::item_data::ADENA_ID,
        25_000_000,
    );
    drain(&mut near_rx);
    spawn(&mut world, NOW);
    assert_eq!(
        crate::game_loop::character::inventory::adena(&world, LEADER),
        5_000_000
    );
    assert_eq!(
        world
            .global_vars
            .get("RANKING_POWER_LOCATION")
            .map(String::as_str),
        Some("83400,148600,-3400")
    );
    assert_eq!(
        global_vars::get_i64(&world, "RANKING_POWER_COOLDOWN", 0),
        NOW + 43_200_000
    );
    let decoy = world.ranking_power.decoy.unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<LeaderDecoy>(&decoy)
            .unwrap()
            .owner,
        LEADER
    );
    // The statue stands there too.
    let mut statue = false;
    world.objects.for_each_mut::<&crate::model::npc::Npc>(|n| {
        statue |= n.npc_id == 18485;
    });
    assert!(statue);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::THE_RANKING_LEADER_C1_HAS_USED_LEADER_S_POWER_IN_S2
    ));
    // The place and the cooldown, in that order.
    let mut w = PacketWriter::new();
    w.write_u8(0xFE);
    w.write_i16(opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_POSITION);
    w.write_u8(1);
    for v in [83400, 148600, -3400] {
        w.write_i32(v);
    }
    let pos = w.into_bytes();
    let mut w = PacketWriter::new();
    w.write_u8(0xFE);
    w.write_i16(opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_INFO);
    w.write_i32(43_200);
    let info = w.into_bytes();
    let i = out.iter().position(|p| *p == pos).unwrap();
    assert_eq!(out[i + 1], info);
    // The onlooker sees the leader drawn at the clone's id.
    let clone = drain(&mut near_rx)
        .into_iter()
        .find(|p| p.get(1..3) == Some(&opcodes::EX_CHAR_INFO.to_le_bytes()[..]))
        .unwrap();
    assert_eq!(clone[5..9], decoy.to_le_bytes());

    // The first round, a second on: the player within 300 is buffed.
    advance_ticks(&mut world, 10);
    assert!(has_power(&world, NEAR));
    assert!(has_power(&world, LEADER));
    assert!(!has_power(&world, FAR));
    let first = world.objects.get_component::<Buffs>(&NEAR).unwrap().0[0..]
        .iter()
        .find(|b| b.skill_id == LEADER_POWER)
        .unwrap()
        .expires_at_tick;
    // Within the minute the buff is left alone; past it, renewed.
    advance_ticks(&mut world, 500);
    let expires = |w: &World| {
        w.objects
            .get_component::<Buffs>(&NEAR)
            .unwrap()
            .0
            .iter()
            .find(|b| b.skill_id == LEADER_POWER)
            .unwrap()
            .expires_at_tick
    };
    assert_eq!(expires(&world), first);
    advance_ticks(&mut world, 200);
    assert!(expires(&world) > first);
}

#[test]
fn the_reset_takes_the_clone_and_clears_the_place() {
    let (mut world, _rx, mut near_rx) = power_world();
    in_peace(&mut world, LEADER);
    crate::game_loop::character::inventory::add_inventory_item(
        &mut world,
        LEADER,
        crate::data::item_data::ADENA_ID,
        20_000_000,
    );
    spawn(&mut world, NOW);
    let decoy = world.ranking_power.decoy.unwrap();
    drain(&mut near_rx);
    ranking_power::reset(&mut world);
    assert!(world.ranking_power.decoy.is_none());
    assert!(!world.objects.has_component::<LeaderDecoy>(&decoy));
    assert!(!world.global_vars.contains_key("RANKING_POWER_COOLDOWN"));
    assert!(!world.global_vars.contains_key("RANKING_POWER_LOCATION"));
    let out = drain(&mut near_rx);
    assert!(out.contains(&crate::network::server_packets::delete_object(decoy)));
    // The old rounds stop.
    advance_ticks(&mut world, 200);
    assert!(!has_power(&world, NEAR));
}

#[test]
fn the_first_asking_for_the_place_is_told_the_cooldown_too() {
    let (mut world, mut rx, _) = power_world();
    let ask = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        on_packet(
            world,
            1,
            ex_packet(cp::ex_opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_POSITION, &[]),
        );
        drain(rx)
            .into_iter()
            .map(|p| i16::from_le_bytes([p[1], p[2]]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ask(&mut world, &mut rx),
        vec![opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_POSITION]
    );
    crate::game_loop::upkeep::ranking::on_loaded(
        &mut world,
        crate::db::RankingRows {
            chars: vec![crate::db::CharRankRow {
                char_id: LEADER,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    assert_eq!(
        ask(&mut world, &mut rx),
        vec![
            opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_INFO,
            opcodes::EX_RANKING_CHAR_BUFFZONE_NPC_POSITION
        ]
    );
}

#[test]
fn a_player_arriving_later_sees_the_clone() {
    let (mut world, ..) = power_world();
    in_peace(&mut world, LEADER);
    crate::game_loop::character::inventory::add_inventory_item(
        &mut world,
        LEADER,
        crate::data::item_data::ADENA_ID,
        20_000_000,
    );
    spawn(&mut world, NOW);
    let decoy = world.ranking_power.decoy.unwrap();
    let mut rx = ingame_player(&mut world, 4, 5304, 83450, 148650, -3400);
    crate::game_loop::space::visibility::on_enter_world(&world, 4, 5304);
    let seen = drain(&mut rx).into_iter().any(|p| {
        p.get(1..3) == Some(&opcodes::EX_CHAR_INFO.to_le_bytes()[..])
            && p[5..9] == decoy.to_le_bytes()
    });
    assert!(seen);
}
