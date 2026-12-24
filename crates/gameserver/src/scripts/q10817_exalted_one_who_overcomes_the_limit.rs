//! Exalted One Who Overcomes The Limit (10817) — port of
//! `dist/game/data/scripts/quests/Q10817_ExaltedOneWhoOvercomesTheLimit/`:
//! Lionel Hunter's second test, once, from 99 after the first: level 100 and
//! the certificates of four who test in their turn (10818-10821). F176 on the
//! start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LIONEL: i32 = 33907;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const LIONEL_MISSION_LIST_2: i32 = 45632;
const SPELLBOOK_DIGNITY_OF_THE_EXALTED: i32 = 45923;
const SPELLBOOK_BELIEF_OF_THE_EXALTED: i32 = 45925;
const MIN_LEVEL: i32 = 99;
const MIN_COMPLETE_LEVEL: i32 = 100;

const CERTIFICATES: [i32; 4] = [
    DAICHIR_SERTIFICATE,
    OLYMPIAD_MANAGER_CERTIFICATE,
    ISHUMA_CERTIFICATE,
    SIR_KRISTOF_RODEMAI_CERTIFICATE,
];
/// Every test is passed, and the level is there.
fn passed(ctx: &QuestCtx) -> bool {
    ctx.player_level() >= MIN_COMPLETE_LEVEL
        && CERTIFICATES
            .iter()
            .all(|&item| ctx.quest_items_count(item) > 0)
}
pub struct Q10817ExaltedOneWhoOvercomesTheLimit;

impl QuestScript for Q10817ExaltedOneWhoOvercomesTheLimit {
    fn id(&self) -> i32 {
        10817
    }

    fn name(&self) -> &'static str {
        "Q10817_ExaltedOneWhoOvercomesTheLimit"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10817_ExaltedOneWhoOvercomesTheLimit"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LIONEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            LIONEL_MISSION_LIST_2,
            DAICHIR_SERTIFICATE,
            OLYMPIAD_MANAGER_CERTIFICATE,
            ISHUMA_CERTIFICATE,
            SIR_KRISTOF_RODEMAI_CERTIFICATE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("33907-07.html".to_string())
        } else if !ctx.other_quest_completed("Q10811_ExaltedOneWhoFacesTheLimit") {
            Some("33907-02.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33907-03.htm" | "33907-04.htm" => {}
            "33907-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(LIONEL_MISSION_LIST_2, 1);
                }
            }
            "33907-09.html" if ctx.is_started() && passed(ctx) => {
                ctx.give_items(SPELLBOOK_DIGNITY_OF_THE_EXALTED, 1);
                ctx.give_items(SPELLBOOK_BELIEF_OF_THE_EXALTED, 1);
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
            (_, _) if ctx.is_created() => "33907-01.htm",
            (_, _) if ctx.is_started() && passed(ctx) => "33907-08.html",
            (_, _) if ctx.is_started() => "33907-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
