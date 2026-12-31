//! The Call Of Valakas (906) — port of
//! `dist/game/data/scripts/quests/Q00906_TheCallOfValakas/`: The fragment of
//! the alpha lavasaurus for Klein, who makes a call to Valakas of it, daily,
//! from 85 with a floating stone. F176 on the start button.

use crate::game_loop::quests::tables::{
    ANY, Button,
    Cond::{Holds, MinLevel},
    Press::{Accept, Show},
    StartRule,
    Step::{FinishDaily, Give, ItemSound},
    TalkPage, TalkSteps,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const KLEIN: i32 = 31540;
const LAVASAURUS_ALPHA: i32 = 29029;
const LAVASAURUS_ALPHA_FRAGMENT: i32 = 21993;
const SCROLL_VALAKAS_CALL: i32 = 21895;
const VACUALITE_FLOATING_STONE: i32 = 7267;
const MIN_LEVEL: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31540-03.html"),
    (Holds(VACUALITE_FLOATING_STONE, 1), "31540-04.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[("31540-05.htm", Show), ("31540-06.html", Accept)];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "31540-02.html"),
    (ANY, Created, "31540-01.htm"),
    (ANY, At(1), "31540-07.html"),
    (ANY, Started, "31540-08.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[(
    "31540-08.html",
    &[Give(SCROLL_VALAKAS_CALL, 1), ItemSound, FinishDaily],
)];

pub struct Q00906TheCallOfValakas;

impl QuestScript for Q00906TheCallOfValakas {
    fn id(&self) -> i32 {
        906
    }

    fn name(&self) -> &'static str {
        "Q00906_TheCallOfValakas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00906_TheCallOfValakas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KLEIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[LAVASAURUS_ALPHA]
    }

    fn quest_items(&self) -> &[i32] {
        &[LAVASAURUS_ALPHA_FRAGMENT]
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
    fn talk_steps(&self) -> &[TalkSteps] {
        TALK_STEPS
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            // Java checks only that a quest state exists, so a finished or
            // already-done player takes another fragment and a cond-2 write
            // (J, fixed: the fragment comes at cond 1, the step it is for).
            if ctx.is_cond(1) {
                ctx.give_items(LAVASAURUS_ALPHA_FRAGMENT, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(2, true);
            }
        }
    }
}
