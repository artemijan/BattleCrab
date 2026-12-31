//! The Call Of Antharas (903) — port of
//! `dist/game/data/scripts/quests/Q00903_TheCallOfAntharas/`: A leather of the
//! Behemoth dragon and a fragment of the Tarask dragon's for Theodric, who
//! makes a call to Antharas of them, daily, from 85 with a portal stone. F176
//! on the start button.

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

const THEODRIC: i32 = 30755;
const BEHEMOTH_DRAGON: i32 = 29069;
const TARASK_DRAGON: i32 = 29190;
const TARASK_DRAGONS_LEATHER_FRAGMENT: i32 = 21991;
const BEHEMOTH_DRAGON_LEATHER: i32 = 21992;
const SCROLL_ANTHARAS_CALL: i32 = 21897;
const PORTAL_STONE: i32 = 3865;
const MIN_LEVEL: i32 = 85;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "30755-03.html"),
    (Holds(PORTAL_STONE, 1), "30755-04.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[("30755-05.htm", Show), ("30755-06.html", Accept)];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "30755-02.html"),
    (ANY, Created, "30755-01.htm"),
    (ANY, At(1), "30755-07.html"),
    (ANY, Started, "30755-08.html"),
];

/// What else happens as a page of the talk is shown.
const TALK_STEPS: &[TalkSteps] = &[(
    "30755-08.html",
    &[Give(SCROLL_ANTHARAS_CALL, 1), ItemSound, FinishDaily],
)];

pub struct Q00903TheCallOfAntharas;

impl QuestScript for Q00903TheCallOfAntharas {
    fn id(&self) -> i32 {
        903
    }

    fn name(&self) -> &'static str {
        "Q00903_TheCallOfAntharas"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00903_TheCallOfAntharas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[THEODRIC]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[BEHEMOTH_DRAGON, TARASK_DRAGON]
    }

    fn quest_items(&self) -> &[i32] {
        &[TARASK_DRAGONS_LEATHER_FRAGMENT, BEHEMOTH_DRAGON_LEATHER]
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
            if !ctx.is_cond(1) {
                continue;
            }
            let leather = if ctx.npc_id == BEHEMOTH_DRAGON {
                BEHEMOTH_DRAGON_LEATHER
            } else {
                TARASK_DRAGONS_LEATHER_FRAGMENT
            };
            ctx.give_items(leather, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if (ctx.quest_items_count(BEHEMOTH_DRAGON_LEATHER) > 0)
                && (ctx.quest_items_count(TARASK_DRAGONS_LEATHER_FRAGMENT) > 0)
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
