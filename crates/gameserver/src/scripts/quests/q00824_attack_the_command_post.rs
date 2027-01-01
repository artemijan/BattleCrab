use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    DONE_FOR_TODAY,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FinishDaily, Give},
    TalkPage,
    When::{At, Created, DoneToday},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::{self, Reach};

const DEVIANNE: i32 = 34089;
const ELIKIA: i32 = 34057;
const BURNSTEIN: i32 = 26136;
const ADEN_VANGUARD_SUPPLY_BOX: i32 = 46283;
const MIN_LEVEL: i32 = 100;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34089-00.htm")];

const BUTTONS: &[Button] = &[
    ("34089-02.htm", Show),
    ("34089-03.htm", Show),
    ("34089-04.htm", Accept),
    (
        "34057-07.html",
        Do(
            2,
            &[
                Give(ADEN_VANGUARD_SUPPLY_BOX, 1),
                ExpSp(3_954_960_000, 9_491_880),
                FinishDaily,
            ],
        ),
    ),
];

const TALK: &[TalkPage] = &[
    (DEVIANNE, Created, "34089-01.htm"),
    (DEVIANNE, At(1), "34089-05.html"),
    (ELIKIA, At(2), "34057-06.html"),
    (ANY, DoneToday, DONE_FOR_TODAY),
];

pub struct Q00824AttackTheCommandPost;

impl QuestScript for Q00824AttackTheCommandPost {
    fn id(&self) -> i32 {
        824
    }

    fn name(&self) -> &'static str {
        "Q00824_AttackTheCommandPost"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00824_AttackTheCommandPost"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DEVIANNE, ELIKIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[BURNSTEIN]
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
