use crate::scripts::embryo_supporters::EmbryoSupporters;

pub const QUEST_NAME: &str = "Q10425_TheKetraOrcSupporters";

const LUGONNES: i32 = 33852;
const EMBRYO_SHOOTER: i32 = 27511;
const EMBRYO_WIZARD: i32 = 27512;
const WIZARD_MONSTERS: [i32; 4] = [21334, 21338, 21342, EMBRYO_WIZARD];
const KILL_NPCS: [i32; 12] = [
    21327,
    21331,
    21332,
    21335,
    21336,
    21339,
    21340,
    EMBRYO_SHOOTER,
    21334,
    21338,
    21342,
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
