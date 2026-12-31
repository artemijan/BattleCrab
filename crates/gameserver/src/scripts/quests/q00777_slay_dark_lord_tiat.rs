//! Slay Dark Lord Tiat (777) — port of
//! `dist/game/data/scripts/quests/Q00777_SlayDarkLordTiat/`: Tiat's death for
//! Sergeant Allenos, between 93 and 97, daily. F176 on the start button. F235:
//! only the killer's party counted, though Tiat takes a command channel.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::LevelIn,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{FinishDaily, Give},
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::bosses::tiat::seed_of_destruction::{ALLENOS, TIAT};
use crate::scripts::quest_kinds::kills;

pub(crate) const LEVELS: std::ops::RangeInclusive<i32> = 93..=97;
pub(crate) const TIATS_CHARM: i32 = 38575;

/// Who may take the quest.
const START: &[StartRule] = &[(LevelIn(LEVELS), "32526-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32526-02.htm", Show),
    ("32526-03.htm", Accept),
    (
        "32526-06.html",
        Do(2, &[Give(TIATS_CHARM, 100), FinishDaily]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "Complete.html"),
    (ANY, Created, "32526-01.htm"),
    (ANY, At(1), "32526-04.html"),
    (ANY, Started, "32526-05.html"),
];

pub struct Q00777SlayDarkLordTiat;

impl QuestScript for Q00777SlayDarkLordTiat {
    fn id(&self) -> i32 {
        777
    }
    fn name(&self) -> &'static str {
        "Q00777_SlayDarkLordTiat"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00777_SlayDarkLordTiat"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ALLENOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ALLENOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TIAT]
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
        kills::advance_party_near_npc(ctx, true);
    }
}
