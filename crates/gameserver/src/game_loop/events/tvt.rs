use crate::game_loop::character::inventory;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;

use crate::game_loop::time::TICKS_PER_SECOND;
use tracing::warn;

use crate::game_loop::activities::fishing::is_fishing;
use crate::game_loop::client::user_commands::in_combat;
use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::{death::despawn_npc_by_oid, introduce_npc, spawn::spawn_npc_at};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::event::TvtPhase;
use network::server_packets as sp;

/// The script owning the manager is registered under this name too, so the html
/// `bypass -h Script TvT` buttons reach it.
pub(crate) const NAME: &str = "TvT";

pub(crate) const MANAGER: i32 = 70010;

const MANAGER_X: i32 = 83425;
const MANAGER_Y: i32 = 148_585;
const MANAGER_Z: i32 = -3406;
const MANAGER_HEADING: i32 = 32938;

const REGISTRATION_TIME_MIN: u64 = 10;
const WAIT_TIME_MIN: u64 = 1;
const FIGHT_TIME_MIN: u64 = 20;
const MINIMUM_PARTICIPANT_LEVEL: i32 = 85;
const MAXIMUM_PARTICIPANT_LEVEL: i32 = 200;
const MINIMUM_PARTICIPANT_COUNT: usize = 4;
const MAXIMUM_PARTICIPANT_COUNT: usize = 24; // Scoreboard has 25 slots.

const INSTANCE_ID: i32 = 3049;
const BLUE_DOOR_ID: i32 = 24_190_002;
const RED_DOOR_ID: i32 = 24_190_003;
const BLUE_SPAWN: (i32, i32, i32) = (147_447, 46722, -3416);
const RED_SPAWN: (i32, i32, i32) = (151_536, 46722, -3416);
// `(x, y, z, heading)`.
const BLUE_BUFFER: (i32, i32, i32, i32) = (147_450, 46913, -3400, 49000);
const RED_BUFFER: (i32, i32, i32, i32) = (151_545, 46528, -3400, 16000);

// 0 is none, 1 blue, 2 red.
const TEAM_NONE: u8 = 0;
const TEAM_BLUE: u8 = 1;
const TEAM_RED: u8 = 2;

const TOP_CENTER: i32 = 2;
const BOTTOM_RIGHT: i32 = 8;

const GHOST_WALKING: i32 = 100_000;
const RESURRECT_DELAY_SECS: u64 = 10;
const SCOREBOARD_DELAY_TICKS: u64 = 35;
const TELEPORT_OUT_DELAY_SECS: u64 = 7;
const FORFEIT_DELAY_SECS: u64 = 10;

const REWARD_ADENA: i64 = 1_000_000;
const FIREWORK_SKILL: i32 = 5965;
const SOCIAL_WIN: i32 = 3;
const SOCIAL_TIE: i32 = 13;
const REMAINING_TIME: i32 = 1_811_302;
const REGISTRATION_WARNINGS: [u64; 6] = [10, 5, 4, 3, 2, 1];

pub(crate) fn event_start(world: &mut World) -> bool {
    if world.events.tvt.is_active() {
        return false;
    }
    world.events.tvt.reset();
    world.events.tvt.phase = TvtPhase::Registration;
    world.events.active = Some(NAME);

    if let Some(oid) = spawn_npc_at(
        world,
        MANAGER,
        MANAGER_X,
        MANAGER_Y,
        MANAGER_Z,
        MANAGER_HEADING,
    ) {
        introduce_npc(world, oid);
        world.events.tvt.manager_oid = Some(oid);
    }

    world.scheduler.schedule(
        world.tick + REGISTRATION_TIME_MIN * 60 * TICKS_PER_SECOND,
        ScheduledTask::TvtTeleportToArena,
    );

    helpers::announce_to_all_online(
        world,
        &format!("TvT Event: Registration opened for {REGISTRATION_TIME_MIN} minutes."),
    );
    helpers::announce_to_all_online(
        world,
        "TvT Event: You can register at Giran TvT Event Manager.",
    );
    let seq = world.events.tvt.countdown_seq;
    for minutes in REGISTRATION_WARNINGS {
        if REGISTRATION_TIME_MIN > minutes {
            world.scheduler.schedule(
                world.tick + (REGISTRATION_TIME_MIN - minutes) * 60 * TICKS_PER_SECOND,
                ScheduledTask::TvtRegistrationWarn {
                    minutes: minutes.to_i32(),
                    seq,
                },
            );
        }
    }
    true
}

pub(crate) fn registration_warn(world: &mut World, minutes: i32, seq: u64) {
    if seq != world.events.tvt.countdown_seq || world.events.tvt.phase != TvtPhase::Registration {
        return;
    }
    helpers::announce_to_all_online(
        world,
        &format!("TvT Event: Registration opened for {minutes} minutes."),
    );
}

fn close_arena(world: &mut World) {
    if let Some(instance_id) = world.events.tvt.world_id.take() {
        instances::destroy(world, instance_id);
    }
    world.events.tvt.reset();
    world.events.active = None;
}

pub(crate) fn event_stop(world: &mut World) -> bool {
    if !world.events.tvt.is_active() {
        return false;
    }
    despawn_manager(world);
    let fighting = matches!(
        world.events.tvt.phase,
        TvtPhase::Fighting | TvtPhase::Ending
    );
    for player in world.events.tvt.player_list.clone() {
        super::arena::set_registered(world, player, false);
        set_on_event(world, player, false);
        set_team(world, player, TEAM_NONE);
        set_frozen(world, player, false);
        if fighting {
            clear_clock(world, player);
        }
    }
    if fighting && let Some(instance_id) = world.events.tvt.world_id {
        broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_FINISH);
    }
    close_arena(world);
    // Cancel every TvT timer, so none reaches an event started after this one.
    world.scheduler.cancel_where(|t| {
        matches!(
            t,
            ScheduledTask::TvtTeleportToArena
                | ScheduledTask::TvtStartFight
                | ScheduledTask::TvtEndFight
                | ScheduledTask::TvtResurrect { .. }
                | ScheduledTask::TvtInactivity { .. }
                | ScheduledTask::TvtCountdown { .. }
                | ScheduledTask::TvtRegistrationWarn { .. }
                | ScheduledTask::TvtScoreBoard
                | ScheduledTask::TvtTeleportOut
        )
    });
    helpers::announce_to_all_online(world, "TvT Event: Event was canceled.");
    true
}

pub(crate) fn teleport_to_arena(world: &mut World) {
    if world.events.tvt.phase != TvtPhase::Registration {
        return;
    }
    despawn_manager(world);
    prune_offline(world);

    if world.events.tvt.player_list.len() < MINIMUM_PARTICIPANT_COUNT {
        helpers::announce_to_all_online(
            world,
            "TvT Event: Event was canceled, not enough participants.",
        );
        clear_registrations(world);
        world.events.tvt.reset();
        world.events.active = None;
        return;
    }

    let Some(instance_id) = instances::create_from_template(world, INSTANCE_ID) else {
        warn!("TvT: failed to create coliseum instance {INSTANCE_ID}; canceling.");
        helpers::announce_to_all_online(world, "TvT Event: Event was canceled.");
        clear_registrations(world);
        world.events.tvt.reset();
        world.events.active = None;
        return;
    };
    world.events.tvt.world_id = Some(instance_id);

    let mut roster = world.events.tvt.player_list.clone();
    world.draw_shuffle(&mut roster);
    world.events.tvt.player_list.clone_from(&roster);
    let mut to_blue = world.draw_chance(50.0);
    for player in roster {
        super::arena::set_registered(world, player, false);
        set_on_event(world, player, true);
        leave_party(world, player);
        instances::enter(world, player, instance_id);
        if to_blue {
            world.events.tvt.blue_team.push(player);
            set_team(world, player, TEAM_BLUE);
            teleport_player(world, player, BLUE_SPAWN.0, BLUE_SPAWN.1, BLUE_SPAWN.2);
        } else {
            world.events.tvt.red_team.push(player);
            set_team(world, player, TEAM_RED);
            teleport_player(world, player, RED_SPAWN.0, RED_SPAWN.1, RED_SPAWN.2);
        }
        to_blue = !to_blue;
    }

    let (blue, red) = (
        world.events.tvt.blue_team.clone(),
        world.events.tvt.red_team.clone(),
    );
    group_team(world, &blue);
    group_team(world, &red);

    // Their object ids are kept to tell the in-arena buff and heal window from
    // the town manager's.
    world.events.tvt.arena_managers = [BLUE_BUFFER, RED_BUFFER]
        .into_iter()
        .filter_map(|(x, y, z, heading)| {
            instances::spawn_npc(world, instance_id, MANAGER, x, y, z, heading)
        })
        .collect();

    broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_INITIALIZE);

    world.events.tvt.phase = TvtPhase::Warmup;
    world.scheduler.schedule(
        world.tick + WAIT_TIME_MIN * 60 * TICKS_PER_SECOND,
        ScheduledTask::TvtStartFight,
    );
    schedule_countdown(world, WAIT_TIME_MIN * 60 * TICKS_PER_SECOND, 5);
}

pub(crate) fn start_fight(world: &mut World) {
    if world.events.tvt.phase != TvtPhase::Warmup {
        return;
    }
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    instances::open_close_door(world, instance_id, BLUE_DOOR_ID, true);
    instances::open_close_door(world, instance_id, RED_DOOR_ID, true);
    for player in world.events.tvt.player_list.clone() {
        let clock = sp::ex_send_ui_event(
            player,
            false,
            false,
            (FIGHT_TIME_MIN * 60).to_i32(),
            10,
            REMAINING_TIME,
        );
        helpers::send_to_player(world, player, clock);
    }
    broadcast_screen(world, instance_id, "The fight has began!", 5, true);
    world.events.tvt.phase = TvtPhase::Fighting;
    world.scheduler.schedule(
        world.tick + FIGHT_TIME_MIN * 60 * TICKS_PER_SECOND,
        ScheduledTask::TvtEndFight,
    );
    schedule_countdown(world, FIGHT_TIME_MIN * 60 * TICKS_PER_SECOND, 10);
}

fn schedule_countdown(world: &mut World, phase_end_ticks: u64, from: i32) {
    let seq = world.events.tvt.countdown_seq;
    for n in 1..=from {
        let at = phase_end_ticks.saturating_sub(n.to_u64() * TICKS_PER_SECOND);
        world.scheduler.schedule(
            world.tick + at,
            ScheduledTask::TvtCountdown { seconds: n, seq },
        );
    }
}

pub(crate) fn countdown(world: &mut World, seconds: i32, seq: u64) {
    if seq != world.events.tvt.countdown_seq {
        return;
    }
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    broadcast_screen(world, instance_id, &seconds.to_string(), 4, false);
}

pub(crate) fn end_fight(world: &mut World) {
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    if world.events.tvt.phase == TvtPhase::Ending {
        return;
    }
    world.events.tvt.phase = TvtPhase::Ending;
    world.events.tvt.countdown_seq += 1;

    instances::open_close_door(world, instance_id, BLUE_DOOR_ID, false);
    instances::open_close_door(world, instance_id, RED_DOOR_ID, false);

    for player in world.events.tvt.player_list.clone() {
        set_frozen(world, player, true);
        if helpers::is_dead(world, player) {
            crate::game_loop::death::do_revive(world, player);
        }
    }

    // A forfeit goes to the team left standing, whatever the score.
    let (blue, red) = (world.events.tvt.blue_score, world.events.tvt.red_score);
    if world.events.tvt.team_forfeit {
        let team = if world.events.tvt.blue_team.is_empty() && !world.events.tvt.red_team.is_empty()
        {
            TEAM_RED
        } else {
            TEAM_BLUE
        };
        let name = if team == TEAM_BLUE { "Blue" } else { "Red" };
        let text = format!("Team {name} won the event by forfeit!");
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
        for player in world.events.tvt.player_list.clone() {
            broadcast_social(world, player, SOCIAL_TIE);
        }
    }

    world.scheduler.schedule(
        world.tick + SCOREBOARD_DELAY_TICKS,
        ScheduledTask::TvtScoreBoard,
    );
    world.scheduler.schedule(
        world.tick + TELEPORT_OUT_DELAY_SECS * TICKS_PER_SECOND,
        ScheduledTask::TvtTeleportOut,
    );
}

pub(crate) fn score_board(world: &mut World) {
    if let Some(instance_id) = world.events.tvt.world_id {
        broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_FINISH);
        for player in world.events.tvt.player_list.clone() {
            clear_clock(world, player);
        }
    }
}

fn clear_clock(world: &World, player: i32) {
    let clock = sp::ex_send_ui_event(player, false, false, 0, 0, REMAINING_TIME);
    helpers::send_to_player(world, player, clock);
}

fn leave_party(world: &mut World, player: i32) {
    if let Some(pid) = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&player)
        .map(|r| r.0)
    {
        crate::game_loop::party::remove_party_member(
            world,
            pid,
            player,
            crate::game_loop::party::LeaveType::Disconnected,
        );
    }
}

/// Idempotent: a stale timer after `event_stop` finds nothing.
pub(crate) fn teleport_out(world: &mut World) {
    for player in world.events.tvt.player_list.clone() {
        set_on_event(world, player, false);
        set_team(world, player, TEAM_NONE);
        leave_party(world, player);
        set_frozen(world, player, false);
    }
    close_arena(world);
}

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
                data::item_data::ADENA_ID,
                REWARD_ADENA,
            );
        }
    }
}

pub(crate) fn on_player_death(world: &mut World, victim: i32, killer: i32) {
    let Some(instance_id) = world.events.tvt.world_id else {
        return;
    };
    if !is_on_event(world, victim) {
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
        *world.events.tvt.scores.entry(killer).or_insert(0) += 1;
        broadcast_score_message(world, instance_id);
        broadcast_scoreboard(world, instance_id, sp::PVP_MATCH_UPDATE);
    }

    world.scheduler.schedule(
        world.tick + RESURRECT_DELAY_SECS * TICKS_PER_SECOND,
        ScheduledTask::TvtResurrect { player: victim },
    );
}

pub(crate) fn resurrect_player(world: &mut World, player: i32) {
    if !is_on_event(world, player) || !helpers::is_dead(world, player) {
        return;
    }
    let spawn = match team_of(world, player) {
        TEAM_BLUE => BLUE_SPAWN,
        TEAM_RED => RED_SPAWN,
        _ => return,
    };
    teleport_player(world, player, spawn.0, spawn.1, spawn.2);
    crate::game_loop::death::do_revive(world, player);
    if let Some(skill) = skills::skill_by_id(world, GHOST_WALKING, 1) {
        skills::effects::apply_skill_effects(world, player, player, &skill);
    }
    // A player who died inside their own headquarters crosses no zone edge on
    // respawn, so re-arm here.
    reset_activity_timers(world, player);
}

/// `TEAM_NONE` never counts as a team, so two bystanders are not team-mates.
pub(crate) fn same_team(world: &World, a: i32, b: i32) -> bool {
    let ta = team_of(world, a);
    ta != TEAM_NONE && ta == team_of(world, b)
}

fn team_of(world: &World, player: i32) -> u8 {
    world.comp_or(player, TEAM_NONE, |p: &Player| p.team)
}

fn broadcast_score_message(world: &World, instance_id: i32) {
    let text = format!(
        "Blue: {} - Red: {}",
        world.events.tvt.blue_score, world.events.tvt.red_score
    );
    let pkt = sp::ex_show_screen_message_styled(&text, BOTTOM_RIGHT, 15_000, 0, true, false);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

pub(crate) fn on_player_logout(world: &mut World, player: i32) {
    if world.events.active.is_none() {
        return;
    }
    if !world.events.tvt.player_list.contains(&player) {
        return;
    }
    world.events.tvt.player_list.retain(|&p| p != player);
    world.events.tvt.scores.remove(&player);
    world.events.tvt.blue_team.retain(|&p| p != player);
    world.events.tvt.red_team.retain(|&p| p != player);
    if matches!(
        world.events.tvt.phase,
        TvtPhase::Fighting | TvtPhase::Ending
    ) {
        clear_clock(world, player);
    }

    if world.events.tvt.world_id.is_some()
        && (world.events.tvt.blue_team.is_empty() != world.events.tvt.red_team.is_empty())
    {
        manage_forfeit(world);
    }
}

/// The fight's own `EndFight` timer is not cancelled; `end_fight`'s `Ending`
/// guard makes its later firing a no-op.
fn manage_forfeit(world: &mut World) {
    if world.events.tvt.phase == TvtPhase::Ending {
        return;
    }
    world.events.tvt.team_forfeit = true;
    world.events.tvt.countdown_seq += 1;
    if let Some(instance_id) = world.events.tvt.world_id {
        broadcast_screen(world, instance_id, "Enemy team forfeit!", 7, true);
    }
    world.scheduler.schedule(
        world.tick + FORFEIT_DELAY_SECS * TICKS_PER_SECOND,
        ScheduledTask::TvtEndFight,
    );
}

pub(crate) fn on_manager_first_talk(world: &World, player: i32, npc: i32) -> Option<String> {
    if !world.events.tvt.is_active() {
        return None;
    }
    if world.events.tvt.player_list.contains(&player) {
        let in_arena = world.events.tvt.arena_managers.contains(&npc);
        if in_arena {
            return Some("manager-buffheal.html".to_string());
        }
        return Some(count_page(world, player, "manager-cancel.html"));
    }
    Some(count_page(world, player, "manager-register.html"))
}

pub(crate) fn load_schedule(root: &str) -> Vec<String> {
    let path = format!("{root}data/scripts/custom/events/TeamVsTeam/config.xml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut reader = quick_xml::Reader::from_str(&text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e)) => {
                if e.name().as_ref() == "schedule"
                    && let Some(pattern) = data::xml::attr_str(&e, "pattern")
                {
                    out.push(pattern);
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

const INACTIVITY_TIME_MIN: u64 = 2;

pub(crate) fn on_hq_zone_change(world: &mut World, player: i32, from: u8, to: u8) {
    if !is_on_event(world, player) {
        return;
    }
    if from != 0 && to == 0 {
        cancel_inactivity(world, player);
        crate::game_loop::skills::effects::expire_buffs_where(world, player, |_, b| {
            b.skill_id == GHOST_WALKING
        });
        return;
    }
    if to == 0 {
        return;
    }
    let team = team_of(world, player);
    if team == 0 {
        return;
    }
    if to != team {
        let spawn = if team == 1 { BLUE_SPAWN } else { RED_SPAWN };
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

pub(crate) fn reset_activity_timers(world: &mut World, player: i32) {
    let seq = {
        let e = world.events.tvt.inactivity_seq.entry(player).or_insert(0);
        *e += 1;
        *e
    };
    let warmup_extra = if world.events.tvt.phase == TvtPhase::Fighting {
        0
    } else {
        WAIT_TIME_MIN * 60 * TICKS_PER_SECOND
    };
    let kick_at = INACTIVITY_TIME_MIN * 60 * TICKS_PER_SECOND + warmup_extra;
    let warn_at = (INACTIVITY_TIME_MIN / 2) * 60 * TICKS_PER_SECOND + warmup_extra;
    world.scheduler.schedule(
        world.tick + warn_at,
        ScheduledTask::TvtInactivity {
            player,
            warning: true,
            seq,
        },
    );
    world.scheduler.schedule(
        world.tick + kick_at,
        ScheduledTask::TvtInactivity {
            player,
            warning: false,
            seq,
        },
    );
}

fn cancel_inactivity(world: &mut World, player: i32) {
    *world.events.tvt.inactivity_seq.entry(player).or_insert(0) += 1;
}

pub(crate) fn inactivity_tick(world: &mut World, player: i32, warning: bool, seq: u64) {
    if world.events.tvt.inactivity_seq.get(&player) != Some(&seq) {
        return;
    }
    if !is_on_event(world, player) || world.events.tvt.world_id.is_none() {
        return;
    }
    if warning {
        send_screen(world, player, "You have been marked as inactive!", 10);
        return;
    }
    let name = helpers::player_name_or_empty(world, player);
    set_team(world, player, 0);
    instances::exit(world, player);
    world.events.tvt.player_list.retain(|&p| p != player);
    world.events.tvt.scores.remove(&player);
    world.events.tvt.blue_team.retain(|&p| p != player);
    world.events.tvt.red_team.retain(|&p| p != player);
    set_on_event(world, player, false);
    send_player_message(world, player, "You have been kicked for been inactive.");
    clear_clock(world, player);
    let rows = scoreboard_rows(world);
    let refs: Vec<(&str, i32)> = rows.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    helpers::send_to_player(
        world,
        player,
        sp::ex_pvp_match_cc_record(sp::PVP_MATCH_FINISH, &refs),
    );

    let (blue_empty, red_empty) = (
        world.events.tvt.blue_team.is_empty(),
        world.events.tvt.red_team.is_empty(),
    );
    if blue_empty != red_empty {
        manage_forfeit(world);
    } else if let Some(instance_id) = world.events.tvt.world_id {
        broadcast_screen(
            world,
            instance_id,
            &format!("Player {name} was kicked for been inactive!"),
            7,
            true,
        );
    }
}

fn send_screen(world: &World, player: i32, text: &str, secs: i32) {
    helpers::send_to_player(
        world,
        player,
        sp::ex_show_screen_message_styled(text, TOP_CENTER, secs * 1000, 0, true, false),
    );
}

fn send_player_message(world: &World, player: i32, text: &str) {
    helpers::send_sm_to_player(
        world,
        player,
        sp::sm_ids::S1_2,
        &[sp::SmParam::Text(text.to_string())],
    );
}

pub(crate) fn on_manager_event(
    world: &mut World,
    client_id: u32,
    player: i32,
    event: &str,
) -> Option<String> {
    if !world.events.tvt.is_active() {
        return None;
    }
    // Register only in the registration phase: a later entrant is frozen out in
    // the world at `EndFight`.
    let registering = world.events.tvt.phase == TvtPhase::Registration;
    match event {
        "Participate" | "CancelParticipation" if !registering => None,
        "Participate" => {
            if can_register(world, client_id, player) {
                if !ip_slot_available(world, player) {
                    return Some("registration-ip.html".to_string());
                }
                world.events.tvt.player_list.push(player);
                world.events.tvt.scores.insert(player, 0);
                super::arena::set_registered(world, player, true);
                Some("registration-success.html".to_string())
            } else {
                Some("registration-failed.html".to_string())
            }
        }
        "CancelParticipation" => {
            if is_on_event(world, player) {
                return None;
            }
            world.events.tvt.player_list.retain(|&p| p != player);
            world.events.tvt.scores.remove(&player);
            super::arena::set_registered(world, player, false);
            Some("registration-canceled.html".to_string())
        }
        "BuffHeal" => buff_heal(world, player),
        _ => None,
    }
}

fn buff_heal(world: &mut World, player: i32) -> Option<String> {
    if !is_on_event(world, player)
        && !world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.is_gm(&world.data))
    {
        return None;
    }
    if in_combat(world, player) {
        return Some("manager-combat.html".to_string());
    }
    let manager = arena_manager_near(world, player)?;
    let class_id = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.class_id);
    let harmony = if data::model::class_names::is_mage(class_id) {
        WIZARD_HARMONY
    } else if world.data.categories.contains("KNIGHT_GROUP", class_id) {
        KNIGHT_HARMONY
    } else {
        WARRIOR_HARMONY
    };
    for &skill in GROUP_BUFFS.iter().chain([&harmony]) {
        crate::game_loop::npc::cast::cast_from_npc(world, manager, player, skill);
    }
    let mut updates = Vec::new();
    if let Some(vitals) = world
        .objects
        .get_component_mut::<data::model::components::stats::Vitals>(&player)
    {
        vitals.cur_hp = f64::from(vitals.max_hp);
        vitals.cur_mp = f64::from(vitals.max_mp);
        updates.push((sp::status_update_type::CUR_HP, vitals.max_hp));
        updates.push((sp::status_update_type::CUR_MP, vitals.max_mp));
    }
    if let Some(pv) = world
        .objects
        .get_component_mut::<data::model::components::stats::PlayerVitals>(&player)
    {
        pv.cur_cp = f64::from(pv.max_cp);
        updates.push((sp::status_update_type::CUR_CP, pv.max_cp));
    }
    helpers::send_to_player(world, player, sp::status_update(player, true, 0, &updates));
    crate::game_loop::party::notify_party_vitals(world, player);
    None
}

fn arena_manager_near(world: &World, player: i32) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::components::player::LastFolkNpc>(&player)
        .map(|&data::model::components::player::LastFolkNpc(npc)| npc)
}

const GROUP_BUFFS: [(i32, i32); 7] = [
    (15642, 1),
    (15643, 1),
    (15644, 1),
    (15645, 1),
    (15651, 1),
    (15652, 1),
    (15653, 1),
];
const KNIGHT_HARMONY: (i32, i32) = (15648, 1);
const WARRIOR_HARMONY: (i32, i32) = (15649, 1);
const WIZARD_HARMONY: (i32, i32) = (15650, 1);

/// The order of the checks decides which message a player who fails several is
/// told.
fn can_register(world: &mut World, client_id: u32, player: i32) -> bool {
    let Some(refusal) = registration_refusal(world, player) else {
        return true;
    };
    for line in refusal {
        helpers::send_message(world, client_id, line);
    }
    false
}

fn registration_refusal(world: &World, player: i32) -> Option<&'static [&'static str]> {
    const TRY_REMOVING: &str = "Try removing some items.";
    if world.events.tvt.player_list.contains(&player) {
        return Some(&["You are already registered on this event."]);
    }
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return Some(&[]);
    };
    if p.level < MINIMUM_PARTICIPANT_LEVEL {
        return Some(&["Your level is too low to participate."]);
    }
    if p.level > MAXIMUM_PARTICIPANT_LEVEL {
        return Some(&["Your level is too high to participate."]);
    }
    if p.is_registered_on_event()
        || crate::game_loop::events::block_checker::arena_of(world, player).is_some()
    {
        return Some(&["You are already registered on an event."]);
    }
    if world.events.tvt.player_list.len() >= MAXIMUM_PARTICIPANT_COUNT {
        return Some(&["There are too many players registered on the event."]);
    }
    if p.is_flying() {
        return Some(&["You cannot register on the event while flying."]);
    }
    if p.transform_id != 0 {
        return Some(&["You cannot register on the event while on a transformed state."]);
    }
    if !crate::game_loop::stats::weight::is_inventory_under_80(world, player) {
        return Some(&["There are too many items in your inventory.", TRY_REMOVING]);
    }
    // Any weight penalty band counts, not just overloaded.
    if crate::game_loop::stats::weight::current_penalty(world, player) != 0 {
        return Some(&[
            "Your invetory weight has exceeded the normal limit.",
            TRY_REMOVING,
        ]);
    }
    if p.cursed_weapon_equipped_id != 0 || p.reputation < 0 {
        return Some(&["People with bad reputation can't register."]);
    }
    if crate::game_loop::combat::duel::is_in_duel(world, player) {
        return Some(&["You cannot register while on a duel."]);
    }
    if world.olympiad.in_mode.contains(&player) || world.olympiad.is_registered(player) {
        return Some(&["You cannot participate while registered on the Olympiad."]);
    }
    if helpers::instance_of(world, player) != 0 {
        return Some(&["You cannot register while in an instance."]);
    }
    // Two different checks: the zone one also refuses castle ground in
    // peacetime.
    let in_siege_zone = crate::game_loop::space::zones::has_zone_flag(
        world,
        player,
        data::zone_data::ZoneKind::Siege,
    );
    if crate::game_loop::combat::pvp::is_in_siege(world, player) || in_siege_zone {
        return Some(&["You cannot register while on a siege."]);
    }
    if is_fishing(world, player) {
        return Some(&["You cannot register while fishing."]);
    }
    None
}

fn group_team(world: &mut World, team: &[i32]) {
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
                data::model::party::Party::new(
                    member,
                    data::model::party::LootRule::FindersKeepers,
                    seq,
                ),
            );
            world
                .objects
                .add_components(&member, data::model::components::social::PartyRef(party_id));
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

fn set_on_event(world: &mut World, player: i32, value: bool) {
    world.comp_edit(player, |p: &mut Player| p.on_event = value);
}

fn set_team(world: &mut World, player: i32, team: u8) {
    world.comp_edit(player, |p: &mut Player| p.team = team);
    crate::game_loop::servitor::broadcast_team_to_summons(world, player);
}

fn set_frozen(world: &mut World, player: i32, frozen: bool) {
    use data::model::components::combat::{Immobilized, SkillsDisabled};

    let mut targets = vec![player];
    targets.extend(crate::game_loop::servitor::servitors_of(world, player));
    for oid in targets {
        set_invul(world, oid, frozen);
        if frozen {
            world.objects.add_components(&oid, Immobilized);
            world.objects.add_components(&oid, SkillsDisabled);
        } else {
            world.objects.remove_component::<Immobilized>(&oid);
            world.objects.remove_component::<SkillsDisabled>(&oid);
        }
    }
}

fn set_invul(world: &mut World, player: i32, value: bool) {
    helpers::update_admin_flags(world, player, |f| f.invul = value);
}

fn firework(world: &World, player: i32) {
    let Some(pos) = maybe_position(world, player) else {
        return;
    };
    let (hit_time, reuse_delay) = world
        .data
        .skill_data
        .get(FIREWORK_SKILL, 1)
        .map_or((0, 0), |s| (s.hit_time, s.reuse_delay));
    let src = (player, pos.x, pos.y, pos.z);
    let pkt = sp::magic_skill_use_raw(
        src,
        src,
        FIREWORK_SKILL,
        1,
        hit_time,
        reuse_delay,
        crate::game_loop::skills::cast::skill_world_position(world, player),
    );
    broadcast::broadcast_including_self(world, player, &pkt);
}

fn broadcast_social(world: &World, player: i32, action: i32) {
    let pkt = sp::social_action(player, action);
    broadcast::broadcast_including_self(world, player, &pkt);
}

fn broadcast_scoreboard(world: &mut World, instance_id: i32, state: i32) {
    let rows = scoreboard_rows(world);
    let refs: Vec<(&str, i32)> = rows.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    let pkt = sp::ex_pvp_match_cc_record(state, &refs);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

fn scoreboard_rows(world: &World) -> Vec<(String, i32)> {
    let mut rows: Vec<(String, i32)> = world
        .events
        .tvt
        .scores
        .iter()
        .filter_map(|(&oid, &score)| {
            world
                .objects
                .get_component::<Player>(&oid)
                .map(|p| (p.name.clone(), score))
        })
        .collect();
    rows.sort_by_key(|b| std::cmp::Reverse(b.1));
    rows
}

fn broadcast_screen(world: &World, instance_id: i32, text: &str, secs: i32, effect: bool) {
    let pkt = sp::ex_show_screen_message_styled(text, TOP_CENTER, secs * 1000, 0, true, effect);
    instances::broadcast_to_instance(world, instance_id, &pkt);
}

pub(crate) fn is_on_event(world: &World, player: i32) -> bool {
    world.comp_is::<Player>(player, |p| p.on_event)
}

fn clear_registrations(world: &mut World) {
    for player in world.events.tvt.player_list.clone() {
        super::arena::set_registered(world, player, false);
    }
}

fn prune_offline(world: &mut World) {
    let offline: Vec<i32> = world
        .events
        .tvt
        .player_list
        .iter()
        .copied()
        .filter(|p| world.objects.get_component::<Player>(p).is_none())
        .collect();
    for p in offline {
        world.events.tvt.player_list.retain(|&x| x != p);
        world.events.tvt.scores.remove(&p);
    }
}

fn despawn_manager(world: &mut World) {
    let Some(oid) = world.events.tvt.manager_oid.take() else {
        return;
    };
    despawn_npc_by_oid(world, oid);
}

fn count_page(world: &World, viewer_oid: i32, file: &str) -> String {
    manager_html(world, viewer_oid, file).replace(
        "%player_numbers%",
        &world.events.tvt.player_list.len().to_string(),
    )
}

fn manager_html(world: &World, viewer_oid: i32, file: &str) -> String {
    let root = &world.data.root;
    crate::game_loop::helpers::read_htm_for(
        world,
        viewer_oid,
        format!("{root}data/scripts/custom/events/TeamVsTeam/{file}"),
    )
    .unwrap_or_default()
}

/// Counts the live roster per IP rather than keeping a counter, so a disconnect
/// cannot leak a slot. A limit of 0 means unlimited.
fn ip_slot_available(world: &World, player: i32) -> bool {
    let max = world.cfg.dualbox.max_event_participants_per_ip;
    if max <= 0 {
        return true;
    }
    let Some(ip) = helpers::player_ip(world, player) else {
        return false;
    };
    let taken = world
        .events
        .tvt
        .player_list
        .iter()
        .filter(|&&p| helpers::player_ip(world, p).as_deref() == Some(ip.as_str()))
        .count();
    taken.to_i32() < world.cfg.dualbox.event_limit_for(&ip)
}
