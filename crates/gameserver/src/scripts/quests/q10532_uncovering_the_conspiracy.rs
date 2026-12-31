use crate::scripts::dragon_valley_hunt::DragonValleyHunt;

pub const QUEST_NAME: &str = "Q10532_UncoveringTheConspiracy";

const MONSTERS: [i32; 8] = [23430, 23431, 23432, 23433, 23441, 23442, 23443, 23444];
const SUBJUGATION: i32 = 553_211;

pub(in crate::scripts) const QUEST: DragonValleyHunt = DragonValleyHunt {
    id: 10532,
    name: QUEST_NAME,
    html_dir: "quests/Q10532_UncoveringTheConspiracy",
    monsters: &MONSTERS,
    subjugation: SUBJUGATION,
    sp: 30466,
};
