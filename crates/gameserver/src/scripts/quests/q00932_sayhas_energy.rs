//! Sayhas Energy (932) — port of
//! `dist/game/data/scripts/quests/Q00932_SayhasEnergy/`: Two or four hundred
//! of Sayha's creatures for Belas, daily, from 102 after "Unbelievable Sight",
//! with the Unworldly Visitors' trust. F176 on the start button. F237: the
//! larger missions could be taken by a forged button, or changed for another
//! once under way.

use crate::game_loop::quests::tables::Cond::{FactionLevel, Finished, MinLevel};
use crate::scripts::faction_hunt_daily::FactionHuntDaily;
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const BELAS: i32 = 34056;
const MONSTERS: [i32; 2] = [23545, 23554];
const UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX: i32 = 47181;
const UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX: i32 = 47182;
const UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX: i32 = 47183;
const MIN_LEVEL: i32 = 102;
const SELECT_QUEST_STAGE_15: i32 = 93211;

pub(in crate::scripts) const QUEST: FactionHuntDaily = FactionHuntDaily {
    id: 932,
    name: "Q00932_SayhasEnergy",
    html_dir: "quests/Q00932_SayhasEnergy",
    monsters: &MONSTERS,
    start: &[
        (MinLevel(MIN_LEVEL), "34056-00.htm"),
        (Finished("Q10831_UnbelievableSight"), "34056-00.htm"),
        (FactionLevel(Faction::UnworldlyVisitors, 4), "34056-00.htm"),
    ],
    missions: Missions {
        faction: Faction::UnworldlyVisitors,
        npc: BELAS,
        payer: BELAS,
        larger_from: &[5],
        min_level: MIN_LEVEL,
        boxes: [
            UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
            UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
            UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
        ],
        exp: 22_221_427_950,
        sp: 22_221_360,
        bonus: NO_BONUS,
    },
    kill_log: SELECT_QUEST_STAGE_15,
};
