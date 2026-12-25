//! The Underground Coliseum: the port of
//! `managers/games/UndergroundColiseumManager`, `UCArena`, `UCTeam`,
//! `UCPoint`, `UCRunningTask`, the Entrance Managers (`UCManager`), the
//! teleporter (`UCHelper`) and the Resurrection Towers (`UCTower`).
//!
//! Parties of seven fight each other by level, for two hours on the evenings
//! the configuration names. Two registered parties have a minute to gather at
//! the Entrance Manager; then both are spread over the arena's rooms. The
//! first to fall in a room opens its doors. While a team's tower stands its
//! fallen get up beside it; without it they stay down, and a team that lies
//! down whole has lost. After ten minutes the kills decide, then who
//! registered first. The winner stays for the next party, and earns more with
//! every win in a row.
//!
//! F264, fixed here:
//! - the first team was blue in every message and red in the arena;
//! - the party that stayed on kept its victory and its kills, so it won the
//!   next match however that ended;
//! - a team was never found wiped out, for the last to fall still counted as
//!   standing; nor was one whose tower fell when all lay dead;
//! - who fell to anything but a player lay there for good;
//! - the fourth room was never used;
//! - the best team was overwritten by any later one, and never reached the
//!   database a second time;
//! - the registered stayed on the list over the closing, and a countdown went
//!   on through it;
//! - only the leader was looked at for another event or a cursed weapon;
//! - who logged out came back inside the arena.

use super::arena::{self, send_page};
use crate::data::arena_events::ColiseumArena;
use crate::db::DbCommand;
use crate::game_loop::combat::death;
use crate::game_loop::helpers;
use crate::game_loop::npc::{self, bosses::grand_boss::find_spawned};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::upkeep::global_vars;
use crate::model::Player;
use crate::model::components::social::PartyRef;
use crate::model::event::{ColiseumEntry, ColiseumFighter, ColiseumState, ColiseumStep};
use crate::network::server_packets::{self, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

const START_VAR: &str = "UC_START_TIME";
const STOP_VAR: &str = "UC_STOP_TIME";
const FIGHT_MS: u64 = 600_000;
const IDLE_MS: u64 = 540_000;
const MAX_WAITING: usize = 5;
const TEAM_COLOURS: [u8; 2] = [1, 2];

const MATCH_BEGINS_IN_S1_MINUTES: i32 = 1_800_080;
const S1_SECONDS_REMAINING: i32 = 1_800_079;
const CANCELED_TOO_FAR_FROM_THE_MANAGER: i32 = 1_800_081;

/// `UCHelper.LOCATIONS`
pub(crate) const HELPER_PLACES: [[(i32, i32, i32); 2]; 5] = [
    [(-84_451, -45_452, -10_728), (-84_580, -45_587, -10_728)],
    [(-86_154, -50_429, -10_728), (-86_118, -50_624, -10_728)],
    [(-82_009, -53_652, -10_728), (-81_802, -53_665, -10_728)],
    [(-77_603, -50_673, -10_728), (-77_586, -50_503, -10_728)],
    [(-79_186, -45_644, -10_728), (-79_309, -45_561, -10_728)],
];

fn template(world: &World, i: usize) -> &ColiseumArena {
    &world.data.arena_events.coliseum[i]
}

fn arena(world: &World, i: usize) -> &ColiseumState {
    &world.events.underground_coliseum.arenas[i]
}

fn arena_mut(world: &mut World, i: usize) -> &mut ColiseumState {
    &mut world.events.underground_coliseum.arenas[i]
}

fn fighter(world: &World, player: i32) -> Option<ColiseumFighter> {
    world
        .objects
        .get_component::<ColiseumFighter>(&player)
        .copied()
}

/// `getUCState() != UC_STATE_NONE`
pub(crate) fn is_fighting(world: &World, player: i32) -> bool {
    world.objects.has_component::<ColiseumFighter>(&player)
}

fn party_of(world: &World, player: i32) -> Option<u32> {
    world
        .objects
        .get_component::<PartyRef>(&player)
        .map(|r| r.0)
}

fn party_members(world: &World, party: u32) -> Vec<i32> {
    world
        .parties
        .get(&party)
        .map(|p| p.members.clone())
        .unwrap_or_default()
}

/// `Party.getUCState() != null`
fn party_is_in(world: &World, party: u32) -> bool {
    world.events.underground_coliseum.arenas.iter().any(|a| {
        a.waiting
            .iter()
            .chain(a.teams.iter().filter_map(|t| t.party.as_ref()))
            .any(|e| e.party == party)
    })
}

/// The player's party waits for a match.
pub(super) fn is_registered(world: &World, player: i32) -> bool {
    party_of(world, player).is_some_and(|party| party_is_in(world, party))
}

// --- opening hours -----------------------------------------------------------

/// `UndergroundColiseumManager.load`
pub(crate) fn start(world: &mut World) {
    let count = world.data.arena_events.coliseum.len();
    world.events.underground_coliseum.arenas = (0..count).map(|_| Default::default()).collect();
    let now = commons::util::now_millis();
    if period(world).1 <= now && !generate_period(world, now) {
        return;
    }
    let (from, _) = period(world);
    if from <= now {
        switch(world, true);
    } else {
        schedule_period(world, from - now, true);
    }
}

fn period(world: &World) -> (i64, i64) {
    (
        global_vars::get_i64(world, START_VAR, 0),
        global_vars::get_i64(world, STOP_VAR, 0),
    )
}

/// `generateNewDate`
fn generate_period(world: &mut World, now: i64) -> bool {
    let Some(delay) =
        commons::cron::SchedulingPattern::parse(&world.cfg.underground_coliseum.start_time)
            .and_then(|pattern| pattern.delay_from(now))
    else {
        return false;
    };
    let from = now + delay;
    let until = from + world.cfg.underground_coliseum.period_hours * 3_600_000;
    global_vars::set(world, START_VAR, from);
    global_vars::set(world, STOP_VAR, until);
    true
}

fn schedule_period(world: &mut World, delay_ms: i64, open: bool) {
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_ms.max(1000),
        ScheduledTask::ColiseumPeriod { open },
    );
}

/// `UCRegistrationTask`: opens or closes all arenas.
pub(crate) fn switch(world: &mut World, open: bool) {
    let now = commons::util::now_millis();
    world.events.underground_coliseum.open = open;
    for i in 0..world.events.underground_coliseum.arenas.len() {
        if open {
            schedule_next(world, i, IDLE_MS);
        } else {
            close(world, i);
        }
    }
    if world.cfg.underground_coliseum.announce {
        helpers::announce_to_all_online(
            world,
            if open {
                "Underground Coliseum has started!"
            } else {
                "Underground Coliseum has stopped!"
            },
        );
    }
    if open {
        let until = period(world).1;
        schedule_period(world, until - now, false);
    } else if generate_period(world, now) {
        let from = period(world).0;
        schedule_period(world, from - now, true);
    }
}

fn close(world: &mut World, i: usize) {
    if arena(world, i).fighting {
        finish(world, i);
    }
    let seq = arena(world, i).seq;
    *arena_mut(world, i) = ColiseumState {
        seq: seq + 1,
        ..Default::default()
    };
}

// --- the arena's task --------------------------------------------------------

fn step_in(world: &mut World, i: usize, delay_ms: u64, step: ColiseumStep) {
    let seq = arena(world, i).seq;
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        ScheduledTask::ColiseumArena {
            arena: i,
            seq,
            step,
        },
    );
}

/// `runNewTask` / `runTaskNow`: whatever the arena had planned is off.
fn schedule_next(world: &mut World, i: usize, delay_ms: u64) {
    arena_mut(world, i).seq += 1;
    step_in(world, i, delay_ms, ColiseumStep::Next);
}

/// `ScheduledTask::ColiseumArena`
pub(crate) fn on_step(world: &mut World, i: usize, seq: u32, step: ColiseumStep) {
    if world
        .events
        .underground_coliseum
        .arenas
        .get(i)
        .is_none_or(|a| a.seq != seq)
    {
        return;
    }
    match step {
        ColiseumStep::Next => next_match(world, i),
        ColiseumStep::Countdown(left) => count_down(world, i, left),
        ColiseumStep::Resurrect(player) => resurrect(world, i, player),
    }
}

/// `UCRunningTask.run`
fn next_match(world: &mut World, i: usize) {
    let winner = arena(world, i).fighting.then(|| finish(world, i));
    // A party that broke up is no longer waiting.
    let parties: Vec<u32> = world.parties.keys().copied().collect();
    let a = arena_mut(world, i);
    a.waiting.retain(|e| parties.contains(&e.party));
    let stays = winner.filter(|&w| {
        !a.waiting.is_empty() && a.teams[w].party.is_some_and(|e| parties.contains(&e.party))
    });
    if let Some(w) = stays {
        let challenger = a.waiting.remove(0);
        a.teams[1 - w].party = Some(challenger);
    } else {
        a.teams = Default::default();
        if a.waiting.len() >= 2 {
            for team in 0..2 {
                a.teams[team].party = Some(a.waiting.remove(0));
            }
        }
    }
    if a.teams.iter().all(|t| t.party.is_some()) {
        a.busy = true;
        a.seq += 1;
        count_down(world, i, 60);
    } else {
        a.busy = false;
        schedule_next(world, i, IDLE_MS);
    }
}

/// Everyone of the two parties, or of the two teams once they fight.
fn audience(world: &World, i: usize) -> Vec<i32> {
    let a = arena(world, i);
    a.teams
        .iter()
        .flat_map(|t| match t.party {
            Some(e) if !a.fighting => party_members(world, e.party),
            _ => t.members.clone(),
        })
        .collect()
}

fn broadcast(world: &World, i: usize, packet: &[u8]) {
    for player in audience(world, i) {
        helpers::send_to_player(world, player, packet.to_vec());
    }
}

/// `prepareStart`: the minute before a match.
fn count_down(world: &mut World, i: usize, left: i32) {
    let (line, number, time, wait) = match left {
        60 => (MATCH_BEGINS_IN_S1_MINUTES, 1, 5000, 30),
        30 => (S1_SECONDS_REMAINING, 30, 5000, 20),
        10 => (S1_SECONDS_REMAINING, 10, 3000, 5),
        0 => return begin(world, i),
        n => (S1_SECONDS_REMAINING, n, 1000, 1),
    };
    broadcast(
        world,
        i,
        &server_packets::ex_show_screen_message_npc_string(line, 2, time, &[&number.to_string()]),
    );
    step_in(
        world,
        i,
        wait as u64 * 1000,
        ColiseumStep::Countdown(left - wait),
    );
}

fn is_ready(world: &World, i: usize, team: usize) -> bool {
    let Some(entry) = arena(world, i).teams[team].party else {
        return false;
    };
    let t = template(world, i);
    let Some(at) = find_spawned(world, t.curator).and_then(|npc| pos_of(world, npc)) else {
        return false;
    };
    let range = f64::from(world.cfg.character.alt_party_range);
    let members = party_members(world, entry.party);
    members.len() >= world.cfg.underground_coliseum.party_size
        // `prepareStart` asks only the party size and that every member is
        // within `AltPartyRange` of the manager; class, level and other
        // events were the registration's. The port also asked those here and
        // cancelled with the misleading "too far" line.
        && members.iter().all(|&player| {
            pos_of(world, player).is_some_and(|(x, y, z)| {
                crate::geo::distance::dist3d_xyz(x, y, z, at.0, at.1, at.2) <= range
            })
        })
}

/// Second class, and of the arena's level.
fn fits(world: &World, i: usize, player: i32) -> bool {
    let t = template(world, i);
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| {
            crate::model::class_names::class_level(p.class_id) >= 2
                && (t.min_level..=t.max_level).contains(&p.level)
        })
}

fn has_cursed_weapon(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
}

/// The end of `prepareStart`, `splitMembersAndTeleport` and `startFight`.
fn begin(world: &mut World, i: usize) {
    if !(0..2).all(|team| is_ready(world, i, team)) {
        broadcast(
            world,
            i,
            &server_packets::ex_show_screen_message_npc_string(
                CANCELED_TOO_FAR_FROM_THE_MANAGER,
                2,
                5000,
                &[],
            ),
        );
        let a = arena_mut(world, i);
        a.teams = Default::default();
        a.busy = false;
        schedule_next(world, i, IDLE_MS);
        return;
    }
    for team in 0..2 {
        let members = arena(world, i).teams[team]
            .party
            .map(|e| party_members(world, e.party))
            .unwrap_or_default();
        arena_mut(world, i).teams[team].members = members;
    }
    arena_mut(world, i).fighting = true;
    schedule_next(world, i, FIGHT_MS);
    broadcast_record(world, i, server_packets::PVP_MATCH_INITIALIZE, 0);
    let rooms = template(world, i).rooms.clone();
    for (team, colour) in TEAM_COLOURS.into_iter().enumerate() {
        for (n, player) in arena(world, i).teams[team]
            .members
            .clone()
            .into_iter()
            .enumerate()
        {
            let room = n % rooms.len().max(1);
            let from = pos_of(world, player).unwrap_or_default();
            world.objects.add_components(
                &player,
                ColiseumFighter {
                    arena: i,
                    team,
                    room: Some(room),
                    kills: 0,
                    deaths: 0,
                    from,
                },
            );
            if helpers::is_dead(world, player) {
                arena::raise(world, player);
            }
            if let Some(&(x, y, z)) = rooms.get(room).map(|r| &r.at) {
                death::teleport_player_scattered(world, player, x, y, z);
            }
            arena::set_team(world, player, colour);
        }
        if let Some(&(npc_id, (x, y, z))) = template(world, i).towers.get(team) {
            let tower = npc::spawn_npc_at(world, npc_id, x, y, z, 0);
            // `UCTower.getTeam()`: the tower wears its team's circle, which
            // `NpcInfo` carries; the port spawned it with none.
            if let Some(oid) = tower
                && let Some(n) = world
                    .objects
                    .get_component_mut::<crate::model::npc::Npc>(&oid)
            {
                n.team = colour;
                npc::introduce_npc(world, oid);
            }
            arena_mut(world, i).teams[team].tower = tower;
        }
    }
    broadcast_record(world, i, server_packets::PVP_MATCH_UPDATE, 0);
    broadcast_kills(world, i);
}

fn broadcast_record(world: &World, i: usize, state: i32, winner: i32) {
    let teams = [0, 1].map(|team| {
        let t = &arena(world, i).teams[team];
        let rows = t
            .members
            .iter()
            .map(|&player| {
                let f = fighter(world, player);
                (
                    helpers::player_name_or_empty(world, player),
                    f.map_or(0, |f| f.kills),
                    f.map_or(0, |f| f.deaths),
                )
            })
            .collect();
        (t.kills, rows)
    });
    broadcast(
        world,
        i,
        &server_packets::ex_pvp_match_record(state, winner, &teams),
    );
}

fn broadcast_kills(world: &World, i: usize) {
    let [blue, red] = [0, 1].map(|team| arena(world, i).teams[team].kills);
    broadcast(world, i, &server_packets::ex_pvp_match_user_die(blue, red));
}

// --- the fight ---------------------------------------------------------------

/// `UCTeam.onKill`
pub(crate) fn on_player_death(world: &mut World, player: i32, killer: i32) {
    let Some(victim) = fighter(world, player) else {
        return;
    };
    let i = victim.arena;
    // `UCTeam.onKill` counts only a kill by a player of another party: the
    // death count and the room's opening (`UCPoint.checkPlayer`) come with
    // it. The port counted a death and opened the room for any death (a
    // fall, a monster, a team-mate). The tower and wipe checks below stay
    // for every death (F264).
    if fighter(world, killer).is_some_and(|k| k.arena == i && k.team != victim.team) {
        if let Some(f) = world.objects.get_component_mut::<ColiseumFighter>(&player) {
            f.deaths += 1;
        }
        if let Some(f) = world.objects.get_component_mut::<ColiseumFighter>(&killer) {
            f.kills += 1;
        }
        arena_mut(world, i).teams[1 - victim.team].kills += 1;
        broadcast_kills(world, i);
        if let Some(room) = victim.room {
            open_room(world, i, room);
        }
    }
    if arena(world, i).teams[victim.team].tower.is_some() {
        let delay = world.cfg.underground_coliseum.resurrection_secs * 1000;
        step_in(world, i, delay, ColiseumStep::Resurrect(player));
    } else {
        check_wiped(world, i, victim.team);
    }
}

/// `UCPoint.checkPlayer`: the doors open, and everyone in there is out.
fn open_room(world: &mut World, i: usize, room: usize) {
    set_doors(world, i, Some(room), true);
    for player in audience(world, i) {
        if let Some(f) = world.objects.get_component_mut::<ColiseumFighter>(&player)
            && f.room == Some(room)
        {
            f.room = None;
        }
    }
}

fn set_doors(world: &mut World, i: usize, room: Option<usize>, open: bool) {
    let doors: Vec<i32> = template(world, i)
        .rooms
        .iter()
        .enumerate()
        .filter(|&(n, _)| room.is_none_or(|room| room == n))
        .flat_map(|(_, r)| r.doors.clone())
        .collect();
    for door in doors {
        npc::doors::set_door_by_id(world, door, open);
    }
}

/// A team without a tower and with nobody standing has lost.
fn check_wiped(world: &mut World, i: usize, team: usize) {
    let a = arena(world, i);
    if !a.fighting
        || a.loser.is_some()
        || (a.teams[team].tower.is_some() && !a.teams[team].members.is_empty())
        || a.teams[team]
            .members
            .iter()
            .any(|&player| !helpers::is_dead(world, player))
    {
        return;
    }
    arena_mut(world, i).loser = Some(team);
    schedule_next(world, i, 0);
}

fn resurrect(world: &mut World, i: usize, player: i32) {
    let Some(f) = fighter(world, player) else {
        return;
    };
    if arena(world, i).teams[f.team].tower.is_none() || !helpers::is_dead(world, player) {
        return;
    }
    let Some(&(_, (x, y, z))) = template(world, i).towers.get(f.team) else {
        return;
    };
    arena::raise(world, player);
    let (dx, dy) = (2 + world.roll(49), 10 + world.roll(91));
    // `teleToLocation(..., true)`: the random offset on top.
    death::teleport_player_scattered(world, player, x + dx, y + dy, z);
    for summon in crate::game_loop::servitor::summons_of(world, player) {
        crate::game_loop::combat::attack::abort_attack(world, summon);
        crate::game_loop::skills::cast::abort_cast(world, summon);
        if !helpers::is_dead(world, summon) {
            crate::game_loop::admin::vitals::heal_creature(world, summon);
        }
    }
}

/// The arena and team whose tower this is.
fn tower_of(world: &World, npc: i32) -> Option<(usize, usize)> {
    world
        .events
        .underground_coliseum
        .arenas
        .iter()
        .enumerate()
        .find_map(|(i, a)| {
            let team = a.teams.iter().position(|t| t.tower == Some(npc))?;
            Some((i, team))
        })
}

/// Whether `npc` is a tower of the Coliseum (a live `UCTower`).
pub(crate) fn is_tower(world: &World, npc: i32) -> bool {
    tower_of(world, npc).is_some()
}

/// `UCTower.reduceCurrentHp`'s `attacker.getTeam() == getTeam()`: a hit from
/// the tower's own team does nothing. `getTeam()` is the creature's own team
/// for a player or an NPC, its owner's for a summon or a symbol
/// (`Summon.getTeam`, `EffectPoint.getTeam`) and its summoner's for a clone
/// (`Doppelganger.getTeam`). The tower's is its team's colour, which it wears
/// (`Npc::team`). Round 50: this used to be folded into `isAutoAttackable`,
/// which is `return true` in Java.
pub(crate) fn tower_refuses_hit(world: &World, npc: i32, attacker: i32) -> bool {
    if !is_tower(world, npc) {
        return false;
    }
    let team_of = |oid: i32| -> u8 {
        let oid = crate::game_loop::npc::doppelganger::owner_of(world, oid).unwrap_or(oid);
        let actor = crate::game_loop::combat::pvp::acting_player(world, oid);
        if let Some(p) = world.objects.get_component::<Player>(&actor) {
            return p.team;
        }
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&oid)
            .map_or(0, |n| n.team)
    };
    team_of(attacker) == team_of(npc)
}

/// `UCTower.doDie`
pub(crate) fn on_npc_death(world: &mut World, npc: i32) {
    if let Some((i, team)) = tower_of(world, npc) {
        arena_mut(world, i).teams[team].tower = None;
        check_wiped(world, i, team);
    }
}

/// `generateWinner` and `removeTeams`: the winning team's index.
fn finish(world: &mut World, i: usize) -> usize {
    let a = arena(world, i);
    let [blue, red] = &a.teams;
    let since = |t: &crate::model::event::ColiseumTeam| t.party.map_or(i64::MAX, |e| e.since);
    let winner = match a.loser {
        Some(loser) => 1 - loser,
        None => match blue.kills.cmp(&red.kills) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => usize::from(since(blue) > since(red)),
        },
    };
    let message = if winner == 0 {
        sm_ids::THE_BLUE_TEAM_IS_VICTORIOUS
    } else {
        sm_ids::THE_RED_TEAM_IS_VICTORIOUS
    };
    for player in audience(world, i) {
        helpers::send_sm_bare_to_player(world, player, message);
    }
    for team in 0..2 {
        if let Some(tower) = arena_mut(world, i).teams[team].tower.take() {
            npc::despawn_npc_by_oid(world, tower);
        }
    }
    reward(world, i, winner);
    broadcast_record(
        world,
        i,
        server_packets::PVP_MATCH_FINISH,
        winner as i32 + 1,
    );
    for player in audience(world, i) {
        if helpers::is_dead(world, player) {
            arena::raise(world, player);
        }
        // `removeTeams`: `teleToLocation(x, y, z, heading, true)`, scattered.
        if let Some((x, y, z)) = release(world, player) {
            death::teleport_player_scattered(world, player, x, y, z);
        }
    }
    set_doors(world, i, None, false);
    let a = arena_mut(world, i);
    a.fighting = false;
    a.loser = None;
    let beaten = a.teams[1 - winner].party.map(|e| e.party);
    a.teams[1 - winner] = Default::default();
    let t = &mut a.teams[winner];
    t.last_opponent = beaten;
    t.members.clear();
    t.kills = 0;
    winner
}

/// No fighter any more: where they stood before.
fn release(world: &mut World, player: i32) -> Option<(i32, i32, i32)> {
    let f = fighter(world, player)?;
    world.objects.remove_component::<ColiseumFighter>(&player);
    arena::set_team(world, player, 0);
    Some(f.from)
}

/// `computeReward`'s modifier by wins in a row.
fn win_modifier(wins: i32) -> f64 {
    const BY_WINS: [f64; 10] = [1.0, 1.06, 1.12, 1.18, 1.25, 1.27, 1.3, 1.32, 1.35, 1.37];
    BY_WINS
        .get((wins - 1).max(0) as usize)
        .copied()
        .unwrap_or(1.4)
}

/// `increaseConsecutiveWins` and `computeReward`
fn reward(world: &mut World, i: usize, winner: usize) {
    let id = template(world, i).id;
    let beaten = arena(world, i).teams[1 - winner].party.map(|e| e.party);
    let t = &mut arena_mut(world, i).teams[winner];
    t.wins += 1;
    let (wins, party, again) = (
        t.wins,
        t.party,
        t.last_opponent.is_some() && t.last_opponent == beaten,
    );
    let members = t.members.clone();
    if wins > 1
        && world
            .events
            .underground_coliseum
            .best_teams
            .get(&id)
            .is_none_or(|&(_, best)| wins > best)
        && let Some(leader) = party
            .and_then(|e| world.parties.get(&e.party))
            .map(|p| p.leader())
    {
        let leader = helpers::player_name_or_empty(world, leader);
        world
            .events
            .underground_coliseum
            .best_teams
            .insert(id, (leader.clone(), wins));
        let _ = world.db.send(DbCommand::SaveUndergroundColiseum {
            arena_id: id,
            leader,
            wins,
        });
    }
    if again {
        return;
    }
    let modifier = win_modifier(wins);
    for player in members {
        for r in template(world, i).rewards.clone() {
            let amount = if r.use_modifier {
                (r.amount as f64 * modifier) as i64
            } else {
                r.amount
            };
            arena::pay(world, player, r, amount);
        }
    }
}

/// Out of the arena, and back where they came from at the next login.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    let Some(f) = fighter(world, player) else {
        return;
    };
    if helpers::is_dead(world, player) {
        arena::raise(world, player);
    }
    if let Some(from) = release(world, player) {
        crate::game_loop::space::position::set_position(world, player, from);
    }
    arena_mut(world, f.arena).teams[f.team]
        .members
        .retain(|&member| member != player);
    check_wiped(world, f.arena, f.team);
}

// --- the managers ------------------------------------------------------------

/// `getHtmlPath` of both NPC classes.
pub(crate) fn page(npc_id: i32, value: i32) -> String {
    match value {
        0 => format!("undergroundColiseum/{npc_id}.htm"),
        n => format!("undergroundColiseum/{npc_id}-{n}.htm"),
    }
}

/// `UCHelper.onBypassFeedback`. `false`: not one of its commands.
pub(crate) fn helper_bypass(world: &mut World, player: i32, command: &str) -> bool {
    let Some(arg) = command.strip_prefix("coliseum") else {
        return false;
    };
    if let Some(places) = arg
        .trim()
        .parse::<usize>()
        .ok()
        .and_then(|n| HELPER_PLACES.get(n))
    {
        let (x, y, z) = places[world.roll(2) as usize];
        death::teleport_player_scattered(world, player, x, y, z);
    }
    true
}

/// `UCManager.onBypassFeedback`. `false`: not one of its commands.
pub(crate) fn manager_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) -> bool {
    let (verb, arg) = command.split_once(' ').unwrap_or((command, ""));
    let show = |world: &World, page: &str, values: &[(&str, &str)]| {
        send_page(
            world,
            client_id,
            npc_oid,
            &format!("undergroundColiseum/{page}.htm"),
            values,
        );
    };
    let id: i32 = arg.trim().parse().unwrap_or(0);
    let index = world
        .data
        .arena_events
        .coliseum
        .iter()
        .position(|a| a.id == id)
        .filter(|&i| i < world.events.underground_coliseum.arenas.len());
    match verb.to_ascii_lowercase().as_str() {
        "register" => match register(world, player, index) {
            Answer::Page(page) => show(world, page, &[]),
            Answer::WrongMember(name) => show(world, "wrongLevel", &[("%name%", &name)]),
            Answer::Message(message) => {
                helpers::send_sm_bare_to_player(world, player, message);
            }
            Answer::NoArena => {
                helpers::send_message(world, client_id, "This arena is temporarly unavailable.");
            }
        },
        "cancel" => {
            let Some(party) =
                party_of(world, player).filter(|id| world.parties[id].is_leader(player))
            else {
                return true;
            };
            for a in &mut world.events.underground_coliseum.arenas {
                let before = a.waiting.len();
                a.waiting.retain(|e| e.party != party);
                if a.waiting.len() != before {
                    show(world, "registrantionCanceled", &[]);
                    break;
                }
            }
        }
        "bestteam" => match world.events.underground_coliseum.best_teams.get(&id) {
            Some((leader, wins)) => show(
                world,
                "bestTeam",
                &[("%name%", leader), ("%best%", &wins.to_string())],
            ),
            None => show(world, "view-most-wins", &[]),
        },
        "listteams" => {
            let Some(i) = index else {
                helpers::send_message(world, client_id, "This arena is temporarly unavailable.");
                return true;
            };
            let mut list = String::new();
            for n in 0..MAX_WAITING {
                let team: String = arena(world, i)
                    .waiting
                    .get(n)
                    .map(|e| party_members(world, e.party))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|m| helpers::player_name_or_empty(world, m) + ";")
                    .collect();
                list += &if team.is_empty() {
                    format!("{}. (Participating Team: Team)<br>", n + 1)
                } else {
                    format!(
                        "{}. (Participating Team: <font color=00ffff>{team}</font>)<br>",
                        n + 1
                    )
                };
            }
            show(world, "view-participating-teams", &[("%list%", &list)]);
        }
        _ => return false,
    }
    true
}

enum Answer {
    Page(&'static str),
    /// `wrongLevel.htm`, with the member it is about.
    WrongMember(String),
    Message(i16),
    NoArena,
}

fn register(world: &mut World, player: i32, index: Option<usize>) -> Answer {
    let Some(party) = party_of(world, player) else {
        return Answer::Page("noTeam");
    };
    let members = party_members(world, party);
    if members
        .iter()
        .any(|&m| arena::is_engaged_elsewhere(world, m))
    {
        return Answer::Message(sm_ids::YOU_CANNOT_BE_SIMULTANEOUSLY_REGISTERED_FOR_PVP_MATCHES_SUCH_AS_THE_OLYMPIAD_UNDERGROUND_COLISEUM_AERIAL_CLEFT_KRATEI_S_CUBE_AND_HANDY_S_BLOCK_CHECKERS);
    }
    if members.iter().any(|&m| has_cursed_weapon(world, m)) {
        return Answer::Message(sm_ids::YOU_CANNOT_REGISTER_WHILE_IN_POSSESSION_OF_A_CURSED_WEAPON);
    }
    if !world.events.underground_coliseum.open {
        return Answer::Page("notStarted");
    }
    if !world.parties[&party].is_leader(player) {
        return Answer::Page("notPartyLeader");
    }
    if party_is_in(world, party) {
        return Answer::Page("alreadyRegistered");
    }
    let Some(i) = index else {
        return Answer::NoArena;
    };
    if let Some(&member) = members.iter().find(|&&m| !fits(world, i, m)) {
        return Answer::WrongMember(helpers::player_name_or_empty(world, member));
    }
    if members.len() < world.cfg.underground_coliseum.party_size {
        return Answer::Page("notEnoughMembers");
    }
    if arena(world, i).waiting.len() >= MAX_WAITING {
        return Answer::Page("arenaFull");
    }
    let since = commons::util::now_millis();
    let a = arena_mut(world, i);
    a.waiting.push(ColiseumEntry { party, since });
    if a.waiting.len() >= 2 && !a.busy {
        schedule_next(world, i, 0);
    }
    Answer::Page("registered")
}
