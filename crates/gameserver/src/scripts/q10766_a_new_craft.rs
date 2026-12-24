//! A New Craft (10766) — port of
//! `dist/game/data/scripts/quests/Q10766_ANewCraft/`: an Ertheia's first
//! potion and air stone, made by alchemy, for Zephyra, once, from 85; the
//! fighters hear of it from Katalin, the mystics from Ayanthe. F176 on the
//! start button. Round 22: making the stone or the potion by alchemy moves the
//! quest on at once (Java's `ON_ITEM_CREATE`); Zephyra still looks at what was
//! made when the player comes back, for Java fires only when a new stack is
//! made.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KATALIN: i32 = 33943;
const AYANTHE: i32 = 33942;
const ZEPHYRA: i32 = 33978;
const WINDY_HEALING_POTION: (i32, i64) = (39466, 50);
const WINDY_QUICK_HEALING_POTION: (i32, i64) = (39471, 50);
const AIR_STONE: i32 = 39461;
const WINDY_HEALING_POTION_1: i32 = 39466;
const MIN_LEVEL: i32 = 85;
const EXP_REWARD: i32 = 168000;
const SP_REWARD: i32 = 40;

/// Fifty of each potion.
const REWARDS: [(i32, i64); 2] = [WINDY_HEALING_POTION, WINDY_QUICK_HEALING_POTION];
pub struct Q10766ANewCraft;

impl QuestScript for Q10766ANewCraft {
    fn id(&self) -> i32 {
        10766
    }

    fn name(&self) -> &'static str {
        "Q10766_ANewCraft"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10766_ANewCraft"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE, ZEPHYRA]
    }

    fn quest_items(&self) -> &[i32] {
        &[AIR_STONE, WINDY_HEALING_POTION_1]
    }
    fn item_create_items(&self) -> &[i32] {
        &[AIR_STONE, WINDY_HEALING_POTION_1]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("noLevel.html".to_string())
        } else if ctx.player_race() != 6 {
            Some("noErtheia.html".to_string())
        } else if ctx.npc_id == KATALIN && ctx.is_mage_class() {
            Some("noFighter.html".to_string())
        } else if ctx.npc_id == AYANTHE && !ctx.is_mage_class() {
            Some("noMage.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33943-02.htm" | "33943-03.htm" | "33942-02.htm" | "33942-03.htm" | "33978-02.html" => {
            }
            "33943-04.html" | "33942-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33978-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.tutorial_show_id(26);
            }
            "33978-05.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            "33978-07.html" if ctx.is_cond(4) => {
                ctx.take_items(AIR_STONE, 1);
                ctx.take_items(WINDY_HEALING_POTION_1, 1);
                for (potion, count) in REWARDS {
                    ctx.give_items(potion, count);
                }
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
            (KATALIN, _) if ctx.is_created() => "33943-01.htm",
            (AYANTHE, _) if ctx.is_created() => "33942-01.htm",
            (KATALIN, _) if ctx.is_started() => "33943-05.html",
            (AYANTHE, _) if ctx.is_started() => "33942-05.html",
            (ZEPHYRA, 1) if ctx.is_started() => "33978-01.html",
            (ZEPHYRA, 2) if ctx.is_started() => "33978-04.html",
            (ZEPHYRA, 3)
                if ctx.is_started()
                    && (ctx.quest_items_count(AIR_STONE) > 0)
                    && (ctx.quest_items_count(WINDY_HEALING_POTION_1) > 0) =>
            {
                ctx.set_cond(4, true);
                "33978-06.html"
            }
            (ZEPHYRA, 3) if ctx.is_started() => "33978-08.html",
            (ZEPHYRA, 4) if ctx.is_started() => "33978-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_item_create(&self, ctx: &mut QuestCtx, item_id: i32) {
        if (item_id == AIR_STONE || item_id == WINDY_HEALING_POTION_1)
            && ctx.has_qs()
            && ctx.is_cond(3)
            && ctx.quest_items_count(AIR_STONE) >= 1
            && ctx.quest_items_count(WINDY_HEALING_POTION_1) >= 1
        {
            ctx.set_cond(4, true);
        }
    }
}
