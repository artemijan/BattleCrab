use crate::game_loop::quests::{QuestCtx, QuestScript};

const MONSTERS: [i32; 8] = [18319, 18320, 18321, 18322, 18323, 18324, 18325, 18326];

const ON_SPAWN: [i32; 3] = [1_010_400, 1_010_401, 1_010_402];
const ON_ATTACK: [i32; 3] = [1_010_403, 1_010_404, 1_010_405];
const ON_KILL: [i32; 3] = [1_010_406, 1_010_407, 1_010_408];

const CHANCE_TO_SHOUT_ON_ATTACK: i32 = 33;
const DESPAWN_MS: u64 = 50_000;

pub struct WarriorFishingBlock;

fn random_line(ctx: &QuestCtx, lines: &[i32; 3]) -> i32 {
    *ctx.pick(lines)
}

impl QuestScript for WarriorFishingBlock {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WarriorFishingBlock"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.cancel_timer("SPAWN", npc, 0);
        ctx.cancel_timer("DESPAWN", npc, 0);
        ctx.add_timer("SPAWN", 2000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "SPAWN" => {
                let target = ctx
                    .npc_target(npc)
                    .filter(|t| ctx.world.objects.has_component::<data::model::Player>(t));
                let Some(target) = target else {
                    ctx.delete_npc_of(npc);
                    return;
                };
                let name = crate::game_loop::helpers::player_name_or_empty(ctx.world, target);
                let line = random_line(ctx, &ON_SPAWN);
                crate::game_loop::npc::say::npc_say_param(ctx.world, npc, line, Some(&name));
                crate::game_loop::npc::minions::add_hate(ctx.world, npc, target, 2000.0);
                ctx.add_timer("DESPAWN", DESPAWN_MS, npc, target);
            }
            "DESPAWN" => ctx.delete_npc_of(npc),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.roll(100) < CHANCE_TO_SHOUT_ON_ATTACK {
            let (npc, line) = (ctx.npc, random_line(ctx, &ON_ATTACK));
            ctx.npc_say_of(npc, line);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, killer) = (ctx.npc, ctx.player);
        let line = random_line(ctx, &ON_KILL);
        ctx.npc_say_of(npc, line);
        ctx.cancel_timer("DESPAWN", npc, killer);
    }
}
