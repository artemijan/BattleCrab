//! Utilize The Darkness Seed Of Infinity (780) — port of
//! `dist/game/data/scripts/quests/Q00780_UtilizeTheDarknessSeedOfInfinity/`:
//! 50 to 500 marred soul crystals from the Seed of Infinity for Officer
//! Tepios, from 95. F176 on the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::MinLevel,
    Press::{Accept, DoWhen, Show},
    StartRule,
    Step::{Exchange, ExpSp, FinishRepeatable, NeedLevel},
    TalkPage,
    When::{At, Between, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const TEPIOS: i32 = 32530;
const MONSTER_LIST: [i32; 7] = [23405, 23406, 23407, 23409, 23411, 23412, 23413];
const MARRED_SOUL_CRYSTAL: i32 = 38580;
const FREED_SOUL_CRYSTAL: i32 = 38576;
const MIN_LEVEL: i32 = 95;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "officer_tepios_q0780_02.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "officer_tepios_q0780_01.htm"),
    (ANY, At(1), "officer_tepios_q0780_05.htm"),
    (ANY, At(2), "officer_tepios_q0780_06.htm"),
    (ANY, At(3), "officer_tepios_q0780_07.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("officer_tepios_q0780_03.htm", Show),
    ("officer_tepios_q0780_09.htm", Show),
    ("officer_tepios_q0780_04.htm", Accept),
    (
        "officer_tepios_q0780_08.htm",
        DoWhen(
            Between(2, 3),
            &[
                NeedLevel(MIN_LEVEL),
                Exchange(MARRED_SOUL_CRYSTAL, FREED_SOUL_CRYSTAL, 5),
                ExpSp(1_637_472_704, 0),
                FinishRepeatable,
            ],
        ),
    ),
];

pub struct Q00780UtilizeTheDarknessSeedOfInfinity;

impl QuestScript for Q00780UtilizeTheDarknessSeedOfInfinity {
    fn id(&self) -> i32 {
        780
    }

    fn name(&self) -> &'static str {
        "Q00780_UtilizeTheDarknessSeedOfInfinity"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00780_UtilizeTheDarknessSeedOfInfinity"
    }

    fn start_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_LIST
    }

    fn quest_items(&self) -> &[i32] {
        &[MARRED_SOUL_CRYSTAL]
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
        kills::gather_from_seed(ctx, MARRED_SOUL_CRYSTAL);
    }
}
