use crate::scripts::under_foot::holds_castle;
use crate::scripts::within_the_darkness::WithinTheDarkness;

const NPCS: [i32; 9] = [
    36403, 36404, 36405, 36406, 36407, 36408, 36409, 36410, 36411,
];
const MIN_LEVEL: i32 = 90;

pub(in crate::scripts) const QUEST: WithinTheDarkness = WithinTheDarkness {
    id: 727,
    name: "Q00727_HopeWithinTheDarkness",
    html_dir: "quests/Q00727_HopeWithinTheDarkness",
    wardens: &NPCS,
    min_level: MIN_LEVEL,
    holds: holds_castle,
    epaulettes: 300,
};
