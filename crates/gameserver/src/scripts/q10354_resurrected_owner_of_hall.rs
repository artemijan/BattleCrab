//! Resurrected Owner of Hall (10354) — port of
//! `dist/game/data/scripts/quests/Q10354_ResurrectedOwnerOfHall/`: the extreme
//! Octavis for Lydia, and his soul in a bottle. F176 on the start button.
//! F228: only the killer's party was counted, and 10704's second run paid
//! everything again.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::q10351_owner_of_hall;

pub const QUEST_NAME: &str = "Q10354_ResurrectedOwnerOfHall";

const LYDIA: i32 = 32892;
const OCTAVIS: i32 = 29212;
const BOTTLE_OF_OCTAVIS_SOUL: i32 = 34884;
const MIN_LEVEL: i32 = 95;

pub struct Q10354ResurrectedOwnerOfHall;

impl QuestScript for Q10354ResurrectedOwnerOfHall {
    fn id(&self) -> i32 {
        10354
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10354_ResurrectedOwnerOfHall"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[OCTAVIS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_level() < MIN_LEVEL {
            "32892-00.htm"
        } else if !ctx.other_quest_completed(q10351_owner_of_hall::QUEST_NAME) {
            "32892-00a.htm"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32892-02.htm" | "32892-03.htm" => {}
            "32892-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32892-07.html" if ctx.is_cond(2) => {
                // 10704 gives the quest again for the bottle alone.
                if ctx.memo_state() < 1 {
                    ctx.give_adena(23_655_000, false);
                    ctx.add_exp_and_sp(897_850_000, 215_484);
                }
                ctx.give_items(BOTTLE_OF_OCTAVIS_SOUL, 1);
                ctx.exit_quest(false, true);
                return Some(ctx.get_htm(event).replace("%name%", &ctx.player_name()));
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.cond() {
            _ if ctx.is_created() => "32892-01.htm",
            _ if ctx.is_completed() => "Complete.html",
            2 => "32892-06.html",
            _ => "32892-05.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, true) {
            ctx.retarget(member);
            if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}
