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
