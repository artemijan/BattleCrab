//! Terrifying Chertuba (10763) — port of
//! `dist/game/data/scripts/quests/Q10763_TerrifyingChertuba/`: Vorbos wants
//! the Magic Chain Key off a Chertuba's Mirage or Illusion.

use crate::scripts::chain_key_quest::ChainKeyQuest;

pub const QUEST_NAME: &str = "Q10763_TerrifyingChertuba";

// Monsters
const CHERTUBA_MIRAGE: i32 = 23421;
const CHERTUBA_ILLUSION: i32 = 23422;
// Items
const MAGIC_CHAIN_KEY: i32 = 39489;

pub(in crate::scripts) const QUEST: ChainKeyQuest = ChainKeyQuest {
    id: 10763,
    name: QUEST_NAME,
    html_dir: "quests/Q10763_TerrifyingChertuba",
    monsters: &[CHERTUBA_ILLUSION, CHERTUBA_MIRAGE],
    magic_chain_key: MAGIC_CHAIN_KEY,
    drop_rate: None,
    previous_quest: crate::scripts::quests::q10762_marionette_spirit::QUEST_NAME,
    exp: 1_529_848,
};
