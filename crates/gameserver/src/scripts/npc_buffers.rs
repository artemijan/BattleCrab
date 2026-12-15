//! NpcBuffers — port of `ai/others/NpcBuffers` (`NpcBuffers`, `NpcBufferAI`
//! and `NpcBuffersData.xml`, kept here as a table): an NPC a player sets
//! down (birthday cakes, the holiday tree, the protection stones) casts its
//! buff while it stands, as long as its summoner is a player.
//!
//! - F144: Java's data gives cake 106 the buff 22250 and cake 139 the buff
//!   22035, but 106 comes from skill 22034 and 139 from 22249, each the id
//!   just before its own buff. The port pairs 106 with 22035 and 139 with
//!   22250.
//! - F145: `NpcBufferAI` calls `npc.doCast(skill)` with no target set, and
//!   the `TARGET` handler returns nothing for a null target, so a buffer
//!   whose skill targets one creature (cake 139, the protection stones)
//!   never casts. The port aims those at the summoner, whose own buff level
//!   the protection stones already scale from.
//! - F146: with no reuse delay, Java reschedules the task at 0 ms, a spin
//!   that tries to cast without pause. The port tries again after the reuse
//!   delay, or after a second when there is none.
//! - F147: 22035's `NOT_FRIEND` from an NPC comes down to
//!   `player.isAutoAttackable(npc)`, false for a cake, so it buffs nobody.
//!   The datapack entry is `FRIEND`, as the holiday tree's 2139 is.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// (npc, skill, level, scale-to level or -1, initial delay in seconds).
const BUFFERS: [(i32, i32, i32, i32, u64); 6] = [
    (106, 22035, 1, -1, 1),  // Birthday Cake (F144)
    (139, 22250, 1, -1, 1),  // Birthday Cake (F144)
    (13007, 2139, 1, -1, 1), // Special Christmas Tree
    (13423, 11360, 1, 3, 3), // Protection Stone
    (13424, 11367, 1, 3, 3), // Protection Stone
    (13425, 11368, 1, 3, 3), // Protection Stone
];
const NPCS: [i32; 6] = [106, 139, 13007, 13423, 13424, 13425];

/// F146: the retry when the skill has no reuse delay.
const NO_REUSE_RETRY_MS: u64 = 1000;

const BUFF: &str = "NPC_BUFF";

pub struct NpcBuffers;

fn buffer(npc_id: i32) -> Option<(i32, i32, i32, u64)> {
    BUFFERS
        .iter()
        .find(|(id, ..)| *id == npc_id)
        .map(|&(_, skill, level, scale, delay)| (skill, level, scale, delay))
}

/// `NpcBufferAI.getSkill`: with a scale, one level above the summoner's
/// current one, up to the cap.
fn level_for(ctx: &QuestCtx, summoner: i32, skill: i32, level: i32, scale: i32) -> i32 {
    if scale < 1 {
        return level;
    }
    ctx.world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&summoner)
        .and_then(|b| {
            b.0.iter()
                .find(|e| e.skill_id == skill)
                .map(|e| e.skill_level)
        })
        .map_or(level, |current| {
            if scale > current {
                current + 1
            } else {
                current
            }
        })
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

    /// Java returns null: the registration only keeps the default page away.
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

    /// `NpcBufferAI.run`.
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
            .has_component::<crate::model::Player>(&summoner)
        {
            return;
        }
        let level = level_for(ctx, summoner, skill, level, scale);
        let Some(template) = ctx.world.data.skill_data.get(skill, level) else {
            return;
        };
        let reuse = u64::try_from(template.reuse_delay).unwrap_or(0);
        // F145: one-creature skills go to the summoner.
        let target = if template.target_type == crate::model::skill::target::TargetType::Target {
            summoner
        } else {
            npc
        };
        ctx.npc_cast(npc, target, skill, level);
        let next = if reuse > 0 { reuse } else { NO_REUSE_RETRY_MS };
        ctx.add_timer(BUFF, next, npc, 0);
    }
}
