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
//! The engine is shared with Capture the Flag (`CaptureTheFlag/CtF.java`,
//! a copy of this script): every function takes the [`TeamEvent`] it runs
//! for ([`TVT`] or [`super::ctf::CTF`]) and works on that event's state. The
//! copy's additions live in [`super::ctf`]. Shared with Deathmatch through
//! [`super::arena`].

use crate::game_loop::character::inventory;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};

use super::arena::{
    self, broadcast_screen, is_on_event, send_screen, set_frozen, set_on_event, set_registered,
};

use commons::util::rnd;
use tracing::warn;

use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::despawn_npc_by_oid;
use crate::game_loop::space::instances;
use crate::model::Player;
use crate::model::event::{TeamPhase, TeamState};
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// What sets one team event apart from the other: Java's two scripts are
/// one file copied, and these are the lines the copy changed.
pub(crate) struct TeamEvent {
    /// The script name: the registry key, the html buttons' `bypass -h
    /// Script <name> <event>` target, and the "<name> Event:" announcement
    /// prefix.
    pub(crate) name: &'static str,
    /// The Giran event-manager NPC (Java `MANAGER`).
    pub(crate) manager: i32,
    /// `data/scripts/custom/events/<dir>` of the pages.
    pub(crate) html_dir: &'static str,
    /// The arena instance template (Java `INSTANCE_ID`).
    pub(crate) instance_id: i32,
    /// Where each team arrives and respawns (Java `BLUE_SPAWN_LOC` /
    /// `RED_SPAWN_LOC`).
    pub(crate) blue_spawn: TeamSpawn,
    pub(crate) red_spawn: TeamSpawn,
    /// The `StartFight` banner.
    pub(crate) fight_text: &'static str,
    /// How long "Entering the enemy headquarters is prohibited!" stays up.
    pub(crate) hq_bounce_secs: i32,
    /// Capture the Flag: flags and carriers, see [`super::ctf`].
    pub(crate) flags: bool,
}

/// A team's arrival point.
pub(crate) enum TeamSpawn {
    /// A fixed `Location`.
    Fixed((i32, i32, i32)),
    /// `ZoneForm.getRandomPoint()` of the named zone.
    Zone(&'static str),
}

/// Team vs Team (Java `custom/events/TeamVsTeam/TvT.java`).
pub(crate) static TVT: TeamEvent = TeamEvent {
    name: NAME,
    manager: MANAGER,
    html_dir: "TeamVsTeam",
    instance_id: 3049,
    blue_spawn: TeamSpawn::Fixed((147447, 46722, -3416)),
    red_spawn: TeamSpawn::Fixed((151536, 46722, -3416)),
    fight_text: "The fight has began!",
    hq_bounce_secs: 10,
    flags: false,
};

/// TvT's script name.
pub(crate) const NAME: &str = "TvT";

/// TvT's Giran event-manager NPC.
pub(crate) const MANAGER: i32 = 70010;

/// Java `MANAGER_SPAWN_LOC` (both events).
const MANAGER_SPAWN: (i32, i32, i32, i32) = (83425, 148585, -3406, 32938);
/// `NpcStringId.TIME_LEFT`, the fight clock's caption.
const TIME_LEFT: i32 = 1811302;

// Java `Settings`.
const REGISTRATION_TIME_MIN: u64 = 10;
pub(crate) const WAIT_TIME_MIN: u64 = 1;
pub(crate) const FIGHT_TIME_MIN: u64 = 20;
const MINIMUM_PARTICIPANT_LEVEL: i32 = 76;
const MAXIMUM_PARTICIPANT_LEVEL: i32 = 200;
const MINIMUM_PARTICIPANT_COUNT: usize = 4;
const MAXIMUM_PARTICIPANT_COUNT: usize = 24; // Scoreboard has 25 slots.

// The coliseum doors.
const BLUE_DOOR_ID: i32 = 24190002;
const RED_DOOR_ID: i32 = 24190003;
// Buffer NPCs (the manager reused): `(x, y, z, heading)`.
const BLUE_BUFFER: (i32, i32, i32, i32) = (147450, 46913, -3400, 49000);
const RED_BUFFER: (i32, i32, i32, i32) = (151545, 46528, -3400, 16000);

// Java `Team` ordinals (`Creature._team` — 0 none / 1 blue / 2 red).
pub(crate) const TEAM_NONE: u8 = 0;
pub(crate) const TEAM_BLUE: u8 = 1;
pub(crate) const TEAM_RED: u8 = 2;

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

/// The event's statics.
pub(crate) fn tr<'a>(world: &'a World, ev: &TeamEvent) -> &'a TeamState {
    if ev.flags {
        &world.events.ctf
    } else {
        &world.events.tvt
    }
}

/// [`tr`], to change.
pub(crate) fn tm<'a>(world: &'a mut World, ev: &TeamEvent) -> &'a mut TeamState {
    if ev.flags {
        &mut world.events.ctf
    } else {
        &mut world.events.tvt
    }
}

/// `teleToLocation(<team>_SPAWN_LOC[.getRandomPoint()])`'s target.
pub(crate) fn team_spawn(world: &mut World, ev: &TeamEvent, blue: bool) -> Option<(i32, i32, i32)> {
    match if blue { &ev.blue_spawn } else { &ev.red_spawn } {
        TeamSpawn::Fixed(loc) => Some(*loc),
        TeamSpawn::Zone(zone) => arena::random_zone_point(world, zone),
    }
}

// ---------------------------------------------------------------------------
// Lifecycle (Java `eventStart` / `eventStop`)
// ---------------------------------------------------------------------------

/// Java `TvT.eventStart(eventMaker)`. Essence's TvT has no running-event
/// guard: a second start cancels every timer, clears the lists (the old
/// participants keep their flags) and spawns another manager.
pub(crate) fn event_start(world: &mut World, ev: &TeamEvent) -> bool {
    tm(world, ev).phase = TeamPhase::Participating;
    tm(world, ev).ever_started = true;
    world.events.active = Some(ev.name);
    cancel_timers(world, ev);
    tm(world, ev).player_list.clear();
    tm(world, ev).scores.clear();
    tm(world, ev).blue_team.clear();
    tm(world, ev).red_team.clear();

    let despawn_ms = REGISTRATION_TIME_MIN * 60_000;
    tm(world, ev).manager_oid =
        crate::game_loop::quests::add_spawn(world, ev.manager, MANAGER_SPAWN, false, despawn_ms, 0);
    start_timer(world, ev, "TeleportToArena", despawn_ms);

    helpers::announce_to_all_online(
        world,
        &format!(
            "{} Event: Registration opened for {REGISTRATION_TIME_MIN} minutes.",
            ev.name
        ),
    );
    helpers::announce_to_all_online(
        world,
        &format!(
            "{0} Event: You can register at Giran {0} Event Manager.",
            ev.name
        ),
    );
    for warn in arena::REGISTRATION_WARNINGS {
        if REGISTRATION_TIME_MIN > warn {
            let timer = arena::registration_warn_timer(warn);
            start_timer(world, ev, timer, (REGISTRATION_TIME_MIN - warn) * 60_000);
        }
    }
    true
}

/// Java `TvT.eventStop()`, unguarded like Java's: after any earlier start it
/// runs again over the last roster and announces the cancel. Before the first
/// start Java throws on the missing manager, so nothing happens (the port
/// answers `false`).
pub(crate) fn event_stop(world: &mut World, ev: &TeamEvent) -> bool {
    if !tr(world, ev).ever_started {
        return false;
    }
    let started = tr(world, ev).phase == TeamPhase::Started;
    despawn_manager(world, ev);
    cancel_timers(world, ev);
    if ev.flags {
        super::ctf::clear_flags(world);
    }
    for player in tr(world, ev).player_list.clone() {
        set_team(world, player, TEAM_NONE);
        set_registered(world, player, false);
        set_on_event(world, player, false);
        set_frozen(world, player, false);
        if started {
            hide_time_left(world, player);
        }
    }
    if let Some(instance_id) = tm(world, ev).world_id.take() {
        if started {
            arena::broadcast_scoreboard(
                world,
                instance_id,
                sp::PVP_MATCH_FINISH,
                &tr(world, ev).scores,
            );
        }
        instances::destroy(world, instance_id);
    }
    helpers::announce_to_all_online(world, &format!("{} Event: Event was canceled.", ev.name));
    tm(world, ev).phase = TeamPhase::Inactive;
    world.events.active = None;
    true
}

// ---------------------------------------------------------------------------
// Timers (`onEvent` with no player)
// ---------------------------------------------------------------------------

/// A global `startQuestTimer` fired. `EndFight` and the `"10"`..`"1"`
/// countdown run under the countdown token, which `manageForfeit` cancels on
/// its own.
pub(crate) fn on_timer(world: &mut World, ev: &TeamEvent, timer: &str, seq: u64) {
    let countdown = timer == "EndFight" || arena::COUNTDOWN.contains(&timer);
    let live = if countdown {
        tr(world, ev).countdown_seq
    } else {
        tr(world, ev).timer_seq
    };
    // `onEvent` opens with "not participating, starting or started".
    if seq != live || !tr(world, ev).is_active() {
        return;
    }
    match timer {
        "TeleportToArena" => teleport_to_arena(world, ev),
        "StartFight" => start_fight(world, ev),
        "EndFight" => end_fight(world, ev),
        "ScoreBoard" => score_board(world, ev),
        "TeleportOut" => teleport_out(world, ev),
        _ => {
            if let Some(warn) = timer.strip_prefix("RegistrationWarn:") {
                helpers::announce_to_all_online(
                    world,
                    &format!("{} Event: Registration opened for {warn} minutes.", ev.name),
                );
            } else if let Some(instance_id) = tr(world, ev).world_id {
                broadcast_screen(world, instance_id, timer, 4, false);
            }
        }
    }
}

/// A player-bound `startQuestTimer` fired.
pub(crate) fn on_player_timer(
    world: &mut World,
    ev: &TeamEvent,
    timer: &str,
    player: i32,
    seq: u64,
) {
    if ev.flags && super::ctf::on_message_timer(world, timer, player) {
        return;
    }
    if !tr(world, ev).is_active() {
        return;
    }
    match timer {
        "ResurrectPlayer" if seq == tm(world, ev).timer_seq => resurrect_player(world, ev, player),
        "KickPlayer" | "KickPlayerWarning"
            if tr(world, ev).inactivity_seq.get(&player) == Some(&seq) =>
        {
            kick_player(world, ev, player, timer == "KickPlayerWarning");
        }
        _ => {}
    }
}

/// Java `TvT.onEvent("TeleportToArena")`: registration closed. Prune offline
/// registrants, then either stand up the arena or cancel for too few players.
pub(crate) fn teleport_to_arena(world: &mut World, ev: &TeamEvent) {
    tm(world, ev).phase = TeamPhase::Starting;
    // CtF's copy dropped this reset; its `TEAM_FORFEIT` clears at
    // `TeleportOut` only.
    if !ev.flags {
        tm(world, ev).forfeit = false;
    }
    prune_offline(world, ev);

    if tr(world, ev).player_list.len() < MINIMUM_PARTICIPANT_COUNT {
        helpers::announce_to_all_online(
            world,
            &format!(
                "{} Event: Event was canceled, not enough participants.",
                ev.name
            ),
        );
        clear_registrations(world, ev);
        tm(world, ev).phase = TeamPhase::Inactive;
        world.events.active = None;
        return;
    }

    let Some(instance_id) = instances::create_from_template(world, ev.instance_id, 0) else {
        warn!(
            "{}: instance template {} is missing.",
            ev.name, ev.instance_id
        );
        return;
    };
    tm(world, ev).world_id = Some(instance_id);
    // `PVP_WORLD.getDoors().forEach(Door::closeMe)`.
    for door_id in [BLUE_DOOR_ID, RED_DOOR_ID] {
        instances::open_close_door(world, instance_id, door_id, false);
    }

    // Shuffle, then alternate from a random side (`getRandomBoolean`), so an
    // odd player lands on that side.
    let mut roster = tr(world, ev).player_list.clone();
    rnd::shuffle(&mut roster);
    tm(world, ev).player_list = roster.clone();
    let mut to_blue = rnd::chance(50.0);
    for player in roster {
        set_on_event(world, player, true);
        set_registered(world, player, false);
        let team = if to_blue {
            tm(world, ev).blue_team.push(player);
            TEAM_BLUE
        } else {
            tm(world, ev).red_team.push(player);
            TEAM_RED
        };
        arena::leave_party(world, player);
        let spawn = team_spawn(world, ev, to_blue);
        instances::enter_at(world, player, instance_id, spawn);
        set_team(world, player, team);
        to_blue = !to_blue;
        // (`addDeathListener` is the port's `on_player_death` hook in
        // `death::player_do_die`; the logout listener is `on_player_logout`.)
    }

    // "Make Blue CC." / "Make Red CC.".
    let (blue, red) = (
        tr(world, ev).blue_team.clone(),
        tr(world, ev).red_team.clone(),
    );
    group_team(world, &blue);
    group_team(world, &red);

    // The two arena buffers (the manager reused), for `WAIT_TIME + FIGHT_TIME`.
    let buffer_ms = (WAIT_TIME_MIN + FIGHT_TIME_MIN) * 60_000;
    tm(world, ev).arena_managers = [BLUE_BUFFER, RED_BUFFER]
        .into_iter()
        .filter_map(|loc| {
            crate::game_loop::quests::add_spawn(
                world,
                ev.manager,
                loc,
                false,
                buffer_ms,
                instance_id,
            )
        })
        .collect();

    tm(world, ev).blue_score = 0;
    tm(world, ev).red_score = 0;
    arena::broadcast_scoreboard(
        world,
        instance_id,
        sp::PVP_MATCH_INITIALIZE,
        &tr(world, ev).scores,
    );

    let wait_ms = WAIT_TIME_MIN * 60_000;
    schedule_countdown(world, ev, wait_ms, 5);
    start_timer(world, ev, "StartFight", wait_ms);
}

/// Java `TvT.onEvent("StartFight")`: open the arena doors, show everyone the
/// fight clock, and start the fight.
pub(crate) fn start_fight(world: &mut World, ev: &TeamEvent) {
    tm(world, ev).phase = TeamPhase::Started;
    let Some(instance_id) = tr(world, ev).world_id else {
        return;
    };
    instances::open_close_door(world, instance_id, BLUE_DOOR_ID, true);
    instances::open_close_door(world, instance_id, RED_DOOR_ID, true);
    if ev.flags {
        super::ctf::spawn_flags(world);
    }
    let fight_secs = (FIGHT_TIME_MIN * 60) as i32;
    for player in tr(world, ev).player_list.clone() {
        let pkt = sp::ex_send_ui_event(player, false, false, fight_secs, 10, TIME_LEFT);
        helpers::send_to_player(world, player, pkt);
    }
    broadcast_screen(world, instance_id, ev.fight_text, 5, true);
    let fight_ms = FIGHT_TIME_MIN * 60_000;
    schedule_countdown(world, ev, fight_ms, 10);
    start_countdown_timer(world, ev, "EndFight", fight_ms);
}

/// Java's `startQuestTimer("<n>", <phase end> - n * 1000)` chain.
fn schedule_countdown(world: &mut World, ev: &TeamEvent, phase_end_ms: u64, from: usize) {
    for n in (1..=from).rev() {
        start_countdown_timer(
            world,
            ev,
            arena::COUNTDOWN[n - 1],
            phase_end_ms - n as u64 * 1000,
        );
    }
}

/// Java `TvT.onEvent("EndFight")`: close the doors, freeze and revive the
/// participants, resolve the winner (a forfeit first), then arm the scoreboard
/// (3.5 s) and teleport-out (7 s).
pub(crate) fn end_fight(world: &mut World, ev: &TeamEvent) {
    let Some(instance_id) = tr(world, ev).world_id else {
        return;
    };
    instances::open_close_door(world, instance_id, BLUE_DOOR_ID, false);
    instances::open_close_door(world, instance_id, RED_DOOR_ID, false);
    if ev.flags {
        super::ctf::clear_flags(world);
    }
    let roster = tr(world, ev).player_list.clone();
    for &player in &roster {
        set_frozen(world, player, true);
    }
    for &player in &roster {
        if helpers::is_dead(world, player) {
            crate::game_loop::death::do_revive(world, player);
        }
    }

    let (blue, red) = (tr(world, ev).blue_score, tr(world, ev).red_score);
    if tr(world, ev).forfeit {
        let red_wins = tr(world, ev).blue_team.is_empty() && !tr(world, ev).red_team.is_empty();
        let (team, label) = if red_wins {
            (TEAM_RED, "Red")
        } else {
            (TEAM_BLUE, "Blue")
        };
        let text = format!("Team {label} won the event by forfeit!");
        broadcast_screen(world, instance_id, &text, 7, true);
        reward_team(world, ev, team);
    } else if blue > red {
        broadcast_screen(world, instance_id, "Team Blue won the event!", 7, true);
        reward_team(world, ev, TEAM_BLUE);
    } else if red > blue {
        broadcast_screen(world, instance_id, "Team Red won the event!", 7, true);
        reward_team(world, ev, TEAM_RED);
    } else {
        broadcast_screen(world, instance_id, "The event ended with a tie!", 7, true);
        for &player in &roster {
            broadcast_social(world, player, SOCIAL_TIE);
        }
    }

    start_timer(world, ev, "ScoreBoard", 3500);
    start_timer(world, ev, "TeleportOut", 7000);
}

/// Java `TvT.onEvent("ScoreBoard")`: the final scoreboard, and the fight clock
/// is "removed" (Java resends it with no time, still `isHide = false`).
pub(crate) fn score_board(world: &mut World, ev: &TeamEvent) {
    if let Some(instance_id) = tr(world, ev).world_id {
        arena::broadcast_scoreboard(
            world,
            instance_id,
            sp::PVP_MATCH_FINISH,
            &tr(world, ev).scores,
        );
    }
    for player in tr(world, ev).player_list.clone() {
        hide_time_left(world, player);
    }
}

/// Java `TvT.onEvent("TeleportOut")`: clear the participants' event state,
/// destroy the arena (ousting everyone to their ORIGIN return location), then
/// thaw them. The roster is kept until the next start, as in Java.
pub(crate) fn teleport_out(world: &mut World, ev: &TeamEvent) {
    tm(world, ev).forfeit = false;
    let roster = tr(world, ev).player_list.clone();
    for &player in &roster {
        set_team(world, player, TEAM_NONE);
        set_on_event(world, player, false);
        arena::leave_party(world, player);
    }
    if let Some(instance_id) = tm(world, ev).world_id.take() {
        instances::destroy(world, instance_id);
    }
    for &player in &roster {
        set_frozen(world, player, false);
    }
    tm(world, ev).arena_managers.clear();
    tm(world, ev).phase = TeamPhase::Inactive;
    world.events.active = None;
}

/// Give every still-present member of the winning team the firework flourish,
/// the cheer social action, and the adena reward (Java's `EndFight` winner loop,
/// which skips anyone no longer in `PVP_WORLD`).
fn reward_team(world: &mut World, ev: &TeamEvent, team: u8) {
    let Some(instance_id) = tr(world, ev).world_id else {
        return;
    };
    let members = if team == TEAM_BLUE {
        tr(world, ev).blue_team.clone()
    } else {
        tr(world, ev).red_team.clone()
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
pub(crate) fn on_player_death(world: &mut World, ev: &TeamEvent, victim: i32, killer: i32) {
    let Some(instance_id) = tr(world, ev).world_id else {
        return;
    };
    if !tr(world, ev).is_active() || !tr(world, ev).player_list.contains(&victim) {
        return;
    }
    if world.objects.get_component::<Player>(&killer).is_none() {
        return;
    }
    let killer_team = team_of(world, killer);
    let scored = matches!(
        (killer_team, team_of(world, victim)),
        (TEAM_BLUE, TEAM_RED) | (TEAM_RED, TEAM_BLUE)
    );
    if scored {
        // `PLAYER_SCORES.get(killer) + 1` throws for a killer with no score,
        // before anything else is counted.
        let Some(score) = tm(world, ev).scores.get_mut(&killer) else {
            return;
        };
        *score += 1;
        // CtF scores captures, not kills.
        if !ev.flags {
            if killer_team == TEAM_BLUE {
                tm(world, ev).blue_score += 1;
            } else {
                tm(world, ev).red_score += 1;
            }
            broadcast_score_message(world, ev, instance_id);
        }
        arena::broadcast_scoreboard(
            world,
            instance_id,
            sp::PVP_MATCH_UPDATE,
            &tr(world, ev).scores,
        );
        if ev.flags && killer_team == TEAM_RED {
            super::ctf::whisper_kill(world, killer, victim);
        }
    }
    if ev.flags {
        super::ctf::on_death(world, victim, killer);
    }
    let seq = tr(world, ev).timer_seq;
    super::schedule_player_timer(world, ev.name, "ResurrectPlayer", victim, 10_000, seq);
}

/// `ResurrectPlayer`: still dead and still on the event, back at the team
/// spawn behind Ghost Walking, and the inactivity clock re-armed.
pub(crate) fn resurrect_player(world: &mut World, ev: &TeamEvent, player: i32) {
    if !is_on_event(world, player) || !helpers::is_dead(world, player) {
        return;
    }
    let blue = if tr(world, ev).blue_team.contains(&player) {
        true
    } else if tr(world, ev).red_team.contains(&player) {
        false
    } else {
        return;
    };
    if let Some(spawn) = team_spawn(world, ev, blue) {
        teleport_player(world, player, spawn.0, spawn.1, spawn.2);
    }
    crate::game_loop::death::do_revive(world, player);
    if let Some(skill) = skills::skill_by_id(world, GHOST_WALKING, 1) {
        skills::effects::apply_skill_effects(world, player, player, &skill);
    }
    reset_activity_timers(world, ev, player);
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
pub(crate) fn broadcast_score_message(world: &World, ev: &TeamEvent, instance_id: i32) {
    let text = format!(
        "Blue: {} - Red: {}",
        tr(world, ev).blue_score,
        tr(world, ev).red_score
    );
    let pkt = sp::ex_show_screen_message_styled(&text, BOTTOM_RIGHT, 15_000, 0, true, false);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

// ---------------------------------------------------------------------------
// Forfeit & logout (Java `onPlayerLogout` + `manageForfeit`)
// ---------------------------------------------------------------------------

/// The logout listener a registrant carries from `Participate`: drop them from
/// every list; if that empties exactly one team, forfeit.
pub(crate) fn on_player_logout(world: &mut World, ev: &TeamEvent, player: i32) {
    if !tr(world, ev).is_active() || !tr(world, ev).player_list.contains(&player) {
        return;
    }
    tm(world, ev).player_list.retain(|&p| p != player);
    tm(world, ev).scores.remove(&player);
    tm(world, ev).blue_team.retain(|&p| p != player);
    tm(world, ev).red_team.retain(|&p| p != player);
    if ev.flags {
        super::ctf::on_logout(world, player);
    }
    if tr(world, ev).phase == TeamPhase::Started {
        hide_time_left(world, player);
    }
    if tr(world, ev).blue_team.is_empty() != tr(world, ev).red_team.is_empty() {
        manage_forfeit(world, ev);
    }
}

/// Java `manageForfeit`: cancel the countdown and `EndFight`, and end the
/// match in 10 s for the surviving team.
fn manage_forfeit(world: &mut World, ev: &TeamEvent) {
    tm(world, ev).forfeit = true;
    tm(world, ev).countdown_seq = world.next_request_seq();
    start_countdown_timer(world, ev, "EndFight", 10_000);
    if let Some(instance_id) = tr(world, ev).world_id {
        broadcast_screen(world, instance_id, "Enemy team forfeit!", 7, true);
    }
}

// ---------------------------------------------------------------------------
// Manager talk flow (Java `onFirstTalk` / `onEvent`)
// ---------------------------------------------------------------------------

/// Java `TvT.onFirstTalk(npc, player)`.
/// CtF's copy also answers its two flag NPCs, and only its manager buffs.
pub(crate) fn on_first_talk(
    world: &mut World,
    ev: &TeamEvent,
    player: i32,
    npc: i32,
) -> Option<String> {
    if !tr(world, ev).is_active() {
        return None;
    }
    if tr(world, ev).player_list.contains(&player) {
        let npc_id = crate::game_loop::npc::npc_template(world, npc).map_or(0, |t| t.id);
        if helpers::instance_of(world, npc) != 0 && (!ev.flags || npc_id == ev.manager) {
            return Some("manager-buffheal.html".to_string());
        }
        if ev.flags && super::ctf::is_flag_talk(world, npc, npc_id) {
            return super::ctf::on_flag_talk(world, player, npc);
        }
        return Some(count_page(world, ev, player, "manager-cancel.html"));
    }
    Some(count_page(world, ev, player, "manager-register.html"))
}

// ---------------------------------------------------------------------------
// Headquarters zones — Java `onEnterZone` / `onExitZone`
// ---------------------------------------------------------------------------

/// Java `INACTIVITY_TIME`.
const INACTIVITY_TIME_MIN: u64 = 2;

/// One script's `onEnterZone`/`onExitZone` for `colosseum_peace1|2`, fired
/// from [`crate::game_loop::space::zones::revalidate_zone`] when the named
/// zone changes. Both scripts listen on the same two zones and test only
/// `isOnEvent()`, so the zone hook runs both for every participant, whichever
/// event they are in.
///
/// - Leaving one cancels the script's inactivity clock and strips Ghost
///   Walking.
/// - Walking into the **enemy** headquarters bounces you back to your own spawn
///   with a screen message ("Entering the enemy headquarters is prohibited!").
/// - Standing in **your own** starts the inactivity clock.
/// - CtF: a carrier reaching the enemy headquarters returns the flag.
pub(crate) fn on_hq_zone_change(world: &mut World, ev: &TeamEvent, player: i32, from: u8, to: u8) {
    if !is_on_event(world, player) {
        return;
    }
    if from != 0 {
        tm(world, ev).inactivity_seq.remove(&player);
        skills::effects::expire_buffs_where(world, player, |_, b| b.skill_id == GHOST_WALKING);
    }
    if to == 0 {
        return;
    }
    let team = team_of(world, player);
    let enemy_hq = team != TEAM_NONE && to != team;
    if enemy_hq {
        if let Some(spawn) = team_spawn(world, ev, team == TEAM_BLUE) {
            teleport_player(world, player, spawn.0, spawn.1, spawn.2);
        }
        send_screen(
            world,
            player,
            "Entering the enemy headquarters is prohibited!",
            ev.hq_bounce_secs,
        );
    }
    if to == team {
        reset_activity_timers(world, ev, player);
    }
    if ev.flags && enemy_hq {
        super::ctf::on_enemy_hq(world, player);
    }
}

/// Java `resetActivityTimers`: re-arm the `KickPlayer` pair, longer by
/// `WAIT_TIME` until the fight has started.
pub(crate) fn reset_activity_timers(world: &mut World, ev: &TeamEvent, player: i32) {
    let seq = world.next_request_seq();
    tm(world, ev).inactivity_seq.insert(player, seq);
    let warmup = if tr(world, ev).phase == TeamPhase::Started {
        0
    } else {
        WAIT_TIME_MIN * 60_000
    };
    let kick_ms = INACTIVITY_TIME_MIN * 60_000 + warmup;
    let warn_ms = (INACTIVITY_TIME_MIN / 2) * 60_000 + warmup;
    super::schedule_player_timer(world, ev.name, "KickPlayer", player, kick_ms, seq);
    super::schedule_player_timer(world, ev.name, "KickPlayerWarning", player, warn_ms, seq);
}

/// `KickPlayer<oid>` / `KickPlayerWarning<oid>`, for a player still inside the
/// arena.
fn kick_player(world: &mut World, ev: &TeamEvent, player: i32, warning: bool) {
    let Some(instance_id) = tr(world, ev).world_id else {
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
    tm(world, ev).player_list.retain(|&p| p != player);
    tm(world, ev).scores.remove(&player);
    tm(world, ev).blue_team.retain(|&p| p != player);
    tm(world, ev).red_team.retain(|&p| p != player);
    set_on_event(world, player, false);
    crate::game_loop::helpers::send_message_to_player(
        world,
        player,
        "You have been kicked for been inactive.",
    );
    if tr(world, ev).blue_team.is_empty() != tr(world, ev).red_team.is_empty() {
        manage_forfeit(world, ev);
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
    for (&oid, &score) in &tr(world, ev).scores {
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
fn start_timer(world: &mut World, ev: &TeamEvent, timer: &'static str, delay_ms: u64) {
    let seq = tr(world, ev).timer_seq;
    arm(world, ev, timer, delay_ms, seq);
}

/// A timer `manageForfeit` can cancel (`EndFight`, `"10"`..`"1"`).
fn start_countdown_timer(world: &mut World, ev: &TeamEvent, timer: &'static str, delay_ms: u64) {
    let seq = tr(world, ev).countdown_seq;
    arm(world, ev, timer, delay_ms, seq);
}

fn arm(world: &mut World, ev: &TeamEvent, timer: &'static str, delay_ms: u64, seq: u64) {
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(delay_ms),
        ScheduledTask::EventTimer {
            event: ev.name,
            timer,
            seq,
        },
    );
}

/// Cancel every quest timer (Java walks `getQuestTimers()`).
fn cancel_timers(world: &mut World, ev: &TeamEvent) {
    tm(world, ev).timer_seq = world.next_request_seq();
    tm(world, ev).countdown_seq = world.next_request_seq();
    tm(world, ev).inactivity_seq.clear();
}

/// Java `TvT.onEvent(event, npc, player)` for the manager's bypass buttons.
pub(crate) fn on_manager_event(
    world: &mut World,
    ev: &TeamEvent,
    client_id: u32,
    player: i32,
    event: &str,
) -> Option<String> {
    if !tr(world, ev).is_active() {
        return None;
    }
    match event {
        "Participate" => {
            let roster = tr(world, ev).player_list.clone();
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
                tm(world, ev).player_list.push(player);
                tm(world, ev).scores.insert(player, 0);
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
            tm(world, ev).player_list.retain(|&p| p != player);
            tm(world, ev).scores.remove(&player);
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
fn clear_registrations(world: &mut World, ev: &TeamEvent) {
    for player in tr(world, ev).player_list.clone() {
        set_registered(world, player, false);
    }
}

/// Remove registrants who logged out during the window (Java's offline sweep at
/// the top of `TeleportToArena`).
fn prune_offline(world: &mut World, ev: &TeamEvent) {
    for p in arena::offline(world, &tr(world, ev).player_list) {
        tm(world, ev).player_list.retain(|&x| x != p);
        tm(world, ev).scores.remove(&p);
    }
}

/// `MANAGER_NPC_INSTANCE.deleteMe()` — a no-op once its own despawn has run.
fn despawn_manager(world: &mut World, ev: &TeamEvent) {
    let Some(oid) = tm(world, ev).manager_oid.take() else {
        return;
    };
    if crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.id == ev.manager) {
        despawn_npc_by_oid(world, oid);
    }
}

/// Load a manager page and substitute `%player_numbers%` (Java builds these two
/// via `html.replace`). Returned content starts with `<html>`, so the quest
/// framework renders it inline.
fn count_page(world: &World, ev: &TeamEvent, viewer_oid: i32, file: &str) -> String {
    let count = tr(world, ev).player_list.len();
    arena::count_page(world, viewer_oid, ev.html_dir, file, count)
}
