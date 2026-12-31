//! Superion Appears (10856) — port of
//! `dist/game/data/scripts/quests/Q10856_SuperionAppears/`: Kekropus' alarm
//! about the Superion, carried to Meldina and back, then to Histy on board,
//! once, from 102. F176 on the start button. F237: a finished quest was wiped
//! at the next visit, and with it the way to 10857, 10858 and 10859; one link
//! misspells its page; the steps were passed by their links alone.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEKROPUS: i32 = 34222;
const MELDINA: i32 = 32214;
const HISTY: i32 = 34243;
const MIN_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "level_check.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (KEKROPUS, Created, "34222-01.htm"),
    (KEKROPUS, At(1), "34222-09.htm"),
    (KEKROPUS, At(2), "34222-07.htm"),
    (KEKROPUS, At(3), "34222-08.htm"),
    (MELDINA, At(1), "34214-01.htm"),
    (MELDINA, At(2), "34214-04.htm"),
    (HISTY, At(3), "34243-01.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10856SuperionAppears;

impl QuestScript for Q10856SuperionAppears {
    fn id(&self) -> i32 {
        10856
    }

    fn name(&self) -> &'static str {
        "Q10856_SuperionAppears"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10856_SuperionAppears"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS, MELDINA, HISTY]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34222-02.htm" | "34222-05.htm" | "34222-06.htm" | "34214-02.htm" => {}
            "34222-03.htm" => {
                ctx.accept_quest()?;
            }
            "34222_06.htm" => {
                return Some("34222-06.htm".to_string());
            }
            "34214-03.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34222-04.htm" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            "teleport" if ctx.is_cond(3) => {
                ctx.teleport_to(79827, 152_588, 2309);
                return None;
            }
            "finish" if ctx.is_cond(3) => {
                ctx.give_adena(164_122, true);
                ctx.add_exp_and_sp(592_571_412, 1_422_162);
                ctx.exit_quest(false, true);
                return Some("34243-02.htm".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
