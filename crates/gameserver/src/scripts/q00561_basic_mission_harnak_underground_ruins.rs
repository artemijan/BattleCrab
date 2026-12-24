//! Basic Mission: Harnak Underground Ruins (561) — port of
//! `dist/game/data/scripts/quests/Q00561_BasicMissionHarnakUndergroundRuins/`:
//! Penny's daily from 85 to 87: the way to Hadel by Elisa and Milia, or
//! straight there, and Hadel's "Beyond the Memories" (580).
//!
//! F176 on the start button. F212: the reward was there for the asking at
//! any step but the first two; yesterday's 580 counted for today; Penny's
//! reminder at cond 2 asked for a page that does not exist; the buttons of
//! the way worked at any step, back to front too; and Hadel had nothing to
//! say while 580 was under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::scripts::q00580_beyond_the_memories;

pub const QUEST_NAME: &str = "Q00561_BasicMissionHarnakUndergroundRuins";
const PENNY: i32 = 34413;
const ELISA: i32 = 30848;
const MILIA: i32 = 30006;
const HADEL: i32 = 33344;
const SCROLL_OF_ESCAPE_HARNAK_UNDERGROUND_RUINS: i32 = 39496;
const SCROLL_OF_ESCAPE_TOWN_OF_ADEN: i32 = 48413;
const MIN_LEVEL: i32 = 85;
const MAX_LEVEL: i32 = 87;

pub struct Q00561BasicMissionHarnakUndergroundRuins;

/// Hadel has been seen and his quest is done.
fn is_done(ctx: &QuestCtx) -> bool {
    ctx.is_cond(7)
        || ctx.is_cond(5) && ctx.other_quest_done_today(q00580_beyond_the_memories::QUEST_NAME)
}

impl QuestScript for Q00561BasicMissionHarnakUndergroundRuins {
    fn id(&self) -> i32 {
        561
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00561_BasicMissionHarnakUndergroundRuins"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PENNY, ELISA, MILIA, HADEL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&ctx.player_level())).then(|| "nolevel.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34413-02.htm" | "34413-03.htm" | "34413-10.html" | "30848-02.html"
            | "30848-03.html" | "30006-02.html" | "30006-03.html" => {}
            "34413-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34413-05.html" if ctx.is_cond(1) => ctx.set_cond(4, true),
            "34413-09.html" if ctx.is_cond(1) => {
                ctx.tutorial_show_client_page("..\\L2Text\\help_faction.htm");
                ctx.set_cond(2, true);
            }
            "30848-04.html" if ctx.is_cond(2) => {
                ctx.tutorial_show_id(55);
                ctx.set_cond(3, true);
            }
            "30006-04.html" if ctx.is_cond(3) => ctx.set_cond(4, true),
            "34413-07.html" if is_done(ctx) => {
                ctx.give_items(SCROLL_OF_ESCAPE_HARNAK_UNDERGROUND_RUINS, 1);
                ctx.add_exp_and_sp(115_930_275, 115_920);
                ctx.add_faction_points(Faction::AdventureGuild, 100);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == PENNY {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (PENNY, _) if ctx.is_created() => "34413-01.htm",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (PENNY, 1) => "34413-04.htm",
            (PENNY, 2 | 3) => "34413-10.html",
            (PENNY, _) if is_done(ctx) => "34413-06.html",
            (PENNY, _) => "34413-05.html",
            (ELISA, 2) => "30848-01.html",
            (MILIA, 3) => "30006-01.html",
            (HADEL, 4) => {
                ctx.set_cond(5, true);
                "33344-01.html"
            }
            (HADEL, 5) if is_done(ctx) => {
                ctx.set_cond(7, true);
                ctx.give_items(SCROLL_OF_ESCAPE_TOWN_OF_ADEN, 1);
                return None;
            }
            (HADEL, 5) => "33344-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
