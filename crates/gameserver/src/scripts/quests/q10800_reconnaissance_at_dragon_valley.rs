use crate::scripts::ertheia_dragon_valley_hunt::ErtheiaDragonValleyHunt;

pub const QUEST_NAME: &str = "Q10800_ReconnaissanceAtDragonValley";

const MONSTERS: [i32; 8] = [23430, 23431, 23432, 23433, 23441, 23442, 23443, 23444];
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 85;
const COUNT: &str = "KillCounts";
const SUBJUGATION: i32 = 580_011;

pub(in crate::scripts) const QUEST: ErtheiaDragonValleyHunt = ErtheiaDragonValleyHunt {
    id: 10800,
    name: QUEST_NAME,
    html_dir: "quests/Q10800_ReconnaissanceAtDragonValley",
    monsters: &MONSTERS,
    min_level: MIN_LEVEL,
    max_level: MAX_LEVEL,
    no_ertheia_page: "noErtheia.html",
    no_level_page: "no_level.html",
    previous: Some((
        crate::scripts::quests::q10799_strange_things_afoot_in_the_valley::QUEST_NAME,
        "restriction.htm",
    )),
    count_var: COUNT,
    subjugation: SUBJUGATION,
    sp: 30466,
};
