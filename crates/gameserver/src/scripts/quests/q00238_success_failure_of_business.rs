use crate::game_loop::quests::tables::Cond::{Finished, Holds, MinLevel, NotFinished};
use crate::game_loop::quests::tables::Press::{Accept, DoWhen, Show};
use crate::game_loop::quests::tables::Step::{Adena, ExpSp, Finish, SetCond, Take};
use crate::game_loop::quests::tables::When::{At, Completed, Created, HoldingAt};
use crate::game_loop::quests::tables::{ANY, Button, StartRule, TalkPage, TalkSteps};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::{self, PartyDrop};

pub const QUEST_NAME: &str = "Q00238_SuccessFailureOfBusiness";

const HELVETICA: i32 = 32641;
const BRAZIER_OF_PURITY: i32 = 18806;
const EVIL_SPIRITS: i32 = 22658;
const GUARDIAN_SPIRITS: i32 = 22659;
const BROKEN_PIECE_OF_MAGIC_FORCE: i32 = 14867;
const GUARDIAN_SPIRIT_FRAGMENT: i32 = 14868;
pub(super) const PIECES_NEEDED: i64 = 10;
pub(super) const FRAGMENTS_NEEDED: i64 = 20;
const CHANCE_FOR_FRAGMENT: i32 = 80;
const MIN_LEVEL: i32 = 82;

const START: &[StartRule] = &[
    (
        NotFinished(super::q00239_wont_you_join_us::QUEST_NAME),
        "32641-10.html",
    ),
    (
        Finished(super::q00237_winds_of_change::QUEST_NAME),
        "32641-00.html",
    ),
    (MinLevel(MIN_LEVEL), "32641-00.html"),
    (
        Holds(super::q00237_winds_of_change::VICINITY_OF_FOS, 1),
        "32641-00.html",
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "32641-01.htm"),
    (ANY, At(1), "32641-04.html"),
    (
        ANY,
        HoldingAt(2, BROKEN_PIECE_OF_MAGIC_FORCE, PIECES_NEEDED),
        "32641-05.html",
    ),
    (ANY, At(3), "32641-07.html"),
    (
        ANY,
        HoldingAt(4, GUARDIAN_SPIRIT_FRAGMENT, FRAGMENTS_NEEDED),
        "32641-08.html",
    ),
    (ANY, Completed, "32641-09.html"),
];

const TALK_STEPS: &[TalkSteps] = &[(
    "32641-08.html",
    &[
        Adena(283_346),
        Take(super::q00237_winds_of_change::VICINITY_OF_FOS, 1),
        ExpSp(1_319_736, 103_553),
        Finish,
    ],
)];

const BUTTONS: &[Button] = &[
    ("32641-02.htm", Show),
    ("32641-03.html", Accept),
    (
        "32641-06.html",
        DoWhen(
            HoldingAt(2, BROKEN_PIECE_OF_MAGIC_FORCE, PIECES_NEEDED),
            &[Take(BROKEN_PIECE_OF_MAGIC_FORCE, -1), SetCond(3)],
        ),
    ),
];

const DROPS: &[PartyDrop] = &pieces_then_fragments(
    &[BRAZIER_OF_PURITY],
    BROKEN_PIECE_OF_MAGIC_FORCE,
    &[EVIL_SPIRITS, GUARDIAN_SPIRITS],
    GUARDIAN_SPIRIT_FRAGMENT,
);

/// The kills of this quest and of its alternative, `Q00239_WontYouJoinUs`.
pub(super) const fn pieces_then_fragments(
    piece_from: &'static [i32],
    piece: i32,
    fragment_from: &'static [i32],
    fragment: i32,
) -> [PartyDrop; 2] {
    [
        PartyDrop {
            from: piece_from,
            cond: 1,
            item: piece,
            needed: PIECES_NEEDED,
            odds: None,
        },
        PartyDrop {
            from: fragment_from,
            cond: 3,
            item: fragment,
            needed: FRAGMENTS_NEEDED,
            odds: Some((CHANCE_FOR_FRAGMENT, 100)),
        },
    ]
}

pub struct Q00238SuccessFailureOfBusiness;

impl QuestScript for Q00238SuccessFailureOfBusiness {
    fn id(&self) -> i32 {
        238
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00238_SuccessFailureOfBusiness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HELVETICA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HELVETICA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BRAZIER_OF_PURITY, EVIL_SPIRITS, GUARDIAN_SPIRITS]
    }
    fn quest_items(&self) -> &[i32] {
        &[BROKEN_PIECE_OF_MAGIC_FORCE, GUARDIAN_SPIRIT_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        ctx.press_at(HELVETICA, BUTTONS, event)
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
    fn talk_steps(&self) -> &[TalkSteps] {
        TALK_STEPS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_for_one(ctx, DROPS);
    }
}
