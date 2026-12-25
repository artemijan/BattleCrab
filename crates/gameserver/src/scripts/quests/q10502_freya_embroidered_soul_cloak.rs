//! Freya Embroidered Soul Cloak (10502) — port of
//! `dist/game/data/scripts/quests/Q10502_FreyaEmbroideredSoulCloak/`: Olf
//! Adams wants twenty of Freya's Soul Fragments from 82 on; every player of
//! the command channel (or party) on the quest and in range gets one to
//! three when Freya dies (either mode). F176: the start button
//! answered from any state; the port answers only a new quest.

use crate::scripts::quests::soul_cloak::SoulCloak;

pub const QUEST_NAME: &str = "Q10502_FreyaEmbroideredSoulCloak";

const BOSSES: [i32; 2] = [29179, 29180]; // Freya, Freya (hard)
const SOUL_FRAGMENT: i32 = 21723;
const SOUL_CLOAK: i32 = 21720;
const MIN_LEVEL: i32 = 82;

pub(in crate::scripts) const QUEST: SoulCloak = SoulCloak {
    id: 10502,
    name: QUEST_NAME,
    html_dir: "quests/Q10502_FreyaEmbroideredSoulCloak",
    bosses: &BOSSES,
    soul_fragment: SOUL_FRAGMENT,
    soul_cloak: SOUL_CLOAK,
    min_level: MIN_LEVEL,
};
