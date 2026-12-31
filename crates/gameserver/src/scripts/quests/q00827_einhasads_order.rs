//! Einhasads Order (827) — port of
//! `dist/game/data/scripts/quests/Q00827_EinhasadsOrder/`: Thirty pieces of
//! the revolutionaries' marks for Sir Klaus Vasper, who pays in the field,
//! daily, from 100. F176 on the start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, FinishDaily, GiveRated},
    TalkPage,
    When::{Completed, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const SIR_KLAUS_VASPER: i32 = 34096;
const SIR_KLAUS_VASPER_FINISH: i32 = 34151;
const UNIT_ELITE_SOLDIER: [i32; 32] = [
    23616, 23617, 23618, 23619, 23620, 23621, 23622, 23623, 23624, 23625, 23626, 23627, 23628,
    23629, 23630, 23631, 23632, 23633, 23634, 23635, 23636, 23637, 23638, 23639, 23640, 23641,
    23642, 23643, 23644, 23645, 23646, 23647,
];
const REVOLUTIONARIES_MARK_PIECE: i32 = 46372;
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34096-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34096-02.htm", Show),
    ("34096-03.htm", Show),
    ("34096-04.html", Accept),
    (
        "34151-02.html",
        Do(
            2,
            &[
                GiveRated(GLUDIN_HERO_REWARD, 1),
                ExpSp(2_175_228_000, 5_220_534),
                FinishDaily,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    // Java: the finished-for-today page at either NPC, the new day's
    // offer only at the start NPC.
    // Java: the field NPC asks for the report at any step; its button
    // pays at cond 2 only.
    (SIR_KLAUS_VASPER, DoneToday, "34096-06.html"),
    (SIR_KLAUS_VASPER, Created, "34096-01.htm"),
    (SIR_KLAUS_VASPER, Started, "34096-05.html"),
    (SIR_KLAUS_VASPER_FINISH, Started, "34151-01.html"),
    (SIR_KLAUS_VASPER_FINISH, Completed, "34096-06.html"),
];

pub struct Q00827EinhasadsOrder;

impl QuestScript for Q00827EinhasadsOrder {
    fn id(&self) -> i32 {
        827
    }

    fn name(&self) -> &'static str {
        "Q00827_EinhasadsOrder"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00827_EinhasadsOrder"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SIR_KLAUS_VASPER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SIR_KLAUS_VASPER, SIR_KLAUS_VASPER_FINISH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &UNIT_ELITE_SOLDIER
    }

    fn quest_items(&self) -> &[i32] {
        &[REVOLUTIONARIES_MARK_PIECE]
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
        kills::collect_each_near(ctx, 1, (REVOLUTIONARIES_MARK_PIECE, 30, 1.0));
    }
}
