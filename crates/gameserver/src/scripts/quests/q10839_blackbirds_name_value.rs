//! Blackbirds Name Value (10839) — port of
//! `dist/game/data/scripts/quests/Q10839_BlackbirdsNameValue/`: two hundred of
//! the Embryo, for Laffian's report, once, from 101 with the Blackbird seal in
//! the bag. F176 on the start button. F237: the last button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const LAFFIAN: i32 = 34065;
const MONSTERS: [i32; 4] = [23512, 23509, 23507, 23508];
const BLACKBIRD_REPORT_LAFFIAN: i32 = 46136;
const BLACKBIRD_SEAL: i32 = 46132;
const MIN_LEVEL: i32 = 101;
pub(in crate::scripts) const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_THE_EMBRYO_2: i32 = 583911;

const NEEDED: i32 = 200;
/// `onKill` here and in Time to Recover (10840): one more embryo at cond 1,
/// and the step at `needed`.
pub(in crate::scripts) fn count_embryo_kill(ctx: &mut QuestCtx, needed: i32) {
    if !ctx.has_qs() {
        return;
    }
    if !ctx.is_cond(1) {
        return;
    }
    kills::count_kill(ctx, KILL_COUNT_VAR, needed, 2);
}

pub struct Q10839BlackbirdsNameValue;

impl QuestScript for Q10839BlackbirdsNameValue {
    fn id(&self) -> i32 {
        10839
    }

    fn name(&self) -> &'static str {
        "Q10839_BlackbirdsNameValue"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10839_BlackbirdsNameValue"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LAFFIAN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LAFFIAN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("34065-00.htm".to_string())
        } else if !(ctx.quest_items_count(BLACKBIRD_SEAL) > 0) {
            Some("34065-03.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34065-02.htm" | "34065-04.htm" | "34065-05.htm" => {}
            "34065-06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34065-09.html" if ctx.is_cond(2) => {
                ctx.give_items(BLACKBIRD_REPORT_LAFFIAN, 1);
                ctx.add_exp_and_sp(12103836150, 2904900);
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
            (_, _) if ctx.is_created() => "34065-01.htm",
            (_, 1) if ctx.is_started() => "34065-07.html",
            (_, _) if ctx.is_started() => "34065-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        count_embryo_kill(ctx, NEEDED);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        // Java lists nothing before the first kill.
        let killed = ctx.get_int(KILL_COUNT_VAR);
        if !ctx.is_cond(1) || killed == 0 {
            return Vec::new();
        }
        vec![(DEFEAT_THE_EMBRYO_2, true, killed)]
    }
}
