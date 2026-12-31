use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::bosses::fight_state::KelbimFight;
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::grand_boss::{KELBIM, KELBIM_CASTLE};
use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones::open_world_players_in_zone;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use network::server_packets as sp;

const SINISTRA: i32 = 26126;
const DESTRA: i32 = 26127;
const GUARD: i32 = 26129;
const SHOUT: i32 = 19597;
const ENTER_DEVICE: i32 = 34052;
const EXIT_DEVICE: i32 = 34053;
const COURT: [i32; 6] = [KELBIM, SINISTRA, DESTRA, GUARD, SHOUT, EXIT_DEVICE];

const DOORS: [i32; 2] = [18_190_002, 18_190_004];
const ENTRANCE: (i32, i32, i32) = (-55_386, 58_939, -274);
const PLACE: (i32, i32, i32, i32) = (-56_340, 60_801, -269, 54_262);
const EXIT_PLACE: (i32, i32, i32, i32) = (-54_331, 58_331, -264, 16_292);
const FORTRESS: (i32, i32, i32) = (-55_730, 55_643, -1954);
const QUAKE: (i32, i32, i32) = (-55_754, 59_903, -269);

const AREA_SPELLS: [i32; 4] = [23693, 23694, 23695, 23700];
const MARKS: [f64; 5] = [0.80, 0.60, 0.40, 0.20, 0.05];
const OPENING: i32 = 81;

const WAITING: i32 = 1;
const FIGHTING: i32 = 2;

const IDLE_SECONDS: u64 = 900;
const WATCH_SECONDS: u64 = 10;
const AFTER_MS: u64 = 1_800_000;

const BEGINS: &str = "stage_1_start";
const COMES: &str = "stage_1_kelbim_spawn";
const WATCH: &str = "check_activity_task";
const SHAKE: &str = "stage_all_random_area_attack";
const END: &str = "end_kelbim";
const TASKS: [&str; 5] = [BEGINS, COMES, WATCH, SHAKE, END];

const SCRIPT: &str = "Kelbim";

fn raid(world: &World) -> Vec<i32> {
    open_world_players_in_zone(world, KELBIM_CASTLE)
}

fn cancel(world: &mut World) {
    for task in TASKS {
        world.script_timers.cancel(SCRIPT, task);
    }
}

fn begin(ctx: &mut QuestCtx) {
    cancel(ctx.world);
    ctx.world.kelbim = Some(KelbimFight::default());
    grand_boss::set_status(ctx.world, KELBIM, WAITING);
    let minutes = ctx.world.cfg.grand_boss.kelbim_wait_minutes.to_u64();
    ctx.add_timer(BEGINS, minutes * 60_000, 0, 0);
}

fn end(world: &mut World) {
    world.kelbim = None;
    cancel(world);
    super::clear_raid(world, &COURT, KELBIM_CASTLE);
}

/// `quake` shakes the world: only for his return by the `unlock_kelbim` timer.
pub fn reset(world: &mut World, quake: bool) {
    end(world);
    for door in DOORS {
        set_door_by_id(world, door, true);
    }
    if grand_boss::status(world, KELBIM) != Some(grand_boss::ALIVE) {
        grand_boss::set_status(world, KELBIM, grand_boss::ALIVE);
    }
    if quake {
        let (x, y, z) = QUAKE;
        world.broadcast_to_all_online(&sp::earthquake(x, y, z, 20, 10));
    }
}

fn call_guards(ctx: &mut QuestCtx, stage: i32) {
    let Some(at) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let at = (at.0, at.1, at.2, 0);
    let between = |ctx: &QuestCtx, from: i32, to: i32| from + ctx.roll(to - from + 1);
    let guards = between(ctx, stage * 5 / 2, stage * 5);
    let guardians = between(ctx, stage, stage * 2);
    for i in 0..guards + guardians {
        let npc_id = if i < guards {
            GUARD
        } else {
            *ctx.pick(&[SINISTRA, DESTRA])
        };
        if let Some(guard) = ctx.add_spawn(npc_id, at, true, 0, 0) {
            ctx.npc_set_running(guard);
            ctx.npc_set_raid_minion(guard);
        }
    }
}

fn shake(ctx: &mut QuestCtx) {
    let boss = ctx.world.kelbim.as_ref().map_or(0, |f| f.boss);
    if crate::game_loop::npc::area::npc_in_combat(ctx.world, boss) {
        let spell = *ctx.pick(&AREA_SPELLS);
        for player in raid(ctx.world) {
            if is_dead(ctx.world, player) || ctx.roll(100) <= 40 {
                continue;
            }
            let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, player)
            else {
                continue;
            };
            if let Some(shout) = ctx.add_spawn(SHOUT, (x, y, z + 20, 0), true, 60_000, 0) {
                ctx.npc_do_cast(shout, shout, (spell, 1));
            }
        }
    }
    let minutes = 1 + ctx.roll(2).to_u64();
    ctx.add_timer(SHAKE, minutes * 60_000, 0, 0);
}

pub struct Kelbim;

impl QuestScript for Kelbim {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Kelbim"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENTER_DEVICE, EXIT_DEVICE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENTER_DEVICE, EXIT_DEVICE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ENTER_DEVICE, EXIT_DEVICE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[KELBIM]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[KELBIM]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == EXIT_DEVICE {
            let (x, y, z) = FORTRESS;
            ctx.teleport_to(x, y, z);
            return None;
        }
        Some("34052.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id != ENTER_DEVICE {
            return None;
        }
        if grand_boss::status(ctx.world, KELBIM)? != grand_boss::ALIVE {
            return Some("34052-1.html".to_string());
        }
        let cfg = &ctx.world.cfg.grand_boss;
        let (min, max) = (cfg.kelbim_min_players, cfg.kelbim_max_players);
        let members = ctx.players_for_each(true, true);
        let near = |&member: &i32| ctx.in_range_of_npc(member, 1000, true);
        if ctx.group_leader().is_none() || !members.iter().all(near) {
            let page = ctx.get_htm("34052-2.html");
            return Some(page.replace("%min%", &min.to_string()));
        }
        if !ctx.leads_group() {
            return Some("34052-3.html".to_string());
        }
        if !(min..=max).contains(&members.len().to_i32()) {
            let page = ctx.get_htm("34052-2.html");
            return Some(page.replace("%min%", &min.to_string()));
        }
        begin(ctx);
        let (x, y, z) = ENTRANCE;
        for member in members {
            ctx.retarget(member);
            ctx.teleport_scattered(x, y, z);
        }
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, health) = (ctx.npc, ctx.npc_hp_ratio());
        let Some(fight) = &mut ctx.world.kelbim else {
            return;
        };
        if fight.boss != npc {
            return;
        }
        fight.idle = 0;
        if fight.marks < MARKS.len() && health < MARKS[fight.marks] {
            fight.marks += 1;
            let stage = fight.marks.to_i32() + 1;
            call_guards(ctx, stage);
        }
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let npc = ctx.npc;
        if ctx.world.kelbim.as_ref().is_none_or(|f| f.boss != npc) {
            return;
        }
        ctx.world.kelbim = None;
        cancel(ctx.world);
        ctx.add_spawn(EXIT_DEVICE, EXIT_PLACE, false, AFTER_MS, 0);
        for door in DOORS {
            set_door_by_id(ctx.world, door, false);
        }
        ctx.add_timer(END, AFTER_MS, 0, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == END {
            end(ctx.world);
            return;
        }
        if ctx.world.kelbim.is_none() {
            return;
        }
        match event {
            BEGINS => {
                grand_boss::set_status(ctx.world, KELBIM, FIGHTING);
                let players = raid(ctx.world);
                ctx.play_movie_group(&players, OPENING);
                ctx.add_timer(COMES, 25_000, 0, 0);
            }
            COMES => {
                let boss = ctx.add_spawn(KELBIM, PLACE, false, 0, 0).unwrap_or(0);
                if let Some(fight) = &mut ctx.world.kelbim {
                    fight.boss = boss;
                }
                ctx.add_repeating_timer(WATCH, WATCH_SECONDS * 1000, 0, 0);
                let minutes = 2 + ctx.roll(2).to_u64();
                ctx.add_timer(SHAKE, minutes * 60_000, 0, 0);
            }
            SHAKE => shake(ctx),
            WATCH => {
                let Some(fight) = &mut ctx.world.kelbim else {
                    return;
                };
                fight.idle += WATCH_SECONDS;
                if fight.idle >= IDLE_SECONDS {
                    end(ctx.world);
                    grand_boss::set_status(ctx.world, KELBIM, grand_boss::ALIVE);
                }
            }
            _ => {}
        }
    }
}
