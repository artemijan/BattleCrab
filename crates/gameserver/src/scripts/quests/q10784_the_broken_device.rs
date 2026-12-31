//! The Broken Device (10784) — port of
//! `dist/game/data/scripts/quests/Q10784_TheBrokenDevice/`, the Ertheia
//! counterpart of 10403: Novian's two hundred broken device fragments from
//! the plateau.
//!
//! F176: Novian's start button checks nothing; the port checks his offer.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, Levels, Race},
    Press::{Accept, Show, ShowAndDo},
    StartRule,
    Step::{Adena, ExpSp, Finish, Give, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::talk;
use crate::scripts::quests::q10403_the_guardian_giant::PLATEAU_MONSTERS;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10784_TheBrokenDevice";

const NOVIAN: i32 = 33866;
const BROKEN_MAGIC_DEVICE_FRAGMENT: i32 = 39723;
const SOULSHOT: i32 = 1466;
const SPIRITSHOT: i32 = 3951;
const PAULINA_EQUIPMENT_SET: i32 = 46851;
const BLESSED_SCROLL_OF_ESCAPE: i32 = 33640;

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "33866-00.html"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33866-01.htm"),
    (
        Finished(super::q10783_traces_of_an_ambush::QUEST_NAME),
        "33866-01.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33866-03.htm", Show),
    ("33866-04.htm", Show),
    ("33866-05.htm", Accept),
    (
        "33866-08.html",
        ShowAndDo(
            2,
            &[
                StoryReward,
                Adena(990_000),
                Give(SOULSHOT, 6000),
                Give(SPIRITSHOT, 6000),
                Give(BLESSED_SCROLL_OF_ESCAPE, 3),
                Give(PAULINA_EQUIPMENT_SET, 1),
                ExpSp(14_369_328, 1578),
                Finish,
            ],
        ),
    ),
];

pub struct Q10784TheBrokenDevice;

impl QuestScript for Q10784TheBrokenDevice {
    fn id(&self) -> i32 {
        10784
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10784_TheBrokenDevice"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &PLATEAU_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BROKEN_MAGIC_DEVICE_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33866-02.htm", "33866-06.html", "33866-07.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.give_items(BROKEN_MAGIC_DEVICE_FRAGMENT, 1);
        if ctx.quest_items_count(BROKEN_MAGIC_DEVICE_FRAGMENT) >= 200 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
