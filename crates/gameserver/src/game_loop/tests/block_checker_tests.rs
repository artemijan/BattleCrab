//! Handy's Block Checker (`HandysBlockCheckerManager`, `BlockCheckerManager`,
//! `Block`, `FlipBlock`), from Salvation's Java.

use super::*;
use crate::game_loop::client::dispatch::on_packet;
use crate::game_loop::events::block_checker;
use crate::model::components::combat::BlockColor;
use crate::model::components::player::BlockCheckerPlayer;
use crate::model::skill::effects::SkillEffect;
use crate::network::client_packets as cp;
use crate::network::server_packets::sm_ids;

/// Clients 1..=5, objects 3001..=3005, all by Handy.
const P: [i32; 5] = [3001, 3002, 3003, 3004, 3005];
const MANAGER: i32 = 32521;
const BLOCK_LIST: i16 = 0x98;
const BLOCK_STATE: i16 = 0x99;
const COIN: i32 = 13067;

fn world() -> (World, Vec<UnboundedReceiver<bytes::Bytes>>) {
    let (mut world, ..) = combat_test_world();
    let rx = P
        .iter()
        .enumerate()
        .map(|(n, &oid)| ingame_caster(&mut world, n as u32 + 1, oid, -57478, -60367))
        .collect();
    for id in [18672, 18676] {
        let t = dist::npcs().get(id).unwrap().clone();
        world.data.npc_data.insert_for_test(t);
    }
    for id in [5852, 6034, 6035, 6036] {
        let s = dist::skills().get(id, 1).unwrap().clone();
        world.data.skill_data.insert_for_test(s);
    }
    for id in [COIN, 13787, 13788] {
        let t = dist::items().get(id).unwrap().clone();
        world.data.item_data.insert_for_test(t);
    }
    let g = &mut world.cfg.general;
    g.enable_block_checker_event = true;
    g.min_block_checker_team_members = 2;
    g.hbce_fair_play = true;
    (world, rx)
}

fn join(world: &mut World, oid: i32) {
    block_checker::on_manager_first_talk(world, oid, MANAGER);
}

fn arena(world: &World) -> &crate::model::event::BlockCheckerArena {
    &world.events.block_checker.arenas[0]
}

fn client_of(oid: i32) -> u32 {
    (oid - 3000) as u32
}

fn ready(world: &mut World, oid: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(-1);
    w.write_i32(1);
    on_packet(
        world,
        client_of(oid),
        ex_packet(
            cp::ex_opcodes::REQUEST_EX_CUBE_GAME_READY_ANSWER,
            &w.into_bytes(),
        ),
    );
}

fn change_team(world: &mut World, oid: i32, team: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(-1);
    w.write_i32(team);
    on_packet(
        world,
        client_of(oid),
        ex_packet(
            cp::ex_opcodes::REQUEST_EX_CUBE_GAME_CHANGE_TEAM,
            &w.into_bytes(),
        ),
    );
}

/// Four players in, three ready: the match is on.
fn started(world: &mut World) {
    for oid in &P[..4] {
        join(world, *oid);
    }
    for oid in &P[..3] {
        ready(world, *oid);
    }
    assert!(arena(world).started);
    // The clients land (`Appearing` → `onTeleported`): zones are revalidated
    // only once the teleport completes.
    for oid in P {
        if let Some(client) = crate::game_loop::helpers::client_for_player(world, oid) {
            crate::game_loop::death::handle_appearing(world, client);
        }
    }
}

#[test]
fn flip_block_parses() {
    for id in [5852, 5853] {
        let skill = dist::skills().get(id, 1).unwrap();
        assert!(
            skill
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::FlipBlock))
        );
    }
}

/// Players alternate sides, red first; each join is announced to the arena
/// and the newcomer gets the roster. With two a side, everyone is asked
/// whether they are ready.
#[test]
fn joining_fills_the_sides() {
    let (mut world, mut rx) = world();
    join(&mut world, P[0]);
    let out = drain(&mut rx[0]);
    assert_eq!(out.iter().filter(|p| is_ex(p, BLOCK_LIST)).count(), 2);
    join(&mut world, P[1]);
    join(&mut world, P[2]);
    assert_eq!(arena(&world).red, vec![P[0], P[2]]);
    assert_eq!(arena(&world).blue, vec![P[1]]);
    drain(&mut rx[0]);
    join(&mut world, P[3]);
    // The ready request is sub-type 4.
    assert!(
        drain(&mut rx[0])
            .iter()
            .any(|p| is_ex(p, BLOCK_LIST) && p[3..7] == 4i32.to_le_bytes())
    );

    // Joining twice is refused.
    drain(&mut rx[1]);
    join(&mut world, P[1]);
    assert!(has_sm(
        &drain(&mut rx[1]),
        sm_ids::THE_MATCH_C1_PREVIOUSLY_PARTICIPATED_IN_SHOULD_END_BEFORE_YOU_APPLY_PLEASE_TRY_AGAIN_LATER
    ));
}

/// Leaving takes ten seconds to forgive. F49: a side emptied in the lobby
/// sends nobody anywhere.
#[test]
fn leaving_the_lobby() {
    let (mut world, mut rx) = world();
    join(&mut world, P[0]);
    join(&mut world, P[1]);
    let before = pos(&world, P[0]);
    change_team(&mut world, P[1], -1);
    assert!(arena(&world).blue.is_empty());
    assert_eq!(arena(&world).red, vec![P[0]]);
    assert_eq!(pos(&world, P[0]), before);
    assert!(!arena(&world).in_use);

    drain(&mut rx[1]);
    join(&mut world, P[1]);
    assert!(has_sm(
        &drain(&mut rx[1]),
        sm_ids::YOU_MUST_WAIT_10_SEC_BEFORE_ATTEMPTING_TO_REGISTER_AGAIN
    ));
    advance_ticks(&mut world, 101);
    join(&mut world, P[1]);
    assert_eq!(arena(&world).blue, vec![P[1]]);
}

/// F50: only a rostered player changes side or votes, and once.
#[test]
fn outsiders_neither_vote_nor_join_by_packet() {
    let (mut world, _rx) = world();
    for oid in &P[..4] {
        join(&mut world, *oid);
    }
    change_team(&mut world, P[4], 0);
    assert!(!arena(&world).red.contains(&P[4]) && !arena(&world).blue.contains(&P[4]));
    for _ in 0..3 {
        ready(&mut world, P[4]);
        ready(&mut world, P[0]);
    }
    assert!(!arena(&world).started, "one real vote of four");
    ready(&mut world, P[1]);
    assert!(!arena(&world).started, "two of four is not more than half");
    ready(&mut world, P[2]);
    assert!(arena(&world).started);
}

/// F51: with fair play, four against one becomes three against two.
#[test]
fn fair_play_moves_half_the_difference() {
    let (mut world, mut rx) = world();
    for oid in P {
        join(&mut world, oid);
    }
    // Red 3001, 3003, 3005; blue 3002, 3004. Move 3004 to red.
    change_team(&mut world, P[3], 0);
    assert_eq!((arena(&world).red.len(), arena(&world).blue.len()), (4, 1));
    drain(&mut rx[0]);
    for oid in &P[..3] {
        ready(&mut world, *oid);
    }
    assert!(arena(&world).started);
    assert_eq!((arena(&world).red.len(), arena(&world).blue.len()), (3, 2));
    assert!(has_sm(
        &drain(&mut rx[0]),
        sm_ids::TEAM_MEMBERS_WERE_MODIFIED_BECAUSE_THE_TEAMS_WERE_UNBALANCED
    ));
}

/// The start: 16 blocks, eight a side, players in the arena on their side's
/// mark, frozen, in a PvP zone, with the side's team aura.
#[test]
fn the_match_starts() {
    let (mut world, _rx) = world();
    started(&mut world);
    let a = arena(&world);
    assert_eq!(a.blocks.len(), 16);
    assert_eq!((a.red_points, a.blue_points), (8, 8));
    let reds = a
        .blocks
        .iter()
        .filter(|b| {
            world.objects.get_component::<BlockColor>(b).unwrap().0 == block_checker::RED_BLOCK
        })
        .count();
    assert_eq!(reds, 8);
    assert_eq!(pos(&world, P[0]), (-58368, -62745));
    assert_eq!(pos(&world, P[1]), (-57751, -62131));
    for (oid, team) in [(P[0], 2), (P[1], 1)] {
        assert_eq!(
            world.objects.get_component::<Player>(&oid).unwrap().team,
            team
        );
        assert!(world.objects.has_component::<BlockCheckerPlayer>(&oid));
        assert!(crate::game_loop::combat::pvp::in_pvp_zone(&world, oid));
        assert!(crate::game_loop::skills::abnormal::has_buff(
            &world, oid, 6034
        ));
    }
    // Red reads as an enemy, blue as an ally.
    assert_eq!(block_checker::relation_bits(&world, P[0]) & 0x1000, 0x1000);
    assert_eq!(block_checker::relation_bits(&world, P[1]) & 0x800, 0x800);
    // A block is attackable only from inside the match.
    let block = arena(&world).blocks[0];
    assert!(crate::game_loop::combat::target::is_auto_attackable(
        &world, P[0], block
    ));
    assert!(!crate::game_loop::combat::target::is_auto_attackable(
        &world, P[4], block
    ));
}

/// Flip Block turns an enemy block and scores; a block of one's own colour
/// stays.
#[test]
fn flipping_scores() {
    let (mut world, mut rx) = world();
    started(&mut world);
    let skill = dist::skills().get(5852, 1).unwrap().clone();
    let blocks = arena(&world).blocks.clone();
    let color = |w: &World, b: i32| w.objects.get_component::<BlockColor>(&b).unwrap().0;
    let red = *blocks.iter().find(|&&b| color(&world, b) != 0).unwrap();
    let blue = *blocks.iter().find(|&&b| color(&world, b) == 0).unwrap();

    drain(&mut rx[1]);
    world.force_rolls([0]);
    effects::apply_skill_effects(&mut world, P[0], red, &skill);
    assert_eq!(
        (arena(&world).red_points, arena(&world).blue_points),
        (8, 8)
    );
    effects::apply_skill_effects(&mut world, P[0], blue, &skill);
    assert_eq!(color(&world, blue), block_checker::RED_BLOCK);
    assert_eq!(
        (arena(&world).red_points, arena(&world).blue_points),
        (9, 7)
    );
    assert_eq!(arena(&world).red_scores[&P[0]], 1);
    // Both sides hear the score.
    assert!(drain(&mut rx[1]).iter().any(|p| is_ex(p, BLOCK_STATE)));

    // Blue flips it back.
    effects::apply_skill_effects(&mut world, P[1], blue, &skill);
    assert_eq!(color(&world, blue), 0);
    assert_eq!(
        (arena(&world).red_points, arena(&world).blue_points),
        (8, 8)
    );
}

/// Rounds two and three bring 20 and 14 blocks; at five minutes the side with
/// more blocks wins. Ten flips earn 2 coins, and the winners' best two get 8
/// and 5 more. Everyone goes back to Handy as they were.
#[test]
fn the_match_ends_and_pays() {
    let (mut world, mut rx) = world();
    started(&mut world);
    advance_ticks(&mut world, 600);
    assert_eq!(arena(&world).blocks.len(), 36);
    advance_ticks(&mut world, 600);
    assert_eq!(arena(&world).blocks.len(), 50);
    let a = &mut world.events.block_checker.arenas[0];
    // P0 and P2 red, P1 and P3 blue.
    a.red_points = 30;
    a.blue_points = 20;
    a.red_scores.insert(P[0], 12);
    a.red_scores.insert(P[2], 10);
    a.blue_scores.insert(P[1], 10);
    a.blue_scores.insert(P[3], 3);
    let blocks = a.blocks.clone();
    for r in rx.iter_mut() {
        drain(r);
    }
    advance_ticks(&mut world, 1800);
    assert!(!arena(&world).started && !arena(&world).in_use);
    let coins = |w: &World, oid| crate::game_loop::character::inventory::count_of(w, oid, COIN);
    assert_eq!(coins(&world, P[0]), 2 + 8);
    assert_eq!(coins(&world, P[2]), 2 + 5);
    assert_eq!(coins(&world, P[1]), 2);
    assert_eq!(coins(&world, P[3]), 0);
    assert!(has_sm(&drain(&mut rx[3]), sm_ids::THE_C1_TEAM_HAS_WON));
    for oid in &P[..4] {
        assert_eq!(pos(&world, *oid), (-57478, -60367));
        assert_eq!(world.objects.get_component::<Player>(oid).unwrap().team, 0);
        assert!(!world.objects.has_component::<BlockCheckerPlayer>(oid));
    }
    assert!(
        blocks
            .iter()
            .all(|b| world.objects.get_component::<Position>(b).is_none())
    );
}

/// A side emptied mid-match ends it without pay. F53: a lobby player who
/// logs out leaves the roster.
#[test]
fn logging_out() {
    let (mut world, _rx) = world();
    started(&mut world);
    block_checker::on_logout(&mut world, P[1]);
    assert!(arena(&world).started);
    block_checker::on_logout(&mut world, P[3]);
    assert!(!arena(&world).started);
    assert_eq!(pos(&world, P[0]), (-57478, -60367));

    advance_ticks(&mut world, 101);
    join(&mut world, P[4]);
    block_checker::on_logout(&mut world, P[4]);
    assert!(arena(&world).red.is_empty() && arena(&world).blue.is_empty());
}
