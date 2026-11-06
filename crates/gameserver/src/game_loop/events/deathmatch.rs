//! Port of `custom/events/Deathmatch/Deathmatch.java`: every player for
//! themselves in the coliseum (instance 3049). The Giran manager (70011) takes
//! registrations for a minute. Then the roster is shuffled into the three
//! `colosseum_battle` zones for a 20 s warm-up and a 3 min fight, where each
//! kill scores for the killer. The single top scorer gets 1,000,000 adena.
//!
//! Java quirks kept as written:
//! - The arena doors are never opened (the open calls are commented out and
//!   `StartFight` "opens" nothing), so `resetActivityTimers` always adds the
//!   warm-up's `WAIT_TIME` to the inactivity clock.
//! - The inactivity clock is only armed on respawn, and `onExitZone` is
//!   never registered, so nothing ever cancels it but a respawn. No Ghost
//!   Walking is applied on respawn either.
//! - `RegistrationWarn` never fires: no warning is shorter than the 1 min
//!   registration.
//! - The in-arena managers are commented out, so the buff/heal window only
//!   opens for a GM clicking a manager placed inside the instance by hand.
//! - A kill by anything without a score (an NPC, a player who was kicked)
//!   throws in Java's death listener: no score, no scoreboard update and no
//!   timed respawn.
//! - `EndFight` with nobody left in `PLAYER_SCORES` throws at
//!   `Collections.max`: no scoreboard, no teleport-out, and the event stays
//!   active until `//event_stop`. A kicked player frozen by `EndFight` is
//!   never thawed.
//!
//! Two deliberate deviations:
//! - Java's top-score tie goes to whichever player the identity-hashed map
//!   yields first; the port gives it to the lowest object id.
//! - Only the manager's own buttons (`Participate`, `CancelParticipation`,
//!   `BuffHeal`) are reachable by bypass. The fight steps run off the timers
//!   alone.

use crate::game_loop::helpers;
use crate::game_loop::space::instances;
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

use super::arena::{self, broadcast_screen, is_on_event};

/// The script name (`Deathmatch`, the `config.xml` event name and the
/// `//event_start` argument).
pub(crate) const NAME: &str = "Deathmatch";

/// `MANAGER`.
pub(crate) const MANAGER: i32 = 70011;

/// `data/scripts/custom/events/<dir>` of the manager pages.
const HTML_DIR: &str = "Deathmatch";

/// `MANAGER_SPAWN_LOC`.
const MANAGER_SPAWN: (i32, i32, i32, i32) = (83425, 148585, -3406, 32938);
/// `INSTANCE_ID` and its two doors.
const INSTANCE_ID: i32 = 3049;
const BLUE_DOOR_ID: i32 = 24190002;
const RED_DOOR_ID: i32 = 24190003;
/// `SPAWN_1..3`.
const SPAWN_ZONES: [&str; 3] = [
    "colosseum_battle1",
    "colosseum_battle2",
    "colosseum_battle3",
];

// Settings.
const REGISTRATION_TIME_MIN: u64 = 1;
const WAIT_TIME_SECS: u64 = 20;
const FIGHT_TIME_MIN: u64 = 3;
const INACTIVITY_TIME_MIN: u64 = 2;
const MINIMUM_PARTICIPANT_LEVEL: i32 = 85;
const MAXIMUM_PARTICIPANT_LEVEL: i32 = 200;
const MINIMUM_PARTICIPANT_COUNT: usize = 4;
const MAXIMUM_PARTICIPANT_COUNT: usize = 24; // Scoreboard has 25 slots.
/// `REWARD = new ItemHolder(57, 1000000)`.
const REWARD_ADENA: i64 = 1_000_000;

// ---------------------------------------------------------------------------
// Lifecycle (`eventStart` / `eventStop`)
// ---------------------------------------------------------------------------

/// `eventStart(eventMaker)`.
pub(crate) fn event_start(world: &mut World) -> bool {
    if world.events.deathmatch.active {
        return false;
    }
    world.events.deathmatch.active = true;
    cancel_timers(world);
    // (`AntiFeedManager.registerEvent/clear` — the port counts the live roster.)
    world.events.deathmatch.player_list.clear();
    world.events.deathmatch.scores.clear();

    let despawn_ms = REGISTRATION_TIME_MIN * 60_000;
    let manager =
        crate::game_loop::quests::add_spawn(world, MANAGER, MANAGER_SPAWN, false, despawn_ms, 0);
    if let Some(oid) = manager {
        crate::game_loop::npc::set_npc_title(world, oid, "Deathmatch Event".to_string());
    }
    world.events.deathmatch.manager_oid = manager;
    start_timer(world, "TeleportToArena", despawn_ms);

    helpers::announce_to_all_online(
        world,
        &format!("Deathmatch Event: Registration opened for {REGISTRATION_TIME_MIN} minutes."),
    );
    helpers::announce_to_all_online(
        world,
        "Deathmatch Event: You can register at Giran Event Manager.",
    );
    // The `RegistrationWarn:<n>` timers: none is armed while the registration
    // is a single minute.
    for warn in arena::REGISTRATION_WARNINGS {
        if REGISTRATION_TIME_MIN > warn {
            let timer = arena::registration_warn_timer(warn);
            start_timer(world, timer, (REGISTRATION_TIME_MIN - warn) * 60_000);
        }
    }
    true
}

/// `eventStop()`.
pub(crate) fn event_stop(world: &mut World) -> bool {
    if !world.events.deathmatch.active {
        return false;
    }
    world.events.deathmatch.active = false;
    if let Some(oid) = world.events.deathmatch.manager_oid.take() {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
    cancel_timers(world);
    for player in world.events.deathmatch.player_list.clone() {
        arena::set_registered(world, player, false);
        arena::set_on_event(world, player, false);
        arena::set_on_solo_event(world, player, false);
        arena::set_frozen(world, player, false);
    }
    if let Some(instance_id) = world.events.deathmatch.world_id.take() {
        instances::destroy(world, instance_id);
    }
    helpers::announce_to_all_online(world, "Deathmatch Event: Event was canceled.");
    true
}

// ---------------------------------------------------------------------------
// Timers (`onEvent` with no player)
// ---------------------------------------------------------------------------

/// A global `startQuestTimer` fired.
pub(crate) fn on_timer(world: &mut World, timer: &str, seq: u64) {
    if seq != world.events.deathmatch.timer_seq {
        return;
    }
    // `onEvent` opens with `if (!EVENT_ACTIVE) return null;`.
    if !world.events.deathmatch.active {
        return;
    }
    match timer {
        "TeleportToArena" => teleport_to_arena(world),
        "StartFight" => start_fight(world),
        "EndFight" => end_fight(world),
        "ScoreBoard" => {
            if let Some(instance_id) = world.events.deathmatch.world_id {
                let scores = &world.events.deathmatch.scores;
                arena::broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_FINISH, scores);
            }
        }
        "TeleportOut" => teleport_out(world),
        _ => {
            if let Some(warn) = timer.strip_prefix("RegistrationWarn:") {
                helpers::announce_to_all_online(
                    world,
                    &format!("Deathmatch Event: Registration opened for {warn} minutes."),
                );
            } else if arena::COUNTDOWN.contains(&timer)
                && let Some(instance_id) = world.events.deathmatch.world_id
            {
                broadcast_screen(world, instance_id, timer, 4, false);
            }
        }
    }
}

/// A player-bound `startQuestTimer` fired.
pub(crate) fn on_player_timer(world: &mut World, timer: &str, player: i32, seq: u64) {
    if !world.events.deathmatch.active {
        return;
    }
    match timer {
        "ResurrectPlayer" if seq == world.events.deathmatch.timer_seq => {
            resurrect_player(world, player);
        }
        "KickPlayer" | "KickPlayerWarning"
            if world.events.deathmatch.kick_seq.get(&player) == Some(&seq) =>
        {
            kick_player(world, player, timer == "KickPlayerWarning");
        }
        _ => {}
    }
}

/// `TeleportToArena`: registration closed.
fn teleport_to_arena(world: &mut World) {
    // The manager's `addSpawn` despawn deadline is this same moment.
    world.events.deathmatch.manager_oid = None;
    for p in arena::offline(world, &world.events.deathmatch.player_list) {
        world.events.deathmatch.player_list.retain(|&x| x != p);
        world.events.deathmatch.scores.remove(&p);
    }

    if world.events.deathmatch.player_list.len() < MINIMUM_PARTICIPANT_COUNT {
        helpers::announce_to_all_online(
            world,
            "Deathmatch Event: Event was canceled, not enough participants.",
        );
        for player in world.events.deathmatch.player_list.clone() {
            arena::set_registered(world, player, false);
        }
        world.events.deathmatch.active = false;
        return;
    }

    let Some(instance_id) = instances::create_from_template(world, INSTANCE_ID, 0) else {
        tracing::warn!("Deathmatch: instance template {INSTANCE_ID} is missing.");
        return;
    };
    world.events.deathmatch.world_id = Some(instance_id);
    // `PVP_WORLD.getDoors().forEach(Door::closeMe)`.
    for door_id in [BLUE_DOOR_ID, RED_DOOR_ID] {
        instances::open_close_door(world, instance_id, door_id, false);
    }

    let mut roster = world.events.deathmatch.player_list.clone();
    commons::util::rnd::shuffle(&mut roster);
    world.events.deathmatch.player_list = roster.clone();
    for player in roster {
        arena::set_on_event(world, player, true);
        arena::set_on_solo_event(world, player, true);
        arena::set_registered(world, player, false);
        arena::leave_party(world, player);
        let loc = random_spawn(world);
        instances::enter_at(world, player, instance_id, loc);
        arena::set_frozen(world, player, true);
    }

    let scores = &world.events.deathmatch.scores;
    arena::broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_INITIALIZE, scores);

    let wait_ms = WAIT_TIME_SECS * 1000;
    for n in (1..=5).rev() {
        start_timer(world, arena::COUNTDOWN[n - 1], wait_ms - n as u64 * 1000);
    }
    start_timer(world, "StartFight", wait_ms);
}

/// `StartFight`: the doors stay shut (Java comments the open calls out).
fn start_fight(world: &mut World) {
    let Some(instance_id) = world.events.deathmatch.world_id else {
        return;
    };
    broadcast_screen(world, instance_id, "The fight has began!", 5, true);
    for player in world.events.deathmatch.player_list.clone() {
        arena::set_frozen(world, player, false);
    }
    let fight_ms = FIGHT_TIME_MIN * 60_000;
    for n in (1..=10).rev() {
        start_timer(world, arena::COUNTDOWN[n - 1], fight_ms - n as u64 * 1000);
    }
    start_timer(world, "EndFight", fight_ms);
}

/// `EndFight`.
fn end_fight(world: &mut World) {
    let Some(instance_id) = world.events.deathmatch.world_id else {
        return;
    };
    for door_id in [BLUE_DOOR_ID, RED_DOOR_ID] {
        instances::open_close_door(world, instance_id, door_id, false);
    }
    let roster = world.events.deathmatch.player_list.clone();
    for &player in &roster {
        arena::set_frozen(world, player, true);
    }
    for &player in &roster {
        if helpers::is_dead(world, player) {
            crate::game_loop::death::do_revive(world, player);
        }
    }

    // `Collections.max(PLAYER_SCORES.entrySet(), comparingByValue())` — throws
    // on an empty map, which ends `EndFight` here.
    let Some(winner) = world
        .events
        .deathmatch
        .scores
        .iter()
        .max_by_key(|&(&oid, &score)| (score, std::cmp::Reverse(oid)))
        .map(|(&oid, _)| oid)
    else {
        return;
    };
    if let Some(cid) = helpers::client_for_player(world, winner) {
        crate::game_loop::character::inventory::give_item_with_earned_message(
            world,
            cid,
            winner,
            crate::data::item_data::ADENA_ID,
            REWARD_ADENA,
        );
    }
    start_timer(world, "ScoreBoard", 3500);
    start_timer(world, "TeleportOut", 7000);
}

/// `TeleportOut`.
fn teleport_out(world: &mut World) {
    let roster = world.events.deathmatch.player_list.clone();
    for &player in &roster {
        arena::set_on_event(world, player, false);
        arena::set_on_solo_event(world, player, false);
        arena::leave_party(world, player);
    }
    if let Some(instance_id) = world.events.deathmatch.world_id.take() {
        instances::destroy(world, instance_id);
    }
    for &player in &roster {
        arena::set_frozen(world, player, false);
    }
    world.events.deathmatch.active = false;
}

/// `ResurrectPlayer`: back on a random battle zone; the pending revive lands
/// with the teleport.
fn resurrect_player(world: &mut World, player: i32) {
    if !helpers::is_dead(world, player) || !is_on_event(world, player) {
        return;
    }
    if let Some((x, y, z)) = random_spawn(world) {
        crate::game_loop::combat::death::teleport_player(world, player, x, y, z);
    }
    crate::game_loop::death::do_revive(world, player);
    reset_activity_timers(world, player);
}

/// `resetActivityTimers`: re-arm the `KickPlayer` pair, longer by the
/// warm-up while the blue door is shut (always, here).
fn reset_activity_timers(world: &mut World, player: i32) {
    let Some(instance_id) = world.events.deathmatch.world_id else {
        return;
    };
    let seq = world.next_request_seq();
    world.events.deathmatch.kick_seq.insert(player, seq);
    let warmup = if instances::is_door_open(world, instance_id, BLUE_DOOR_ID) {
        0
    } else {
        WAIT_TIME_SECS * 1000
    };
    let kick_ms = INACTIVITY_TIME_MIN * 60_000 + warmup;
    let warn_ms = (INACTIVITY_TIME_MIN / 2) * 60_000 + warmup;
    super::schedule_player_timer(world, NAME, "KickPlayer", player, kick_ms, seq);
    super::schedule_player_timer(world, NAME, "KickPlayerWarning", player, warn_ms, seq);
}

/// `KickPlayer<oid>` / `KickPlayerWarning<oid>`, for a player still inside
/// the arena.
fn kick_player(world: &mut World, player: i32, warning: bool) {
    let Some(instance_id) = world.events.deathmatch.world_id else {
        return;
    };
    if helpers::instance_of(world, player) != instance_id {
        return;
    }
    if warning {
        arena::send_screen(world, player, "You have been marked as inactive!", 10);
        return;
    }
    let name = helpers::player_name_or_empty(world, player);
    instances::exit(world, player);
    world.events.deathmatch.player_list.retain(|&p| p != player);
    world.events.deathmatch.scores.remove(&player);
    arena::set_on_event(world, player, false);
    arena::set_on_solo_event(world, player, false);
    arena::send_player_message(world, player, "You have been kicked for been inactive.");
    broadcast_screen(
        world,
        instance_id,
        &format!("Player {name} was kicked for been inactive!"),
        7,
        true,
    );
}

// ---------------------------------------------------------------------------
// Listeners (`onPlayerDeath` / `onPlayerLogout`)
// ---------------------------------------------------------------------------

/// The death listener a participant carries from `TeleportToArena` until
/// `TeleportOut` or a kick. `killer` is the acting player (Java's
/// `getAttacker().asPlayer()`).
pub(crate) fn on_player_death(world: &mut World, victim: i32, killer: i32) {
    let dm = &world.events.deathmatch;
    if !dm.active || !dm.player_list.contains(&victim) {
        return;
    }
    let Some(instance_id) = dm.world_id else {
        return;
    };
    // `PLAYER_SCORES.get(killer) + 1` throws for a killer with no score.
    let Some(score) = world.events.deathmatch.scores.get_mut(&killer) else {
        return;
    };
    *score += 1;
    let scores = &world.events.deathmatch.scores;
    arena::broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_UPDATE, scores);
    let seq = world.events.deathmatch.timer_seq;
    super::schedule_player_timer(world, NAME, "ResurrectPlayer", victim, 10_000, seq);
}

/// The logout listener a registrant carries from `Participate`.
pub(crate) fn on_player_logout(world: &mut World, player: i32) {
    if !world.events.deathmatch.active {
        return;
    }
    world.events.deathmatch.player_list.retain(|&p| p != player);
    world.events.deathmatch.scores.remove(&player);
}

// ---------------------------------------------------------------------------
// The manager (`onFirstTalk` / `onEvent`)
// ---------------------------------------------------------------------------

/// `onFirstTalk`.
pub(crate) fn on_first_talk(world: &World, player: i32, npc: i32) -> Option<String> {
    let dm = &world.events.deathmatch;
    if !dm.active {
        return None;
    }
    let count = dm.player_list.len();
    if dm.player_list.contains(&player) {
        if helpers::instance_of(world, npc) != 0 {
            return Some("manager-buffheal.html".to_string());
        }
        return Some(arena::count_page(
            world,
            player,
            HTML_DIR,
            "manager-cancel.html",
            count,
        ));
    }
    Some(arena::count_page(
        world,
        player,
        HTML_DIR,
        "manager-register.html",
        count,
    ))
}

/// `onEvent` for the manager's buttons.
pub(crate) fn on_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    event: &str,
) -> Option<String> {
    if !world.events.deathmatch.active {
        return None;
    }
    match event {
        "Participate" => {
            let roster = world.events.deathmatch.player_list.clone();
            let levels = (MINIMUM_PARTICIPANT_LEVEL, MAXIMUM_PARTICIPANT_LEVEL);
            if !arena::can_register(
                world,
                client_id,
                player,
                &roster,
                levels,
                MAXIMUM_PARTICIPANT_COUNT,
            ) {
                return Some("registration-failed.html".to_string());
            }
            if !arena::ip_slot_available(world, player, &roster) {
                return Some("registration-ip.html".to_string());
            }
            world.events.deathmatch.player_list.push(player);
            world.events.deathmatch.scores.insert(player, 0);
            arena::set_registered(world, player, true);
            Some("registration-success.html".to_string())
        }
        "CancelParticipation" => {
            if is_on_event(world, player) {
                return None;
            }
            world.events.deathmatch.player_list.retain(|&p| p != player);
            world.events.deathmatch.scores.remove(&player);
            arena::set_registered(world, player, false);
            Some("registration-canceled.html".to_string())
        }
        "BuffHeal" => arena::buff_heal(world, player),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `startQuestTimer(name, delay, null, null)` under the running token.
fn start_timer(world: &mut World, timer: &'static str, delay_ms: u64) {
    let seq = world.events.deathmatch.timer_seq;
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(delay_ms),
        ScheduledTask::EventTimer {
            event: NAME,
            timer,
            seq,
        },
    );
}

/// Cancel every quest timer (Java walks `getQuestTimers()`).
fn cancel_timers(world: &mut World) {
    world.events.deathmatch.timer_seq = world.next_request_seq();
    world.events.deathmatch.kick_seq.clear();
}

/// `switch (getRandom(1, 3))` over `SPAWN_1..3`, then `ZoneForm.getRandomPoint`
/// (a random point of the polygon, at the geodata height of its mid z).
fn random_spawn(world: &mut World) -> Option<(i32, i32, i32)> {
    let name = SPAWN_ZONES[(super::random_between(world, 1, 3) - 1) as usize];
    let territory = world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == name)?
        .territory
        .clone();
    let (x, y) = crate::game_loop::npc::random_point_2d(&mut world.rng.borrow_mut(), &territory)?;
    Some((x, y, world.geo.get_height(x, y, territory.mid_z())))
}
