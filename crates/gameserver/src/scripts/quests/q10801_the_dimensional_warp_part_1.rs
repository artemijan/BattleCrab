//! The Dimensional Warp - Part 1 (10801) — port of
//! `dist/game/data/scripts/quests/Q10801_TheDimensionalWarpPart1/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99.
//! F176 on the start button. F237: a kill counted once for every member of the
//! party, each time for one drawn by lot; here everybody near gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const DIMENSIONAL_BUGBEAR: i32 = 23465;
const DIMENSIONAL_BRACELET_STAGE_1: i32 = 39747;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10801,
    name: "Q10801_TheDimensionalWarpPart1",
    html_dir: "quests/Q10801_TheDimensionalWarpPart1",
    mob: DIMENSIONAL_BUGBEAR,
    killed_var: "killed_23465",
    previous: None,
    reward_exp: 44_442_855_977,
    reward_item: Some(DIMENSIONAL_BRACELET_STAGE_1),
};
