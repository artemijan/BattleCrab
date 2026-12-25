//! Take Up Arms (10562) — port of
//! `dist/game/data/scripts/quests/Q10562_TakeUpArms/`: Herphah's third
//! lesson, and the third amity level with the Adventure Guild.
//!
//! F176 on the start button. F223: the buttons worked at any step, the reward
//! among them, and this third lesson was open to who had not had the second.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10560_way_of_wandering_knight::{
    BLESSED_SPIRITSHOT_R, HERPHAH, LEVELS, PA_ART_OF_SEDUCTION, PENNY, SOULSHOT_R,
};
use crate::scripts::quests::q10561_across_the_death_line::QUEST_NAME as DEATH_LINE;
use data::enums::Faction;

pub const QUEST_NAME: &str = "Q10562_TakeUpArms";

const LA_VIE_EN_ROSES_NOBLE_BROOCH: i32 = 38767;
const EMERALD: i32 = 38880;

pub struct Q10562TakeUpArms;

impl QuestScript for Q10562TakeUpArms {
    fn id(&self) -> i32 {
        10562
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10562_TakeUpArms"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERPHAH, PENNY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !LEVELS.contains(&ctx.player_level()) {
            return Some("noLevel.html".to_string());
        }
        (!ctx.other_quest_completed(DEATH_LINE)).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match (event, ctx.cond()) {
            ("34362-02.htm" | "34362-03.htm", _) => {}
            ("34362-04.htm", _) => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            ("34413-02.html", 1) => ctx.set_cond(2, true),
            ("34362-06.html", 3) => {
                ctx.give_items(SOULSHOT_R, 2500);
                ctx.give_items(BLESSED_SPIRITSHOT_R, 2500);
                ctx.give_items(PA_ART_OF_SEDUCTION, 10);
                ctx.give_items(LA_VIE_EN_ROSES_NOBLE_BROOCH, 1);
                ctx.give_items(EMERALD, 1);
                ctx.add_exp_and_sp(7_123_508_455, 6_411_158);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (HERPHAH, _) if ctx.is_created() => "34362-01.htm",
            (HERPHAH, 1 | 2) => "noAmity.html",
            (HERPHAH, 3) => "34362-05.html",
            (PENNY, 1) => "34413-01.html",
            (PENNY, 2) if ctx.faction_level(Faction::AdventureGuild) >= 3 => {
                ctx.set_cond(3, true);
                "34413-03.html"
            }
            (PENNY, 2) => "34413-02.html",
            (PENNY, 3) => "34413-03.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
