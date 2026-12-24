//! Time To Recover (10840) — port of
//! `dist/game/data/scripts/quests/Q10840_TimeToRecover/`: two hundred and
//! fifty of the Embryo, for Sherry's report, once, from 101 with the Blackbird
//! seal in the bag. F176 on the start button. F237: the last button paid at
//! any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const SHERRY: i32 = 34066;
const MONSTERS: [i32; 6] = [23512, 23509, 23507, 23508, 23510, 23511];
const BLACKBIRD_REPORT_SHERRY: i32 = 46137;
const BLACKBIRD_SEAL: i32 = 46132;
const MIN_LEVEL: i32 = 101;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_THE_EMBRYO_3: i32 = 584011;

const NEEDED: i32 = 250;
pub struct Q10840TimeToRecover;

impl QuestScript for Q10840TimeToRecover {
    fn id(&self) -> i32 {
        10840
    }

    fn name(&self) -> &'static str {
        "Q10840_TimeToRecover"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10840_TimeToRecover"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SHERRY]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SHERRY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("34066-00.htm".to_string())
        } else if !(ctx.quest_items_count(BLACKBIRD_SEAL) > 0) {
            Some("34066-03.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34066-02.htm" | "34066-04.htm" => {}
            "34066-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34066-08.html" if ctx.is_cond(2) => {
                ctx.give_items(BLACKBIRD_REPORT_SHERRY, 1);
                ctx.add_exp_and_sp(14524603380, 34858800);
                ctx.exit_quest(false, true);
                ctx.forward_script_event("Q10836_DisappearedClanMember", "REPORT");
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34066-01.htm",
            (_, 1) if ctx.is_started() => "34066-06.html",
            (_, _) if ctx.is_started() => "34066-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= NEEDED {
            ctx.set_cond(2, true);
            return;
        }
        ctx.play_sound(quest_sounds::ITEMGET);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        // Java lists nothing before the first kill.
        let killed = ctx.get_int(KILL_COUNT_VAR);
        if !ctx.is_cond(1) || killed == 0 {
            return Vec::new();
        }
        vec![(DEFEAT_THE_EMBRYO_3, true, killed)]
    }
}
