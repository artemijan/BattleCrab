//! `ai/others/GameAssistant`: the Dimensional Merchant (32478). Its pages
//! open in the premium manager window (`ExPremiumManagerShowHtml`); its
//! buttons send the freight windows, the augment-cancel and soul crystal
//! windows, 31 multisells, the Adventurer's Marks and the Sayha cloak
//! exchanges.
//!
//! The premium window has no npc, so Java also listens to every player
//! bypass (`ON_PLAYER_BYPASS`) and runs any `Script GameAssistant <event>`
//! with no npc.
//!
//! Java quirks kept:
//! - With the merchant clicked and in range, a button runs twice: once from
//!   the bypass listener and once from the normal `Script` link
//!   (`processScriptEvent` on the last folk npc).
//! - `Take_Adventures_Mark`'s level checks are all `>= a || <= b`, so they
//!   always pass: the first press gives all five marks, and any later press
//!   stops at the first mark already held.
//! - A cloak exchange `_N` takes the `+N` cloak and the packages and gives
//!   back a fresh cloak at the same `+N`. It refuses when more than one
//!   cloak of that colour is carried.
//! - `package_withdraw` drops the freight's expired time-limited items
//!   first; nothing in the port sets an item's end time yet, so none expire.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets as sp;

const MERCHANT: i32 = 32478;

const BLACK_SAYHA_CLOAK: i32 = 91210;
const WHITE_SAYHA_CLOAK: i32 = 91211;
const RED_SAYHA_CLOAK: i32 = 91212;
const PACKAGE_CLOAK: i32 = 93303;
const SAYHA_CLOAK_COUPON: i32 = 91227;
/// Adventurer's Mark Lv. 1–5, in the order `Take_Adventures_Mark` tries them.
const ADVENTURER_MARKS: [i32; 5] = [91654, 91655, 91656, 91657, 91931];

const ATTENDANCE_REWARD_MULTISELL: i32 = 3247801;

/// The `Chat_*` events and the page each opens.
const PAGES: &[(&str, &str)] = &[
    ("back", "32478.html"),
    ("attendance_rewards", "enhancement.html"),
    ("Chat_Enhancement", "enhancement.html"),
    ("Chat_Events", "events.html"),
    ("Chat_Items", "items.html"),
    ("Chat_RemoveAug", "removeaug.html"),
    ("Chat_SoulCrystals", "soulcrystals.html"),
    ("Chat_ItemConversion", "itemconversion.html"),
    ("Chat_TransferItem", "transferitem.html"),
    ("Chat_Weapons", "weapons.html"),
    ("Chat_Armors", "armors.html"),
    ("Chat_Agathions", "agathions.html"),
    ("Chat_Soulshots", "soulshots.html"),
    ("Chat_Adventures_Mark", "adventuremark.html"),
    ("Chat_Jewels", "jewels.html"),
    ("Chat_AdenRelic", "adenrelic.html"),
    ("Chat_Guardians", "guardians.html"),
];

/// The `Ex_*` events and their multisell lists.
const MULTISELLS: &[(&str, i32)] = &[
    ("shop", ATTENDANCE_REWARD_MULTISELL),
    ("Ex_BossWeapFragShop", 3247813),
    ("Ex_LaVieEnRoseShop", 3247841),
    ("Ex_HeavyAGrade", 3247821),
    ("Ex_LightAGrade", 3247822),
    ("Ex_RobeAgrade", 3247823),
    ("Ex_WeaponAgrade", 3247824),
    ("Ex_SpecialAgrade", 3247825),
    ("Ex_HeavyBGrade", 3247826),
    ("Ex_LightBGrade", 3247827),
    ("Ex_RobeBgrade", 3247828),
    ("Ex_WeaponBgrade", 3247829),
    ("Ex_Weapon7Bgrade", 3247840),
    ("Ex_WeaponCgrade", 3247842),
    ("Ex_ArmorCgrade", 3247830),
    ("Ex_Armor4Cgrade", 3247831),
    ("Ex_AgathionSpirit", 3247835),
    ("Ex_Soulshot", 3247838),
    ("Ex_Item", 3247898),
    ("Ex_Jewels1", 3247843),
    ("Ex_Jewels2", 3247844),
    ("Ex_Dyes3", 3247845),
    ("Ex_Dyes4", 3247846),
    ("Ex_AdenRelic", 3247847),
    ("Ex_Books2", 3247848),
    ("Ex_Books3", 3247849),
    ("Ex_Books4", 3247850),
    ("Ex_Books5", 3247851),
    ("Ex_Books6", 3247852),
    ("Ex_Books7", 3247853),
    ("Ex_Guardians", 3247854),
];

/// The three `exc_<colour>_sayha_cloak` families.
const CLOAKS: &[(&str, i32)] = &[
    ("black", BLACK_SAYHA_CLOAK),
    ("white", WHITE_SAYHA_CLOAK),
    ("red", RED_SAYHA_CLOAK),
];

/// The packages `exc_<colour>_sayha_cloak_<N>` costs, by `N` (1–10).
const PACKAGE_COST: [i64; 10] = [1, 2, 3, 5, 10, 25, 81, 200, 300, 400];

const COMMAND_BYPASS: &str = "Script GameAssistant ";

fn show(ctx: &mut QuestCtx, page: &str) {
    let html = ctx.get_htm(page);
    helpers::send_to_player(
        ctx.world,
        ctx.player,
        sp::ex_premium_manager_show_html(&html),
    );
}

/// `onEvent`; Java always returns null.
fn handle_event(ctx: &mut QuestCtx, event: &str) {
    if let Some(&(_, page)) = PAGES.iter().find(|(e, _)| *e == event) {
        show(ctx, page);
        return;
    }
    if let Some(&(_, list)) = MULTISELLS.iter().find(|(e, _)| *e == event) {
        let (client_id, player) = (ctx.client_id, ctx.player);
        crate::game_loop::commerce::multisell::separate_and_send(
            ctx.world, client_id, player, None, list, false,
        );
        return;
    }
    match event {
        "package_deposit" => {
            crate::game_loop::commerce::warehouse::open_freight_send(ctx.world, ctx.client_id);
        }
        "package_withdraw" => package_withdraw(ctx),
        "Chat_Redeem" => {
            helpers::send_message(
                ctx.world,
                ctx.client_id,
                "There are no more dimensional items to be found.",
            );
        }
        "removeAug" => {
            helpers::send_to_player(ctx.world, ctx.player, sp::ex_show_variation_cancel_window());
        }
        "insertSoulCrystals" => {
            helpers::send_to_player(ctx.world, ctx.player, sp::ex_show_ensoul_window());
        }
        "extractSoulCrystals" => {
            helpers::send_to_player(
                ctx.world,
                ctx.player,
                sp::ex_show_ensoul_extraction_window(),
            );
        }
        // A TODO in Java.
        "items_conversion" => {}
        "Take_Adventures_Mark" => take_adventures_mark(ctx),
        _ => exchange_cloak(ctx, event),
    }
}

/// `package_withdraw`: the freight window, or the empty-freight message.
fn package_withdraw(ctx: &mut QuestCtx) {
    let size = ctx
        .world
        .objects
        .get_component::<crate::model::inventory::Freight>(&ctx.player)
        .map_or(0, |f| f.0.items().len());
    if size == 0 {
        helpers::send_sm_bare_to_client(
            ctx.world,
            ctx.client_id,
            sp::sm_ids::YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE,
        );
        return;
    }
    crate::game_loop::commerce::warehouse::open_freight_withdraw(ctx.world, ctx.client_id);
}

/// The "check your inventory" refusal: the items page, then the dialog.
fn refuse_mark(ctx: &mut QuestCtx) {
    show(ctx, "items.html");
    let html = ctx.get_htm("checkurinv.html");
    helpers::send_to_player(ctx.world, ctx.player, sp::npc_html_message(0, &html));
}

fn take_adventures_mark(ctx: &mut QuestCtx) {
    for mark in ADVENTURER_MARKS {
        if ctx.quest_items_count(mark) >= 1 {
            refuse_mark(ctx);
            return;
        }
        // `addItem(QUEST, mark, 1, null, false)`: no message.
        if let Some(changes) = inventory::add_inventory_item_changes(ctx.world, ctx.player, mark, 1)
        {
            inventory::send_inventory_update(ctx.world, ctx.player, changes);
        }
    }
}

/// `exc_<colour>_sayha_cloak` (a coupon for a cloak) and
/// `exc_<colour>_sayha_cloak_<N>`.
fn exchange_cloak(ctx: &mut QuestCtx, event: &str) {
    let Some(rest) = event.strip_prefix("exc_") else {
        return;
    };
    let Some((colour, tail)) = rest.split_once("_sayha_cloak") else {
        return;
    };
    let Some(&(_, cloak)) = CLOAKS.iter().find(|(c, _)| *c == colour) else {
        return;
    };
    if tail.is_empty() {
        if ctx.quest_items_count(SAYHA_CLOAK_COUPON) < 1 {
            show(ctx, "no_cloak.html");
            return;
        }
        ctx.take_items(SAYHA_CLOAK_COUPON, 1);
        ctx.give_items(cloak, 1);
        return;
    }
    let Some(level) = tail.strip_prefix('_').and_then(|n| n.parse::<i32>().ok()) else {
        return;
    };
    if !(1..=10).contains(&level) {
        return;
    }
    let cost = PACKAGE_COST[(level - 1) as usize];
    let found = ctx
        .world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&ctx.player)
        .and_then(|inv| {
            inv.items()
                .iter()
                .find(|i| i.enchant_level == level && i.item_id == cloak)
                .map(|i| i.object_id)
        });
    let Some(found) = found else {
        show(ctx, "no_cloak.html");
        return;
    };
    if ctx.quest_items_count(cloak) > 1 || ctx.quest_items_count(PACKAGE_CLOAK) < cost {
        show(ctx, "no_cloak.html");
        return;
    }
    let (client_id, player) = (ctx.client_id, ctx.player);
    inventory::destroy_item_with_message(ctx.world, client_id, player, found, 1);
    ctx.take_items(PACKAGE_CLOAK, cost);
    // `addItem(REWARD, cloak, 1, null, false)`, then `setEnchantLevel`.
    if let Some(changes) = inventory::add_inventory_item_changes(ctx.world, player, cloak, 1) {
        for change in &changes {
            let crate::model::inventory::ItemChange::Added(item) = change else {
                continue;
            };
            if let Some(inv) = ctx
                .world
                .objects
                .get_component_mut::<crate::model::inventory::Inventory>(&player)
            {
                inv.set_enchant_level(item.object_id, level);
            }
        }
        inventory::send_inventory_update(ctx.world, player, changes);
    }
    inventory::send_inventory_item_list(ctx.world, player);
}

pub struct GameAssistant;

impl QuestScript for GameAssistant {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GameAssistant"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/GameAssistant"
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
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        show(ctx, "32478.html");
        None
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        handle_event(ctx, event);
        None
    }
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        if command.starts_with(COMMAND_BYPASS) {
            handle_event(ctx, &command.replace(COMMAND_BYPASS, ""));
        }
    }
}
