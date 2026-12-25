//! Zaken Embroidered Soul Cloak (10501) — port of
//! `dist/game/data/scripts/quests/Q10501_ZakenEmbroideredSoulCloak/`: Olf
//! Adams wants twenty of Zaken's Soul Fragments from 78 on; every player of
//! the command channel (or party) on the quest and in range gets one to
//! three when Zaken dies. F176: the start button
//! answered from any state; the port answers only a new quest.

use crate::scripts::quests::soul_cloak::SoulCloak;

pub const QUEST_NAME: &str = "Q10501_ZakenEmbroideredSoulCloak";

const BOSS: i32 = 29181; // Zaken
const SOUL_FRAGMENT: i32 = 21722;
const SOUL_CLOAK: i32 = 21719;
const MIN_LEVEL: i32 = 78;

pub(in crate::scripts) const QUEST: SoulCloak = SoulCloak {
    id: 10501,
    name: QUEST_NAME,
    html_dir: "quests/Q10501_ZakenEmbroideredSoulCloak",
    bosses: &[BOSS],
    soul_fragment: SOUL_FRAGMENT,
    soul_cloak: SOUL_CLOAK,
    min_level: MIN_LEVEL,
};
