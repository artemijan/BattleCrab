//! Dark Cloud Mansion (instance template 9) — port of
//! `dist/game/data/scripts/instances/DarkCloudMansion/`: two players through
//! five rooms of Beleth's, for the crystal that hides them from his demons.
//! Parme's Healers; six monoliths to touch in the right order; the rows of
//! Shadow Columns, two of each seven rows' five beyond harm; and the seven
//! samples, three of them real, to be found without a miss.
//!
//! The instance's status is the stage of the way:
//! 0 start, 1 hall, 2 room A, 3 hall, 4 monoliths, 5 hall, 6 room C,
//! 7 columns, 8 room C again, 9 the samples, 10 done.
//!
//! F247: a false sample that was struck stayed behind when the seven were
//! taken away, so each miss left one more standing in the room.

use crate::game_loop::combat::damage_message::is_invul;
use crate::game_loop::npc::death::despawn_npc_by_oid;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;

pub const TEMPLATE_ID: i32 = 9;

const YIYEN: i32 = 32282;
const FAITH: i32 = 32288;
const ADVERSITY: i32 = 32289;
const ADVENTURE: i32 = 32290;
const TRUTH: i32 = 32291;
const MONOLITH: i32 = 32324;
const COLUMN: i32 = 22402;

const PARME_HEALER: i32 = 22400;
const BELETH_SUBORDINATE: [i32; 3] = [22272, 22273, 22274];
const MONOLITH_PRIVATES: [i32; 2] = [18369, 18370];
const BELETH_SAMPLE: [i32; 7] = [18371, 18372, 18373, 18374, 18375, 18376, 18377];

const INCARNATION: (i32, i32) = (5441, 1);
const CONTAMINATED_CRYSTAL: i32 = 9690;

const START_DOOR: i32 = 24230001;
const ROOM_A_DOOR: i32 = 24230002;
const ROOM_B_DOOR: i32 = 24230005;
const ROOM_C_DOOR: i32 = 24230003;
const ROOM_D_DOOR: i32 = 24230004;
const ROOM_E_DOOR: i32 = 24230006;

const SPAWN_CHAT: [i32; 5] = [
    1800043, // I'm the real one!
    1800044, // Pick me!
    1800045, // Trust me!
    1800046, // Not that dude, I'm the real one!
    1800047, // Don't be fooled! Don't be fooled! I'm the real one!!
];
const DECAY_CHAT: [i32; 3] = [
    1800051, // I'm the real one! Phew!!
    1800052, // Can't you even find out?
    1800053, // Find me!
];
const SUCCESS_CHAT: [i32; 4] = [
    1800054, // Huh?! How did you know it was me?
    1800055, // Excellent choice! Teehee!
    1800056, // You've done well!
    1800057, // Oh... very sensible?
];
const FAIL_CHAT: [i32; 2] = [
    1800049, // You've been fooled!
    1800050, // Sorry, but...I'm the fake one.
];

/// Room E's monsters in their script value: a real one, and one struck.
const REAL: i32 = 1;
const STRUCK: i32 = -1;
/// Of those who come to room C behind the players' backs.
const SECOND_WAVE: i32 = 8;

pub struct DarkCloudMansion;

fn any_of(ctx: &QuestCtx, list: &[i32]) -> i32 {
    list[ctx.roll(list.len() as i32) as usize]
}

/// One of `ids` beside the in-context NPC.
fn spawn_beside(ctx: &mut QuestCtx, world: i32, ids: &[i32]) {
    let (npc, id) = (ctx.npc, any_of(ctx, ids));
    if let Some(at) = ctx.npc_location(npc) {
        ctx.spawn_in_instance(world, id, at);
    }
}

fn subordinates(ctx: &QuestCtx, world: i32) -> Vec<i32> {
    BELETH_SUBORDINATE
        .iter()
        .flat_map(|&id| ctx.instance_alive_npcs(world, id))
        .collect()
}

fn samples(ctx: &QuestCtx, world: i32) -> Vec<i32> {
    let npcs = ctx.world.instances.get(world).map(|i| i.npcs.clone());
    npcs.into_iter()
        .flatten()
        .filter(|&o| {
            crate::game_loop::npc::npc_id_of(ctx.world, o)
                .is_some_and(|id| BELETH_SAMPLE.contains(&id))
        })
        .collect()
}

fn spawn_room_e(ctx: &mut QuestCtx, world: i32) {
    let mut npcs = ctx.spawn_instance_group(world, "roomE");
    for &npc in &npcs {
        let line = any_of(ctx, &SPAWN_CHAT);
        ctx.npc_say_of(npc, line);
    }
    for _ in 0..3 {
        if npcs.is_empty() {
            return;
        }
        let real = npcs.remove(ctx.roll(npcs.len() as i32) as usize);
        ctx.set_npc_script_value_of(real, REAL);
    }
}

/// A sample is struck, or dies of it.
fn strike_sample(ctx: &mut QuestCtx, world: i32) {
    if !BELETH_SAMPLE.contains(&ctx.npc_id) || ctx.instance_param(world, "blocked") != 0 {
        return;
    }
    let npc = ctx.npc;
    let value = ctx.npc_script_value();
    if value != STRUCK {
        ctx.set_npc_script_value(STRUCK);
        if value == REAL {
            let found = ctx.instance_param(world, "found") + 1;
            ctx.set_instance_param(world, "found", found);
            ctx.npc_say(any_of(ctx, &SUCCESS_CHAT));
            if found == 3 {
                ctx.set_instance_status(world, 10);
                ctx.remove_instance_npcs(world);
                ctx.spawn_instance_group(world, "roomEClear");
            } else {
                ctx.add_timer("DELETE_ONE", 1500, npc, 0);
            }
        } else {
            ctx.set_instance_param(world, "blocked", 1);
            ctx.set_instance_param(world, "found", 0);
            ctx.npc_say(any_of(ctx, &FAIL_CHAT));
            ctx.add_timer("CHAT", 4000, npc, 0);
            ctx.add_timer("DELETE", 4500, npc, 0);
        }
    }
    ctx.open_close_instance_door(world, ROOM_E_DOOR, false);
}

/// A monolith is touched.
fn touch_monolith(ctx: &mut QuestCtx, world: i32) {
    if ctx.instance_status(world) != 4 || ctx.npc_script_value() == STRUCK {
        return;
    }
    let current = ctx.instance_param(world, "current") as i32;
    if ctx.npc_script_value() == current {
        let npc = ctx.npc;
        ctx.set_npc_script_value(STRUCK);
        ctx.npc_do_cast(npc, npc, INCARNATION);
        ctx.set_instance_param(world, "current", i64::from(current) + 1);
        if current + 1 == 6 {
            ctx.set_instance_status(world, 5);
            ctx.spawn_instance_group(world, "roomBClear");
            ctx.spawn_instance_group(world, "hall");
            ctx.despawn_instance_group(world, "roomB");
        }
    } else {
        spawn_beside(ctx, world, &MONOLITH_PRIVATES);
    }
    ctx.open_close_instance_door(world, ROOM_B_DOOR, false);
}

impl QuestScript for DarkCloudMansion {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "DarkCloudMansion"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DarkCloudMansion"
    }
    fn start_npcs(&self) -> &[i32] {
        &[YIYEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[YIYEN, TRUTH]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MONOLITH, TRUTH, FAITH, ADVERSITY, ADVENTURE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[
            COLUMN,
            PARME_HEALER,
            18371,
            18372,
            18373,
            18374,
            18375,
            18376,
            18377,
        ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            COLUMN,
            PARME_HEALER,
            22272,
            22273,
            22274,
            18371,
            18372,
            18373,
            18374,
            18375,
            18376,
            18377,
        ]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == YIYEN {
            ctx.enter_instance(TEMPLATE_ID);
        } else if ctx.instance_template(ctx.npc_instance()) == TEMPLATE_ID {
            instances::exit(ctx.world, ctx.player);
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        match ctx.npc_id {
            MONOLITH => {
                touch_monolith(ctx, world);
                return None;
            }
            FAITH => ctx.open_close_instance_door(world, ROOM_A_DOOR, true),
            ADVERSITY => ctx.open_close_instance_door(world, ROOM_B_DOOR, true),
            ADVENTURE if ctx.instance_status(world) == 7 => {
                for npc in ctx.spawn_instance_group(world, "roomC") {
                    ctx.set_npc_script_value_of(npc, SECOND_WAVE);
                }
                ctx.set_instance_status(world, 8);
                ctx.open_close_instance_door(world, ROOM_D_DOOR, true);
            }
            TRUTH if ctx.quest_items_count(CONTAMINATED_CRYSTAL) == 0 => {
                ctx.give_items(CONTAMINATED_CRYSTAL, 1);
            }
            _ => {}
        }
        ctx.show_npc_chat_window();
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world = ctx.npc_instance();
        if ctx.instance_status(world) != 9 {
            return;
        }
        match event {
            "DELETE_ONE" => ctx.delete_npc(),
            "CHAT" => {
                for npc in samples(ctx, world) {
                    if ctx.npc_script_value_of(npc) == REAL {
                        let line = any_of(ctx, &DECAY_CHAT);
                        ctx.npc_say_of(npc, line);
                    }
                }
            }
            "DELETE" => {
                for npc in samples(ctx, world) {
                    despawn_npc_by_oid(ctx.world, npc);
                }
                ctx.set_instance_param(world, "blocked", 0);
                spawn_room_e(ctx, world);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match (ctx.npc_id, ctx.instance_status(world)) {
            (PARME_HEALER, 2)
                if crate::game_loop::space::position::pos_of(ctx.world, ctx.player)
                    .is_some_and(|p| p.1 < 179_986) =>
            {
                ctx.open_close_instance_door(world, ROOM_A_DOOR, false);
            }
            (COLUMN, 7) => {
                ctx.open_close_instance_door(world, ROOM_D_DOOR, false);
                if is_invul(ctx.world, ctx.npc) && ctx.roll(100) < 12 {
                    spawn_beside(ctx, world, &BELETH_SUBORDINATE);
                }
            }
            (_, 9) => strike_sample(ctx, world),
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        let status = ctx.instance_status(world);
        let cleared = match status {
            0..=2 => ctx.instance_all_alive_npcs(world).is_empty(),
            3 | 5 | 6 => subordinates(ctx, world).is_empty(),
            8 => !subordinates(ctx, world)
                .iter()
                .any(|&n| ctx.npc_script_value_of(n) == SECOND_WAVE),
            9 => {
                strike_sample(ctx, world);
                false
            }
            _ => false,
        };
        if !cleared {
            return;
        }
        ctx.set_instance_status(world, status + 1);
        match status {
            0 => {
                ctx.spawn_instance_group(world, "hall");
                ctx.open_close_instance_door(world, START_DOOR, true);
            }
            1 => {
                ctx.spawn_instance_group(world, "roomA");
                ctx.open_close_instance_door(world, ROOM_A_DOOR, true);
            }
            2 => {
                ctx.spawn_instance_group(world, "roomAClear");
                ctx.spawn_instance_group(world, "hall");
            }
            3 => {
                ctx.open_close_instance_door(world, ROOM_B_DOOR, true);
                let mut desks = ctx.spawn_instance_group(world, "roomB");
                let mut order = 0;
                while !desks.is_empty() {
                    let desk = desks.remove(ctx.roll(desks.len() as i32) as usize);
                    ctx.set_npc_script_value_of(desk, order);
                    order += 1;
                }
            }
            5 => {
                ctx.spawn_instance_group(world, "roomC");
                ctx.open_close_instance_door(world, ROOM_C_DOOR, true);
            }
            6 => {
                ctx.spawn_instance_group(world, "roomD");
                ctx.open_close_instance_door(world, ROOM_D_DOOR, true);
                for row in 1..=7 {
                    let mut columns = ctx.spawn_instance_group(world, &format!("roomD{row}"));
                    for _ in 0..2.min(columns.len()) {
                        let column = columns.remove(ctx.roll(columns.len() as i32) as usize);
                        ctx.npc_set_invul(column, true);
                    }
                }
            }
            _ => {
                ctx.open_close_instance_door(world, ROOM_E_DOOR, true);
                spawn_room_e(ctx, world);
            }
        }
    }
}
