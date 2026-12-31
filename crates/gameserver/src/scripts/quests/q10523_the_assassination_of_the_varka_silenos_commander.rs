use crate::scripts::ertheia_assassination::ErtheiaAssassination;

pub const QUEST_NAME: &str = "Q10523_TheAssassinationOfTheVarkaSilenosCommander";

const HANSEN: i32 = 33853;
const COMMANDER_MOS: i32 = 27502;
const CLASS_GROUP: &str = "FIGHTER_GROUP";
const NOT_ERTHEIA: &str = "33853-00.html";
const WRONG_CLASS: &str = "33853-00a.htm";
const NOT_YET: &str = "33853-00.html";

pub(in crate::scripts) const QUEST: ErtheiaAssassination = ErtheiaAssassination {
    id: 10523,
    name: QUEST_NAME,
    html_dir: "quests/Q10523_TheAssassinationOfTheVarkaSilenosCommander",
    npc: HANSEN,
    target: COMMANDER_MOS,
    class_group: CLASS_GROUP,
    not_ertheia: NOT_ERTHEIA,
    wrong_class: WRONG_CLASS,
    not_yet: NOT_YET,
    previous: crate::scripts::quests::q10522_the_dark_secret_of_varka_silenos::QUEST_NAME,
    reward_exp: 327_446_943,
    avenger: None,
};
