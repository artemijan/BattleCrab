//! Dimensional Merchant (`ai/others/DimensionalMerchant`): hands out the
//! premium-item mailbox and trades minion coupons for summon necklaces,
//! summoning the new minion at once when no pet is out.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct DimensionalMerchant;

const MERCHANT: i32 = 32478;
const MINION_COUPON: i32 = 13273;
const MINION_COUPON_EV: i32 = 13383;
const SUP_MINION_COUPON: i32 = 14065;
const SUP_MINION_COUPON_EV: i32 = 14074;
const ENH_MINION_COUPON: i32 = 20914;
const ENH_MINION_COUPON_EV: i32 = 22240;

/// Java `MINION_EXCHANGE`: event → necklace, with the coupon pair it costs.
fn minion(event: &str) -> Option<(i32, i32, i32)> {
    let normal = (MINION_COUPON, MINION_COUPON_EV);
    let superior = (SUP_MINION_COUPON, SUP_MINION_COUPON_EV);
    let enhanced = (ENH_MINION_COUPON, ENH_MINION_COUPON_EV);
    let (id, (coupon, event_coupon)) = match event {
        "whiteWeasel" => (13017, normal),
        "fairyPrincess" => (13018, normal),
        "wildBeast" => (13019, normal),
        "foxShaman" => (13020, normal),
        "toyKnight" => (14061, superior),
        "spiritShaman" => (14062, superior),
        "turtleAscetic" => (14064, superior),
        "desheloph" => (20915, enhanced),
        "hyum" => (20916, enhanced),
        "lekang" => (20917, enhanced),
        "lilias" => (20918, enhanced),
        "lapham" => (20919, enhanced),
        "mafum" => (20920, enhanced),
        _ => return None,
    };
    Some((id, coupon, event_coupon))
}

impl QuestScript for DimensionalMerchant {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DimensionalMerchant"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/DimensionalMerchant"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MERCHANT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MERCHANT]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MERCHANT]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32478.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "32478.html"
            || event
                .strip_prefix("32478-")
                .and_then(|r| r.strip_suffix(".html"))
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| (1..=23).contains(&n) && event.len() == "32478-01.html".len())
        {
            return Some(event.to_string());
        }
        if event == "getDimensonalItem" {
            crate::game_loop::items::premium_items::show_list(ctx.world, ctx.client_id, ctx.player);
            return None;
        }
        let (minion_id, coupon, event_coupon) = minion(event)?;
        Some(give_minion(ctx, minion_id, coupon, event_coupon))
    }
}

/// Java `giveMinion`.
fn give_minion(ctx: &mut QuestCtx, minion_id: i32, coupon: i32, event_coupon: i32) -> String {
    if ctx.quest_items_count(coupon) == 0 && ctx.quest_items_count(event_coupon) == 0 {
        return "32478-07.html".to_string();
    }
    let take = if ctx.quest_items_count(event_coupon) > 0 {
        event_coupon
    } else {
        coupon
    };
    ctx.take_items(take, 1);
    ctx.give_items(minion_id, 1);
    let item_oid = ctx
        .world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&ctx.player)
        .and_then(|inv| inv.first_of_item(minion_id))
        .map(|i| i.object_id);
    let has_handler = ctx
        .world
        .data
        .item_data
        .get(minion_id)
        .is_some_and(|t| t.handler != crate::data::item_data::kinds::ItemHandler::None);
    if let Some(item_oid) = item_oid
        && has_handler
        && crate::game_loop::servitor::pet::pet_of(ctx.world, ctx.player).is_none()
    {
        // `handler.onItemUse(player, summonItem, true)`.
        crate::game_loop::items::etc_item::use_etc_item(
            ctx.world,
            ctx.client_id,
            ctx.player,
            item_oid,
        );
    }
    "32478-08.html".to_string()
}
