//! Immortal Honor (10883) — port of
//! `dist/game/data/scripts/quests/Q10883_ImmortalHonor/`: Camille and Kain van
//! Halter felled, for Admiral Keucereus' certificate, once, from 104 while
//! Lionel's fifth test is on. F176 on the start button. F237: the step was
//! never passed, so the last button did nothing; the certificate was Settlen's
//! (47837). Waits for the two fights: neither stands anywhere yet.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KEUCEREUS_ADMIRAL: i32 = 32548;
const CAMILLE: i32 = 26236;
const KAIN_VAN_HALTER: i32 = 26235;
const LIONEL_HUNTERS_LIST_PART_5: (i32, i64) = (47834, 1);
const MIN_LEVEL: i32 = 104;

/// "Keucereus' Certificate".
const CERTIFICATE: i32 = 47838;
pub struct Q10883ImmortalHonor;

impl QuestScript for Q10883ImmortalHonor {
    fn id(&self) -> i32 {
        10883
    }

    fn name(&self) -> &'static str {
        "Q10883_ImmortalHonor"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10883_ImmortalHonor"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS_ADMIRAL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS_ADMIRAL]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[CAMILLE, KAIN_VAN_HALTER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL || ctx.other_quest_cond("Q10879_ExaltedGuideToPower") == 0
        {
            Some("32548-00.htm".to_string())
        } else if !(ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_5.0) > 0) {
            Some("noItem.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32548-02.htm" | "32548-03.htm" => {}
            "32548-04.html" => {
                // Java's case: the page, and a start, while the hunter's list is held
                // (J, fixed: a re-press starts nothing again, nor clears the two kills).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                } else if ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_5.0) == 0 {
                    return None;
                }
            }
            "32548-07.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(CERTIFICATE, 1);
                ctx.add_exp_and_sp(104_491_683_840, 1_064_491_683);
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
            (_, _) if ctx.is_created() => "32548-01.htm",
            (_, 1) if ctx.is_started() => "32548-05.html",
            (_, 2) if ctx.is_started() => "32548-06.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        let killer = ctx.player;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            ctx.set_var(&ctx.npc_id.to_string(), "1".to_string());
            let done = [CAMILLE, KAIN_VAN_HALTER]
                .iter()
                .all(|boss| ctx.get_int(&boss.to_string()) > 0);
            // Each member's list once: the kill dispatch's tail already sends
            // the killer's while the step lasts. The last kill's full list
            // goes after the `cond` write's empty one, so the tracker keeps it.
            if done {
                let log = self.npc_log_list(ctx);
                ctx.set_cond(2, true);
                ctx.send_npc_log(&log);
            } else if player != killer {
                ctx.send_npc_log_list();
            }
            if !done {
                ctx.play_sound(quest_sounds::MIDDLE);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        [CAMILLE, KAIN_VAN_HALTER]
            .into_iter()
            .map(|boss| (boss, false, ctx.get_int(&boss.to_string())))
            .collect()
    }
}
