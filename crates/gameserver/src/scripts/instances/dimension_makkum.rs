//! Makkum in the Dimension (instance template 10658) — port of
//! `dist/game/data/scripts/instances/DimensionMakkum/`: one player against the
//! Dimensional Makkum, who is gone after seven minutes; quest 10658.
//!
//! F250: anyone of level 100 got in by the bypass, without the quest whose
//! Dimensional Traces open the way.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;

pub const TEMPLATE_ID: i32 = 10658;

const QUEST: &str = "Q10658_MakkumInTheDimension";
const LIAS: i32 = 34265;
const PIORE: i32 = 34290;
const DIMENSIONAL_MAKKUM: i32 = 26195;
const MAKKUM_AT: (i32, i32, i32, i32) = (185_064, -9610, -5488, 19610);

pub struct DimensionMakkum;

impl QuestScript for DimensionMakkum {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "DimensionMakkum"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DimensionMakkum"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LIAS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LIAS, PIORE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[PIORE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DIMENSIONAL_MAKKUM]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[DIMENSIONAL_MAKKUM]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "enter_instance" if ctx.npc_id == LIAS && ctx.other_quest_cond(QUEST) == 1 => {
                ctx.enter_instance(TEMPLATE_ID);
            }
            "exitInstance" if ctx.instance_template(ctx.player_instance()) == TEMPLATE_ID => {
                instances::exit(ctx.world, ctx.player);
            }
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34290.html".to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_show_summon_animation();
    }

    /// `onInstanceCreated`.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if ctx.instance_status(instance_id) == 0 {
            ctx.set_instance_status(instance_id, 1);
            ctx.add_spawn(DIMENSIONAL_MAKKUM, MAKKUM_AT, false, 430_000, instance_id);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        ctx.add_timer("spawn_piore", 4000, ctx.npc, 0);
        for player in ctx.instance_players(world) {
            ctx.with_player_quest(player, QUEST, |quest| {
                if quest.is_cond(1) {
                    quest.set_cond(2, true);
                }
            });
        }
        let minutes = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, minutes);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let world = ctx.npc_instance();
        if let Some(at) = ctx.npc_location(ctx.npc) {
            ctx.add_spawn(PIORE, at, false, 300_000, world);
        }
    }
}
