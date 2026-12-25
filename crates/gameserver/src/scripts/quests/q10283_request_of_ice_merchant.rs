//! Request of Ice Merchant (10283) — port of
//! `dist/game/data/scripts/quests/Q10283_RequestOfIceMerchant/`: after The
//! Other Side of Truth (115), from 82, Rafforty asks about the Divine Sword;
//! Kier's ice sculpture brings out Jinia, who answers and leaves. F176, and
//! F207: the sculpture stayed "busy" for three minutes after Jinia had left,
//! she vanished on the spot instead of walking off, and her and Rafforty's
//! buttons worked at any step, after the quest was done too.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10283_RequestOfIceMerchant";

const RAFFORTY: i32 = 32020;
const KIER: i32 = 32022;
const JINIA: i32 = 32760;
const JINIA_SPAWN: (i32, i32, i32, i32) = (104473, -107549, -3695, 44954);
const MOVE_TO_END: (i32, i32, i32) = (104457, -107010, -3698);
const MIN_LEVEL: i32 = 82;

/// On Kier: the Jinia he brought out.
const JINIA_VAR: &str = "jinia";
/// Jinia's script value once she has answered and is on her way.
const LEAVING: i32 = 1;

pub struct Q10283RequestOfIceMerchant;

impl QuestScript for Q10283RequestOfIceMerchant {
    fn id(&self) -> i32 {
        10283
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10283_RequestOfIceMerchant"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY, KIER, JINIA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JINIA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00115_the_other_side_of_truth::QUEST_NAME,
            ))
        .then(|| "32020-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32020-02.htm" | "32020-04.htm" | "32020-05.htm" | "32020-06.htm" | "32760-03.html" => {
            }
            "32020-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32020-07.htm" => {
                if !ctx.is_cond(1) {
                    return None;
                }
                ctx.set_cond(2, true);
            }
            "spawn" => {
                if ctx.npc_id != KIER || !ctx.is_cond(2) {
                    return None;
                }
                let out = ctx.npc_var_int(JINIA_VAR);
                if !ctx.is_oid_dead(out) && ctx.npc_script_value_of(out) != LEAVING {
                    return Some("32022-02.html".to_string());
                }
                if let Some(jinia) = ctx.add_spawn(JINIA, JINIA_SPAWN, false, 180_000, 0) {
                    ctx.set_npc_var_int(JINIA_VAR, jinia);
                }
                return None;
            }
            "32760-04.html" => {
                if ctx.npc_id != JINIA || !ctx.is_cond(2) {
                    return None;
                }
                ctx.give_adena(190_000, true);
                ctx.add_exp_and_sp(627_000, 50_300);
                ctx.exit_quest(false, true);
                let jinia = ctx.npc;
                ctx.set_npc_script_value(LEAVING);
                ctx.npc_set_running(jinia);
                ctx.npc_move_to(jinia, MOVE_TO_END);
                ctx.add_timer("leave", 5000, jinia, 0);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "leave" {
            ctx.delete_npc();
        }
    }

    /// Every Jinia of this id answers here, the ones in her guild's hideouts
    /// (instances) with the page that opens their quests.
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_instance() != 0 {
            return Some("32760-10.html".to_string());
        }
        (ctx.has_qs() && ctx.is_cond(2)).then(|| "32760-01.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.npc_id {
            RAFFORTY if ctx.is_created() => "32020-01.htm",
            RAFFORTY if ctx.is_completed() => "32020-09.htm",
            RAFFORTY if ctx.is_cond(1) => "32020-04.htm",
            RAFFORTY if ctx.is_cond(2) => "32020-08.htm",
            KIER if ctx.is_cond(2) => "32022-01.html",
            JINIA if ctx.is_cond(2) => "32760-02.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
