//! Changes In The Shadow Of The Mother Tree (674) — port of
//! `dist/game/data/scripts/quests/Q00674_ChangesInTheShadowOfTheMotherTree/`:
//! The creatures under the Mother Tree for Ceriel, paid by Nerupa, more for
//! those the Mother Tree Guardians trust, daily, from 103. F176 on the start
//! button. F237: the larger missions could be taken by a forged button, or
//! changed for another once under way.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::faction_daily::{CERIEL, Missions, NERUPA, NO_BONUS};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;

const MONSTERS: [i32; 9] = [
    24118, 24120, 24122, 24124, 24126, 24139, 24140, 24141, 24142,
];
const BASIC_SUPPLY_BOX: i32 = 48397;
const INTERMEDIATE_SUPPLY_BOX: i32 = 48398;
const ADVANCED_SUPPLY_BOX: i32 = 48399;
const MIN_LEVEL: i32 = 103;
const ELIMINATE_THE_GIANT: i32 = 92411;

const KILLED: &str = "AncientGhosts";

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34415-00.htm")];

/// The missions, and what they pay.
const MISSIONS: Missions = Missions {
    faction: Faction::MotherTreeGuardians,
    npc: CERIEL,
    payer: NERUPA,
    larger_from: &[6, 7],
    min_level: MIN_LEVEL,
    boxes: [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ],
    exp: 27_191_624_760,
    sp: 27_191_610,
    bonus: NO_BONUS,
};

pub struct Q00674ChangesInTheShadowOfTheMotherTree;

impl QuestScript for Q00674ChangesInTheShadowOfTheMotherTree {
    fn id(&self) -> i32 {
        674
    }

    fn name(&self) -> &'static str {
        "Q00674_ChangesInTheShadowOfTheMotherTree"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00674_ChangesInTheShadowOfTheMotherTree"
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
        MISSIONS.count(ctx, KILLED, 200);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_mission(ctx, ELIMINATE_THE_GIANT, KILLED)
    }
}
