//! Hit and Run (10446) — port of
//! `dist/game/data/scripts/quests/Q10446_HitAndRun/`: ten Narva orc prefects
//! for Bruener, with the party, once, from 99 after "An Impending Threat".
//! F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const BRUENER: i32 = 33840;
const NARVA_ORC_PREFECT: i32 = 23322;
const ETERNAL_ENHANCEMENT_STONE: i32 = 35569;
const ELMORE_SUPPORT_BOX: i32 = 37020;
const MIN_LEVEL: i32 = 99;
const KILL_COUNT_VAR: &str = "KillCounts";

pub struct Q10446HitAndRun;

impl QuestScript for Q10446HitAndRun {
    fn id(&self) -> i32 {
        10446
    }

    fn name(&self) -> &'static str {
        "Q10446_HitAndRun"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10446_HitAndRun"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[NARVA_ORC_PREFECT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed("Q10445_AnImpendingThreat"))
            .then(|| "33840-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33840-02.htm" | "33840-03.htm" => {}
            "33840-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33840-07.html" if ctx.is_cond(2) => {
                ctx.give_items(ETERNAL_ENHANCEMENT_STONE, 1);
                ctx.give_items(ELMORE_SUPPORT_BOX, 1);
                ctx.exit_quest(false, true);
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
            (_, _) if ctx.is_created() => "33840-01.htm",
            (_, 1) if ctx.is_started() => "33840-05.html",
            (_, 2) if ctx.is_started() => "33840-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= 10 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let killed = ctx.get_int(KILL_COUNT_VAR);
        if !ctx.is_cond(1) || killed == 0 {
            return Vec::new();
        }
        vec![(NARVA_ORC_PREFECT, false, killed)]
    }
}
