//! Contamination Containment (841) — port of
//! `dist/game/data/scripts/quests/Q00841_ContaminationContainment/`: The
//! enraged nymphs for Guardian Irene: 30 to 90 of them, more for those the
//! Mother Tree Guardians trust, daily, from 102 after "Elven Botany"; an amity
//! token doubles the pay. F176 on the start button. F237: no kill was ever
//! counted once the mission was chosen, and Java asked for 100 to 300 where
//! the pages say 30 to 90. The weekly request (838) it reports to is an empty
//! shell in Java.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::supply_missions::SupplyMissions;
use data::enums::Faction;

const IRENE: i32 = 34233;
const MONSTERS: [i32; 4] = [23786, 23787, 23788, 23789];
const PURIFIED_WATER: i32 = 47170;
const MIN_LEVEL: i32 = 102;
const DEFEAT_THE_ENRAGED_NYMPH: i32 = 84105;
const KILLED: &str = "killed_Nymphs";

/// Who may take the quest.
const START: &[StartRule] = &[
    (
        FactionLevel(Faction::MotherTreeGuardians, 2),
        "guardian_leader_q0841_02a.htm",
    ),
    (MinLevel(MIN_LEVEL), "guardian_leader_q0841_02.htm"),
    (
        Finished("Q10851_ElvenBotany"),
        "guardian_leader_q0841_02.htm",
    ),
];

const MISSIONS: SupplyMissions = SupplyMissions {
    faction: Faction::MotherTreeGuardians,
    pages: "guardian_leader_q0841",
    offer: &["07", "07a"],
    choice: ["08", "06"],
    larger_from: &[4, 5],
    tool: Some(PURIFIED_WATER),
    boxes: [47178, 47179, 47180],
    drawn: true,
    exp: 5_536_944_000,
    sp: 13_288_590,
};

pub struct Q00841ContaminationContainment;

impl QuestScript for Q00841ContaminationContainment {
    fn id(&self) -> i32 {
        841
    }

    fn name(&self) -> &'static str {
        "Q00841_ContaminationContainment"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00841_ContaminationContainment"
    }

    fn start_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PURIFIED_WATER]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[IRENE]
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
        // Java's arms (dead behind its cond-1 check, F237) move on only at
        // the kill after the count is reached (`if (killed >= N) setCond;
        // else count++`), with no sound on it. J, fixed: the step moves on
        // the kill that reaches the 30/60/90 the pages ask for.
        MISSIONS.count(ctx, KILLED, 30);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        MISSIONS.log(ctx, DEFEAT_THE_ENRAGED_NYMPH, KILLED)
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        MISSIONS.on_menu_select(ctx, ask, reply);
    }
}
