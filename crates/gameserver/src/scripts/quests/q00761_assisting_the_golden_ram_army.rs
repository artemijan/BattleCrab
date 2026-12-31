//! Assisting the Golden Ram Army (761) — port of
//! `dist/game/data/scripts/quests/Q00761_AssistingTheGoldenRamArmy/`: Pierce's
//! daily for non-Ertheia fighters at 65–70 in the Swamp of Screams. Fifty
//! Intact Stakato Shells open the hand-in, and every Intact Stakato Talon
//! gathered after them raises the pay. F176: the start button checks
//! nothing; the port checks race, level and class group.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Category, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::Run,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::mercenary_daily::{self, MIN_LEVEL};
use data::model::quest::state;

pub const QUEST_NAME: &str = "Q00761_AssistingTheGoldenRamArmy";

const PIERCE: i32 = 31553;
const MONSTERS: [i32; 10] = [
    21508, // Splinter Stakato
    21509, // Splinter Stakato Worker
    21510, // Splinter Stakato Soldier
    21511, // Splinter Stakato Drone
    21513, // Needle Stakato
    21514, // Needle Stakato Worker
    21515, // Needle Stakato Soldier
    21516, // Needle Stakato Drone
    21517, // Needle Stakato Drone
    21518, // Frenzied Stakato Soldier
];
// Items
const SHELL: i32 = 36668; // Intact Stakato Shell
const TALON: i32 = 36669; // Intact Stakato Talon
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "FIGHTER_GROUP";

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "31553-10.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "31553-11.htm"),
    (Category(CLASS_GROUP), "31553-11.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31553-02.htm", Show),
    ("31553-03.htm", Show),
    ("31553-07.html", Show),
    ("31553-08.html", Show),
    ("31553-04.htm", Accept),
    (
        "31553-09.html",
        Do(2, &[Run(|ctx| mercenary_daily::pay(ctx, TALON))]),
    ),
];

pub struct Q00761AssistingTheGoldenRamArmy;

impl QuestScript for Q00761AssistingTheGoldenRamArmy {
    fn id(&self) -> i32 {
        761
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00761_AssistingTheGoldenRamArmy"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIERCE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIERCE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[SHELL, TALON]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
        }
        Some(
            if ctx.is_created() {
                "31553-01.htm"
            } else if ctx.is_cond(1) {
                "31553-05.html"
            } else {
                "31553-06.html"
            }
            .to_string(),
        )
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        mercenary_daily::gather(ctx, SHELL, TALON);
    }
}
