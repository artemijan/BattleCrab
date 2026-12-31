//! The Assassination of the Ketra Orc Chief (10528) — port of
//! `dist/game/data/scripts/quests/Q10528_TheAssassinationOfTheKetraOrcChief/`:
//! after 10527, Lugonnes sends an Ertheia mage of 76–80 after Chief Brakki,
//! who calls Belos, Sakum's clone, to avenge him as he falls. F176: the
//! start button checks nothing; the port checks race, class group, level
//! and 10527.

use crate::scripts::ertheia_assassination::{Avenger, ErtheiaAssassination};

pub const QUEST_NAME: &str = "Q10528_TheAssassinationOfTheKetraOrcChief";

const LUGONNES: i32 = 33852;
const CHIEF_BRAKKI: i32 = 27501;
const BELOS: i32 = 27513;
const COME_BELOS_PROTECT_ME: i32 = 1_802_370;
const CLASS_GROUP: &str = "MAGE_GROUP";
// The refusals: not Ertheia; not of the class group; level or 10527.
const NOT_ERTHEIA: &str = "33852-00.html";
const WRONG_CLASS: &str = "33852-00a.htm";
const NOT_YET: &str = "33852-00a.htm";

pub(in crate::scripts) const QUEST: ErtheiaAssassination = ErtheiaAssassination {
    id: 10528,
    name: QUEST_NAME,
    html_dir: "quests/Q10528_TheAssassinationOfTheKetraOrcChief",
    npc: LUGONNES,
    target: CHIEF_BRAKKI,
    class_group: CLASS_GROUP,
    not_ertheia: NOT_ERTHEIA,
    wrong_class: WRONG_CLASS,
    not_yet: NOT_YET,
    previous:
        crate::scripts::quests::q10527_the_assassination_of_the_ketra_orc_commander::QUEST_NAME,
    reward_exp: 351_479_151,
    avenger: Some(Avenger {
        npc: BELOS,
        call: COME_BELOS_PROTECT_ME,
    }),
};
