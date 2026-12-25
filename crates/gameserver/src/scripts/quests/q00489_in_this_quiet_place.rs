//! In This Quiet Place (489) — port of
//! `dist/game/data/scripts/quests/Q00489_InThisQuietPlace/`, a daily quest for
//! levels 75–79: seventy-seven Traces of Evil Spirit from the scarabs, ants
//! and shrine guards for Bestian. F176: the start button checks nothing; the
//! port checks the level band.

use crate::scripts::quests::adventurer_daily_hunt::{ADVENTURER, AdventurerDailyHunt};

pub const QUEST_NAME: &str = "Q00489_InThisQuietPlace";

const BESTIAN: i32 = 31280;
const MONSTERS: [i32; 6] = [
    21646, // Grave Scarab
    21647, // Scavenger Scarab
    21648, // Grave Ant
    21649, // Scavenger Ant
    21650, // Shrine Knight
    21651, // Shrine Guard
];
const EVIL_SPIRIT: i32 = 19501; // Trace of Evil Spirit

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
