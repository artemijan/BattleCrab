//! `ai/areas/DragonValley`: the Saturday dragons and Fellow.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NO_ANTHARAS: &str = "Dragon Valley No Antharas";
const ANTHARAS: &str = "Dragon Valley Antharas";

/// `SpawnTemplate.spawnAll` for every template named `name`: each group is
/// placed and shown, its own respawn restored.
fn spawn_template(ctx: &mut QuestCtx, name: &str) {
    let world = &mut *ctx.world;
    let keys: Vec<(usize, usize)> = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .filter(|(_, t)| t.name.as_deref() == Some(name))
        .flat_map(|(s, t)| (0..t.groups.len()).map(move |g| (s, g)))
        .collect();
    for (spawn_idx, group_idx) in keys {
        world
            .spawn_respawn_overrides
            .remove(&(spawn_idx, group_idx));
        for oid in crate::game_loop::npc::spawn_scripts::spawn_group(world, spawn_idx, group_idx) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
}

/// `ai/areas/DragonValley/DragonValleySaturdaySpawn`: on Saturday (UTC here,
/// the JVM's zone in Java) Dragon Valley holds the Antharas dragons, other
/// days its usual monsters. Both templates are off by default.
///
/// Java quirks kept:
/// - The switch is made once, at boot. The scheduled re-run calls
///   `scheduleDragonValleySpawns` while `_isScheduling` is still set and
///   only clears the flag afterwards, so the re-run returns at once and
///   nothing switches again: a server booted on a Saturday keeps the
///   dragons all week, one booted on another day never gets them.
///
/// Not kept: the scheduled re-run itself, which does nothing.
pub struct DragonValleySaturdaySpawn;

impl QuestScript for DragonValleySaturdaySpawn {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DragonValleySaturdaySpawn"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DragonValley"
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
    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        // `Calendar.SATURDAY`.
        let saturday = crate::game_loop::upkeep::restart::calendar_day_of_week(now) == 7;
        spawn_template(ctx, if saturday { ANTHARAS } else { NO_ANTHARAS });
    }
}

const FELLOW: i32 = 31713;
const ANTHARAS_HEART: (i32, i32, i32) = (154376, 121290, -3807);
/// `LET_S_JOIN_OUR_FORCES_AND_FACE_THIS_TOGETHER`,
/// `BALTHUS_KNIGHTS_ARE_LOOKING_FOR_MERCENARIES`.
const FELLOW_TEXT: [i32; 2] = [1_803_685, 1_803_684];
const CHAT_TIMER: &str = "CHAT_TIMER";

/// `ai/areas/DragonValley/Fellow/Fellow`: a command channel of 27 to 300,
/// asked by its leader, goes to Antharas' heart, members above level 70
/// only. Fellow has no spawn on this dist.
pub struct Fellow;

impl QuestScript for Fellow {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Fellow"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DragonValley/Fellow"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FELLOW]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[FELLOW]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[FELLOW]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("31713.html".to_string())
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.add_timer(CHAT_TIMER, 5000, npc, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == CHAT_TIMER {
            let text = FELLOW_TEXT[ctx.roll(FELLOW_TEXT.len() as i32) as usize];
            ctx.npc_say(text);
            let npc = ctx.npc;
            ctx.add_timer(CHAT_TIMER, 30_000, npc, 0);
        }
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleToAntharas" {
            return None;
        }
        let Some((leader, members)) = ctx.command_channel() else {
            return Some("31713-01.html".to_string());
        };
        if leader != ctx.player || members.len() < 27 || members.len() > 300 {
            return Some("31713-01.html".to_string());
        }
        for member in members {
            let level = ctx
                .world
                .objects
                .get_component::<crate::model::Player>(&member)
                .map_or(0, |p| p.level);
            if level > 70 {
                let (x, y, z) = ANTHARAS_HEART;
                crate::game_loop::combat::death::teleport_player(ctx.world, member, x, y, z);
            }
        }
        None
    }
}
