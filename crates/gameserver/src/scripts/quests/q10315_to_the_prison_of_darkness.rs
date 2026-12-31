//! To the Prison of Darkness (10315) — port of
//! `dist/game/data/scripts/quests/Q10315_ToThePrisonOfDarkness/`: after 10307
//! or 10311, Slaski sends the player after the cat Opera. F217.

use crate::game_loop::quests::tables::{
    Button,
    Press::{Accept, Do, Show},
    Step::{AdenaExact, ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10307_the_corrupted_leader_his_truth::QUEST_NAME as HIS_TRUTH;
use crate::scripts::quests::q10311_peaceful_days_are_over::QUEST_NAME as PEACEFUL_DAYS;

pub const QUEST_NAME: &str = "Q10315_ToThePrisonOfDarkness";

const SLASKI: i32 = 32893;
const OPERA: i32 = 32946;
const ENCHANT_WEAPON_R: i32 = 17526;
const MIN_LEVEL: i32 = 90;

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32893-02.htm", Show),
    ("32893-03.htm", Show),
    ("32946-02.html", Show),
    ("32893-04.htm", Accept),
    (
        "32946-03.html",
        Do(
            1,
            &[
                AdenaExact(279_513),
                Give(ENCHANT_WEAPON_R, 1),
                ExpSp(4_038_093, 969),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SLASKI, Created, "32893-01.htm"),
    (SLASKI, Started, "32893-05.html"),
    (SLASKI, Completed, "Complete.html"),
    (OPERA, At(1), "32946-01.html"),
    (OPERA, Completed, "32946-00.html"),
];

pub struct Q10315ToThePrisonOfDarkness;

impl QuestScript for Q10315ToThePrisonOfDarkness {
    fn id(&self) -> i32 {
        10315
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10315_ToThePrisonOfDarkness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SLASKI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SLASKI, OPERA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let sent = ctx.other_quest_completed(HIS_TRUTH) || ctx.other_quest_completed(PEACEFUL_DAYS);
        (ctx.player_level() < MIN_LEVEL || !sent).then(|| "32893-00.htm".to_string())
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
