use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    DONE_FOR_TODAY,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{FinishDaily, Give, NeedLevel},
    TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::{self, Reach};

const KURTIZ: i32 = 30870;
const DARK_RIDER: i32 = 26102;
const REWARD_BOX: i32 = 46560;
const MIN_LEVEL: i32 = 99;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30870-07.htm")];

const BUTTONS: &[Button] = &[
    ("30870-02.htm", Show),
    ("30870-03.htm", Show),
    ("30870-04.html", Accept),
    (
        "30870-06.html",
        Do(2, &[NeedLevel(MIN_LEVEL), FinishDaily, Give(REWARD_BOX, 1)]),
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "30870-01.htm"),
    (ANY, At(2), "30870-05.html"),
    (ANY, Started, "30870-04.html"),
];

pub struct Q00760BlockTheExit;

impl QuestScript for Q00760BlockTheExit {
    fn id(&self) -> i32 {
        760
    }

    fn name(&self) -> &'static str {
        "Q00760_BlockTheExit"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00760_BlockTheExit"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KURTIZ]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KURTIZ]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[DARK_RIDER]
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
        kills::advance_party_near(ctx, false, Reach::Centres);
    }
}
