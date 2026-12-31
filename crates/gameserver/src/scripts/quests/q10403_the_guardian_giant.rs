//! The Guardian Giant (10403) — port of
//! `dist/game/data/scripts/quests/Q10403_TheGuardianGiant/`: Novian's ninety
//! nucleus fragments from the Forsaken Plains plateau call up the Guardian
//! Giant Akum.
//!
//! F176: Novian's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, Levels, NotRace},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSpFrom, Finish, StoryReward},
    TalkPage,
    When::{At, Between, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10403_TheGuardianGiant";

const NOVIAN: i32 = 33866;
const AKUM: i32 = 27504;
pub(in crate::scripts) const PLATEAU_MONSTERS: [i32; 4] = [
    20650, // Kranrot
    20648, // Paliote
    20647, // Yintzu
    20649, // Hamrut
];
const KILLS: [i32; 5] = [20650, 20648, 20647, 20649, AKUM];
const FRAGMENT: i32 = 36713;

const MIN_LEVEL: i32 = 58;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;
const CEASE_YOUR_MASQUERADING: i32 = 540_352;
const WHO_IS_IT_THAT_THREATENS_US: i32 = 540_351;

/// Who may take the quest.
const START: &[StartRule] = &[
    (NotRace(ERTHEIA), "33866-08.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33866-09.htm"),
    (
        Finished(super::q10402_nowhere_to_turn::QUEST_NAME),
        "33866-09.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33866-02.htm", Show),
    ("33866-03.htm", Show),
    ("33866-04.htm", Accept),
    (
        "33866-07.html",
        Do(
            3,
            &[Finish, StoryReward, ExpSpFrom(MIN_LEVEL, 9_579_090, 1578)],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33866-01.htm"),
    (ANY, Between(1, 2), "33866-05.html"),
    (ANY, At(3), "33866-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10403TheGuardianGiant;

impl QuestScript for Q10403TheGuardianGiant {
    fn id(&self) -> i32 {
        10403
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10403_TheGuardianGiant"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILLS
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT]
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
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(2) && ctx.npc_id == AKUM {
            ctx.set_cond(3, true);
            ctx.take_items(FRAGMENT, -1);
            ctx.npc_say_of(ctx.npc, CEASE_YOUR_MASQUERADING);
        } else if ctx.is_cond(1) && ctx.give_item_randomly_without_npc(FRAGMENT, 1, 90, 1.0, true) {
            ctx.set_cond(2, true);
            if let Some(at) = ctx.npc_location(ctx.npc)
                && let Some(akum) = ctx.add_spawn(AKUM, at, false, 0, 0)
            {
                ctx.npc_say_of(akum, WHO_IS_IT_THAT_THREATENS_US);
                ctx.npc_attack_player_desire(akum, ctx.player);
            }
        }
    }
}
