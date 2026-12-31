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
