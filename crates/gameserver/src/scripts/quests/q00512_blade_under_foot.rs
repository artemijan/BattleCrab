use crate::scripts::under_foot::{UnderFoot, holds_castle};

const NPCS: [i32; 9] = [
    36403, 36404, 36405, 36406, 36407, 36408, 36409, 36410, 36411,
];
const MARK: i32 = 9798;
const MIN_LEVEL: i32 = 90;

pub(in crate::scripts) const QUEST: UnderFoot = UnderFoot {
    id: 512,
    name: "Q00512_BladeUnderFoot",
    html_dir: "quests/Q00512_BladeUnderFoot",
    wardens: &NPCS,
    mark: MARK,
    min_level: MIN_LEVEL,
    holds: holds_castle,
};
