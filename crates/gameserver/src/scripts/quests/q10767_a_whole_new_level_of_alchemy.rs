//! A Whole New Level of Alchemy (10767) — port of
//! `dist/game/data/scripts/quests/Q10767_AWholeNewLevelOfAlchemy/`: a thousand
//! each of three high potions, made by alchemy, for Veruti, once, for an
//! Ertheia from 97. F176 on the start button. F237: the page for other races
//! is named wrongly in Java. Round 22: making the last potion by alchemy moves
//! the quest on at once (Java's `ON_ITEM_CREATE`); Veruti still looks at what
//! was made when the player comes back, for Java fires only when a new stack
//! is made.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const VERUTI: i32 = 33977;
const SUPERIOR_WINDY_HEALING_POTION: i32 = 39469;
const SUPERIOR_WINDY_QUIK_HEALING_POTION: i32 = 39474;
const HIGH_GRADE_LOVE_POTION: i32 = 39479;
const EXP_REWARD: i32 = 14819175;
const SP_REWARD: i32 = 3556;
const ALCHEMIC_TOME_POTION: i32 = 39482;
const MIN_LEVEL: i32 = 97;

const NEEDED: i64 = 1000;
const POTIONS: [i32; 3] = [
    SUPERIOR_WINDY_HEALING_POTION,
    SUPERIOR_WINDY_QUIK_HEALING_POTION,
    HIGH_GRADE_LOVE_POTION,
];
pub struct Q10767AWholeNewLevelOfAlchemy;

impl QuestScript for Q10767AWholeNewLevelOfAlchemy {
    fn id(&self) -> i32 {
        10767
    }

    fn name(&self) -> &'static str {
        "Q10767_AWholeNewLevelOfAlchemy"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10767_AWholeNewLevelOfAlchemy"
    }

    fn start_npcs(&self) -> &[i32] {
        &[VERUTI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[VERUTI]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            SUPERIOR_WINDY_HEALING_POTION,
            SUPERIOR_WINDY_QUIK_HEALING_POTION,
            HIGH_GRADE_LOVE_POTION,
        ]
    }
    fn item_create_items(&self) -> &[i32] {
        &POTIONS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("33977-00.htm".to_string())
        } else if ctx.player_race() != 6 {
            Some("noErtheia.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33977-02.htm" | "33977-03.htm" => {}
            "33977-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33977-07.html" if ctx.is_cond(2) => {
                for potion in POTIONS {
                    ctx.take_items(potion, NEEDED);
                }
                ctx.give_items(ALCHEMIC_TOME_POTION, 3);
                ctx.add_exp_and_sp(EXP_REWARD.into(), SP_REWARD.into());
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
            (_, _) if ctx.is_created() => "33977-01.htm",
            (_, 1)
                if ctx.is_started()
                    && POTIONS
                        .iter()
                        .all(|&potion| ctx.quest_items_count(potion) >= NEEDED) =>
            {
                ctx.set_cond(2, true);
                "33977-06.html"
            }
            (_, 1) if ctx.is_started() => "33977-05.html",
            (_, 2) if ctx.is_started() => "33977-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    /// Java's `ON_ITEM_CREATE` on the three potions.
    fn on_item_create(&self, ctx: &mut QuestCtx, item_id: i32) {
        if POTIONS.contains(&item_id)
            && ctx.has_qs()
            && ctx.is_cond(1)
            && POTIONS
                .iter()
                .all(|&potion| ctx.quest_items_count(potion) >= NEEDED)
        {
            ctx.set_cond(2, true);
        }
    }
}
