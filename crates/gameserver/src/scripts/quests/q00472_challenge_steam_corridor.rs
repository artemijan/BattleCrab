use crate::scripts::quests::crystal_caverns_daily::CrystalCavernsDaily;

const KECHI: i32 = 25532;

pub(in crate::scripts) const QUEST: CrystalCavernsDaily = CrystalCavernsDaily {
    id: 472,
    name: "Q00472_ChallengeSteamCorridor",
    html_dir: "quests/Q00472_ChallengeSteamCorridor",
    boss: KECHI,
};
