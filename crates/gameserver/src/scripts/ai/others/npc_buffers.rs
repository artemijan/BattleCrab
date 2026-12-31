use crate::game_loop::quests::{QuestCtx, QuestScript};

/// (npc, skill, level, scale-to level or -1, initial delay in seconds).
const BUFFERS: [(i32, i32, i32, i32, u64); 6] = [
    (106, 22035, 1, -1, 1),
    (139, 22250, 1, -1, 1),
    (13007, 2139, 1, -1, 1),
    (13423, 11360, 1, 3, 3),
    (13424, 11367, 1, 3, 3),
    (13425, 11368, 1, 3, 3),
];
const NPCS: [i32; 6] = [106, 139, 13007, 13423, 13424, 13425];

const NO_REUSE_RETRY_MS: u64 = 1000;

const BUFF: &str = "NPC_BUFF";

pub struct NpcBuffers;

fn buffer(npc_id: i32) -> Option<(i32, i32, i32, u64)> {
    BUFFERS
        .iter()
        .find(|(id, ..)| *id == npc_id)
        .map(|&(_, skill, level, scale, delay)| (skill, level, scale, delay))
}

/// With a scale, the level is one above the summoner's current one, up to the
/// cap.
fn level_for(ctx: &QuestCtx, summoner: i32, skill: i32, level: i32, scale: i32) -> i32 {
    if scale < 1 {
        return level;
    }
    crate::game_loop::skills::effects::maybe_buff_level(ctx.world, summoner, skill).map_or(
        level,
        |current| {
            if scale > current {
                current + 1
            } else {
                current
            }
        },
    )
}

impl QuestScript for NpcBuffers {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "NpcBuffers"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/NpcBuffers"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// Registered only so that the default page does not open.
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let Some((.., delay)) = buffer(ctx.npc_id) else {
            return;
        };
        let npc = ctx.npc;
        ctx.add_timer(BUFF, delay * 1000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != BUFF {
            return;
        }
        let npc = ctx.npc;
        let Some((skill, level, scale, _)) = buffer(ctx.npc_id) else {
            return;
        };
        if !ctx.world.objects.contains_id(&npc)
            || crate::game_loop::helpers::is_dead(ctx.world, npc)
        {
            return;
        }
        let summoner = ctx.npc_summoner(npc);
        if !ctx
            .world
            .objects
            .has_component::<data::model::Player>(&summoner)
        {
            return;
        }
        let level = level_for(ctx, summoner, skill, level, scale);
        let Some(template) = ctx.world.data.skill_data.get(skill, level) else {
            return;
        };
        let reuse = u64::try_from(template.reuse_delay).unwrap_or(0);
        // A one-creature skill needs a target or it is never cast: aim it at
        // the summoner.
        let target = if template.target_type == data::model::skill::target::TargetType::Target {
            summoner
        } else {
            npc
        };
        ctx.npc_cast(npc, target, skill, level);
        let next = if reuse > 0 { reuse } else { NO_REUSE_RETRY_MS };
        ctx.add_timer(BUFF, next, npc, 0);
    }
}
