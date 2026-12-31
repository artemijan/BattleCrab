//! Hatchling Research (10534) — port of
//! `dist/game/data/scripts/quests/Q10534_HatchlingResearch/`: Stena wants 50
//! hatchling flashes from Dragon Valley's hatchlings and leopard dragons,
//! from players of 81–84. F176: the start button checks nothing; the port
//! checks level and state.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Press::{Accept, Do, Show},
    Step::{ExpSp, Finish, NeedLevel},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

pub const QUEST_NAME: &str = "Q10534_HatchlingResearch";

const STENA: i32 = 34221;
const DRAGON_HATCHLING: i32 = 23434;
const LEOPARD_DRAGON: i32 = 23435;
const HATCHLING_FLASH: i32 = 46735;
const MIN_LEVEL: i32 = 81;
const MAX_LEVEL: i32 = 84;

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34221-01.htm"),
    (ANY, At(1), "34221-05.html"),
    (ANY, At(2), "34221-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34221-02.htm", Show),
    ("34221-03.htm", Show),
    ("34221-04.htm", Accept),
    (
        "34221-07.html",
        Do(
            2,
            &[NeedLevel(MIN_LEVEL), ExpSp(362_053_391, 19_840), Finish],
        ),
    ),
];

pub struct Q10534HatchlingResearch;

impl QuestScript for Q10534HatchlingResearch {
    fn id(&self) -> i32 {
        10534
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10534_HatchlingResearch"
    }
    fn start_npcs(&self) -> &[i32] {
        &[STENA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[STENA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DRAGON_HATCHLING, LEOPARD_DRAGON]
    }
    fn quest_items(&self) -> &[i32] {
        &[HATCHLING_FLASH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (!(MIN_LEVEL..=MAX_LEVEL).contains(&level)).then(|| "34221-08.htm".to_string())
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect(ctx, 1, (HATCHLING_FLASH, 50, 0.7), true);
    }
}
