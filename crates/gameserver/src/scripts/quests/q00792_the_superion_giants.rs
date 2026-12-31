//! The Superion Giants (792) — port of
//! `dist/game/data/scripts/quests/Q00792_TheSuperionGiants/`: Traces of the
//! scattered giants for Histy: 100 to 300 of them, more for those the Giant
//! Trackers trust, daily, from 102 after "Superion Appears". F176 on the start
//! button. F237: the larger missions could be taken by a forged button, or
//! changed for another once under way.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const HISTY: i32 = 34243;
const MONSTERS: [i32; 10] = [
    23774, 23775, 23776, 23777, 23778, 23779, 23780, 23781, 23782, 23783,
];
const TRACES_OF_THE_SCATTERED_GIANT: i32 = 47192;
const BASIC_SUPPLY_BOX: i32 = 48254;
const INTERMEDIATE_SUPPLY_BOX: i32 = 48255;
const ADVANCED_SUPPLY_BOX: i32 = 48256;
const MIN_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34243-00.htm"),
    (Finished("Q10856_SuperionAppears"), "34243-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::GiantTrackers,
    npc: HISTY,
    payer: HISTY,
    larger_from: &[6, 7],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 22_221_427_950,
    sp: 22_221_360,
    bonus: NO_BONUS,
};

pub struct Q00792TheSuperionGiants;

impl QuestScript for Q00792TheSuperionGiants {
    fn id(&self) -> i32 {
        792
    }

    fn name(&self) -> &'static str {
        "Q00792_TheSuperionGiants"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00792_TheSuperionGiants"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HISTY]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HISTY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[TRACES_OF_THE_SCATTERED_GIANT]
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
        MISSIONS.collect(ctx, TRACES_OF_THE_SCATTERED_GIANT, 100, 1.0);
    }
}
