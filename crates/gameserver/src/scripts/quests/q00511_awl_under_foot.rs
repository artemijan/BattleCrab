//! Awl Under Foot (511) — port of
//! `dist/game/data/scripts/quests/Q00511_AwlUnderFoot/`: The wardens of the
//! fortresses buy the marks of their prisons' monsters, from 85, for the clan
//! that holds the fortress. F176 on the start button, which also asks for the
//! fortress now (F260).

use crate::scripts::ai::others::fortress_services::owns_fort_of_npc;
use crate::scripts::under_foot::UnderFoot;

const NPCS: [i32; 21] = [
    35666, 35698, 35735, 35767, 35804, 35835, 35867, 35904, 35936, 35974, 36011, 36043, 36081,
    36118, 36149, 36181, 36219, 36257, 36294, 36326, 36364,
];
const MARK: i32 = 9797;
const MIN_LEVEL: i32 = 85;

pub(in crate::scripts) const QUEST: UnderFoot = UnderFoot {
    id: 511,
    name: "Q00511_AwlUnderFoot",
    html_dir: "quests/Q00511_AwlUnderFoot",
    wardens: &NPCS,
    mark: MARK,
    min_level: MIN_LEVEL,
    holds: owns_fort_of_npc,
};
