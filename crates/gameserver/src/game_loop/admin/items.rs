//! Item commands — `AdminCreateItem`'s `//create_item`, `//give_item_target`,
//! `//give_item_to_all`, `//create_coin`, the `//itemcreate`/`//enchant` HTML
//! menus, and `AdminDestroyItems`' inventory-wipe commands.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::nth_arg;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::model::inventory::{Inventory, ItemChange};
use crate::world::World;

use super::send_message;
use crate::game_loop::combat::target;
/// `AdminCreateItem`'s `//create_item <id> [num] [enchant]` — create `num`
/// (default 1) of item `id` on the GM, a third token being the enchant level,
/// then (always, exactly like Java) reopen `itemcreation.htm`. Java tokenizes
/// `command.substring(17)`: no token → nothing created and no error (the "Item"
/// main-menu button with an empty QuickBox sends none, so it just opens the
/// menu). A non-numeric id/count/enchant → "Specify a valid number.".
pub(super) fn admin_create_item(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if !args.is_empty() {
        let enchant = match args.get(2) {
            None => Some(None),
            Some(e) => e.parse::<i32>().ok().map(Some),
        };
        match (parse_id_count(&args[..args.len().min(2)]), enchant) {
            (Some((id, num)), Some(enchant)) => {
                create_item(world, client_id, object_id, object_id, id, num, enchant);
            }
            _ => send_message(world, client_id, "Specify a valid number."),
        }
    }
    super::menu::show_admin_html(world, client_id, "itemcreation.htm");
}

/// Java `AdminCreateItem.createItem` — give `num` of `id` to `target`, message
/// the GM (and the target if it isn't the GM), and refresh the target's item
/// list + adena counter. With an `enchant` (the five-argument overload) the
/// created item gets that level, capped at the category's maximum under
/// `OverEnchantProtection`.
fn create_item(
    world: &mut World,
    gm_client: u32,
    gm_oid: i32,
    target: i32,
    id: i32,
    num: i64,
    enchant: Option<i32>,
) {
    let Some(template) = world.data.item_data.get(id) else {
        send_message(world, gm_client, "This item doesn't exist.");
        return;
    };
    let name = template.name.clone();
    let (enchantable, type2) = (template.is_enchantable(), template.type2);
    if num > 10 && !template.is_stackable {
        send_message(
            world,
            gm_client,
            "This item does not stack - Creation aborted.",
        );
        return;
    }
    let Some(added) = inventory::add_inventory_item(world, target, id, num) else {
        return;
    };
    if let Some(enchant) = enchant {
        // Java enchants the item `addItem` returns: the last one created.
        if enchantable && enchant > 0 {
            let level = if world.cfg.character.over_enchant_protection {
                let max = world
                    .data
                    .enchant
                    .max_enchant_for_type2(type2)
                    .unwrap_or(world.data.enchant.max_armor_enchant);
                enchant.min(max)
            } else {
                enchant
            };
            if let Some(&oid) = added.last()
                && let Some(inv) = world.objects.get_component_mut::<Inventory>(&target)
            {
                inv.set_enchant_level(oid, level);
            }
        } else if enchant > 0 {
            // Java also prints this for a level of 0 or less on an enchantable
            // item, where nothing was asked for (J, fixed).
            send_message(
                world,
                gm_client,
                "This item is not enchantable, no enchant applied.",
            );
        }
    }
    // target.sendMessage(...) only when the target is another player.
    if target != gm_oid
        && let Some(tcid) = super::helpers::client_for_player(world, target)
    {
        send_message(
            world,
            tcid,
            &format!("Admin spawned {num} {name} in your inventory."),
        );
    }
    // target.sendItemList() + ExAdenaInvenCount.
    crate::game_loop::character::inventory::send_inventory_item_list(world, target);
    if let Some(tcid) = super::helpers::client_for_player(world, target)
        && let Some(inv) = world.objects.get_component::<Inventory>(&target)
    {
        let adena = crate::network::enter_world::ex_adena_inven_count(inv);
        send_to_client(world, tcid, adena);
    }
    let target_name = player_name_or_empty(world, target);
    send_message(
        world,
        gm_client,
        &format!("You have spawned {num} {name}({id}) in {target_name} inventory."),
    );
}

/// Parse Java's `<id> [num]` tokens (1 or 2). `None` on any non-numeric token
/// (Java `NumberFormatException` → "Specify a valid number.").
fn parse_id_count(args: &[&str]) -> Option<(i32, i64)> {
    let id = args.first()?.parse::<i32>().ok()?;
    let num = match args.get(1) {
        Some(s) => s.parse::<i64>().ok()?,
        None => 1,
    };
    Some((id, num))
}

/// `AdminCreateItem`'s `//give_item_target <id> [count]` — `createItem` on the
/// targeted player ("Invalid target." without one, and then no menu), one or
/// two tokens, then `itemcreation.htm`.
pub(super) fn admin_give_item_target(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(target) = target::current_player(world, object_id) else {
        send_message(world, client_id, "Invalid target.");
        return;
    };
    if matches!(args.len(), 1 | 2) {
        match parse_id_count(args) {
            Some((id, num)) => create_item(world, client_id, object_id, target, id, num, None),
            None => send_message(world, client_id, "Specify a valid number."),
        }
    }
    super::menu::show_admin_html(world, client_id, "itemcreation.htm");
}

/// `AdminCreateItem`'s `//give_item_to_all <id> [count]` — add the item to
/// every online player but the GM, each told "Admin spawned N name in your
/// inventory.", and tell the GM "N players rewarded with name". No id (or more
/// than two tokens) is "This item doesn't exist." (Java's id 0). Java's
/// `PlayerInventory.addItem`: an `InventoryUpdate`, no "earned" line.
///
/// Java throws on a non-numeric token (nothing happens, nothing is said);
/// the port does the same without the stack trace.
pub(super) fn admin_give_item_to_all(world: &mut World, client_id: u32, args: &[&str]) {
    let (id, num) = if matches!(args.len(), 1 | 2) {
        match parse_id_count(args) {
            Some(parsed) => parsed,
            None => return,
        }
    } else {
        (0, 0)
    };
    let Some(template) = world.data.item_data.get(id) else {
        send_message(world, client_id, "This item doesn't exist.");
        return;
    };
    let name = template.name.clone();
    if num > 10 && !template.is_stackable {
        send_message(
            world,
            client_id,
            "This item does not stack - Creation aborted.",
        );
        return;
    }
    let gm = world.player_oid(client_id);
    let recipients: Vec<(u32, i32)> = world
        .in_game_clients()
        .filter(|&(_, oid)| Some(oid) != gm)
        .collect();
    let mut counter = 0;
    for (cid, oid) in recipients {
        if let Some(changes) = inventory::add_inventory_item_changes(world, oid, id, num) {
            inventory::send_inventory_update(world, oid, changes);
        }
        send_message(
            world,
            cid,
            &format!("Admin spawned {num} {name} in your inventory."),
        );
        counter += 1;
    }
    send_message(
        world,
        client_id,
        &format!("{counter} players rewarded with {name}"),
    );
}

/// `AdminCreateItem`'s `//create_coin <name> [amount]` — `createItem` of a
/// named coin (adena and the alt currencies) on the GM, then
/// `itemcreation.htm`. Two tokens with an unknown name do nothing; one token
/// with an unknown name is id 0, "This item doesn't exist."; a bad amount is
/// "Specify a valid number.".
pub(super) fn admin_create_coin(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    match args {
        [name, num] => {
            if let Some(id) = coin_id(name) {
                match num.parse::<i64>() {
                    Ok(num) => create_item(world, client_id, object_id, object_id, id, num, None),
                    Err(_) => send_message(world, client_id, "Specify a valid number."),
                }
            }
        }
        [name] => {
            let id = coin_id(name).unwrap_or(0);
            create_item(world, client_id, object_id, object_id, id, 1, None);
        }
        _ => {}
    }
    super::menu::show_admin_html(world, client_id, "itemcreation.htm");
}

/// Java `AdminCreateItem.getCoinId` — the fixed name→item-id table.
fn coin_id(name: &str) -> Option<i32> {
    Some(match name.to_lowercase().as_str() {
        "adena" => 57,
        "ancientadena" => 5575,
        "festivaladena" => 6673,
        "blueeva" => 4355,
        "goldeinhasad" => 4356,
        "silvershilen" => 4357,
        "bloodypaagrio" => 4358,
        "fantasyislecoin" => 13067,
        _ => return None,
    })
}

/// `AdminCreateItem`'s `//itemcreate` / `AdminEnchant`'s `//enchant` — open the
/// corresponding admin HTML menu.
pub(super) fn admin_item_menu(world: &mut World, client_id: u32, page: &str) {
    super::menu::show_admin_html(world, client_id, page);
}

/// `AdminDestroyItems` — wipe the GM's own inventory. The `all` variants
/// (`//destroy_all_items`, `//destroyallitems`) also destroy equipped items;
/// the plain variants skip equipped gear (Java `command.contains("all")`).
pub(super) fn admin_destroy_items(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    include_equipped: bool,
) {
    let changes: Vec<ItemChange> = {
        let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
        // Snapshot the targets first (object_id + count), so we don't mutate the
        // list while borrowing it.
        let targets: Vec<(i32, i64)> = inv
            .items()
            .iter()
            .filter(|it| include_equipped || inv.paperdoll_slot_of(it.object_id).is_none())
            .map(|it| (it.object_id, it.count))
            .collect();
        let Some(inv) = world.objects.get_component_mut::<Inventory>(&object_id) else {
            return;
        };
        targets
            .into_iter()
            .filter_map(|(oid, count)| inv.remove_by_object_id(oid, count))
            .collect()
    };
    // Java answers with the `InventoryUpdate` alone: no line either way.
    if changes.is_empty() {
        return;
    }
    inventory::send_inventory_update(world, object_id, changes);
    // Equipment/appearance may have changed (equipped gear destroyed). The
    // GM's own paperdoll comes from `ExUserInfoEquipSlot`, which neither the
    // `InventoryUpdate` above nor `broadcastUserInfo` carries.
    if include_equipped {
        crate::game_loop::items::refresh_equip_state(world, client_id, object_id);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
}

/// `AdminCreateItem`'s `//use_item <objectId>`, which `UseItem` sends for a
/// GM's click on an item that is not theirs (a `GMViewItemList` window): the
/// owner equips or uses it, and the GM gets the refreshed list.
///
/// Java finds the item in the world object table. Here an item is found in a
/// loaded inventory (offline shops included) or on the ground, so an offline
/// owner's item is not found at all and "Player is not online." cannot come up.
pub(super) fn admin_use_item(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(item_oid) = nth_arg::<i32>(args, 0) else {
        return;
    };
    let players: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    let owned = players.into_iter().find_map(|oid| {
        let item = world
            .objects
            .get_component::<Inventory>(&oid)?
            .by_object_id(item_oid)?;
        Some((oid, item.item_id))
    });
    let Some((owner, item_id)) = owned else {
        if world
            .objects
            .has_component::<crate::model::components::commerce::GroundItem>(&item_oid)
        {
            send_message(world, client_id, "Item doesn't have owner.");
        }
        return;
    };
    let owner_client = crate::game_loop::helpers::client_for_player(world, owner).unwrap_or(0);
    if world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_worn_by_use())
    {
        crate::game_loop::items::use_equippable_item_now(world, owner_client, owner, item_oid);
    } else {
        crate::game_loop::items::use_etc_item(world, owner_client, owner, item_oid);
    }
    let limit = crate::game_loop::stats::weight::inventory_limit(world, owner);
    if let Some(inv) = world.objects.get_component::<Inventory>(&owner) {
        let name = player_name_or_empty(world, owner);
        let unavailable =
            crate::game_loop::items::conditions::unavailable_items(world, owner, inv.items());
        let pkt = crate::network::enter_world::gm_view_item_list(
            1,
            &name,
            inv,
            &world.data,
            limit,
            &unavailable,
        );
        send_to_client(world, client_id, pkt);
    }
}

/// `AdminCreateItem`'s `//delete_item <objectId> [count]` — destroy part or all
/// of a single stack from its owner's inventory.
///
/// The argument is the *item's object id*, not its template id: Java resolves it
/// through `World.findObject(idval)` and then destroys by that same id. Object
/// ids are what the `GMViewItemList` windows (`//show_pet_inv`) and the `items`
/// table's `object_id` column carry. Java's token parse is 1 token → count 1,
/// 2 tokens → the given count, and a count of 0 means the whole stack.
///
/// Java's `World.findObject(idval)`: a loaded item — a player's (offline
/// shops included, Java's `getPlayer` finds them) or one on the ground. A
/// ground item has no owner ("Item doesn't have owner."); an id Java cannot
/// find is its `NullPointerException`, nothing said.
pub(super) fn admin_delete_item(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(item_oid) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //delete_item <objectId> [count]");
        return;
    };
    let requested = nth_arg::<i64>(args, 1).unwrap_or(1);
    let players: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    let owned = players.into_iter().find_map(|oid| {
        let inv = world.objects.get_component::<Inventory>(&oid)?;
        let stack = inv.by_object_id(item_oid)?;
        Some((oid, stack.count))
    });
    let Some((owner, stack_count)) = owned else {
        if world
            .objects
            .has_component::<crate::model::components::commerce::GroundItem>(&item_oid)
        {
            send_message(world, client_id, "Item doesn't have owner.");
        }
        return;
    };
    // Java: `numval == 0` destroys the whole stack.
    let count = if requested <= 0 {
        stack_count
    } else {
        requested.min(stack_count)
    };
    let Some(change) = inventory::remove_inventory_item_change(world, owner, item_oid, count)
    else {
        send_message(world, client_id, "Item could not be destroyed.");
        return;
    };
    // The owner's own client needs the InventoryUpdate; the GM gets the same
    // refreshed item list Java answers with.
    inventory::send_inventory_update(world, owner, vec![change]);
    let limit = crate::game_loop::stats::weight::inventory_limit(world, owner);
    if let Some(inv) = world.objects.get_component::<Inventory>(&owner) {
        let name = player_name_or_empty(world, owner);
        let unavailable =
            crate::game_loop::items::conditions::unavailable_items(world, owner, inv.items());
        let pkt = crate::network::enter_world::gm_view_item_list(
            1,
            &name,
            inv,
            &world.data,
            limit,
            &unavailable,
        );
        send_to_client(world, client_id, pkt);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    send_message(world, client_id, "Item deleted.");
}

/// `//delete_quest_item <itemId> [count] [charName]` — destroy items by their
/// *template* id, the counterpart to [`admin_delete_item`]'s object-id form.
///
/// `count` defaults to **everything** the holder has of that id, which is what
/// clearing a quest reagent means; pass a count to trim a stack instead (`…
/// 2716 1` takes one Ghoul's Skin off the pile). `charName` defaults to the
/// GM's target, and to the GM when nothing playable is targeted. The count and
/// name are told apart by parsing, so `… 2716 Ameno` and `… 2716 3 Ameno` both
/// work.
///
/// Custom command — Java has no item-id destroyer other than
/// `//destroy_all_items`, which wipes the whole inventory. Deliberately *not*
/// gated on `is_quest_item`: most quest reagents (2716 Ghoul's Skin among them)
/// carry no `is_questitem` flag in the item XML at all, so that gate would
/// refuse exactly the items this exists for.
///
/// [`admin_delete_item`]: admin_delete_item
pub(super) fn admin_delete_quest_item(
    world: &mut World,
    client_id: u32,
    gm_oid: i32,
    args: &[&str],
) {
    let Some(item_id) = nth_arg::<i32>(args, 0) else {
        send_message(
            world,
            client_id,
            "Usage: //delete_quest_item <itemId> [count] [charName] (no count = all)",
        );
        return;
    };
    // `[count] [name]`, either omitted: a numeric second token is the count.
    let (count_arg, name_arg) = match (args.get(1), args.get(2)) {
        (Some(a), Some(b)) => (a.parse::<i64>().ok(), Some(*b)),
        (Some(a), None) => match a.parse::<i64>() {
            Ok(n) => (Some(n), None),
            Err(_) => (None, Some(*a)),
        },
        _ => (None, None),
    };
    let target = match name_arg {
        Some(name) => match super::find_online_player(world, name) {
            Some(oid) => oid,
            None => {
                send_message(world, client_id, &format!("Player '{name}' is not online."));
                return;
            }
        },
        None => target::current_player(world, gm_oid).unwrap_or(gm_oid),
    };
    let held = world
        .objects
        .get_component::<Inventory>(&target)
        .map(|inv| inv.count_of(item_id))
        .unwrap_or(0);
    let name = player_name_or_empty(world, target);
    if held <= 0 {
        send_message(
            world,
            client_id,
            &format!("{name} holds no item {item_id}."),
        );
        return;
    }
    // No count, or a non-positive one, clears the lot.
    let count = match count_arg {
        Some(n) if n > 0 => n.min(held),
        _ => held,
    };
    // A GM can destroy gear the target is wearing, so this takes the destroy
    // protocol rather than a bare removal.
    let changes = crate::game_loop::items::destroy_item_by_id(world, target, item_id, count);
    if changes.is_empty() {
        send_message(world, client_id, "Item could not be destroyed.");
        return;
    }
    inventory::send_inventory_update(world, target, changes);
    let limit = crate::game_loop::stats::weight::inventory_limit(world, target);
    if let Some(inv) = world.objects.get_component::<Inventory>(&target) {
        let unavailable =
            crate::game_loop::items::conditions::unavailable_items(world, target, inv.items());
        let pkt = crate::network::enter_world::gm_view_item_list(
            1,
            &name,
            inv,
            &world.data,
            limit,
            &unavailable,
        );
        send_to_client(world, client_id, pkt);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    send_message(
        world,
        client_id,
        &format!(
            "Destroyed {count} of item {item_id} on {name} ({} left).",
            held - count
        ),
    );
}

/// `AdminAugment`'s `//augment <item id> <augment slot> <option id>`: set one
/// option of an item the target (default: the GM) is wearing, keeping the
/// other option if the item is already augmented. A slot of `2` is the second
/// option; anything else the first.
///
/// **F158:** Java writes the variation onto the worn item and only resends
/// the item list, so the option's stats and skills stay off until the item is
/// re-equipped, and an option id that `OptionData` doesn't know leaves a null
/// option that throws on the next read. Here the item goes off and back on
/// around the change, and an unknown option id is refused with Java's own
/// "No option with id" line.
pub(super) fn admin_augment(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.len() < 3 {
        send_message(
            world,
            client_id,
            "Usage: //augment <item id> <augment slot> <option id>",
        );
        return;
    }
    let target = target::current(world, object_id).unwrap_or(object_id);
    if !world.objects.has_component::<crate::model::Player>(&target) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            crate::network::server_packets::sm_ids::INVALID_TARGET,
        );
        return;
    }
    let Ok(item_id) = args[0].parse::<i32>() else {
        send_message(world, client_id, &format!("No item with id {}", args[0]));
        return;
    };
    let worn = world
        .objects
        .get_component::<Inventory>(&target)
        .and_then(|inv| {
            inv.equipped_items()
                .into_iter()
                .find(|i| i.item_id == item_id)
                .copied()
        });
    let Some(item) = worn else {
        send_message(
            world,
            client_id,
            &format!("No equipped item with id {}", args[0]),
        );
        return;
    };
    let option_id = match args[2].parse::<i32>() {
        Ok(id) if world.data.options.get(id).is_some() => id,
        _ => {
            send_message(world, client_id, &format!("No option with id {}", args[2]));
            return;
        }
    };
    let (option1, option2) = if args[1] == "2" {
        (item.augment_option1, option_id)
    } else {
        (option_id, item.augment_option2)
    };
    let target_client = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    crate::game_loop::items::reequip_with(world, target_client, target, item.object_id, |inv| {
        // `new VariationInstance(0, …)`: an admin augment carries no mineral.
        inv.set_augmentation(item.object_id, 0, option1, option2);
    });
    inventory::send_inventory_item_list(world, target);
}
