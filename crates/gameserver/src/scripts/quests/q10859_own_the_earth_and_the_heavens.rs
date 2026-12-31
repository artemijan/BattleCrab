//! Own The Earth And The Heavens (10859) — port of
//! `dist/game/data/scripts/quests/Q10859_OwnTheEarthAndTheHeavens/`: Helios
//! felled, with a party near, for Kekropus, once, from 102 after "Superion
//! Appears". F176 on the start button. The fight is in `scripts/ai/bosses/helios.rs`.

use crate::scripts::kekropus_boss_quest::KekropusBossQuest;

const HELIOS: i32 = 29305;
const BLOODY_ETERNAL_STONE_FRAGMENT: i32 = 37801;

pub(in crate::scripts) const QUEST: KekropusBossQuest = KekropusBossQuest {
    id: 10859,
    name: "Q10859_OwnTheEarthAndTheHeavens",
    html_dir: "quests/Q10859_OwnTheEarthAndTheHeavens",
    page_prefix: "leader_kekrops_q10859_",
    boss: HELIOS,
    reward_item: BLOODY_ETERNAL_STONE_FRAGMENT,
    exp: 895_909_764,
    sp: 63_997_290,
};
