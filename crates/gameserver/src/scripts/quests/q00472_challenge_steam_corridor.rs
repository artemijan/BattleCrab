//! Challenge Steam Corridor (472) — port of
//! `dist/game/data/scripts/quests/Q00472_ChallengeSteamCorridor/`: Kechi's
//! death for Fioren of Parnassus, daily, from 97. F176 on the start button.
//! F237: the reward button paid at any step, and the quest could be done once
//! only, though it is a daily one.

use crate::scripts::quests::crystal_caverns_daily::CrystalCavernsDaily;

const KECHI: i32 = 25532;

pub(in crate::scripts) const QUEST: CrystalCavernsDaily = CrystalCavernsDaily {
    id: 472,
    name: "Q00472_ChallengeSteamCorridor",
    html_dir: "quests/Q00472_ChallengeSteamCorridor",
    boss: KECHI,
};
