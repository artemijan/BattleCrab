//! Confronting The Greatest Danger (10824) — port of
//! `dist/game/data/scripts/quests/Q10824_ConfrontingTheGreatestDanger/`: three
//! Marks of Advance from the Dimensional Raid, for Merlot's certificate, once,
//! from 100 while Lionel's third test is on. F176 on the start button. Waits
//! for the Dimensional Raid, which Java has not either: nothing gives the
//! marks, and Merlot stands nowhere.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MERLOT: i32 = 34019;
const MARK_OF_ADVANCE: i32 = 46058;
const KURTIZ_CERTIFICATE: i32 = 46057;
const MAMMON_CERTIFICATE: i32 = 45635;
const GUSTAV_CERTIFICATE: i32 = 45636;
const MERLOT_SERTIFICATE: i32 = 46056;
const SPELLBOOK_BLESSING_OF_THE_EXALTED: i32 = 45926;
const MIN_LEVEL: i32 = 100;

const MAIN: &str = "Q10823_ExaltedOneWhoShattersTheLimit";
const MARKS: i64 = 3;
pub struct Q10824ConfrontingTheGreatestDanger;

impl QuestScript for Q10824ConfrontingTheGreatestDanger {
    fn id(&self) -> i32 {
        10824
    }

    fn name(&self) -> &'static str {
        "Q10824_ConfrontingTheGreatestDanger"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10824_ConfrontingTheGreatestDanger"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_ADVANCE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("34019-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("34019-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34019-04.htm" | "34019-05.htm" => {}
            "34019-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34019-09.html"
                if ctx.is_cond(1) && ctx.quest_items_count(MARK_OF_ADVANCE) >= MARKS =>
            {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [KURTIZ_CERTIFICATE, MAMMON_CERTIFICATE, GUSTAV_CERTIFICATE]
                    .iter()
                    .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.take_items(MARK_OF_ADVANCE, MARKS);
                ctx.give_items(MERLOT_SERTIFICATE, 1);
                ctx.give_items(SPELLBOOK_BLESSING_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
                if last {
                    return Some("34019-10.html".to_string());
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
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34019-01.htm",
            (_, _) if ctx.is_started() && ctx.quest_items_count(MARK_OF_ADVANCE) >= MARKS => {
                "34019-08.html"
            }
            (_, _) if ctx.is_started() => "34019-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
