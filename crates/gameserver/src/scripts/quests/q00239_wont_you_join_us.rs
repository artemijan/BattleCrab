//! Won't You Join Us? (239) — port of
//! `dist/game/data/scripts/quests/Q00239_WontYouJoinUs/`: Athenia's errand
//! after Winds of Change (237) for a player holding the Support
//! Certificate, and not for one who sided with Helvetica (238): ten
//! Destroyed Machine Pieces from the Waste Landfill Machines, then twenty
//! Enchanted Golem Fragments. F176: the start button checked nothing; the
//! port checks what the talk does. F205: the talk took the pieces before
//! the button that moves the quest on, so a player who closed that page
//! was stuck at cond 2 for good; the port takes them at the button. Round
//! 9: the buttons are answered only at Athenia.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Finished, Holds, MinLevel, NotFinished},
    Press::{Accept, DoWhen, Show},
    StartRule,
    Step::{Adena, ExpSp, Finish, SetCond, Take},
    TalkPage, TalkSteps,
    When::{At, Completed, Created, HoldingAt},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::{self, PartyDrop};

pub const QUEST_NAME: &str = "Q00239_WontYouJoinUs";

const ATHENIA: i32 = 32643;
const WASTE_LANDFILL_MACHINE: i32 = 18805;
const SUPPRESSOR: i32 = 22656;
const EXTERMINATOR: i32 = 22657;
const DESTROYED_MACHINE_PIECE: i32 = 14869;
const ENCHANTED_GOLEM_FRAGMENT: i32 = 14870;
const PIECES_NEEDED: i64 = 10;
const FRAGMENTS_NEEDED: i64 = 20;
const CHANCE_FOR_FRAGMENT: i32 = 80;
const MIN_LEVEL: i32 = 82;

/// Who may take the quest.
const START: &[StartRule] = &[
    (
        NotFinished(super::q00238_success_failure_of_business::QUEST_NAME),
        "32643-12.html",
    ),
    (
        Finished(super::q00237_winds_of_change::QUEST_NAME),
        "32643-00.html",
    ),
    (MinLevel(MIN_LEVEL), "32643-00.html"),
    (
        Holds(super::q00237_winds_of_change::SUPPORT_CERTIFICATE, 1),
        "32643-00.html",
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "32643-01.htm"),
    (
        ANY,
        HoldingAt(1, DESTROYED_MACHINE_PIECE, 1),
        "32643-05.html",
    ),
    (ANY, At(1), "32643-04.html"),
    (
        ANY,
        HoldingAt(2, DESTROYED_MACHINE_PIECE, PIECES_NEEDED),
        "32643-06.html",
    ),
    (
        ANY,
        HoldingAt(3, ENCHANTED_GOLEM_FRAGMENT, 1),
        "32643-08.html",
    ),
    (ANY, At(3), "32643-09.html"),
    (
        ANY,
        HoldingAt(4, ENCHANTED_GOLEM_FRAGMENT, FRAGMENTS_NEEDED),
        "32643-10.html",
    ),
    (ANY, Completed, "32643-11.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[(
    "32643-10.html",
    &[
        Adena(283_346),
        Take(super::q00237_winds_of_change::SUPPORT_CERTIFICATE, 1),
        ExpSp(1_319_736, 103_553),
        Finish,
    ],
)];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32643-02.htm", Show),
    ("32643-03.html", Accept),
    (
        "32643-07.html",
        DoWhen(
            HoldingAt(2, DESTROYED_MACHINE_PIECE, PIECES_NEEDED),
            &[Take(DESTROYED_MACHINE_PIECE, -1), SetCond(3)],
        ),
    ),
];

const DROPS: &[PartyDrop] = &[
    PartyDrop {
        from: &[WASTE_LANDFILL_MACHINE],
        cond: 1,
        item: DESTROYED_MACHINE_PIECE,
        needed: PIECES_NEEDED,
        odds: None,
    },
    PartyDrop {
        from: &[SUPPRESSOR, EXTERMINATOR],
        cond: 3,
        item: ENCHANTED_GOLEM_FRAGMENT,
        needed: FRAGMENTS_NEEDED,
        odds: Some((CHANCE_FOR_FRAGMENT, 100)),
    },
];

pub struct Q00239WontYouJoinUs;

impl QuestScript for Q00239WontYouJoinUs {
    fn id(&self) -> i32 {
        239
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00239_WontYouJoinUs"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ATHENIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ATHENIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[WASTE_LANDFILL_MACHINE, SUPPRESSOR, EXTERMINATOR]
    }
    fn quest_items(&self) -> &[i32] {
        &[DESTROYED_MACHINE_PIECE, ENCHANTED_GOLEM_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        (ctx.npc_id == ATHENIA).then(|| ctx.press(BUTTONS, event))?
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
