//! The Way Of The Giants Pawn (830) — port of
//! `dist/game/data/scripts/quests/Q00830_TheWayOfTheGiantsPawn/`: Forty-five
//! of the revolutionaries' elite soldiers for Yeniche, daily, from 100. F176
//! on the start button.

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

const YENICHE: i32 = 34099;
const YENICHE_FINISH: i32 = 34154;
const UNIT_ELITE_SOLDIER: [i32; 32] = [
    23616, 23617, 23618, 23619, 23620, 23621, 23622, 23623, 23624, 23625, 23626, 23627, 23628,
    23629, 23630, 23631, 23632, 23633, 23634, 23635, 23636, 23637, 23638, 23639, 23640, 23641,
    23642, 23643, 23644, 23645, 23646, 23647,
];
const GLUDIN_HERO_REWARD: i32 = 46375;
const MIN_LEVEL: i32 = 100;
/// The NpcString of the counter in the quest log.
const LOG: (i32, bool) = (83011, true);

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "34099-00.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34099-02.htm", Show),
    ("34099-03.htm", Show),
    ("34099-04.html", Accept),
    (
        "34154-02.html",
        Do(
            2,
            &[
                GiveRated(GLUDIN_HERO_REWARD, 1),
                ExpSp(2422697985, 5814450),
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
    (YENICHE, DoneToday, "34099-06.html"),
    (YENICHE, Created, "34099-01.htm"),
    (YENICHE, Started, "34099-05.html"),
    (YENICHE_FINISH, Started, "34154-01.html"),
    (YENICHE_FINISH, Completed, "34099-06.html"),
];

pub struct Q00830TheWayOfTheGiantsPawn;

impl QuestScript for Q00830TheWayOfTheGiantsPawn {
    fn id(&self) -> i32 {
        830
    }

    fn name(&self) -> &'static str {
        "Q00830_TheWayOfTheGiantsPawn"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00830_TheWayOfTheGiantsPawn"
    }

    fn start_npcs(&self) -> &[i32] {
        &[YENICHE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[YENICHE, YENICHE_FINISH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &UNIT_ELITE_SOLDIER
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
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            let killed = ctx.memo_state() + 1;
            ctx.set_memo_state(killed);
            if killed >= 45 {
                ctx.set_cond(2, true);
            }
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, LOG, "memoState")
    }
}
