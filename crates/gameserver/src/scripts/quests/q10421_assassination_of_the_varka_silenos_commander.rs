//! Assassination of the Varka Silenos Commander (10421) — port of
//! `dist/game/data/scripts/quests/Q10421_AssassinationOfTheVarkaSilenosCommander/`:
//! after 10420, Hansen sends a non-Ertheia fighter after Commander Mos, and
//! pays fifteen of the attribute stone of the player's choice. F176: the
//! start button checks nothing; the port checks race, class group, level
//! and 10420.

use crate::game_loop::quests::tables::ALREADY_COMPLETED;
use crate::scripts::camp_assassination::CampAssassination;

pub const QUEST_NAME: &str = "Q10421_AssassinationOfTheVarkaSilenosCommander";

const HANSEN: i32 = 33853;
const COMMANDER_MOS: i32 = 27502;
/// The six attribute stones the reward buttons name (`reward_<id>`).
pub(in crate::scripts) const STONES: [i32; 6] = [9546, 9547, 9548, 9549, 9550, 9551];

/// The stone a `reward_<id>` button names, if it is one of the six.
pub(in crate::scripts) fn reward_stone(event: &str) -> Option<i32> {
    let id = event.strip_prefix("reward_")?.parse().ok()?;
    STONES.contains(&id).then_some(id)
}

pub(in crate::scripts) const QUEST: CampAssassination = CampAssassination {
    id: 10421,
    name: QUEST_NAME,
    html_dir: "quests/Q10421_AssassinationOfTheVarkaSilenosCommander",
    npc: HANSEN,
    target: COMMANDER_MOS,
    kampf_at: None,
    story: ["02.htm", "03.htm"],
    accept: "04.htm",
    finished: ALREADY_COMPLETED,
    reward_exp: 327_446_943,
    class_group: "FIGHTER_GROUP",
    max_level: None,
    previous: crate::scripts::quests::q10420_the_varka_silenos_supporters::QUEST_NAME,
};
