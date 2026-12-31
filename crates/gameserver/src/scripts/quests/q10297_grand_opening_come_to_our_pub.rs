//! Grand Opening! Come to Our Pub! (10297) — port of
//! `dist/game/data/scripts/quests/Q10297_GrandOpeningComeToOurPub/`: a walk
//! through the Mystic Tavern, from Settlen to each of its people, once, from
//! 99. F176 on the start button.

use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Finish, Give, SetCond},
    TalkPage,
    When::{At, Completed, Created},
};

const SETTLEN: i32 = 34180;
const LOLLIA: i32 = 34182;
const HANNA: i32 = 34183;
const MEI: i32 = 34186;
const BRODIEN: i32 = 34184;
const LUPIA: i32 = 34185;
const LAILLY: i32 = 34181;
const SCROLL_OF_ESCAPE_MYSTIC_TAVERN: i32 = 46564;
const MIN_LEVEL: i32 = 99;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34180-05.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34180-02.htm", Show),
    ("34182-02.html", Show),
    ("34182-03.html", Show),
    ("34183-02.html", Show),
    ("34183-03.html", Show),
    ("34184-02.html", Show),
    ("34184-03.html", Show),
    ("34185-02.html", Show),
    ("34185-03.html", Show),
    ("34186-02.html", Show),
    ("34186-03.html", Show),
    ("34180-03.htm", Accept),
    ("34182-04.html", Do(1, &[SetCond(2)])),
    ("34183-04.html", Do(2, &[SetCond(3)])),
    ("34186-04.html", Do(3, &[SetCond(4)])),
    ("34184-04.html", Do(4, &[SetCond(5)])),
    ("34185-04.html", Do(5, &[SetCond(6)])),
    (
        "34181-02.html",
        Do(6, &[Give(SCROLL_OF_ESCAPE_MYSTIC_TAVERN, 5), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (SETTLEN, Created, "34180-01.htm"),
    (SETTLEN, At(1), "34180-04.html"),
    (SETTLEN, Completed, ALREADY_COMPLETED),
    (LOLLIA, At(1), "34182-01.html"),
    (LOLLIA, At(2), "34182-05.html"),
    (HANNA, At(2), "34183-01.html"),
    (HANNA, At(3), "34183-05.html"),
    (MEI, At(3), "34186-01.html"),
    (MEI, At(4), "34186-05.html"),
    (BRODIEN, At(4), "34184-01.html"),
    (BRODIEN, At(5), "34184-05.html"),
    (LUPIA, At(5), "34185-01.html"),
    (LUPIA, At(6), "34185-05.html"),
    (LAILLY, At(6), "34181-01.html"),
];

pub struct Q10297GrandOpeningComeToOurPub;

impl QuestScript for Q10297GrandOpeningComeToOurPub {
    fn id(&self) -> i32 {
        10297
    }

    fn name(&self) -> &'static str {
        "Q10297_GrandOpeningComeToOurPub"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10297_GrandOpeningComeToOurPub"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN, LOLLIA, HANNA, MEI, BRODIEN, LUPIA, LAILLY]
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
}
