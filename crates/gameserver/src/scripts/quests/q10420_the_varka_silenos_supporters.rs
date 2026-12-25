//! The Varka Silenos Supporters (10420) — port of
//! `dist/game/data/scripts/quests/Q10420_TheVarkaSilenosSupporters/`: after
//! 10419, Hansen has a non-Ertheia fighter kill a hundred each of Embryo's
//! backup shooters and wizards at the Varka Silenos Barracks. Each Varka
//! killed calls one up to avenge it, a wizard for the casters and a shooter
//! for the rest, until that hundred is done. F176: the start button checks
//! nothing; the port checks race, class group and level.

use crate::scripts::embryo_supporters::EmbryoSupporters;

pub const QUEST_NAME: &str = "Q10420_TheVarkaSilenosSupporters";

const HANSEN: i32 = 33853;
const EMBRYO_SHOOTER: i32 = 27514;
const EMBRYO_WIZARD: i32 = 27515;
/// The casters: each calls up a backup wizard.
const WIZARD_MONSTERS: [i32; 3] = [
    21355, // Varka Silenos Shaman
    21357, // Varka Silenos Priest
    EMBRYO_WIZARD,
];
/// Every kill the quest counts: the rest call up a backup shooter.
const KILL_NPCS: [i32; 11] = [
    21350, // Varka Silenos Recruit
    21351, // Varka Silenos Footman
    21353, // Varka Silenos Scout
    21354, // Varka Silenos Hunter
    21356, // Grazing Nepenthes
    21358, // Varka Silenos Warrior
    21369, // Varka's Commander
    EMBRYO_SHOOTER,
    21355, // Varka Silenos Shaman
    21357, // Varka Silenos Priest
    EMBRYO_WIZARD,
];

pub(in crate::scripts) const QUEST: EmbryoSupporters = EmbryoSupporters {
    id: 10420,
    name: QUEST_NAME,
    html_dir: "quests/Q10420_TheVarkaSilenosSupporters",
    npc: HANSEN,
    embryo_shooter: EMBRYO_SHOOTER,
    embryo_wizard: EMBRYO_WIZARD,
    wizard_monsters: &WIZARD_MONSTERS,
    kill_npcs: &KILL_NPCS,
    class_group: "FIGHTER_GROUP",
    max_level: None,
    refusal: "33853-08.htm",
};
