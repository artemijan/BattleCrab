//! Fioren's three daily quests of the Crystal Caverns: Breaking Through The
//! Emerald Square (471), Challenge Steam Corridor (472) and In The Coral
//! Garden (473), ports of `dist/game/data/scripts/quests/Q0047N_*/`.
//!
//! Each is the death of one boss of the caverns for Fioren of Parnassus,
//! daily, from 97, for eight certificates. They differ in the boss alone.
//!
//! Each quest file holds its `CrystalCavernsDaily` as `QUEST`; the logic is
//! here once.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{FinishDaily, Give},
    TalkPage,
    When::{At, Created, DoneToday},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const FIOREN: i32 = 33044;
const MIN_LEVEL: i32 = 97;
const CERTIFICATE: i32 = 30387;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "33044-02.html")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33044-03.htm", Show),
    ("33044-04.html", Accept),
    ("33044-07.html", Do(2, &[Give(CERTIFICATE, 8), FinishDaily])),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "33044-08.html"),
    (ANY, Created, "33044-01.htm"),
    (ANY, At(1), "33044-05.html"),
    (ANY, At(2), "33044-06.html"),
];

/// What one of the three differs from the others in.
pub(in crate::scripts) struct CrystalCavernsDaily {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The boss whose death the quest wants.
    pub boss: i32,
}

impl QuestScript for CrystalCavernsDaily {
    fn id(&self) -> i32 {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        self.html_dir
    }

    fn start_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.boss)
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
        kills::advance_party_within_reach(ctx, false);
    }
}
