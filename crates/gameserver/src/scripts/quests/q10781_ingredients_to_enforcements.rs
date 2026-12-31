//! Ingredients to Enforcements (10781) — port of
//! `dist/game/data/scripts/quests/Q10781_IngredientsToEnforcements/`, the
//! Ertheia counterpart of 10399: Bacon's eighty wind spirit fragments.
//!
//! F176: Bacon's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, Levels, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10399_the_alphabet_of_the_giants::STAKATO_AND_LAIKEL;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10781_IngredientsToEnforcements";

const BACON: i32 = 33846;
const WIND_SPIRIT_FRAGMENT: i32 = 39721;

const MIN_LEVEL: i32 = 52;
const MAX_LEVEL: i32 = 58;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33846-00.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33846-01.htm"),
    (
        Finished(super::q10780_a_weakened_barrier::QUEST_NAME),
        "33846-01.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33846-03.htm", Show),
    ("33846-04.htm", Show),
    ("33846-05.htm", Accept),
    (
        "33846-08.html",
        ShowAndDo(2, &[StoryReward, ExpSp(19_688_585, 914), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33846-02.htm"),
    (ANY, At(1), "33846-06.html"),
    (ANY, Started, "33846-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10781IngredientsToEnforcements;

impl QuestScript for Q10781IngredientsToEnforcements {
    fn id(&self) -> i32 {
        10781
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10781_IngredientsToEnforcements"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BACON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &STAKATO_AND_LAIKEL
    }
    fn quest_items(&self) -> &[i32] {
        &[WIND_SPIRIT_FRAGMENT]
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
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        if ctx.quest_items_count(WIND_SPIRIT_FRAGMENT) < 80 {
            ctx.give_items(WIND_SPIRIT_FRAGMENT, 1);
            if ctx.quest_items_count(WIND_SPIRIT_FRAGMENT) >= 80 {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
