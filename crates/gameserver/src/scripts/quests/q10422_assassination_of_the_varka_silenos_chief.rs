use crate::game_loop::quests::tables::NO_QUEST;
use crate::scripts::camp_assassination::CampAssassination;

pub const QUEST_NAME: &str = "Q10422_AssassinationOfTheVarkaSilenosChief";

const HANSEN: i32 = 33853;
const CHIEF_HORUS: i32 = 27503;
const KAMPF_AT: (i32, i32, i32, i32) = (105_626, -43053, -1721, 0);

pub(in crate::scripts) const QUEST: CampAssassination = CampAssassination {
    id: 10422,
    name: QUEST_NAME,
    html_dir: "quests/Q10422_AssassinationOfTheVarkaSilenosChief",
    npc: HANSEN,
    target: CHIEF_HORUS,
    kampf_at: Some(KAMPF_AT),
    story: ["02.htm", "04.html"],
    accept: "03.htm",
    finished: NO_QUEST,
    class_group: "FIGHTER_GROUP",
    max_level: Some(80),
    previous:
        crate::scripts::quests::q10421_assassination_of_the_varka_silenos_commander::QUEST_NAME,
    reward_exp: 351_479_151,
};
