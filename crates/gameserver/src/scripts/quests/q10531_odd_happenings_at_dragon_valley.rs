use crate::scripts::dragon_valley_hunt::DragonValleyHunt;

pub const QUEST_NAME: &str = "Q10531_OddHappeningsAtDragonValley";

const MONSTERS: [i32; 12] = [
    23423, 23424, 23425, 23426, 23427, 23428, 23429, 23436, 23437, 23438, 23439, 23440,
];
const SUBJUGATION: i32 = 553_111;

pub(in crate::scripts) const QUEST: DragonValleyHunt = DragonValleyHunt {
    id: 10531,
    name: QUEST_NAME,
    html_dir: "quests/Q10531_OddHappeningsAtDragonValley",
    monsters: &MONSTERS,
    subjugation: SUBJUGATION,
    sp: 23435,
};
