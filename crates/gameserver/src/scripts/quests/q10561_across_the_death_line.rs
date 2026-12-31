//! Across the Death Line (10561) — port of
//! `dist/game/data/scripts/quests/Q10561_AcrossTheDeathLine/`: Herphah's
//! second lesson, the death penalty, and the second amity level with the
//! Adventure Guild.
//!
//! F176 on the start button. F223: the buttons worked at any step, the reward
//! among them, and Penny gave 200 amity points at every word with them, as
//! many as one cared to ask for. They give them once to each character.

use crate::game_loop::helpers::{player_var_int, set_player_var_int};
use crate::game_loop::quests::tables::{
    Cond::{Finished, LevelIn},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10560_way_of_wandering_knight::{
    BLESSED_SPIRITSHOT_R, HERPHAH, LEVELS, PA_ART_OF_SEDUCTION, PENNY,
    QUEST_NAME as WANDERING_KNIGHT, SOULSHOT_R,
};
use data::enums::Faction;

pub const QUEST_NAME: &str = "Q10561_AcrossTheDeathLine";

const TALISMAN_DESTRUCTION: i32 = 34985;
/// The player variable of one who has had Penny's points.
const POINTS_GIVEN: &str = "Q10561_POINTS_GIVEN";

/// Who may take the quest.
const START: &[StartRule] = &[
    (LevelIn(LEVELS), "noLevel.html"),
    (Finished(WANDERING_KNIGHT), "34362-99.html"),
];

pub struct Q10561AcrossTheDeathLine;

impl QuestScript for Q10561AcrossTheDeathLine {
    fn id(&self) -> i32 {
        10561
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10561_AcrossTheDeathLine"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HERPHAH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HERPHAH, PENNY]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match (event, ctx.cond()) {
            ("34362-02.htm" | "34362-03.htm", _) | ("34362-05.html" | "34362-06.html", 1) => {}
            ("34362-04.htm", _) => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows (the help too); a failed offer is refused (J,
                // fixed: Java starts).
                if ctx.is_created() && self.start_condition_html(ctx).is_some() {
                    return None;
                }
                // The client's help on the death penalty.
                ctx.tutorial_show_id(60);
                if ctx.is_created() {
                    ctx.start_quest();
                }
            }
            ("34362-07.html", 1) => ctx.set_cond(2, true),
            ("34413-02.html", 2) => ctx.set_cond(3, true),
            ("34413-04.html", 3) => {
                if ctx.faction_level(Faction::AdventureGuild) < 2 {
                    return Some("noAmity.html".to_string());
                }
                ctx.set_cond(4, true);
            }
            ("34362-09.html", 4) => {
                ctx.give_items(SOULSHOT_R, 2500);
                ctx.give_items(BLESSED_SPIRITSHOT_R, 2500);
                ctx.give_items(PA_ART_OF_SEDUCTION, 5);
                ctx.give_items(TALISMAN_DESTRUCTION, 1);
                ctx.add_exp_and_sp(4_409_345_453, 3_968_411);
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
            (HERPHAH, 1) => "34362-04.htm",
            (HERPHAH, 2 | 3) => "34362-07.html",
            (HERPHAH, 4) => "34362-08.html",
            (PENNY, 2) => "34413-01.html",
            (PENNY, 3) => {
                let player = ctx.player;
                if player_var_int(ctx.world, player, POINTS_GIVEN, 0) == 0 {
                    set_player_var_int(ctx.world, player, POINTS_GIVEN, 1);
                    ctx.add_faction_points(Faction::AdventureGuild, 200);
                }
                if ctx.faction_level(Faction::AdventureGuild) >= 2 {
                    "34413-03.html"
                } else {
                    "noAmity.html"
                }
            }
            (PENNY, 4) => "34413-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
