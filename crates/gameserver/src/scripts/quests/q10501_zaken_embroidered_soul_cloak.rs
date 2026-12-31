use crate::scripts::quests::soul_cloak::SoulCloak;

pub const QUEST_NAME: &str = "Q10501_ZakenEmbroideredSoulCloak";

const BOSS: i32 = 29181;
const SOUL_FRAGMENT: i32 = 21722;
const SOUL_CLOAK: i32 = 21719;
const MIN_LEVEL: i32 = 78;

pub(in crate::scripts) const QUEST: SoulCloak = SoulCloak {
    id: 10501,
    name: QUEST_NAME,
    html_dir: "quests/Q10501_ZakenEmbroideredSoulCloak",
    bosses: &[BOSS],
    soul_fragment: SOUL_FRAGMENT,
    reward: SOUL_CLOAK,
    min_level: MIN_LEVEL,
};
