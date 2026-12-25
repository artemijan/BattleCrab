//! Eva's Hidden Space (instance template 217) — port of
//! `dist/game/data/scripts/instances/EvasHiddenSpace/`: Cerenas lets the
//! player in to see Eva's Avatar, twice on the way of
//! [`crate::scripts::quests::q10369_noblesse_soul_testing`].

use crate::game_loop::quests::{QuestCtx, QuestScript};

const CERENAS: i32 = 31281;
const EVAS_AVATAR: i32 = 33686;
const TEMPLATE_ID: i32 = 217;
const QUEST: &str = "Q10369_NoblesseSoulTesting";

/// Lets the player of the quest's `ctx` in, and moves the quest on.
pub(in crate::scripts) fn enter(ctx: &mut QuestCtx) {
    if ctx.enter_instance(TEMPLATE_ID).is_none() {
        return;
    }
    match ctx.cond() {
        14 => ctx.set_cond(15, false),
        17 => ctx.set_cond(18, false),
        _ => {}
    }
}

pub struct EvasHiddenSpace;

impl QuestScript for EvasHiddenSpace {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "EvasHiddenSpace"
    }
    fn html_dir(&self) -> &'static str {
        "instances/EvasHiddenSpace"
    }
    fn start_npcs(&self) -> &[i32] {
        &[CERENAS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[CERENAS, EVAS_AVATAR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[EVAS_AVATAR]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// Java registers the first talk and never answers it, so the Avatar
    /// shows no page and its `33686.html`, with the Back button out of the
    /// instance, is never seen. It is shown here.
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33686.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "enterInstance" => {
                if ctx.other_quest_completed(QUEST) {
                    return Some("31281-01.html".to_string());
                }
                if ctx.other_quest_cond(QUEST) == 0 {
                    return Some("31281.html".to_string());
                }
                ctx.with_other_quest(QUEST, enter);
            }
            "exitInstance" => {
                let world = ctx.player_instance();
                if world != 0 {
                    ctx.finish_instance(world, 0);
                }
            }
            _ => {}
        }
        None
    }
}
