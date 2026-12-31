//! Slay Dark Lord Ekimus (776) — port of
//! `dist/game/data/scripts/quests/Q00776_SlayDarkLordEkimus/`: Ekimus' death
//! for Officer Tepios, daily, from 95. F176 on the start button. F237: only
//! the killer's party counted, though Ekimus takes a command channel.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{FinishDaily, Give},
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const TEPIOS: i32 = 32603;
const EKIMUS: i32 = 29150;
const MIN_LEVEL: i32 = 95;
const FREED_SOUL_CRYSTAL: i32 = 38576;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32603-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32603-02.htm", Show),
    ("32603-03.htm", Accept),
    (
        "32603-06.html",
        Do(2, &[Give(FREED_SOUL_CRYSTAL, 100), FinishDaily]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "Complete.html"),
    (ANY, Created, "32603-01.htm"),
    (ANY, At(1), "32603-04.html"),
    (ANY, Started, "32603-05.html"),
];

pub struct Q00776SlayDarkLordEkimus;

impl QuestScript for Q00776SlayDarkLordEkimus {
    fn id(&self) -> i32 {
        776
    }

    fn name(&self) -> &'static str {
        "Q00776_SlayDarkLordEkimus"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00776_SlayDarkLordEkimus"
    }

    fn start_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[EKIMUS]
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
