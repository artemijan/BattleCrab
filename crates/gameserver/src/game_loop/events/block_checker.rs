//! Handy's Block Checker — the port of `HandysBlockCheckerManager`,
//! `ArenaParticipantsHolder`, `BlockCheckerManager`, the `Block` NPC,
//! `FlipBlock` and the `HandysBlockCheckerEvent` script (Salvation's Java).
//!
//! Four arenas on Fantasy Isle, each with an Entrance Manager (32521–32524).
//! Talking to one puts the player on the smaller side of that arena's roster
//! (red on a tie), up to six a side. Once both sides have
//! `BlockCheckerMinTeamMembers`, everyone is asked whether they are ready;
//! more than half answering yes starts the match:
//! - players are frozen for 10 s, transformed into their side's Smidge, put
//!   in the arena (a PvP zone for them) and lose their buffs and summons;
//! - 16 blocks appear, half red and half blue, then 20 more after a minute
//!   and 14 after two; a side's score is the number of blocks in its colour;
//! - Flip Block turns an enemy-coloured block to the flipper's colour, scoring
//!   a point for them; 30% of flips drop a Bond or a Land Mine;
//! - after five minutes the side with more blocks wins. Everyone with ten
//!   flips gets 2 Block Checker Coins, and the winning side's two best get 8
//!   and 5 more. A tie pays nothing.
//!
//! Java bugs fixed here (docs/PLAN_SALVATION.md):
//! - **F49** a side emptying in the lobby, before any match, ran `EndEvent`:
//!   everyone still queued lost their buffs and was teleported out. Only a
//!   running match ends now.
//! - **F50** the ready vote counted any `RequestExCubeGameReadyAnswer`, from
//!   anyone, any number of times, and `RequestExCubeGameChangeTeam` added
//!   anyone to a side, skipping every registration check. Only a rostered
//!   player votes, once, or changes side.
//! - **F51** `checkAndShuffle` moved one player too many, so it unbalanced
//!   the sides the other way, and read a list it was shrinking, which threw
//!   and stopped the match from starting. It now moves half the difference.
//! - **F52** `ExCubeGameEnd` named the previous match's winner after a tie or
//!   an abandoned match. A match that nobody won names neither.
//! - **F53** only a player in a running match was taken off the roster on
//!   logout; one waiting in the lobby stayed listed, and the match started
//!   with them. Lobby players are dropped too.
//!
//! The block's colour is not on the wire: Salvation's `NpcInfo` has no colour
//! field, so Java's `broadcastPacket(new NpcInfo(this))` after a flip sends
//! nothing new. The port sends the same packet.

use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::player::BlockCheckerPlayer;
use data::model::event::BlockCheckerArena;
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self, SmParam, sm_ids};

/// Entrance Manager, arena 1; the others follow.
pub(crate) const MANAGER_1: i32 = 32521;
const BLOCK: i32 = 18672;
const GIRL: i32 = 18676;
const BOND: i32 = 13787;
const LAND_MINE: i32 = 13788;
const COIN: i32 = 13067;
const FREEZE: i32 = 6034;
const TRANSFORM_RED: i32 = 6035;
const TRANSFORM_BLUE: i32 = 6036;
/// `Block._colorEffect` of a red block; blue is 0.
pub(crate) const RED_BLOCK: i32 = 0x53;
const TEAM_SIZE: usize = 6;
const MATCH_MS: u64 = 300_000;
const PENALTY_MS: u64 = 10_000;
/// `Team.BLUE` / `Team.RED` on `Player.team`.
const TEAM_BLUE: u8 = 1;
const TEAM_RED: u8 = 2;
/// Handy, where everyone is sent back.
const BACK: (i32, i32, i32) = (-57478, -60367, -2370);
const Z: i32 = -2405;
/// Per arena: the red start, the blue start, the centre.
const COORDS: [[i32; 6]; 4] = [
    [-58368, -62745, -57751, -62131, -58053, -62417],
    [-58350, -63853, -57756, -63266, -58053, -63551],
    [-57194, -63861, -56580, -63249, -56886, -63551],
    [-57200, -62727, -56584, -62115, -56850, -62391],
];

/// The arena a Block Checker match holds the player in.
pub(crate) fn arena_of(world: &World, oid: i32) -> Option<usize> {
    world
        .objects
        .get_component::<BlockCheckerPlayer>(&oid)
        .map(|b| b.arena)
}

fn arena(world: &World, i: usize) -> &BlockCheckerArena {
    &world.events.block_checker.arenas[i]
}

fn arena_mut(world: &mut World, i: usize) -> &mut BlockCheckerArena {
    &mut world.events.block_checker.arenas[i]
}

/// `getPlayerTeam`: 0 red, 1 blue.
fn team_of(a: &BlockCheckerArena, oid: i32) -> Option<usize> {
    if a.red.contains(&oid) {
        Some(0)
    } else if a.blue.contains(&oid) {
        Some(1)
    } else {
        None
    }
}

fn everyone(a: &BlockCheckerArena) -> Vec<i32> {
    a.red.iter().chain(&a.blue).copied().collect()
}

/// `broadCastPacketToTeam`: both sides.
fn broadcast(world: &World, i: usize, pkt: &[u8]) {
    for oid in everyone(arena(world, i)) {
        helpers::send_to_player(world, oid, pkt.to_vec());
    }
}

fn seconds_left(world: &World, i: usize) -> i32 {
    (arena(world, i).ends_at_tick.saturating_sub(world.tick) / ms_to_ticks(1000u64)) as i32
}

/// `HandysBlockCheckerEvent.onFirstTalk`.
pub(crate) fn on_manager_first_talk(world: &mut World, player: i32, npc_id: i32) {
    if !world.cfg.general.enable_block_checker_event {
        return;
    }
    let i = (npc_id - MANAGER_1) as usize;
    if i >= 4 {
        return;
    }
    if everyone(arena(world, i)).len() == 2 * TEAM_SIZE {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_REGISTER_BECAUSE_CAPACITY_HAS_BEEN_EXCEEDED,
        );
        return;
    }
    if arena(world, i).in_use {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::THE_MATCH_IS_BEING_PREPARED_PLEASE_TRY_AGAIN_LATER,
        );
        return;
    }
    if !add_player(world, player, i) {
        return;
    }
    let roster = |ids: &[i32]| -> Vec<(i32, String)> {
        ids.iter()
            .map(|&o| (o, crate::game_loop::helpers::player_name_or_empty(world, o)))
            .collect()
    };
    let a = arena(world, i);
    let list = server_packets::ex_cube_game_team_list(i as i32, &roster(&a.red), &roster(&a.blue));
    helpers::send_to_player(world, player, list);
    let min = world.cfg.general.min_block_checker_team_members;
    let a = arena(world, i);
    if a.blue.len() >= min && a.red.len() >= min {
        broadcast(world, i, &server_packets::ex_cube_game_request_ready());
        broadcast(
            world,
            i,
            &server_packets::ex_cube_game_change_time_to_start(10),
        );
    }
}

/// `addPlayerToArena`.
fn add_player(world: &mut World, player: i32, i: usize) -> bool {
    let bc = &world.events.block_checker;
    if bc
        .arenas
        .iter()
        .any(|a| a.red.contains(&player) || a.blue.contains(&player))
    {
        let name = crate::game_loop::helpers::player_name_or_empty(world, player);
        helpers::send_sm_to_player(
            world,
            player,
            sm_ids::THE_MATCH_C1_PREVIOUSLY_PARTICIPATED_IN_SHOULD_END_BEFORE_YOU_APPLY_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(name)],
        );
        return false;
    }
    let Some((cursed, on_event)) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| (p.cursed_weapon_equipped_id != 0, p.is_registered_on_event()))
    else {
        return false;
    };
    if cursed {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_REGISTER_WHILE_IN_POSSESSION_OF_A_CURSED_WEAPON,
        );
        return false;
    }
    if on_event || world.olympiad.in_mode.contains(&player) {
        if let Some(client_id) = helpers::client_for_player(world, player) {
            helpers::send_message(
                world,
                client_id,
                "Could not register you due other event participation.",
            );
        }
        return false;
    }
    if world.olympiad.is_registered(player) {
        crate::game_loop::olympiad::registration::unregister(world, player);
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::APPLICANTS_FOR_THE_OLYMPIAD_UNDERGROUND_COLISEUM_OR_KRATEI_S_CUBE_MATCHES_CANNOT_REGISTER,
        );
    }
    if world
        .events
        .block_checker
        .penalty_until
        .get(&player)
        .is_some_and(|&until| until > world.tick)
    {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOU_MUST_WAIT_10_SEC_BEFORE_ATTEMPTING_TO_REGISTER_AGAIN,
        );
        return false;
    }
    let a = arena_mut(world, i);
    let red = a.blue.len() >= a.red.len();
    if red {
        a.red.push(player);
    } else {
        a.blue.push(player);
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, player);
    broadcast(
        world,
        i,
        &server_packets::ex_cube_game_add_player(player, &name, red),
    );
    true
}

/// `RequestExCubeGameChangeTeam`: `team` 0 or 1 swaps sides, -1 leaves.
/// `arena` is the client's (-1-based) number.
pub(crate) fn handle_change_team(world: &mut World, client_id: u32, body: &[u8]) {
    let (Some(arena_no), Some(team)) = (read_i32(body, 0), read_i32(body, 4)) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(i) = arena_index(arena_no + 1) else {
        return;
    };
    // Do not move anyone once the match is on.
    if arena(world, i).in_use {
        return;
    }
    // F50: only a rostered player.
    let Some(current) = team_of(arena(world, i), player) else {
        return;
    };
    match team {
        0 | 1 => change_team(world, player, i),
        -1 => remove_player(world, player, i, current),
        _ => {}
    }
}

/// `RequestExCubeGameReadyAnswer`: 1 is "ready" (or the timer ran out), 0
/// "cancel".
pub(crate) fn handle_ready_answer(world: &mut World, client_id: u32, body: &[u8]) {
    let (Some(arena_no), Some(answer)) = (read_i32(body, 0), read_i32(body, 4)) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(i) = arena_index(arena_no + 1) else {
        return;
    };
    if answer == 1 {
        vote(world, player, i);
    }
}

fn read_i32(body: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?))
}

fn arena_index(n: i32) -> Option<usize> {
    (0..4).contains(&n).then_some(n as usize)
}

/// `changePlayerToTeam`.
fn change_team(world: &mut World, player: i32, i: usize) {
    let a = arena(world, i);
    let from_red = a.red.contains(&player);
    let full = if from_red { a.blue.len() } else { a.red.len() } == TEAM_SIZE;
    if full {
        if let Some(client_id) = helpers::client_for_player(world, player) {
            helpers::send_message(world, client_id, "The team is full");
        }
        return;
    }
    let a = arena_mut(world, i);
    if from_red {
        a.red.retain(|&o| o != player);
        a.blue.push(player);
    } else {
        a.blue.retain(|&o| o != player);
        a.red.push(player);
    }
    broadcast(
        world,
        i,
        &server_packets::ex_cube_game_change_team(player, from_red),
    );
}

/// `removePlayer`: off the roster, a 10 s registration penalty, and a running
/// match ends if that emptied a side (F49: only a running one).
fn remove_player(world: &mut World, player: i32, i: usize, team: usize) {
    let a = arena_mut(world, i);
    if team == 0 {
        a.red.retain(|&o| o != player);
    } else {
        a.blue.retain(|&o| o != player);
    }
    a.votes.remove(&player);
    let emptied = if team == 0 {
        a.red.is_empty()
    } else {
        a.blue.is_empty()
    };
    let started = a.started;
    broadcast(
        world,
        i,
        &server_packets::ex_cube_game_remove_player(player, team == 0),
    );
    if emptied && started {
        end_abnormally(world, i);
    }
    let until = world.tick + ms_to_ticks(PENALTY_MS);
    world
        .events
        .block_checker
        .penalty_until
        .insert(player, until);
}

/// `increaseArenaVotes` (F50: rostered players, once each).
fn vote(world: &mut World, player: i32, i: usize) {
    let a = arena_mut(world, i);
    if team_of(a, player).is_none() {
        return;
    }
    a.votes.insert(player);
    if a.votes.len() <= everyone(a).len() / 2 || a.started {
        return;
    }
    a.votes.clear();
    if a.blue.is_empty() || a.red.is_empty() {
        return;
    }
    if world.cfg.general.hbce_fair_play {
        shuffle(world, i);
    }
    start_match(world, i);
}

/// `checkAndShuffle` (F51: half the difference moves, from the front).
fn shuffle(world: &mut World, i: usize) {
    let a = arena(world, i);
    let (big, small) = if a.red.len() > a.blue.len() {
        (&a.red, a.blue.len())
    } else {
        (&a.blue, a.red.len())
    };
    if big.len() <= small + 1 {
        return;
    }
    let moving: Vec<i32> = big[..(big.len() - small) / 2].to_vec();
    broadcast(
        world,
        i,
        &server_packets::system_message_with(
            sm_ids::TEAM_MEMBERS_WERE_MODIFIED_BECAUSE_THE_TEAMS_WERE_UNBALANCED,
            &[],
        ),
    );
    for player in moving {
        change_team(world, player, i);
    }
}

/// `StartEvent.run`. Java runs the first `SpawnRound` and `setUpPlayers` on
/// separate threads and stamps the end time last; here the end time comes
/// first, then the blocks, then the players, which is what Java's threads
/// mostly do.
fn start_match(world: &mut World, i: usize) {
    let ends_at = world.tick + ms_to_ticks(MATCH_MS);
    let a = arena_mut(world, i);
    a.game += 1;
    a.started = true;
    a.in_use = true;
    a.red_won = false;
    a.ends_at_tick = ends_at;
    let game = a.game;
    spawn_round(world, i, game, 1);
    set_up_players(world, i);
}

/// `setUpPlayers`.
fn set_up_players(world: &mut World, i: usize) {
    let a = arena_mut(world, i);
    a.red_points = (a.blocks.len() / 2) as i32;
    a.blue_points = (a.blocks.len() / 2) as i32;
    let (red_points, blue_points) = (a.red_points, a.blue_points);
    let initial = server_packets::ex_cube_game_change_points(300, blue_points, red_points);
    let red = a.red.clone();
    let blue = a.blue.clone();
    let action_list = network::enter_world::ex_basic_action_list(&world.data);
    for (team, players) in [(0usize, red), (1, blue)] {
        for player in players {
            let is_red = team == 0;
            helpers::send_to_player(
                world,
                player,
                server_packets::ex_cube_game_extended_change_points(
                    300,
                    blue_points,
                    red_points,
                    is_red,
                    player,
                    0,
                ),
            );
            helpers::send_to_player(world, player, server_packets::action_failed());
            let c = COORDS[i];
            crate::game_loop::death::teleport_player(
                world,
                player,
                c[team * 2],
                c[team * 2 + 1],
                Z,
            );
            let a = arena_mut(world, i);
            if is_red {
                a.red_scores.insert(player, 0);
            } else {
                a.blue_scores.insert(player, 0);
            }
            super::arena::set_team(world, player, if is_red { TEAM_RED } else { TEAM_BLUE });
            crate::game_loop::skills::effects::expire_active_buffs(world, player);
            if let Some(pet) = crate::game_loop::servitor::pet::pet_of(world, player) {
                crate::game_loop::servitor::unsummon(world, pet);
            }
            for s in crate::game_loop::servitor::servitors_of(world, player) {
                crate::game_loop::servitor::unsummon(world, s);
            }
            cast_on_self(world, player, FREEZE);
            cast_on_self(
                world,
                player,
                if is_red {
                    TRANSFORM_RED
                } else {
                    TRANSFORM_BLUE
                },
            );
            world
                .objects
                .add_components(&player, BlockCheckerPlayer { arena: i });
            // `setInsideZone(ZoneId.PVP, true)`.
            crate::game_loop::space::zones::revalidate_zone(world, player, true);
            helpers::send_to_player(world, player, initial.clone());
            helpers::send_to_player(world, player, server_packets::ex_cube_game_close_ui());
            helpers::send_to_player(world, player, action_list.clone());
            broadcast_relation(world, i, player);
        }
    }
}

/// `skill.applyEffects(player, player)`.
fn cast_on_self(world: &mut World, player: i32, skill_id: i32) {
    if let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, 1) {
        crate::game_loop::skills::effects::apply_skill_effects(world, player, player, &skill);
    }
}

/// `broadcastRelationChanged(plr)`: how `plr` stands to each arena player.
fn broadcast_relation(world: &World, i: usize, plr: i32) {
    for viewer in everyone(arena(world, i)) {
        helpers::send_to_player(
            world,
            viewer,
            crate::game_loop::combat::pvp::sendinfo_relation_changed(world, plr, viewer),
        );
    }
}

/// `SpawnRound`: the round's blocks, the Block-Carrying Girl in rounds 1 and
/// 2, the next round (or the end) scheduled, and the new score.
pub(crate) fn spawn_round(world: &mut World, i: usize, game: u32, round: u8) {
    let a = arena(world, i);
    if a.game != game || !a.started {
        return;
    }
    let (next_at, next) = match round {
        1 => (
            60_000,
            ScheduledTask::BlockCheckerRound {
                arena: i,
                game,
                round: 2,
            },
        ),
        2 => (
            60_000,
            ScheduledTask::BlockCheckerRound {
                arena: i,
                game,
                round: 3,
            },
        ),
        _ => (180_000, ScheduledTask::BlockCheckerEnd { arena: i, game }),
    };
    world
        .scheduler
        .schedule(world.tick + ms_to_ticks(next_at as u64), next);
    let count = match round {
        1 => 16,
        2 => 20,
        _ => 14,
    };
    let c = COORDS[i];
    for n in 0..count {
        let (x, y) = (c[4] + world.roll(801) - 400, c[5] + world.roll(801) - 400);
        let Some(oid) =
            crate::game_loop::npc::spawn::spawn_minion_npc_at(world, BLOCK, x, y, Z, 1, None)
        else {
            continue;
        };
        // Red first, then alternating.
        world.objects.add_components(
            &oid,
            data::model::components::combat::BlockColor(if n % 2 == 0 { RED_BLOCK } else { 0 }),
        );
        crate::game_loop::npc::introduce_npc(world, oid);
        arena_mut(world, i).blocks.push(oid);
    }
    if round <= 2 {
        let (x, y) = (c[4] + world.roll(801) - 400, c[5] + world.roll(801) - 400);
        spawn_girl(world, x, y, world.tick + ms_to_ticks(GIRL_STAY_MS));
    }
    let a = arena_mut(world, i);
    a.red_points += count / 2;
    a.blue_points += count / 2;
    let (red, blue) = (a.red_points, a.blue_points);
    let left = seconds_left(world, i);
    broadcast(
        world,
        i,
        &server_packets::ex_cube_game_change_points(left, blue, red),
    );
}

/// `CarryingGirlUnspawn`'s delay: the girl's 9 s.
const GIRL_STAY_MS: u64 = 9000;

/// The girl's `Spawn.setRespawnDelay(1)`.
const GIRL_RESPAWN_MS: u64 = 1000;

/// A Block-Carrying Girl: her `Spawn`'s spot and when `CarryingGirlUnspawn`
/// stops it.
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct CarryingGirl {
    x: i32,
    y: i32,
    leaves_tick: u64,
}

/// The girl's `Spawn.init()` (and each respawn): she stands at her spot until
/// `leaves_tick`.
pub(crate) fn spawn_girl(world: &mut World, x: i32, y: i32, leaves_tick: u64) {
    if world.tick >= leaves_tick {
        return;
    }
    let Some(girl) =
        crate::game_loop::npc::spawn::spawn_minion_npc_at(world, GIRL, x, y, Z, 1, None)
    else {
        return;
    };
    world
        .objects
        .add_components(&girl, CarryingGirl { x, y, leaves_tick });
    crate::game_loop::npc::introduce_npc(world, girl);
    world.scheduler.schedule(
        leaves_tick,
        ScheduledTask::BlockCheckerGirlLeaves { npc_oid: girl },
    );
}

/// `Spawn.decreaseCount` for a killed girl: she comes back 1 s later at the
/// same spot, unless `CarryingGirlUnspawn` (`stopRespawn`) runs first.
pub(crate) fn on_girl_death(world: &mut World, npc_oid: i32) {
    let Some(girl) = world
        .objects
        .get_component::<CarryingGirl>(&npc_oid)
        .copied()
    else {
        return;
    };
    let at = world.tick + ms_to_ticks(GIRL_RESPAWN_MS);
    if at < girl.leaves_tick {
        world.scheduler.schedule(
            at,
            ScheduledTask::BlockCheckerGirlRespawn {
                x: girl.x,
                y: girl.y,
                leaves_tick: girl.leaves_tick,
            },
        );
    }
}

/// `CarryingGirlUnspawn`: `getLastSpawn().deleteMe()` — the living girl goes;
/// a killed one's corpse is left to its decay.
pub(crate) fn girl_leaves(world: &mut World, npc_oid: i32) {
    if !helpers::is_dead(world, npc_oid) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, npc_oid);
    }
}

/// `FlipBlock.instant`: a player flips an enemy-coloured block.
pub(crate) fn flip(world: &mut World, player: i32, block: i32) {
    let Some(color) = world
        .objects
        .get_component::<data::model::components::combat::BlockColor>(&block)
        .map(|c| c.0)
    else {
        return;
    };
    let Some(i) = arena_of(world, player) else {
        return;
    };
    let Some(team) = team_of(arena(world, i), player) else {
        return;
    };
    if (team == 0 && color == 0) || (team == 1 && color == RED_BLOCK) {
        change_color(world, player, block, i, team);
    }
}

/// `Block.changeColor`.
fn change_color(world: &mut World, player: i32, block: i32, i: usize, team: usize) {
    if let Some(c) = world
        .objects
        .get_component_mut::<data::model::components::combat::BlockColor>(&block)
    {
        c.0 = if c.0 == RED_BLOCK { 0 } else { RED_BLOCK };
    }
    if let (Some(region), Some(info)) = (
        crate::game_loop::space::position::region_cell_of(world, block),
        crate::game_loop::space::visibility::npc_info_bytes(world, block),
    ) {
        crate::game_loop::net::broadcast::broadcast_near_region(world, region, &info);
    }
    score(world, player, i, team);
    // 30% to drop an item.
    let roll = world.roll(100);
    let item = match roll {
        70..=84 => Some(BOND),
        85.. => Some(LAND_MINE),
        _ => None,
    };
    if let Some(item) = item
        && let Some(pos) = crate::game_loop::space::position::maybe_position(world, block)
    {
        let (x, y) = (pos.x + world.roll(50), pos.y + world.roll(50));
        let drop = crate::game_loop::items::ground_items::spawn_ground_item(
            world,
            item,
            1,
            0,
            x,
            y,
            pos.z,
            block,
            crate::game_loop::items::ground_items::DropSource::Npc,
        );
        arena_mut(world, i).drops.push(drop);
    }
}

/// `increasePlayerPoints` and `increaseTeamPointsAndSend`.
fn score(world: &mut World, player: i32, i: usize, team: usize) {
    let a = arena_mut(world, i);
    let mine = if team == 0 {
        a.red_points += 1;
        a.blue_points -= 1;
        a.red_scores.entry(player).or_insert(0)
    } else {
        a.blue_points += 1;
        a.red_points -= 1;
        a.blue_scores.entry(player).or_insert(0)
    };
    *mine += 1;
    let mine = *mine;
    let (red, blue) = (a.red_points, a.blue_points);
    let left = seconds_left(world, i);
    broadcast(
        world,
        i,
        &server_packets::ex_cube_game_change_points(left, blue, red),
    );
    broadcast(
        world,
        i,
        &server_packets::ex_cube_game_extended_change_points(
            left,
            blue,
            red,
            team == 0,
            player,
            mine,
        ),
    );
}

/// The scheduled `EndEvent` of match `game`.
pub(crate) fn end_match(world: &mut World, i: usize, game: u32) {
    if arena(world, i).game != game || !arena(world, i).started {
        return;
    }
    end(world, i, false);
}

/// `endEventAbnormally`: no rewards.
fn end_abnormally(world: &mut World, i: usize) {
    let a = arena_mut(world, i);
    a.started = false;
    // Cancels whatever round or end is still scheduled.
    a.game += 1;
    end(world, i, true);
}

/// `EndEvent.run`.
fn end(world: &mut World, i: usize, abnormal: bool) {
    if !abnormal {
        reward(world, i);
    }
    set_players_back(world, i);
    clear(world, i);
    arena_mut(world, i).started = false;
}

/// `rewardPlayers`.
fn reward(world: &mut World, i: usize) {
    let a = arena(world, i);
    if a.red_points == a.blue_points {
        return;
    }
    let red_won = a.red_points > a.blue_points;
    arena_mut(world, i).red_won = red_won;
    let sorted = |m: &rustc_hash::FxHashMap<i32, i32>| {
        let mut v: Vec<(i32, i32)> = m.iter().map(|(&k, &v)| (k, v)).collect();
        v.sort_unstable();
        v
    };
    let a = arena(world, i);
    let (winners, losers) = if red_won {
        (sorted(&a.red_scores), sorted(&a.blue_scores))
    } else {
        (sorted(&a.blue_scores), sorted(&a.red_scores))
    };
    // `rewardAsWinner`: 2 for ten flips, then 8 and 5 to the best two of
    // those.
    let qualified: Vec<(i32, i32)> = winners.into_iter().filter(|&(_, p)| p >= 10).collect();
    for &(player, _) in &qualified {
        give_coins(world, player, 2);
    }
    let (mut first, mut second) = ((0, None), (0, None));
    for &(player, points) in &qualified {
        if points > first.0 {
            second = first;
            first = (points, Some(player));
        } else if points > second.0 {
            second = (points, Some(player));
        }
    }
    if let Some(p) = first.1 {
        give_coins(world, p, 8);
    }
    if let Some(p) = second.1 {
        give_coins(world, p, 5);
    }
    // `rewardAsLooser`.
    for (player, points) in losers {
        if points >= 10 {
            give_coins(world, player, 2);
        }
    }
    let team = if red_won { "Red Team" } else { "Blue Team" };
    broadcast(
        world,
        i,
        &server_packets::system_message_with(
            sm_ids::THE_C1_TEAM_HAS_WON,
            &[SmParam::Text(team.into())],
        ),
    );
}

/// `addItem(QUEST, 13067, n, player, true)`; a player who has logged out gets
/// nothing.
fn give_coins(world: &mut World, player: i32, count: i64) {
    if let Some(client_id) = helpers::client_for_player(world, player) {
        crate::game_loop::character::inventory::give_item_with_earned_message(
            world, client_id, player, COIN, count,
        );
    }
}

/// `setPlayersBack`.
fn set_players_back(world: &mut World, i: usize) {
    let end = server_packets::ex_cube_game_end(arena(world, i).red_won);
    for player in everyone(arena(world, i)) {
        crate::game_loop::skills::effects::expire_active_buffs(world, player);
        if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
            p.team = 0;
        }
        crate::game_loop::servitor::broadcast_team_to_summons(world, player);
        world
            .objects
            .remove_component::<BlockCheckerPlayer>(&player);
        if world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.transform_id != 0)
        {
            crate::game_loop::admin::transforms::remove_transform(world, player);
        }
        take_event_items(world, player);
        broadcast_relation(world, i, player);
        crate::game_loop::death::teleport_player(world, player, BACK.0, BACK.1, BACK.2);
        crate::game_loop::space::zones::revalidate_zone(world, player, true);
        helpers::send_to_player(world, player, end.clone());
        crate::game_loop::character::player_info::broadcast_user_info(world, player);
    }
}

/// Bonds and Land Mines do not leave the arena.
fn take_event_items(world: &mut World, player: i32) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    for item in [BOND, LAND_MINE] {
        let count = crate::game_loop::character::inventory::count_of(world, player, item);
        if count > 0 {
            crate::game_loop::character::inventory::take_items(
                world, client_id, player, item, count,
            );
        }
    }
}

/// `EndEvent.clearMe`.
fn clear(world: &mut World, i: usize) {
    let a = arena_mut(world, i);
    a.red.clear();
    a.blue.clear();
    a.votes.clear();
    a.red_scores.clear();
    a.blue_scores.clear();
    a.in_use = false;
    let blocks = std::mem::take(&mut a.blocks);
    let drops = std::mem::take(&mut a.drops);
    for block in blocks {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, block);
    }
    // A drop someone picked up is theirs to keep until they leave.
    for drop in drops {
        crate::game_loop::items::ground_items::handle_ground_item_decay(world, drop);
    }
}

/// `Player.deleteMe` → `HandysBlockCheckerManager.onDisconnect`, and F53:
/// a lobby player leaves the roster too.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    if !world.cfg.general.enable_block_checker_event {
        return;
    }
    let found = (0..4).find_map(|i| team_of(arena(world, i), player).map(|t| (i, t)));
    let Some((i, team)) = found else {
        return;
    };
    remove_player(world, player, i, team);
    if world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.team != 0)
    {
        crate::game_loop::skills::effects::expire_active_buffs(world, player);
        if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
            p.team = 0;
        }
        crate::game_loop::servitor::broadcast_team_to_summons(world, player);
        take_event_items(world, player);
        world
            .objects
            .remove_component::<BlockCheckerPlayer>(&player);
        crate::game_loop::space::position::set_position(world, player, BACK);
    }
}

/// `Player.getRelation`'s Block Checker part: in a match, red reads as an
/// enemy and blue as an ally, whoever looks.
pub(crate) fn relation_bits(world: &World, player: i32) -> i32 {
    use crate::game_loop::combat::pvp::{
        RELATION_ALLY, RELATION_ATTACKER, RELATION_ENEMY, RELATION_INSIEGE,
    };
    let Some(i) = arena_of(world, player) else {
        return 0;
    };
    let side = if team_of(arena(world, i), player) == Some(0) {
        RELATION_ENEMY
    } else {
        RELATION_ALLY
    };
    RELATION_INSIEGE | side | RELATION_ATTACKER
}

/// `Block.isAutoAttackable`: a player only from inside a match.
pub(crate) fn block_attackable_by(world: &World, attacker: i32) -> bool {
    !world.objects.has_component::<Player>(&attacker) || arena_of(world, attacker).is_some()
}

/// Is this NPC one of the blocks?
pub(crate) fn is_block(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.type_name == "Block")
}
