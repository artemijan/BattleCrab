//! Return of the Alligator Hunter (10460) — port of
//! `dist/game/data/scripts/quests/Q10460_ReturnOfTheAlligatorHunter/`:
//! Enron wants thirty Alligator Leathers, twenty blue and ten bejeweled.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, StoryReward},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10460_ReturnOfTheAlligatorHunter";

const ENRON: i32 = 33860;
const MONSTERS: [i32; 6] = [
    20135, // Alligator
    20804, // Crokian Lad
    20805, // Dailaon Lad
    20806, // Crokian Lad Warrior
    20807, // Farhite Lad
    20808, // Nos Lad
];
// Items
const LEATHER: i32 = 36710; // Alligator Leather
const BLUE_LEATHER: i32 = 36711; // Blue Alligator Leather
const BEJEWELED_LEATHER: i32 = 36712; // Bejeweled Alligator Leather

const MIN_LEVEL: i32 = 40;
const MAX_LEVEL: i32 = 46;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33860-09.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33860-08.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33860-02.htm", Show),
    ("33860-03.htm", Show),
    ("33860-04.htm", Accept),
    (
        "33860-07.html",
        Do(2, &[Finish, StoryReward, ExpSp(4_150_144, 670)]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33860-01.htm"),
    (ANY, At(1), "33860-05.html"),
    (ANY, At(2), "33860-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10460ReturnOfTheAlligatorHunter;

impl QuestScript for Q10460ReturnOfTheAlligatorHunter {
    fn id(&self) -> i32 {
        10460
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10460_ReturnOfTheAlligatorHunter"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENRON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENRON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[LEATHER, BLUE_LEATHER, BEJEWELED_LEATHER]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let chance = ctx.roll(100);
        let (item, limit) = if chance < 10 {
            (BEJEWELED_LEATHER, 10)
        } else if chance < 40 {
            (BLUE_LEATHER, 20)
        } else {
            (LEATHER, 30)
        };
        ctx.give_item_randomly_range(item, 1, 2, limit, 1.0, true);
        let total = ctx.quest_items_count(BEJEWELED_LEATHER)
            + ctx.quest_items_count(BLUE_LEATHER)
            + ctx.quest_items_count(LEATHER);
        if total == 60 {
            ctx.set_cond(2, false);
        }
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
