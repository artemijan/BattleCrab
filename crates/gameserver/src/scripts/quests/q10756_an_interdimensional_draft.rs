use crate::game_loop::quests::tables::{
    Button,
    Cond::{MinLevel, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;

pub const QUEST_NAME: &str = "Q10756_AnInterdimensionalDraft";

const PIO: i32 = 33963;
const MONSTERS: [i32; 8] = [20078, 21023, 21024, 21025, 21026, 23414, 23415, 23416];
const UNWORLDLY_WIND: i32 = 39493;

const MIN_LEVEL: i32 = 20;
const DROP_RATE: f64 = 0.7;

const START: &[StartRule] = &[
    (Race(ERTHEIA), "33963-00.htm"),
    (MinLevel(MIN_LEVEL), "33963-00.htm"),
];

const BUTTONS: &[Button] = &[
    ("33963-01.htm", Show),
    ("33963-02.htm", Show),
    ("33963-03.htm", Show),
    ("33963-04.htm", Show),
    ("33963-05.htm", Accept),
    (
        "33963-08.html",
        ShowAndDo(2, &[StoryReward, ExpSp(267_479, 41), Finish]),
    ),
];

pub struct Q10756AnInterdimensionalDraft;

impl QuestScript for Q10756AnInterdimensionalDraft {
    fn id(&self) -> i32 {
        10756
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10756_AnInterdimensionalDraft"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[UNWORLDLY_WIND]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    /// The reward page shows even when its cond is not met.
    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_without_npc(ctx, 1, (UNWORLDLY_WIND, 30, DROP_RATE), true);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33963-01.htm", "33963-06.html", "33963-07.html")
    }
}
