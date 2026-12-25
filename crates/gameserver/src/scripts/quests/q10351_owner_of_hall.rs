//! Owner of Hall (10351) — port of
//! `dist/game/data/scripts/quests/Q10351_OwnerOfHall/`: Octavis for Lydia, and
//! his bracelet. F176 on the start button. F228: only the killer's party was
//! counted, though the arena takes a command channel.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10318_decaying_darkness;

pub const QUEST_NAME: &str = "Q10351_OwnerOfHall";

const LYDIA: i32 = 32892;
const OCTAVIS: i32 = 29194;
const OCTAVIS_BRACELET: i32 = 19461;
const MIN_LEVEL: i32 = 95;

pub struct Q10351OwnerOfHall;

impl QuestScript for Q10351OwnerOfHall {
    fn id(&self) -> i32 {
        10351
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10351_OwnerOfHall"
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
        } else if !ctx.other_quest_completed(q10318_decaying_darkness::QUEST_NAME) {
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
            "32892-02.htm" | "32892-03.htm" | "32892-04.htm" => {}
            "32892-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32892-08.html" if ctx.is_cond(2) => {
                ctx.give_adena(23_655_000, false);
                ctx.add_exp_and_sp(897_850_000, 215_484);
                ctx.give_items(OCTAVIS_BRACELET, 1);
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
            2 => "32892-07.html",
            _ => "32892-06.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_group_in_range(ctx, true);
    }
}
