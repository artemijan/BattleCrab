use crate::game_loop::quests::tables::{
    Button,
    Cond::{Category, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::Run,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::mercenary_daily::{self, MIN_LEVEL};

pub const QUEST_NAME: &str = "Q00761_AssistingTheGoldenRamArmy";

const PIERCE: i32 = 31553;
const MONSTERS: [i32; 10] = [
    21508, 21509, 21510, 21511, 21513, 21514, 21515, 21516, 21517, 21518,
];
const SHELL: i32 = 36668;
const TALON: i32 = 36669;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const CLASS_GROUP: &str = "FIGHTER_GROUP";

const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "31553-10.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "31553-11.htm"),
    (Category(CLASS_GROUP), "31553-11.htm"),
];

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
        if ctx.waits_for_reset() {
            return Some(ctx.already_completed_daily_html());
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
