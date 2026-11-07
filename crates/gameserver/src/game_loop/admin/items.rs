//! Item commands: `AdminCreateItem` and `AdminDestroyItems`, ported against
//! Java.
//!
//! **`AdminCreateItem` is one if-chain over the raw command**
//! ([`admin_create_item`]), in Java's order, each arm reading
//! `command.substring(n)` (the prefix's length for the first four). An arm
//! whose `substring` would run past the end throws to the command handler,
//! which prints its `Exception during execution of  '…'` line, as do the
//! bad numbers and missing items of the arms with no `catch`;
//! `//create_item`, `//create_coin` and `//give_item_target` catch it, but
//! their prefix is exactly `n` long, so their usage lines are never sent.
//!
//! Java's quirks, kept as written:
//!
//! - **`//create_item <id> <count> [enchant]`** reads the first three
//!   tokens and ignores the rest. The enchant form says "This item is not
//!   enchantable, no enchant applied." whenever no enchant is applied,
//!   including an enchant of 0. Only the last item created is enchanted.
//! - **`//create_coin`** knows `Adena`, `AncientAdena` and `LCoin`,
//!   case-sensitively. One token with an unknown name is item 0, "This item
//!   doesn't exist."; two tokens with an unknown name say nothing.
//! - **`//give_item_to_all` and `//delete_item` change the inventory without
//!   telling its owner**: Java calls the inventory's own `addItem` and
//!   `destroyItem`, which send no `InventoryUpdate`.
//! - **`//delete_item` on a ground item** reads the loot owner. A protected
//!   drop's owner online answers that player's item list and "Item
//!   deleted." with nothing deleted; an unprotected one "Item doesn't have
//!   owner.".
//! - **`AdminDestroyItems`** sends one `InventoryUpdate` and no message.
//!
//! Gap: `//delete_item <id> <negative>` grows the stack in Java
//! (`Inventory.destroyItem` changes the count by `-count`); here the count is
//! clamped to the stack.

use crate::game_loop::character::inventory;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::model::Player;
use crate::model::components::commerce::GroundItem;
use crate::model::inventory::Inventory;
use crate::world::World;

use super::{send_message, send_sys_message};

/// `AdminCreateItem.useAdminCommand`.
pub(super) fn admin_create_item(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full == "admin_itemcreate" {
        super::menu::show_admin_html(world, client_id, "itemcreation.htm");
    } else if let Some(val) = full.strip_prefix("admin_create_item") {
        let st: Vec<&str> = val.split_whitespace().collect();
        let parsed = (|| -> Result<(), std::num::ParseIntError> {
            if st.len() >= 2 {
                let id = st[0].parse::<i32>()?;
                let num = st[1].parse::<i64>()?;
                match st.get(2) {
                    Some(enchant) => {
                        let enchant = enchant.parse::<i32>()?;
                        create_item(
                            world,
                            client_id,
                            object_id,
                            object_id,
                            id,
                            num,
                            Some(enchant),
                        );
                    }
                    None => create_item(world, client_id, object_id, object_id, id, num, None),
                }
            } else if st.len() == 1 {
                let id = st[0].parse::<i32>()?;
                create_item(world, client_id, object_id, object_id, id, 1, None);
            }
            Ok(())
        })();
        if parsed.is_err() {
            send_sys_message(world, client_id, "Specify a valid number.");
        }
        super::menu::show_admin_html(world, client_id, "itemcreation.htm");
    } else if let Some(val) = full.strip_prefix("admin_create_coin") {
        let st: Vec<&str> = val.split_whitespace().collect();
        let parsed = (|| -> Result<(), std::num::ParseIntError> {
            if st.len() == 2 {
                let id = coin_id(st[0]);
                if id > 0 {
                    let num = st[1].parse::<i64>()?;
                    create_item(world, client_id, object_id, object_id, id, num, None);
                }
            } else if st.len() == 1 {
                let id = coin_id(st[0]);
                create_item(world, client_id, object_id, object_id, id, 1, None);
            }
            Ok(())
        })();
        if parsed.is_err() {
            send_sys_message(world, client_id, "Specify a valid number.");
        }
        super::menu::show_admin_html(world, client_id, "itemcreation.htm");
    } else if let Some(val) = full.strip_prefix("admin_give_item_target") {
        let Some(target) =
            target::current(world, object_id).filter(|t| world.objects.has_component::<Player>(t))
        else {
            send_sys_message(world, client_id, "Invalid target.");
            return;
        };
        let st: Vec<&str> = val.split_whitespace().collect();
        let parsed = (|| -> Result<(), std::num::ParseIntError> {
            if st.len() == 2 {
                let id = st[0].parse::<i32>()?;
                let num = st[1].parse::<i64>()?;
                create_item(world, client_id, object_id, target, id, num, None);
            } else if st.len() == 1 {
                let id = st[0].parse::<i32>()?;
                create_item(world, client_id, object_id, target, id, 1, None);
            }
            Ok(())
        })();
        if parsed.is_err() {
            send_sys_message(world, client_id, "Specify a valid number.");
        }
        super::menu::show_admin_html(world, client_id, "itemcreation.htm");
    } else if let Some(val) = full.strip_prefix("admin_give_item_to_all") {
        give_item_to_all(world, client_id, object_id, val, full);
    } else if full.starts_with("admin_delete_item") {
        match full.get(18..) {
            Some(val) => delete_item(world, client_id, val, full),
            None => sioobe(world, client_id, full, 18),
        }
    } else if full.starts_with("admin_use_item") {
        match full.get(15..) {
            Some(val) => use_item(world, client_id, val, full),
            None => sioobe(world, client_id, full, 15),
        }
    }
}

/// `AdminCreateItem.createItem`, both forms (`enchant` set is the
/// five-argument one).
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
        send_sys_message(world, gm_client, "This item doesn't exist.");
        return;
    };
    let name = template.name.clone();
    if num > 10 && !template.is_stackable {
        send_sys_message(
            world,
            gm_client,
            "This item does not stack - Creation aborted.",
        );
        return;
    }
    let added = inventory::add_inventory_item(world, target, id, num);
    if let Some(enchant) = enchant {
        // `addItem` returns the last item it made.
        let item = added.as_ref().and_then(|oids| oids.last().copied());
        let enchantable = world
            .data
            .item_data
            .get(id)
            .is_some_and(|t| t.is_enchantable());
        match item {
            Some(item_oid) if enchantable && enchant > 0 => {
                let level = if world.cfg.character.over_enchant_protection {
                    enchant.min(max_enchant(world, id))
                } else {
                    enchant
                };
                if let Some(inv) = world.objects.get_component_mut::<Inventory>(&target) {
                    inv.set_item_enchant(item_oid, level);
                }
            }
            _ => send_message(
                world,
                gm_client,
                "This item is not enchantable, no enchant applied.",
            ),
        }
    }
    let target_client = super::helpers::client_for_player(world, target);
    if target != gm_oid
        && let Some(tcid) = target_client
    {
        send_message(
            world,
            tcid,
            &format!("Admin spawned {num} {name} in your inventory."),
        );
    }
    inventory::send_inventory_item_list(world, target);
    let target_name = player_name_or_empty(world, target);
    send_sys_message(
        world,
        gm_client,
        &format!("You have spawned {num} {name}({id}) in {target_name} inventory."),
    );
    if let Some(tcid) = target_client
        && let Some(inv) = world.objects.get_component::<Inventory>(&target)
    {
        let adena = crate::network::enter_world::ex_adena_inven_count(inv);
        send_to_client(world, tcid, adena);
    }
}

/// `AdminCreateItem.getMaxEnchant`: the weapon, accessory or armour ceiling.
fn max_enchant(world: &World, id: i32) -> i32 {
    let type2 = world.data.item_data.get(id).map_or(-1, |t| t.type2);
    let e = &world.data.enchant;
    if type2 == crate::data::item_data::TYPE2_WEAPON {
        e.max_weapon_enchant
    } else if type2 == crate::data::item_data::TYPE2_ACCESSORY {
        e.max_accessory_enchant
    } else {
        e.max_armor_enchant
    }
}

/// `AdminCreateItem.getCoinId`.
fn coin_id(name: &str) -> i32 {
    match name {
        "Adena" => 57,
        "AncientAdena" => 97145,
        "LCoin" => 91663,
        _ => 0,
    }
}

/// `//give_item_to_all <id> [count]`: every other player with a live client
/// gets the item (no `InventoryUpdate`) and a line. A token that is not a
/// number throws to the command handler.
fn give_item_to_all(world: &mut World, client_id: u32, object_id: i32, val: &str, full: &str) {
    let Some((id, num)) = id_and_count(world, client_id, full, val) else {
        return;
    };
    let Some(template) = world.data.item_data.get(id) else {
        send_sys_message(world, client_id, "This item doesn't exist.");
        return;
    };
    let name = template.name.clone();
    if num > 10 && !template.is_stackable {
        send_sys_message(
            world,
            client_id,
            "This item does not stack - Creation aborted.",
        );
        return;
    }
    let players: Vec<(u32, i32)> = world
        .in_game_clients()
        .filter(|&(_, oid)| oid != object_id)
        .collect();
    let mut counter = 0;
    for (cid, oid) in players {
        inventory::add_inventory_item(world, oid, id, num);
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

/// `World.findObject(id)` cast to `Item`, then `getOwnerId()`: the player
/// whose inventory holds it, or a ground item's loot owner while its
/// protection lasts. `None` is the throw (no such object, or not an item).
fn item_owner(world: &World, item_oid: i32) -> Option<i32> {
    if let Some(ground) = world.objects.get_component::<GroundItem>(&item_oid) {
        let protected = ground.owner_id > 0 && world.tick < ground.owner_until_tick;
        return Some(if protected { ground.owner_id } else { 0 });
    }
    // `World.getPlayers()`: the connected players and the offline shops.
    world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .find(|oid| {
            world
                .objects
                .get_component::<Inventory>(oid)
                .is_some_and(|inv| inv.by_object_id(item_oid).is_some())
        })
}

/// The `StringTokenizer` id and count of `//give_item_to_all` and
/// `//delete_item`: two tokens are both, one is the id with a count of 1,
/// anything else is id 0 and count 0. A bad number throws to the handler.
fn id_and_count(world: &World, client_id: u32, full: &str, val: &str) -> Option<(i32, i64)> {
    let st: Vec<&str> = val.split_whitespace().collect();
    if st.len() != 1 && st.len() != 2 {
        return Some((0, 0));
    }
    let Ok(id) = st[0].parse::<i32>() else {
        nfe(world, client_id, full, st[0]);
        return None;
    };
    let num = match st.get(1) {
        None => 1,
        Some(n) => match n.parse::<i64>() {
            Ok(num) => num,
            Err(_) => {
                nfe(world, client_id, full, n);
                return None;
            }
        },
    };
    Some((id, num))
}

/// `(Item) World.findObject(id)` then `getOwnerId()`, with Java's throws: no
/// object is the `NullPointerException`, another kind of object the
/// `ClassCastException`.
fn item_owner_or_throw(world: &World, client_id: u32, full: &str, item_oid: i32) -> Option<i32> {
    if let Some(owner) = item_owner(world, item_oid) {
        return Some(owner);
    }
    const ITEM: &str = "org.l2jmobius.gameserver.entity.item.instance.Item";
    let exception = match java_class(world, item_oid) {
        Some(class) => format!(
            "java.lang.ClassCastException: class {class} cannot be cast to class {ITEM} ({class} and {ITEM} are in unnamed module of loader 'app')"
        ),
        None => format!(
            "java.lang.NullPointerException: Cannot invoke \"{ITEM}.getOwnerId()\" because \"item\" is null"
        ),
    };
    super::handler_exception(world, client_id, full, &exception);
    None
}

/// The Java class of a world object that is not an item: a player, or an
/// NPC by its template type. `None` for no object.
fn java_class(world: &World, oid: i32) -> Option<String> {
    if world.objects.has_component::<Player>(&oid) {
        return Some("org.l2jmobius.gameserver.entity.actor.Player".into());
    }
    let template = crate::game_loop::npc::npc_template(world, oid)?;
    Some(if template.type_name == "Npc" {
        "org.l2jmobius.gameserver.entity.actor.Npc".into()
    } else {
        format!(
            "org.l2jmobius.gameserver.entity.actor.instance.{}",
            template.type_name
        )
    })
}

/// An uncaught `parseInt`/`parseLong` failure, as the handler reports it.
fn nfe(world: &World, client_id: u32, full: &str, token: &str) {
    super::handler_exception(
        world,
        client_id,
        full,
        &format!("java.lang.NumberFormatException: For input string: \"{token}\""),
    );
}

/// `command.substring(begin)` past the end, as the handler reports it.
fn sioobe(world: &World, client_id: u32, full: &str, begin: usize) {
    let len = full.encode_utf16().count();
    super::handler_exception(
        world,
        client_id,
        full,
        &format!(
            "java.lang.StringIndexOutOfBoundsException: begin {begin}, end {len}, length {len}"
        ),
    );
}

/// `GMViewItemList(1, player)` to the GM.
fn send_gm_item_list(world: &World, client_id: u32, owner: i32) {
    let limit = crate::game_loop::stats::weight::inventory_limit(world, owner);
    if let Some(inv) = world.objects.get_component::<Inventory>(&owner) {
        let name = player_name_or_empty(world, owner);
        let pkt = crate::network::enter_world::gm_view_item_list(1, &name, inv, &world.data, limit);
        send_to_client(world, client_id, pkt);
    }
}

/// `//delete_item <objectId> [count]`: destroy from the owner's inventory
/// (a count of 0 is the whole stack), answer the owner's item list and
/// "Item deleted.". The owner gets no `InventoryUpdate`.
fn delete_item(world: &mut World, client_id: u32, val: &str, full: &str) {
    let Some((item_oid, mut num)) = id_and_count(world, client_id, full, val) else {
        return;
    };
    let Some(owner) = item_owner_or_throw(world, client_id, full, item_oid) else {
        return;
    };
    if owner <= 0 {
        send_sys_message(world, client_id, "Item doesn't have owner.");
        return;
    }
    if !world.objects.has_component::<Player>(&owner) {
        send_sys_message(world, client_id, "Player is not online.");
        return;
    }
    let stack = world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(item_oid))
        .map(|it| it.count);
    if let Some(stack) = stack {
        if num == 0 {
            num = stack;
        }
        crate::game_loop::items::destroy_item_by_object_id(
            world,
            owner,
            item_oid,
            num.clamp(0, stack),
        );
    }
    send_gm_item_list(world, client_id, owner);
    send_sys_message(world, client_id, "Item deleted.");
}

/// `//use_item <objectId>`: the owner equips or takes off the item, or uses
/// it through its handler, then the GM gets the owner's item list. The
/// remainder must be one number, or nothing is answered.
///
/// The use goes through the port's equip entry, which queues the change
/// while the owner is mid-swing or casting; Java's `useEquippableItem`
/// applies it at once.
fn use_item(world: &mut World, client_id: u32, val: &str, full: &str) {
    let Ok(item_oid) = val.parse::<i32>() else {
        return nfe(world, client_id, full, val);
    };
    let Some(owner) = item_owner_or_throw(world, client_id, full, item_oid) else {
        return;
    };
    if owner <= 0 {
        send_sys_message(world, client_id, "Item doesn't have owner.");
        return;
    }
    if !world.objects.has_component::<Player>(&owner) {
        send_sys_message(world, client_id, "Player is not online.");
        return;
    }
    let in_bag = world
        .objects
        .get_component::<Inventory>(&owner)
        .is_some_and(|inv| inv.by_object_id(item_oid).is_some());
    if in_bag {
        let owner_client = super::helpers::client_for_player(world, owner).unwrap_or(0);
        crate::game_loop::items::use_equipable_item(world, owner_client, owner, item_oid);
    }
    send_gm_item_list(world, client_id, owner);
}

/// `AdminDestroyItems`: destroy the GM's items, equipped ones only when the
/// command holds `all`, and send one `InventoryUpdate`.
pub(super) fn admin_destroy_items(world: &mut World, object_id: i32, full: &str) {
    let all = full.contains("all");
    let items: Vec<(i32, i64)> = {
        let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
        inv.items()
            .iter()
            .filter(|it| all || inv.paperdoll_slot_of(it.object_id).is_none())
            .map(|it| (it.object_id, it.count))
            .collect()
    };
    let changes = items
        .into_iter()
        .filter_map(|(oid, count)| {
            crate::game_loop::items::destroy_item_by_object_id(world, object_id, oid, count)
        })
        .collect();
    inventory::send_inventory_update(world, object_id, changes);
}
