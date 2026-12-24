//! Kelbim in the Atelia Castle, and the Teleport Devices to him and back —
//! port of `dist/game/data/scripts/ai/bosses/Kelbim/`, a grand boss of the open
//! world. He comes five minutes after a command channel is in; at 80, 60, 40,
//! 20 and 5% of his health he calls more of his guards each time, and all the
//! while he shakes the place under those who fight him.
//!
//! F242. Three of the four spells that shake the place were each one number
//! off in the list, so his Ultimate Protection was cast on the raid's side in
//! place of the Tornado Shackle, and Storm Rage in place of the Flame Thrower.
//! How many guards come was drawn anew for each of them, so there were hardly
//! ever the many that are meant. Members too far from the device were answered
//! with a page whose number was missing. After a server start the doors on the
//! way to him stayed shut while he was there. A death that was not by a
//! player's hand was followed by nothing.

use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones::players_in_zone;
use crate::network::server_packets as sp;
use crate::world::World;

pub const KELBIM: i32 = 26124;
const SINISTRA: i32 = 26126;
const DESTRA: i32 = 26127;
const GUARD: i32 = 26129;
/// Unseen, it casts his spells where somebody stands.
const SHOUT: i32 = 19597;
const ENTER_DEVICE: i32 = 34052;
const EXIT_DEVICE: i32 = 34053;
/// Everything the fight brings: what its end takes away.
const COURT: [i32; 6] = [KELBIM, SINISTRA, DESTRA, GUARD, SHOUT, EXIT_DEVICE];

/// `Kelbim Zone`.
pub const CASTLE: i32 = 60023;
const DOORS: [i32; 2] = [18_190_002, 18_190_004];
const ENTRANCE: (i32, i32, i32) = (-55_386, 58_939, -274);
const PLACE: (i32, i32, i32, i32) = (-56_340, 60_801, -269, 54_262);
const EXIT_PLACE: (i32, i32, i32, i32) = (-54_331, 58_331, -264, 16_292);
const FORTRESS: (i32, i32, i32) = (-55_730, 55_643, -1954);
const QUAKE: (i32, i32, i32) = (-55_754, 59_903, -269);

/// Meteor Crash, Water Drop Shackle, Tornado Shackle and Flame Thrower.
const AREA_SPELLS: [i32; 4] = [23693, 23694, 23695, 23700];
/// What calls more of his guards.
const MARKS: [f64; 5] = [0.80, 0.60, 0.40, 0.20, 0.05];
/// `Movie.SC_KELBIM_OPENING`.
const OPENING: i32 = 81;

/// `grandboss_data`'s statuses: the raid is in, and he with it.
const WAITING: i32 = 1;
const FIGHTING: i32 = 2;

/// How long he may go without a blow.
const IDLE_SECONDS: u64 = 900;
const WATCH_SECONDS: u64 = 10;
/// How long the castle stays open after his death.
const AFTER_MS: u64 = 1_800_000;

const BEGINS: &str = "stage_1_start";
const COMES: &str = "stage_1_kelbim_spawn";
const WATCH: &str = "check_activity_task";
const SHAKE: &str = "stage_all_random_area_attack";
const END: &str = "end_kelbim";
const TASKS: [&str; 5] = [BEGINS, COMES, WATCH, SHAKE, END];

const SCRIPT: &str = "Kelbim";

/// The fight in the Atelia Castle.
#[derive(Debug, Clone, Default)]
pub struct Fight {
    /// Kelbim himself, 0 before he comes.
    boss: i32,
    /// How many of [`MARKS`] are behind him.
    marks: usize,
    /// How long nobody has struck him.
    idle: u64,
}

fn raid(world: &World) -> Vec<i32> {
    let mut players = players_in_zone(world, CASTLE);
    players.retain(|&p| instance_of(world, p) == 0);
    players
}

fn cancel(world: &mut World) {
    for task in TASKS {
        world.script_timers.cancel(SCRIPT, task);
    }
}

fn begin(ctx: &mut QuestCtx) {
    cancel(ctx.world);
    ctx.world.kelbim = Some(Fight::default());
    grand_boss::set_status(ctx.world, KELBIM, WAITING);
    let minutes = ctx.world.cfg.grand_boss.kelbim_wait_minutes.max(0) as u64;
    ctx.add_timer(BEGINS, minutes * 60_000, 0, 0);
}

/// Out with everyone and everything the fight brought.
fn end(world: &mut World) {
    world.kelbim = None;
    cancel(world);
    for npc_id in COURT {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if instance_of(world, oid) == 0 {
                crate::game_loop::npc::delete_me(world, oid);
            }
        }
    }
    for player in raid(world) {
        let pick = world.roll(i32::MAX) as usize;
        crate::game_loop::combat::death::teleport_to_town(world, player, pick);
    }
}

/// He is back, or the server has started with him: the way to him opens.
/// Only his `unlock_kelbim` timer (`quake`) shakes the world; Java's
/// constructor opens the doors and sets him ALIVE without it.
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

/// `stage_all_spawn_minions`, the more the further he is.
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
            [SINISTRA, DESTRA][ctx.roll(2) as usize]
        };
        if let Some(guard) = ctx.add_spawn(npc_id, at, true, 0, 0) {
            ctx.npc_set_running(guard);
            ctx.npc_set_raid_minion(guard);
        }
    }
}

/// One of his spells, under more than half of them.
fn shake(ctx: &mut QuestCtx) {
    let boss = ctx.world.kelbim.as_ref().map_or(0, |f| f.boss);
    if crate::game_loop::npc::area::npc_in_combat(ctx.world, boss) {
        let spell = AREA_SPELLS[ctx.roll(AREA_SPELLS.len() as i32) as usize];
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
    let minutes = 1 + ctx.roll(2) as u64;
    ctx.add_timer(SHAKE, minutes * 60_000, 0, 0);
}

pub struct Kelbim;

impl QuestScript for Kelbim {
    fn id(&self) -> i32 {
        // A raid, not a quest.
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
        if !(min..=max).contains(&(members.len() as i32)) {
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
            let stage = fight.marks as i32 + 1;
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
                let minutes = 2 + ctx.roll(2) as u64;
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
