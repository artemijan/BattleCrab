//! Giant Of The Restoration Room (924) — port of
//! `dist/game/data/scripts/quests/Q00924_GiantOfTheRestorationRoom/`: The
//! giants of the restoration room for Shumadriba: 100 to 300 of them, more for
//! those the Giant Trackers trust, daily, from 100. F176 on the start button.
//! F237: the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{SHUMADRIBA, ShumadribaDaily};
use network::server_packets::quest_sounds;

const MONSTERS: [i32; 4] = [23727, 23728, 23729, 23750];
const ELIMINATE_THE_GIANT: i32 = 92411;

const DAILY: ShumadribaDaily = ShumadribaDaily {
    basic_box: 47359,
    intermediate_box: 47360,
    advanced_box: 47361,
};
const KILLED: &str = "AncientGhosts";
pub struct Q00924GiantOfTheRestorationRoom;

impl QuestScript for Q00924GiantOfTheRestorationRoom {
    fn id(&self) -> i32 {
        924
    }

    fn name(&self) -> &'static str {
        "Q00924_GiantOfTheRestorationRoom"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00924_GiantOfTheRestorationRoom"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SHUMADRIBA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SHUMADRIBA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        DAILY.start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        DAILY.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        DAILY.on_talk(self, ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let cond = ctx.cond();
        if !(2..=4).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * 100 {
            ctx.set_cond(cond + 3, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(ELIMINATE_THE_GIANT, true, ctx.get_int(KILLED))]
    }
}
