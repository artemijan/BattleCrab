//! Triol's Movement (757) — port of
//! `dist/game/data/scripts/quests/Q00757_TriolsMovement/`: A hundred pagan
//! totems of the Pagan Temple for Radzen, and up to three hundred souls for
//! more, daily, from 97. F176 on the start button.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::MinLevel,
    Press::{Accept, DoWhen, Show},
    StartRule,
    Step::Run,
    TalkPage,
    When::{At, Created, DoneToday, Holding},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};

const RADZEN: i32 = 33803;
const MOBS: [i32; 12] = [
    22139, 22140, 22141, 22144, 22146, 22147, 22152, 22153, 22154, 22155, 23278, 23283,
];
const PAGAN_TOTEM: i32 = 36230;
const PAGAN_SOUL: i32 = 36231;
const DIVINE_BOX: i32 = 36232;
const ADENA: i32 = 57;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "no_level.html")];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "restart.htm"),
    (ANY, Created, "start.htm"),
    (ANY, At(1), "notcollected.html"),
    (ANY, At(2), "collected.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("start1.htm", Show),
    ("start2.htm", Show),
    ("continue.html", Show),
    ("endquest1.html", Show),
    ("accepted.htm", Accept),
    (
        "endquest.html",
        DoWhen(Holding(PAGAN_TOTEM, 100), &[Run(pay)]),
    ),
];

/// Once, and once more for every hundred souls up to three.
fn pay(ctx: &mut QuestCtx) {
    let share = 1 + (ctx.quest_items_count(PAGAN_SOUL) / 100).min(3);
    ctx.add_exp_and_sp(3_015_185_490 * share, 7_236_360 * share);
    ctx.give_items(DIVINE_BOX, share);
    ctx.give_items(ADENA, 745_929 * share);
    ctx.exit_quest_type(QuestType::Daily, true);
}

pub struct Q00757TriolsMovement;

impl QuestScript for Q00757TriolsMovement {
    fn id(&self) -> i32 {
        757
    }

    fn name(&self) -> &'static str {
        "Q00757_TriolsMovement"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00757_TriolsMovement"
    }

    fn start_npcs(&self) -> &[i32] {
        &[RADZEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RADZEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn quest_items(&self) -> &[i32] {
        &[PAGAN_TOTEM, PAGAN_SOUL]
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
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started() {
            return;
        }
        ctx.give_item_randomly(PAGAN_TOTEM, 1, 100, 0.5, true);
        ctx.give_item_randomly(PAGAN_SOUL, 1, 300, 0.3, true);
        if ctx.is_cond(1) && ctx.quest_items_count(PAGAN_TOTEM) >= 100 {
            ctx.set_cond(2, true);
        }
    }
}
