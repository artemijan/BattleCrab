//! Utilize The Darkness Seed Of Annihilation (781) — port of
//! `dist/game/data/scripts/quests/Q00781_UtilizeTheDarknessSeedOfAnnihilation/`:
//! 50 to 500 soul stone dusts from the Seed of Annihilation for Klemis, from
//! 85. F176 on the start button.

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

const KLEMIS: i32 = 32734;
const MONSTER_LIST: [i32; 20] = [
    22746, 22747, 22748, 22749, 22750, 22751, 22752, 22753, 22754, 22755, 22756, 22757, 22758,
    22759, 22760, 22761, 22762, 22763, 22764, 22765,
];
const SOUL_STONE_DUST: i32 = 15536;
const SOUL_STONE_FRAGMENT: i32 = 15486;
const MIN_LEVEL: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "clemis_q0781_02.htm")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "clemis_q0781_01.htm"),
    (ANY, At(1), "clemis_q0781_05.htm"),
    (ANY, At(2), "clemis_q0781_06.htm"),
    (ANY, At(3), "clemis_q0781_07.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("clemis_q0781_03.htm", Show),
    ("clemis_q0781_09.htm", Show),
    ("clemis_q0781_04.htm", Accept),
    (
        "clemis_q0781_08.htm",
        DoWhen(
            Between(2, 3),
            &[
                NeedLevel(MIN_LEVEL),
                Exchange(SOUL_STONE_DUST, SOUL_STONE_FRAGMENT, 5),
                ExpSp(1_637_472_704, 0),
                FinishRepeatable,
            ],
        ),
    ),
];

pub struct Q00781UtilizeTheDarknessSeedOfAnnihilation;

impl QuestScript for Q00781UtilizeTheDarknessSeedOfAnnihilation {
    fn id(&self) -> i32 {
        781
    }

    fn name(&self) -> &'static str {
        "Q00781_UtilizeTheDarknessSeedOfAnnihilation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00781_UtilizeTheDarknessSeedOfAnnihilation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEMIS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEMIS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_LIST
    }

    fn quest_items(&self) -> &[i32] {
        &[SOUL_STONE_DUST]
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
        kills::gather_from_seed(ctx, SOUL_STONE_DUST);
    }
}
