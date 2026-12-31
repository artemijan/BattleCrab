//! A Suspicious Badge (10398) — port of
//! `dist/game/data/scripts/quests/Q10398_ASuspiciousBadge/`: Andy's fifty
//! badges from the Sea of Spores, for Bacon.
//!
//! F176: Andy's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10398_ASuspiciousBadge";

const ANDY: i32 = 33845;
const BACON: i32 = 33846;
pub(in crate::scripts) const SEA_OF_SPORES_MONSTERS: [i32; 6] = [
    20555, // Giant Fungus
    20558, // Rotting Tree
    23305, // Corroded Skeleton
    23306, // Rotten Corpse
    23307, // Corpse Spider
    23308, // Explosive Spider
];
const BADGE: i32 = 36666;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33845-05.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33845-04.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33845-02.htm", Show),
    ("33845-03.html", Accept),
    (
        "33846-03.html",
        Do(
            2,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 6_135_787, 914)],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANDY, Created, "33845-01.htm"),
    (ANDY, At(1), "33845-03.html"),
    (ANDY, Completed, ALREADY_COMPLETED),
    (BACON, At(2), "33846-02.html"),
    (ANY, At(1), "33846-01.html"),
];

pub struct Q10398ASuspiciousBadge;

impl QuestScript for Q10398ASuspiciousBadge {
    fn id(&self) -> i32 {
        10398
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10398_ASuspiciousBadge"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANDY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDY, BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &SEA_OF_SPORES_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BADGE]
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
        kills::collect(ctx, 1, (BADGE, 50, 0.75), false);
    }
}
