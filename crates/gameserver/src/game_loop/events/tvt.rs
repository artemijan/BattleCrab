//! Team vs Team: port of Essence's `custom/events/TeamVsTeam/TvT.java`.
//! Ten minutes of registration at the Giran manager (70010), a one-minute
//! warm-up in the coliseum (instance 3049) split into blue and red (parties of
//! seven under a per-team command channel), then twenty minutes where a
//! cross-team kill scores. The winning side (or the side left standing after a
//! forfeit) gets 100,000 adena. Each headquarters bounces the enemy and runs
//! an inactivity clock.
//!
//! Java quirks kept as written:
//! - `eventStart` and `eventStop` have no running-event guard. A second start
//!   cancels the timers, clears the lists (the old participants keep their
//!   flags) and spawns another manager; a second stop re-runs the cancel over
//!   the last roster. Before the first start, Java's stop throws on the null
//!   manager (the port answers `false`).
//! - The roster is kept after the event ends, until the next start.
//! - The fight clock is "removed" by resending it with no time, never with
//!   `isHide` set.
//! - A kill by anything but a player (or by a player with no score) throws in
//!   the death listener: no score and no timed respawn.
//!
//! Shared with Deathmatch through [`super::arena`].

use crate::game_loop::character::inventory;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};

use super::arena::{
    self, broadcast_screen, is_on_event, send_player_message, send_screen, set_frozen,
    set_on_event, set_registered,
};

use commons::util::rnd;
use tracing::warn;

use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::despawn_npc_by_oid;
use crate::game_loop::space::instances;
use crate::model::Player;
use crate::model::event::TvtPhase;
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// The event's registry name (Java `params.set("Name", "Team Vs Team")`; the
/// script owning the manager is registered under this too, so the html buttons'
/// `bypass -h Script TvT <event>` route to it).
pub(crate) const NAME: &str = "TvT";

/// The Giran event-manager NPC (Java `MANAGER = 70010`).
pub(crate) const MANAGER: i32 = 70010;

/// `data/scripts/custom/events/<dir>` of the manager pages.
const HTML_DIR: &str = "TeamVsTeam";

/// Java `MANAGER_SPAWN_LOC`.
const MANAGER_SPAWN: (i32, i32, i32, i32) = (83425, 148585, -3406, 32938);
/// `NpcStringId.TIME_LEFT`, the fight clock's caption.
const TIME_LEFT: i32 = 1811302;

// Java `Settings`.
const REGISTRATION_TIME_MIN: u64 = 10;
const WAIT_TIME_MIN: u64 = 1;
const FIGHT_TIME_MIN: u64 = 20;
const MINIMUM_PARTICIPANT_LEVEL: i32 = 76;
const MAXIMUM_PARTICIPANT_LEVEL: i32 = 200;
const MINIMUM_PARTICIPANT_COUNT: usize = 4;
const MAXIMUM_PARTICIPANT_COUNT: usize = 24; // Scoreboard has 25 slots.

// The coliseum arena (Java `INSTANCE_ID` + door/spawn `Location`s).
const INSTANCE_ID: i32 = 3049;
const BLUE_DOOR_ID: i32 = 24190002;
const RED_DOOR_ID: i32 = 24190003;
const BLUE_SPAWN: (i32, i32, i32) = (147447, 46722, -3416);
const RED_SPAWN: (i32, i32, i32) = (151536, 46722, -3416);
// Buffer NPCs (the manager reused): `(x, y, z, heading)`.
const BLUE_BUFFER: (i32, i32, i32, i32) = (147450, 46913, -3400, 49000);
const RED_BUFFER: (i32, i32, i32, i32) = (151545, 46528, -3400, 16000);

// Java `Team` ordinals (`Creature._team` — 0 none / 1 blue / 2 red).
const TEAM_NONE: u8 = 0;
const TEAM_BLUE: u8 = 1;
const TEAM_RED: u8 = 2;

// `ExShowScreenMessage.BOTTOM_RIGHT` (the running team tally).
const BOTTOM_RIGHT: i32 = 8;

/// The custom Ghost Walking skill (Java `GHOST_WALKING`) — 30s of
/// invulnerability (`DamageBlock` HP/MP) applied on respawn.
const GHOST_WALKING: i32 = 100000;

/// Winner Adena reward (Java `REWARD = new ItemHolder(57, 100000)`).
const REWARD_ADENA: i64 = 100_000;
/// The firework flourish the winners play (Java `CommonSkill.FIREWORK`).
const FIREWORK_SKILL: i32 = 5965;
/// Social actions: the winners cheer (3), everyone shrugs on a tie (13).
const SOCIAL_WIN: i32 = 3;
const SOCIAL_TIE: i32 = 13;

// ---------------------------------------------------------------------------
// Lifecycle (Java `eventStart` / `eventStop`)
// ---------------------------------------------------------------------------

/// Java `TvT.eventStart(eventMaker)`. Essence's TvT has no running-event
/// guard: a second start cancels every timer, clears the lists (the old
/// participants keep their flags) and spawns another manager.
pub(crate) fn event_start(world: &mut World) -> bool {
    world.events.tvt.phase = TvtPhase::Participating;
    world.events.tvt.ever_started = true;
    world.events.active = Some(NAME);
    cancel_timers(world);
    world.events.tvt.player_list.clear();
    world.events.tvt.scores.clear();
    world.events.tvt.blue_team.clear();
    world.events.tvt.red_team.clear();

    let despawn_ms = REGISTRATION_TIME_MIN * 60_000;
    world.events.tvt.manager_oid =
        crate::game_loop::quests::add_spawn(world, MANAGER, MANAGER_SPAWN, false, despawn_ms, 0);
    start_timer(world, "TeleportToArena", despawn_ms);

    helpers::announce_to_all_online(
        world,
        &format!("TvT Event: Registration opened for {REGISTRATION_TIME_MIN} minutes."),
    );
    helpers::announce_to_all_online(
        world,
        "TvT Event: You can register at Giran TvT Event Manager.",
    );
    for warn in arena::REGISTRATION_WARNINGS {
        if REGISTRATION_TIME_MIN > warn {
            let timer = arena::registration_warn_timer(warn);
            start_timer(world, timer, (REGISTRATION_TIME_MIN - warn) * 60_000);
        }
    }
    true
}

/// Java `TvT.eventStop()`, unguarded like Java's: after any earlier start it
/// runs again over the last roster and announces the cancel. Before the first
/// start Java throws on the missing manager, so nothing happens (the port
/// answers `false`).
pub(crate) fn event_stop(world: &mut World) -> bool {
    if !world.events.tvt.ever_started {
        return false;
    }
    let started = world.events.tvt.phase == TvtPhase::Started;
    despawn_manager(world);
    cancel_timers(world);
    for player in world.events.tvt.player_list.clone() {
        set_team(world, player, TEAM_NONE);
        set_registered(world, player, false);
        set_on_event(world, player, false);
        set_frozen(world, player, false);
        if started {
            hide_time_left(world, player);
        }
    }
    if let Some(instance_id) = world.events.tvt.world_id.take() {
        if started {
            arena::broadcast_scoreboard(
                world,
                instance_id,
                sp::PVP_MATCH_FINISH,
                &world.events.tvt.scores,
            );
        }
        instances::destroy(world, instance_id);
    }
    helpers::announce_to_all_online(world, "TvT Event: Event was canceled.");
    world.events.tvt.phase = TvtPhase::Inactive;
    world.events.active = None;
    true
}

// ---------------------------------------------------------------------------
// Timers (`onEvent` with no player)
// ---------------------------------------------------------------------------

/// A global `startQuestTimer` fired. `EndFight` and the `"10"`..`"1"`
/// countdown run under the countdown token, which `manageForfeit` cancels on
/// its own.
pub(crate) fn on_timer(world: &mut World, timer: &str, seq: u64) {
    let countdown = timer == "EndFight" || arena::COUNTDOWN.contains(&timer);
    let live = if countdown {
        world.events.tvt.countdown_seq
    } else {
        world.events.tvt.timer_seq
    };
    // `onEvent` opens with "not participating, starting or started".
    if seq != live || !world.events.tvt.is_active() {
        return;
    }
    match timer {
        "TeleportToArena" => teleport_to_arena(world),
        "StartFight" => start_fight(world),
        "EndFight" => end_fight(world),
        "ScoreBoard" => score_board(world),
        "TeleportOut" => teleport_out(world),
        _ => {
            if let Some(warn) = timer.strip_prefix("RegistrationWarn:") {
                helpers::announce_to_all_online(
                    world,
                    &format!("TvT Event: Registration opened for {warn} minutes."),
                );
            } else if let Some(instance_id) = world.events.tvt.world_id {
                broadcast_screen(world, instance_id, timer, 4, false);
            }
        }
    }
}

/// A player-bound `startQuestTimer` fired.
pub(crate) fn on_player_timer(world: &mut World, timer: &str, player: i32, seq: u64) {
    if !world.events.tvt.is_active() {
        return;
    }
    match timer {
        "ResurrectPlayer" if seq == world.events.tvt.timer_seq => resurrect_player(world, player),
        "KickPlayer" | "KickPlayerWarning"
            if world.events.tvt.inactivity_seq.get(&player) == Some(&seq) =>
        {
            kick_player(world, player, timer == "KickPlayerWarning");
        }
        _ => {}
    }
}

/// Java `TvT.onEvent("TeleportToArena")`: registration closed. Prune offline
/// registrants, then either stand up the arena or cancel for too few players.
pub(crate) fn teleport_to_arena(world: &mut World) {
    world.events.tvt.phase = TvtPhase::Starting;
    world.events.tvt.forfeit = false;
    prune_offline(world);

    if world.events.tvt.player_list.len() < MINIMUM_PARTICIPANT_COUNT {
        helpers::announce_to_all_online(
            world,
            "TvT Event: Event was canceled, not enough participants.",
        );
        clear_registrations(world);
        world.events.tvt.phase = TvtPhase::Inactive;
        world.events.active = None;
        return;
    }

    let Some(instance_id) = instances::create_from_template(world, INSTANCE_ID, 0) else {
        warn!("TvT: instance template {INSTANCE_ID} is missing.");
        return;
    };
    world.events.tvt.world_id = Some(instance_id);
    // `PVP_WORLD.getDoors().forEach(Door::closeMe)`.
    for door_id in [BLUE_DOOR_ID, RED_DOOR_ID] {
        instances::open_close_door(world, instance_id, door_id, false);
    }

    // Shuffle, then alternate from a random side (`getRandomBoolean`), so an
    // odd player lands on that side.
    let mut roster = world.events.tvt.player_list.clone();
    rnd::shuffle(&mut roster);
    world.events.tvt.player_list = roster.clone();
    let mut to_blue = rnd::chance(50.0);
    for player in roster {
        set_on_event(world, player, true);
        set_registered(world, player, false);
        let (team, spawn) = if to_blue {
            world.events.tvt.blue_team.push(player);
            (TEAM_BLUE, BLUE_SPAWN)
        } else {
            world.events.tvt.red_team.push(player);
            (TEAM_RED, RED_SPAWN)
        };
        arena::leave_party(world, player);
        instances::enter_at(world, player, instance_id, Some(spawn));
        set_team(world, player, team);
        to_blue = !to_blue;
        // (`addDeathListener` is the port's `on_player_death` hook in
        // `death::player_do_die`; the logout listener is `on_player_logout`.)
    }

    // "Make Blue CC." / "Make Red CC.".
    let (blue, red) = (
        world.events.tvt.blue_team.clone(),
        world.events.tvt.red_team.clone(),
    );
    group_team(world, &blue);
    group_team(world, &red);

    // The two arena buffers (the manager reused), for `WAIT_TIME + FIGHT_TIME`.
    let buffer_ms = (WAIT_TIME_MIN + FIGHT_TIME_MIN) * 60_000;
    world.events.tvt.arena_managers = [BLUE_BUFFER, RED_BUFFER]
        .into_iter()
        .filter_map(|loc| {
            crate::game_loop::quests::add_spawn(world, MANAGER, loc, false, buffer_ms, instance_id)
        })
        .collect();

    world.events.tvt.blue_score = 0;
    world.events.tvt.red_score = 0;
    arena::broadcast_scoreboard(
        world,
        instance_id,
        sp::PVP_MATCH_INITIALIZE,
        &world.events.tvt.scores,
    );

    let wait_ms = WAIT_TIME_MIN * 60_000;
    schedule_countdown(world, wait_ms, 5);
    start_timer(world, "StartFight", wait_ms);
}

/// Java `TvT.onEvent("StartFight")`: open the arena doors, show everyone the
/// fight clock, and start the fight.
pub(crate) fn start_fight(world: &mut World) {
    world.events.tvt.phase = TvtPhase::Started;
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    instances::open_close_door(world, instance_id, BLUE_DOOR_ID, true);
    instances::open_close_door(world, instance_id, RED_DOOR_ID, true);
    let fight_secs = (FIGHT_TIME_MIN * 60) as i32;
    for player in world.events.tvt.player_list.clone() {
        let pkt = sp::ex_send_ui_event(player, false, false, fight_secs, 10, TIME_LEFT);
        helpers::send_to_player(world, player, pkt);
    }
    broadcast_screen(world, instance_id, "The fight has began!", 5, true);
    let fight_ms = FIGHT_TIME_MIN * 60_000;
    schedule_countdown(world, fight_ms, 10);
    start_countdown_timer(world, "EndFight", fight_ms);
}

/// Java's `startQuestTimer("<n>", <phase end> - n * 1000)` chain.
fn schedule_countdown(world: &mut World, phase_end_ms: u64, from: usize) {
    for n in (1..=from).rev() {
        start_countdown_timer(
            world,
            arena::COUNTDOWN[n - 1],
            phase_end_ms - n as u64 * 1000,
        );
    }
}

/// Java `TvT.onEvent("EndFight")`: close the doors, freeze and revive the
/// participants, resolve the winner (a forfeit first), then arm the scoreboard
/// (3.5 s) and teleport-out (7 s).
pub(crate) fn end_fight(world: &mut World) {
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    instances::open_close_door(world, instance_id, BLUE_DOOR_ID, false);
    instances::open_close_door(world, instance_id, RED_DOOR_ID, false);
    let roster = world.events.tvt.player_list.clone();
    for &player in &roster {
        set_frozen(world, player, true);
    }
    for &player in &roster {
        if helpers::is_dead(world, player) {
            crate::game_loop::death::do_revive(world, player);
        }
    }

    let (blue, red) = (world.events.tvt.blue_score, world.events.tvt.red_score);
    if world.events.tvt.forfeit {
        let red_wins =
            world.events.tvt.blue_team.is_empty() && !world.events.tvt.red_team.is_empty();
        let (team, label) = if red_wins {
            (TEAM_RED, "Red")
        } else {
            (TEAM_BLUE, "Blue")
        };
        let text = format!("Team {label} won the event by forfeit!");
        broadcast_screen(world, instance_id, &text, 7, true);
        reward_team(world, team);
    } else if blue > red {
        broadcast_screen(world, instance_id, "Team Blue won the event!", 7, true);
        reward_team(world, TEAM_BLUE);
    } else if red > blue {
        broadcast_screen(world, instance_id, "Team Red won the event!", 7, true);
        reward_team(world, TEAM_RED);
    } else {
        broadcast_screen(world, instance_id, "The event ended with a tie!", 7, true);
        for &player in &roster {
            broadcast_social(world, player, SOCIAL_TIE);
        }
    }

    start_timer(world, "ScoreBoard", 3500);
    start_timer(world, "TeleportOut", 7000);
}

/// Java `TvT.onEvent("ScoreBoard")`: the final scoreboard, and the fight clock
/// is "removed" (Java resends it with no time, still `isHide = false`).
pub(crate) fn score_board(world: &mut World) {
    if let Some(instance_id) = world.events.tvt.world_id {
        arena::broadcast_scoreboard(
            world,
            instance_id,
            sp::PVP_MATCH_FINISH,
            &world.events.tvt.scores,
        );
    }
    for player in world.events.tvt.player_list.clone() {
        hide_time_left(world, player);
    }
}

/// Java `TvT.onEvent("TeleportOut")`: clear the participants' event state,
/// destroy the arena (ousting everyone to their ORIGIN return location), then
/// thaw them. The roster is kept until the next start, as in Java.
pub(crate) fn teleport_out(world: &mut World) {
    world.events.tvt.forfeit = false;
    let roster = world.events.tvt.player_list.clone();
    for &player in &roster {
        set_team(world, player, TEAM_NONE);
        set_on_event(world, player, false);
        arena::leave_party(world, player);
    }
    if let Some(instance_id) = world.events.tvt.world_id.take() {
        instances::destroy(world, instance_id);
    }
    for &player in &roster {
        set_frozen(world, player, false);
    }
    world.events.tvt.arena_managers.clear();
    world.events.tvt.phase = TvtPhase::Inactive;
    world.events.active = None;
}

/// Give every still-present member of the winning team the firework flourish,
/// the cheer social action, and the adena reward (Java's `EndFight` winner loop,
/// which skips anyone no longer in `PVP_WORLD`).
fn reward_team(world: &mut World, team: u8) {
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    let members = if team == TEAM_BLUE {
        world.events.tvt.blue_team.clone()
    } else {
        world.events.tvt.red_team.clone()
    };
    for player in members {
        if helpers::instance_of(world, player) != instance_id {
            continue;
        }
        firework(world, player);
        broadcast_social(world, player, SOCIAL_WIN);
        if let Some(cid) = helpers::client_for_player(world, player) {
            inventory::give_item_with_earned_message(
                world,
                cid,
                player,
                crate::data::item_data::ADENA_ID,
                REWARD_ADENA,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Scoring & respawn (Java `onPlayerDeath` + `"ResurrectPlayer"`)
// ---------------------------------------------------------------------------

/// The death listener a participant carries from `TeleportToArena` until
/// `TeleportOut` or a kick. A cross-team kill scores for the killer's side;
/// the victim is queued for a timed respawn. `killer` is the acting player
/// (Java's `getAttacker().asPlayer()`): a kill by anything else throws in Java
/// at `killer.getTeam()`, so there is no respawn either.
pub(crate) fn on_player_death(world: &mut World, victim: i32, killer: i32) {
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    if !world.events.tvt.is_active() || !world.events.tvt.player_list.contains(&victim) {
        return;
    }
    if world.objects.get_component::<Player>(&killer).is_none() {
        return;
    }
    let scored = match (team_of(world, killer), team_of(world, victim)) {
        (TEAM_BLUE, TEAM_RED) => {
            world.events.tvt.blue_score += 1;
            true
        }
        (TEAM_RED, TEAM_BLUE) => {
            world.events.tvt.red_score += 1;
            true
        }
        _ => false,
    };
    if scored {
        // `PLAYER_SCORES.get(killer) + 1` throws for a killer with no score.
        let Some(score) = world.events.tvt.scores.get_mut(&killer) else {
            return;
        };
        *score += 1;
        broadcast_score_message(world, instance_id);
        arena::broadcast_scoreboard(
            world,
            instance_id,
            sp::PVP_MATCH_UPDATE,
            &world.events.tvt.scores,
        );
    }
    let seq = world.events.tvt.timer_seq;
    super::schedule_player_timer(world, NAME, "ResurrectPlayer", victim, 10_000, seq);
}

/// `ResurrectPlayer`: still dead and still on the event, back at the team
/// spawn behind Ghost Walking, and the inactivity clock re-armed.
pub(crate) fn resurrect_player(world: &mut World, player: i32) {
    if !is_on_event(world, player) || !helpers::is_dead(world, player) {
        return;
    }
    let spawn = if world.events.tvt.blue_team.contains(&player) {
        BLUE_SPAWN
    } else if world.events.tvt.red_team.contains(&player) {
        RED_SPAWN
    } else {
        return;
    };
    teleport_player(world, player, spawn.0, spawn.1, spawn.2);
    crate::game_loop::death::do_revive(world, player);
    if let Some(skill) = skills::skill_by_id(world, GHOST_WALKING, 1) {
        skills::effects::apply_skill_effects(world, player, player, &skill);
    }
    reset_activity_timers(world, player);
}

/// Java's `player.isOnEvent() && !player.isOnSoloEvent() && (player.getTeam() == target.getTeam())`
/// — two players on the **same** event team. A Deathmatch (solo) participant
/// has no team-mates.
pub(crate) fn same_team(world: &World, a: i32, b: i32) -> bool {
    let solo = world
        .objects
        .get_component::<Player>(&a)
        .is_some_and(|p| p.on_solo_event);
    is_on_event(world, a) && !solo && team_of(world, a) == team_of(world, b)
}

fn team_of(world: &World, player: i32) -> u8 {
    world
        .objects
        .get_component::<Player>(&player)
        .map_or(TEAM_NONE, |p| p.team)
}

/// Java `broadcastScoreMessage()`: "Blue: X - Red: Y" bottom-right for 15 s.
fn broadcast_score_message(world: &World, instance_id: i32) {
    let text = format!(
        "Blue: {} - Red: {}",
        world.events.tvt.blue_score, world.events.tvt.red_score
    );
    let pkt = sp::ex_show_screen_message_styled(&text, BOTTOM_RIGHT, 15_000, 0, true, false);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

// ---------------------------------------------------------------------------
// Forfeit & logout (Java `onPlayerLogout` + `manageForfeit`)
// ---------------------------------------------------------------------------

/// The logout listener a registrant carries from `Participate`: drop them from
/// every list; if that empties exactly one team, forfeit.
pub(crate) fn on_player_logout(world: &mut World, player: i32) {
    if world.events.active.is_none() || !world.events.tvt.player_list.contains(&player) {
        return;
    }
    world.events.tvt.player_list.retain(|&p| p != player);
    world.events.tvt.scores.remove(&player);
    world.events.tvt.blue_team.retain(|&p| p != player);
    world.events.tvt.red_team.retain(|&p| p != player);
    if world.events.tvt.phase == TvtPhase::Started {
        hide_time_left(world, player);
    }
    if world.events.tvt.blue_team.is_empty() != world.events.tvt.red_team.is_empty() {
        manage_forfeit(world);
    }
}

/// Java `manageForfeit`: cancel the countdown and `EndFight`, and end the
/// match in 10 s for the surviving team.
fn manage_forfeit(world: &mut World) {
    world.events.tvt.forfeit = true;
    world.events.tvt.countdown_seq = world.next_request_seq();
    start_countdown_timer(world, "EndFight", 10_000);
    if let Some(instance_id) = world.events.tvt.world_id {
        broadcast_screen(world, instance_id, "Enemy team forfeit!", 7, true);
    }
}

// ---------------------------------------------------------------------------
// Manager talk flow (Java `onFirstTalk` / `onEvent`)
// ---------------------------------------------------------------------------

/// Java `TvT.onFirstTalk(npc, player)`.
pub(crate) fn on_manager_first_talk(world: &World, player: i32, npc: i32) -> Option<String> {
    if !world.events.tvt.is_active() {
        return None;
    }
    if world.events.tvt.player_list.contains(&player) {
        if helpers::instance_of(world, npc) != 0 {
            return Some("manager-buffheal.html".to_string());
        }
        return Some(count_page(world, player, "manager-cancel.html"));
    }
    Some(count_page(world, player, "manager-register.html"))
}

// ---------------------------------------------------------------------------
// Headquarters zones — Java `onEnterZone` / `onExitZone`
// ---------------------------------------------------------------------------

/// Java `INACTIVITY_TIME`.
const INACTIVITY_TIME_MIN: u64 = 2;

/// Java `TvT.onEnterZone`/`onExitZone` for `colosseum_peace1|2`, fired from
/// [`crate::game_loop::space::zones::revalidate_zone`] when the named zone changes.
///
/// - Walking into the **enemy** headquarters bounces you back to your own spawn
///   with a screen message ("Entering the enemy headquarters is prohibited!").
/// - Standing in **your own** starts the inactivity clock; leaving cancels it
///   and strips Ghost Walking.
pub(crate) fn on_hq_zone_change(world: &mut World, player: i32, from: u8, to: u8) {
    if !is_on_event(world, player) {
        return;
    }
    if from != 0 && to == 0 {
        world.events.tvt.inactivity_seq.remove(&player);
        skills::effects::expire_buffs_where(world, player, |_, b| b.skill_id == GHOST_WALKING);
        return;
    }
    if to == 0 {
        return;
    }
    let team = team_of(world, player);
    if team == TEAM_NONE {
        return;
    }
    if to != team {
        let spawn = if team == TEAM_BLUE {
            BLUE_SPAWN
        } else {
            RED_SPAWN
        };
        teleport_player(world, player, spawn.0, spawn.1, spawn.2);
        send_screen(
            world,
            player,
            "Entering the enemy headquarters is prohibited!",
            10,
        );
        return;
    }
    reset_activity_timers(world, player);
}

/// Java `resetActivityTimers`: re-arm the `KickPlayer` pair, longer by
/// `WAIT_TIME` until the fight has started.
pub(crate) fn reset_activity_timers(world: &mut World, player: i32) {
    let seq = world.next_request_seq();
    world.events.tvt.inactivity_seq.insert(player, seq);
    let warmup = if world.events.tvt.phase == TvtPhase::Started {
        0
    } else {
        WAIT_TIME_MIN * 60_000
    };
    let kick_ms = INACTIVITY_TIME_MIN * 60_000 + warmup;
    let warn_ms = (INACTIVITY_TIME_MIN / 2) * 60_000 + warmup;
    super::schedule_player_timer(world, NAME, "KickPlayer", player, kick_ms, seq);
    super::schedule_player_timer(world, NAME, "KickPlayerWarning", player, warn_ms, seq);
}

/// `KickPlayer<oid>` / `KickPlayerWarning<oid>`, for a player still inside the
/// arena.
fn kick_player(world: &mut World, player: i32, warning: bool) {
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    if helpers::instance_of(world, player) != instance_id {
        return;
    }
    if warning {
        send_screen(world, player, "You have been marked as inactive!", 10);
        return;
    }
    let name = helpers::player_name_or_empty(world, player);
    set_team(world, player, TEAM_NONE);
    instances::exit(world, player);
    world.events.tvt.player_list.retain(|&p| p != player);
    world.events.tvt.scores.remove(&player);
    world.events.tvt.blue_team.retain(|&p| p != player);
    world.events.tvt.red_team.retain(|&p| p != player);
    set_on_event(world, player, false);
    send_player_message(world, player, "You have been kicked for been inactive.");
    if world.events.tvt.blue_team.is_empty() != world.events.tvt.red_team.is_empty() {
        manage_forfeit(world);
    } else {
        broadcast_screen(
            world,
            instance_id,
            &format!("Player {name} was kicked for been inactive!"),
            7,
            true,
        );
    }
    hide_time_left(world, player);
    let mut rows: Vec<(String, i32)> = Vec::new();
    for (&oid, &score) in &world.events.tvt.scores {
        if let Some(p) = world.objects.get_component::<Player>(&oid) {
            rows.push((p.name.clone(), score));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    let refs: Vec<(&str, i32)> = rows.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    helpers::send_to_player(
        world,
        player,
        sp::ex_pvp_match_cc_record(sp::PVP_MATCH_FINISH, &refs),
    );
}

/// Java's `ExSendUIEvent(player, false, false, 0, 0, TIME_LEFT)` — the fight
/// clock reset to nothing (Java never sets `isHide`).
fn hide_time_left(world: &World, player: i32) {
    helpers::send_to_player(
        world,
        player,
        sp::ex_send_ui_event(player, false, false, 0, 0, TIME_LEFT),
    );
}

/// `startQuestTimer(name, delay, null, null)` under the event's token.
fn start_timer(world: &mut World, timer: &'static str, delay_ms: u64) {
    let seq = world.events.tvt.timer_seq;
    arm(world, timer, delay_ms, seq);
}

/// A timer `manageForfeit` can cancel (`EndFight`, `"10"`..`"1"`).
fn start_countdown_timer(world: &mut World, timer: &'static str, delay_ms: u64) {
    let seq = world.events.tvt.countdown_seq;
    arm(world, timer, delay_ms, seq);
}

fn arm(world: &mut World, timer: &'static str, delay_ms: u64, seq: u64) {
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
    world.events.tvt.timer_seq = world.next_request_seq();
    world.events.tvt.countdown_seq = world.next_request_seq();
    world.events.tvt.inactivity_seq.clear();
}

/// Java `TvT.onEvent(event, npc, player)` for the manager's bypass buttons.
pub(crate) fn on_manager_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    event: &str,
) -> Option<String> {
    if !world.events.tvt.is_active() {
        return None;
    }
    match event {
        "Participate" => {
            let roster = world.events.tvt.player_list.clone();
            let levels = (MINIMUM_PARTICIPANT_LEVEL, MAXIMUM_PARTICIPANT_LEVEL);
            if arena::can_register(
                world,
                client_id,
                player,
                &roster,
                levels,
                MAXIMUM_PARTICIPANT_COUNT,
            ) {
                // `AntiFeedManager.tryAddPlayer(L2EVENT_ID, player, max)` — the
                // dualbox cap, with its own refusal page.
                if !arena::ip_slot_available(world, player, &roster) {
                    return Some("registration-ip.html".to_string());
                }
                world.events.tvt.player_list.push(player);
                world.events.tvt.scores.insert(player, 0);
                set_registered(world, player, true);
                // (`addLogoutListener` — the port hooks every disconnect
                // through `on_player_logout` instead of per-player listeners.)
                Some("registration-success.html".to_string())
            } else {
                Some("registration-failed.html".to_string())
            }
        }
        "CancelParticipation" => {
            // Java: can't cancel once inside the fight.
            if is_on_event(world, player) {
                return None;
            }
            world.events.tvt.player_list.retain(|&p| p != player);
            world.events.tvt.scores.remove(&player);
            set_registered(world, player, false);
            Some("registration-canceled.html".to_string())
        }
        "BuffHeal" => arena::buff_heal(world, player),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Registration eligibility (Java `canRegister`)
// ---------------------------------------------------------------------------

/// Java's per-team grouping in `StartFight`: parties of `PARTY_MEMBER_COUNT`
/// (7) under FINDERS_KEEPERS, and — when the team is bigger than one party —
/// a command channel formed around the first party with every later party
/// added to it.
fn group_team(world: &mut World, team: &[i32]) {
    /// Java `PARTY_MEMBER_COUNT`.
    const PARTY_MEMBER_COUNT: usize = 7;
    if team.len() < 2 {
        return;
    }
    let mut cc_id: Option<u32> = None;
    let mut current_party: Option<u32> = None;
    for (i, &member) in team.iter().enumerate() {
        if i % PARTY_MEMBER_COUNT == 0 {
            let party_id = world.next_party_id;
            world.next_party_id += 1;
            let seq = world.next_request_seq();
            world.parties.insert(
                party_id,
                crate::model::party::Party::new(
                    member,
                    crate::model::party::LootRule::FindersKeepers,
                    seq,
                ),
            );
            world.objects.add_components(
                &member,
                crate::model::components::social::PartyRef(party_id),
            );
            current_party = Some(party_id);
            if team.len() > PARTY_MEMBER_COUNT {
                match cc_id {
                    None => {
                        cc_id = Some(crate::game_loop::party::command_channel::create_channel(
                            world, member, party_id,
                        ));
                    }
                    Some(cc) => {
                        crate::game_loop::party::command_channel::add_party_to_channel(
                            world, cc, party_id,
                        );
                    }
                }
            }
        } else if let Some(pid) = current_party {
            crate::game_loop::party::add_party_member(world, pid, member);
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn set_team(world: &mut World, player: i32, team: u8) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.team = team;
    }
}

/// The winner's firework flourish (Java `broadcastPacket(new MagicSkillUse(...))`).
fn firework(world: &World, player: i32) {
    let Some(pos) = maybe_position(world, player) else {
        return;
    };
    let src = (player, pos.x, pos.y, pos.z);
    let pkt = sp::magic_skill_use_raw(src, src, FIREWORK_SKILL, 1, 500);
    broadcast::broadcast_including_self(world, player, &pkt);
}

/// A player's `SocialAction` to everyone who can see them (Java
/// `broadcastSocialAction`).
fn broadcast_social(world: &World, player: i32, action: i32) {
    let pkt = sp::social_action(player, action);
    broadcast::broadcast_including_self(world, player, &pkt);
}

/// Drop the registration flag on every current registrant (Java's
/// `participant.setRegisteredOnEvent(false)` cleanup loops).
fn clear_registrations(world: &mut World) {
    for player in world.events.tvt.player_list.clone() {
        set_registered(world, player, false);
    }
}

/// Remove registrants who logged out during the window (Java's offline sweep at
/// the top of `TeleportToArena`).
fn prune_offline(world: &mut World) {
    for p in arena::offline(world, &world.events.tvt.player_list) {
        world.events.tvt.player_list.retain(|&x| x != p);
        world.events.tvt.scores.remove(&p);
    }
}

/// `MANAGER_NPC_INSTANCE.deleteMe()` — a no-op once its own despawn has run.
fn despawn_manager(world: &mut World) {
    let Some(oid) = world.events.tvt.manager_oid.take() else {
        return;
    };
    if crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.id == MANAGER) {
        despawn_npc_by_oid(world, oid);
    }
}

/// Load a manager page and substitute `%player_numbers%` (Java builds these two
/// via `html.replace`). Returned content starts with `<html>`, so the quest
/// framework renders it inline.
fn count_page(world: &World, viewer_oid: i32, file: &str) -> String {
    let count = world.events.tvt.player_list.len();
    arena::count_page(world, viewer_oid, HTML_DIR, file, count)
}
