//! Banking auto-convert (`custom/BankingAutoConvert.java`): adena arriving in
//! a bag that then holds more than `BankingAutoConvertAdenaLimit` is
//! exchanged at the `Custom/Banking.ini` rate, `BankingAdenaCount` adena for
//! `BankingGoldbarCount` Gold Bars.
//!
//! Off on this dist (`BankingAutoConvert = False`).
//!
//! # Java quirks kept
//!
//! - One exchange per arrival, however far over the limit the bag is.
//! - The Gold Bars are given even when the bag can't pay the adena:
//!   `reduceAdena`'s failure is not checked.
//! - The message says "Gold Bars." for more than one bar and "Gold Bar." for
//!   one.

use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::quests::{QuestCtx, QuestScript};

/// Java's literal `3470`.
const GOLD_BAR: i32 = 3470;

pub struct BankingAutoConvert;

impl QuestScript for BankingAutoConvert {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BankingAutoConvert"
    }
    fn html_dir(&self) -> &'static str {
        "custom"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn item_add_ids(&self) -> &[i32] {
        &[ADENA_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_item_add(&self, ctx: &mut QuestCtx, item_id: i32) {
        let cfg = ctx.world.cfg.banking.clone();
        if !cfg.auto_convert || item_id != ADENA_ID {
            return;
        }
        let player = ctx.player;
        if inventory::count_of(ctx.world, player, ADENA_ID) <= cfg.auto_convert_adena_limit {
            return;
        }
        // `reduceAdena`: `destroyItemByItemId` refuses a count the stack
        // can't cover, and a count of 0 or less takes nothing.
        if cfg.adena > 0 && inventory::count_of(ctx.world, player, ADENA_ID) >= cfg.adena {
            inventory::take_items(ctx.world, ctx.client_id, player, ADENA_ID, cfg.adena);
        }
        if let Some(changes) =
            inventory::add_inventory_item_changes(ctx.world, player, GOLD_BAR, cfg.goldbars)
        {
            inventory::send_inventory_update(ctx.world, player, changes);
        }
        let text = format!(
            "Automatically converted {} Adena to {} Gold {}",
            cfg.adena,
            cfg.goldbars,
            if cfg.goldbars > 1 { "Bars." } else { "Bar." }
        );
        crate::game_loop::helpers::send_message_to_player(ctx.world, player, &text);
    }
}
