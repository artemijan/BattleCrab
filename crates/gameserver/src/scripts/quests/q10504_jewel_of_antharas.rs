use crate::scripts::quests::dragon_jewel::DragonJewel;

const THEODRIC: i32 = 30755;
const ANTHARAS: i32 = 29068;
const CLEAR_CRYSTAL: i32 = 21905;
const FILLED_CRYSTAL_ANTHARAS_ENERGY: i32 = 21907;
const JEWEL_OF_ANTHARAS: i32 = 21898;
const PORTAL_STONE: i32 = 3865;

pub(in crate::scripts) const QUEST: DragonJewel = DragonJewel {
    id: 10504,
    name: "Q10504_JewelOfAntharas",
    html_dir: "quests/Q10504_JewelOfAntharas",
    npc: THEODRIC,
    dragon: ANTHARAS,
    crystals: [CLEAR_CRYSTAL, FILLED_CRYSTAL_ANTHARAS_ENERGY],
    jewel: JEWEL_OF_ANTHARAS,
    stone: PORTAL_STONE,
};
