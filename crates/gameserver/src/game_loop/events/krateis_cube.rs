//! Krateis' Cube: the port of `managers/games/KrateisCubeManager`,
//! `KrateiArena`, the Entrance Manager (32503), the Match Managers
//! (32504–32506) and `ai/areas/FantasyIsle/KrateisCube`.
//!
//! Twice an hour, at :00 and :30, everyone for themselves in one of three
//! cubes by level. Registration closes three minutes before. The registered
//! who stand by the Entrance Manager go to the waiting room, and ten seconds
//! later into the cube for twenty minutes: three points for a player, one for
//! a monster, and the fallen come back to the waiting room after ten seconds.
//! The doors change every 25 seconds and the watchmen every 30. At the end
//! Fantasy Isle Coins, XP and SP by rank, from ten points on.
//!
//! F263, fixed here:
//! - nobody was let go at the end: whoever had fought once could register for
//!   no event at all until they logged in again, and the fallen were sent off
//!   dead;
//! - who registered during a match was put into that match, and lost their
//!   registration when it ended;
//! - who stood by the manager when too few had come stayed on the list but
//!   never counted again;
//! - the limit of 25 was never looked at;
//! - the doors went on turning for ever after the first match;
//! - logging out left the player on the list;
//! - a respawn begun in the last seconds of a match pulled the player back
//!   into the waiting room after it;
//! - a pet or servitor never got the buffs, or lost them;
//! - the manager always spoke of 27 or 57 minutes, however many were left.

use super::arena::{self, send_page};
use crate::data::arena_events::KrateisArena;
use crate::game_loop::combat::death;
use crate::game_loop::helpers;
use crate::game_loop::npc::{self, bosses::grand_boss::find_spawned};
use crate::game_loop::space::position::pos_of;
use crate::model::Player;
use crate::model::event::{KrateisArenaState, KrateisClock, KrateisStep};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

const ENTRANCE_MANAGER: i32 = 32503;
/// Kratei's Watchman, the two kinds.
const WATCHERS: [i32; 2] = [18601, 18602];
const OUTSIDE: (i32, i32, i32) = (-70381, -70937, -1428);
const FANTASY_ISLE: (i32, i32, i32) = (-59193, -56893, -2034);
const MATCH_MS: u64 = 1_200_000;
const NPC_SHOUT: i32 = 23;

const YOU_HAVE_S1_MINUTES_TO_REGISTER: i32 = 1_800_208;
const FIVE_MINUTES_TO_REGISTER: i32 = 1_800_203;
const THREE_MINUTES_TO_REGISTER: i32 = 1_800_204;
const ONE_MINUTE_TO_REGISTER: i32 = 1_800_205;
const THE_MATCH_WILL_BEGIN_IN_S1_MINUTES: i32 = 1_800_206;
const THE_MATCH_WILL_BEGIN_SHORTLY: i32 = 1_800_207;

fn template(world: &World, i: usize) -> &KrateisArena {
    &world.data.arena_events.krateis[i]
}

fn state(world: &mut World, i: usize) -> &mut KrateisArenaState {
    &mut world.events.krateis.arenas[i]
}

/// The arena whose running match holds the player.
pub(crate) fn match_of(world: &World, player: i32) -> Option<usize> {
    world
        .events
        .krateis
        .arenas
        .iter()
        .position(|a| a.players.iter().any(|&(oid, _)| oid == player))
}

/// The arena the player is registered for or fights in (`getKrateiArena`).
fn arena_of(world: &World, player: i32) -> Option<usize> {
    match_of(world, player).or_else(|| {
        world
            .events
            .krateis
            .arenas
            .iter()
            .position(|a| a.queue.contains(&player))
    })
}

fn shout(world: &World, npc_string: i32, param: Option<i64>) {
    let Some(manager) = find_spawned(world, ENTRANCE_MANAGER) else {
        return;
    };
    match param {
        None => npc::say::npc_say_typed(world, manager, NPC_SHOUT, npc_string),
        Some(param) => {
            let packet = server_packets::npc_say_param_typed(
                manager,
                ENTRANCE_MANAGER,
                NPC_SHOUT,
                npc_string,
                &param.to_string(),
            );
            crate::game_loop::net::broadcast::broadcast_from(world, manager, &packet);
        }
    }
}

// --- the clock ---------------------------------------------------------------

/// `KrateisCubeManager.load`
pub(crate) fn start(world: &mut World) {
    let count = world.data.arena_events.krateis.len();
    if count == 0 {
        return;
    }
    world.events.krateis.arenas = (0..count).map(|_| Default::default()).collect();
    open_registration(world);
}

fn schedule(world: &mut World, delay_ms: i64, what: KrateisClock) {
    let seq = world.events.krateis.clock;
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_ms,
        ScheduledTask::KrateisClock { seq, what },
    );
}

/// Milliseconds until the next :27 or :57.
pub(crate) fn until_close(now: i64) -> i64 {
    let into_hour = now.rem_euclid(3_600_000);
    [27, 57, 87]
        .into_iter()
        .map(|minute| minute * 60_000 - into_hour)
        .find(|&left| left > 0)
        .unwrap_or(1_800_000)
}

/// `recalcEventTime`
fn open_registration(world: &mut World) {
    world.events.krateis.registering = true;
    world.events.krateis.clock += 1;
    #[cfg(test)]
    let now = world
        .events
        .krateis
        .now_ms
        .unwrap_or_else(commons::util::now_millis);
    #[cfg(not(test))]
    let now = commons::util::now_millis();
    let left = until_close(now);
    shout(
        world,
        YOU_HAVE_S1_MINUTES_TO_REGISTER,
        Some((left + 59_999) / 60_000),
    );
    for minutes in [5u8, 3, 1] {
        let at = left - i64::from(minutes) * 60_000;
        if at > 0 {
            schedule(world, at, KrateisClock::Shout(minutes));
        }
    }
    schedule(world, left, KrateisClock::Close);
}

/// `ScheduledTask::KrateisClock`
pub(crate) fn on_clock(world: &mut World, seq: u32, what: KrateisClock) {
    if seq != world.events.krateis.clock {
        return;
    }
    match what {
        KrateisClock::Shout(minutes) => {
            let line = match minutes {
                5 => FIVE_MINUTES_TO_REGISTER,
                3 => THREE_MINUTES_TO_REGISTER,
                _ => ONE_MINUTE_TO_REGISTER,
            };
            shout(world, line, None);
        }
        // `closeRegistration`
        KrateisClock::Close => {
            world.events.krateis.registering = false;
            shout(world, THE_MATCH_WILL_BEGIN_IN_S1_MINUTES, Some(3));
            schedule(world, 180_000, KrateisClock::Prepare);
        }
        KrateisClock::Prepare => prepare(world),
        // `startEvent`
        KrateisClock::Start => {
            for i in 0..world.events.krateis.arenas.len() {
                let a = &world.events.krateis.arenas[i];
                if !a.active && !a.players.is_empty() {
                    start_match(world, i);
                }
            }
            schedule(world, 180_000, KrateisClock::Reopen);
        }
        KrateisClock::Reopen => open_registration(world),
    }
}

/// `prepareEvent`: who is near the manager goes to the waiting room.
fn prepare(world: &mut World) {
    let mut any = false;
    for i in 0..world.events.krateis.arenas.len() {
        let min = template(world, i).min_players.max(2);
        if !world.events.krateis.arenas[i].players.is_empty()
            || world.events.krateis.arenas[i].queue.len() < min
        {
            continue;
        }
        let (near, far): (Vec<i32>, Vec<i32>) = world.events.krateis.arenas[i]
            .queue
            .iter()
            .partition(|&&player| is_at_manager(world, player));
        for player in far {
            leave(world, player);
        }
        if near.len() < min {
            continue;
        }
        any = true;
        let a = state(world, i);
        a.queue.clear();
        a.game += 1;
        a.players = near.iter().map(|&player| (player, 0)).collect();
        for player in near {
            to_waiting_room(world, i, player);
        }
        step_in(world, i, 0, KrateisStep::StartsIn(10));
    }
    if any {
        shout(world, THE_MATCH_WILL_BEGIN_SHORTLY, None);
        schedule(world, 11_000, KrateisClock::Start);
    } else {
        open_registration(world);
    }
}

fn is_at_manager(world: &World, player: i32) -> bool {
    let Some(at) = find_spawned(world, ENTRANCE_MANAGER).and_then(|npc| pos_of(world, npc)) else {
        return false;
    };
    pos_of(world, player).is_some_and(|(x, y, z)| {
        crate::geo::distance::dist3d_xyz(x, y, z, at.0, at.1, at.2)
            <= f64::from(world.cfg.character.alt_party_range)
    })
}

// --- the match ---------------------------------------------------------------

fn step_in(world: &mut World, i: usize, delay_ms: u64, step: KrateisStep) {
    let game = world.events.krateis.arenas[i].game;
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        ScheduledTask::KrateisMatch {
            arena: i,
            game,
            step,
        },
    );
}

fn players(world: &World, i: usize) -> Vec<i32> {
    world.events.krateis.arenas[i]
        .players
        .iter()
        .map(|&(player, _)| player)
        .collect()
}

fn one_of(world: &World, places: &[(i32, i32, i32)]) -> Option<(i32, i32, i32)> {
    (!places.is_empty()).then(|| places[world.roll(places.len() as i32) as usize])
}

fn to_waiting_room(world: &mut World, i: usize, player: i32) {
    if let Some((x, y, z)) = one_of(world, &template(world, i).wait) {
        death::teleport_player_scattered(world, player, x, y, z);
    }
}

/// Into the cube, whole and with the arena's buffs (`addEffects`).
fn to_battle(world: &mut World, i: usize, player: i32) {
    if let Some((x, y, z)) = one_of(world, &template(world, i).battle) {
        death::teleport_player_scattered(world, player, x, y, z);
    }
    let mut all = crate::game_loop::servitor::summons_of(world, player);
    all.push(player);
    for oid in all {
        crate::game_loop::admin::vitals::heal_creature(world, oid);
        for buff in template(world, i).buffs.clone() {
            arena::cast_on_self(world, oid, buff);
        }
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// The scoreboard, best first.
fn record(world: &World, i: usize, kind: i32) -> Vec<u8> {
    let mut rows: Vec<(String, i32)> = world.events.krateis.arenas[i]
        .players
        .iter()
        .map(|&(player, points)| (helpers::player_name_or_empty(world, player), points))
        .collect();
    rows.sort_by_key(|&(_, points)| std::cmp::Reverse(points));
    let rows: Vec<(&str, i32)> = rows.iter().map(|(name, n)| (name.as_str(), *n)).collect();
    server_packets::ex_pvp_match_cc_record(kind, &rows)
}

/// `KrateiArena.startEvent`
fn start_match(world: &mut World, i: usize) {
    let a = state(world, i);
    a.active = true;
    a.doors_flip = false;
    a.watcher_flip = false;
    turn_doors(world, i);
    turn_watchers(world, i);
    // J, fixed: Java's `teleportAllPlayers` sends the board as UPDATE and
    // `checkRewardPlayers` as INITIALIZE; the port opens with INITIALIZE and
    // closes with FINISH, as the packet's states mean (and TvT does).
    let board = record(world, i, server_packets::PVP_MATCH_INITIALIZE);
    for player in players(world, i) {
        // Fallen in the waiting room's last second, or logged in dead.
        arena::raise(world, player);
        to_battle(world, i, player);
        helpers::send_to_player(world, player, server_packets::ex_pvp_match_cc_my_record(0));
        helpers::send_to_player(world, player, board.clone());
    }
    // `schedule(this::timeLeftInfo, time - 11000)`: "10" at 1189 s, "1" at
    // 1198 s, the end at 1200 s. The port counted down a second late.
    step_in(world, i, MATCH_MS - 11_000, KrateisStep::EndsIn(10));
    step_in(world, i, MATCH_MS, KrateisStep::End);
}

/// `changeDoorStatus(true)`: one half of the doors opens, the other closes.
fn turn_doors(world: &mut World, i: usize) {
    let a = state(world, i);
    let first = a.doors_flip;
    a.doors_flip = !first;
    let t = template(world, i);
    let (open, close, secs) = if first {
        (t.doors_a.clone(), t.doors_b.clone(), t.door_rotation_secs)
    } else {
        (t.doors_b.clone(), t.doors_a.clone(), t.door_rotation_secs)
    };
    set_doors(world, &open, true);
    set_doors(world, &close, false);
    step_in(world, i, secs * 1000, KrateisStep::Doors);
}

fn set_doors(world: &mut World, doors: &[i32], open: bool) {
    for &door in doors {
        crate::game_loop::npc::doors::set_door_by_id(world, door, open);
    }
}

/// `changeWatchers`: all of them change kind.
fn turn_watchers(world: &mut World, i: usize) {
    remove_watchers(world, i);
    let a = state(world, i);
    let npc_id = WATCHERS[usize::from(a.watcher_flip)];
    a.watcher_flip = !a.watcher_flip;
    for (x, y, z) in template(world, i).watchers.clone() {
        let Some(npc) = npc::spawn_npc_at(world, npc_id, x, y, z, 0) else {
            continue;
        };
        world.objects.add_components(
            &npc,
            (
                crate::model::components::combat::CoreAiDisabled,
                crate::model::components::combat::Immobilized,
            ),
        );
        state(world, i).watchers.push(npc);
    }
    let secs = template(world, i).watcher_rotation_secs;
    step_in(world, i, secs * 1000, KrateisStep::Watchers);
}

fn remove_watchers(world: &mut World, i: usize) {
    for npc in std::mem::take(&mut state(world, i).watchers) {
        npc::despawn_npc_by_oid(world, npc);
    }
}

/// `ScheduledTask::KrateisMatch`
pub(crate) fn on_step(world: &mut World, i: usize, game: u32, step: KrateisStep) {
    if world
        .events
        .krateis
        .arenas
        .get(i)
        .is_none_or(|a| a.game != game || a.players.is_empty() && !a.active)
    {
        return;
    }
    match step {
        KrateisStep::StartsIn(left) => {
            count_down(world, i, sm_ids::THE_MATCH_WILL_START_IN_S1_SEC, left);
            if left > 1 {
                step_in(world, i, 1000, KrateisStep::StartsIn(left - 1));
            }
        }
        KrateisStep::EndsIn(left) => {
            count_down(world, i, sm_ids::THE_GAME_WILL_END_IN_S1_SEC_2, left);
            if left > 1 {
                step_in(world, i, 1000, KrateisStep::EndsIn(left - 1));
            }
        }
        KrateisStep::Doors => turn_doors(world, i),
        KrateisStep::Watchers => turn_watchers(world, i),
        KrateisStep::End => end_match(world, i),
        KrateisStep::Respawn { player, left } => respawn(world, i, player, left),
    }
}

fn count_down(world: &World, i: usize, message: i16, left: i32) {
    for player in players(world, i) {
        helpers::send_sm_to_player(world, player, message, &[SmParam::Int(left)]);
    }
}

/// `Player.doDie`: the killer scores, the fallen waits to get up.
pub(crate) fn on_player_death(world: &mut World, player: i32, killer: i32) {
    let Some(i) = match_of(world, player) else {
        return;
    };
    let left = template(world, i).respawn_secs;
    step_in(world, i, 0, KrateisStep::Respawn { player, left });
    if killer != player && match_of(world, killer) == Some(i) {
        let points = template(world, i).point_per_player;
        add_points(world, i, killer, points);
    }
}

/// `RespawnTask`
fn respawn(world: &mut World, i: usize, player: i32, left: i32) {
    if match_of(world, player) != Some(i) || !helpers::is_dead(world, player) {
        return;
    }
    if left > 0 {
        helpers::send_sm_to_player(
            world,
            player,
            sm_ids::RESURRECTION_WILL_TAKE_PLACE_IN_THE_WAITING_ROOM_AFTER_S1_SEC,
            &[SmParam::Int(left)],
        );
        let left = left - 1;
        // `RespawnTask.run`: the run that says "1" also raises the fallen
        // (`_time > 0` reschedules, `else` respawns); the port waited one
        // more second.
        if left > 0 {
            step_in(world, i, 1000, KrateisStep::Respawn { player, left });
            return;
        }
    }
    arena::strip(world, player);
    // `respawnEffects`: `doRevive(100.)`, the config respawn shares (65 % HP
    // on the stock config) and all the XP back; not a full heal.
    death::do_revive_power(world, player, 100.0);
    to_waiting_room(world, i, player);
}

/// The script's `onKill`: a monster of the cube fell to the player.
pub(crate) fn on_monster_kill(world: &mut World, player: i32) {
    if let Some(i) = match_of(world, player) {
        let points = template(world, i).point_per_mob;
        add_points(world, i, player, points);
    }
}

fn add_points(world: &mut World, i: usize, player: i32, points: i32) {
    if !world.events.krateis.arenas[i].active {
        return;
    }
    let Some(row) = state(world, i)
        .players
        .iter_mut()
        .find(|(oid, _)| *oid == player)
    else {
        return;
    };
    row.1 += points;
    let total = row.1;
    helpers::send_to_player(
        world,
        player,
        server_packets::ex_pvp_match_cc_my_record(total),
    );
    let board = record(world, i, server_packets::PVP_MATCH_UPDATE);
    for other in players(world, i) {
        helpers::send_to_player(world, other, board.clone());
    }
}

/// `KrateiArena.endEvent`
fn end_match(world: &mut World, i: usize) {
    let board = record(world, i, server_packets::PVP_MATCH_FINISH);
    remove_watchers(world, i);
    let t = template(world, i);
    let doors: Vec<i32> = t.doors_a.iter().chain(&t.doors_b).copied().collect();
    set_doors(world, &doors, false);
    let a = state(world, i);
    a.active = false;
    a.game += 1;
    let mut ranking = std::mem::take(&mut a.players);
    ranking.sort_by_key(|&(_, points)| std::cmp::Reverse(points));
    for &(player, _) in &ranking {
        arena::set_registered(world, player, false);
        arena::strip(world, player);
        // `endEvent` heals nobody; only the dead are raised (F263), so the
        // living leave as they are.
        if helpers::is_dead(world, player) {
            arena::raise(world, player);
        }
        let (x, y, z) = OUTSIDE;
        death::teleport_player_scattered(world, player, x, y, z);
        helpers::send_to_player(world, player, server_packets::ex_pvp_match_cc_retire());
        helpers::send_to_player(world, player, board.clone());
    }
    reward(world, i, &ranking);
}

/// `checkRewardPlayers`
fn reward(world: &mut World, i: usize, ranking: &[(i32, i32)]) {
    let t = template(world, i).clone();
    let mut share = 0.05;
    for (pos, &(player, points)) in ranking.iter().enumerate() {
        if points < t.min_points {
            continue;
        }
        let rank = (ranking.len() / (pos + 1)) as f64;
        let count = (f64::from(points) * share * (1.0 + rank * 0.04)) as i64;
        share -= 0.0016;
        if count <= 0 {
            continue;
        }
        death::add_exp_and_sp(
            world,
            player,
            (count * t.exp_modifier) as f64,
            (count * t.sp_modifier) as f64,
            false,
        );
        for &r in &t.rewards {
            let amount = if r.use_modifier { count } else { r.amount };
            arena::pay(world, player, r, amount);
        }
    }
}

/// `KrateiArena.removePlayer`
pub(crate) fn leave(world: &mut World, player: i32) -> bool {
    let Some(i) = arena_of(world, player) else {
        return false;
    };
    let a = state(world, i);
    a.queue.retain(|&oid| oid != player);
    a.players.retain(|&(oid, _)| oid != player);
    arena::set_registered(world, player, false);
    true
}

/// Out of a match by the door or by an escape scroll.
pub(crate) fn walk_out(world: &mut World, player: i32) {
    let fought = match_of(world, player).is_some();
    if leave(world, player) && fought {
        arena::strip(world, player);
        helpers::send_to_player(world, player, server_packets::ex_pvp_match_cc_retire());
    }
}

pub(crate) fn on_logout(world: &mut World, player: i32) {
    let fought = match_of(world, player).is_some();
    if leave(world, player) && fought {
        arena::strip(world, player);
        arena::raise(world, player);
        crate::game_loop::space::position::set_position(world, player, OUTSIDE);
    }
}

// --- the managers ------------------------------------------------------------

/// `getHtmlPath` of both managers.
pub(crate) fn page(npc_id: i32, value: i32) -> String {
    match value {
        0 => format!("krateisCube/{npc_id}.htm"),
        n => format!("krateisCube/{npc_id}-0{n}.htm"),
    }
}

/// `KrateisCubeManager.onBypassFeedback`. `false`: not one of its commands.
pub(crate) fn entrance_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) -> bool {
    let answer = if let Some(arg) = command.strip_prefix("Register") {
        match register(world, player, arg.trim().parse().unwrap_or(0)) {
            Some(value) => value,
            None => return true,
        }
    } else if command.starts_with("SeeList") {
        match helpers::level_of(world, player) {
            Some(level) if level >= 70 => 2,
            _ => 9,
        }
    } else if command.starts_with("Cancel") {
        if !leave(world, player) {
            return true;
        }
        5
    } else if command.starts_with("TeleportToFI") {
        let (x, y, z) = FANTASY_ISLE;
        death::teleport_player_scattered(world, player, x, y, z);
        return true;
    } else {
        return false;
    };
    send_page(
        world,
        client_id,
        npc_oid,
        &page(ENTRANCE_MANAGER, answer),
        &[],
    );
    true
}

/// `Register N`: the page to show, unless a message already said no.
fn register(world: &mut World, player: i32, id: i32) -> Option<i32> {
    let refuse = |message: i16| helpers::send_sm_bare_to_player(world, player, message);
    // `(getInventoryLimit() * 0.8) <= getInventory().getSize()`: every item,
    // quest items too, and refused at 80 % exactly (not `isInventoryUnder80`).
    let size = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player)
        .map_or(0, |inv| inv.items().len());
    let limit = crate::game_loop::stats::weight::inventory_limit(world, player);
    if f64::from(limit) * 0.8 <= size as f64 {
        refuse(sm_ids::YOU_CAN_PROCEED_ONLY_WHEN_THE_INVENTORY_WEIGHT_IS_BELOW_80_PERCENT_AND_THE_QUANTITY_IS_BELOW_90_PERCENT);
        return Some(8);
    }
    if arena_of(world, player).is_none() && arena::is_engaged(world, player) {
        refuse(sm_ids::YOU_CANNOT_BE_SIMULTANEOUSLY_REGISTERED_FOR_PVP_MATCHES_SUCH_AS_THE_OLYMPIAD_UNDERGROUND_COLISEUM_AERIAL_CLEFT_KRATEI_S_CUBE_AND_HANDY_S_BLOCK_CHECKERS);
        return None;
    }
    let p = world.objects.get_component::<Player>(&player)?;
    if p.cursed_weapon_equipped_id != 0 {
        refuse(sm_ids::YOU_CANNOT_REGISTER_WHILE_IN_POSSESSION_OF_A_CURSED_WEAPON);
        return None;
    }
    let Some(i) = world
        .data
        .arena_events
        .krateis
        .iter()
        .position(|a| a.id == id)
        .filter(|&i| i < world.events.krateis.arenas.len())
    else {
        return Some(9);
    };
    let t = template(world, i);
    if !(t.min_level..=t.max_level).contains(&p.level) {
        return Some(6);
    }
    if !world.events.krateis.registering {
        return Some(7);
    }
    if arena_of(world, player).is_some() {
        return Some(4);
    }
    if world.events.krateis.arenas[i].queue.len() >= t.max_players {
        refuse(sm_ids::YOU_CANNOT_REGISTER_BECAUSE_CAPACITY_HAS_BEEN_EXCEEDED);
        return None;
    }
    state(world, i).queue.push(player);
    arena::set_registered(world, player, true);
    Some(3)
}

/// `KrateisMatchManager.onBypassFeedback`. `false`: not one of its commands.
pub(crate) fn match_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    (npc_oid, npc_id): (i32, i32),
    command: &str,
) -> bool {
    let here = match_of(world, player).filter(|&i| template(world, i).manager == npc_id);
    let (x, y, z) = OUTSIDE;
    if command.starts_with("TeleToArena") {
        match here {
            Some(i) if world.events.krateis.arenas[i].active => to_battle(world, i, player),
            Some(_) => send_page(world, client_id, npc_oid, &page(npc_id, 1), &[]),
            None => {
                helpers::send_sm_bare_to_player(
                    world,
                    player,
                    sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_DO_NOT_MEET_THE_REQUIREMENTS,
                );
                death::teleport_player_scattered(world, player, x, y, z);
            }
        }
    } else if command.starts_with("TeleFromArena") {
        if here.is_some() {
            walk_out(world, player);
        }
        death::teleport_player_scattered(world, player, x, y, z);
    } else {
        return false;
    }
    true
}
