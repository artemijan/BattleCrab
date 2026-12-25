//! Hot Spring Water (485) — port of
//! `dist/game/data/scripts/quests/Q00485_HotSpringWater/`, a daily quest for
//! levels 70–74: forty Hot Springs Water Samples from the Hot Springs
//! monsters for Walderal. F176: the start button checks nothing; the port
//! checks the level band.

use crate::scripts::quests::adventurer_daily_hunt::{ADVENTURER, AdventurerDailyHunt};

pub const QUEST_NAME: &str = "Q00485_HotSpringWater";

const WALDERAL: i32 = 30844;
const MONSTERS: [i32; 10] = [
    21314, // Hot Springs Bandersnatchling
    21315, // Hot Springs Buffalo
    21316, // Hot Springs Flava
    21317, // Hot Springs Atroxspawn
    21318, // Hot Springs Antelope
    21319, // Hot Springs Nepenthes
    21320, // Hot Springs Yeti
    21321, // Hot Springs Atrox
    21322, // Hot Springs Bandersnatch
    21323, // Hot Springs Grendel
];
const WATER: i32 = 19497; // Hot Springs Water Sample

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
