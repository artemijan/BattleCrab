//! Is It Edible? (10452) — port of
//! `dist/game/data/scripts/quests/Q10452_IsItEdible/`: Sally wants a spore
//! of each mushroom and a vitality leaf pouch, from 81. F176: the start
//! button checks nothing; the port checks level and state. F204: the
//! reward button paid at any step, from the moment the quest began; and a
//! kill whose item was already held fell through Java's switch to the next
//! kind's, so a Fantasy Mushroom could give a Sticky Mushroom's spore. The
//! port pays at the last step only, and each kind gives its own item.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10452_IsItEdible";

const SALLY: i32 = 32743;
/// Each kind and what it gives.
const DROPS: [(i32, i32); 3] = [
    (18864, 36688), // Fantasy Mushroom: its spore
    (18865, 36689), // Sticky Mushroom: its spore
    (18868, 36690), // Vitality Plant: a leaf pouch
];
const MIN_LEVEL: i32 = 81;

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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32743-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32743-02.htm" | "32743-09.html" | "32743-10.html" | "32743-11.html" => {}
            "32743-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32743-07.html" if ctx.is_started() && ctx.is_cond(3) => {
                ctx.give_adena(299940, true);
                ctx.add_exp_and_sp(14120400, 3388);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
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
