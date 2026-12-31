//! Sabotage The Embryo Supplies (845) — port of
//! `dist/game/data/scripts/quests/Q00845_SabotageTheEmbryoSupplies/`: The
//! Embryo's supplies for Logart Van Dyke: 40 to 120 of them, daily, from 101
//! after "Bloody Battle - Seizing Supplies", with the Kingdom's Royal Guards'
//! trust. F176 on the start button. F237: the larger missions could be taken
//! by a forged button, or changed for another once under way.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const LOGART_VAN_DYKE: i32 = 34235;
const MONSTERS: [i32; 10] = [
    23589, 23507, 23506, 23505, 23508, 23537, 23538, 23509, 23512, 23511,
];
const EMBRYO_SUPPLIES: i32 = 47197;
const BASIC_SUPPLY_BOX: i32 = 47175;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47176;
const ADVANCED_SUPPLY_BOX: i32 = 47177;
const MIN_LEVEL: i32 = 101;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34235-00.htm"),
    (
        Finished("Q10844_BloodyBattleSeizingSupplies"),
        "34235-00.htm",
    ),
    (FactionLevel(Faction::KingdomRoyalGuards, 2), "34235-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::KingdomRoyalGuards,
    npc: LOGART_VAN_DYKE,
    payer: LOGART_VAN_DYKE,
    larger_from: &[5, 8],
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

pub struct Q00845SabotageTheEmbryoSupplies;

impl QuestScript for Q00845SabotageTheEmbryoSupplies {
    fn id(&self) -> i32 {
        845
    }

    fn name(&self) -> &'static str {
        "Q00845_SabotageTheEmbryoSupplies"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00845_SabotageTheEmbryoSupplies"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LOGART_VAN_DYKE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LOGART_VAN_DYKE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[EMBRYO_SUPPLIES]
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
        MISSIONS.collect(ctx, EMBRYO_SUPPLIES, 40, 0.5);
    }
}
