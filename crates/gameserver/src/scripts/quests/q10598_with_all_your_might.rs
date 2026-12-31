//! With All Your Might (10598) — port of
//! `dist/game/data/scripts/quests/Q10598_WithAllYourMight/`: two thousand
//! tokens of Lithra's regard from the giants under the Mother Tree, for
//! Asterios, with the party near the kill, once, from 103 with the Mother Tree
//! Guardians' highest trust after "Escape to the Shadow of the Mother Tree".
//! F176 on the start button. F237: it asked for faction level 10, where that
//! faction ends at 6.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, SetCond, Take},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;

const ASTERIOS: i32 = 34411;
const NERUPA: i32 = 34412;
const MONSTERS: [i32; 16] = [
    24117, 24118, 24119, 24120, 24121, 24122, 24123, 24124, 24125, 24126, 24139, 24140, 24141,
    24142, 24127, 24128,
];
const LITHRAS_CONSIDERATION: i32 = 48366;
const ELCYUM_CRYSTAL: i32 = 36514;
const RUNE_STONE: i32 = 39738;
const MIN_LEVEL: i32 = 103;

/// The last level the faction has.
const TRUST: i32 = 6;
const NEEDED: i64 = 2000;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34411-00.htm"),
    (
        Finished("Q10597_EscapeToTheShadowOfTheMotherTree"),
        "34411-00.htm",
    ),
    (
        FactionLevel(Faction::MotherTreeGuardians, TRUST),
        "34411-00.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34411-02.htm", Show),
    ("34411-03.htm", Show),
    ("34412-02.html", Show),
    ("34412-03.html", Show),
    ("34411-07.html", Show),
    ("34411-04.htm", Accept),
    ("34412-04.html", Do(1, &[SetCond(2)])),
    (
        "34411-08.html",
        Do(
            3,
            &[
                ExpSp(543_832_495_200, 543_832_200),
                Take(LITHRAS_CONSIDERATION, -1),
                Give(ELCYUM_CRYSTAL, 3),
                Give(RUNE_STONE, 1),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ASTERIOS, Created, "34411-01.htm"),
    (ASTERIOS, At(1), "34411-04.htm"),
    (ASTERIOS, At(2), "34411-05.html"),
    (ASTERIOS, At(3), "34411-06.html"),
    (NERUPA, At(1), "34412-01.html"),
    (NERUPA, At(2), "34412-05.html"),
    (NERUPA, At(3), "34412-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10598WithAllYourMight;

impl QuestScript for Q10598WithAllYourMight {
    fn id(&self) -> i32 {
        10598
    }

    fn name(&self) -> &'static str {
        "Q10598_WithAllYourMight"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10598_WithAllYourMight"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ASTERIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ASTERIOS, NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[LITHRAS_CONSIDERATION]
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
        kills::each_near(ctx, |ctx| {
            kills::collect_one(ctx, 2, LITHRAS_CONSIDERATION, NEEDED);
        });
    }
}
