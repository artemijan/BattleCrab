//! The Dimensional Warp - Part 3 (10803) — port of
//! `dist/game/data/scripts/quests/Q10803_TheDimensionalWarpPart3/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 2. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const UNWORDLY_ETIN: i32 = 23471;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10803,
    name: "Q10803_TheDimensionalWarpPart3",
    html_dir: "quests/Q10803_TheDimensionalWarpPart3",
    mob: UNWORDLY_ETIN,
    killed_var: "killed_23471",
    previous: Some("Q10802_TheDimensionalWarpPart2"),
    reward_exp: 54_383_249_571,
    reward_item: Some(35569),
};
