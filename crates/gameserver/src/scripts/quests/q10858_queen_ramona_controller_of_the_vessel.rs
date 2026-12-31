//! Queen Ramona Controller Of The Vessel (10858) — port of
//! `dist/game/data/scripts/quests/Q10858_QueenRamonaControllerOfTheVessel/`:
//! Queen Ramona felled, with a party near, for Kekropus, once, from 102 after
//! "Superion Appears". F176 on the start button. The fight is in
//! `scripts/ai/bosses/ramona.rs`.

use crate::scripts::kekropus_boss_quest::KekropusBossQuest;

const RAMONA: i32 = 26143;
const SUPER_GIANT_CHAPTER_1: i32 = 46150;

pub(in crate::scripts) const QUEST: KekropusBossQuest = KekropusBossQuest {
    id: 10858,
    name: "Q10858_QueenRamonaControllerOfTheVessel",
    html_dir: "quests/Q10858_QueenRamonaControllerOfTheVessel",
    page_prefix: "leader_kekrops_q10858_",
    boss: RAMONA,
    reward_item: SUPER_GIANT_CHAPTER_1,
    exp: 1_630_746_824,
    sp: 14_221_620,
};
