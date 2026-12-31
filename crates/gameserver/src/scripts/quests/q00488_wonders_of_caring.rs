use crate::scripts::quests::adventurer_daily_hunt::{ADVENTURER, AdventurerDailyHunt};

pub const QUEST_NAME: &str = "Q00488_WondersOfCaring";

const DOLPHREN: i32 = 32880;
const MONSTERS: [i32; 9] = [
    20965, 20970, 20966, 20971, 20972, 20967, 20973, 20968, 20969,
];
const BOX: i32 = 19500;

pub(in crate::scripts) const QUEST: AdventurerDailyHunt = AdventurerDailyHunt {
    id: 488,
    name: QUEST_NAME,
    html_dir: "quests/Q00488_WondersOfCaring",
    talk_npcs: [ADVENTURER, DOLPHREN],
    monsters: &MONSTERS,
    item: BOX,
    needed: 50,
    min_level: 75,
    max_level: 79,
    start_page: "32327-01.htm",
    hunting_page: "32880-01.html",
    reward_page: "32880-02.html",
    done_page: "32880-03.html",
    reward_adena: 490_545,
    reward_exp: 22_901_550,
    reward_sp: 5_496,
};
