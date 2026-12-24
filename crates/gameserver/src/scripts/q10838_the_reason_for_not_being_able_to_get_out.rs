//! The Reason For Not Being Able To Get Out (10838) — port of
//! `dist/game/data/scripts/quests/Q10838_TheReasonForNotBeingAbleToGetOut/`: a
//! hundred and fifty of the Embryo and ten naturalizers of dark Atelia, for
//! Hurak's report, once, from 101 with the Blackbird seal in the bag. F176 on
//! the start button. F237: the last button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const HURAK: i32 = 34064;
const MONSTERS: [i32; 4] = [23506, 23505, 23507, 23508];
const BLACKBIRD_REPORT_HURAK: i32 = 46135;
const BLACKBIRD_SEAL: i32 = 46132;
const DARK_ATELIA_NATURALIZER: i32 = 46133;
const MIN_LEVEL: i32 = 101;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_THE_EMBRYO: i32 = 583811;

const NEEDED: i32 = 150;
pub struct Q10838TheReasonForNotBeingAbleToGetOut;

impl QuestScript for Q10838TheReasonForNotBeingAbleToGetOut {
    fn id(&self) -> i32 {
        10838
    }

    fn name(&self) -> &'static str {
        "Q10838_TheReasonForNotBeingAbleToGetOut"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10838_TheReasonForNotBeingAbleToGetOut"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[DARK_ATELIA_NATURALIZER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("34064-00.htm".to_string())
        } else if !(ctx.quest_items_count(BLACKBIRD_SEAL) > 0) {
            Some("34064-03.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34064-02.htm" | "34064-04.htm" => {}
            "34064-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34064-08.html" if ctx.is_cond(2) => {
                ctx.give_items(BLACKBIRD_REPORT_HURAK, 1);
                ctx.add_exp_and_sp(9683068920, 23239200);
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
            (_, _) if ctx.is_created() => "34064-01.htm",
            (_, 1) if ctx.is_started() => "34064-06.html",
            (_, _) if ctx.is_started() => "34064-07.html",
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
        if killed >= NEEDED && ctx.quest_items_count(DARK_ATELIA_NATURALIZER) >= 10 {
            ctx.set_cond(2, true);
            return;
        }
        if ctx.quest_items_count(DARK_ATELIA_NATURALIZER) < 10 && ctx.roll(100) > 90 {
            ctx.give_items(DARK_ATELIA_NATURALIZER, 1);
        }
        ctx.play_sound(quest_sounds::ITEMGET);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        // Java lists nothing before the first kill.
        let killed = ctx.get_int(KILL_COUNT_VAR);
        if !ctx.is_cond(1) || killed == 0 {
            return Vec::new();
        }
        vec![(DEFEAT_THE_EMBRYO, true, killed)]
    }
}
