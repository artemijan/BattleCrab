//! The match runtime, after Java's four classes:
//!
//! - `OlympiadGameManager`: the 30 s sweep that fills idle stadiums from the
//!   non-classed queue, and clears the queue once the window has closed and
//!   every stadium is idle.
//! - `OlympiadStadium`: 80 stadiums over the four `OlympiadStadiumZone`s
//!   (stadium `i` takes zone `i % 4`), each a permanent instance of its zone's
//!   template with the template's two doors and two buffer NPCs.
//! - `OlympiadGameTask`: the per-stadium state machine, run every second and
//!   paced by `getDelay` over the countdown arrays.
//! - `OlympiadGameNormal` / `AbstractOlympiadGame`: the 1v1 game itself —
//!   defaulting, the port in, the removals, the battle, `validateWinner` and
//!   the port back.
//!
//! Kept from Java:
//! - A defaulted player keeps the game id the game's creation gave them
//!   (`playerStatusBack` skips them).
//! - A single default sends no result packet: Java builds both and reads the
//!   empty list of the side that did not default, which throws.
//! - A crash (a participant offline or disconnected) also notifies
//!   `ON_OLYMPIAD_MATCH_RESULT` once per participant with no winner, after the
//!   winner's notification.
//! - A tie in a normal result costs each side `min(points / divider, max)`
//!   and counts neither a draw nor a mission.
//! - The result packet shows every row with the recipient's own points.
//! - `updateZoneStatusForCharactersInside` stops at the first observer.
//!
//! Differences:
//! - Java builds the stadiums when the manager is first touched; here, on the
//!   first sweep (`ensure_stadiums`).
//! - A participant's stale `Player` object: Java can still hold one after a
//!   logout, and a packet sent to it goes nowhere. Here a participant who is
//!   not in the world is simply skipped.
//! - `blockedInOlympiad` skills are not parsed, so `removals` and
//!   `cleanEffects` strip only by `stayAfterDeath`.
//! - `stopCubicsByOthers`: the port does not record who gave a cubic, so no
//!   cubic is taken.

use super::GAME_MANAGER_PERIOD_MS;
use super::fire_at;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::pos_of;
use crate::model::Player;
use crate::model::components::player::OlympiadFighter;
use crate::model::olympiad::{
    BufferSpawn, GameState, NobleStats, OlympiadGame, OlympiadStadium, Participant,
};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `OlympiadGameManager.STADIUM_COUNT`.
pub(crate) const STADIUM_COUNT: usize = 80;

const TELEPORT_TO_ARENA_TIMES: &[i32] = &[120, 60, 30, 15, 10, 5, 4, 3, 2, 1, 0];
const BATTLE_START_TIME_FIRST: &[i32] = &[60, 55, 50, 40, 30, 20, 10, 0];
const BATTLE_START_TIME_SECOND: &[i32] = &[10, 5, 4, 3, 2, 1, 0];
const BATTLE_END_TIME_SECOND: &[i32] = &[120, 60, 30, 10, 5];
const TELEPORT_TO_TOWN_TIMES: &[i32] = &[40, 30, 20, 10, 5, 4, 3, 2, 1, 0];

/// `removals`: skills whose reuse is at most this are made ready again.
const REMOVALS_REUSE_LIMIT_MS: i32 = 900_000;
/// The manager's `_delay` threshold (ten sweeps, five minutes).
const DELAY_NOTICE_SWEEPS: i32 = 10;

/// Java `Player.isInOlympiadMode()`: ported into a stadium and not yet
/// returned.
pub(crate) fn in_match(world: &World, object_id: i32) -> bool {
    fighter(world, object_id).is_some_and(|f| f.in_mode)
}

/// `isInOlympiadMode() && (getOlympiadGameId() == target.getOlympiadGameId())`.
pub(crate) fn same_match(world: &World, a: i32, b: i32) -> bool {
    match (fighter(world, a), fighter(world, b)) {
        (Some(fa), Some(fb)) => fa.in_mode && fb.in_mode && fa.game_id == fb.game_id,
        _ => false,
    }
}

fn fighter(world: &World, object_id: i32) -> Option<OlympiadFighter> {
    world
        .objects
        .get_component::<OlympiadFighter>(&object_id)
        .copied()
}

/// `getOlympiadGameId()`, `-1` for a player no game has named.
fn game_id_of(world: &World, object_id: i32) -> i32 {
    fighter(world, object_id).map_or(-1, |f| f.game_id)
}

fn update_fighter(world: &mut World, object_id: i32, f: impl FnOnce(&mut OlympiadFighter)) {
    if let Some(c) = world
        .objects
        .get_component_mut::<OlympiadFighter>(&object_id)
    {
        f(c);
    }
}

pub(super) fn is_online(world: &World, object_id: i32) -> bool {
    world.objects.get_component::<Player>(&object_id).is_some()
}

// --- OlympiadStadium ---

/// The `OlympiadGameManager` constructor: one stadium per slot over the
/// stadium zones, each with a fresh instance of its zone's template whose
/// buffers are deleted at once (their spawns are kept to respawn later).
pub(crate) fn ensure_stadiums(world: &mut World) {
    if !world.olympiad.stadiums.is_empty() {
        return;
    }
    let zones = world.data.zone_data.olympiad_stadiums().to_vec();
    if zones.is_empty() {
        tracing::warn!("Olympiad: no olympiad stadium zones defined.");
        return;
    }
    for i in 0..STADIUM_COUNT {
        let zone = i % zones.len();
        let template_id = zones[zone].instance_template_id;
        let instance_id = instances::create_from_template(world, template_id, 0)
            .unwrap_or_else(|| world.instances.create(template_id));
        let template = world.data.instance_templates.get(template_id).cloned();
        let doors = template
            .as_ref()
            .map(|t| t.doors.iter().map(|d| d.id).collect())
            .unwrap_or_default();
        let buffers = template
            .as_ref()
            .map(|t| {
                t.groups
                    .iter()
                    .filter(|g| g.spawn_by_default)
                    .flat_map(|g| g.npcs.iter())
                    .flat_map(|n| {
                        std::iter::repeat_n(
                            BufferSpawn {
                                npc_id: n.npc_id,
                                x: n.x,
                                y: n.y,
                                z: n.z,
                                heading: n.heading,
                            },
                            n.count.max(0) as usize,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        instances::remove_npcs(world, instance_id);
        world.olympiad.stadiums.push(OlympiadStadium {
            zone,
            instance_id,
            doors,
            buffers,
            buffer_oids: Vec::new(),
            state: GameState::Idle,
            countdown: 0,
            need_announce: false,
            game: None,
        });
    }
    tracing::info!(
        "Olympiad System: Loaded {} stadiums.",
        world.olympiad.stadiums.len()
    );
}

fn stadium(world: &mut World, id: usize) -> &mut OlympiadStadium {
    &mut world.olympiad.stadiums[id]
}

fn set_doors(world: &mut World, id: usize, open: bool) {
    let (instance_id, doors) = {
        let s = &world.olympiad.stadiums[id];
        (s.instance_id, s.doors.clone())
    };
    for door in doors {
        instances::open_close_door(world, instance_id, door, open);
    }
}

/// `spawnBuffers`: `doSpawn(false)` on each kept spawn.
fn spawn_buffers(world: &mut World, id: usize) {
    let (instance_id, buffers) = {
        let s = &world.olympiad.stadiums[id];
        (s.instance_id, s.buffers.clone())
    };
    for b in buffers {
        if let Some(oid) =
            instances::spawn_npc(world, instance_id, b.npc_id, b.x, b.y, b.z, b.heading)
        {
            stadium(world, id).buffer_oids.push(oid);
        }
    }
}

/// `deleteBuffers`.
fn delete_buffers(world: &mut World, id: usize) {
    let oids = std::mem::take(&mut stadium(world, id).buffer_oids);
    let instance_id = world.olympiad.stadiums[id].instance_id;
    if let Some(inst) = world.instances.get_mut(instance_id) {
        inst.npcs.retain(|n| !oids.contains(n));
    }
    for oid in oids {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
}

/// `OlympiadStadium.broadcastPacket`: every player in the instance.
fn broadcast_stadium(world: &World, id: usize, packet: &[u8]) {
    instances::broadcast_to_instance(world, world.olympiad.stadiums[id].instance_id, packet);
}

fn instance_members(world: &World, id: usize) -> Vec<i32> {
    world
        .instances
        .get(world.olympiad.stadiums[id].instance_id)
        .map(|i| i.members.keys().copied().collect())
        .unwrap_or_default()
}

/// `updateZoneStatusForCharactersInside`: during the battle everyone inside
/// is put in a PvP zone and told so; otherwise the zone is dropped and the
/// match-end packet follows. The first observer met ends the sweep (Java
/// `return`).
fn update_zone_status_for_characters_inside(world: &mut World, id: usize) {
    let battle_started = world.olympiad.stadiums[id].is_battle_started();
    for member in instance_members(world, id) {
        if super::is_observing(world, member) {
            return;
        }
        if let Some(z) = world
            .objects
            .get_component_mut::<crate::model::components::space::ZoneFlags>(&member)
        {
            // `setInsideZone(PVP, …)`: a counter, as Java's `_zones` slot.
            if battle_started {
                z.olympiad_pvp = z.olympiad_pvp.saturating_add(1);
            } else {
                z.olympiad_pvp = z.olympiad_pvp.saturating_sub(1);
            }
        }
        if battle_started {
            send_sm_to_player(world, member, sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE, &[]);
        } else {
            send_sm_to_player(world, member, sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE, &[]);
            send_to_player(world, member, sp::ex_olympiad_match_end());
        }
    }
}

// --- OlympiadStadiumZone ---

/// The task a stadium zone's settings hold. `registerTask` runs for every
/// stadium in order, so each zone keeps the last of its stadiums (Java's
/// settings are per zone, not per instance).
fn zone_task(world: &World, zone_id: i32) -> Option<usize> {
    let k = world
        .data
        .zone_data
        .olympiad_stadiums()
        .iter()
        .position(|z| z.zone_id == zone_id)?;
    world.olympiad.stadiums.iter().rposition(|s| s.zone == k)
}

/// `Player.inObserverMode()`: watching a stadium or any other spot.
fn in_observer_mode(world: &World, oid: i32) -> bool {
    super::is_observing(world, oid)
        || world
            .objects
            .has_component::<crate::model::components::player::Observing>(&oid)
}

fn zone_task_battle_started(world: &World, zone_id: i32) -> Option<usize> {
    zone_task(world, zone_id).filter(|&id| world.olympiad.stadiums[id].is_battle_started())
}

/// `OlympiadStadiumZone.onEnter` for a player: PvP on; while the zone's task
/// is in battle, the combat-zone notice and both fighters' rows
/// (`sendOlympiadInfo`); anyone not fighting, observing or a GM is kicked to
/// town with their servitors unsummoned, the rest lose their pet.
pub(crate) fn on_stadium_zone_enter(world: &mut World, object_id: i32, zone_id: i32) {
    if let Some(z) = world
        .objects
        .get_component_mut::<crate::model::components::space::ZoneFlags>(&object_id)
    {
        z.olympiad_pvp = z.olympiad_pvp.saturating_add(1);
    }
    if let Some(id) = zone_task_battle_started(world, zone_id) {
        send_sm_to_player(
            world,
            object_id,
            sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE,
            &[],
        );
        if let Some(g) = world.olympiad.stadiums[id].game.clone() {
            for p in [&g.one, &g.two] {
                send_to_player(world, object_id, user_info(world, p));
            }
        }
    }
    // "Only participants, observers and GMs allowed."
    if !crate::game_loop::helpers::is_gm(world, object_id)
        && !in_match(world, object_id)
        && !in_observer_mode(world, object_id)
    {
        // `KickPlayer`: the servitors go, then the player is sent to town.
        for s in crate::game_loop::servitor::extra_servitors(world, object_id) {
            crate::game_loop::servitor::unsummon_extra_servitor(world, object_id, s);
        }
        if crate::game_loop::servitor::servitor_of(world, object_id).is_some() {
            crate::game_loop::servitor::unsummon_servitor(world, object_id);
        }
        crate::game_loop::combat::death::teleport_to_town(world, object_id);
    } else if crate::game_loop::servitor::pet::pet_of(world, object_id).is_some()
        && crate::game_loop::servitor::servitor_of(world, object_id).is_none()
    {
        // "Check for pet."
        crate::game_loop::servitor::unsummon_servitor(world, object_id);
    }
}

/// `OlympiadStadiumZone.onExit` for a player: PvP off; while the zone's task
/// is in battle, the left-combat-zone notice and `ExOlympiadMatchEnd`.
pub(crate) fn on_stadium_zone_exit(world: &mut World, object_id: i32, zone_id: i32) {
    if let Some(z) = world
        .objects
        .get_component_mut::<crate::model::components::space::ZoneFlags>(&object_id)
    {
        z.olympiad_pvp = z.olympiad_pvp.saturating_sub(1);
    }
    if zone_task_battle_started(world, zone_id).is_some() {
        send_sm_to_player(world, object_id, sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE, &[]);
        send_to_player(world, object_id, sp::ex_olympiad_match_end());
    }
}

// --- OlympiadGameManager ---

/// `OlympiadAnnouncer.ANNOUNCE_PERIOD`: Java's fixed rate, 500 ms.
const ANNOUNCER_PERIOD_MS: i64 = 500;
/// The Olympiad Manager NPC that shouts the announcement.
const OLY_MANAGER: i32 = 31688;
/// `NpcStringId.THE_DUELS_BETWEEN_PLAYERS_OF_ANY_CLASS_WILL_START_SHORTLY_IN_ARENA_S1`.
const DUELS_START_SHORTLY_IN_ARENA_S1: i32 = 1_300_166;
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;

/// `OlympiadAnnouncer.run`: from where the last sweep stopped, the first
/// stadium whose task wants announcing (`needAnnounce` clears it) has every
/// Olympiad Manager shout "arena N" (1-based). Only non-classed games exist
/// here, so the classed line is never used.
pub(crate) fn handle_announcer(world: &mut World) {
    world.scheduler.schedule(
        fire_at(world, ANNOUNCER_PERIOD_MS),
        ScheduledTask::OlympiadAnnouncer,
    );
    let n = world.olympiad.stadiums.len();
    for _ in 0..n {
        if world.olympiad.announcer_stadium >= n {
            world.olympiad.announcer_stadium = 0;
        }
        let i = world.olympiad.announcer_stadium;
        let s = &mut world.olympiad.stadiums[i];
        if s.game.is_some() && std::mem::take(&mut s.need_announce) {
            let arena = (i + 1).to_string();
            let mut managers = Vec::new();
            world
                .objects
                .for_each_mut::<(&crate::model::npc::Npc,)>(|(npc,)| {
                    if npc.npc_id == OLY_MANAGER {
                        managers.push(npc.object_id);
                    }
                });
            for m in managers {
                let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, m) else {
                    continue;
                };
                let packet = sp::npc_say_param_typed(
                    m,
                    npc_id,
                    NPC_SHOUT,
                    DUELS_START_SHORTLY_IN_ARENA_S1,
                    &arena,
                );
                crate::game_loop::net::broadcast::broadcast_from(world, m, &packet);
            }
            // Java `break`s before the loop's `_currentStadium++`.
            return;
        }
        world.olympiad.announcer_stadium += 1;
    }
}

/// `OlympiadStadium.updateZoneInfoForObservers` ("temp hack for remove old
/// info from client about previous match"): each observer in the instance is
/// re-entered at a random spectator spawn and sent both fighters' rows. The
/// first member who is not an observer ends the sweep (Java `return`), so with
/// the fighters already ported in it depends on the instance's player order.
fn update_zone_info_for_observers(world: &mut World, id: usize) {
    let zone = world.olympiad.stadiums[id].zone;
    for member in instance_members(world, id) {
        if !in_observer_mode(world, member) {
            return;
        }
        let spawns = &world.data.zone_data.olympiad_stadiums()[zone].spectator_spawns;
        if spawns.is_empty() {
            tracing::warn!("OlympiadStadium: Zone: {zone} doesn't have specatator spawns defined!");
            return;
        }
        let loc = spawns[world.roll(spawns.len() as i32) as usize];
        super::observer::enter_olympiad_observer_mode(world, member, loc, id as i32);
        if let Some(g) = world.olympiad.stadiums[id].game.clone() {
            for p in [&g.one, &g.two] {
                send_to_player(world, member, user_info(world, p));
            }
        }
    }
}

/// `OlympiadGameManager.run`, every 30 s from the window's opening until
/// `endCompetition` cancels it.
pub(crate) fn handle_game_manager(world: &mut World) {
    world.scheduler.schedule(
        fire_at(world, GAME_MANAGER_PERIOD_MS),
        ScheduledTask::OlympiadGameManager,
    );
    if world.olympiad.period != 0 {
        return; // `isOlympiadEnd`
    }
    ensure_stadiums(world);
    if world.olympiad.in_comp_period {
        // The classed queue is never filled on this dist (registration only
        // takes the non-classed one), so `hasEnoughRegisteredClassed` is null.
        let mut ready_non_classed =
            world.olympiad.non_class_registers.len() >= world.cfg.olympiad.nonclassed_participants;
        if ready_non_classed {
            world.olympiad.delay = 0;
            for i in 0..world.olympiad.stadiums.len() {
                if !world.olympiad.stadiums[i].is_running() && ready_non_classed {
                    match create_list_of_participants(world) {
                        Some((one, two)) => {
                            attach_game(world, i, one, two);
                            continue;
                        }
                        None => ready_non_classed = false,
                    }
                }
                if !ready_non_classed {
                    break;
                }
            }
        } else {
            world.olympiad.delay += 1;
            if world.olympiad.delay >= DELAY_NOTICE_SWEEPS {
                let ids: Vec<i32> = world
                    .olympiad
                    .non_class_registers
                    .iter()
                    .chain(world.olympiad.class_registers.values().flatten())
                    .copied()
                    .collect();
                for id in ids {
                    send_sm_to_player(
                        world,
                        id,
                        sm_ids::THE_GAMES_MAY_BE_DELAYED_DUE_TO_AN_INSUFFICIENT_NUMBER_OF_PLAYERS_WAITING,
                        &[],
                    );
                }
                world.olympiad.delay = 0;
            }
        }
    } else if all_tasks_finished(world) {
        world.olympiad.non_class_registers.clear();
        world.olympiad.class_registers.clear();
        world.olympiad.battle_started = false;
    }
}

/// `isAllTasksFinished`.
pub(crate) fn all_tasks_finished(world: &World) -> bool {
    world.olympiad.stadiums.iter().all(|s| !s.is_running())
}

/// `OlympiadGameNormal.createListOfParticipants`: while two or more wait,
/// draw one at random (an offline one is dropped), then a second (an offline
/// one is dropped and the first goes back).
fn create_list_of_participants(world: &mut World) -> Option<(i32, i32)> {
    while world.olympiad.non_class_registers.len() > 1 {
        let one = take_random_registrant(world);
        if !is_online(world, one) {
            continue;
        }
        let two = take_random_registrant(world);
        if !is_online(world, two) {
            world.olympiad.non_class_registers.insert(one);
            continue;
        }
        return Some((one, two));
    }
    None
}

fn take_random_registrant(world: &mut World) -> i32 {
    let len = world.olympiad.non_class_registers.len() as i32;
    let idx = world.roll(len) as usize;
    let oid = world
        .olympiad
        .non_class_registers
        .iter()
        .nth(idx)
        .copied()
        .unwrap_or_default();
    world.olympiad.non_class_registers.remove(&oid);
    oid
}

/// `new Participant(player, side)`.
fn participant(world: &World, object_id: i32, side: i32) -> Participant {
    let p = world.objects.get_component::<Player>(&object_id);
    let clan_id = p.map_or(0, |p| p.clan_id);
    Participant {
        object_id,
        name: p.map(|p| p.name.clone()).unwrap_or_default(),
        side,
        base_class: p.map_or(0, |p| p.base_class_id),
        clan_name: crate::game_loop::clans::clan_name_or_empty(world, clan_id),
        clan_id,
        level: p.map_or(0, |p| p.level),
        disconnected: false,
        defaulted: false,
    }
}

/// The `OlympiadGameNormal` constructor (which names both players' game id)
/// and `OlympiadGameTask.attachGame` (which starts the task at once).
pub(crate) fn attach_game(world: &mut World, id: usize, one: i32, two: i32) {
    let game = OlympiadGame {
        stadium_id: id,
        one: participant(world, one, 1),
        two: participant(world, two, 2),
        damage_one: 0,
        damage_two: 0,
        start_time_ms: 0,
    };
    for oid in [one, two] {
        match world.objects.get_component_mut::<OlympiadFighter>(&oid) {
            Some(f) => f.game_id = id as i32,
            None => {
                world
                    .objects
                    .add_components(&oid, OlympiadFighter::named(id as i32));
            }
        }
    }
    let s = stadium(world, id);
    s.game = Some(game);
    s.state = GameState::Begin;
    s.need_announce = false;
    world.scheduler.schedule(
        fire_at(world, 0),
        ScheduledTask::OlympiadGameTask { stadium: id },
    );
}

// --- OlympiadGameTask ---

/// `OlympiadGameTask.run`: one step of the stadium's state machine, then the
/// next run `delay` seconds on (1 by default).
pub(crate) fn handle_game_task(world: &mut World, id: usize) {
    let Some(state) = world.olympiad.stadiums.get(id).map(|s| s.state) else {
        return;
    };
    if world.olympiad.stadiums[id].game.is_none() {
        return;
    }
    let mut delay = 1;
    match state {
        GameState::Begin => {
            let wait = world.cfg.olympiad.wait_time_secs as i32;
            let s = stadium(world, id);
            s.state = GameState::TeleportToArena;
            s.countdown = wait;
        }
        GameState::TeleportToArena => {
            let cd = world.olympiad.stadiums[id].countdown;
            if cd > 0 {
                broadcast_game(
                    world,
                    id,
                    &sp::system_message_with(
                        sm_ids::YOU_WILL_BE_TAKEN_TO_THE_OLYMPIC_STADIUM_IN_S1_SEC,
                        &[SmParam::Int(cd)],
                    ),
                );
            }
            if cd == 1 {
                untransform_players(world, id);
            }
            delay = get_delay(world, id, TELEPORT_TO_ARENA_TIMES);
            if world.olympiad.stadiums[id].countdown <= 0 {
                stadium(world, id).state = GameState::GameStarted;
            }
        }
        GameState::GameStarted => {
            if start_game(world, id) {
                let s = stadium(world, id);
                s.state = GameState::BattleCountdownFirst;
                s.countdown = BATTLE_START_TIME_FIRST[0];
                update_zone_info_for_observers(world, id);
                delay = 5;
            } else {
                stadium(world, id).state = GameState::GameStopped;
            }
        }
        GameState::BattleCountdownFirst => {
            let cd = world.olympiad.stadiums[id].countdown;
            if cd > 0 {
                if cd == 55 {
                    heal_players(world, id);
                } else {
                    broadcast_stadium(
                        world,
                        id,
                        &sp::system_message_with(
                            sm_ids::THE_MATCH_BEGINS_IN_S1_SEC,
                            &[SmParam::Int(cd)],
                        ),
                    );
                }
            }
            delay = get_delay(world, id, BATTLE_START_TIME_FIRST);
            if world.olympiad.stadiums[id].countdown <= 0 {
                set_players_invul(world, id, true);
                reset_damage(world, id);
                set_doors(world, id, true);
                let s = stadium(world, id);
                s.state = GameState::BattleCountdownSecond;
                s.countdown = BATTLE_START_TIME_SECOND[0];
                delay = get_delay(world, id, BATTLE_START_TIME_SECOND);
            }
        }
        GameState::BattleCountdownSecond => {
            let cd = world.olympiad.stadiums[id].countdown;
            if cd > 0 {
                broadcast_stadium(
                    world,
                    id,
                    &sp::system_message_with(
                        sm_ids::THE_MATCH_BEGINS_IN_S1_SEC,
                        &[SmParam::Int(cd)],
                    ),
                );
            }
            delay = get_delay(world, id, BATTLE_START_TIME_SECOND);
            if world.olympiad.stadiums[id].countdown <= 0 {
                stadium(world, id).state = GameState::BattleStarted;
                set_players_invul(world, id, false);
                broadcast_stadium(
                    world,
                    id,
                    &sp::system_message_with(sm_ids::HIDDEN_MSG_START_OLYMPIAD, &[]),
                );
            }
        }
        GameState::BattleStarted => {
            let s = stadium(world, id);
            s.countdown = 0;
            // Set first: the zone update reads it.
            s.state = GameState::BattleInProgress;
            if !start_battle(world, id) {
                stadium(world, id).state = GameState::GameStopped;
            }
        }
        GameState::BattleInProgress => {
            let battle_ms = world.cfg.olympiad.battle_ms;
            let cd = {
                let s = stadium(world, id);
                s.countdown += 1000;
                s.countdown
            };
            let remaining = ((battle_ms - i64::from(cd)) / 1000) as i32;
            if BATTLE_END_TIME_SECOND.contains(&remaining) {
                broadcast_stadium(
                    world,
                    id,
                    &sp::system_message_with(
                        sm_ids::THE_GAME_ENDS_IN_S1_SEC,
                        &[SmParam::Int(remaining)],
                    ),
                );
            }
            if have_winner(world, id) || i64::from(cd) > battle_ms {
                stadium(world, id).state = GameState::GameStopped;
            }
        }
        GameState::GameStopped => {
            let s = stadium(world, id);
            s.state = GameState::TeleportToTown;
            s.countdown = TELEPORT_TO_TOWN_TIMES[0];
            stop_game(world, id);
            delay = get_delay(world, id, TELEPORT_TO_TOWN_TIMES);
        }
        GameState::TeleportToTown => {
            let cd = world.olympiad.stadiums[id].countdown;
            if cd > 0 {
                broadcast_game(
                    world,
                    id,
                    &sp::system_message_with(
                        sm_ids::YOU_WILL_BE_MOVED_BACK_TO_TOWN_IN_S1_SECOND_S,
                        &[SmParam::Int(cd)],
                    ),
                );
            }
            delay = get_delay(world, id, TELEPORT_TO_TOWN_TIMES);
            if world.olympiad.stadiums[id].countdown <= 0 {
                stadium(world, id).state = GameState::Cleanup;
            }
        }
        GameState::Cleanup => {
            cleanup_game(world, id);
            let s = stadium(world, id);
            s.state = GameState::Idle;
            s.game = None;
            return;
        }
        GameState::Idle => return,
    }
    world.scheduler.schedule(
        fire_at(world, i64::from(delay) * 1000),
        ScheduledTask::OlympiadGameTask { stadium: id },
    );
}

/// `getDelay`: the first checkpoint below the countdown (the last one never
/// counts) becomes the countdown, and the gap is the delay; with none left
/// the countdown is spent (`-1`) and the delay is one second.
fn get_delay(world: &mut World, id: usize, times: &[i32]) -> i32 {
    let s = stadium(world, id);
    for &time in &times[..times.len() - 1] {
        if time >= s.countdown {
            continue;
        }
        let delay = s.countdown - time;
        s.countdown = time;
        return delay;
    }
    s.countdown = -1;
    1
}

/// `startGame`: no default, doors shut, buffers up, both ported in, the
/// removals, and the manager told a battle has started.
fn start_game(world: &mut World, id: usize) -> bool {
    if check_defaulted(world, id) {
        return false;
    }
    set_doors(world, id, false);
    spawn_buffers(world, id);
    if !port_players_to_arena(world, id) {
        return false;
    }
    for oid in participant_ids(world, id) {
        removals(world, oid);
    }
    stadium(world, id).need_announce = true;
    world.olympiad.battle_started = true;
    true
}

/// `startBattle`: buffers gone, and if both are still here the battle
/// begins: the HUD rows to the instance, "fight!", and the PvP zone.
fn start_battle(world: &mut World, id: usize) -> bool {
    delete_buffers(world, id);
    if check_battle_status(world, id) && make_competition_start(world, id) {
        broadcast_olympiad_info(world, id);
        broadcast_stadium(
            world,
            id,
            &sp::system_message_with(sm_ids::THE_MATCH_HAS_BEGUN_FIGHT, &[]),
        );
        update_zone_status_for_characters_inside(world, id);
        return true;
    }
    false
}

/// `stopGame`: the result, the clean-up of effects, invulnerability until
/// the port back, and the zone update.
fn stop_game(world: &mut World, id: usize) {
    validate_winner(world, id);
    clean_effects(world, id);
    set_players_invul(world, id, true);
    update_zone_status_for_characters_inside(world, id);
}

/// `cleanupGame`.
fn cleanup_game(world: &mut World, id: usize) {
    set_players_invul(world, id, false);
    players_status_back(world, id);
    port_players_back(world, id);
    set_doors(world, id, false);
}

// --- OlympiadGameNormal ---

fn game(world: &World, id: usize) -> &OlympiadGame {
    world.olympiad.stadiums[id]
        .game
        .as_ref()
        .expect("a running stadium has a game")
}

fn game_mut(world: &mut World, id: usize) -> &mut OlympiadGame {
    stadium(world, id)
        .game
        .as_mut()
        .expect("a running stadium has a game")
}

fn participant_ids(world: &World, id: usize) -> [i32; 2] {
    let g = game(world, id);
    [g.one.object_id, g.two.object_id]
}

/// The participants still in the world (`getPlayer() != null` after an
/// `updatePlayer`).
fn online_participants(world: &World, id: usize) -> Vec<i32> {
    participant_ids(world, id)
        .into_iter()
        .filter(|&oid| is_online(world, oid))
        .collect()
}

/// `OlympiadGameNormal.broadcastPacket`: to both participants.
fn broadcast_game(world: &World, id: usize, packet: &[u8]) {
    for oid in online_participants(world, id) {
        send_to_player(world, oid, packet.to_vec());
    }
}

/// The participants `cleanEffects` and `playersStatusBack` act on: present,
/// neither defaulted nor disconnected, and still named by this game.
fn settled_participants(world: &World, id: usize) -> Vec<i32> {
    let g = game(world, id);
    [&g.one, &g.two]
        .into_iter()
        .filter(|p| {
            is_online(world, p.object_id)
                && !p.defaulted
                && !p.disconnected
                && game_id_of(world, p.object_id) == id as i32
        })
        .map(|p| p.object_id)
        .collect()
}

fn untransform_players(world: &mut World, id: usize) {
    for oid in online_participants(world, id) {
        if is_transformed(world, oid) {
            crate::game_loop::admin::transforms::stop_transformation(world, oid);
        }
    }
}

/// `isTransformed()`.
fn is_transformed(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.transform_id != 0)
}

fn heal_players(world: &mut World, id: usize) {
    for oid in online_participants(world, id) {
        crate::game_loop::admin::vitals::heal_creature(world, oid);
    }
}

fn set_players_invul(world: &mut World, id: usize, value: bool) {
    for oid in online_participants(world, id) {
        crate::game_loop::events::arena::set_invul(world, oid, value);
    }
}

fn reset_damage(world: &mut World, id: usize) {
    let g = game_mut(world, id);
    g.damage_one = 0;
    g.damage_two = 0;
}

/// `checkDefaulted`: each side in turn; a defaulted side's reason goes to
/// the other.
fn check_defaulted(world: &mut World, id: usize) -> bool {
    let [one, two] = participant_ids(world, id);
    if let Some(reason) = defaulted_reason(world, one) {
        game_mut(world, id).one.defaulted = true;
        send_sm_to_player(world, two, reason, &[]);
    }
    if let Some(reason) = defaulted_reason(world, two) {
        game_mut(world, id).two.defaulted = true;
        send_sm_to_player(world, one, reason, &[]);
    }
    let g = game(world, id);
    g.one.defaulted || g.two.defaulted
}

/// `AbstractOlympiadGame.checkDefaulted(player)`: the message for the
/// opponent, after telling the player why where Java does.
fn defaulted_reason(world: &World, oid: i32) -> Option<i16> {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return Some(sm_ids::YOUR_OPPONENT_MADE_HASTE_WITH_THEIR_TAIL_BETWEEN_THEIR_LEGS_THE_MATCH_HAS_BEEN_CANCELLED);
    };
    if client_for_player(world, oid).is_none() {
        return Some(sm_ids::YOUR_OPPONENT_MADE_HASTE_WITH_THEIR_TAIL_BETWEEN_THEIR_LEGS_THE_MATCH_HAS_BEEN_CANCELLED);
    }
    let unfit = sm_ids::YOUR_OPPONENT_DOES_NOT_MEET_THE_REQUIREMENTS_TO_DO_BATTLE_THE_MATCH_HAS_BEEN_CANCELLED;
    if super::is_observing(world, oid) {
        return Some(unfit);
    }
    let name = SmParam::PlayerName(p.name.clone());
    let own = if is_dead(world, oid) {
        Some((
            sm_ids::C1_IS_DEAD_AND_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD,
            vec![name],
        ))
    } else if p.class_id != p.base_class_id {
        Some((
            sm_ids::C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_YOU_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD_BECAUSE_YOU_HAVE_CHANGED_YOUR_CLASS_TO_SUBCLASS,
            vec![name],
        ))
    } else if p.cursed_weapon_equipped_id != 0 {
        Some((
            sm_ids::C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_THE_OWNER_OF_S2_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD,
            vec![name, SmParam::ItemName(p.cursed_weapon_equipped_id)],
        ))
    } else if !crate::game_loop::stats::weight::is_inventory_under_90(world, oid, true) {
        Some((
            sm_ids::C1_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD_AS_THEIR_INVENTORY_IS_FILLED_FOR_MORE_THAN_95,
            vec![name],
        ))
    } else {
        None
    };
    let (sm, params) = own?;
    send_sm_to_player(world, oid, sm, &params);
    Some(unfit)
}

/// `portPlayersToArena`: player one at the zone's first spawn, player two at
/// the middle one; both are attempted.
fn port_players_to_arena(world: &mut World, id: usize) -> bool {
    let (instance_id, spawns) = {
        let s = &world.olympiad.stadiums[id];
        let spawns = world.data.zone_data.olympiad_stadiums()[s.zone]
            .spawns
            .clone();
        (s.instance_id, spawns)
    };
    let (Some(&first), Some(&middle)) = (spawns.first(), spawns.get(spawns.len() / 2)) else {
        return false;
    };
    let [one, two] = participant_ids(world, id);
    let a = port_player_to_arena(world, one, first, id, instance_id, 1);
    let b = port_player_to_arena(world, two, middle, id, instance_id, 2);
    a && b
}

/// `portPlayerToArena`.
fn port_player_to_arena(
    world: &mut World,
    oid: i32,
    loc: (i32, i32, i32),
    id: usize,
    instance_id: i32,
    side: i32,
) -> bool {
    if !is_online(world, oid) {
        return false;
    }
    crate::game_loop::combat::pvp::update_pvp_flag(world, oid, 0);
    let last_loc = pos_of(world, oid);
    crate::game_loop::character::sit_stand::stand_up(world, oid);
    if let Some(cid) = client_for_player(world, oid) {
        crate::game_loop::combat::target::set_target(world, cid, oid, None);
    }
    update_fighter(world, oid, |f| {
        f.game_id = id as i32;
        f.in_mode = true;
        f.start = false;
        f.side = side;
        f.last_loc = last_loc;
    });
    instances::enter_at(world, oid, instance_id, Some(loc));
    send_to_player(world, oid, sp::ex_olympiad_mode(side as u8));
    true
}

/// `removals(player, true)`.
fn removals(world: &mut World, oid: i32) {
    use crate::game_loop::combat::death::player_death::stop_all_effects_except_those_that_last_through_death as strip;
    if !is_online(world, oid) {
        return;
    }
    strip(world, oid);
    if crate::game_loop::clans::clan_of(world, oid).is_some() {
        // `clan.removeSkillEffects` with the castle's and fort's residential
        // skills: all ride the member's `ClanSkills`.
        crate::game_loop::clans::clan_skills::remove_clan_skills_from_member(world, oid);
    }
    crate::game_loop::combat::attack::abort_attack(world, oid);
    crate::game_loop::skills::cast::abort_cast(world, oid);
    crate::game_loop::helpers::update_admin_flags(world, oid, |f| f.hidden = false);
    crate::game_loop::admin::vitals::heal_creature(world, oid);
    if let Some(pet) = crate::game_loop::servitor::pet::pet_of(world, oid)
        && crate::game_loop::servitor::servitor_of(world, oid).is_none()
    {
        let _ = pet;
        crate::game_loop::servitor::unsummon_servitor(world, oid);
    }
    for s in crate::game_loop::servitor::all_servitors(world, oid) {
        strip(world, s);
        crate::game_loop::combat::attack::abort_attack(world, s);
        crate::game_loop::skills::cast::abort_cast(world, s);
    }
    if let Some(party) = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&oid)
        .map(|r| r.0)
    {
        crate::game_loop::party::remove_party_member(
            world,
            party,
            oid,
            crate::game_loop::party::LeaveType::Expelled,
        );
    }
    let had_agathion = world
        .objects
        .get_component_mut::<Player>(&oid)
        .is_some_and(|p| std::mem::take(&mut p.agathion_id) > 0);
    if had_agathion {
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
    crate::game_loop::items::check_item_restriction(world, oid);
    enable_short_reuse_skills(world, oid);
    crate::game_loop::admin::skills::refresh_skill_list(world, oid);
    if let Some(reuses) = world
        .objects
        .get_component::<crate::model::components::skills::Reuses>(&oid)
    {
        send_to_player(world, oid, sp::skill_cool_time(reuses, world.tick));
    }
}

/// `for (Skill skill : player.getAllSkills()) if (skill.getReuseDelay() <=
/// 900000) player.enableSkill(skill)`: the lock and the reuse stamp go.
fn enable_short_reuse_skills(world: &mut World, oid: i32) {
    use crate::model::components::skills::{DisabledSkills, Reuses, SkillBook};
    let book: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&oid)
        .map(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect())
        .unwrap_or_default();
    let keys: Vec<i32> = book
        .into_iter()
        .filter_map(|(id, lvl)| world.data.skill_data.get(id, lvl))
        .filter(|s| s.reuse_delay <= REMOVALS_REUSE_LIMIT_MS)
        .map(|s| s.reuse_key())
        .collect();
    for key in keys {
        if let Some(d) = world.objects.get_component_mut::<DisabledSkills>(&oid) {
            d.0.remove(&key);
        }
        if let Some(r) = world.objects.get_component_mut::<Reuses>(&oid) {
            r.0.remove(&key);
        }
    }
}

/// `makeCompetitionStart`: the start time, then both players may fight.
fn make_competition_start(world: &mut World, id: usize) -> bool {
    game_mut(world, id).start_time_ms = world.now_millis();
    let [one, two] = participant_ids(world, id);
    if !is_online(world, one) || !is_online(world, two) {
        return false;
    }
    for oid in [one, two] {
        update_fighter(world, oid, |f| f.start = true);
        crate::game_loop::abnormal::schedule_visual_refresh(world, oid);
    }
    true
}

/// `checkBattleStatus`.
fn check_battle_status(world: &World, id: usize) -> bool {
    let g = game(world, id);
    [&g.one, &g.two]
        .into_iter()
        .all(|p| is_online(world, p.object_id) && !p.disconnected)
}

/// `haveWinner`: a side lost by dying, or by being named by another game.
fn have_winner(world: &World, id: usize) -> bool {
    if !check_battle_status(world, id) {
        return true;
    }
    participant_ids(world, id)
        .into_iter()
        .any(|oid| game_id_of(world, oid) != id as i32 || is_dead(world, oid))
}

/// `ExOlympiadUserInfo(Participant)`.
fn user_info(world: &World, p: &Participant) -> Vec<u8> {
    let oid = p.object_id;
    if let Some(packet) = player_user_info(world, oid) {
        packet
    } else {
        sp::ex_olympiad_user_info(&sp::OlympiadUserInfo {
            side: p.side,
            object_id: oid,
            name: &p.name,
            class_id: p.base_class,
            cur_hp: 0,
            max_hp: 100,
            cur_cp: 0,
            max_cp: 100,
        })
    }
}

/// `new ExOlympiadUserInfo(player)` for a player in the world.
fn player_user_info(world: &World, oid: i32) -> Option<Vec<u8>> {
    let pl = world.objects.get_component::<Player>(&oid)?;
    let v = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid);
    let cp = world
        .objects
        .get_component::<crate::model::components::stats::PlayerVitals>(&oid);
    Some(sp::ex_olympiad_user_info(&sp::OlympiadUserInfo {
        side: fighter(world, oid).map_or(-1, |f| f.side),
        object_id: oid,
        name: &pl.name,
        class_id: pl.class_id,
        cur_hp: v.map_or(0, |v| v.cur_hp as i32),
        max_hp: v.map_or(0, |v| v.max_hp),
        cur_cp: cp.map_or(0, |c| c.cur_cp as i32),
        max_cp: cp.map_or(0, |c| c.max_cp),
    }))
}

/// `Player.broadcastStatusUpdate`'s olympiad tail →
/// `OlympiadStadium.broadcastStatusUpdate`: a started fighter's vitals, while
/// the battle runs, to the stadium's observers and the other side.
pub(crate) fn broadcast_status_update(world: &World, object_id: i32) {
    let Some(f) = fighter(world, object_id) else {
        return;
    };
    if !(f.in_mode && f.start) {
        return;
    }
    let Ok(id) = usize::try_from(f.game_id) else {
        return;
    };
    if !world
        .olympiad
        .stadiums
        .get(id)
        .is_some_and(|s| s.is_battle_started())
    {
        return;
    }
    let Some(packet) = player_user_info(world, object_id) else {
        return;
    };
    for target in instance_members(world, id) {
        if super::is_observing(world, target)
            || fighter(world, target).map_or(-1, |t| t.side) != f.side
        {
            send_to_player(world, target, packet.clone());
        }
    }
}

/// The olympiad tail of `EffectList.updateEffectIcons`: a started fighter's
/// displayed buffs (`ExOlympiadSpelledInfo`), while the battle runs, to the
/// stadium's observers (`broadcastPacketToObservers`).
pub(crate) fn broadcast_spelled_info(
    world: &World,
    object_id: i32,
    buffs: &crate::model::components::skills::Buffs,
) {
    let Some(f) = fighter(world, object_id) else {
        return;
    };
    if !(f.in_mode && f.start) {
        return;
    }
    let Ok(id) = usize::try_from(f.game_id) else {
        return;
    };
    if !world
        .olympiad
        .stadiums
        .get(id)
        .is_some_and(|s| s.is_battle_started())
    {
        return;
    }
    let packet = sp::ex_olympiad_spelled_info(object_id, buffs, world.tick);
    for target in instance_members(world, id) {
        if in_observer_mode(world, target) {
            send_to_player(world, target, packet.clone());
        }
    }
}

/// `broadcastOlympiadInfo`: both rows to the stadium.
fn broadcast_olympiad_info(world: &World, id: usize) {
    let g = game(world, id);
    for p in [&g.one, &g.two] {
        broadcast_stadium(world, id, &user_info(world, p));
    }
}

/// `addDamage` (`OlympiadGameManager.notifyCompetitorDamage`): a side's hits
/// count only while the other side is neither invulnerable nor HP-blocked.
pub(crate) fn add_damage(world: &mut World, attacker: i32, damage: i32) {
    let id = game_id_of(world, attacker);
    let Ok(id) = usize::try_from(id) else {
        return;
    };
    let Some(Some(g)) = world.olympiad.stadiums.get(id).map(|s| s.game.as_ref()) else {
        return;
    };
    let (one, two) = (g.one.object_id, g.two.object_id);
    if !is_online(world, one) || !is_online(world, two) {
        return;
    }
    let shielded = |oid: i32| {
        crate::game_loop::combat::damage_message::is_invul(world, oid)
            || crate::game_loop::skills::abnormal::is_hp_blocked(world, oid)
    };
    if attacker == one {
        if !shielded(two) {
            game_mut(world, id).damage_one += damage;
        }
    } else if attacker == two && !shielded(one) {
        game_mut(world, id).damage_two += damage;
    }
}

/// `OlympiadManager.removeDisconnectedCompetitor`, from `Player.deleteMe`
/// for a registered noble or one a game names: a started game marks the side
/// disconnected (`handleDisconnect`), and the noble leaves the waiting list.
pub(crate) fn remove_disconnected_competitor(world: &mut World, object_id: i32) {
    let game_id = game_id_of(world, object_id);
    if !world.olympiad.is_registered(object_id) && game_id == -1 {
        return;
    }
    if let Ok(id) = usize::try_from(game_id)
        && let Some(s) = world.olympiad.stadiums.get_mut(id)
        && s.is_game_started()
        && let Some(g) = s.game.as_mut()
    {
        if g.one.object_id == object_id {
            g.one.disconnected = true;
        } else if g.two.object_id == object_id {
            g.two.disconnected = true;
        }
    }
    world.olympiad.remove_registration(object_id);
}

/// `isInOlympiadMode() && !isOlympiadStart()`: ported in, the battle not yet
/// begun — the state in which offensive actions are refused.
pub(crate) fn waiting_for_start(world: &World, object_id: i32) -> bool {
    fighter(world, object_id).is_some_and(|f| f.in_mode && !f.start)
}

/// The olympiad arm of `Player.isAutoAttackable` for a player `attacker` in
/// olympiad mode: the target must be in olympiad mode, started, and in the
/// same game.
pub(crate) fn auto_attackable_in_match(world: &World, attacker: i32, target: i32) -> bool {
    fighter(world, target)
        .is_some_and(|t| t.in_mode && t.start && t.game_id == game_id_of(world, attacker))
}

/// `PlayerStatus.reduceHp`'s olympiad branch, in place of `doDie`: a player
/// in olympiad mode brought to 0 HP is only marked dead (and pending revive,
/// which the port back answers with `doRevive`), and their summons idle.
/// Returns whether the death was taken this way.
pub(crate) fn olympiad_death(world: &mut World, object_id: i32) -> bool {
    if !in_match(world, object_id) {
        return false;
    }
    crate::game_loop::combat::attack::abort_attack(world, object_id);
    crate::game_loop::skills::cast::abort_cast(world, object_id);
    // `stopHpMpRegeneration`: regeneration skips the dead.
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&object_id)
    {
        v.dead = true;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.pending_revive = true;
    }
    let summons: Vec<i32> = crate::game_loop::servitor::pet::pet_of(world, object_id)
        .into_iter()
        .chain(crate::game_loop::servitor::all_servitors(world, object_id))
        .collect();
    for s in summons {
        set_idle(world, s);
    }
    true
}

/// `cleanEffects(player)` for each settled participant.
fn clean_effects(world: &mut World, id: usize) {
    use crate::game_loop::combat::death::player_death::stop_all_effects_except_those_that_last_through_death as strip;
    for oid in settled_participants(world, id) {
        update_fighter(world, oid, |f| f.start = false);
        if let Some(cid) = client_for_player(world, oid) {
            crate::game_loop::combat::target::set_target(world, cid, oid, None);
        }
        crate::game_loop::combat::attack::abort_attack(world, oid);
        crate::game_loop::skills::cast::abort_cast(world, oid);
        set_idle(world, oid);
        if let Some(v) = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
            && v.dead
        {
            v.dead = false;
        }
        strip(world, oid);
        crate::game_loop::skills::effects::souls::clear_souls(world, oid);
        crate::game_loop::skills::effects::clear_charges(world, oid);
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.agathion_id = 0;
        }
        let summons: Vec<i32> = crate::game_loop::servitor::pet::pet_of(world, oid)
            .into_iter()
            .chain(crate::game_loop::servitor::all_servitors(world, oid))
            .collect();
        for s in summons {
            if is_dead(world, s) {
                continue;
            }
            crate::game_loop::combat::attack::abort_attack(world, s);
            crate::game_loop::skills::cast::abort_cast(world, s);
            set_idle(world, s);
            strip(world, s);
        }
        crate::game_loop::admin::vitals::heal_creature(world, oid);
    }
}

/// `getAI().setIntentionIdle()`.
fn set_idle(world: &mut World, oid: i32) {
    world
        .objects
        .remove_component::<crate::model::components::combat::Intent>(&oid);
    crate::game_loop::space::position::stop_movement(world, oid);
}

/// `playerStatusBack` for each settled participant: out of olympiad mode,
/// the clan's skills back, healed.
fn players_status_back(world: &mut World, id: usize) {
    for oid in settled_participants(world, id) {
        if is_transformed(world, oid) {
            crate::game_loop::admin::transforms::stop_transformation(world, oid);
        }
        update_fighter(world, oid, |f| {
            f.in_mode = false;
            f.start = false;
            f.side = -1;
            f.game_id = -1;
        });
        send_to_player(world, oid, sp::ex_olympiad_mode(0));
        if let Some(clan_id) = crate::game_loop::clans::clan_of(world, oid) {
            crate::game_loop::clans::clan_skills::apply_clan_skills_to_member(world, clan_id, oid);
            crate::game_loop::admin::skills::refresh_skill_list(world, oid);
        }
        crate::game_loop::admin::vitals::heal_creature(world, oid);
    }
}

/// `portPlayersBack`: each participant neither defaulted nor disconnected
/// goes back to where the port in found them.
fn port_players_back(world: &mut World, id: usize) {
    let g = game(world, id);
    let back: Vec<i32> = [&g.one, &g.two]
        .into_iter()
        .filter(|p| is_online(world, p.object_id) && !p.defaulted && !p.disconnected)
        .map(|p| p.object_id)
        .collect();
    for oid in back {
        let last = world
            .objects
            .get_component_mut::<OlympiadFighter>(&oid)
            .and_then(|f| f.last_loc.take());
        if let Some(loc) = last {
            instances::exit_to(world, oid, loc);
        }
        if fighter(world, oid).is_some_and(|f| f.game_id == -1) {
            world.objects.remove_component::<OlympiadFighter>(&oid);
        }
    }
}

// --- validateWinner ---

fn points_of(world: &World, oid: i32) -> i32 {
    world.olympiad.nobles.get(&oid).map_or(0, |n| n.points)
}

/// `Participant.updateStat`: never below zero.
fn update_stat(world: &mut World, oid: i32, stat: fn(&mut NobleStats) -> &mut i32, inc: i32) {
    if let Some(n) = world.olympiad.nobles.get_mut(&oid) {
        let v = stat(n);
        *v = (*v + inc).max(0);
    }
}

fn points(n: &mut NobleStats) -> &mut i32 {
    &mut n.points
}
fn comp_won(n: &mut NobleStats) -> &mut i32 {
    &mut n.comp_won
}
fn comp_lost(n: &mut NobleStats) -> &mut i32 {
    &mut n.comp_lost
}
fn comp_done(n: &mut NobleStats) -> &mut i32 {
    &mut n.comp_done
}
fn comp_done_week(n: &mut NobleStats) -> &mut i32 {
    &mut n.comp_done_week
}

/// `addPointsToParticipant`.
fn add_points(world: &mut World, id: usize, p: &Participant, value: i32) {
    update_stat(world, p.object_id, points, value);
    let sm = sp::system_message_with(
        sm_ids::C1_HAS_EARNED_OLYMPIAD_POINTS_X_S2,
        &[SmParam::Text(p.name.clone()), SmParam::Int(value)],
    );
    broadcast_game(world, id, &sm);
}

/// `removePointsFromParticipant`.
fn remove_points(world: &mut World, id: usize, p: &Participant, value: i32) {
    update_stat(world, p.object_id, points, -value);
    let sm = sp::system_message_with(
        sm_ids::C1_HAS_LOST_OLYMPIAD_POINTS_X_S2,
        &[SmParam::Text(p.name.clone()), SmParam::Int(value)],
    );
    broadcast_game(world, id, &sm);
}

/// `new OlympiadInfo(...)` for a participant.
fn info_row(p: &Participant, damage: i32, current: i32, diff: i32) -> sp::OlympiadInfoRow {
    sp::OlympiadInfoRow {
        name: p.name.clone(),
        clan_name: p.clan_name.clone(),
        clan_id: p.clan_id,
        class_id: p.base_class,
        damage,
        current_points: current,
        diff_points: diff,
    }
}

/// Each side's `ExOlympiadMatchResult`, from its own first row: winside 1
/// lists side one first, anything else side two.
fn send_results(
    world: &World,
    id: usize,
    tie: bool,
    winside: i32,
    lists: (&[sp::OlympiadInfoRow], &[sp::OlympiadInfoRow]),
    rounds: (u8, u8, u8),
) {
    let (list1, list2) = lists;
    let (winners, losers) = if winside == 1 {
        (list1, list2)
    } else {
        (list2, list1)
    };
    let [one, two] = participant_ids(world, id);
    for (oid, own) in [(one, &list1[0]), (two, &list2[0])] {
        if is_online(world, oid) {
            send_to_player(
                world,
                oid,
                sp::ex_olympiad_match_result(
                    tie,
                    winside,
                    winners,
                    losers,
                    rounds,
                    own.current_points,
                    own.diff_points,
                ),
            );
        }
    }
}

/// `OlympiadGameNormal.validateWinner`.
fn validate_winner(world: &mut World, id: usize) {
    let g = game(world, id).clone();
    let (one, two) = (&g.one, &g.two);
    let one_crash = !is_online(world, one.object_id) || one.disconnected;
    let two_crash = !is_online(world, two.object_id) || two.disconnected;
    let one_points = points_of(world, one.object_id);
    let two_points = points_of(world, two.object_id);
    let max_points = world.cfg.olympiad.max_points;
    let divider = world.cfg.olympiad.divider_nonclassed;
    let mut point_diff = one_points.min(two_points) / divider;
    if point_diff <= 0 {
        point_diff = 1;
    } else if point_diff > max_points {
        point_diff = max_points;
    }
    let mut list1 = Vec::new();
    let mut list2 = Vec::new();

    if one.defaulted || two.defaulted {
        let mut winside = 0;
        let mut tie = false;
        if one.defaulted {
            let pts = (one_points / 3).min(max_points);
            remove_points(world, id, one, pts);
            list1.push(info_row(one, g.damage_one, one_points - pts, -pts));
            winside = 2;
        }
        if two.defaulted {
            let pts = (two_points / 3).min(max_points);
            remove_points(world, id, two, pts);
            list2.push(info_row(two, g.damage_two, two_points - pts, -pts));
            if winside == 2 {
                tie = true;
            } else {
                winside = 1;
            }
        }
        // A single default reads the other side's empty list and throws.
        if !list1.is_empty() && !list2.is_empty() {
            send_results(world, id, tie, winside, (&list1, &list2), (0, 0, 0));
        }
        return;
    }

    let (one_oid, two_oid) = (one.object_id, two.object_id);
    if one_crash || two_crash {
        let mut winside = 0;
        if two_crash && !one_crash {
            win_message(world, id, one);
            update_stat(world, one_oid, comp_won, 1);
            add_points(world, id, one, point_diff);
            list1.push(info_row(
                one,
                g.damage_one,
                one_points + point_diff,
                point_diff,
            ));
            update_stat(world, two_oid, comp_lost, 1);
            remove_points(world, id, two, point_diff);
            list2.push(info_row(
                two,
                g.damage_two,
                two_points - point_diff,
                -point_diff,
            ));
            winside = 1;
            reward_participant(world, one_oid, &world.cfg.olympiad.win_reward.clone());
            notify_result(world, Some(one_oid), Some(two_oid));
        } else if one_crash && !two_crash {
            win_message(world, id, two);
            update_stat(world, two_oid, comp_won, 1);
            add_points(world, id, two, point_diff);
            list2.push(info_row(
                two,
                g.damage_two,
                two_points + point_diff,
                point_diff,
            ));
            update_stat(world, one_oid, comp_lost, 1);
            remove_points(world, id, one, point_diff);
            list1.push(info_row(
                one,
                g.damage_one,
                one_points - point_diff,
                -point_diff,
            ));
            winside = 2;
            reward_participant(world, two_oid, &world.cfg.olympiad.win_reward.clone());
            notify_result(world, Some(two_oid), Some(one_oid));
        } else {
            broadcast_stadium(
                world,
                id,
                &sp::system_message_with(sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE, &[]),
            );
            update_stat(world, one_oid, comp_lost, 1);
            remove_points(world, id, one, point_diff);
            list1.push(info_row(
                one,
                g.damage_one,
                one_points - point_diff,
                -point_diff,
            ));
            update_stat(world, two_oid, comp_lost, 1);
            remove_points(world, id, two, point_diff);
            list2.push(info_row(
                two,
                g.damage_two,
                two_points - point_diff,
                -point_diff,
            ));
        }
        count_done(world, one_oid, two_oid);
        send_results(world, id, false, winside, (&list1, &list2), (0, 0, 0));
        notify_result(world, None, Some(one_oid));
        notify_result(world, None, Some(two_oid));
        return;
    }

    let fight_time = world.now_millis() - g.start_time_ms;
    let hp_of = |oid: i32| {
        if is_dead(world, oid) {
            return 0.0;
        }
        let hp = world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&oid)
            .map_or(0.0, |v| v.cur_hp);
        let cp = world
            .objects
            .get_component::<crate::model::components::stats::PlayerVitals>(&oid)
            .map_or(0.0, |c| c.cur_cp);
        let total = hp + cp;
        if total < 0.5 { 0.0 } else { total }
    };
    let one_hp = hp_of(one_oid);
    let two_hp = hp_of(two_oid);
    let (d1, d2) = (g.damage_one, g.damage_two);
    // Both sides are in the world here (a crash took the branch above), so
    // Java's "both offline: a draw" and "the opponent is offline" tests are
    // unreachable.
    let winside;
    let tie;
    if (two_hp == 0.0 && one_hp != 0.0) || (d1 > d2 && two_hp != 0.0 && one_hp != 0.0) {
        win_message(world, id, one);
        update_stat(world, one_oid, comp_won, 1);
        update_stat(world, two_oid, comp_lost, 1);
        add_points(world, id, one, point_diff);
        list1.push(info_row(one, d1, one_points + point_diff, point_diff));
        remove_points(world, id, two, point_diff);
        list2.push(info_row(two, d2, two_points - point_diff, -point_diff));
        winside = 1;
        tie = false;
        save_results(world, &g, 1, fight_time);
        reward_participant(world, one_oid, &world.cfg.olympiad.win_reward.clone());
        reward_participant(world, two_oid, &world.cfg.olympiad.loser_reward.clone());
        notify_result(world, Some(one_oid), Some(two_oid));
    } else if (one_hp == 0.0 && two_hp != 0.0) || (d2 > d1 && one_hp != 0.0 && two_hp != 0.0) {
        win_message(world, id, two);
        update_stat(world, two_oid, comp_won, 1);
        update_stat(world, one_oid, comp_lost, 1);
        add_points(world, id, two, point_diff);
        list2.push(info_row(two, d2, two_points + point_diff, point_diff));
        remove_points(world, id, one, point_diff);
        list1.push(info_row(one, d1, one_points - point_diff, -point_diff));
        winside = 2;
        tie = false;
        save_results(world, &g, 2, fight_time);
        reward_participant(world, two_oid, &world.cfg.olympiad.win_reward.clone());
        reward_participant(world, one_oid, &world.cfg.olympiad.loser_reward.clone());
        notify_result(world, Some(two_oid), Some(one_oid));
    } else {
        save_results(world, &g, 0, fight_time);
        broadcast_stadium(
            world,
            id,
            &sp::system_message_with(sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE, &[]),
        );
        let value = (one_points / divider).min(max_points);
        remove_points(world, id, one, value);
        list1.push(info_row(one, d1, one_points - value, -value));
        let value = (two_points / divider).min(max_points);
        remove_points(world, id, two, value);
        list2.push(info_row(two, d2, two_points - value, -value));
        winside = 0;
        tie = true;
    }
    count_done(world, one_oid, two_oid);
    let rounds = if winside == 1 { (2, 2, 2) } else { (3, 3, 3) };
    send_results(world, id, tie, winside, (&list1, &list2), rounds);
}

/// `CONGRATULATIONS_C1_YOU_WIN_THE_MATCH` with the winner's name, to the
/// stadium.
fn win_message(world: &World, id: usize, winner: &Participant) {
    broadcast_stadium(
        world,
        id,
        &sp::system_message_with(
            sm_ids::CONGRATULATIONS_C1_YOU_WIN_THE_MATCH,
            &[SmParam::Text(winner.name.clone())],
        ),
    );
}

fn count_done(world: &mut World, one: i32, two: i32) {
    for oid in [one, two] {
        update_stat(world, oid, comp_done, 1);
    }
    for oid in [one, two] {
        update_stat(world, oid, comp_done_week, 1);
    }
}

/// `ON_OLYMPIAD_MATCH_RESULT`.
fn notify_result(world: &mut World, winner: Option<i32>, loser: Option<i32>) {
    crate::game_loop::character::daily_missions::on_olympiad_result(world, winner, loser);
}

/// `saveResults`: the `olympiad_fights` row (`classed` 0, the non-classed
/// game).
fn save_results(world: &World, g: &OlympiadGame, winner: i32, fight_time: i64) {
    let _ = world.db.send(crate::db::DbCommand::InsertOlympiadFight {
        char_one_id: g.one.object_id,
        char_two_id: g.two.object_id,
        char_one_class: g.one.base_class,
        char_two_class: g.two.base_class,
        winner,
        start: g.start_time_ms,
        time: fight_time,
        classed: 0,
    });
}

/// `AbstractOlympiadGame.rewardParticipant`: `OlympiadWinReward` /
/// `OlympiadLoserReward` to a participant who is still online.
fn reward_participant(world: &mut World, object_id: i32, rewards: &[(i32, i64)]) {
    let Some(client_id) = client_for_player(world, object_id) else {
        return;
    };
    for &(item_id, count) in rewards {
        crate::game_loop::character::inventory::give_item_with_earned_message(
            world, client_id, object_id, item_id, count,
        );
    }
}
