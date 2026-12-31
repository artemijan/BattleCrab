//! The Villain of the Underground Mine, Teredor (459) — port of
//! `dist/game/data/scripts/quests/Q00459_TheVillainOfTheUndergroundMineTeredor/`:
//! Teredor for Filaur, once a day. F176 on the start button. F230: asking
//! again gave it a second time on the same day, and the next day's first
//! question said "no quest". Round 22: Java's range test leaves the height
//! out (`checkIfInRange(…, false)`); on cond 1 Filaur answers with the reminder
//! page 30535-06 where Java repeats the accept page 30535-05 (J, fixed: 06 is
//! otherwise unused and is the reminder).

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Show},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;

const FILAUR: i32 = 30535;
const TEREDOR: i32 = 25785;
const PROOF_OF_FIDELITY: i32 = 19450;
const MIN_LEVEL: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30535-00.html")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30535-02.htm", Show),
    ("30535-03.htm", Show),
    ("30535-04.htm", Show),
    ("30535-05.htm", Accept),
];

pub struct Q00459TheVillainOfTheUndergroundMineTeredor;

impl QuestScript for Q00459TheVillainOfTheUndergroundMineTeredor {
    fn id(&self) -> i32 {
        459
    }
    fn name(&self) -> &'static str {
        "Q00459_TheVillainOfTheUndergroundMineTeredor"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00459_TheVillainOfTheUndergroundMineTeredor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FILAUR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FILAUR]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TEREDOR]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        ctx.press_or_no_quest(BUTTONS, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today("Complete.html") {
            return Some(answer);
        }
        let page = if ctx.is_created() {
            "30535-01.htm"
        } else if ctx.is_cond(2) {
            ctx.give_items(PROOF_OF_FIDELITY, 6);
            ctx.exit_quest_type(QuestType::Daily, true);
            "30535-07.html"
        } else {
            // J, fixed: Java answers 30535-05.htm (the accept page) again.
            "30535-06.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_within_reach(ctx, true);
    }
}
