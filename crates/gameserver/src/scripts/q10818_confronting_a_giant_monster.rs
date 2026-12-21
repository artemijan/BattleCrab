//! Confronting A Giant Monster (10818) — port of
//! `dist/game/data/scripts/quests/Q10818_ConfrontingAGiantMonster/`: five
//! giants felled, Istina, Octavis, Tauti, Ekimus and Trasken, for Daichir's
//! certificate, once, from 99 while Lionel's second test is on. F176 on the
//! start button. F237: the button that pays failed on a boss not yet felled,
//! and a second Trasken gave a second stone.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const DAICHIR: i32 = 30537;
const ISTINA: i32 = 29196;
const OCTAVIS: i32 = 29212;
const TAUTI: i32 = 29233;
const EKIMUS: i32 = 29251;
const TRASKEN: i32 = 29197;
const DARK_SOUL_STONE: i32 = 46055;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const EXP_AMOUNT: i32 = 542310795;
const DAICHIR_SERTIFICATE: i32 = 45628;
const MIN_LEVEL: i32 = 99;

const MAIN: &str = "Q10817_ExaltedOneWhoOvercomesTheLimit";
const COUNTED: [i32; 4] = [ISTINA, OCTAVIS, TAUTI, EKIMUS];
fn done(ctx: &QuestCtx) -> bool {
    (ctx.quest_items_count(DARK_SOUL_STONE) > 0)
        && COUNTED
            .iter()
            .all(|boss| ctx.get_int(&boss.to_string()) > 0)
}
pub struct Q10818ConfrontingAGiantMonster;

impl QuestScript for Q10818ConfrontingAGiantMonster {
    fn id(&self) -> i32 {
        10818
    }

    fn name(&self) -> &'static str {
        "Q10818_ConfrontingAGiantMonster"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10818_ConfrontingAGiantMonster"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ISTINA, OCTAVIS, TAUTI, EKIMUS, TRASKEN]
    }

    fn quest_items(&self) -> &[i32] {
        &[DARK_SOUL_STONE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30537-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("30537-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30537-04.htm" | "30537-05.htm" | "30537-06.htm" => {}
            "30537-06a.html" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30537-09.html" if ctx.is_started() && done(ctx) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [
                    OLYMPIAD_MANAGER_CERTIFICATE,
                    ISHUMA_CERTIFICATE,
                    SIR_KRISTOF_RODEMAI_CERTIFICATE,
                ]
                .iter()
                .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.take_items(DARK_SOUL_STONE, -1);
                ctx.give_items(DAICHIR_SERTIFICATE, 1);
                ctx.add_exp_and_sp(EXP_AMOUNT.into(), 0);
                ctx.exit_quest(false, true);
                if last {
                    return Some("30537-10.html".to_string());
                }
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
            (_, _) if ctx.is_created() => "30537-01.htm",
            (_, _) if ctx.is_started() && done(ctx) => "30537-08.html",
            (_, _) if ctx.is_started() => "30537-07.html",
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
            if ctx.npc_id != TRASKEN {
                ctx.set_var(&ctx.npc_id.to_string(), "1".to_string());
            } else if !(ctx.quest_items_count(DARK_SOUL_STONE) > 0) {
                ctx.give_items(DARK_SOUL_STONE, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
