//! The Dimensional Warp - Part 7 (10807) — port of
//! `dist/game/data/scripts/quests/Q10807_TheDimensionalWarpPart7/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 6. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const ABYSSAL_BINDER: i32 = 23481;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10807,
    name: "Q10807_TheDimensionalWarpPart7",
    html_dir: "quests/Q10807_TheDimensionalWarpPart7",
    mob: ABYSSAL_BINDER,
    killed_var: "killed_23481",
    previous: Some("Q10806_TheDimensionalWarpPart6"),
    reward_exp: 90_422_325_000,
    reward_item: None,
};
