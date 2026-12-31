use crate::scripts::ertheia_dragon_valley_hunt::ErtheiaDragonValleyHunt;

pub const QUEST_NAME: &str = "Q10799_StrangeThingsAfootInTheValley";

const MONSTERS: [i32; 11] = [
    23423, 23424, 23425, 23427, 23428, 23429, 23436, 23437, 23438, 23439, 23440,
];
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;
const COUNT: &str = "KillCount";
const SUBJUGATION: i32 = 579_911;

pub(in crate::scripts) const QUEST: ErtheiaDragonValleyHunt = ErtheiaDragonValleyHunt {
    id: 10799,
    name: QUEST_NAME,
    html_dir: "quests/Q10799_StrangeThingsAfootInTheValley",
    monsters: &MONSTERS,
    min_level: MIN_LEVEL,
    max_level: MAX_LEVEL,
    no_ertheia_page: "33973-00.htm",
    no_level_page: "33973-09.htm",
    previous: None,
    count_var: COUNT,
    subjugation: SUBJUGATION,
    sp: 23435,
};
