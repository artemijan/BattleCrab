//! The Altar of Shilen (instance template 194) — port of
//! `dist/game/data/scripts/instances/AltarOfShilen/`: two floors where five
//! offerings die, one every three minutes, unless the floor's guardian falls
//! first; a third held by the Etina; and the altar, which gives Maliss and
//! Isadora half their life back every three minutes.
//!
//! F248: the list of players, the count of the dead, the clock and the altar
//! were one for every party inside; here each has its own. The offerings never
//! left their place. From the altar on the first and the second floor only
//! those went up who went before the captain opened the next door, and they
//! landed up to 194 off (the template's id, given as the scatter). Each hidden
//! spot of the third floor called six Etina for every player near, every two
//! seconds without an end; here once, and so a door stays open when none is
//! left to open it. Maliss rose once for every player. The last offering was
//! announced anew every second.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use commons::number::ToNumber;
use network::server_packets::{earthquake, ex_send_ui_event_of_type};

pub const TEMPLATE_ID: i32 = 194;

const GEORGIO: i32 = 33515;
const LOGART_VAN_DYKE: i32 = 34331;
const DINFORD: i32 = 34332;
const ISADORA: i32 = 25856;
const MALISS: i32 = 25855;
/// She who drops.
const LAST_MALISS: i32 = 25876;
const EXECUTOR_CAPTAIN: i32 = 23131;
const ETINA_BLADESMAN: i32 = 23138;
const CORRUPTED_CAPTAIN: i32 = 25857;
const CORRUPTED_HIGH_PRIEST: i32 = 25858;
const RITUAL_ALTAR_1: i32 = 19121;
const RITUAL_ALTAR_2: i32 = 19122;
const SHILLIEN_ALTAR: i32 = 19123;
const INVISIBLE: i32 = 8561;
/// Gospel, priest, protector, punisher, commination, dark manager.
const ETINA: [i32; 6] = [23132, 23133, 23134, 23135, 23136, 23137];
/// Whose death opens which door of the third floor.
const DOOR_KEEPERS: [(i32, i32, &str); 3] = [
    (23132, 25_180_004, "CLOSE_4"),
    (23134, 25_180_005, "CLOSE_5"),
    (23135, 25_180_006, "CLOSE_6"),
];
/// The offerings of the first and of the second floor.
const OFFERINGS: [i32; 2] = [19142, 19147];

const PROTECTED_ALTAR: (i32, i32) = (14496, 1);

const FLOOR_DOORS: [i32; 3] = [25_180_001, 25_180_002, 25_180_003];
const ALTAR_DOOR: i32 = 25_180_007;

const LAST_MALISS_AT: (i32, i32, i32, i32) = (178_146, 14356, -13688, 0);
const SECOND_FLOOR: (i32, i32, i32) = (179_357, 13664, -9828);
const THIRD_FLOOR: (i32, i32, i32) = (179_354, 12922, -12776);

/// Seconds to an offering, and to the altar's blessing.
const ALTAR_TIME: i64 = 180;

const TOP_CENTER: i32 = 2;
const MIDDLE_CENTER: i32 = 5;
const UI_REMOVE: i32 = 1;
const UI_GP_TIMER: i32 = 4;
const UI_NORNIL: i32 = 5;

const SACRIFICE_KILLED_S1_LEFT: i32 = 2_518_001;
const ALL_OFFERINGS_SACRIFICED: i32 = 2_518_002;
const SACRIFICE_LEFT_S1: i32 = 2_518_003;
const STOP_THE_ALTAR: i32 = 2_518_004;
const ALTAR_HAS_STOPPED: i32 = 2_518_005;
const ALTAR_IS_STARTING: i32 = 2_518_006;
const FOCUS_FIRE_THE_ALTAR: i32 = 2_518_007;
const ALTAR_SUSPENDED: i32 = 2_518_008;
const ALTAR_DESTROYED: i32 = 2_518_011;
const MOVE_TO_THE_NEXT_FLOOR: i32 = 2_518_015;
const CAPTAIN_IS_BLESSED: i32 = 2_518_016;
const HIGH_PRIEST_IS_BLESSED: i32 = 2_518_017;
const ACTIVATED_IN_10_SECONDS: i32 = 1_034_718;
const ACTIVATED_IN_5_SECONDS: i32 = 1_034_719;

/// I need help! … Only death awaits for the weak!
const SHOUTS: std::ops::RangeInclusive<i32> = 1_622_009..=1_622_020;

const TIME: &str = "time";
const VICTIMS: &str = "victims";
const KILLS: &str = "kills";

const ATTACK_NPCS: &[i32] = &[
    23132, 23133, 23134, 23135, 23136, 23137, 23126, 23127, 23128, 23129, 23130, 23139, 23140,
    23141, 23142,
];

pub struct AltarOfShilen;

fn banner(ctx: &mut QuestCtx, world: i32, text: i32, ms: i32) {
    ctx.instance_screen_message_npc_string(world, text, MIDDLE_CENTER, ms, false, &[]);
}

fn bar(ctx: &QuestCtx, world: i32, kind: i32, values: [i32; 5], text: i32, params: &[&str]) {
    for player in ctx.instance_players(world) {
        let pkt = ex_send_ui_event_of_type(player, kind, values, text, params);
        send_to_player(ctx.world, player, pkt);
    }
}

fn quake(ctx: &QuestCtx, world: i32, intensity: i32) {
    for player in ctx.instance_players(world) {
        if let Some((x, y, z)) = pos_of(ctx.world, player) {
            let pkt = earthquake(x, y, z, intensity, 5);
            send_to_player(ctx.world, player, pkt);
        }
    }
}

/// Five offerings to a floor, and the clock on the altar.
fn start_sacrifice(ctx: &mut QuestCtx, world: i32) {
    banner(ctx, world, STOP_THE_ALTAR, 6000);
    ctx.set_instance_param(world, VICTIMS, 5);
    ctx.set_instance_param(world, TIME, ALTAR_TIME);
    if let Some(altar) = ctx.instance_npc(world, SHILLIEN_ALTAR) {
        ctx.add_repeating_timer("SACRIFICE", 1000, altar, 0);
    }
}

fn stop_sacrifice(ctx: &mut QuestCtx, world: i32) {
    if let Some(altar) = ctx.instance_npc(world, SHILLIEN_ALTAR) {
        ctx.cancel_timer("SACRIFICE", altar, 0);
    }
    bar(ctx, world, UI_REMOVE, [0; 5], -1, &[]);
}

/// `VictimDefeatTask`.
fn sacrifice(ctx: &mut QuestCtx, world: i32) {
    let altar = ctx.npc;
    let time = ctx.instance_param(world, TIME);
    let victims = ctx.instance_param(world, VICTIMS);
    let left = victims.to_string();
    let values = [-1, time.to_i32(), 0, -1, -1];
    bar(ctx, world, UI_GP_TIMER, values, SACRIFICE_LEFT_S1, &[&left]);
    if time > 1 {
        ctx.set_instance_param(world, TIME, time - 1);
        return;
    }
    let victims = victims - 1;
    ctx.set_instance_param(world, TIME, ALTAR_TIME);
    ctx.set_instance_param(world, VICTIMS, victims);
    quake(ctx, world, 20);
    ctx.instance_screen_message_npc_string(
        world,
        SACRIFICE_KILLED_S1_LEFT,
        MIDDLE_CENTER,
        3000,
        false,
        &[&victims.to_string()],
    );
    let first_floor = ctx.instance_status(world) == 2;
    let offering = OFFERINGS[usize::from(!first_floor)] + 4 - victims.to_i32();
    if let Some(offering) = ctx.instance_npc(world, offering) {
        ctx.delete_npc_of(offering);
    }
    if victims == 1 {
        let blessed = if first_floor {
            CAPTAIN_IS_BLESSED
        } else {
            HIGH_PRIEST_IS_BLESSED
        };
        banner(ctx, world, blessed, 10_000);
    } else if victims <= 0 {
        ctx.cancel_timer("SACRIFICE", altar, 0);
        ctx.add_timer("LOST", 3000, altar, 0);
    }
}

/// The last altar's second.
fn altar_tick(ctx: &mut QuestCtx, world: i32) {
    let altar = ctx.npc;
    if [MALISS, ISADORA]
        .iter()
        .all(|&b| ctx.instance_alive_npcs(world, b).is_empty())
    {
        bar(ctx, world, UI_REMOVE, [0; 5], ALTAR_SUSPENDED, &[]);
        banner(ctx, world, ALTAR_HAS_STOPPED, 5000);
        ctx.set_instance_status(world, 8);
        ctx.spawn_in_instance(world, LAST_MALISS, LAST_MALISS_AT);
        ctx.delete_npc();
        return;
    }
    let time = ctx.instance_param(world, TIME);
    if time <= 0 {
        return;
    }
    if time == ALTAR_TIME {
        banner(ctx, world, ALTAR_IS_STARTING, 5000);
    }
    let values = [time.to_i32(), 0, 0, 0, 0];
    bar(ctx, world, UI_NORNIL, values, ALTAR_SUSPENDED, &[]);
    ctx.set_instance_param(world, TIME, time - 1);
    match time - 1 {
        9 => banner(ctx, world, ACTIVATED_IN_10_SECONDS, 5000),
        4 => banner(ctx, world, ACTIVATED_IN_5_SECONDS, 5000),
        0 => {
            banner(ctx, world, FOCUS_FIRE_THE_ALTAR, 5000);
            ctx.npc_do_cast(altar, altar, PROTECTED_ALTAR);
            let monsters = ctx.instance_alive_monsters(world);
            for npc in ctx.visible_npcs(altar, Some(8000)) {
                if monsters.contains(&npc) {
                    ctx.restore_hp_fraction(npc, 0.5);
                }
            }
            quake(ctx, world, 30);
            ctx.add_timer("ALTAR_AGAIN", 15_000, altar, 0);
        }
        _ => {}
    }
}

/// Up, with all who stand by and live.
fn go_up(ctx: &mut QuestCtx, world: i32, group: &str, (x, y, z): (i32, i32, i32)) {
    let altar = ctx.npc;
    for player in ctx.visible_players(altar, 1000) {
        if !ctx.is_oid_dead(player) {
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
    }
    if ctx.instance_param(world, group) != 0 {
        return;
    }
    ctx.set_instance_param(world, group, 1);
    for npc in ctx.spawn_instance_group(world, group) {
        match npc_id_of(ctx.world, npc) {
            Some(CORRUPTED_HIGH_PRIEST) => ctx.npc_set_invul(npc, true),
            Some(INVISIBLE) => ctx.add_repeating_timer("CHECK_PLAYER", 2000, npc, 0),
            _ => {}
        }
    }
}

/// A floor's guardian: three officers shield them, and their death opens the
/// way up.
fn guarded_floor(ctx: &mut QuestCtx, world: i32, officer: i32, guardian: i32) {
    if ctx.npc_id == officer {
        let kills = ctx.instance_param(world, KILLS) + 1;
        ctx.set_instance_param(world, KILLS, kills);
        if kills >= 3 {
            for npc in ctx.instance_alive_npcs(world, guardian) {
                ctx.npc_set_invul(npc, false);
            }
        }
    } else if ctx.npc_id == guardian {
        ctx.set_instance_param(world, KILLS, 0);
        stop_sacrifice(ctx, world);
        banner(ctx, world, MOVE_TO_THE_NEXT_FLOOR, 5000);
        let status = ctx.instance_status(world);
        ctx.set_instance_status(world, status + 1);
    }
}

impl QuestScript for AltarOfShilen {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "AltarOfShilen"
    }
    fn html_dir(&self) -> &'static str {
        "instances/AltarOfShilen"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LOGART_VAN_DYKE, RITUAL_ALTAR_1, RITUAL_ALTAR_2, DINFORD]
    }
    fn attack_npcs(&self) -> &[i32] {
        ATTACK_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            EXECUTOR_CAPTAIN,
            CORRUPTED_CAPTAIN,
            ETINA_BLADESMAN,
            CORRUPTED_HIGH_PRIEST,
            23132,
            23134,
            23135,
            LAST_MALISS,
        ]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        // `onInstanceCreated`.
        if ctx.instance_status(instance_id) == 0 {
            ctx.set_instance_status(instance_id, 1);
            ctx.spawn_instance_group(instance_id, "general");
            ctx.spawn_instance_group(instance_id, "first_floor");
            for npc in ctx.instance_alive_npcs(instance_id, CORRUPTED_CAPTAIN) {
                ctx.npc_set_invul(npc, true);
            }
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == GEORGIO {
            ctx.enter_instance(TEMPLATE_ID);
            return None;
        }
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        let status = ctx.instance_status(world);
        match (ctx.npc_id, event, status) {
            (LOGART_VAN_DYKE, "open_door", 1 | 3 | 5) => {
                let door = FLOOR_DOORS[status.to_usize() / 2];
                ctx.open_close_instance_door(world, door, true);
                ctx.set_instance_status(world, status + 1);
                if status < 5 {
                    start_sacrifice(ctx, world);
                }
            }
            (RITUAL_ALTAR_1, "teleport1", 3..) => go_up(ctx, world, "second_floor", SECOND_FLOOR),
            (RITUAL_ALTAR_2, "teleport2", 5..) => go_up(ctx, world, "third_floor", THIRD_FLOOR),
            (DINFORD, "final_door", 6) => {
                ctx.open_close_instance_door(world, ALTAR_DOOR, true);
                ctx.set_instance_status(world, 7);
                ctx.set_instance_param(world, TIME, ALTAR_TIME);
                if let Some(altar) = ctx.instance_npc(world, SHILLIEN_ALTAR) {
                    ctx.add_timer("ALTAR_STARTS", 5000, altar, 0);
                }
                ctx.delete_npc();
            }
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        let page = match (ctx.npc_id, ctx.instance_status(world)) {
            (LOGART_VAN_DYKE, 1 | 2) => "34331.html",
            (LOGART_VAN_DYKE, 3 | 4) => "34331-01.html",
            (LOGART_VAN_DYKE, 5..) => "34331-02.html",
            (RITUAL_ALTAR_1, 3..) => "19121.html",
            (RITUAL_ALTAR_2, 5..) => "19122.html",
            (DINFORD, 5..) => "34332.html",
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        match event {
            "SACRIFICE" => sacrifice(ctx, world),
            "LOST" => {
                banner(ctx, world, ALL_OFFERINGS_SACRIFICED, 3000);
                ctx.finish_instance(world, 1);
            }
            "CHECK_PLAYER" => {
                let target = ctx
                    .visible_players(npc, 400)
                    .into_iter()
                    .find(|&p| !ctx.is_oid_dead(p));
                let (Some(player), Some(at)) = (target, ctx.npc_location(npc)) else {
                    return;
                };
                ctx.cancel_timer("CHECK_PLAYER", npc, 0);
                for id in ETINA {
                    // `addSpawn`'s random offset: 50 to 100 off on each axis.
                    if let Some(etina) = ctx.add_spawn(id, at, true, 0, world) {
                        ctx.npc_attack_player_desire(etina, player);
                    }
                }
            }
            "ALTAR_STARTS" => ctx.add_repeating_timer("ALTAR", 1000, npc, 0),
            "ALTAR" => altar_tick(ctx, world),
            "ALTAR_AGAIN" => ctx.set_instance_param(world, TIME, ALTAR_TIME),
            _ => {
                let keeper = DOOR_KEEPERS.iter().find(|k| k.2 == event);
                if let Some(&(id, door, _)) = keeper
                    && !ctx.instance_alive_npcs(world, id).is_empty()
                {
                    ctx.open_close_instance_door(world, door, false);
                }
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.instance_template(ctx.npc_instance()) == TEMPLATE_ID && ctx.roll(30) < 3 {
            let npc = ctx.npc;
            ctx.npc_say_known_of(npc, SHOUTS.start() + ctx.roll(12));
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match ctx.instance_status(world) {
            2 => guarded_floor(ctx, world, EXECUTOR_CAPTAIN, CORRUPTED_CAPTAIN),
            4 => guarded_floor(ctx, world, ETINA_BLADESMAN, CORRUPTED_HIGH_PRIEST),
            6 => {
                let keeper = DOOR_KEEPERS.iter().find(|k| k.0 == ctx.npc_id);
                let altar = ctx.instance_npc(world, SHILLIEN_ALTAR);
                if let (Some(&(_, door, close)), Some(altar)) = (keeper, altar) {
                    ctx.open_close_instance_door(world, door, true);
                    ctx.cancel_timer(close, altar, 0);
                    ctx.add_timer(close, 5000, altar, 0);
                }
            }
            8 if ctx.npc_id == LAST_MALISS => {
                ctx.instance_screen_message_npc_string(
                    world,
                    ALTAR_DESTROYED,
                    TOP_CENTER,
                    5000,
                    true,
                    &[],
                );
                ctx.finish_instance(world, 1);
            }
            _ => {}
        }
    }
}
