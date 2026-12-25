//! Mysterious Journey (10386) — port of `Q10386_MysteriousJourney` in
//! `dist/game/data/scripts/quests/`: Tapoy's vaccine for the Isle of Souls.
//! F176 on the start button, which gave a Vaccine Box with every click.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const MYSTERIOUS_JOURNEY: &str = "Q10386_MysteriousJourney";

const TAPOY: i32 = 30499;
const HESED: i32 = 33780;
const SEAL_WATCHMAN: i32 = 33797;
const VERNA: i32 = 33796;
const VACCINE_BOX: i32 = 36073;
const SCROLL_ENCHANT_WEAPON_R: i32 = 17526;
const MIN_LEVEL: i32 = 93;
/// `Movie.SC_SOULISLAND_QUEST`.
const SC_SOULISLAND_QUEST: i32 = 73;

pub struct Q10386MysteriousJourney;

impl QuestScript for Q10386MysteriousJourney {
    fn id(&self) -> i32 {
        10386
    }
    fn name(&self) -> &'static str {
        MYSTERIOUS_JOURNEY
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10386_MysteriousJourney"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TAPOY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TAPOY, HESED, SEAL_WATCHMAN, VERNA]
    }
    fn quest_items(&self) -> &[i32] {
        &[VACCINE_BOX]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30499-05.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30499-02.htm" | "33780-02.html" | "33780-03.html" | "33797-02.html"
            | "33796-02.html" => {}
            "30499-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(VACCINE_BOX, 1);
                }
                ctx.play_movie(ctx.player, SC_SOULISLAND_QUEST);
            }
            "33780-04.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "33797-03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.take_items(VACCINE_BOX, 1);
            }
            "33796-03.html" if ctx.is_cond(3) => ctx.set_cond(4, true),
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (TAPOY, _) if ctx.is_created() => "30499-01.htm",
            (TAPOY, _) if ctx.is_completed() => "30499-06.html",
            (HESED, _) if ctx.is_completed() => "33780-07.html",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (TAPOY, 1) => "30499-04.html",
            (HESED, 1) => "33780-01.html",
            (HESED, 2) => "33780-05.html",
            (HESED, 4) => {
                ctx.give_adena(58_707, true);
                ctx.give_items(SCROLL_ENCHANT_WEAPON_R, 1);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(27_244_350, 6_538);
                }
                ctx.exit_quest(false, true);
                "33780-06.html"
            }
            (SEAL_WATCHMAN, 2) => "33797-01.html",
            (SEAL_WATCHMAN, 3) => "33797-03.html",
            (VERNA, 3) => "33796-01.html",
            (VERNA, 4) => "33796-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
