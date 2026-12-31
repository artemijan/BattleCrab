use crate::game_loop::quests::tables::ALREADY_COMPLETED;
use crate::scripts::camp_assassination::CampAssassination;

pub const QUEST_NAME: &str = "Q10426_AssassinationOfTheKetraOrcCommander";

const LUGONNES: i32 = 33852;
const COMMANDER_TAYR: i32 = 27500;
const MAX_LEVEL: i32 = 80;

pub(in crate::scripts) const QUEST: CampAssassination = CampAssassination {
    id: 10426,
    name: QUEST_NAME,
    html_dir: "quests/Q10426_AssassinationOfTheKetraOrcCommander",
    npc: LUGONNES,
    target: COMMANDER_TAYR,
    kampf_at: None,
    story: ["02.htm", "03.htm"],
    accept: "04.htm",
    finished: ALREADY_COMPLETED,
    reward_exp: 327_446_943,
    class_group: "WIZARD_GROUP",
    max_level: Some(MAX_LEVEL),
    previous: crate::scripts::quests::q10425_the_ketra_orc_supporters::QUEST_NAME,
};
