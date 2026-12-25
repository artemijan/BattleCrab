//! Karaphon Habitat (instance template 253) — port of
//! `dist/game/data/scripts/instances/KaraphonHabitat/`: Dolkin's way in and
//! out for [`crate::scripts::quests::q10745_the_secret_ingredients`]. The Karaphon's death
//! sets the template's re-entry penalty (12 h 45 min).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const DOLKIN_INSTANCE: i32 = 34002;
const KARAPHON: i32 = 23459;
const TEMPLATE_ID: i32 = 253;

pub struct KaraphonHabitat;

impl QuestScript for KaraphonHabitat {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "KaraphonHabitat"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KaraphonHabitat"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DOLKIN_INSTANCE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KARAPHON]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let has_quest = ctx
            .with_other_quest(
                crate::scripts::quests::q10745_the_secret_ingredients::QUEST_NAME,
                |qs| qs.has_qs(),
            )
            .unwrap_or(false);
        if !has_quest {
            return None;
        }
        match event {
            "enter_instance" => {
                ctx.enter_instance(TEMPLATE_ID);
            }
            "exit_instance" => {
                let world = ctx.player_instance();
                if world != 0 {
                    ctx.finish_instance(world, 0);
                }
            }
            _ => {}
        }
        None
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.player_instance();
        if world != 0 {
            ctx.instance_set_reenter_time(world);
        }
    }
}
