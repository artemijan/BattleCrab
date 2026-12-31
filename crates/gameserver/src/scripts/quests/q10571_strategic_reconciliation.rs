//! Strategic Reconciliation (10571) — port of
//! `dist/game/data/scripts/quests/Q10571_StrategicReconciliation/`: fifty
//! Dimensional Traces for Tarti. F176 on the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::Levels,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FactionPoints, Finish, NeedLevel},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;

const TARTI: i32 = 34360;
const DIMENSIONAL_TRACES: i32 = 48162;
const MONSTERS: [i32; 10] = [
    // Dimensional Crack
    23755, // Wandering Dead of the Dimension
    23757, // Lost Soul of the Dimension
    23759, // Roaming Vengeance of the Dimension
    23760, // Dimensional Vagabond
    23761, // Dimension Dissolver
    // Dimensional Rift
    23806, // Wandering Dead of the Dimension
    23807, // Wandering Dimensional Spirit
    23808, // Lost Soul of the Dimension
    23809, // Lost Dimensional Evil Thoughts
    23810, // Roaming Vengeance of the Dimension
];
const MIN_LEVEL: i32 = 95;
const MAX_LEVEL: i32 = 106;

/// Who may take the quest.
const START: &[StartRule] = &[(Levels(MIN_LEVEL, MAX_LEVEL), "34360-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34360-02.htm", Show),
    ("34360-03.htm", Show),
    ("34360-04.htm", Accept),
    (
        "34360-07.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                ExpSp(10_758_599_280, 10_758_420),
                FactionPoints(Faction::UnworldlyVisitors, 100),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34360-01.htm"),
    (ANY, At(1), "34360-05.html"),
    (ANY, Started, "34360-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10571StrategicReconciliation;

impl QuestScript for Q10571StrategicReconciliation {
    fn id(&self) -> i32 {
        10571
    }
    fn name(&self) -> &'static str {
        "Q10571_StrategicReconciliation"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10571_StrategicReconciliation"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TARTI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TARTI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[DIMENSIONAL_TRACES]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect(ctx, 1, (DIMENSIONAL_TRACES, 50, 0.5), true);
    }
}
