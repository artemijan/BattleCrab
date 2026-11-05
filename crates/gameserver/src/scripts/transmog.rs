//! Transmog (`custom/Transmog/Transmog.java`): NPC 900009 "Zumzi" puts a
//! look from the player's appearance collection
//! ([`crate::game_loop::character::transmog`]) on the item worn in a slot,
//! or takes it off, each for `Transmog.ini`'s adena cost; the looks are
//! listed on a community-board page, 16 at a time.
//!
//! The NPC answers whatever `TransmogEnabled` says; with it False (this
//! dist) the collection is never filled, so every slot shows "no known
//! items", and no stored look is read. The template ships in
//! `stats/npcs/custom/` and no spawn file places it.
//!
//! # Java quirks kept
//!
//! - Every page after the first starts one look early: the bounds are
//!   inclusive, so look 16 closes page 1 and opens page 2, and page 2's
//!   17th match fills no cell.
//! - After a set or a remove the slot's page is rebuilt by a nested event
//!   whose answer is dropped, so an empty collection shows nothing.
//! - `HAIRALL` clears the hair slot before reading it: the hair item comes
//!   off for good and the player hears "No item equipped in this slot."
//! - A set takes any look collected under the chosen slot's body part,
//!   whatever the item worn there is; a look not collected (a hand-typed
//!   bypass) re-equips the item for free and says nothing.
//! - The "not enough adena" path still rebuilds the page.
//! - An item with no icon draws `<img src="null">`.

use crate::data::item_data::{
    ADENA_ID, SLOT_BACK, SLOT_CHEST, SLOT_FEET, SLOT_FULL_ARMOR, SLOT_GLOVES, SLOT_HAIR,
    SLOT_HAIR2, SLOT_HAIRALL, SLOT_L_HAND, SLOT_LEGS, SLOT_LR_HAND, SLOT_NONE, SLOT_R_HAND,
};
use crate::game_loop::character::transmog;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::inventory::Inventory;

/// `Transmog.NPC`.
const ZUMZI: i32 = 900009;

/// Looks per board page.
const PAGE_SIZE: i64 = 16;

pub struct Transmog;

impl QuestScript for Transmog {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Transmog"
    }
    fn html_dir(&self) -> &'static str {
        "custom/Transmog"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ZUMZI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ZUMZI]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ZUMZI]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{ZUMZI}.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "menu" {
            return Some("900009-01.html".to_string());
        }
        if event.starts_with("rem") {
            let split: Vec<&str> = event.split('!').collect();
            let (slot, page) = (*split.get(1)?, *split.get(2)?);
            if let Some(body_part) = valid_slot(slot) {
                remove(ctx, body_part);
            }
            let _ = self.on_event(ctx, &format!("{slot}!{page}"));
            return None;
        }
        if event.starts_with("set") {
            let split: Vec<&str> = event.split('!').collect();
            let (slot, page) = (*split.get(1)?, *split.get(2)?);
            let transmog_id: i32 = split.get(3)?.parse().ok()?;
            if let Some(body_part) = valid_slot(slot) {
                set(ctx, body_part, transmog_id);
            }
            let _ = self.on_event(ctx, &format!("{slot}!{page}"));
            return None;
        }
        let split: Vec<&str> = event.split('!').collect();
        let slot = split[0];
        let item_ids = transmog::collection(ctx.world, ctx.player, body_part(slot));
        if item_ids.is_empty() {
            return Some("900009-02.html".to_string());
        }
        let page: i64 = match split.get(1) {
            Some(p) => p.parse().ok()?,
            None => 1,
        };
        let pages = (item_ids.len() as i64 + PAGE_SIZE - 1) / PAGE_SIZE;
        let max_item = page * PAGE_SIZE;
        let min_item = max_item - PAGE_SIZE;
        let mut content = ctx.get_htm("900009-03.html");
        let (mut total, mut counter) = (0i64, 0);
        for item_id in item_ids {
            let Some(t) = ctx.world.data.item_data.get(item_id) else {
                continue;
            };
            total += 1;
            if total < min_item || total > max_item {
                continue;
            }
            counter += 1;
            let icon = ctx
                .world
                .data
                .item_data
                .template_icon(item_id)
                .unwrap_or("null");
            content = content.replace(
                &format!("%{counter}%"),
                &format!(
                    "<center><img src=\"{icon}\" width=32 height=32><br><a action=\"bypass Script Transmog set!{slot}!{page}!{item_id}\">{}</a></center>",
                    t.name
                ),
            );
        }
        for i in 1..17 {
            content = content.replace(&format!("%{i}%"), "");
        }
        content = content
            .replace("%title%", &format!("Transmog ({page} of {pages})"))
            .replace(
                "%previous%",
                &format!(
                    "<a action=\"bypass Script Transmog {slot}!{}\">Previous</a>",
                    (page - 1).max(1)
                ),
            )
            .replace(
                "%next%",
                &format!(
                    "<a action=\"bypass Script Transmog {slot}!{}\">Next</a>",
                    pages.min(page + 1)
                ),
            )
            .replace(
                "%remove%",
                &format!(
                    "<a action=\"bypass Script Transmog rem!{slot}!{page}\">Remove Transmog</a>"
                ),
            );
        crate::game_loop::community_board::send_cb_html(ctx.world, ctx.client_id, &content);
        None
    }
}

/// `isValidSlot` and `getBodypart` together: the twelve slot names.
fn valid_slot(slot: &str) -> Option<i64> {
    Some(match slot {
        "R_HAND" => SLOT_R_HAND,
        "L_HAND" => SLOT_L_HAND,
        "GLOVES" => SLOT_GLOVES,
        "CHEST" => SLOT_CHEST,
        "LEGS" => SLOT_LEGS,
        "FEET" => SLOT_FEET,
        "BACK" => SLOT_BACK,
        "LR_HAND" => SLOT_LR_HAND,
        "FULL_ARMOR" => SLOT_FULL_ARMOR,
        "HAIRALL" => SLOT_HAIRALL,
        "HAIR2" => SLOT_HAIR2,
        "HAIR" => SLOT_HAIR,
        _ => return None,
    })
}

/// `getBodypart`: `NONE` for any other name.
fn body_part(slot: &str) -> i64 {
    valid_slot(slot).unwrap_or(SLOT_NONE)
}

/// `unEquipItemInBodySlot(bodypart)`: the item worn where the body part
/// lands. `HAIRALL` empties the hair slot first and so finds nothing; that
/// unequip is finished here.
fn worn_item(ctx: &mut QuestCtx, body_part: i64) -> Option<(i32, i32, i32)> {
    let slot = Inventory::body_part_index(body_part)?;
    let inv = ctx
        .world
        .objects
        .get_component_mut::<Inventory>(&ctx.player)?;
    let worn = inv
        .paperdoll_item(slot)
        .map(|i| (i.object_id, i.item_id, i.transmog_id));
    if body_part == SLOT_HAIRALL {
        inv.unequip_body_part(body_part);
        if let Some((object_id, ..)) = worn {
            crate::game_loop::items::finish_equip_change(
                ctx.world,
                ctx.client_id,
                ctx.player,
                &[object_id],
            );
        }
        return None;
    }
    worn
}

/// `player.reduceAdena(FEE, cost, player, true)` after the
/// `getAdena() < cost` check; `false` (and `NOT_ENOUGH_ADENA_2`) when short.
fn pay(ctx: &mut QuestCtx, cost: i64) -> bool {
    if cost <= 0 {
        return true;
    }
    if crate::game_loop::character::inventory::adena(ctx.world, ctx.player) < cost {
        ctx.send_sm(crate::network::server_packets::sm_ids::NOT_ENOUGH_ADENA_2);
        return false;
    }
    crate::game_loop::character::inventory::destroy_item_by_item_id(
        ctx.world,
        ctx.client_id,
        ctx.player,
        ADENA_ID,
        cost,
        true,
    );
    true
}

/// The `rem` branch: the look taken off the worn item, for the remove cost.
fn remove(ctx: &mut QuestCtx, body_part: i64) {
    let Some((object_id, _, stored)) = worn_item(ctx, body_part) else {
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            ctx.player,
            "No item equipped in this slot.",
        );
        return;
    };
    // `Item.getTransmogId`: the stored look counts only with the switch on.
    let transmog_id = if ctx.world.cfg.transmog.enabled {
        stored
    } else {
        0
    };
    if transmog_id > 0 {
        if !pay(ctx, ctx.world.cfg.transmog.remove_cost) {
            reequip(ctx);
            return;
        }
        set_item_transmog(ctx, object_id, 0);
        let name = ctx
            .world
            .data
            .item_data
            .get(transmog_id)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            ctx.player,
            &format!("You have removed your {name} transmog."),
        );
    }
    reequip(ctx);
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, ctx.player);
}

/// The `set` branch: a collected look put on the worn item, for the apply
/// cost.
fn set(ctx: &mut QuestCtx, body_part: i64, transmog_id: i32) {
    let Some((object_id, ..)) = worn_item(ctx, body_part) else {
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            ctx.player,
            "No item equipped in this slot.",
        );
        return;
    };
    if let Some(name) = ctx
        .world
        .data
        .item_data
        .get(transmog_id)
        .map(|t| t.name.clone())
        && transmog::collection(ctx.world, ctx.player, body_part).contains(&transmog_id)
    {
        if !pay(ctx, ctx.world.cfg.transmog.apply_cost) {
            reequip(ctx);
            return;
        }
        set_item_transmog(ctx, object_id, transmog_id);
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            ctx.player,
            &format!("You have set your item transmog to {name}."),
        );
    }
    reequip(ctx);
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, ctx.player);
}

/// `setTransmogId` / `removeTransmog`: the look on the instance, stored at
/// once.
fn set_item_transmog(ctx: &mut QuestCtx, object_id: i32, transmog_id: i32) {
    if let Some(inv) = ctx
        .world
        .objects
        .get_component_mut::<Inventory>(&ctx.player)
    {
        inv.set_transmog(object_id, transmog_id);
    }
    let _ = ctx.world.db.send(crate::db::DbCommand::SetItemTransmog {
        object_id,
        transmog_id,
    });
}

/// `getInventory().equipItem(item)` putting back what the unequip took: the
/// paperdoll never moved here, so only the client refresh is owed.
fn reequip(ctx: &mut QuestCtx) {
    crate::game_loop::items::refresh_equip_state(ctx.world, ctx.client_id, ctx.player);
}
