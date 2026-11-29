//! `ai/bosses/TowerOfInsolence`: the rooftop's weekday bosses (`Anais`,
//! `Galaxia`, `Juriel`, `Phiriel`) and the `RamdalGroup` climb.
//!
//! - **The rooftop.** Each of the four comes at 22:30 on its weekday (Monday
//!   to Thursday) at the same point (115213, 16623, 10080), and leaves a
//!   minute before its next appearance. A kill waits for the next weekday.
//! - **The climb.** Ramdal comes at 16:30 and 21:30 at the tower's foot.
//!   Each kill brings the next boss one floor up: Hallate, Kiege, Mardil,
//!   Ranku, Korim, the Queen of Darkness, Kernon, Rafael, Golkonda, Malisha,
//!   Shuriel and finally Galaxia. Every one of them leaves a minute before
//!   the next 16:30 or 21:30.
//!
//! The four Java classes are one shape with a different id and pattern, so
//! they are one [`WeeklyBoss`] with four constructors.
//!
//! # Java quirks kept
//!
//! - A boss that is never killed leaves a minute before its next time and is
//!   not brought back: only a kill (or a restart) starts the next wait. So a
//!   rooftop boss nobody kills is gone until the server restarts, and so is
//!   Ramdal.
//! - The `nextRespawnTime > 0` branches always wait: the pattern's next
//!   moment is always ahead, so the immediate spawns never happen.
//! - A boss spawned within a minute of the next pattern time has no despawn
//!   (`addSpawn` ignores a delay that is not positive).
//! - Galaxia (25450) at the top of the climb brings nothing.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::cron::SchedulingPattern;

/// `getNextRespawnTime`: milliseconds to the pattern's next moment.
fn next_respawn_time(ctx: &QuestCtx, pattern: &str) -> i64 {
    SchedulingPattern::parse(pattern)
        .and_then(|p| p.delay_from(ctx.world.now_millis()))
        .unwrap_or(0)
}

/// `addSpawn(id, loc, false, getDespawnTime())`: gone a minute before the
/// pattern's next moment.
fn spawn(ctx: &mut QuestCtx, pattern: &str, npc_id: i32, (x, y, z): (i32, i32, i32)) {
    let despawn = next_respawn_time(ctx, pattern) - 60_000;
    ctx.add_spawn(npc_id, (x, y, z, 0), false, despawn.max(0) as u64, 0);
}

/// The `startQuestTimer(event, getNextRespawnTime())` / `addSpawn` pair
/// the constructors and kills share.
fn wait_or_spawn(
    ctx: &mut QuestCtx,
    pattern: &str,
    event: &str,
    npc_id: i32,
    loc: (i32, i32, i32),
) {
    let next = next_respawn_time(ctx, pattern);
    if next > 0 {
        ctx.start_quest_timer_for(event, next as u64, 0, 0, false);
    } else {
        spawn(ctx, pattern, npc_id, loc);
    }
}

const ROOFTOP: (i32, i32, i32) = (115213, 16623, 10080);

/// `Anais`, `Galaxia`, `Juriel` and `Phiriel`.
pub struct WeeklyBoss {
    name: &'static str,
    npc: [i32; 1],
    pattern: &'static str,
    event: &'static str,
}

impl WeeklyBoss {
    pub const fn anais() -> Self {
        Self {
            name: "Anais",
            npc: [29207],
            pattern: "30 22 * * 1",
            event: "respawn_anais",
        }
    }
    pub const fn galaxia() -> Self {
        Self {
            name: "Galaxia",
            npc: [29208],
            pattern: "30 22 * * 2",
            event: "respawn_galaxia",
        }
    }
    pub const fn juriel() -> Self {
        Self {
            name: "Juriel",
            npc: [29209],
            pattern: "30 22 * * 3",
            event: "respawn_juriel",
        }
    }
    pub const fn phiriel() -> Self {
        Self {
            name: "Phiriel",
            npc: [29210],
            pattern: "30 22 * * 4",
            event: "respawn_phiriel",
        }
    }
}

impl QuestScript for WeeklyBoss {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/TowerOfInsolence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &self.npc
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        wait_or_spawn(ctx, self.pattern, self.event, self.npc[0], ROOFTOP);
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event.eq_ignore_ascii_case(self.event) {
            spawn(ctx, self.pattern, self.npc[0], ROOFTOP);
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        wait_or_spawn(ctx, self.pattern, self.event, self.npc[0], ROOFTOP);
    }
}

const RAMDAL: i32 = 25444;
const RAMDAL_LOC: (i32, i32, i32) = (112565, 16055, -4376);
const RAMDAL_RESPAWN_PATTERN: &str = "30 16 * * * | 30 21 * * *";
const RESPAWN_RANDAL: &str = "respawn_randal";

/// Each climb boss and the one its death brings, with where.
const CLIMB: [(i32, i32, (i32, i32, i32)); 12] = [
    (RAMDAL, 25220, (114635, 18179, -2896)), // Hallate
    (25220, 25968, (113205, 17440, -1408)),  // Kiege
    (25968, 25447, (114660, 13914, 64)),     // Mardil
    (25447, 25970, (114503, 19846, 936)),    // Ranku
    (25970, 25092, (112970, 14285, 1944)),   // Korim
    (25092, 25973, (110912, 15914, 2952)),   // Queen of Darkness
    (25973, 25054, (114646, 13517, 3968)),   // Kernon
    (25054, 25976, (112366, 16992, 4976)),   // Rafael
    (25976, 25126, (112422, 15014, 5984)),   // Golkonda
    (25126, 25979, (114641, 16071, 7000)),   // Malisha
    (25979, 25143, (114243, 14482, 7992)),   // Shuriel
    (25143, 25450, (113430, 14836, 9560)),   // Galaxia
];

const CLIMB_IDS: [i32; 13] = [
    RAMDAL, 25220, 25968, 25447, 25970, 25092, 25973, 25054, 25976, 25126, 25979, 25143, 25450,
];

/// `ai/bosses/TowerOfInsolence/RamdalGroup`.
pub struct RamdalGroup;

impl QuestScript for RamdalGroup {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RamdalGroup"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/TowerOfInsolence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &CLIMB_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        wait_or_spawn(
            ctx,
            RAMDAL_RESPAWN_PATTERN,
            RESPAWN_RANDAL,
            RAMDAL,
            RAMDAL_LOC,
        );
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event.eq_ignore_ascii_case(RESPAWN_RANDAL) {
            spawn(ctx, RAMDAL_RESPAWN_PATTERN, RAMDAL, RAMDAL_LOC);
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killed = ctx.npc_id;
        if let Some(&(_, next, loc)) = CLIMB.iter().find(|(id, ..)| *id == killed) {
            spawn(ctx, RAMDAL_RESPAWN_PATTERN, next, loc);
        }
        if killed == RAMDAL {
            wait_or_spawn(
                ctx,
                RAMDAL_RESPAWN_PATTERN,
                RESPAWN_RANDAL,
                RAMDAL,
                RAMDAL_LOC,
            );
        }
    }
}
