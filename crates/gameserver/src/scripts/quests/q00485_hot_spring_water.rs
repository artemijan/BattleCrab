use crate::scripts::quests::adventurer_daily_hunt::{ADVENTURER, AdventurerDailyHunt};

pub const QUEST_NAME: &str = "Q00485_HotSpringWater";

const WALDERAL: i32 = 30844;
const MONSTERS: [i32; 10] = [
    21314, 21315, 21316, 21317, 21318, 21319, 21320, 21321, 21322, 21323,
];
const WATER: i32 = 19497;

pub(in crate::scripts) const QUEST: AdventurerDailyHunt = AdventurerDailyHunt {
    id: 485,
    name: QUEST_NAME,
    html_dir: "quests/Q00485_HotSpringWater",
    talk_npcs: [ADVENTURER, WALDERAL],
    monsters: &MONSTERS,
    item: WATER,
    needed: 40,
    min_level: 70,
    max_level: 74,
    start_page: "32327-01.html",
    hunting_page: "30844-01.html",
    reward_page: "30844-02.html",
    done_page: "30844-03.html",
    reward_adena: 371_745,
    reward_exp: 9_483_000,
    reward_sp: 2_275,
};
