//! Toyron AI — port of `dist/game/data/scripts/ai/areas/TalkingIsland/Toyron/`.
//! The Museum's curator: his chat window follows
//! [`crate::scripts::quests::q10542_searching_for_new_power`] inside the Museum Dungeon, and his
//! `museum_teleport` takes the player back out.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10542_searching_for_new_power as q10542;

const TOYRON: i32 = 33004;
/// The Museum Dungeon's template.
const TEMPLATE_ID: i32 = 182;
const MUSEUM_OUT: (i32, i32, i32) = (-111_464, 255_828, -1440);

pub struct Toyron;

impl QuestScript for Toyron {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Toyron"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Toyron"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TOYRON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TOYRON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TOYRON]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[TOYRON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "museum_teleport" {
            let world = ctx.player_instance();
            if world != 0 && ctx.instance_template(world) == TEMPLATE_ID {
                ctx.finish_instance(world, 0);
            } else {
                ctx.teleport_to(MUSEUM_OUT.0, MUSEUM_OUT.1, MUSEUM_OUT.2);
            }
        }
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_set_invul(npc, true);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        let mut html = "33004.html";
        if world != 0 && ctx.instance_template(world) == TEMPLATE_ID {
            let cond = ctx
                .with_other_quest(q10542::QUEST_NAME, |qs| qs.has_qs().then(|| qs.cond()))
                .flatten();
            match cond {
                Some(3) => html = "33004-01.html",
                Some(4) => html = "33004-02.html",
                _ => {}
            }
        }
        Some(html.to_string())
    }
}
