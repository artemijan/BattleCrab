//! `custom/events/Race`: sign up with Start (900103) in Dion within five
//! minutes, get transformed, and be the first to reach Finish (900104) at one
//! of four spots within ten.
//!
//! # Java quirks kept
//!
//! - **This dist cannot run the race.** The default transformation skill,
//!   Frog (6201), is missing from the Essence skill data, so `StartRace`
//!   throws at the first racer it transforms: later racers get no message
//!   and no radar, and the time-up is never armed (a GM ends it). The
//!   "transform" button throws the same way; `//event_bypass Race skill<id>`
//!   can pick a skill that exists.
//! - `_skill` and `_randspawn` are statics: a GM's skill choice and the last
//!   finish line outlive the event.
//! - The reward is `REWARDS[getRandom(length - 1)]`, so the last line (Revita
//!   Pop) is never given.
//! - Finish (900104) clicked before the race answers `900104.htm`; Start
//!   (900103) never reaches that branch.

use crate::game_loop::helpers::{self, announce_to_all_online};
use crate::world::World;

pub(crate) const NAME: &str = "Race";
pub(crate) const START_NPC: i32 = 900103;
pub(crate) const STOP_NPC: i32 = 900104;
const REGISTER_TIME: u64 = 5;
const RACE_TIME: u64 = 10;
const START_LOC: (i32, i32, i32, i32) = (18429, 145861, -3090, 35000);
const LOCATIONS: [&str; 4] = [
    "Heretic catacomb enterance",
    "Dion castle bridge",
    "Floran village enterance",
    "Floran fort gate",
];
const COORDS: [(i32, i32, i32, i32); 4] = [
    (39177, 144345, -3650, 0),
    (22294, 155892, -2950, 0),
    (16537, 169937, -3500, 0),
    (7644, 150898, -2890, 0),
];
const REWARDS: [(i32, i64); 14] = [
    (6622, 2), // Giant's Codex
    (9625, 2), // Giant's Codex -
    (9626, 2), // Giant's Codex -
    (9627, 2), // Giant's Codex -
    (9546, 5), // Attribute stones
    (9547, 5),
    (9548, 5),
    (9549, 5),
    (9550, 5),
    (9551, 5),
    (9574, 3),  // Mid-Grade Life Stone: level 80
    (9575, 2),  // High-Grade Life Stone: level 80
    (9576, 1),  // Top-Grade Life Stone: level 80
    (20034, 1), // Revita Pop
];

/// `Race.eventStart(eventMaker)`.
pub(crate) fn event_start(world: &mut World, event_maker: i32) -> bool {
    if world.events.race.active {
        return false;
    }
    if !super::custom_npcs_allowed(
        world,
        event_maker,
        &format!("Event {NAME} can't be started because custom NPC table is disabled!"),
    ) {
        return false;
    }
    world.events.race.npcs.clear();
    world.events.race.players.clear();
    world.events.race.active = true;
    world.events.race.start_npc = record_spawn(world, START_NPC, START_LOC).unwrap_or(0);
    announce_to_all_online(world, "* Race Event started! *");
    announce_to_all_online(
        world,
        &format!(
            "Visit Event Manager in Dion village and signup, you have {REGISTER_TIME} min before Race Start..."
        ),
    );
    world.events.race.task_seq =
        super::schedule_timer(world, NAME, "StartRace", REGISTER_TIME * 60_000);
    true
}

/// `Race.StartRace`.
fn start_race(world: &mut World) {
    if world.events.race.players.is_empty() {
        announce_to_all_online(world, "Race aborted, nobody signup.");
        event_stop(world);
        return;
    }
    world.events.race.started = true;
    announce_to_all_online(world, "Race started!");
    let location = super::random_between(world, 0, LOCATIONS.len() as i32 - 1) as usize;
    let finish = COORDS[location];
    world.events.race.finish = Some(finish);
    record_spawn(world, STOP_NPC, finish);
    let start_npc = world.events.race.start_npc;
    for player in world.events.race.players.clone() {
        if !world.objects.has_component::<crate::model::Player>(&player) {
            continue;
        }
        if crate::geo::distance::within_2d(world, player, start_npc, 500.0) {
            send_message(
                world,
                player,
                &format!(
                    "Race started! Go find Finish NPC as fast as you can... He is located near {}",
                    LOCATIONS[location]
                ),
            );
            if !transform_player(world, player) {
                // Java's `NullPointerException` ends `StartRace` here.
                return;
            }
            add_radar(world, player, finish);
        } else {
            send_message(
                world,
                player,
                "I told you stay near me right? Distance was too high, you are excluded from race",
            );
            world.events.race.players.retain(|&p| p != player);
        }
    }
    world.events.race.task_seq = super::schedule_timer(world, NAME, "timeUp", RACE_TIME * 60_000);
}

/// `Race.eventStop()`.
pub(crate) fn event_stop(world: &mut World) -> bool {
    if !world.events.race.active {
        return false;
    }
    world.events.race.active = false;
    world.events.race.started = false;
    world.events.race.task_seq = 0;
    let start =
        crate::game_loop::space::position::maybe_position(world, world.events.race.start_npc)
            .map(|p| (p.x, p.y, p.z));
    for player in world.events.race.players.clone() {
        if !world.objects.has_component::<crate::model::Player>(&player) {
            continue;
        }
        crate::game_loop::admin::transforms::remove_transform(world, player);
        // `teleToLocation(_npc, true)`: the deleted manager's last spot, scattered.
        let (x, y, z) = start.unwrap_or((START_LOC.0, START_LOC.1, START_LOC.2));
        crate::game_loop::combat::death::teleport_player_scattered(world, player, x, y, z);
    }
    for npc in std::mem::take(&mut world.events.race.npcs) {
        crate::game_loop::npc::despawn_npc_by_oid(world, npc);
    }
    world.events.race.players.clear();
    announce_to_all_online(world, "* Race Event finished *");
    true
}

/// `StartRace` / `timeUp`, the `_eventTask`.
pub(crate) fn on_timer(world: &mut World, timer: &str, seq: u64) {
    if seq != world.events.race.task_seq {
        return;
    }
    match timer {
        "StartRace" => start_race(world),
        "timeUp" => {
            announce_to_all_online(world, "Time up, nobody wins!");
            event_stop(world);
        }
        _ => {}
    }
}

/// `Race.eventBypass`: `skill<id>` picks the transformation before the
/// race, `tele<n>` sends the GM to the finish (n > 0) or the start. False
/// where Java throws (a bad number), before the menu.
pub(crate) fn event_bypass(world: &mut World, player: i32, bypass: &str) -> bool {
    if let Some(number) = bypass.strip_prefix("skill") {
        if world.events.race.started {
            helpers::send_message_to_player(
                world,
                player,
                "Race already started, you cannot change transform skill now",
            );
        } else {
            // `Integer.parseInt` throws on garbage, before the menu.
            let Ok(number) = number.parse::<i32>() else {
                return false;
            };
            match world.data.skill_data.get(number, 1).map(|s| s.name.clone()) {
                Some(name) => {
                    world.events.race.skill = number;
                    helpers::send_message_to_player(world, player, "Transform skill set to:");
                    helpers::send_message_to_player(world, player, &name);
                }
                None => helpers::send_message_to_player(
                    world,
                    player,
                    "Error while changing transform skill",
                ),
            }
        }
    } else if let Some(number) = bypass.strip_prefix("tele") {
        let Ok(number) = number.parse::<i32>() else {
            return false;
        };
        let (x, y, z) = match world.events.race.finish {
            Some((x, y, z, _)) if number > 0 => (x, y, z),
            _ => (START_LOC.0, START_LOC.1, START_LOC.2),
        };
        crate::game_loop::combat::death::teleport_player(world, player, x, y, z);
    }
    true
}

/// `Race.onEvent`: the page to show, `None` for none.
pub(crate) fn on_event(world: &mut World, player: i32, event: &str) -> Option<String> {
    match event.to_ascii_lowercase().as_str() {
        "transform" => {
            transform_player(world, player);
            None
        }
        "untransform" => {
            crate::game_loop::admin::transforms::remove_transform(world, player);
            None
        }
        "showfinish" => {
            // `_randspawn[0]` throws before the first race.
            if let Some(finish) = world.events.race.finish {
                add_radar(world, player, finish);
            }
            None
        }
        "signup" => {
            if world.events.race.players.contains(&player) {
                return Some("900103-onlist.htm".to_string());
            }
            world.events.race.players.push(player);
            Some("900103-signup.htm".to_string())
        }
        "quit" => {
            crate::game_loop::admin::transforms::remove_transform(world, player);
            world.events.race.players.retain(|&p| p != player);
            Some("900103-quit.htm".to_string())
        }
        "finish" => {
            let skill = world.events.race.skill;
            let affected = world
                .objects
                .get_component::<crate::model::components::skills::Buffs>(&player)
                .is_some_and(|b| b.0.iter().any(|e| e.skill_id == skill));
            if affected {
                win_race(world, player);
                Some("900104-winner.htm".to_string())
            } else {
                Some("900104-notrans.htm".to_string())
            }
        }
        _ => Some(event.to_string()),
    }
}

/// `Race.onFirstTalk`.
pub(crate) fn on_first_talk(world: &World, player: i32, npc_id: i32) -> String {
    let racing = i32::from(world.events.race.players.contains(&player));
    let started = world.events.race.started;
    if npc_id == START_NPC {
        if started {
            return format!("{START_NPC}-started-{racing}.htm");
        }
        return format!("{START_NPC}-{racing}.htm");
    }
    if npc_id == STOP_NPC && started {
        return format!("{STOP_NPC}-{racing}.htm");
    }
    format!("{npc_id}.htm")
}

/// `transformPlayer`: drop any other form, stand up, lose the speed buffs,
/// take the race skill. False where Java throws (the skill is missing).
fn transform_player(world: &mut World, player: i32) -> bool {
    crate::game_loop::admin::transforms::remove_transform(world, player);
    if crate::game_loop::character::sit_stand::is_sitting(world, player) {
        crate::game_loop::character::sit_stand::stand_up(world, player);
    }
    // `stopEffects(AbnormalType.SPEED_UP)`, then skills 268 and 298 (Rabbit
    // Spirit Totem).
    crate::game_loop::skills::effects::expire_buffs_where(world, player, |w, b| {
        w.data
            .skill_data
            .get(b.skill_id, b.skill_level)
            .is_some_and(|s| s.abnormal_type == "SPEED_UP")
    });
    crate::game_loop::skills::effects::expire_buffs_where(world, player, |_, b| {
        b.skill_id == 268 || b.skill_id == 298
    });
    let Some(skill) = world
        .data
        .skill_data
        .get(world.events.race.skill, 1)
        .cloned()
    else {
        return false;
    };
    crate::game_loop::skills::effects::apply_skill_effects(world, player, player, &skill);
    true
}

/// `winRace`.
fn win_race(world: &mut World, player: i32) {
    let index = world.roll(REWARDS.len() as i32 - 1) as usize;
    let (item_id, count) = REWARDS[index];
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    crate::game_loop::character::inventory::give_item_with_earned_message(
        world, client_id, player, item_id, count,
    );
    let name = helpers::object_name(world, player);
    announce_to_all_online(world, &format!("{name} is a winner!"));
    event_stop(world);
}

/// `sendMessage`: the start manager speaks on the MPCC room channel.
fn send_message(world: &World, player: i32, text: &str) {
    let npc = world.events.race.start_npc;
    let name = helpers::object_name(world, npc);
    helpers::send_to_player(
        world,
        player,
        crate::network::server_packets::creature_say(
            npc,
            crate::enums::ChatType::MpccRoom,
            &name,
            text,
            None,
            None,
        ),
    );
}

/// `getRadar().addMarker(x, y, z)`.
fn add_radar(world: &World, player: i32, (x, y, z, _): (i32, i32, i32, i32)) {
    helpers::send_to_player(
        world,
        player,
        crate::network::server_packets::radar_control(0, 1, x, y, z),
    );
}

fn record_spawn(world: &mut World, npc_id: i32, loc: (i32, i32, i32, i32)) -> Option<i32> {
    let npc = crate::game_loop::quests::add_spawn(world, npc_id, loc, false, 0, 0)?;
    world.events.race.npcs.push(npc);
    Some(npc)
}
