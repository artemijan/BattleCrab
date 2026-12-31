use crate::scripts::quests::suspicious_vagabond::SuspiciousVagabond;

pub const QUEST_NAME: &str = "Q10409_ASuspiciousVagabondInTheSwamp";

const DOKARA: i32 = 33847;
const VAGABOND: i32 = 33848;

pub(in crate::scripts) const QUEST: SuspiciousVagabond = SuspiciousVagabond {
    id: 10409,
    name: QUEST_NAME,
    html_dir: "quests/Q10409_ASuspiciousVagabondInTheSwamp",
    talk_npcs: [DOKARA, VAGABOND],
    class_group: "FIGHTER_GROUP",
    ertheia_page: "09.html",
    refusal_page: "08.htm",
};
