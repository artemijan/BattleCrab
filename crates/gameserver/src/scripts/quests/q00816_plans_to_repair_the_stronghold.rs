//! Plans To Repair The Stronghold (816) — port of
//! `dist/game/data/scripts/quests/Q00816_PlansToRepairTheStronghold/`:
//! Materials of the Sel Mahum-held stronghold for Adolph: 200 to 800 of them,
//! more for those the Kingdom's Royal Guards trust, daily, from 101. F176 on
//! the start button. F237: the larger missions could be taken by a forged
//! button, or changed for another once under way; and the largest gave two
//! basic boxes or nothing, for all three chances read alike: it pays like the
//! third now, twice.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const ADOLPH: i32 = 34058;
const MONSTERS: [i32; 8] = [23505, 23506, 23507, 23508, 23509, 23510, 23511, 23512];
const MATERIAL_QUEST: i32 = 46142;
const BASIC_SUPPLY_BOX: i32 = 47175;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47176;
const ADVANCED_SUPPLY_BOX: i32 = 47177;
const MIN_LEVEL: i32 = 101;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34058-00.htm")];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::KingdomRoyalGuards,
    npc: ADOLPH,
    payer: ADOLPH,
    larger_from: &[1, 3, 6],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 18_155_754_360,
    sp: 18_155_700,
    bonus: NO_BONUS,
};

pub struct Q00816PlansToRepairTheStronghold;

impl QuestScript for Q00816PlansToRepairTheStronghold {
    fn id(&self) -> i32 {
        816
    }

    fn name(&self) -> &'static str {
        "Q00816_PlansToRepairTheStronghold"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00816_PlansToRepairTheStronghold"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ADOLPH]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ADOLPH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[MATERIAL_QUEST]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        MISSIONS.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        MISSIONS.on_talk(ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        MISSIONS.collect(ctx, MATERIAL_QUEST, 200, 1.0);
    }
}
