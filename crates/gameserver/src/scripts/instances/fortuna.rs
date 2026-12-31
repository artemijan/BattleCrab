use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;

const TEMPLATE: i32 = 179;
const FULL: usize = 7;

const ARCAN_IZAEL: i32 = 32894;
const IZAEL: i32 = 33153;
const RON: i32 = 25825;
const MUKSHU: i32 = 25838;
const MUKSHU_SPOT: (i32, i32, i32, i32) = (41904, -175_320, -7974, 26675);

const CHECK: &str = "check_fortuna_status";
const BOSS_PAUSE: &str = "boss_pause";
/// A half-minute pause follows these waves.
const BOSS_WAVES: [i32; 6] = [10, 15, 18, 22, 25, 26];
const MUKSHU_AND_HORNAFI: i32 = 25;
const LAST_WAVE: i32 = 27;

const TOP_CENTER: i32 = 2;
const BOTTOM_RIGHT: i32 = 8;

const DARKNESS_SWALLOW_EVERYTHING_AWAY: i32 = 8_888_008;
const I_NOW_HAVE_TO_GO_AND_HANDLE_IT: i32 = 8_888_010;

pub struct Fortuna;

fn wave_line(wave: i32) -> Option<i32> {
    Some(match wave {
        1 => 8_888_002,
        4 => 8_888_003,
        6 => 8_888_005,
        10 => 8_888_027,
        11 => 8_888_004,
        15 => 8_888_029,
        16 => 8_888_013,
        18 => 8_888_031,
        19 => 8_888_016,
        20 => 8_888_007,
        22 => 8_888_030,
        23 => DARKNESS_SWALLOW_EVERYTHING_AWAY,
        25 => 8_888_028,
        26 => I_NOW_HAVE_TO_GO_AND_HANDLE_IT,
        27 => 8_888_033,
        _ => return None,
    })
}

fn say(ctx: &mut QuestCtx, world: i32, line: i32) {
    ctx.instance_screen_message_npc_string(world, line, TOP_CENTER, 10_000, true, &[]);
}

fn next_wave(ctx: &mut QuestCtx, world: i32) {
    let wave = ctx.instance_status(world) + 1;
    ctx.set_instance_status(world, wave);
    if wave == LAST_WAVE {
        ctx.spawn_instance_group(world, "fortuna_last_boss");
    } else {
        ctx.spawn_instance_group(world, &format!("fortuna_{wave}"));
    }
    if wave == MUKSHU_AND_HORNAFI {
        ctx.add_spawn(MUKSHU, MUKSHU_SPOT, false, 0, world);
    }
    match wave_line(wave) {
        Some(line) if [10, 15, 18, 22, 25, LAST_WAVE].contains(&wave) => {
            ctx.instance_screen_message_npc_string(world, line, BOTTOM_RIGHT, 6000, true, &[]);
        }
        Some(line) => say(ctx, world, line),
        None => {}
    }
}

impl QuestScript for Fortuna {
    fn id(&self) -> i32 {
        // -1: an instance script, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Fortuna"
    }
    fn html_dir(&self) -> &'static str {
        "instances/Fortuna"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ARCAN_IZAEL, IZAEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ARCAN_IZAEL, IZAEL]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ARCAN_IZAEL, IZAEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[RON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "32894-1.htm" | "32894-2.htm" | "33153-1.htm" | "33153-2.htm" => {
                return Some(event.to_string());
            }
            "request_enter_fortuna" if ctx.npc_id == ARCAN_IZAEL => {
                ctx.enter_instance(TEMPLATE);
            }
            "request_re_enter_fortuna" if ctx.npc_id == ARCAN_IZAEL => {
                let world = ctx
                    .party_members()
                    .into_iter()
                    .map(|m| crate::game_loop::helpers::instance_of(ctx.world, m))
                    .find(|&w| {
                        ctx.instance_template(w) == TEMPLATE && ctx.instance_players(w).len() < FULL
                    });
                if let Some(world) = world {
                    instances::enter(ctx.world, ctx.player, world);
                }
            }
            _ => {}
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, _first_enter: bool) {
        if let Some(izael) = ctx.instance_npc(world, IZAEL)
            && ctx.npc_script_value_of(izael) == 0
        {
            ctx.set_npc_script_value_of(izael, 1);
            ctx.add_timer(CHECK, 61_000, izael, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (izael, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if event == BOSS_PAUSE {
            next_wave(ctx, world);
            if ctx.instance_status(world) != LAST_WAVE {
                ctx.add_timer(CHECK, 5000, izael, 0);
            }
            return;
        }
        let wave = ctx.instance_status(world);
        // Cleared when only Izael is left alive.
        let cleared = ctx.instance_all_alive_npcs(world).len() == 1;
        if cleared && BOSS_WAVES.contains(&wave) {
            match wave {
                25 => say(ctx, world, DARKNESS_SWALLOW_EVERYTHING_AWAY),
                26 => say(ctx, world, I_NOW_HAVE_TO_GO_AND_HANDLE_IT),
                _ => {}
            }
            ctx.add_timer(BOSS_PAUSE, 30_000, izael, 0);
            return;
        }
        if cleared {
            next_wave(ctx, world);
        }
        let delay = match wave {
            3 | 5 => 15_000,
            9 => 35_000,
            _ => 5000,
        };
        ctx.add_timer(CHECK, delay, izael, 0);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) == TEMPLATE {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        }
    }
}
