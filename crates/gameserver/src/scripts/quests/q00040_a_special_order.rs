//! A Special Order (40) — port of
//! `dist/game/data/scripts/quests/Q00040_ASpecialOrder/`: Helvetia's order:
//! O'Fulle's fish chest and Gesto's seed jar, then an Elcyum Crystal for a
//! Wondrous Cubic, from 85. F176 on the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Give, SetCond, Take},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const HELVETIA: i32 = 30081;
const O_FULLE: i32 = 31572;
const GESTO: i32 = 30511;
const FISH_CHEST: i32 = 12764;
const SEED_JAR: i32 = 12765;
const ELCYUM_CRYSTAL: i32 = 36514;
const WONDEROUS_CUBIC: i32 = 10632;
const MIN_LEVEL: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "30081-10.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30081-05.html", Show),
    ("30081-02.htm", Accept),
    ("31572-02.html", Do(1, &[SetCond(2), Give(FISH_CHEST, 1)])),
    ("30511-02.html", Do(2, &[SetCond(3), Give(SEED_JAR, 1)])),
    (
        "30081-06.html",
        Do(3, &[SetCond(4), Take(FISH_CHEST, -1), Take(SEED_JAR, -1)]),
    ),
];

pub struct Q00040ASpecialOrder;

impl QuestScript for Q00040ASpecialOrder {
    fn id(&self) -> i32 {
        40
    }

    fn name(&self) -> &'static str {
        "Q00040_ASpecialOrder"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00040_ASpecialOrder"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HELVETIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HELVETIA, O_FULLE, GESTO]
    }

    fn quest_items(&self) -> &[i32] {
        &[FISH_CHEST, SEED_JAR]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == HELVETIA {
            return Some(ctx.already_completed_html());
        }
        #[expect(clippy::match_same_arms, reason = "one row per step and npc")]
        let page = match (ctx.npc_id, ctx.cond()) {
            (HELVETIA, _) if ctx.is_created() => "30081-01.htm",
            (HELVETIA, 1) if ctx.is_started() => "30081-03.html",
            (O_FULLE, 1) if ctx.is_started() => "31572-01.html",
            (HELVETIA, 2) if ctx.is_started() => "30081-03.html",
            (O_FULLE, 2) if ctx.is_started() => "31572-03.html",
            (GESTO, 2) if ctx.is_started() => "30511-01.html",
            (HELVETIA, 3) if ctx.is_started() => "30081-04.html",
            (GESTO, 3) if ctx.is_started() => "30511-03.html",
            (HELVETIA, 4) if ctx.is_started() && (ctx.quest_items_count(ELCYUM_CRYSTAL) > 0) => {
                ctx.take_items(ELCYUM_CRYSTAL, 1);
                ctx.give_items(WONDEROUS_CUBIC, 1);
                ctx.exit_quest(false, true);
                "30081-08.html"
            }
            (HELVETIA, 4) if ctx.is_started() => "30081-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
