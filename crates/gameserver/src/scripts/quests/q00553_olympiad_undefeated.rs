//! Olympiad Undefeated (553) — port of
//! `dist/game/data/scripts/quests/Q00553_OlympiadUndefeated/`: the Grand
//! Olympiad Manager's daily for nobles of level 75 and up. Two, five and ten
//! wins in a row bring a confirmation each; a loss takes them all back.
//! F176: the start button checks nothing, and pressed again it restarted the
//! quest; the port checks level and nobility and starts once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::olympiad_daily;

pub const QUEST_NAME: &str = "Q00553_OlympiadUndefeated";

const MANAGER: i32 = 31688;
// Items
const WIN_CONF_2: i32 = 17244;
const WIN_CONF_5: i32 = 17245;
const WIN_CONF_10: i32 = 17246;
const STREAK: &str = "undefeatable";

pub struct Q00553OlympiadUndefeated;

impl QuestScript for Q00553OlympiadUndefeated {
    fn id(&self) -> i32 {
        553
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00553_OlympiadUndefeated"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn quest_items(&self) -> &[i32] {
        &[WIN_CONF_2, WIN_CONF_5, WIN_CONF_10]
    }
    fn handles_olympiad_results(&self) -> bool {
        true
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        olympiad_daily::press(ctx, &[WIN_CONF_2, WIN_CONF_5], event)
    }

    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, won: Option<bool>) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if won != Some(true) {
            ctx.unset(STREAK);
            for conf in [WIN_CONF_2, WIN_CONF_5, WIN_CONF_10] {
                ctx.take_items(conf, -1);
            }
            return;
        }
        let wins = ctx.get_int(STREAK) + 1;
        ctx.set_var(STREAK, wins.to_string());
        let conf = match wins {
            2 => WIN_CONF_2,
            5 => WIN_CONF_5,
            10 => WIN_CONF_10,
            _ => return,
        };
        if ctx.quest_items_count(conf) == 0 {
            ctx.give_items(conf, 1);
            if conf == WIN_CONF_10 {
                ctx.set_cond(2, false);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let all = [WIN_CONF_2, WIN_CONF_5, WIN_CONF_10];
        Some(olympiad_daily::talk(ctx, &all, 'w', |ctx| ctx.is_cond(2)))
    }
}
