//! A Foreign Land (10732) — port of
//! `dist/game/data/scripts/quests/Q10732_AForeignLand/`: Ertheia's first
//! quest. Navari sends the player to Gereth.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10732_AForeignLand";

const NAVARI: i32 = 33931;
const GERETH: i32 = 33932;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
/// `ExShowUsm.ERTHEIA_FIRST_QUEST`.
const ERTHEIA_FIRST_QUEST_USM: i32 = 14;

pub struct Q10732AForeignLand;

impl QuestScript for Q10732AForeignLand {
    fn id(&self) -> i32 {
        10732
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10732_AForeignLand"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAVARI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAVARI, GERETH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        if ctx.player_level() > MAX_LEVEL {
            return Some("33931-00.htm".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33931-02.htm" => {}
            "33931-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                }
                ctx.show_usm(ERTHEIA_FIRST_QUEST_USM);
            }
            "33932-02.html" => {
                if ctx.is_started() {
                    ctx.tutorial_show_id(9);
                    ctx.add_exp_and_sp(90, 2);
                    ctx.exit_quest(false, true);
                }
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
        let html = match ctx.npc_id {
            NAVARI if ctx.is_created() => "33931-01.htm".to_string(),
            NAVARI if ctx.is_started() => "33931-04.html".to_string(),
            GERETH if ctx.is_started() => "33932-01.html".to_string(),
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }
}
