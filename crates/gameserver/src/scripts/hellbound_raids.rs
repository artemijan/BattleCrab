//! `ai/areas/Hellbound/Satina` and `Ryuminir`: two raid bosses the script
//! brings out every Saturday (Satina 14:00, Ryuminir 12:00) on one of two
//! spots, for an hour. Satina's arrival is announced on screen to everyone
//! on the island (`hellboud_island1`).
//!
//! Both Java classes are the same code with different constants, so they
//! share it here. The start task is a script timer on no NPC; the delete task
//! is a timer on the spawned boss.
//!
//! Java quirks kept:
//! - The tasks are static, and `onKill` fires for every NPC of the boss id.
//!   Both ids also have ordinary spawns in `Hellbound.xml`. Killing one of
//!   those cancels the scripted boss's hour (so it stays until killed) and
//!   moves the start to the next Saturday. A kill on Saturday just before the
//!   hour therefore skips that week's spawn.
//! - The task's "delete the previous boss" branch never runs: each start
//!   builds a fresh task whose NPC field is empty.
//! - The island zone (a 20 000-radius circle round -12499, 282346) does not
//!   reach either of Satina's spots, so players fighting her don't see the
//!   announcement; players on the island's west side do.
//! - The day check is `Calendar.DAY_OF_WEEK == 7` (Saturday), always true at
//!   the pattern's own time. Times are UTC here, the server's zone in Java.
//!
//! Not kept: `addSpawn`'s summon animation (`isSummonSpawn`), which the port
//! has no flag for.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ALIVE_MS: u64 = 3_600_000;
/// `addSpawn`'s heading.
const HEADING: i32 = 49151;

struct Raid {
    npc_id: i32,
    spawns: [(i32, i32, i32); 2],
    pattern: &'static str,
    start_event: &'static str,
    delete_event: &'static str,
    announce: bool,
}

const SATINA: Raid = Raid {
    npc_id: 25934,
    spawns: [(7647, 242440, -2429), (8209, 236339, -2290)],
    pattern: "0 14 * * 6",
    start_event: "SATINA_START",
    delete_event: "SATINA_DELETE",
    announce: true,
};

const RYUMINIR: Raid = Raid {
    npc_id: 25936,
    spawns: [(20970, 256781, -1350), (21537, 251284, -1458)],
    pattern: "0 12 * * 6",
    start_event: "RYUMINIR_START",
    delete_event: "RYUMINIR_DELETE",
    announce: false,
};

/// `ScriptZone hellboud_island1` (sic).
const ISLAND_ZONE: &str = "hellboud_island1";

/// `getNextRespawn() - System.currentTimeMillis()`, armed as the start task
/// (a same-name timer is replaced, which is the `_startTask.cancel`).
fn schedule_start(ctx: &mut QuestCtx, raid: &Raid) {
    let now = ctx.world.now_millis();
    let delay = commons::cron::SchedulingPattern::parse(raid.pattern)
        .and_then(|p| p.delay_from(now))
        .unwrap_or(0)
        .max(0) as u64;
    ctx.add_timer(raid.start_event, delay, 0, 0);
}

/// `ZONE.broadcastPacket(new ExShowScreenMessage(text, 6000))`. The zone has
/// no stats, so its members are everyone inside its shape.
fn announce(ctx: &mut QuestCtx, text: &str) {
    let world = &mut *ctx.world;
    let Some(zone) = world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == ISLAND_ZONE)
    else {
        return;
    };
    let players: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| crate::game_loop::helpers::in_zone(world, oid, zone))
        .collect();
    let pkt = crate::network::server_packets::ex_show_screen_message(text, 2, 6000);
    for oid in players {
        crate::game_loop::helpers::send_to_player(world, oid, pkt.clone());
    }
}

fn on_load(ctx: &mut QuestCtx, raid: &Raid) {
    schedule_start(ctx, raid);
}

fn on_timer_event(ctx: &mut QuestCtx, raid: &Raid, event: &str) {
    if event == raid.start_event {
        let saturday =
            crate::game_loop::upkeep::restart::calendar_day_of_week(ctx.world.now_millis()) == 7;
        if !saturday {
            schedule_start(ctx, raid);
            return;
        }
        let (x, y, z) = raid.spawns[ctx.world.roll(raid.spawns.len() as i32) as usize];
        let Some(boss) = ctx.add_spawn(raid.npc_id, (x, y, z, HEADING), false, 0, 0) else {
            return;
        };
        ctx.add_timer(raid.delete_event, ALIVE_MS, boss, 0);
        if raid.announce {
            announce(ctx, "Raidboss: Vampire Queen Satina - Spawned");
        }
    } else if event == raid.delete_event {
        // `deleteMe(npc)`: rearm the start, then remove the boss.
        schedule_start(ctx, raid);
        let boss = ctx.npc;
        if boss != 0 {
            ctx.delete_npc_of(boss);
        }
    }
}

fn on_kill(ctx: &mut QuestCtx, raid: &Raid) {
    schedule_start(ctx, raid);
    crate::game_loop::quests::timers::cancel_shared(ctx.world, raid.delete_event);
}

pub struct Satina;

impl QuestScript for Satina {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Satina"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Hellbound"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SATINA.npc_id]
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        on_load(ctx, &SATINA);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        on_timer_event(ctx, &SATINA, event);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        on_kill(ctx, &SATINA);
    }
}

pub struct Ryuminir;

impl QuestScript for Ryuminir {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Ryuminir"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Hellbound"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn kill_npcs(&self) -> &[i32] {
        &[RYUMINIR.npc_id]
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        on_load(ctx, &RYUMINIR);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        on_timer_event(ctx, &RYUMINIR, event);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        on_kill(ctx, &RYUMINIR);
    }
}
