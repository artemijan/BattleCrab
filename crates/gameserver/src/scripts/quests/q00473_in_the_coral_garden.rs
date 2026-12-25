//! In The Coral Garden (473) — port of
//! `dist/game/data/scripts/quests/Q00473_InTheCoralGarden/`: Michael's death
//! for Fioren of Parnassus, daily, from 97. F176 on the start button. F237:
//! the reward button paid at any step, and the quest could be done once only,
//! though it is a daily one.

use crate::scripts::quests::crystal_caverns_daily::CrystalCavernsDaily;

const MICHAEL: i32 = 25799;

pub(in crate::scripts) const QUEST: CrystalCavernsDaily = CrystalCavernsDaily {
    id: 473,
    name: "Q00473_InTheCoralGarden",
    html_dir: "quests/Q00473_InTheCoralGarden",
    boss: MICHAEL,
};
