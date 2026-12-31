//! `LaVieEnRose` — port of `ai/others/LaVieEnRose`: the Beauty Shop's
//! hostess opens the shop on its change or restore page, and the shop
//! helper calls passers-by in every five minutes.

use crate::game_loop::character::beauty_shop;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const LA_VIE_EN_ROSE: i32 = 33825;
const BEAUTY_SHOP_HELPER: i32 = 33854;

const THE_BEAUTY_SHOP_IS_OPEN: i32 = 1_600_058;
const YOU_CAN_LOOK_GOOD_TOO: i32 = 1_600_059;
const GANGNAM_STYLE: i32 = 1_600_062;

pub struct LaVieEnRose;

/// Java `canUseBeautyShop`: not in or signed up for the Olympiad, not
/// signed up for an event.
fn can_use_beauty_shop(ctx: &mut QuestCtx) -> bool {
    let oid = ctx.player;
    if ctx.world.olympiad.in_mode.contains(&oid) || ctx.world.olympiad.is_registered(oid) {
        ctx.send_sm(
            network::server_packets::sm_ids::YOU_CANNOT_USE_THE_BEAUTY_SHOP_WHILE_REGISTERED_IN_THE_OLYMPIAD,
        );
        return false;
    }
    if ctx
        .world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_some_and(data::model::Player::is_registered_on_event)
    {
        crate::game_loop::helpers::send_message(
            ctx.world,
            ctx.client_id,
            "You cannot use the Beauty Shop while registered in an event.",
        );
        return false;
    }
    true
}

impl QuestScript for LaVieEnRose {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LaVieEnRose"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/LaVieEnRose"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LA_VIE_EN_ROSE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LA_VIE_EN_ROSE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LA_VIE_EN_ROSE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[BEAUTY_SHOP_HELPER]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.add_repeating_timer("SPAM_TEXT", 5 * 60 * 1000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "SPAM_TEXT" => {
                ctx.npc_say_of(npc, THE_BEAUTY_SHOP_IS_OPEN);
                ctx.add_timer("SPAM_TEXT2", 2500, npc, 0);
            }
            "SPAM_TEXT2" => {
                ctx.npc_say_of(npc, YOU_CAN_LOOK_GOOD_TOO);
                ctx.add_timer("SPAM_TEXT3", 2500, npc, 0);
            }
            "SPAM_TEXT3" => ctx.npc_say_of(npc, GANGNAM_STYLE),
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "33825.html" | "33825-1.html" | "33825-2.html" | "33825-help.html" => {
                Some(event.to_string())
            }
            "restore_appearance" => {
                if !can_use_beauty_shop(ctx) {
                    return None;
                }
                Some(
                    if beauty_shop::has_changed_look(ctx.world, ctx.player) {
                        "33825-2.html"
                    } else {
                        "33825-norestore.html"
                    }
                    .to_string(),
                )
            }
            "beauty-change" => {
                if can_use_beauty_shop(ctx) {
                    beauty_shop::open_change(ctx.world, ctx.player);
                }
                None
            }
            "beauty-restore" => {
                if can_use_beauty_shop(ctx) {
                    beauty_shop::open_restore(ctx.world, ctx.player);
                }
                None
            }
            _ => None,
        }
    }
}
