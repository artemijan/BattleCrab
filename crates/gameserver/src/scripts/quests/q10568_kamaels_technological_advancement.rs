//! Kamael's Technological Advancement (10568) — port of
//! `dist/game/data/scripts/quests/Q10568_KamaelsTechnologicalAdvancement/`:
//! ten of the Embryo's hunters for Histie, with the party, once, from 102 with
//! the Giant Trackers' trust and three pieces of a hunter's stone in hand.
//! F176 on the start button. F237: the pay was there for the button alone.
//! F237: it asked for faction level 7, where that faction ends at 6.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, Holds, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const HISTIE: i32 = 34243;
const MONSTERS: [i32; 2] = [23816, 23817];
const HUNTERS_STONE_FRAGMENT: i32 = 48166;
const MIN_LEVEL: i32 = 102;
const HUNTERS_STONE: i32 = 48167;
const DEFEAT_THE_HUNTER: i32 = 556_805;

/// The last level the faction has.
const TRUST: i32 = 6;
/// The name the log has always kept the count under.
const KILLED: &str = "AncientGhosts";
const NEEDED: i32 = 10;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34243-00.htm"),
    (FactionLevel(Faction::GiantTrackers, TRUST), "34243-00.htm"),
    (Holds(HUNTERS_STONE_FRAGMENT, 3), "34243-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34243-02.htm", Show),
    ("34243-03.htm", Show),
    ("34243-04.htm", Show),
    ("34243-08.html", Show),
    ("34243-05.htm", Accept),
    (
        "34243-09.html",
        Do(
            2,
            &[
                Give(HUNTERS_STONE, 1),
                ExpSp(44_442_855_900, 44_442_720),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "34243-01.htm"),
    (ANY, At(1), "34243-06.html"),
    (ANY, Started, "34243-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10568KamaelsTechnologicalAdvancement;

impl QuestScript for Q10568KamaelsTechnologicalAdvancement {
    fn id(&self) -> i32 {
        10568
    }

    fn name(&self) -> &'static str {
        "Q10568_KamaelsTechnologicalAdvancement"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10568_KamaelsTechnologicalAdvancement"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HISTIE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HISTIE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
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
        let killer = ctx.player;
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= NEEDED {
            ctx.set_cond(2, true);
        }
        // J, fixed: Java sends the killer's list, which did not move when
        // another member took the kill; the one who took it gets theirs (the
        // kill dispatch's tail sends the killer's).
        if ctx.player != killer {
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (DEFEAT_THE_HUNTER, true), KILLED)
    }
}
