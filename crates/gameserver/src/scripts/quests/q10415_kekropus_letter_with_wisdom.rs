//! Kekropus' Letter: With Wisdom (10415) — port of
//! `dist/game/data/scripts/quests/Q10415_KekropusLetterWithWisdom/`,
//! a [`LetterQuest`] for mages of the other races at 70–75: Kekropus's letter sends
//! the player to Andrei in Goddard, who sends them on to Janitt at the Wall
//! of Argos. Only mages get it; fighters get 10414.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::kekropus_letter_wall_of_argos::WallOfArgosLetter;

pub const QUEST_NAME: &str = "Q10415_KekropusLetterWithWisdom";

pub(in crate::scripts) const QUEST: WallOfArgosLetter = WallOfArgosLetter {
    id: 10415,
    name: QUEST_NAME,
    html_dir: "quests/Q10415_KekropusLetterWithWisdom",
    mages: true,
};
