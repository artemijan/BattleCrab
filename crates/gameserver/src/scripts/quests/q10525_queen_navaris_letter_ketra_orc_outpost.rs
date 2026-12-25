//! Queen Navari's Letter: Ketra Orc Outpost (10525) — port of
//! `dist/game/data/scripts/quests/Q10525_QueenNavarisLetterKetraOrcOutpost/`,
//! the Ertheia [`LetterQuest`] at 76–80 for Stratomancers: Navari's letter
//! sends the player to High Priest Gregory in Goddard, who sends them on to
//! Lugonnes at the Ketra Orc Outpost. Rippers get 10521.
//!
//! [`LetterQuest`]: crate::scripts::quests::letter_quest

use crate::scripts::queen_navaris_letter::QueenNavarisLetter;

pub const QUEST_NAME: &str = "Q10525_QueenNavarisLetterKetraOrcOutpost";

// NPCs
const GREGORY: i32 = 31279;
const LUGONNES: i32 = 33852;
// Items
const SOE_TOWN_OF_GODDARD: i32 = 46731;
const SOE_KETRA_ORC_OUTPOST: i32 = 46732;
const STRATOMANCER: i32 = 187;

pub(in crate::scripts) const QUEST: QueenNavarisLetter = QueenNavarisLetter {
    id: 10525,
    name: QUEST_NAME,
    html_dir: "quests/Q10525_QueenNavarisLetterKetraOrcOutpost",
    class: STRATOMANCER,
    npcs: [GREGORY, LUGONNES],
    scrolls: [SOE_TOWN_OF_GODDARD, SOE_KETRA_ORC_OUTPOST],
};
