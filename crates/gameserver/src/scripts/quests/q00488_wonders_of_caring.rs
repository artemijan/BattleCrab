//! Wonders of Caring (488) — port of
//! `dist/game/data/scripts/quests/Q00488_WondersOfCaring/`, a daily quest for
//! levels 75–79: fifty Relic Boxes from the ancient monsters for Recipe
//! Merchant Dolphren. F176: the start button checks nothing; the port checks
//! the level band. F197: with the boxes gathered, the Adventurer repeated
//! the hunting reminder; the port shows the "take them to Dolphren" page.

use crate::scripts::quests::adventurer_daily_hunt::{ADVENTURER, AdventurerDailyHunt};

pub const QUEST_NAME: &str = "Q00488_WondersOfCaring";

const DOLPHREN: i32 = 32880;
const MONSTERS: [i32; 9] = [
    20965, // Chimera Piece
    20970, // Soldier of Ancient Times
    20966, // Mutated Creation
    20971, // Warrior of Ancient Times
    20972, // Shaman of Ancient Times
    20967, // Creature of the Past
    20973, // Forgotten Ancient People
    20968, // Forgotten Face
    20969, // Giant's Shadow
];
const BOX: i32 = 19500; // Relic Box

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
