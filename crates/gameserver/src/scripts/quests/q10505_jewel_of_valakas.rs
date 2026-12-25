//! Jewel Of Valakas (10505) — port of
//! `dist/game/data/scripts/quests/Q10505_JewelOfValakas/`: Valakas' energy
//! caught in a crystal at its death, by every one of the party near it, for
//! its jewel, once, from 85 with a floating stone. F176 on the start button.

use crate::scripts::quests::dragon_jewel::DragonJewel;

const KLEIN: i32 = 31540;
const VALAKAS: i32 = 29028;
const EMPTY_CRYSTAL: i32 = 21906;
const FILLED_CRYSTAL_VALAKAS_ENERGY: i32 = 21908;
const JEWEL_OF_VALAKAS: i32 = 21896;
const VACUALITE_FLOATING_STONE: i32 = 7267;

pub(in crate::scripts) const QUEST: DragonJewel = DragonJewel {
    id: 10505,
    name: "Q10505_JewelOfValakas",
    html_dir: "quests/Q10505_JewelOfValakas",
    npc: KLEIN,
    dragon: VALAKAS,
    crystals: [EMPTY_CRYSTAL, FILLED_CRYSTAL_VALAKAS_ENERGY],
    jewel: JEWEL_OF_VALAKAS,
    stone: VACUALITE_FLOATING_STONE,
};
