//! Crafting — Salvation's `RequestRecipe*` packets, the craft of
//! `RecipeHolder` (`checkNecessaryStats`, `checkNecessaryIngredients`,
//! `doCraft`) and the `Recipes` item handler.
//!
//! A craft finishes inside the packet that asks for it. Java raises
//! `Player.isCrafting` around that work, so no other request can ever see it
//! set, and the `isCrafting` checks are left out.
//!
//! `StoreRecipeShopList = False`, so manufacture stores are not persisted.

use crate::data::item_data::ADENA_ID;
use crate::data::recipe_data::{RecipeHolder, RecipeProduct};
use crate::game_loop::character::inventory::{self, send_disappeared};
use crate::game_loop::helpers::{
    is_alike_dead, player_name_or_empty, player_of, send_message, send_sm_to_client,
    send_sm_to_player, send_to_client, send_to_player,
};
use crate::game_loop::moderation::punishment;
use crate::game_loop::net::broadcast;
use crate::model::components;

use crate::model::inventory::Inventory;
use crate::model::stats::Stat;
use crate::network::client_packets as cp;
use crate::network::server_packets::{self as sp, SmParam, sm_ids, status_update_type};
use crate::world::World;

/// `CommonSkill.CREATE_DWARVEN` (172) / `CREATE_COMMON` (1320) — the craft
/// ability skills; the player's level in them is their `getDwarvenCraft` /
/// `getCommonCraft`.
const SKILL_CREATE_DWARVEN: i32 = 172;
const SKILL_CREATE_COMMON: i32 = 1320;
/// `PrivateStoreType.MANUFACTURE` (the CharInfo/UserInfo store byte).
const STORE_TYPE_MANUFACTURE: u8 = 5;

// --- small accessors -------------------------------------------------------

/// The player's level in the relevant create-item skill (0 if not known) — Java
/// `getDwarvenCraft` / `getCommonCraft`.
fn craft_skill_level(world: &World, oid: i32, is_dwarven: bool) -> i32 {
    let skill_id = if is_dwarven {
        SKILL_CREATE_DWARVEN
    } else {
        SKILL_CREATE_COMMON
    };
    world
        .objects
        .get_component::<components::skills::SkillBook>(&oid)
        .and_then(|b| b.0.get(&skill_id).copied())
        .unwrap_or(0)
}

fn store_type(world: &World, oid: i32) -> u8 {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.store_type)
        .unwrap_or(0)
}

fn set_store_type(world: &mut World, oid: i32, ty: u8) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&oid)
    {
        p.store_type = ty;
    }
}

// --- recipe book -----------------------------------------------------------

/// `RequestRecipeBookOpen` — the recipe window for one craft type.
pub(crate) fn request_book_open(world: &mut World, client_id: u32, is_dwarven: bool) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let refusal = if is_casting(world, oid) {
        Some(sm_ids::YOUR_RECIPE_BOOK_MAY_NOT_BE_ACCESSED_WHILE_USING_A_SKILL)
    } else if store_type(world, oid) == STORE_TYPE_MANUFACTURE {
        Some(sm_ids::YOU_MAY_NOT_ALTER_YOUR_RECIPE_BOOK_WHILE_ENGAGED_IN_MANUFACTURING)
    } else if crate::game_loop::character::requests::is_processing_transaction(world, oid) {
        Some(sm_ids::ITEM_CREATION_IS_NOT_POSSIBLE_WHILE_ENGAGED_IN_A_TRADE)
    } else {
        None
    };
    match refusal {
        Some(msg) => send_sm_to_client(world, client_id, msg, &[]),
        None => send_recipe_book(world, oid, is_dwarven),
    }
}

/// `OpenDwarfRecipeBook` / `OpenCommonRecipeBook.instant` — the craft skills
/// open the book with the effect's own two guards, not the packet's.
pub(crate) fn open_book_by_skill(world: &mut World, oid: i32, is_dwarven: bool) {
    if store_type(world, oid) == STORE_TYPE_MANUFACTURE {
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_MAY_NOT_ALTER_YOUR_RECIPE_BOOK_WHILE_ENGAGED_IN_MANUFACTURING,
            &[],
        );
    } else if crate::game_loop::character::requests::is_processing_transaction(world, oid) {
        send_sm_to_player(
            world,
            oid,
            sm_ids::ITEM_CREATION_IS_NOT_POSSIBLE_WHILE_ENGAGED_IN_A_TRADE,
            &[],
        );
    } else {
        send_recipe_book(world, oid, is_dwarven);
    }
}

/// `RecipeBookItemList` for one craft type.
fn send_recipe_book(world: &World, oid: i32, is_dwarven: bool) {
    let max_mp = world
        .objects
        .get_component::<components::stats::Vitals>(&oid)
        .map(|v| v.max_mp)
        .unwrap_or(0);
    let recipes = book_ids(world, oid, is_dwarven);
    send_to_player(
        world,
        oid,
        sp::recipe_book_item_list(is_dwarven, max_mp, &recipes),
    );
}

/// `RequestRecipeBookDestroy` — drop a recipe from whichever book holds it,
/// with its shortcuts, then resend that book.
pub(crate) fn handle_book_destroy(world: &mut World, client_id: u32, recipe_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if store_type(world, oid) == STORE_TYPE_MANUFACTURE {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_ALTER_YOUR_RECIPE_BOOK_WHILE_ENGAGED_IN_MANUFACTURING,
            &[],
        );
        return;
    }
    let Some(is_dwarven) = world.data.recipes.get(recipe_id).map(|r| r.is_dwarven()) else {
        send_sm_to_client(world, client_id, sm_ids::THE_RECIPE_IS_INCORRECT, &[]);
        return;
    };
    // `unregisterRecipeList`: out of the dwarven book, else the common one.
    if let Some(book) = world
        .objects
        .get_component_mut::<components::commerce::RecipeBook>(&oid)
    {
        if book.dwarven.contains(&recipe_id) {
            book.dwarven.retain(|&id| id != recipe_id);
        } else {
            book.common.retain(|&id| id != recipe_id);
        }
    }
    let slots: Vec<(i32, i32)> = world
        .objects
        .get_component::<components::player::Shortcuts>(&oid)
        .map(|s| {
            s.iter()
                .filter(|sc| {
                    sc.id == recipe_id && sc.kind == crate::model::shortcut::ShortcutType::Recipe
                })
                .map(|sc| (sc.slot, sc.page))
                .collect()
        })
        .unwrap_or_default();
    for (slot, page) in slots {
        crate::game_loop::client::shortcuts::delete_shortcut(world, client_id, oid, slot, page);
    }
    send_recipe_book(world, oid, is_dwarven);
}

fn book_ids(world: &World, oid: i32, is_dwarven: bool) -> Vec<i32> {
    world
        .objects
        .get_component::<components::commerce::RecipeBook>(&oid)
        .map(|b| {
            if is_dwarven {
                b.dwarven.clone()
            } else {
                b.common.clone()
            }
        })
        .unwrap_or_default()
}

// --- recipe learning (item handler `Recipes`) ------------------------------

/// Port of `handlers/items/Recipes.onItemUse`: register the recipe the
/// used item teaches (craft-ability / level / limit / duplicate gates), consume
/// the item on success.
pub(crate) fn learn_recipe(world: &mut World, client_id: u32, object_id: i32, item_object_id: i32) {
    let send = |world: &World, msg: i16, params: &[SmParam]| {
        send_to_client(world, client_id, sp::system_message_with(msg, params));
    };

    if !world.cfg.character.crafting_enabled {
        send_message(
            world,
            client_id,
            "Crafting is disabled, you cannot register this recipe.",
        );
        return;
    }

    let item_id = {
        let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
        let Some(item) = inv.by_object_id(item_object_id) else {
            return;
        };
        item.item_id
    };
    let Some(recipe) = world.data.recipes.by_recipe_item_id(item_id).cloned() else {
        send(world, sm_ids::THE_RECIPE_IS_INCORRECT, &[]);
        return;
    };

    // Already registered?
    if world
        .objects
        .get_component::<components::commerce::RecipeBook>(&object_id)
        .is_some_and(|b| b.contains(recipe.id))
    {
        send(world, sm_ids::THAT_RECIPE_IS_ALREADY_REGISTERED, &[]);
        return;
    }

    let craft_level = craft_skill_level(world, object_id, recipe.is_dwarven());
    let (limit, book_len) = {
        let book = world
            .objects
            .get_component::<components::commerce::RecipeBook>(&object_id);
        let (stat, base, len) = if recipe.is_dwarven() {
            (
                Stat::RecipeDwarven,
                world.cfg.character.dwarf_recipe_limit,
                book.map(|b| b.dwarven.len()).unwrap_or(0),
            )
        } else {
            (
                Stat::RecipeCommon,
                world.cfg.character.common_recipe_limit,
                book.map(|b| b.common.len()).unwrap_or(0),
            )
        };
        // Expand Dwarven/Common Craft (1368/1369, `EnlargeSlot`): the base
        // config limit plus whatever the learned passive raises it to.
        let limit = match world
            .objects
            .get_component::<components::stats::StatModifiers>(&object_id)
        {
            Some(mods) => crate::model::stat_finalize::finalize(mods, stat, base as f64) as i32,
            None => base,
        };
        (limit, len)
    };

    // `hasDwarvenCraft` / `hasCommonCraft`: the create-item skill (level ≥ 1).
    if craft_level < 1 {
        send(
            world,
            sm_ids::THE_RECIPE_CANNOT_BE_REGISTERED_YOU_DO_NOT_HAVE_THE_ABILITY_TO_CREATE_ITEMS,
            &[],
        );
        return;
    }
    if recipe.level > craft_level {
        send(
            world,
            sm_ids::YOUR_CREATE_ITEM_LEVEL_IS_TOO_LOW_TO_REGISTER_THIS_RECIPE,
            &[],
        );
        return;
    }
    if book_len as i32 >= limit {
        send(
            world,
            sm_ids::UP_TO_S1_RECIPES_CAN_BE_REGISTERED,
            &[SmParam::Int(limit)],
        );
        return;
    }

    // Register (memory-first; persists on the next flush).
    if let Some(book) = world
        .objects
        .get_component_mut::<components::commerce::RecipeBook>(&object_id)
    {
        if recipe.is_dwarven() {
            book.dwarven.push(recipe.id);
        } else {
            book.common.push(recipe.id);
        }
    } else {
        let mut book = components::commerce::RecipeBook::default();
        if recipe.is_dwarven() {
            book.dwarven.push(recipe.id);
        } else {
            book.common.push(recipe.id);
        }
        world.objects.add_components(&object_id, book);
    }

    // Consume the recipe item + notify.
    if let Some(destroyed) =
        inventory::remove_inventory_item_change(world, object_id, item_object_id, 1)
    {
        inventory::send_inventory_update(world, object_id, vec![destroyed]);
    }
    send(
        world,
        sm_ids::S1_HAS_BEEN_ADDED,
        &[SmParam::ItemName(item_id)],
    );
}

// --- manufacture store -----------------------------------------------------

/// `RequestRecipeShopManageList` — open the manufacture-store setup window.
/// Java always asks for the dwarven workshop; the packet falls back to the
/// common book when the seller has no Create Item.
pub(crate) fn open_manage(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let no_recipes = world
        .objects
        .get_component::<components::commerce::RecipeBook>(&oid)
        .is_none_or(|b| b.dwarven.is_empty() && b.common.is_empty());
    if no_recipes {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::NO_RECIPES_HAVE_BEEN_REGISTERED,
            &[],
        );
        return;
    }
    if !workshop_allowed(world, client_id, oid) {
        return;
    }
    if is_alike_dead(world, oid) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    // `isInStoreMode()`: whatever store was up closes, and the owner stands.
    if store_type(world, oid) != 0 {
        close_store(world, oid);
        if crate::game_loop::character::sit_stand::is_sitting(world, oid) {
            crate::game_loop::character::sit_stand::stand_up(world, oid);
        }
    }
    send_manage_list(world, client_id, oid, true);
}

/// `RequestActionUse` action 51 (`/generalmanufacture`): the common-recipe
/// workshop setup. Java checks only `isAlikeDead` and `isSellingBuffs` here,
/// closes whatever store was up, stands the player and sends
/// `RecipeShopManageList(player, false)`.
pub(crate) fn open_general_manufacture(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if is_alike_dead(world, oid) || crate::game_loop::commerce::sell_buffs::is_selling(world, oid) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if store_type(world, oid) != 0 {
        close_store(world, oid);
    }
    if crate::game_loop::character::sit_stand::is_sitting(world, oid) {
        crate::game_loop::character::sit_stand::stand_up(world, oid);
    }
    send_manage_list(world, client_id, oid, false);
}

/// `RecipeShopManageList(player, isDwarven)`: the setup window. The book is
/// the dwarven one only for `isDwarven && getCreateItemLevel() > 0`, while
/// the type field and the shop-list filter follow `isDwarven` itself.
pub(crate) fn send_manage_list(world: &mut World, client_id: u32, oid: i32, is_dwarven: bool) {
    let dwarven_book = is_dwarven && craft_skill_level(world, oid, true) > 0;
    let recipes = book_ids(world, oid, dwarven_book);
    let store = active_store_items(world, oid, is_dwarven);
    send_to_client(
        world,
        client_id,
        sp::recipe_shop_manage_list(
            oid,
            inventory::adena(world, oid) as i32,
            is_dwarven,
            &recipes,
            &store,
        ),
    );
}

/// The guards `RequestRecipeShopManageList` and `RequestRecipeShopListSet`
/// share: not casting, not fighting or duelling, not in a no-store zone.
fn workshop_allowed(world: &World, client_id: u32, oid: i32) -> bool {
    if is_casting(world, oid) {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::A_PRIVATE_STORE_MAY_NOT_BE_OPENED_WHILE_USING_A_SKILL,
            &[],
        );
        return false;
    }
    let refusal = if crate::game_loop::combat::has_attack_stance(world, oid)
        || crate::game_loop::combat::duel::is_in_duel(world, oid)
    {
        sm_ids::WHILE_YOU_ARE_ENGAGED_IN_COMBAT_YOU_CANNOT_OPERATE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    } else if crate::game_loop::commerce::private_store::in_no_store_zone(world, oid) {
        sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_WORKSHOP_HERE
    } else {
        return true;
    };
    send_sm_to_client(world, client_id, refusal, &[]);
    crate::game_loop::helpers::send_action_failed(world, client_id);
    false
}

/// `setPrivateStoreType(NONE)` + `broadcastUserInfo()`.
fn close_store(world: &mut World, oid: i32) {
    set_store_type(world, oid, 0);
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    crate::game_loop::commerce::offline_trade::on_store_type_cleared(world, oid);
}

/// `RequestRecipeShopMessageSet` — set the store title (Java `setStoreName`,
/// stored on the player across store types; here on the `ManufactureStore`).
pub(crate) fn handle_message_set(world: &mut World, client_id: u32, name: String) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    const MAX_MSG_LENGTH: usize = 29;
    if name.chars().count() > MAX_MSG_LENGTH {
        let who = player_name_or_empty(world, oid);
        punishment::illegal_action(
            world,
            oid,
            &format!("{who} tried to overflow recipe shop message"),
        );
        return;
    }
    if let Some(store) = world
        .objects
        .get_component_mut::<components::commerce::ManufactureStore>(&oid)
    {
        store.title = name;
    } else {
        world.objects.add_components(
            &oid,
            components::commerce::ManufactureStore {
                items: Vec::new(),
                title: name,
            },
        );
    }
}

/// `RequestRecipeShopListSet` — open the manufacture store with the given
/// recipe/price lines. `None` is the list Java's reader nulled (a bad count or
/// a negative price), which closes whatever store was up.
pub(crate) fn handle_list_set(
    world: &mut World,
    client_id: u32,
    lines: Option<Vec<cp::commerce::ManufactureLine>>,
) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let max_items = world.cfg.character.max_item_in_packet();
    let Some(lines) = lines.filter(|l| l.len() <= max_items.max(0) as usize) else {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::ITEMS_ARE_NOT_AVAILABLE_FOR_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
            &[],
        );
        close_store(world, oid);
        return;
    };
    if !workshop_allowed(world, client_id, oid) {
        return;
    }

    // Every line must name a recipe in the seller's book at a legal price; the
    // first bad one aborts the whole set. Java keeps the lines in a map, so a
    // repeated recipe keeps its last price.
    let mut items: Vec<(i32, i64)> = Vec::with_capacity(lines.len());
    for line in &lines {
        let Some(recipe_item_id) = world
            .data
            .recipes
            .get(line.recipe_id)
            .map(|r| r.recipe_item_id)
        else {
            send_sm_to_client(world, client_id, sm_ids::THE_RECIPE_IS_INCORRECT, &[]);
            return;
        };
        if world
            .data
            .item_data
            .get(recipe_item_id)
            .is_some_and(|t| t.is_quest_item)
        {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::QUEST_RECIPES_CAN_NOT_BE_REGISTERED,
                &[],
            );
            return;
        }
        let who = player_name_or_empty(world, oid);
        if !knows_recipe(world, oid, line.recipe_id) {
            punishment::illegal_action(
                world,
                oid,
                &format!("Warning!! {who} tried to set recipe which he does not have."),
            );
            return;
        }
        if line.cost > world.cfg.character.max_adena {
            punishment::illegal_action(
                world,
                oid,
                &format!(
                    "Warning!! {who} tried to set price of {} adena in Private Manufacture.",
                    line.cost
                ),
            );
            return;
        }
        match items.iter_mut().find(|(id, _)| *id == line.recipe_id) {
            Some(entry) => entry.1 = line.cost,
            None => items.push((line.recipe_id, line.cost)),
        }
    }

    let title = {
        if let Some(store) = world
            .objects
            .get_component_mut::<components::commerce::ManufactureStore>(&oid)
        {
            store.items = items;
            store.title.clone()
        } else {
            world.objects.add_components(
                &oid,
                components::commerce::ManufactureStore {
                    items,
                    title: String::new(),
                },
            );
            String::new()
        }
    };
    set_store_type(world, oid, STORE_TYPE_MANUFACTURE);
    // A shop owner sits behind their wares, and `standUp` refuses while the
    // store is open, so they stay put until they close it.
    crate::game_loop::character::sit_stand::sit_down(world, oid);
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    broadcast::broadcast_including_self(world, oid, &sp::recipe_shop_msg(oid, &title));
}

/// `RequestRecipeShopManageQuit` — close the manufacture store and stand up.
pub(crate) fn handle_manage_quit(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    close_store(world, oid);
    crate::game_loop::character::sit_stand::stand_up(world, oid);
}

/// A customer clicked a manufacture-store owner (`Action`): show their list.
pub(crate) fn open_sell_list(world: &mut World, client_id: u32, buyer: i32, manufacturer: i32) {
    if store_type(world, manufacturer) != STORE_TYPE_MANUFACTURE {
        return;
    }
    send_sell_list(world, client_id, buyer, manufacturer);
}

/// `RecipeShopSellList(buyer, manufacturer)`: the manufacturer's list, empty
/// when they have none.
fn send_sell_list(world: &mut World, client_id: u32, buyer: i32, manufacturer: i32) {
    let (cur_mp, max_mp) = mp_gauge(world, manufacturer);
    let store = current_store_items(world, manufacturer);
    send_to_client(
        world,
        client_id,
        sp::recipe_shop_sell_list(
            manufacturer,
            cur_mp,
            max_mp,
            inventory::adena(world, buyer),
            &store,
        ),
    );
}

/// `(curMp as int, maxMp)` — the crafter's MP gauge, as every recipe packet in
/// this file carries it.
///
/// Java reads `getCurrentMp()` / `getMaxMp()` off the *manufacturer*, who is
/// not always the packet's recipient: a customer browsing a private workshop
/// sees the shop owner's MP, because that is what limits what can be crafted.
///
/// `(0, 0)` when the object has left the world — the packet still goes out, and
/// an empty gauge is what Java's null-safe path draws.
fn mp_gauge(world: &World, oid: i32) -> (i32, i32) {
    world
        .objects
        .get_component::<components::stats::Vitals>(&oid)
        .map(|v| (v.cur_mp as i32, v.max_mp))
        .unwrap_or((0, 0))
}

// --- crafting --------------------------------------------------------------

/// `RequestRecipeItemMakeInfo` — open the self-craft window for one recipe.
pub(crate) fn handle_make_info(world: &mut World, client_id: u32, id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some((is_dwarven, max_offering)) = world
        .data
        .recipes
        .get(id)
        .map(|r| (r.is_dwarven(), r.max_offering))
    else {
        send_sm_to_client(world, client_id, sm_ids::THE_RECIPE_IS_INCORRECT, &[]);
        return;
    };
    let (cur_mp, max_mp) = mp_gauge(world, oid);
    send_to_client(
        world,
        client_id,
        sp::recipe_item_make_info(id, is_dwarven, cur_mp, max_mp, None, max_offering),
    );
}

/// `RequestRecipeItemMakeSelf` — craft one of the player's own recipes.
pub(crate) fn handle_make_self(
    world: &mut World,
    client_id: u32,
    id: i32,
    offerings: &[(i32, i64)],
) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let refuse = |world: &World, msg: i16| send_sm_to_client(world, client_id, msg, &[]);
    if !world.cfg.character.crafting_enabled {
        send_message(world, client_id, "Item creation is currently disabled.");
        return;
    }
    if is_casting(world, oid) {
        refuse(
            world,
            sm_ids::YOUR_RECIPE_BOOK_MAY_NOT_BE_ACCESSED_WHILE_USING_A_SKILL,
        );
        return;
    }
    if store_type(world, oid) == STORE_TYPE_MANUFACTURE {
        refuse(
            world,
            sm_ids::YOU_MAY_NOT_ALTER_YOUR_RECIPE_BOOK_WHILE_ENGAGED_IN_MANUFACTURING,
        );
        return;
    }
    if crate::game_loop::character::requests::is_processing_transaction(world, oid) {
        refuse(
            world,
            sm_ids::ITEM_CREATION_IS_NOT_POSSIBLE_WHILE_ENGAGED_IN_A_TRADE,
        );
        return;
    }
    if is_alike_dead(world, oid) {
        return;
    }
    // Java's `cancelActiveTrade()` comes next, but it can find no trade: an
    // open one has just returned as a transaction in progress.
    let Some(recipe) = world.data.recipes.get(id).cloned() else {
        refuse(world, sm_ids::THE_RECIPE_IS_INCORRECT);
        return;
    };
    if !knows_recipe(world, oid, recipe.id) {
        let name = player_name_or_empty(world, oid);
        punishment::illegal_action(
            world,
            oid,
            &format!("Warning!! Character {name} sent a false recipe id."),
        );
        return;
    }
    if !check_necessary_stats(world, client_id, oid, &recipe)
        || !check_necessary_ingredients(world, client_id, oid, &recipe)
    {
        return;
    }
    if !offerings_are_legit(world, oid, &recipe, offerings) {
        return;
    }
    let offering_bonus = take_offerings(world, client_id, oid, &recipe, offerings);
    let (success, critical) = roll_craft(world, oid, &recipe, offering_bonus);
    if success {
        if critical {
            refuse(world, sm_ids::CRAFTING_CRITICAL);
        }
    } else {
        refuse(world, sm_ids::YOU_FAILED_AT_MIXING_THE_ITEM);
    }
    do_craft(world, client_id, oid, oid, &recipe, success, critical);
    // Sent after the craft, so the window counts the materials left.
    let (cur_mp, max_mp) = mp_gauge(world, oid);
    send_to_client(
        world,
        client_id,
        sp::recipe_item_make_info(
            recipe.id,
            recipe.is_dwarven(),
            cur_mp,
            max_mp,
            Some(success),
            recipe.max_offering,
        ),
    );
}

/// `RequestRecipeShopMakeInfo` — one recipe of a manufacturer's shop.
pub(crate) fn handle_shop_make_info(
    world: &mut World,
    client_id: u32,
    shop_oid: i32,
    recipe_id: i32,
) {
    if player_of(world, client_id).is_none()
        || store_type(world, shop_oid) != STORE_TYPE_MANUFACTURE
    {
        return;
    }
    let Some(max_offering) = world.data.recipes.get(recipe_id).map(|r| r.max_offering) else {
        send_sm_to_client(world, client_id, sm_ids::THE_RECIPE_IS_INCORRECT, &[]);
        return;
    };
    let Some(price) = manufacture_price(world, shop_oid, recipe_id) else {
        return;
    };
    let (cur_mp, max_mp) = mp_gauge(world, shop_oid);
    send_to_client(
        world,
        client_id,
        sp::recipe_shop_item_info(
            shop_oid,
            recipe_id,
            cur_mp,
            max_mp,
            None,
            price,
            max_offering,
        ),
    );
}

/// `RequestRecipeShopMakeItem` — a customer buys a craft from a manufacturer:
/// the customer pays the price and supplies the materials, the manufacturer
/// pays the stat costs, and the product goes to the customer.
pub(crate) fn handle_shop_make_item(
    world: &mut World,
    client_id: u32,
    req: &cp::commerce::RecipeShopMakeItem,
) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    if !world.cfg.character.crafting_enabled {
        send_message(world, client_id, "Item creation is currently disabled.");
        return;
    }
    let manufacturer = req.manufacturer;
    if !world
        .objects
        .has_component::<crate::model::Player>(&manufacturer)
    {
        return;
    }
    let in_reach = crate::game_loop::helpers::instance_of(world, player)
        == crate::game_loop::helpers::instance_of(world, manufacturer)
        && crate::geo::distance::distance_2d(world, player, manufacturer)
            .is_some_and(|d| d <= 250.0);
    if !in_reach || store_type(world, manufacturer) != STORE_TYPE_MANUFACTURE {
        return;
    }
    if crate::game_loop::character::requests::is_processing_transaction(world, player)
        || crate::game_loop::character::requests::is_processing_transaction(world, manufacturer)
    {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::ITEM_CREATION_IS_NOT_POSSIBLE_WHILE_ENGAGED_IN_A_TRADE,
            &[],
        );
        return;
    }
    if is_alike_dead(world, player) || is_alike_dead(world, manufacturer) {
        return;
    }
    let Some(recipe) = world.data.recipes.get(req.recipe_id).cloned() else {
        send_sm_to_client(world, client_id, sm_ids::THE_RECIPE_IS_INCORRECT, &[]);
        return;
    };
    if !knows_recipe(world, manufacturer, recipe.id) {
        let name = player_name_or_empty(world, player);
        punishment::illegal_action(
            world,
            player,
            &format!("Warning!! Character {name} sent a false recipe id."),
        );
        return;
    }
    let Some(price) = manufacture_price(world, manufacturer, req.recipe_id) else {
        return;
    };
    // The price the customer saw must still be the shop's.
    if req.price != price {
        return;
    }
    if inventory::adena(world, player) < price {
        send_sm_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }
    if !check_necessary_stats(world, client_id, manufacturer, &recipe)
        || !check_necessary_ingredients(world, client_id, player, &recipe)
    {
        return;
    }
    if !offerings_are_legit(world, player, &recipe, &req.offerings) {
        return;
    }
    // The manufacturing price is paid first. The amount was checked above;
    // what can still refuse is adena an open adena split holds. Java's
    // failure arm leaves the manufacturer "crafting" as well.
    if price > 0 && !pay_manufacturer(world, player, manufacturer, price) {
        send_sm_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]);
        return;
    }
    let offering_bonus = take_offerings(world, client_id, player, &recipe, &req.offerings);
    let (success, critical) = roll_craft(world, player, &recipe, offering_bonus);
    // Java goes on to read the product, so a craft that came back empty (a
    // check failing, or a product group that drew nothing) ends the packet
    // there. Neither happens on this dist: the checks just passed, and every
    // group's chances reach 100.
    let Some(product) = do_craft(
        world,
        client_id,
        player,
        manufacturer,
        &recipe,
        success,
        critical,
    ) else {
        return;
    };

    let player_name = SmParam::Text(player_name_or_empty(world, player));
    let manufacturer_name = SmParam::Text(player_name_or_empty(world, manufacturer));
    let (item, cost) = (SmParam::ItemName(product.item_id), SmParam::Long(price));
    let (to_manufacturer, to_player) = if !success {
        (
            (
                sm_ids::YOU_FAILED_TO_CREATE_S2_FOR_C1_AT_THE_PRICE_OF_S3_ADENA,
                vec![player_name, item.clone(), cost.clone()],
            ),
            (
                sm_ids::C1_HAS_FAILED_TO_CREATE_S2_AT_THE_PRICE_OF_S3_ADENA,
                vec![manufacturer_name, item, cost],
            ),
        )
    } else if product.count > 1 {
        let count = SmParam::Int(product.count as i32);
        (
            (
                sm_ids::S3_S2_S_HAVE_BEEN_CREATED_FOR_C1_AT_THE_PRICE_OF_S4_ADENA,
                vec![player_name, count.clone(), item.clone(), cost.clone()],
            ),
            (
                sm_ids::C1_CREATED_S3_S2_S_AT_THE_PRICE_OF_S4_ADENA,
                vec![manufacturer_name, count, item, cost],
            ),
        )
    } else {
        (
            (
                sm_ids::S2_HAS_BEEN_CREATED_FOR_C1_AFTER_THE_PAYMENT_OF_S3_ADENA_WAS_RECEIVED,
                vec![player_name, item.clone(), cost.clone()],
            ),
            (
                sm_ids::C1_CREATED_S2_AFTER_RECEIVING_S3_ADENA,
                vec![manufacturer_name, item, cost],
            ),
        )
    };
    if success && critical {
        send_sm_to_client(world, client_id, sm_ids::CRAFTING_CRITICAL, &[]);
    }
    send_sm_to_player(world, manufacturer, to_manufacturer.0, &to_manufacturer.1);
    send_sm_to_client(world, client_id, to_player.0, &to_player.1);

    let (cur_mp, max_mp) = mp_gauge(world, manufacturer);
    send_to_client(
        world,
        client_id,
        sp::recipe_shop_item_info(
            manufacturer,
            recipe.id,
            cur_mp,
            max_mp,
            Some(success),
            req.price,
            recipe.max_offering,
        ),
    );
}

// --- RecipeHolder ----------------------------------------------------------

/// Java `RecipeHolder.checkNecessaryStats`: the manufacturer must have more
/// than each `<statUse>` cost (`<=` refuses, so HP can never reach 0). The
/// refusal goes to `client_id`, the requester.
fn check_necessary_stats(
    world: &World,
    client_id: u32,
    manufacturer: i32,
    recipe: &RecipeHolder,
) -> bool {
    for (stat, amount) in &recipe.stat_use {
        if f64::from(stat_use_value(world, manufacturer, stat)) > *amount {
            continue;
        }
        match stat.as_str() {
            "CUR_HP" => send_sm_to_client(world, client_id, sm_ids::NOT_ENOUGH_HP, &[]),
            "CUR_MP" => send_sm_to_client(world, client_id, sm_ids::NOT_ENOUGH_MP, &[]),
            // Java prints the double and the enum name in lower case.
            other => send_message(
                world,
                client_id,
                &format!(
                    "You need {amount:?} {} to perform this craft.",
                    other.to_lowercase()
                ),
            ),
        }
        return false;
    }
    true
}

/// Java `StatusUpdateType.getValue(manufacturer)` for the stats a recipe can
/// spend — the `(int)` of each. Only `CUR_MP` appears on this dist; another
/// `StatusUpdateType` name reads 0.
fn stat_use_value(world: &World, oid: i32, stat: &str) -> i32 {
    let vitals = world
        .objects
        .get_component::<components::stats::Vitals>(&oid);
    let player = world.objects.get_component::<crate::model::Player>(&oid);
    match stat {
        "CUR_HP" => vitals.map_or(0, |v| v.cur_hp as i32),
        "CUR_MP" => vitals.map_or(0, |v| v.cur_mp as i32),
        "CUR_CP" => world
            .objects
            .get_component::<components::stats::PlayerVitals>(&oid)
            .map_or(0, |v| v.cur_cp as i32),
        // Java's `(int)` of the long, wrapping included.
        "EXP" => player.map_or(0, |p| p.exp as i32),
        "REPUTATION" => player.map_or(0, |p| p.reputation),
        _ => 0,
    }
}

/// Java `RecipeHolder.checkNecessaryIngredients`: the requester holds every
/// material, worn copies included.
fn check_necessary_ingredients(
    world: &World,
    client_id: u32,
    player: i32,
    recipe: &RecipeHolder,
) -> bool {
    for &(item_id, need) in &recipe.materials {
        let have = inventory::count_of(world, player, item_id);
        if have < need {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_NEED_S2_MORE_S1_S,
                &[SmParam::ItemName(item_id), SmParam::Long(need - have)],
            );
            return false;
        }
    }
    true
}

/// Java `RecipeHolder.doCraft`: check again, spend the manufacturer's stat
/// costs, destroy the requester's materials, then draw the product and, on a
/// success, give it (twice on a crafting critical). Returns the drawn product,
/// given or not, and `None` when the craft did not go through or the group
/// drew nothing.
fn do_craft(
    world: &mut World,
    client_id: u32,
    player: i32,
    manufacturer: i32,
    recipe: &RecipeHolder,
    success: bool,
    critical: bool,
) -> Option<RecipeProduct> {
    if !check_necessary_stats(world, client_id, manufacturer, recipe)
        || !check_necessary_ingredients(world, client_id, player, recipe)
    {
        return None;
    }
    for (stat, amount) in &recipe.stat_use {
        spend_stat(world, manufacturer, stat, *amount);
    }
    for &(item_id, need) in &recipe.materials {
        let changes = crate::game_loop::items::destroy_item_by_id(world, player, item_id, need);
        if changes.is_empty() {
            return None;
        }
        inventory::send_inventory_update(world, player, changes);
        send_disappeared(world, client_id, item_id, need);
    }
    // Lady Luck was asked before this, and the draw happens on a failure too.
    let product = recipe.random_product(f64::from(world.roll(100)));
    if success && let Some(p) = &product {
        give_crafted(world, client_id, player, p);
        if critical {
            give_crafted(world, client_id, player, p);
        }
    }
    product
}

/// One `<statUse>` cost off the manufacturer, as `doCraft`'s switch spends
/// it. The checks before it leave every vital above zero.
fn spend_stat(world: &mut World, oid: i32, stat: &str, amount: f64) {
    match stat {
        "CUR_HP" | "CUR_MP" => {
            if let Some(v) = world
                .objects
                .get_component_mut::<components::stats::Vitals>(&oid)
            {
                if stat == "CUR_HP" {
                    v.cur_hp = (v.cur_hp - amount).max(0.0);
                } else {
                    v.cur_mp = (v.cur_mp - amount).max(0.0);
                }
            }
            crate::game_loop::skills::effects::damage::broadcast_vitals(world, oid);
        }
        // `PlayerStatus.reduceCp(int)`.
        "CUR_CP" => {
            let Some(cp) = world
                .objects
                .get_component_mut::<components::stats::PlayerVitals>(&oid)
                .map(|v| {
                    v.cur_cp = (v.cur_cp - f64::from(amount as i32)).max(0.0);
                    v.cur_cp
                })
            else {
                return;
            };
            send_to_player(
                world,
                oid,
                sp::status_update(oid, &[(status_update_type::CUR_CP, cp as i32)]),
            );
        }
        "EXP" => crate::game_loop::death::remove_exp_and_sp(world, oid, amount as i64, 0),
        "REPUTATION" => {
            let Some(current) = world
                .objects
                .get_component::<crate::model::Player>(&oid)
                .map(|p| p.reputation)
            else {
                return;
            };
            crate::game_loop::combat::pvp::set_reputation(world, oid, current - amount as i32);
        }
        _ => {}
    }
}

/// `Player.addItem(CRAFT, product, manufacturer, true)`: the item, its
/// `InventoryUpdate`, and the "You have obtained" message.
fn give_crafted(world: &mut World, client_id: u32, player: i32, product: &RecipeProduct) {
    let Some(changes) =
        inventory::add_inventory_item_changes(world, player, product.item_id, product.count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, changes);
    if product.count > 1 {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
            &[
                SmParam::ItemName(product.item_id),
                SmParam::Long(product.count),
            ],
        );
    } else {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1,
            &[SmParam::ItemName(product.item_id)],
        );
    }
}

// --- the roll --------------------------------------------------------------

/// Whether the offerings count at all: some were offered and the recipe
/// takes them (no recipe on this dist does).
fn takes_offerings(recipe: &RecipeHolder, offerings: &[(i32, i64)]) -> bool {
    !offerings.is_empty() && recipe.max_offering > 0 && recipe.max_offering_bonus > 0.0
}

/// Every offering is in the bag, in the count offered, and may be destroyed.
fn offerings_are_legit(
    world: &World,
    player: i32,
    recipe: &RecipeHolder,
    offerings: &[(i32, i64)],
) -> bool {
    if !takes_offerings(recipe, offerings) {
        return true;
    }
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return false;
    };
    let allow_augment_destroy = world.cfg.character.alt_allow_augment_destroy;
    offerings.iter().all(|&(object_id, count)| {
        inv.by_object_id(object_id).is_some_and(|item| {
            // `Item.isDestroyable()`.
            let destroyable = world
                .data
                .item_data
                .get(item.item_id)
                .is_some_and(|t| t.trade_flags.destroyable)
                && (!item.is_augmented() || allow_augment_destroy);
            item.count >= count && destroyable
        })
    })
}

/// Destroy the offerings and turn their worth into a success bonus: the
/// reference price of what was destroyed, over `maxOffering` in whole steps
/// (Java divides the two longs), times `maxOfferingBonus`, capped there.
fn take_offerings(
    world: &mut World,
    client_id: u32,
    player: i32,
    recipe: &RecipeHolder,
    offerings: &[(i32, i64)],
) -> f64 {
    if !takes_offerings(recipe, offerings) {
        return 0.0;
    }
    let mut worth: i64 = 0;
    for &(object_id, count) in offerings {
        let Some(item_id) = inventory::item_id_of(world, player, object_id) else {
            continue;
        };
        let Some(change) =
            crate::game_loop::items::destroy_item_by_object_id(world, player, object_id, count)
        else {
            continue;
        };
        inventory::send_inventory_update(world, player, vec![change]);
        send_disappeared(world, client_id, item_id, count);
        let price = world.data.item_data.get(item_id).map_or(0, |t| t.price);
        worth += price * count;
    }
    ((worth / recipe.max_offering) as f64 * recipe.max_offering_bonus)
        .min(recipe.max_offering_bonus)
}

/// The two craft rolls of `RequestRecipeItemMakeSelf` /
/// `RequestRecipeShopMakeItem`, on the requester's stats: Lady Luck, or the
/// recipe's rate plus the offering bonus and `CRAFT_RATE` over `Rnd.get(100)`;
/// then, on a success only, `CRAFTING_CRITICAL` over another.
fn roll_craft(
    world: &mut World,
    player: i32,
    recipe: &RecipeHolder,
    offering_bonus: f64,
) -> (bool, bool) {
    let success = crate::game_loop::character::luck::try_luck(world, player)
        || recipe.success_rate + offering_bonus + stat_value(world, player, Stat::CraftRate)
            > f64::from(world.roll(100));
    let critical =
        success && stat_value(world, player, Stat::CraftingCritical) > f64::from(world.roll(100));
    (success, critical)
}

/// `getStat().getValue(stat)` for a stat with no base.
fn stat_value(world: &World, oid: i32, stat: Stat) -> f64 {
    world
        .objects
        .get_component::<components::stats::StatModifiers>(&oid)
        .map_or(0.0, |mods| {
            crate::model::stat_finalize::finalize(mods, stat, 0.0)
        })
}

/// `player.transferItem(TRANSFER, adena, price, manufacturer.getInventory())`:
/// the adena moves, each side gets its `InventoryUpdate`, and nobody is
/// messaged.
fn pay_manufacturer(world: &mut World, player: i32, manufacturer: i32, price: i64) -> bool {
    let Some(adena_oid) = inventory::carried_item(world, player, ADENA_ID) else {
        return false;
    };
    // `transferItem` runs `checkItemManipulation(objectId, count, "transfer")`:
    // adena an open adena split holds cannot pay.
    if crate::game_loop::items::item_lock::check_item_manipulation(world, player, adena_oid, price)
        .is_none()
    {
        return false;
    }
    let Some(change) = inventory::remove_inventory_item_change(world, player, adena_oid, price)
    else {
        return false;
    };
    inventory::send_inventory_update(world, player, vec![change]);
    if let Some(changes) =
        inventory::add_inventory_item_changes(world, manufacturer, ADENA_ID, price)
    {
        inventory::send_inventory_update(world, manufacturer, changes);
    }
    true
}

// --- helpers ---------------------------------------------------------------

/// Java `Player.isCastingNow()`.
fn is_casting(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<components::combat::Casting>(&oid)
}

/// `Player.hasRecipeList(id)`.
fn knows_recipe(world: &World, oid: i32, recipe_id: i32) -> bool {
    world
        .objects
        .get_component::<components::commerce::RecipeBook>(&oid)
        .is_some_and(|b| b.contains(recipe_id))
}

/// `getManufactureItems().get(recipeId)`: the price the manufacturer set.
fn manufacture_price(world: &World, oid: i32, recipe_id: i32) -> Option<i64> {
    world
        .objects
        .get_component::<components::commerce::ManufactureStore>(&oid)
        .and_then(|s| {
            s.items
                .iter()
                .find(|(id, _)| *id == recipe_id)
                .map(|(_, cost)| *cost)
        })
}

/// The seller's last manufacture list `(recipe_id, cost)`, filtered to the
/// workshop kind being shown and recipes still in the book (Java
/// `RecipeShopManageList`). Java keeps `_manufactureItems` after the store
/// closes, so the setup window shows the previous shop again.
fn active_store_items(world: &World, oid: i32, is_dwarven: bool) -> Vec<(i32, i64)> {
    let Some(store) = world
        .objects
        .get_component::<components::commerce::ManufactureStore>(&oid)
    else {
        return Vec::new();
    };
    store
        .items
        .iter()
        .filter(|(id, _)| {
            world.data.recipes.get(*id).map(|r| r.is_dwarven()) == Some(is_dwarven)
                && world
                    .objects
                    .get_component::<components::commerce::RecipeBook>(&oid)
                    .is_some_and(|b| b.contains(*id))
        })
        .copied()
        .collect()
}

/// The seller's full active manufacture list (buyer view — no book-side filter).
fn current_store_items(world: &World, oid: i32) -> Vec<(i32, i64)> {
    world
        .objects
        .get_component::<components::commerce::ManufactureStore>(&oid)
        .map(|s| s.items.clone())
        .unwrap_or_default()
}

/// Whether the object is running a manufacture store (for `Action` routing).
pub(crate) fn is_manufacture_owner(world: &World, oid: i32) -> bool {
    store_type(world, oid) == STORE_TYPE_MANUFACTURE
}

/// `RequestRecipeShopManagePrev` (0xC0) — the "back" button in a manufacture
/// store's browse window, which re-opens the seller's list.
///
/// Java reads the *target*, not a packet field, and requires it to be a
/// player; a requester who is dead or playing dead, has no such target, or
/// stands more than 250 away in 2D gets `ActionFailed`. It does **not** check
/// that the target is running a store: `RecipeShopSellList` goes out with an
/// empty list then.
pub(crate) fn handle_request_recipe_shop_manage_prev(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let target = crate::game_loop::combat::target::current(world, player);
    // `isAlikeDead() || getTarget() == null || !getTarget().isPlayer()`.
    let target = target.filter(|t| world.objects.has_component::<crate::model::Player>(t));
    let Some(manufacturer) = target.filter(|_| !is_alike_dead(world, player)) else {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    // `calculateDistance2D(getTarget()) > 250`.
    if crate::geo::distance::distance_2d(world, player, manufacturer).is_none_or(|d| d > 250.0) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    send_sell_list(world, client_id, player, manufacturer);
}
