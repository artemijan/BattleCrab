//! The Harnak Underground Ruins outside the awakening quest — port of
//! `dist/game/data/scripts/ai/areas/TalkingIsland/HarnakUndergroundRuinsZone/`.
//! 300 monsters killed in one of its 24 rooms raise the alarm. Ten more
//! within half a minute, and the demonic ones hold the room for ten minutes.
//! Some monsters glow: another of their kind avenges them.
//!
//! F254: the demonic ones never came. Java looks for spawn groups by the
//! name of the zone, and neither those names nor any demonic group is in the
//! datapack; here each monster of the room's group gives way to its demonic
//! twin. The zones of the third floor lie 32 700 units off its rooms, so
//! nothing was counted there; the rooms are told by their middle instead.
//! Kills during the ten minutes took their clock off the screen.

use std::collections::HashMap;

use crate::game_loop::helpers::{instance_of, send_to_player};
use crate::game_loop::npc::spawn_scripts;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use crate::model::npc::Npc;
use crate::network::server_packets as sp;
use crate::world::World;

const NOCTUM: i32 = 23349;
const DEMONIC_NOCTUM: i32 = 23350;
const MOBS: [i32; 9] = [
    22931, 22932, 22933, 22934, 22935, 22936, 22937, 22938, NOCTUM,
];

/// The height of each floor and the middle of its rooms.
const FLOORS: [(i32, [(i32, i32); 8]); 3] = [
    (
        -7590,
        [
            (-117_604, 145_048),
            (-114_710, 143_820),
            (-111_809, 145_047),
            (-110_994, 149_626),
            (-110_990, 151_449),
            (-114_696, 151_546),
            (-118_425, 151_461),
            (-118_435, 149_619),
        ],
    ),
    (
        -10_540,
        [
            (-117_616, 146_398),
            (-114_715, 145_179),
            (-111_819, 146_406),
            (-110_998, 150_972),
            (-111_009, 152_806),
            (-114_710, 152_899),
            (-118_433, 152_816),
            (-118_437, 150_967),
        ],
    ),
    (
        -13_637,
        [
            (-117_613, 147_797),
            (-114_713, 146_592),
            (-111_816, 147_802),
            (-110_997, 152_370),
            (-111_002, 154_204),
            (-114_706, 154_295),
            (-118_426, 154_215),
            (-118_445, 152_364),
        ],
    ),
];
const ROOM_RADIUS: i64 = 1000;
const FLOOR_HEIGHT: i32 = 500;

const DANGER: i32 = 300;
const DAMAGE: i32 = 10;
const DEMONIC_MS: u64 = 600_000;

/// 30, 25 … 5 seconds left.
const SECONDS_LEFT: [i32; 6] = [
    1_600_064, 1_600_065, 1_600_067, 1_600_068, 1_600_069, 1_600_070,
];
const DEMONIC_SYSTEM_WILL_ACTIVATE: i32 = 1_600_071;
const DEMONIC_SYSTEM_ACTIVATED: i32 = 1_802_319;
const MONITOR_THE_DAMAGE: i32 = 1_802_318;
const DANGER_INCREASING: i32 = 1_802_322;
const TOP_CENTER: i32 = 2;
const UI_REMOVE: i32 = 1;
const UI_NORNIL: i32 = 5;

/// Floor and room, from 0.
type RoomId = (usize, usize);

#[derive(Default)]
pub struct Room {
    points: i32,
    damage: i32,
    stage: usize,
    demonic: bool,
}

/// What goes on in the rooms where somebody has killed.
#[derive(Default)]
pub struct Rooms(HashMap<RoomId, Room>);

fn group_name((floor, room): RoomId) -> String {
    format!("Harnak_Floor_{}_Room_{}", floor + 1, room + 1)
}

/// Who stands in for `npc_id` of the spawn group `group`.
pub fn who_spawns(world: &World, group: Option<&str>, npc_id: i32) -> i32 {
    let demonic = MOBS.contains(&npc_id)
        && group.is_some_and(|group| {
            let rooms = &world.harnak_rooms.0;
            rooms
                .iter()
                .any(|(&id, room)| room.demonic && group_name(id) == group)
        });
    match npc_id {
        _ if !demonic => npc_id,
        NOCTUM => DEMONIC_NOCTUM,
        _ => npc_id + 8,
    }
}

fn room_of(world: &World, oid: i32) -> Option<RoomId> {
    let (x, y, z) = pos_of(world, oid)?;
    if instance_of(world, oid) != 0 {
        return None;
    }
    let floor = FLOORS
        .iter()
        .position(|(height, _)| (z - height).abs() < FLOOR_HEIGHT)?;
    let room = FLOORS[floor].1.iter().position(|&(rx, ry)| {
        let (dx, dy) = (i64::from(x - rx), i64::from(y - ry));
        dx * dx + dy * dy <= ROOM_RADIUS * ROOM_RADIUS
    })?;
    Some((floor, room))
}

fn players(world: &World, id: RoomId) -> Vec<i32> {
    let all = world.in_game_player_oids();
    all.filter(|&oid| room_of(world, oid) == Some(id)).collect()
}

fn tell(world: &World, id: RoomId, line: i32) {
    for player in players(world, id) {
        let pkt = sp::ex_show_screen_message_npc_string_effect(line, TOP_CENTER, 3000, false, &[]);
        send_to_player(world, player, pkt);
    }
}

fn count(world: &World, id: RoomId, now: i32, of: i32, line: i32) {
    for player in players(world, id) {
        let values = [-1, now, of, -1, -1];
        let pkt = sp::ex_send_ui_event_of_type(player, UI_NORNIL, values, line, &[]);
        send_to_player(world, player, pkt);
    }
}

/// The room's monsters give way to their twins, or the twins to them. Those
/// without a place of their own, escorts and avengers, go with them.
fn change_hands(world: &mut World, id: RoomId, demonic: bool) {
    let name = group_name(id);
    let spawns = &world.data.spawn_data.spawns;
    let group = spawns.iter().enumerate().find_map(|(s, spawn)| {
        let named = |g: &crate::data::spawn_data::SpawnGroup| g.name.as_deref() == Some(&name);
        spawn.groups.iter().position(named).map(|g| (s, g))
    });
    if let Some((spawn, group)) = group {
        spawn_scripts::despawn_group(world, spawn, group);
    }
    let mut left = Vec::new();
    world.objects.for_each_mut::<&Npc>(|npc| {
        let id = npc.npc_id;
        if MOBS.contains(&id) || (22939..=22946).contains(&id) || id == DEMONIC_NOCTUM {
            left.push(npc.object_id);
        }
    });
    for oid in left {
        if room_of(world, oid) == Some(id) {
            crate::game_loop::npc::despawn_npc_by_oid(world, oid);
        }
    }
    world.harnak_rooms.0.entry(id).or_default().demonic = demonic;
    if let Some((spawn, group)) = group {
        for oid in spawn_scripts::spawn_group(world, spawn, group) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
}

pub struct HarnakUndergroundRuinsZone;

impl HarnakUndergroundRuinsZone {
    fn next_stage(ctx: &mut QuestCtx, id: RoomId) {
        let event = format!("STAGE {} {}", id.0, id.1);
        let room = ctx.world.harnak_rooms.0.entry(id).or_default();
        let stage = room.stage;
        if let Some(&line) = SECONDS_LEFT.get(stage) {
            room.stage += 1;
            tell(ctx.world, id, line);
            ctx.add_timer(&event, 5000, 0, 0);
        } else if stage == SECONDS_LEFT.len() && room.damage >= DAMAGE {
            room.stage += 1;
            tell(ctx.world, id, DEMONIC_SYSTEM_WILL_ACTIVATE);
            change_hands(ctx.world, id, true);
            for player in players(ctx.world, id) {
                let seconds = (DEMONIC_MS / 1000) as i32;
                let pkt = sp::ex_send_ui_event(
                    player,
                    false,
                    false,
                    seconds,
                    0,
                    DEMONIC_SYSTEM_ACTIVATED,
                );
                send_to_player(ctx.world, player, pkt);
            }
            ctx.add_timer(&event, DEMONIC_MS, 0, 0);
        } else {
            if room.demonic {
                for player in players(ctx.world, id) {
                    let pkt = sp::ex_send_ui_event_of_type(player, UI_REMOVE, [0; 5], -1, &[]);
                    send_to_player(ctx.world, player, pkt);
                }
                change_hands(ctx.world, id, false);
            }
            ctx.world.harnak_rooms.0.remove(&id);
        }
    }
}

impl QuestScript for HarnakUndergroundRuinsZone {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "HarnakUndergroundRuinsZone"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn spawn_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// One in twenty glows.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        if ctx.roll(20) > 18 {
            ctx.npc_set_display_effect(ctx.npc, 1);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if let Some(id) = room_of(ctx.world, npc) {
            let room = ctx.world.harnak_rooms.0.entry(id).or_default();
            if room.points == DANGER {
                if room.stage >= 1 && !room.demonic {
                    room.damage = (room.damage + 1).min(DAMAGE);
                    let damage = room.damage;
                    count(ctx.world, id, damage, DAMAGE, MONITOR_THE_DAMAGE);
                }
                return;
            }
            room.points += 1;
            let points = room.points;
            if points == DANGER {
                ctx.add_timer(&format!("STAGE {} {}", id.0, id.1), 1000, 0, 0);
            }
            count(ctx.world, id, points, DANGER, DANGER_INCREASING);
        }
        let glows = ctx
            .world
            .objects
            .get_component::<Npc>(&npc)
            .is_some_and(|n| n.display_effect > 0);
        let killer = ctx.killing_playable();
        if glows
            && let Some((x, y, z, _)) = ctx.npc_location(npc)
            && let Some(avenger) = ctx.add_spawn(ctx.npc_id, (x, y, z, 0), true, 0, 0)
        {
            ctx.npc_add_damage_hate(avenger, killer, 500.0, 99_999.0);
            ctx.seed_npc_attack(avenger, killer);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let mut at = event
            .split(' ')
            .skip(1)
            .filter_map(|n| n.parse::<usize>().ok());
        if let (Some(floor), Some(room)) = (at.next(), at.next()) {
            Self::next_stage(ctx, (floor, room));
        }
    }
}

const KRAKIA: i32 = 22932;
const SEKNUS: i32 = 22938;
/// "I need help!", "I need heal!", "Come at me!"
const WHEN_STRUCK: [i32; 3] = [1_622_013, 1_622_014, 1_622_011];
/// "I'm going to back off for a bit!", "Only death awaits for the weak!"
const WHEN_FALLING: [i32; 2] = [1_622_015, 1_622_016];

/// `HurnakMobMsg`: what Noctum and her escort cry out.
pub struct HurnakMobMsg;

impl QuestScript for HurnakMobMsg {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "HurnakMobMsg"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn attack_npcs(&self) -> &[i32] {
        &[NOCTUM, KRAKIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[SEKNUS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if !ctx.is_oid_dead(npc) && !ctx.has_timer("ATTACK", npc, 0) {
            let wait = 3 + ctx.roll(7);
            ctx.add_timer("ATTACK", wait as u64 * 1000, npc, 0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let line = WHEN_FALLING[ctx.roll(2) as usize];
        ctx.npc_say(line);
    }

    /// `onEvent("ATTACK")` says the line whatever became of the NPC: one
    /// killed while the timer ran says it from its corpse (the timer dies
    /// with the corpse's decay).
    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let line = WHEN_STRUCK[ctx.roll(3) as usize];
        ctx.npc_say(line);
    }
}
