//! Timing Is Everything (10447) — port of
//! `dist/game/data/scripts/quests/Q10447_TimingIsEverything/`: the key to
//! Nerva's temporary prison from the orcs of the plains, for Bruener, with the
//! party, once, from 99 after "An Impending Threat"; now and then the orcs
//! leave such a key to anyone. F176 on the start button. F237: a kill with
//! nobody on the quest ended in an error, so nobody else ever found a key.
//! Round 22: a killer out of range brings nothing; the quest key drops through
//! `giveItemRandomly` (drop rate, champion, a key already held); the stray key
//! is 3 %, not Java's 1 % (J, fixed: `getRandom(100) < 0.03` meant three in a hundred).

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Finished, MinLevel},
    Press::{AcceptOnce, Do, Show},
    StartRule,
    Step::{ExpSp, Finish},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const BRUENER: i32 = 33840;
const MOBS: [i32; 16] = [
    23314, 23315, 23316, 23317, 23318, 23319, 23320, 23321, 23322, 23323, 23324, 23325, 23326,
    23327, 23328, 23329,
];
const NARVAS_PRISON_KEY: i32 = 36665;
const MIN_LEVEL: i32 = 99;
const YOU_TOOK_DOWN_THE_NERVA_ORCS_AND_GOT_THEIR_TEMPORARY_PRISON_KEY: i32 = 1_802_328;
const YOU_HAVE_OBTAINED_NERVA_S_TEMPORARY_PRISON_KEY: i32 = 1_802_304;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33840-00.htm"),
    (Finished("Q10445_AnImpendingThreat"), "33840-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("33840-02.htm", Show),
    ("33840-03.htm", AcceptOnce(&[])),
    (
        "33840-06.html",
        Do(2, &[ExpSp(2_147_483_647, 515_396), Finish]),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "33840-01.htm"),
    (ANY, At(1), "33840-04.html"),
    (ANY, At(2), "33840-05.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10447TimingIsEverything;

impl QuestScript for Q10447TimingIsEverything {
    fn id(&self) -> i32 {
        10447
    }

    fn name(&self) -> &'static str {
        "Q10447_TimingIsEverything"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10447_TimingIsEverything"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn quest_items(&self) -> &[i32] {
        &[NARVAS_PRISON_KEY]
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
        // `checkIfInRange(ALT_PARTY_RANGE, npc, killer, true)`: a killer
        // farther off brings neither key.
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.in_range_of_npc(killer, range, true) {
            return;
        }
        // `giveItemRandomly(member, npc, KEY, 1, 1, 0.1, false)`: the quest
        // drop rate and a champion's bonus apply, and one who already holds
        // a key (from the chance below) moves on at once.
        if ctx.retarget_random_party_member(1, 3)
            && ctx.give_item_randomly(NARVAS_PRISON_KEY, 1, 1, 0.1, false)
        {
            ctx.send_screen_message_npc_string(
                YOU_TOOK_DOWN_THE_NERVA_ORCS_AND_GOT_THEIR_TEMPORARY_PRISON_KEY,
                6,
                5000,
            );
            ctx.set_cond(2, true);
            return;
        }
        ctx.retarget(killer);
        // J, fixed: Java's `getRandom(100) < 0.03` is true one time in a
        // hundred; it meant 3 % (user decision 2026-12-24).
        if ctx.roll(100) < 3 {
            ctx.send_screen_message_npc_string(
                YOU_HAVE_OBTAINED_NERVA_S_TEMPORARY_PRISON_KEY,
                6,
                5000,
            );
            ctx.give_items(NARVAS_PRISON_KEY, 1);
        }
    }
}
