//! Final Embryo Apostle (10454) — port of
//! `dist/game/data/scripts/quests/Q10454_FinalEmbryoApostle/`: Camille's death
//! for Erda, for the whole party, once, from 102. F176 on the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;

const ERDA: i32 = 34319;
const CAMILLE: i32 = 26236;
const SCROLL_ENCHANT_R_GRADE_WEAPON: i32 = 19447;
const SCROLL_ENCHANT_R_GRADE_ARMOR: i32 = 19448;
const MIN_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34319-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34319-02.htm", Show),
    ("34319-03.htm", Show),
    ("34319-07.html", Show),
    ("34319-04.htm", Accept),
    (
        "34319-08.html",
        Do(
            2,
            &[
                Give(SCROLL_ENCHANT_R_GRADE_WEAPON, 1),
                Give(SCROLL_ENCHANT_R_GRADE_ARMOR, 1),
                ExpSp(36_255_499_714, 87_013_199),
                Finish,
            ],
        ),
    ),
];

pub struct Q10454FinalEmbryoApostle;

impl QuestScript for Q10454FinalEmbryoApostle {
    fn id(&self) -> i32 {
        10454
    }

    fn name(&self) -> &'static str {
        "Q10454_FinalEmbryoApostle"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10454_FinalEmbryoApostle"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[CAMILLE]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond_else_no_quest(ctx, "34319-01.htm", "34319-05.html", "34319-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party(ctx);
    }
}
