//! The Dimensional Warp - Part 5 (10805) — port of
//! `dist/game/data/scripts/quests/Q10805_TheDimensionalWarpPart5/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 4. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::scripts::quests::dimensional_warp::DimensionalWarp;

const ABYSSAL_GOLEM: i32 = 23483;

pub(in crate::scripts) const QUEST: DimensionalWarp = DimensionalWarp {
    id: 10805,
    name: "Q10805_TheDimensionalWarpPart5",
    html_dir: "quests/Q10805_TheDimensionalWarpPart5",
    mob: ABYSSAL_GOLEM,
    killed_var: "killed_23483",
    previous: Some("Q10804_TheDimensionalWarpPart4"),
    reward_exp: 66_530_730_240,
    reward_item: Some(35567),
};
