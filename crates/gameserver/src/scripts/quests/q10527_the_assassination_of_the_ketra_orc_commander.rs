//! The Assassination of the Ketra Orc Commander (10527) — port of
//! `dist/game/data/scripts/quests/Q10527_TheAssassinationOfTheKetraOrcCommander/`:
//! after 10526, Lugonnes sends an Ertheia mage of 76–80 after Commander
//! Tayr. F176: the start button checks nothing; the port checks race, class
//! group, level and 10526. F199: a player under 76 or over 80, or who had
//! not finished 10526, was turned away with `33852-00a.html`, which is not
//! in the quest's folder, so the dialog came up blank; the port shows
//! `33852-00a.htm`, the page 10528 shows for the same refusal.

use crate::scripts::ertheia_assassination::ErtheiaAssassination;

pub const QUEST_NAME: &str = "Q10527_TheAssassinationOfTheKetraOrcCommander";

const LUGONNES: i32 = 33852;
const COMMANDER_TAYR: i32 = 27500;
const CLASS_GROUP: &str = "MAGE_GROUP";
// The refusals: not Ertheia; not of the class group; level or 10526.
const NOT_ERTHEIA: &str = "33852-00.html";
const WRONG_CLASS: &str = "33852-00a.htm";
const NOT_YET: &str = "33852-00a.htm";

pub(in crate::scripts) const QUEST: ErtheiaAssassination = ErtheiaAssassination {
    id: 10527,
    name: QUEST_NAME,
    html_dir: "quests/Q10527_TheAssassinationOfTheKetraOrcCommander",
    npc: LUGONNES,
    target: COMMANDER_TAYR,
    class_group: CLASS_GROUP,
    not_ertheia: NOT_ERTHEIA,
    wrong_class: WRONG_CLASS,
    not_yet: NOT_YET,
    previous: crate::scripts::quests::q10526_the_dark_secret_of_the_ketra_orcs::QUEST_NAME,
    reward_exp: 327_446_943,
    avenger: None,
};
