use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{CERIEL, Missions, NERUPA};
use commons::number::ToNumber;
use data::enums::Faction;

const MONSTERS: [i32; 5] = [24118, 24120, 24122, 24124, 24126];
const NERUPA_BUD_PETAL: i32 = 48368;
const BASIC_SUPPLY_BOX: i32 = 48397;
const INTERMEDIATE_SUPPLY_BOX: i32 = 48398;
const ADVANCED_SUPPLY_BOX: i32 = 48399;
const MIN_LEVEL: i32 = 103;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34415-00.htm"),
    (
        FactionLevel(Faction::MotherTreeGuardians, 4),
        "34415-00.htm",
    ),
];

const MISSIONS: Missions = Missions {
    faction: Faction::MotherTreeGuardians,
    npc: CERIEL,
    payer: NERUPA,
    larger_from: &[8, 9],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 27_191_624_760,
    sp: 27_191_610,
    bonus: |ctx, size| {
        // The largest sum is one adena more than three times the smallest.
        let adena = [2_495_659, 4_991_318, 7_486_978][(size - 1).to_usize()];
        ctx.give_adena(adena, true);
    },
};

pub struct Q00675WhatTheThreadOfThePastShows;

impl QuestScript for Q00675WhatTheThreadOfThePastShows {
    fn id(&self) -> i32 {
        675
    }

    fn name(&self) -> &'static str {
        "Q00675_WhatTheThreadOfThePastShows"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00675_WhatTheThreadOfThePastShows"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CERIEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CERIEL, NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[NERUPA_BUD_PETAL]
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
        MISSIONS.collect(ctx, NERUPA_BUD_PETAL, 30, 1.0);
    }
}
