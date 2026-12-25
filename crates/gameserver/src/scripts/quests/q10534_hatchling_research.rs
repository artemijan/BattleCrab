//! Hatchling Research (10534) — port of
//! `dist/game/data/scripts/quests/Q10534_HatchlingResearch/`: Stena wants 50
//! hatchling flashes from Dragon Valley's hatchlings and leopard dragons,
//! from players of 81–84. F176: the start button checks nothing; the port
//! checks level and state.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};

pub const QUEST_NAME: &str = "Q10534_HatchlingResearch";

const STENA: i32 = 34221;
const DRAGON_HATCHLING: i32 = 23434;
const LEOPARD_DRAGON: i32 = 23435;
const HATCHLING_FLASH: i32 = 46735;
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;

pub struct Q10534HatchlingResearch;

impl QuestScript for Q10534HatchlingResearch {
    fn id(&self) -> i32 {
        10534
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10534_HatchlingResearch"
    }
    fn start_npcs(&self) -> &[i32] {
        &[STENA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[STENA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DRAGON_HATCHLING, LEOPARD_DRAGON]
    }
    fn quest_items(&self) -> &[i32] {
        &[HATCHLING_FLASH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&level)).then(|| "34221-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34221-02.htm" | "34221-03.htm" => {}
            "34221-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34221-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(362_053_391, 19_840);
                ctx.exit_quest_type(QuestType::OneTime, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        } else if ctx.is_created() {
            Some("34221-01.htm")
        } else {
            match ctx.cond() {
                1 => Some("34221-05.html"),
                2 => Some("34221-06.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(HATCHLING_FLASH, 1, 50, 0.7, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
