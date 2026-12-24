//! Mutual Benefit (10394) — port of
//! `dist/game/data/scripts/quests/Q10394_MutualBenefit/`: Kelios wants
//! fifteen Hunter Gargoyles and twenty each of Tarlk and Elder Tarlk
//! Basilisks.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10394_MutualBenefit";

const KELIOS: i32 = 33862;
const GARGOYLE: i32 = 20241; // Hunter Gargoyle
const BASILISK: i32 = 20573; // Tarlk Basilisk
const ELDER_BASILISK: i32 = 20574; // Elder Tarlk Basilisk
/// Each hunt and its count.
const HUNTS: [(i32, i32); 3] = [(GARGOYLE, 15), (BASILISK, 20), (ELDER_BASILISK, 20)];

const MIN_LEVEL: i32 = 46;
const MAX_LEVEL: i32 = 52;
const ERTHEIA: i32 = 6;

pub struct Q10394MutualBenefit;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10394MutualBenefit {
    fn id(&self) -> i32 {
        10394
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10394_MutualBenefit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KELIOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KELIOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[GARGOYLE, BASILISK, ELDER_BASILISK]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33862-09.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33862-08.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33862-02.htm" | "33862-03.htm" => Some(event.to_string()),
            "33862-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33862-07.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(6758129, 756);
                }
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if let Some(&(npc, cap)) = HUNTS.iter().find(|(id, _)| *id == ctx.npc_id) {
            let n = ctx.get_int(&killed(npc));
            if n < cap {
                ctx.set_var(&killed(npc), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
        if HUNTS
            .iter()
            .all(|&(npc, cap)| ctx.get_int(&killed(npc)) == cap)
        {
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "33862-01.htm"
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => "33862-05.html",
                2 => "33862-06.html",
                _ => return Some(ctx.no_quest_html()),
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        HUNTS
            .iter()
            .map(|&(npc, _)| (npc, false, ctx.get_int(&killed(npc))))
            .collect()
    }
}
