use crate::scripts::queen_navaris_letter::QueenNavarisLetter;

pub const QUEST_NAME: &str = "Q10521_QueenNavarisLetterVarkaSilenosBarracks";

const GREGORY: i32 = 31279;
const HANSEN: i32 = 33853;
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
