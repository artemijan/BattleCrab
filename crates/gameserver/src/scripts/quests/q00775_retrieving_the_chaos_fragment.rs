//! Retrieving The Chaos Fragment (775) — port of
//! `dist/game/data/scripts/quests/Q00775_RetrievingTheChaosFragment/`:
//! Fragments of chaos for Leona Blackbird: 250 to 750 of them, daily, from 99
//! after "Elikia's Letter". F176 on the start button. F237: the larger
//! missions could be taken by a forged button, or changed for another once
//! under way.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const LEONA_BLACKBIRD: i32 = 31595;
const MONSTERS: [i32; 23] = [
    23388, 23387, 23385, 23384, 23386, 23395, 23397, 23399, 23398, 23395, 23396, 23357, 23356,
    23361, 23358, 23355, 23360, 23354, 23357, 23363, 23364, 23362, 23365,
];
const MIN_LEVEL: i32 = 99;
const CHAOS_FRAGMENT: i32 = 37766;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47173;
const ADVANCED_SUPPLY_BOX: i32 = 47174;
/// Java pays `CHAOS_FRAGMENT` in this box's place, a quest item that the
/// `exitQuest` right after takes away again.
const BASIC_SUPPLY_BOX: i32 = 47172;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31595-00.htm"),
    (Finished("Q10455_ElikiasLetter"), "31595-00.htm"),
];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::BlackbirdClan,
    npc: LEONA_BLACKBIRD,
    payer: LEONA_BLACKBIRD,
    larger_from: &[1, 2],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 12_113_489_880,
    sp: 12_113_460,
    bonus: NO_BONUS,
};

pub struct Q00775RetrievingTheChaosFragment;

impl QuestScript for Q00775RetrievingTheChaosFragment {
    fn id(&self) -> i32 {
        775
    }

    fn name(&self) -> &'static str {
        "Q00775_RetrievingTheChaosFragment"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00775_RetrievingTheChaosFragment"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[CHAOS_FRAGMENT]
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
        MISSIONS.collect(ctx, CHAOS_FRAGMENT, 250, 1.0);
    }
}
