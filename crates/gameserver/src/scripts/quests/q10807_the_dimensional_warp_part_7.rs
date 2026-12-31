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
