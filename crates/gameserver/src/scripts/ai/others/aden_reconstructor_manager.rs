//! `AdenReconstructorManager` — port of `ai/others/AdenReconstructorManager`.
//! Moe and Eeny call for donations every five minutes: three lines, a
//! second apart.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NPCS: [i32; 2] = [
    33584, // Moe
    33581, // Eeny
];

const THE_LAND_OF_ADEN_IS_IN_NEED_OF_MATERIALS: i32 = 1_811_313;
const PLEASE_DONATE_ANY_UNUSED_MATERIALS: i32 = 1_811_314;
const YOU_LL_RECEIVE_A_GIFT_FOR_ANY_APPLICABLE_DONATION: i32 = 1_811_315;

pub struct AdenReconstructorManager;

impl QuestScript for AdenReconstructorManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AdenReconstructorManager"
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
    fn spawn_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.add_repeating_timer("SPAM_TEXT", 5 * 60 * 1000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if npc == 0 {
            return;
        }
        match event {
            "SPAM_TEXT" => {
                ctx.npc_say(THE_LAND_OF_ADEN_IS_IN_NEED_OF_MATERIALS);
                ctx.add_timer("SPAM_TEXT2", 1000, npc, 0);
            }
            "SPAM_TEXT2" => {
                ctx.npc_say(PLEASE_DONATE_ANY_UNUSED_MATERIALS);
                ctx.add_timer("SPAM_TEXT3", 1000, npc, 0);
            }
            "SPAM_TEXT3" => ctx.npc_say(YOU_LL_RECEIVE_A_GIFT_FOR_ANY_APPLICABLE_DONATION),
            _ => {}
        }
    }
}
