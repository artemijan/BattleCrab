use crate::game_loop::quests::tables::ALREADY_COMPLETED;
use crate::scripts::camp_assassination::CampAssassination;

pub const QUEST_NAME: &str = "Q10421_AssassinationOfTheVarkaSilenosCommander";

const HANSEN: i32 = 33853;
const COMMANDER_MOS: i32 = 27502;

pub(in crate::scripts) const QUEST: CampAssassination = CampAssassination {
    id: 10421,
    name: QUEST_NAME,
    html_dir: "quests/Q10421_AssassinationOfTheVarkaSilenosCommander",
    npc: HANSEN,
    target: COMMANDER_MOS,
    kampf_at: None,
    story: ["02.htm", "03.htm"],
    accept: "04.htm",
    finished: ALREADY_COMPLETED,
    reward_exp: 327_446_943,
    class_group: "FIGHTER_GROUP",
    max_level: None,
    previous: crate::scripts::quests::q10420_the_varka_silenos_supporters::QUEST_NAME,
};
