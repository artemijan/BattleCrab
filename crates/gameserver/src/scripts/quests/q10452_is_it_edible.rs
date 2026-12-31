//! Is It Edible? (10452) — port of
//! `dist/game/data/scripts/quests/Q10452_IsItEdible/`: Sally wants a spore
//! of each mushroom and a vitality leaf pouch, from 81. F176: the start
//! button checks nothing; the port checks level and state. F204: the
//! reward button paid at any step, from the moment the quest began; and a
//! kill whose item was already held fell through Java's switch to the next
//! kind's, so a Fantasy Mushroom could give a Sticky Mushroom's spore. The
//! port pays at the last step only, and each kind gives its own item.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Adena, ExpSp, Finish},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10452_IsItEdible";

const SALLY: i32 = 32743;
/// Each kind and what it gives.
const DROPS: [(i32, i32); 3] = [
    (18864, 36688), // Fantasy Mushroom: its spore
    (18865, 36689), // Sticky Mushroom: its spore
    (18868, 36690), // Vitality Plant: a leaf pouch
];
const MIN_LEVEL: i32 = 81;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32743-08.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32743-02.htm", Show),
    ("32743-09.html", Show),
    ("32743-10.html", Show),
    ("32743-11.html", Show),
    ("32743-03.htm", Accept),
    (
        "32743-07.html",
        Do(3, &[Adena(299_940), ExpSp(14_120_400, 3388), Finish]),
    ),
];

pub struct Q10452IsItEdible;

impl QuestScript for Q10452IsItEdible {
    fn id(&self) -> i32 {
        10452
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10452_IsItEdible"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SALLY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SALLY]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[18864, 18865, 18868]
    }
    fn quest_items(&self) -> &[i32] {
        &[36688, 36689, 36690]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "32743-01.htm"
        } else if ctx.is_completed() {
            "Complete.html"
        } else {
            match ctx.cond() {
                1 => "32743-04.html",
                2 => {
                    for (_, item) in DROPS {
                        ctx.take_items(item, -1);
                    }
                    ctx.set_cond(3, false);
                    "32743-05.html"
                }
                _ => "32743-06.html",
            }
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let Some(&(_, item)) = DROPS.iter().find(|(npc, _)| *npc == ctx.npc_id) else {
            return;
        };
        if ctx.quest_items_count(item) == 0 {
            ctx.give_items(item, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if DROPS.iter().all(|&(_, i)| ctx.quest_items_count(i) > 0) {
            ctx.set_cond(2, true);
        }
    }
}
