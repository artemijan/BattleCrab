//! Queen Navari's Letter: Varka Silenos Barracks (10521) — port of
//! `dist/game/data/scripts/quests/Q10521_QueenNavarisLetterVarkaSilenosBarracks/`,
//! the Ertheia [`LetterQuest`] at 76–80 for Rippers: Navari's letter sends
//! the player to High Priest Gregory in Goddard, who sends them on to Hansen
//! at the Varka Silenos Barracks. Stratomancers get 10525.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::queen_navaris_letter::QueenNavarisLetter;

pub const QUEST_NAME: &str = "Q10521_QueenNavarisLetterVarkaSilenosBarracks";

// NPCs
const GREGORY: i32 = 31279;
const HANSEN: i32 = 33853;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 46731;
const SOE_VARKA_SILENOS_BARRACKS: i32 = 46730;
const RIPPER: i32 = 186;

pub(in crate::scripts) const QUEST: QueenNavarisLetter = QueenNavarisLetter {
    id: 10521,
    name: QUEST_NAME,
    html_dir: "quests/Q10521_QueenNavarisLetterVarkaSilenosBarracks",
    class: RIPPER,
    npcs: [GREGORY, HANSEN],
    scrolls: [SOE_TOWN_OF_GODDARD, SOE_VARKA_SILENOS_BARRACKS],
};
