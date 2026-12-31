use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FinishDaily, GiveRated},
    TalkPage,
    When::{Completed, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const YUYURIA: i32 = 34100;
const YUYURIA_FINISH: i32 = 34155;
const ALTAR: i32 = 34103;
const DESTROYED_MARK_FRAGMENT: i32 = 46374;
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34100-00.htm")];

const BUTTONS: &[Button] = &[
    ("34100-02.htm", Show),
    ("34100-03.htm", Show),
    ("34100-04.html", Accept),
    (
        "34155-02.html",
        Do(
            2,
            &[
                GiveRated(GLUDIN_HERO_REWARD, 1),
                ExpSp(2_422_697_985, 5_814_450),
                FinishDaily,
            ],
        ),
    ),
];

const TALK: &[TalkPage] = &[
    // The new day's offer is at the start NPC only; the field NPC asks for the
    // report at any step, but its button pays at cond 2 only.
    (YUYURIA, DoneToday, "34100-06.html"),
    (YUYURIA, Created, "34100-01.htm"),
    (YUYURIA, Started, "34100-05.html"),
    (YUYURIA_FINISH, Started, "34155-01.html"),
    (YUYURIA_FINISH, Completed, "34100-06.html"),
];

pub struct Q00831SayhasScheme;

impl QuestScript for Q00831SayhasScheme {
    fn id(&self) -> i32 {
        831
    }

    fn name(&self) -> &'static str {
        "Q00831_SayhasScheme"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00831_SayhasScheme"
    }

    fn start_npcs(&self) -> &[i32] {
        &[YUYURIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[YUYURIA, YUYURIA_FINISH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ALTAR]
    }

    fn quest_items(&self) -> &[i32] {
        &[DESTROYED_MARK_FRAGMENT]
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
        kills::collect_each_near(ctx, 1, (DESTROYED_MARK_FRAGMENT, 10, 1.0));
    }
}
