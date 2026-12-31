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
