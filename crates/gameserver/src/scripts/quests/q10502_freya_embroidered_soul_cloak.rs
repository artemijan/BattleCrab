use crate::scripts::quests::soul_cloak::SoulCloak;

pub const QUEST_NAME: &str = "Q10502_FreyaEmbroideredSoulCloak";

const BOSSES: [i32; 2] = [29179, 29180];
const SOUL_FRAGMENT: i32 = 21723;
const SOUL_CLOAK: i32 = 21720;
const MIN_LEVEL: i32 = 82;

pub(in crate::scripts) const QUEST: SoulCloak = SoulCloak {
    id: 10502,
    name: QUEST_NAME,
    html_dir: "quests/Q10502_FreyaEmbroideredSoulCloak",
    bosses: &BOSSES,
    soul_fragment: SOUL_FRAGMENT,
    reward: SOUL_CLOAK,
    min_level: MIN_LEVEL,
};
