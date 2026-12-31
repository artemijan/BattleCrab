use crate::scripts::embryo_supporters::EmbryoSupporters;

pub const QUEST_NAME: &str = "Q10420_TheVarkaSilenosSupporters";

const HANSEN: i32 = 33853;
const EMBRYO_SHOOTER: i32 = 27514;
const EMBRYO_WIZARD: i32 = 27515;
const WIZARD_MONSTERS: [i32; 3] = [21355, 21357, EMBRYO_WIZARD];
const KILL_NPCS: [i32; 11] = [
    21350,
    21351,
    21353,
    21354,
    21356,
    21358,
    21369,
    EMBRYO_SHOOTER,
    21355,
    21357,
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
