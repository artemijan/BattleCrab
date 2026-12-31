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
