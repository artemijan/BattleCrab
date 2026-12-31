use crate::scripts::ertheia_assassination::ErtheiaAssassination;

pub const QUEST_NAME: &str = "Q10527_TheAssassinationOfTheKetraOrcCommander";

const LUGONNES: i32 = 33852;
const COMMANDER_TAYR: i32 = 27500;
const CLASS_GROUP: &str = "MAGE_GROUP";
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
