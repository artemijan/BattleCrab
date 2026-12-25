//! Helping Others (10821) — port of
//! `dist/game/data/scripts/quests/Q10821_HelpingOthers/`: 45,000 mentee's
//! marks for Sir Kristof Rodemai's certificate, once, from 99 while Lionel's
//! second test is on. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const SIR_ERIC_RODEMAI: i32 = 30868;
const MENTEE_MARK: i32 = 33804;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const SPELLBOOK_FAVOR_OF_THE_EXALTED: i32 = 45928;
const MIN_LEVEL: i32 = 99;

const MAIN: &str = "Q10817_ExaltedOneWhoOvercomesTheLimit";
const MARKS: i64 = 45_000;
pub struct Q10821HelpingOthers;

impl QuestScript for Q10821HelpingOthers {
    fn id(&self) -> i32 {
        10821
    }

    fn name(&self) -> &'static str {
        "Q10821_HelpingOthers"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10821_HelpingOthers"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30868-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("30868-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30868-04.htm" | "30868-05.htm" => {}
            "30868-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30868-09.html" if ctx.is_cond(1) && ctx.quest_items_count(MENTEE_MARK) >= MARKS => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [
                    DAICHIR_SERTIFICATE,
                    ISHUMA_CERTIFICATE,
                    OLYMPIAD_MANAGER_CERTIFICATE,
                ]
                .iter()
                .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.take_items(MENTEE_MARK, MARKS);
                ctx.give_items(SIR_KRISTOF_RODEMAI_CERTIFICATE, 1);
                ctx.give_items(SPELLBOOK_FAVOR_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
                if last {
                    return Some("30868-10.html".to_string());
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
            (_, _) if ctx.is_created() => "30868-01.htm",
            (_, _) if ctx.is_started() && ctx.quest_items_count(MENTEE_MARK) >= MARKS => {
                "30868-08.html"
            }
            (_, _) if ctx.is_started() => "30868-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
