use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FinishRepeatable, Give},
    TalkPage,
    When::{At, Completed, Created, HoldingAt},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const KAYSYA: i32 = 34051;
const BOSS: [i32; 3] = [23603, 23604, 26128];
const BLACK_ATELIA_POWDER: i32 = 46145;
const HARDENER_POUCH_R: i32 = 32779;
const MIN_LEVEL: i32 = 101;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34051-00.htm"),
    (Finished("Q10841_DeepInsideAteliaFortress"), "34051-00.htm"),
];

const BUTTONS: &[Button] = &[
    ("34051-02.htm", Show),
    ("34051-03.htm", Show),
    ("34051-04.htm", Accept),
    (
        "34051-07.html",
        Do(
            2,
            &[
                Give(HARDENER_POUCH_R, 1),
                ExpSp(3_631_150_845, 8_714_700),
                FinishRepeatable,
            ],
        ),
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "34051-01.htm"),
    (ANY, HoldingAt(2, BLACK_ATELIA_POWDER, 1), "34051-06.html"),
    (ANY, At(1), "34051-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q00817BlackAteliaResearch;

impl QuestScript for Q00817BlackAteliaResearch {
    fn id(&self) -> i32 {
        817
    }

    fn name(&self) -> &'static str {
        "Q00817_BlackAteliaResearch"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00817_BlackAteliaResearch"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KAYSYA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KAYSYA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &BOSS
    }

    fn quest_items(&self) -> &[i32] {
        &[BLACK_ATELIA_POWDER]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_by_one(ctx, (1, 5), (BLACK_ATELIA_POWDER, 1, 0.6));
    }
}
