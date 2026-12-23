//! R12's small client requests: the target menu, raid-boss status, in-zone
//! waiting, clan hall and item auction status, and the packets Java answers
//! with nothing.

use super::*;
use crate::network::client_packets::ex_opcodes as exop;

const PLAYER: i32 = 7971;

fn one_player() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 1000, 1000, -3000);
    drain(&mut rx);
    (world, rx)
}

#[test]
fn the_target_menu_targets_an_attackable_mob() {
    let (mut world, mut rx) = one_player();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 1050, 1000, -3000);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_TARGET_ACTION_MENU, &NPC_OID.to_le_bytes()),
    );
    assert_eq!(
        crate::game_loop::combat::target::current(&world, PLAYER),
        Some(NPC_OID)
    );
    drain(&mut rx);
    world.tick += 10; // past the PlayerAction flood protector
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_TARGET_ACTION_MENU, &12345i32.to_le_bytes()),
    );
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::ACTION_FAIL
    ));
}

#[test]
fn the_target_menu_skips_a_friendly_npc() {
    let (mut world, _rx) = one_player();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 10, 1050, 1000, -3000);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_TARGET_ACTION_MENU, &NPC_OID.to_le_bytes()),
    );
    assert_eq!(
        crate::game_loop::combat::target::current(&world, PLAYER),
        None
    );
}

#[test]
fn raid_info_lists_a_living_grand_boss() {
    let (mut world, mut rx) = one_player();
    for (id, status) in [(29001, 0), (29006, 1)] {
        world.grand_bosses.insert(
            id,
            crate::model::grand_boss::GrandBoss {
                boss_id: id,
                loc_x: 0,
                loc_y: 0,
                loc_z: 0,
                heading: 0,
                respawn_time: 0,
                current_hp: 0.0,
                current_mp: 0.0,
                status,
            },
        );
    }
    let mut body = 2i32.to_le_bytes().to_vec();
    body.extend_from_slice(&29001i32.to_le_bytes());
    body.extend_from_slice(&29006i32.to_le_bytes());
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_RAIDBOSS_SPAWN_INFO, &body),
    );
    let out = drain(&mut rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_RAID_BOSS_SPAWN_INFO))
        .expect("spawn info");
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(pkt[7..11].try_into().unwrap()), 29001);
}

#[test]
fn in_zone_waiting_hides_on_zero() {
    let (mut world, mut rx) = one_player();
    for (flag, shown) in [(0u8, 0u8), (1, 1)] {
        on_packet(
            &mut world,
            1,
            ex_packet(exop::REQUEST_IN_ZONE_WAITING_TIME, &[flag]),
        );
        let out = drain(&mut rx);
        let pkt = out
            .iter()
            .find(|p| is_ex(p, server_packets::opcodes::EX_INZONE_WAITING_INFO))
            .expect("waiting info");
        assert_eq!(pkt[3], shown, "flag {flag}");
    }
}

#[test]
fn clan_hall_and_auction_status_answer() {
    let (mut world, mut rx) = one_player();
    on_packet(&mut world, 1, ex_packet(exop::REQUEST_ALL_AGIT_INFO, &[]));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_SHOW_AGIT_INFO))
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_ITEM_AUCTION_STATUS, &[]),
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_ITEM_AUCTION_STATUS))
    );
}

#[test]
fn the_empty_requests_answer_nothing() {
    let (mut world, mut rx) = one_player();
    for op in [
        exop::REQUEST_PVP_MATCH_RECORD,
        exop::REQUEST_RAID_SERVER_INFO,
        exop::REQUEST_GET_BOSS_RECORD,
        exop::REQUEST_EX_FISH_RANKING,
    ] {
        on_packet(&mut world, 1, ex_packet(op, &[0; 8]));
    }
    // F122: the war replies no longer answer whatever request is pending.
    for op in [
        crate::network::client_packets::opcodes::REQUEST_REPLY_START_PLEDGE_WAR,
        crate::network::client_packets::opcodes::REQUEST_REPLY_STOP_PLEDGE_WAR,
        crate::network::client_packets::opcodes::REQUEST_REPLY_SURRENDER_PLEDGE_WAR,
    ] {
        let mut p = vec![op];
        p.extend_from_slice(&[0; 8]);
        on_packet(&mut world, 1, p);
    }
    assert!(drain(&mut rx).is_empty());
}

/// `bypass/npc/VoiceCommand` (round 7): `voice .<command>` from an html
/// button runs the voiced command as if typed; a command name that does not
/// follow `voice .` directly runs nothing.
#[test]
fn a_voice_bypass_runs_the_voiced_command() {
    let (mut world, mut rx) = one_player();
    let expoff = |world: &World| {
        crate::game_loop::helpers::player_var(world, PLAYER, "EXPOFF").map(str::to_owned)
    };

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("voice . expoff"));
    assert_eq!(expoff(&world), None, "`voice . x` names no command");
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("voice expoff"));
    assert_eq!(expoff(&world), None, "no dot, no command");

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("voice .expoff"));
    assert_eq!(expoff(&world).as_deref(), Some("true"));
    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t == "Experience gain is disabled."),
        "the command's own reply"
    );
}
