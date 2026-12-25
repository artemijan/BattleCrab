//! Frintezza Embroidered Soul Cloak (10503) — port of
//! `dist/game/data/scripts/quests/Q10503_FrintezzaEmbroideredSoulCloak/`:
//! Olf Adams wants twenty of Frintezza's Soul Fragments from 80 on; every
//! player of the command channel (or party) on the quest and in range gets
//! one to three when Scarlet van Halisha dies. F176: the start button
//! answered from any state; the port answers only a new quest.

use crate::scripts::quests::soul_cloak::SoulCloak;

pub const QUEST_NAME: &str = "Q10503_FrintezzaEmbroideredSoulCloak";

const BOSS: i32 = 29047; // Scarlet van Halisha
const SOUL_FRAGMENT: i32 = 21724;
const SOUL_CLOAK: i32 = 21721;
const MIN_LEVEL: i32 = 80;

pub(in crate::scripts) const QUEST: SoulCloak = SoulCloak {
    id: 10503,
    name: QUEST_NAME,
    html_dir: "quests/Q10503_FrintezzaEmbroideredSoulCloak",
    bosses: &[BOSS],
    soul_fragment: SOUL_FRAGMENT,
    soul_cloak: SOUL_CLOAK,
    min_level: MIN_LEVEL,
};
