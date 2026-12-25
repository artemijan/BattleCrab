//! Stronger Than Steel (10744) — port of
//! `dist/game/data/scripts/quests/Q10744_StrongerThanSteel/`: Milone sends
//! the player to Dolkin, who wants twenty Treant leaves and fifteen Leafie
//! leaves.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10744_StrongerThanSteel";

const MILONE: i32 = 33953;
const DOLKIN: i32 = 33954;
const TREANT: i32 = 23457;
const LEAFIE: i32 = 23458;
const TREANT_LEAF: i32 = 39532;
const LEAFIE_LEAF: i32 = 39531;

const MIN_LEVEL: i32 = 15;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

pub struct Q10744StrongerThanSteel;

impl QuestScript for Q10744StrongerThanSteel {
    fn id(&self) -> i32 {
        10744
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10744_StrongerThanSteel"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MILONE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MILONE, DOLKIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TREANT, LEAFIE]
    }
    fn quest_items(&self) -> &[i32] {
        &[TREANT_LEAF, LEAFIE_LEAF]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33953-00.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33953-02.htm" | "33954-02.html" => {}
            "33953-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33954-03.html" => {
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = if ctx.is_completed() {
            ctx.already_completed_html()
        } else {
            ctx.no_quest_html()
        };
        match ctx.npc_id {
            MILONE if ctx.is_created() => html = "33953-01.htm".to_string(),
            MILONE if ctx.is_started() && ctx.is_cond(1) => html = "33953-04.html".to_string(),
            DOLKIN if ctx.is_started() => match ctx.cond() {
                1 => html = "33954-01.html".to_string(),
                2 => html = "33954-04.html".to_string(),
                3 => {
                    ctx.add_exp_and_sp(153994, 5);
                    ctx.exit_quest(false, true);
                    html = "33954-05.html".to_string();
                }
                _ => {}
            },
            _ => {}
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(2) {
            return;
        }
        match ctx.npc_id {
            TREANT => {
                ctx.give_item_randomly(TREANT_LEAF, 1, 20, 1.0, true);
            }
            LEAFIE => {
                ctx.give_item_randomly(LEAFIE_LEAF, 1, 15, 1.0, true);
            }
            _ => {}
        }
        if ctx.quest_items_count(TREANT_LEAF) >= 20 && ctx.quest_items_count(LEAFIE_LEAF) >= 15 {
            ctx.set_cond(3, true);
        }
    }
}
