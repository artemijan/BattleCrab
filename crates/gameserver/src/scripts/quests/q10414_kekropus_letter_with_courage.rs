//! Kekropus' Letter: With Courage (10414) — port of
//! `dist/game/data/scripts/quests/Q10414_KekropusLetterWithCourage/`,
//! a [`LetterQuest`] for fighters of the other races at 70–75: Kekropus's letter sends
//! the player to Andrei in Goddard, who sends them on to Janitt at the Wall
//! of Argos. Only fighters get it; mages get 10415.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::kekropus_letter_wall_of_argos::WallOfArgosLetter;

pub const QUEST_NAME: &str = "Q10414_KekropusLetterWithCourage";

pub(in crate::scripts) const QUEST: WallOfArgosLetter = WallOfArgosLetter {
    id: 10414,
    name: QUEST_NAME,
    html_dir: "quests/Q10414_KekropusLetterWithCourage",
    mages: false,
};
