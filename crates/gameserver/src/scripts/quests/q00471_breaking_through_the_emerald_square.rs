//! Breaking Through The Emerald Square (471) — port of
//! `dist/game/data/scripts/quests/Q00471_BreakingThroughTheEmeraldSquare/`:
//! Emabifi's death for Fioren of Parnassus, daily, from 97. F176 on the start
//! button. F237: the reward button paid at any step, and the quest could be
//! done once only, though it is a daily one.

use crate::scripts::quests::crystal_caverns_daily::CrystalCavernsDaily;

const EMABIFI: i32 = 25881;

pub(in crate::scripts) const QUEST: CrystalCavernsDaily = CrystalCavernsDaily {
    id: 471,
    name: "Q00471_BreakingThroughTheEmeraldSquare",
    html_dir: "quests/Q00471_BreakingThroughTheEmeraldSquare",
    boss: EMABIFI,
};
