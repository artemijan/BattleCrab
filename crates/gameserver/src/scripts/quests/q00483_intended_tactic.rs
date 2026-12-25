//! Intended Tactic (483) — port of
//! `dist/game/data/scripts/quests/Q00483_IntendedTactic/`, a daily quest:
//! Ende wants ten samples of loyal servants' blood from the newer Tower of
//! Insolence monsters, and pays a Token of Insolence for truthful ones'
//! blood from their leaders.
//!
//! Ende (33357) spawns nowhere in Salvation's data (see 10353).
//!
//! F181: Ende's reward button checks no step, so it paid the experience
//! right after the start. The port pays at the second step. Round 22: the
//! first talk after the daily reset offers the quest (Java shows nothing),
//! and the tenth truthful blood plays the middle sound.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10353_certification_of_value::TOKEN_OF_INSOLENCE_TOWER;

pub const QUEST_NAME: &str = "Q00483_IntendedTactic";

const ENDE: i32 = 33357;
const MOBS: [i32; 7] = [
    23069, // Vladimir's Warrior
    23070, // Lazearth' Warrior
    23071, // Beastian
    23072, // Birestian
    23073, // Kenneth Bastian
    23074, // Heaven's Palace Noble Warrior
    23075, // Heaven's Palace Noble Knight
];
const BOSSES: [i32; 3] = [
    25809, // Vladimir
    25811, // Lazearth
    25815, // Ken
];
const KILLS: [i32; 10] = [
    MOBS[0], MOBS[1], MOBS[2], MOBS[3], MOBS[4], MOBS[5], MOBS[6], BOSSES[0], BOSSES[1], BOSSES[2],
];
const LOYAL_SERVANTS_BLOOD: i32 = 17736;
const TRUTHFUL_ONES_BLOOD: i32 = 17737;

const MIN_LEVEL: i32 = 48;

pub struct Q00483IntendedTactic;

impl QuestScript for Q00483IntendedTactic {
    fn id(&self) -> i32 {
        483
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00483_IntendedTactic"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENDE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENDE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILLS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33357-02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33357-05.htm" | "33357-06.htm" | "33357-07.htm" => Some(event.to_string()),
            "33357-08.htm" => {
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
            "endquest" if ctx.is_started() && ctx.is_cond(2) => {
                let truthful = ctx.quest_items_count(TRUTHFUL_ONES_BLOOD) >= 10;
                ctx.take_items(LOYAL_SERVANTS_BLOOD, -1);
                if truthful {
                    ctx.take_items(TRUTHFUL_ONES_BLOOD, -1);
                    ctx.give_items(TOKEN_OF_INSOLENCE_TOWER, 1);
                }
                ctx.add_exp_and_sp(1500000, 360);
                ctx.exit_quest_type(QuestType::Daily, true);
                Some(
                    if truthful {
                        "33357-12.html"
                    } else {
                        "33357-11.html"
                    }
                    .to_string(),
                )
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("33357-03.html".to_string());
            }
            // J, fixed: Java resets the state and `break`s out with the
            // no-quest page, so the first talk after the reset offered
            // nothing. The port offers the quest at once, through the start
            // conditions as the dispatcher reads them for a new quest.
            ctx.set_state(data::model::quest::state::CREATED);
            if let Some(html) = self.start_condition_html(ctx) {
                return Some(html);
            }
        }
        let page = if ctx.is_created() {
            Some("33357-01.htm")
        } else {
            match ctx.cond() {
                1 => Some("33357-09.html"),
                2 => Some("33357-10.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1)
            && MOBS.contains(&ctx.npc_id)
            && ctx.give_item_randomly(LOYAL_SERVANTS_BLOOD, 1, 10, 0.10, true)
        {
            ctx.set_cond(2, true);
        }
        // Java sets cond 2 again on the tenth truthful blood: no new step,
        // but the quest's middle sound.
        if ctx.is_cond(2)
            && BOSSES.contains(&ctx.npc_id)
            && ctx.give_item_randomly(TRUTHFUL_ONES_BLOOD, 1, 10, 1.0, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
