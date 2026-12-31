use crate::scripts::quests::adventurer_daily_hunt::{ADVENTURER, AdventurerDailyHunt};

pub const QUEST_NAME: &str = "Q00489_InThisQuietPlace";

const BESTIAN: i32 = 31280;
const MONSTERS: [i32; 6] = [21646, 21647, 21648, 21649, 21650, 21651];
const EVIL_SPIRIT: i32 = 19501;

pub(in crate::scripts) const QUEST: AdventurerDailyHunt = AdventurerDailyHunt {
    id: 489,
    name: QUEST_NAME,
    html_dir: "quests/Q00489_InThisQuietPlace",
    talk_npcs: [ADVENTURER, BESTIAN],
    monsters: &MONSTERS,
    item: EVIL_SPIRIT,
    needed: 77,
    min_level: 75,
    max_level: 79,
    start_page: "32327-01.htm",
    hunting_page: "31280-01.html",
    reward_page: "32180-02.html",
    done_page: "32180-03.html",
    reward_adena: 426_045,
    reward_exp: 19_890_000,
    reward_sp: 4_773,
};
