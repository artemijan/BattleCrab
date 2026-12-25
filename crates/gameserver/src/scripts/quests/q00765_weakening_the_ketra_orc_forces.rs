//! Weakening the Ketra Orc Forces (765) — port of
//! `dist/game/data/scripts/quests/Q00765_WeakeningTheKetraOrcForces/`:
//! Lugonnes' daily for mages of 76–80 who are not Ertheia. Fifty Soldier's
//! Badges, then as many of the 900 General's Badges as the player cares to
//! take; every hundred of those adds a tier, up to ten, to the exp and the
//! Steel Door Guild boxes. F176: the start button checks nothing; the port
//! checks level, race and class. F201: on the first talk after the daily
//! reset Lugonnes showed the no-quest page, and the quest could only be
//! taken on a second talk; the port offers it at once.

use crate::scripts::weakening_forces::WeakeningForces;

pub const QUEST_NAME: &str = "Q00765_WeakeningTheKetraOrcForces";

const LUGONNES: i32 = 33852;
const MONSTERS: [i32; 15] = [
    21324, // Ketra Orc Footman
    21327, // Ketra Orc Raider
    21328, // Ketra Orc Scout
    21329, // Ketra Orc Shaman
    21331, // Ketra Orc Warrior
    21332, // Ketra Orc Lieutenant
    21334, // Ketra Orc Medium
    21336, // Ketra Orc White Captain
    21338, // Ketra Orc Seer
    21339, // Ketra Orc General
    21340, // Ketra Orc Battalion Commander
    21342, // Ketra Orc Grand Seer
    21343, // Ketra Commander
    21345, // Ketra's Head Shaman
    21347, // Ketra Prophet
];
const BADGE_SOLDIER: i32 = 36676;
const BADGE_GENERAL: i32 = 36677;
const GENERAL_CHANCE: f64 = 0.35;
/// Fighters are sent away; the Varka daily takes them instead.
const FOR_MAGES: bool = true;

pub(in crate::scripts) const QUEST: WeakeningForces = WeakeningForces {
    id: 765,
    name: QUEST_NAME,
    html_dir: "quests/Q00765_WeakeningTheKetraOrcForces",
    npc: LUGONNES,
    monsters: &MONSTERS,
    badges: [BADGE_SOLDIER, BADGE_GENERAL],
    general_chance: GENERAL_CHANCE,
    for_mages: FOR_MAGES,
};
