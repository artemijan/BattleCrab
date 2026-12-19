//! The Dimensional Warp - Part 4 (10804) — port of
//! `dist/game/data/scripts/quests/Q10804_TheDimensionalWarpPart4/`: a hundred
//! kills in the Dimensional Warp for Resed, for warp crystals, once, from 99
//! after part 3. F176 on the start button. F237: a kill counted once for every
//! member of the party, each time for one drawn by lot; here everybody near
//! gets it once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const RESED: i32 = 33974;
const UNWORLDLY_GOLEM: i32 = 23474;
const MIN_LEVEL: i32 = 99;
const WARP_CRYSTAL: i32 = 39597;

const MOB: i32 = 23474;
const NEEDED: i32 = 100;
const KILLED: &str = "killed_23474";
pub struct Q10804TheDimensionalWarpPart4;

impl QuestScript for Q10804TheDimensionalWarpPart4 {
    fn id(&self) -> i32 {
        10804
    }

    fn name(&self) -> &'static str {
        "Q10804_TheDimensionalWarpPart4"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10804_TheDimensionalWarpPart4"
    }

    fn start_npcs(&self) -> &[i32] {
        &[RESED]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RESED]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[UNWORLDLY_GOLEM]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("33974-00.htm".to_string())
        } else if !ctx.other_quest_completed("Q10803_TheDimensionalWarpPart3") {
            Some(ctx.no_quest_html())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33974-02.htm" | "33974-03.htm" => {}
            "33974-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33974-07.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(60425832857, 0);
                ctx.give_items(35567, 1);
                ctx.give_items(WARP_CRYSTAL, 300);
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
            (_, _) if ctx.is_created() => "33974-01.htm",
            (_, 1) if ctx.is_started() => "33974-05.html",
            (_, _) if ctx.is_started() => "33974-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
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
            let killed = ctx.get_int(KILLED) + 1;
            ctx.set_var(KILLED, killed.to_string());
            if killed >= NEEDED {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(MOB, false, ctx.get_int(KILLED))]
    }
}
