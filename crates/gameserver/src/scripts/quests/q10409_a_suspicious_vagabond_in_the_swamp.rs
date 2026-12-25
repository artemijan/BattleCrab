//! A Suspicious Vagabond in the Swamp (10409) — port of
//! `dist/game/data/scripts/quests/Q10409_ASuspiciousVagabondInTheSwamp/`: Dokara sends a fighter of the other
//! races at 65–70 to find the wounded vagabond. F176: the start button
//! checks nothing; the port checks race, level and class group.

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
