//! Marionette Spirit (10762) — port of
//! `dist/game/data/scripts/quests/Q10762_MarionetteSpirit/`: Vorbos wants a
//! Magic Chain Key, which a Marionette Spirit drops seven times in ten.

use crate::scripts::chain_key_quest::ChainKeyQuest;

pub const QUEST_NAME: &str = "Q10762_MarionetteSpirit";

// Monster
const MARIONETTE_SPIRIT: i32 = 23418;
// Items
const MAGIC_CHAIN_KEY: i32 = 39488;

const DROP_RATE: i32 = 70;

pub(in crate::scripts) const QUEST: ChainKeyQuest = ChainKeyQuest {
    id: 10762,
    name: QUEST_NAME,
    html_dir: "quests/Q10762_MarionetteSpirit",
    monsters: &[MARIONETTE_SPIRIT],
    magic_chain_key: MAGIC_CHAIN_KEY,
    drop_rate: Some(DROP_RATE),
    previous_quest: crate::scripts::quests::q10761_an_orc_in_love::QUEST_NAME,
    exp: 896_996,
};
