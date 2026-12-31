//! The Dimensional Warp - Part 2 (10802) — port of
//! `dist/game/data/scripts/quests/Q10802_TheDimensionalWarpPart2/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 1. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const DIMENSIONAL_BINDER: i32 = 23467;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10802,
    name: "Q10802_TheDimensionalWarpPart2",
    html_dir: "quests/Q10802_TheDimensionalWarpPart2",
    mob: DIMENSIONAL_BINDER,
    killed_var: "killed_23467",
    previous: Some("Q10801_TheDimensionalWarpPart1"),
    reward_exp: 49_380_951_086,
    reward_item: None,
};
