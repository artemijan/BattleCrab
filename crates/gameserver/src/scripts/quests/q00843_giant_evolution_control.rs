//! Giant Evolution Control (843) — port of
//! `dist/game/data/scripts/quests/Q00843_GiantEvolutionControl/`: The marred
//! giants for Krenaht: 50 or 100 of them, daily, from 100 with the Giant
//! Trackers' trust; an amity token doubles the pay. F176 on the start button.
//! F237: Krenaht never gave the shine stone he talks of, and offered the
//! trusted the smaller mission only, once the window was closed. The weekly
//! request (837) it reports to is an empty shell in Java. The larger
//! mission's plain reward (3201) draws its box as the amity one (3202) does:
//! Java's 3201 copies the smaller mission's draw. Round 6: the reward has no
//! level check, as in Java.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::supply_missions::SupplyMissions;
use data::enums::Faction;

const KRENAHT: i32 = 34237;
const MONSTERS: [i32; 4] = [23791, 23792, 23793, 23794];
const SHINE_STONE: i32 = 47171;
const MIN_LEVEL: i32 = 100;
const ELIMINATE_THE_MARRED_GIANT: i32 = 84305;
const KILLED: &str = "843";

/// Who may take the quest.
const START: &[StartRule] = &[
    (
        FactionLevel(Faction::GiantTrackers, 2),
        "giantchaser_officer_q0843_02a.htm",
    ),
    (MinLevel(MIN_LEVEL), "giantchaser_officer_q0843_02a.htm"),
];

const MISSIONS: SupplyMissions = SupplyMissions {
    faction: Faction::GiantTrackers,
    pages: "giantchaser_officer_q0843",
    offer: &["07"],
    choice: ["08", "06"],
    larger_from: &[5],
    tool: Some(SHINE_STONE),
    boxes: [47184, 47360, 47361],
    drawn: true,
    exp: 5_536_944_000,
    sp: 13_288_590,
};

pub struct Q00843GiantEvolutionControl;

impl QuestScript for Q00843GiantEvolutionControl {
    fn id(&self) -> i32 {
        843
    }

    fn name(&self) -> &'static str {
        "Q00843_GiantEvolutionControl"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00843_GiantEvolutionControl"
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
        &[SHINE_STONE]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        MISSIONS.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(MISSIONS.on_talk(ctx))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        MISSIONS.count(ctx, KILLED, 50);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        MISSIONS.log(ctx, ELIMINATE_THE_MARRED_GIANT, KILLED)
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        MISSIONS.on_menu_select(ctx, ask, reply);
    }
}
