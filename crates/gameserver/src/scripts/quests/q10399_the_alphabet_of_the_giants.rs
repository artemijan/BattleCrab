//! The Alphabet of the Giants (10399) — port of
//! `dist/game/data/scripts/quests/Q10399_TheAlphabetOfTheGiants/`: Bacon's
//! fifty Giant's alphabet tablets from the stakatos and Laikels.
//!
//! F176: Bacon's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10399_TheAlphabetOfTheGiants";

const BACON: i32 = 33846;
pub(in crate::scripts) const STAKATO_AND_LAIKEL: [i32; 2] = [
    23309, // Corpse Looter Stakato
    23310, // Lesser Laikel
];
const TABLET: i32 = 36667;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33846-08.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33846-07.htm"),
    (
        Finished(super::q10398_a_suspicious_badge::QUEST_NAME),
        "33846-07.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33846-02.htm", Show),
    ("33846-03.htm", Accept),
    (
        "33846-06.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 8_779_765, 914)],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33846-01.htm"),
    (ANY, At(1), "33846-04.html"),
    (ANY, At(2), "33846-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10399TheAlphabetOfTheGiants;

impl QuestScript for Q10399TheAlphabetOfTheGiants {
    fn id(&self) -> i32 {
        10399
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10399_TheAlphabetOfTheGiants"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &STAKATO_AND_LAIKEL
    }
    fn quest_items(&self) -> &[i32] {
        &[TABLET]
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
        kills::collect(ctx, 1, (TABLET, 50, 1.0), false);
    }
}
