use crate::scripts::quests::soul_cloak::SoulCloak;

pub const QUEST_NAME: &str = "Q10503_FrintezzaEmbroideredSoulCloak";

const BOSS: i32 = 29047;
const SOUL_FRAGMENT: i32 = 21724;
const SOUL_CLOAK: i32 = 21721;
const MIN_LEVEL: i32 = 80;

pub(in crate::scripts) const QUEST: SoulCloak = SoulCloak {
    id: 10503,
    name: QUEST_NAME,
    html_dir: "quests/Q10503_FrintezzaEmbroideredSoulCloak",
    bosses: &[BOSS],
    soul_fragment: SOUL_FRAGMENT,
    reward: SOUL_CLOAK,
    min_level: MIN_LEVEL,
};
