//! A Sword Hidden In A Smile (737) — port of
//! `dist/game/data/scripts/quests/Q00737_ASwordHiddenInASmile/`: Ten to thirty
//! proofs of liberty for Histy, daily, from 102 with the Giant Trackers'
//! trust. F176 on the start button. F237: the larger missions could be taken
//! by a forged button, or changed for another once under way.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::Missions;
use data::enums::Faction;

const HISTY: i32 = 34243;
const MONSTERS: [i32; 2] = [23816, 23817];
const MIN_LEVEL: i32 = 102;
const FIGHTER_STONE_SHARD: i32 = 48166;
const PROOF_OF_LIBERTY: i32 = 48165;
const BASIC_SUPPLY_BOX: i32 = 48254;
const INTERMEDIATE_SUPPLY_BOX: i32 = 48255;
const ADVANCED_SUPPLY_BOX: i32 = 48256;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34243-00.htm"),
    (FactionLevel(Faction::GiantTrackers, 4), "34243-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::GiantTrackers,
    npc: HISTY,
    payer: HISTY,
    larger_from: &[8, 9],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 22_221_427_950,
    sp: 22_221_360,
    bonus: |ctx, size| ctx.give_items(FIGHTER_STONE_SHARD, i64::from(size * 2 - 1)),
};

pub struct Q00737ASwordHiddenInASmile;

impl QuestScript for Q00737ASwordHiddenInASmile {
    fn id(&self) -> i32 {
        737
    }

    fn name(&self) -> &'static str {
        "Q00737_ASwordHiddenInASmile"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00737_ASwordHiddenInASmile"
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
        &[PROOF_OF_LIBERTY]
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
        MISSIONS.collect(ctx, PROOF_OF_LIBERTY, 10, 1.0);
    }
}
