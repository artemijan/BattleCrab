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
