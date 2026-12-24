//! The Invaded Execution Grounds (10377) — port of
//! `dist/game/data/scripts/quests/Q10377_TheInvadedExecutionGrounds/`:
//! Sylvain, Harlan and Roderik send the player to the three tombstones of the
//! Guillotine Fortress.
//!
//! F176 on the start button. F222: the buttons set the quest back at any
//! step, the tombstones showed nothing, not even their own page, and Sylvain
//! thanked an adventurer without a name.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10377_TheInvadedExecutionGrounds";

const SYLVAIN: i32 = 30070;
const HARLAN: i32 = 30074;
const RODERIK: i32 = 30631;
const ENDRIGO: i32 = 30632;
/// Guillotine's has no page of its own.
const GUILLOTINES_TOMBSTONE: i32 = 33717;
const HOUPONS_TOMBSTONE: i32 = 33718;
const CROOKS_TOMBSTONE: i32 = 33719;
const SCROLL_GUILLOTINE_FORTRESS: i32 = 35292;
const HARLANS_ORDERS: i32 = 34972;
const ENDRIGOS_REPORT: i32 = 34973;
const MIN_LEVEL: i32 = 95;
const THANK_YOU_FOR_SENDING_US_S1: i32 = 537755;

pub struct Q10377TheInvadedExecutionGrounds;

impl QuestScript for Q10377TheInvadedExecutionGrounds {
    fn id(&self) -> i32 {
        10377
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10377_TheInvadedExecutionGrounds"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SYLVAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SYLVAIN, HARLAN, RODERIK, ENDRIGO]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[GUILLOTINES_TOMBSTONE, HOUPONS_TOMBSTONE, CROOKS_TOMBSTONE]
    }
    fn quest_items(&self) -> &[i32] {
        &[HARLANS_ORDERS, ENDRIGOS_REPORT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "sylvain_q10377_02a.html"
            | "sylvain_q10377_04.htm"
            | "sylvain_q10377_05.htm"
            | "hitsran_q10377_02.html"
            | "warden_roderik_q10377_02.html" => {}
            "sylvain_q10377_06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                let name = ctx.player_name();
                crate::game_loop::npc::say::npc_say_known_param(
                    ctx.world,
                    ctx.npc,
                    THANK_YOU_FOR_SENDING_US_S1,
                    Some(&name),
                );
            }
            "hitsran_q10377_03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(HARLANS_ORDERS, 1);
            }
            "warden_roderik_q10377_03.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.take_items(HARLANS_ORDERS, -1);
                ctx.give_items(ENDRIGOS_REPORT, 1);
            }
            "warden_endrigo_q10377_02.html" if ctx.is_cond(6) => {
                ctx.give_adena(2_970_560, false);
                ctx.give_items(SCROLL_GUILLOTINE_FORTRESS, 2);
                ctx.add_exp_and_sp(756_106_110, 181_465);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let step = match ctx.npc_id {
            HOUPONS_TOMBSTONE => 3,
            CROOKS_TOMBSTONE => 4,
            _ => 5,
        };
        if ctx.is_cond(step) {
            ctx.set_cond(step + 1, true);
        }
        if ctx.npc_id != GUILLOTINES_TOMBSTONE {
            ctx.show_npc_chat_window();
        }
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (SYLVAIN, _) if ctx.is_created() => "sylvain_q10377_01.htm",
            (SYLVAIN, 1) => "sylvain_q10377_03.html",
            (HARLAN, 1) => "hitsran_q10377_01.html",
            (HARLAN, 2) => "hitsran_q10377_04.html",
            (RODERIK, 2) => "warden_roderik_q10377_01.html",
            (RODERIK, 3) => "warden_roderik_q10377_04.html",
            (ENDRIGO, 4 | 5) => "warden_endrigo_q10377_03.html",
            (ENDRIGO, 6) => {
                ctx.take_items(ENDRIGOS_REPORT, -1);
                "warden_endrigo_q10377_01.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
