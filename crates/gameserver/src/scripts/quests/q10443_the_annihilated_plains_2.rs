//! The Annihilated Plains - 2 (10443) — port of
//! `dist/game/data/scripts/quests/Q10443_TheAnnihilatedPlains2/`: a necklace
//! taken from a refugee's body to Falk, once, from 99 after part 1. F176 on
//! the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const TUSKA: i32 = 33839;
const REFUGEE_CORPSE: i32 = 33837;
const FALK: i32 = 33843;
const REFUGEES_NEACKLES: i32 = 36678;
const MIN_LEVEL: i32 = 99;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33839-00.htm"),
    (Finished("Q10442_TheAnnihilatedPlains1"), "33839-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33839-02.htm", Show),
    ("33839-03.htm", Accept),
    (
        "33843-02.htm",
        Do(
            2,
            &[
                ExpSp(308_731_500, 74_095),
                Give(30357, 50),
                Give(30358, 50),
                Give(34609, 10_000),
                Give(34616, 10_000),
                Give(37018, 1),
                Finish,
            ],
        ),
    ),
];

pub struct Q10443TheAnnihilatedPlains2;

impl QuestScript for Q10443TheAnnihilatedPlains2 {
    fn id(&self) -> i32 {
        10443
    }

    fn name(&self) -> &'static str {
        "Q10443_TheAnnihilatedPlains2"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10443_TheAnnihilatedPlains2"
    }

    fn start_npcs(&self) -> &[i32] {
        &[TUSKA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[TUSKA, REFUGEE_CORPSE, FALK]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[REFUGEE_CORPSE]
    }

    fn quest_items(&self) -> &[i32] {
        &[REFUGEES_NEACKLES]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (TUSKA, _) if ctx.is_created() => "33839-01.htm",
            (TUSKA, 1) if ctx.is_started() => "33839-04.html",
            (REFUGEE_CORPSE, 1) if ctx.is_started() => {
                ctx.give_items(REFUGEES_NEACKLES, 1);
                ctx.set_cond(2, true);
                "33837-01.html"
            }
            (FALK, 2) if ctx.is_started() => "33843-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33837.html".to_string())
    }
}
