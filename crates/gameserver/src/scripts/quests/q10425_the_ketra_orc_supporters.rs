//! The Ketra Orc Supporters (10425) — port of
//! `dist/game/data/scripts/quests/Q10425_TheKetraOrcSupporters/`: after
//! 10424, Lugonnes has a non-Ertheia wizard of 76–80 kill a hundred each of
//! Embryo's backup shooters and wizards at the Ketra Orc Outpost. Each Ketra
//! orc killed calls one up to avenge it, a wizard for the casters and a
//! shooter for the rest, until that hundred is done. F176: the start button
//! checks nothing; the port checks race, class group and level.

use crate::scripts::embryo_supporters::EmbryoSupporters;

pub const QUEST_NAME: &str = "Q10425_TheKetraOrcSupporters";

const LUGONNES: i32 = 33852;
const EMBRYO_SHOOTER: i32 = 27511;
const EMBRYO_WIZARD: i32 = 27512;
/// The casters: each calls up a backup wizard.
const WIZARD_MONSTERS: [i32; 4] = [
    21334, // Ketra Orc Medium
    21338, // Ketra Orc Seer
    21342, // Ketra Orc Grand Priest
    EMBRYO_WIZARD,
];
/// Every kill the quest counts: the rest call up a backup shooter.
const KILL_NPCS: [i32; 12] = [
    21327, // Ketra Orc Raider
    21331, // Ketra Orc Warrior
    21332, // Ketra Orc Lieutenant
    21335, // Ketra Orc Elite Soldier
    21336, // Ketra Orc White Captain
    21339, // Ketra Orc Officer
    21340, // Ketra Orc Battalion Commander
    EMBRYO_SHOOTER,
    21334, // Ketra Orc Medium
    21338, // Ketra Orc Seer
    21342, // Ketra Orc Grand Priest
    EMBRYO_WIZARD,
];
const MAX_LEVEL: i32 = 80;

pub(in crate::scripts) const QUEST: EmbryoSupporters = EmbryoSupporters {
    id: 10425,
    name: QUEST_NAME,
    html_dir: "quests/Q10425_TheKetraOrcSupporters",
    npc: LUGONNES,
    embryo_shooter: EMBRYO_SHOOTER,
    embryo_wizard: EMBRYO_WIZARD,
    wizard_monsters: &WIZARD_MONSTERS,
    kill_npcs: &KILL_NPCS,
    class_group: "WIZARD_GROUP",
    max_level: Some(MAX_LEVEL),
    refusal: "33852-08.html",
};
