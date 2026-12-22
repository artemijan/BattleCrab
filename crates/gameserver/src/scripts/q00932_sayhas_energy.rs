//! Sayhas Energy (932) — port of
//! `dist/game/data/scripts/quests/Q00932_SayhasEnergy/`: Two or four hundred
//! of Sayha's creatures for Belas, daily, from 102 after "Unbelievable Sight",
//! with the Unworldly Visitors' trust. F176 on the start button. F237: the
//! larger missions could be taken by a forged button, or changed for another
//! once under way.

use super::faction_hunt_daily::FactionHuntDaily;
use crate::game_loop::character::faction::Faction;

const BELAS: i32 = 34056;
const MONSTERS: [i32; 2] = [23545, 23554];
const UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX: i32 = 47181;
const UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX: i32 = 47182;
const UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX: i32 = 47183;
const MIN_LEVEL: i32 = 102;
const SELECT_QUEST_STAGE_15: i32 = 93211;

pub(super) const QUEST: FactionHuntDaily = FactionHuntDaily {
    id: 932,
    name: "Q00932_SayhasEnergy",
    html_dir: "quests/Q00932_SayhasEnergy",
    npc: BELAS,
    page_prefix: "34056-",
    monsters: &MONSTERS,
    min_level: MIN_LEVEL,
    previous_quest: Some("Q10831_UnbelievableSight"),
    faction: Faction::UnworldlyVisitors,
    start_trust: 4,
    large_mission_trust: 5,
    basic_supply_box: UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
    intermediate_supply_box: UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
    advanced_supply_box: UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
    exp: 22_221_427_950,
    sp: 22_221_360,
    kill_log: SELECT_QUEST_STAGE_15,
};
