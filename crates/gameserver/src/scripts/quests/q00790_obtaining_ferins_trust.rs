//! Obtaining Ferins Trust (790) — port of
//! `dist/game/data/scripts/quests/Q00790_ObtainingFerinsTrust/`: Souls of the
//! mutated spirits for Cyphona: 200 to 600 of them, more for those the
//! Unworldly Visitors trust, daily, from 102. F176 on the start button. F237:
//! the larger missions could be taken by a forged button, or changed for
//! another once under way.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{Missions, NO_BONUS};
use data::enums::Faction;

const CYPHONA: i32 = 34055;
const MONSTERS: [i32; 16] = [
    23541, 23550, 23542, 23551, 23543, 23552, 23544, 23553, 23546, 23555, 23547, 23556, 23545,
    23557, 23549, 23558,
];
const MIN_LEVEL: i32 = 102;
const MUTATED_SPIRITS_SOUL: i32 = 45849;
const UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX: i32 = 47181;
const UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX: i32 = 47182;
const UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX: i32 = 47183;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34055-00.htm")];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::UnworldlyVisitors,
    npc: CYPHONA,
    payer: CYPHONA,
    larger_from: &[1, 2],
    min_level: MIN_LEVEL,
    boxes: [
        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
    ],
    exp: 22_221_427_950,
    sp: 22_221_360,
    bonus: NO_BONUS,
};

pub struct Q00790ObtainingFerinsTrust;

impl QuestScript for Q00790ObtainingFerinsTrust {
    fn id(&self) -> i32 {
        790
    }

    fn name(&self) -> &'static str {
        "Q00790_ObtainingFerinsTrust"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00790_ObtainingFerinsTrust"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[MUTATED_SPIRITS_SOUL]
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
        MISSIONS.collect(ctx, MUTATED_SPIRITS_SOUL, 200, 1.0);
    }
}
