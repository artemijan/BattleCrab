//! The Corrupted Leader (10306) — port of
//! `dist/game/data/scripts/quests/Q10306_TheCorruptedLeader/`: Naomi Kasheron
//! goes against Kimerian, and the player with her. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10305_unstoppable_futile_efforts::QUEST_NAME as FUTILE_EFFORTS;

pub const QUEST_NAME: &str = "Q10306_TheCorruptedLeader";

const NAOMI_KASHERON: i32 = 32896;
const KIMERIAN: i32 = 25745;
const ENCHANT_ARMOR_R: i32 = 17527;
/// The six attribute crystals, 9552 to 9557.
const FIRST_CRYSTAL: i32 = 9552;
const MIN_LEVEL: i32 = 90;

pub struct Q10306TheCorruptedLeader;

impl QuestScript for Q10306TheCorruptedLeader {
    fn id(&self) -> i32 {
        10306
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10306_TheCorruptedLeader"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KIMERIAN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(FUTILE_EFFORTS))
            .then(|| "32896-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32896-02.htm" => {}
            "32896-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32896-06.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(9_479_594, 2_275);
                ctx.give_items(ENCHANT_ARMOR_R, 2);
                ctx.give_items(FIRST_CRYSTAL + ctx.roll(6), 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "32896-01.htm"
        } else if ctx.is_completed() {
            "32896-07.html"
        } else if ctx.is_cond(1) {
            "32896-04.html"
        } else {
            "32896-05.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
