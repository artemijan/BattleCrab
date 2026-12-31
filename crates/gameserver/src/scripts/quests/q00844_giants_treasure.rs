//! Giants Treasure (844) — port of
//! `dist/game/data/scripts/quests/Q00844_GiantsTreasure/`: Ten or twenty old
//! boxes of the giants for Krenaht, daily, from 100 with the Giant Trackers'
//! trust. F176 on the start button. F237: the larger missions could be taken
//! by a forged button, or changed for another once under way.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const KRENAHT: i32 = 34237;
const MONSTERS: [i32; 4] = [23730, 23731, 23732, 23751];
const MIN_LEVEL: i32 = 100;
const OLD_BOX: i32 = 47212;
const GIANT_TRACKERS_BASIC_SUPPLY_BOX: i32 = 47359;
const GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX: i32 = 47360;
const GIANT_TRACKERS_ADVANCED_SUPPLY_BOX: i32 = 47361;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34237-00.htm"),
    (FactionLevel(Faction::GiantTrackers, 2), "34237-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::GiantTrackers,
    npc: KRENAHT,
    payer: KRENAHT,
    larger_from: &[4],
    min_level: MIN_LEVEL,
    boxes: [
        GIANT_TRACKERS_BASIC_SUPPLY_BOX,
        GIANT_TRACKERS_INTERMEDIATE_SUPPLY_BOX,
        GIANT_TRACKERS_ADVANCED_SUPPLY_BOX,
    ],
    exp: 5_932_440_000,
    sp: 14_237_820,
    bonus: NO_BONUS,
};

pub struct Q00844GiantsTreasure;

impl QuestScript for Q00844GiantsTreasure {
    fn id(&self) -> i32 {
        844
    }

    fn name(&self) -> &'static str {
        "Q00844_GiantsTreasure"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00844_GiantsTreasure"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[OLD_BOX]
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
        MISSIONS.collect(ctx, OLD_BOX, 10, 1.0);
    }
}
