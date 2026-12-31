//! Bloody Battle - Meeting the Commander (10846) — port of
//! `dist/game/data/scripts/quests/Q10846_BloodyBattleMeetingTheCommander/`:
//! Burnstein felled in his command post, for Devianne, once, from 101 for
//! those the Royal Guards trust. F176 on the start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;

const HURAK: i32 = 34064;
const DEVIANNE: i32 = 34323;
const BURNSTEIN: i32 = 26136;
const RUNE_STONE: i32 = 39738;
const SCROLL_OF_ESCAPE_BLACKBIRD_CAMPSITE: i32 = 46158;
const MIN_LEVEL: i32 = 101;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34064-00.htm"),
    (FactionLevel(Faction::KingdomRoyalGuards, 4), "34064-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34064-02.htm", Show),
    ("34064-03.htm", Show),
    ("34064-04.htm", Show),
    ("34323-02.html", Show),
    ("34064-05.htm", Accept),
    (
        "34323-03.html",
        Do(
            2,
            &[
                Give(RUNE_STONE, 1),
                Give(SCROLL_OF_ESCAPE_BLACKBIRD_CAMPSITE, 1),
                ExpSp(7_262_301_690, 17_429_400),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (HURAK, Created, "34064-01.htm"),
    (HURAK, At(1), "34064-06.html"),
    (DEVIANNE, At(2), "34323-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10846BloodyBattleMeetingTheCommander;

impl QuestScript for Q10846BloodyBattleMeetingTheCommander {
    fn id(&self) -> i32 {
        10846
    }

    fn name(&self) -> &'static str {
        "Q10846_BloodyBattleMeetingTheCommander"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10846_BloodyBattleMeetingTheCommander"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HURAK, DEVIANNE]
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
        kills::advance_party(ctx);
    }
}
