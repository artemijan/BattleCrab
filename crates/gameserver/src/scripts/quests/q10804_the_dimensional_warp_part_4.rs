//! The Dimensional Warp - Part 4 (10804) — port of
//! `dist/game/data/scripts/quests/Q10804_TheDimensionalWarpPart4/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 3. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const UNWORLDLY_GOLEM: i32 = 23474;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10804,
    name: "Q10804_TheDimensionalWarpPart4",
    html_dir: "quests/Q10804_TheDimensionalWarpPart4",
    mob: UNWORLDLY_GOLEM,
    killed_var: "killed_23474",
    previous: Some("Q10803_TheDimensionalWarpPart3"),
    reward_exp: 60_425_832_857,
    reward_item: Some(35567),
};
