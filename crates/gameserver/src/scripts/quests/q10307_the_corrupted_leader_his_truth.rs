//! The Corrupted Leader: His Truth (10307) — port of
//! `dist/game/data/scripts/quests/Q10307_TheCorruptedLeaderHisTruth/`:
//! Kimerian once more, and what he said is told to Naomi Kasheron and then to
//! Noeti Mimilead. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript, process_script_event};
use crate::scripts::quests::q10306_the_corrupted_leader::QUEST_NAME as CORRUPTED_LEADER;

pub const QUEST_NAME: &str = "Q10307_TheCorruptedLeaderHisTruth";

const NOETI_MIMILEAD: i32 = 32895;
const NAOMI_KASHERON: i32 = 32896;
/// Kimerian, and the one who lies dying.
const KIMERIAN: [i32; 2] = [25745, 25747];
const ENCHANT_ARMOR_R: i32 = 17527;
const MIN_LEVEL: i32 = 90;

pub struct Q10307TheCorruptedLeaderHisTruth;

impl QuestScript for Q10307TheCorruptedLeaderHisTruth {
    fn id(&self) -> i32 {
        10307
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10307_TheCorruptedLeaderHisTruth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON, NOETI_MIMILEAD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KIMERIAN
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(CORRUPTED_LEADER))
            .then(|| "32896-03.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32895-02.html" | "32895-03.html" => {}
            "32896-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // Java has no such event, and the button did nothing.
            "enter_instance" if ctx.is_cond(1) => {
                let (client_id, player) = (ctx.client_id, ctx.player);
                process_script_event(
                    ctx.world,
                    client_id,
                    player,
                    "KimerianCommon",
                    "enterInstance",
                );
                return None;
            }
            // The page's button leads to the page itself.
            "32896-07.html" if ctx.is_cond(2) => {
                return Some(ctx.get_htm(event).replace("32896-07.html", "32896-08.html"));
            }
            "32896-08.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "32895-04.html" if ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(11_779_522, 2_827);
                ctx.give_items(ENCHANT_ARMOR_R, 5);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (NAOMI_KASHERON, _) if ctx.is_created() => "32896-01.htm",
            (NAOMI_KASHERON, _) if ctx.is_completed() => "32896-02.html",
            (NAOMI_KASHERON, 1) => "32896-05.htm",
            (NAOMI_KASHERON, 2) => "32896-06.html",
            (NAOMI_KASHERON, 3) => "32896-08.html",
            (NOETI_MIMILEAD, 3) => "32895-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
