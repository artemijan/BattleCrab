//! The Dimensional Warp - Part 6 (10806) — port of
//! `dist/game/data/scripts/quests/Q10806_TheDimensionalWarpPart6/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 5. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const ABYSSAL_BERSERKER: i32 = 23478;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10806,
    name: "Q10806_TheDimensionalWarpPart6",
    html_dir: "quests/Q10806_TheDimensionalWarpPart6",
    mob: ABYSSAL_BERSERKER,
    killed_var: "killed_23478",
    previous: Some("Q10805_TheDimensionalWarpPart5"),
    reward_exp: 73_923_033_600,
    reward_item: None,
};
