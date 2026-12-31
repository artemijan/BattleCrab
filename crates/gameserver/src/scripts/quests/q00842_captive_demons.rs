//! Captive Demons (842) — port of
//! `dist/game/data/scripts/quests/Q00842_CaptiveDemons/`: Two or four hundred
//! of the captive demons put down for Sthor, daily, from 100 with the Giant
//! Trackers' trust. F176 on the start button. F237: the larger missions could
//! be taken by a forged button, or changed for another once under way.

use crate::game_loop::quests::tables::Cond::{FactionLevel, MinLevel};
use crate::scripts::faction_hunt_daily::FactionHuntDaily;
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const STHOR: i32 = 34219;
const MONSTERS: [i32; 4] = [23735, 23736, 23737, 23738];
const GIANT_TRACKERS_BASIC_SUPPLY_BOX: i32 = 47184;
const GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX: i32 = 47185;
const GIANT_TRACKERS_ADVANCED_SUPPLY_BOX: i32 = 47186;
const MIN_LEVEL: i32 = 100;
const DEFEATING_THE_CAPTIVE_DEMONS: i32 = 84205;

pub(in crate::scripts) const QUEST: FactionHuntDaily = FactionHuntDaily {
    id: 842,
    name: "Q00842_CaptiveDemons",
    html_dir: "quests/Q00842_CaptiveDemons",
    monsters: &MONSTERS,
    start: &[
        (MinLevel(MIN_LEVEL), "34219-00.htm"),
        (FactionLevel(Faction::GiantTrackers, 1), "34219-00.htm"),
    ],
    missions: Missions {
        faction: Faction::GiantTrackers,
        npc: STHOR,
        payer: STHOR,
        larger_from: &[3],
        min_level: MIN_LEVEL,
        boxes: [
            GIANT_TRACKERS_BASIC_SUPPLY_BOX,
            GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX,
            GIANT_TRACKERS_ADVANCED_SUPPLY_BOX,
        ],
        exp: 5_536_944_000,
        sp: 13_288_590,
        bonus: NO_BONUS,
    },
    kill_log: DEFEATING_THE_CAPTIVE_DEMONS,
};
