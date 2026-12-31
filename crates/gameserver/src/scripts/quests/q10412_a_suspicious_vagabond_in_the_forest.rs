use crate::scripts::quests::suspicious_vagabond::SuspiciousVagabond;

pub const QUEST_NAME: &str = "Q10412_ASuspiciousVagabondInTheForest";

const HATUBA: i32 = 33849;
const VAGABOND: i32 = 33850;

pub(in crate::scripts) const QUEST: SuspiciousVagabond = SuspiciousVagabond {
    id: 10412,
    name: QUEST_NAME,
    html_dir: "quests/Q10412_ASuspiciousVagabondInTheForest",
    talk_npcs: [HATUBA, VAGABOND],
    class_group: "MAGE_GROUP",
    ertheia_page: "08.html",
    refusal_page: "09.htm",
};
