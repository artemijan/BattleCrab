//! Conspiracy Behind Door (10388) — port of
//! `dist/game/data/scripts/quests/Q10388_ConspiracyBehindDoor/`: the whisper
//! passed from Elia to Kargos, Hichen and Razden of the Pagans, once, from 97.
//! F176 on the start button. F237: any of the buttons paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::MinLevel,
    NO_QUEST, StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ELIA: i32 = 31329;
const KARGOS: i32 = 33821;
const HICHEN: i32 = 33820;
const RAZDEN: i32 = 33803;
const VISITORS_BADGE: i32 = 8064;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[
    // `addCondMinLevel(MIN_LEVEL, getNoQuestMsg(null))`: the no-quest page
    // answers first, so the talk's own `nolvl.html` never shows.
    (MinLevel(MIN_LEVEL), NO_QUEST),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ELIA, Created, "start.htm"),
    (ELIA, At(1), "go.html"),
    (KARGOS, At(1), "cond1.html"),
    (HICHEN, At(2), "cond2.html"),
    (RAZDEN, At(3), "cond3.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10388ConspiracyBehindDoor;

impl QuestScript for Q10388ConspiracyBehindDoor {
    fn id(&self) -> i32 {
        10388
    }

    fn name(&self) -> &'static str {
        "Q10388_ConspiracyBehindDoor"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10388_ConspiracyBehindDoor"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIA, KARGOS, HICHEN, RAZDEN]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "go.html" => {
                ctx.accept_quest()?;
            }
            "toCond2.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "toCond3.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(VISITORS_BADGE, 1);
            }
            "final.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(29_638_350, 2_963_835);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
