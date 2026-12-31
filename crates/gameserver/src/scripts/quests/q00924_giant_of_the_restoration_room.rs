//! Giant Of The Restoration Room (924) — port of
//! `dist/game/data/scripts/quests/Q00924_GiantOfTheRestorationRoom/`: The
//! giants of the restoration room for Shumadriba: 100 to 300 of them, more for
//! those the Giant Trackers trust, daily, from 100. F176 on the start button.
//! F237: the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::quests::tables::StartRule;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{
    Missions, SHUMADRIBA, SHUMADRIBA_START, shumadriba,
};
use crate::scripts::quest_kinds::kills;

const MONSTERS: [i32; 4] = [23727, 23728, 23729, 23750];
const ELIMINATE_THE_GIANT: i32 = 92411;

const MISSIONS: Missions = shumadriba([47359, 47360, 47361]);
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

    fn start_rules(&self) -> &[StartRule] {
        SHUMADRIBA_START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        MISSIONS.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        MISSIONS.on_talk(ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.retarget_random_party_member(-1, 3) {
            MISSIONS.count(ctx, KILLED, 100);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_mission(ctx, ELIMINATE_THE_GIANT, KILLED)
    }
}
