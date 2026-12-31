//! Disappeared Race New Fairy (823) — port of
//! `dist/game/data/scripts/quests/Q00823_DisappearedRaceNewFairy/`: The
//! stamens of the transformed nymphs for Mimyu: 100 to 300 of them, more for
//! those the Mother Tree Guardians trust, daily, from 102. F176 on the start
//! button. F237: the larger missions could be taken by a forged button, or
//! changed for another once under way.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const MIMYU: i32 = 30747;
const MONSTERS: [i32; 9] = [
    23566, 23567, 23568, 23569, 23570, 23571, 23572, 23573, 23578,
];
const NYMPH_STAMEN: i32 = 46258;
const BASIC_SUPPLY_BOX: i32 = 47178;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47179;
const ADVANCED_SUPPLY_BOX: i32 = 47180;
const MIN_LEVEL: i32 = 102;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30747-00.htm")];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::MotherTreeGuardians,
    npc: MIMYU,
    payer: MIMYU,
    larger_from: &[1, 2],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 5_536_944_000,
    sp: 13_288_590,
    bonus: NO_BONUS,
};

pub struct Q00823DisappearedRaceNewFairy;

impl QuestScript for Q00823DisappearedRaceNewFairy {
    fn id(&self) -> i32 {
        823
    }

    fn name(&self) -> &'static str {
        "Q00823_DisappearedRaceNewFairy"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00823_DisappearedRaceNewFairy"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MIMYU]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MIMYU]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[NYMPH_STAMEN]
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
        MISSIONS.collect(ctx, NYMPH_STAMEN, 100, 1.0);
    }
}
