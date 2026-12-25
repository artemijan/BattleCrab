//! Weakening the Varka Silenos Forces (764) — port of
//! `dist/game/data/scripts/quests/Q00764_WeakeningTheVarkaSilenosForces/`:
//! Hansen's daily for fighters of 76–80 who are not Ertheia. Fifty Soldier's
//! Badges, then as many of the 900 General's Badges as the player cares to
//! take; every hundred of those adds a tier, up to ten, to the exp and the
//! Steel Door Guild boxes. F176: the start button checks nothing; the port
//! checks level, race and class. F201: on the first talk after the daily
//! reset Hansen showed the no-quest page, and the quest could only be taken
//! on a second talk; the port offers it at once.

use crate::scripts::weakening_forces::WeakeningForces;

pub const QUEST_NAME: &str = "Q00764_WeakeningTheVarkaSilenosForces";

const HANSEN: i32 = 33853;
const MONSTERS: [i32; 15] = [
    21350, // Varka Silenos Recruit
    21353, // Varka Silenos Scout
    21354, // Varka Silenos Hunter
    21355, // Varka Silenos Shaman
    21357, // Varka Silenos Priest
    21358, // Varka Silenos Warrior
    21360, // Varka Silenos Medium
    21362, // Varka Silenos Officer
    21364, // Varka Silenos Seer
    21365, // Varka Silenos Great Magus
    21366, // Varka Silenos General
    21368, // Varka Silenos Great Seer
    21369, // Varka's Commander
    21371, // Varka's Head Magus
    21373, // Varka's Prophet
];
const BADGE_SOLDIER: i32 = 36674;
const BADGE_GENERAL: i32 = 36675;
const GENERAL_CHANCE: f64 = 0.85;
/// Mages are sent away; the Ketra daily takes them instead.
const FOR_MAGES: bool = false;

pub(in crate::scripts) const QUEST: WeakeningForces = WeakeningForces {
    id: 764,
    name: QUEST_NAME,
    html_dir: "quests/Q00764_WeakeningTheVarkaSilenosForces",
    npc: HANSEN,
    monsters: &MONSTERS,
    badges: [BADGE_SOLDIER, BADGE_GENERAL],
    general_chance: GENERAL_CHANCE,
    for_mages: FOR_MAGES,
};
