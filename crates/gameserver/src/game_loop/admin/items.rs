use crate::game_loop::character::inventory;
use crate::game_loop::helpers::nth_arg;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use data::item_data::template::ItemTemplate;
use data::model::inventory::{Inventory, ItemChange};

use super::send_message;
use crate::game_loop::combat::target;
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

fn creatable_item(world: &World, gm_client: u32, id: i32, num: i64) -> Option<&ItemTemplate> {
    let Some(template) = world.data.item_data.get(id) else {
        send_message(world, gm_client, "This item doesn't exist.");
        return None;
    };
    if num > 10 && !template.is_stackable {
        send_message(
            world,
            gm_client,
            "This item does not stack - Creation aborted.",
        );
        return None;
    }
    Some(template)
}

fn create_item(
    world: &mut World,
    gm_client: u32,
    gm_oid: i32,
    target: i32,
    id: i32,
    num: i64,
    enchant: Option<i32>,
) {
    let Some(template) = creatable_item(world, gm_client, id, num) else {
        return;
    };
    let name = template.name.clone();
    let (enchantable, type2) = (template.is_enchantable(), template.type2);
    let Some(added) = inventory::add_inventory_item(world, target, id, num) else {
        return;
    };
    if let Some(enchant) = enchant {
        // The enchant goes on the last item created.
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
                inv.set_item_enchant(oid, level);
            }
        } else if enchant > 0 {
            send_message(
                world,
                gm_client,
                "This item is not enchantable, no enchant applied.",
            );
        }
    }
    if target != gm_oid
        && let Some(tcid) = super::helpers::client_for_player(world, target)
    {
        send_message(
            world,
            tcid,
            &format!("Admin spawned {num} {name} in your inventory."),
        );
    }
    crate::game_loop::character::inventory::send_inventory_item_list(world, target);
    if let Some(tcid) = super::helpers::client_for_player(world, target)
        && let Some(inv) = world.objects.get_component::<Inventory>(&target)
    {
        let adena = network::enter_world::ex_adena_inven_count(inv);
        send_to_client(world, tcid, adena);
    }
    let target_name = player_name_or_empty(world, target);
    send_message(
        world,
        gm_client,
        &format!("You have spawned {num} {name}({id}) in {target_name} inventory."),
    );
}

fn parse_id_count(args: &[&str]) -> Option<(i32, i64)> {
    let id = args.first()?.parse::<i32>().ok()?;
    let num = match args.get(1) {
        Some(s) => s.parse::<i64>().ok()?,
        None => 1,
    };
    Some((id, num))
}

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

pub(super) fn admin_give_item_to_all(world: &mut World, client_id: u32, args: &[&str]) {
    let (id, num) = if matches!(args.len(), 1 | 2) {
        match parse_id_count(args) {
            Some(parsed) => parsed,
            None => return,
        }
    } else {
        (0, 0)
    };
    let Some(template) = creatable_item(world, client_id, id, num) else {
        return;
    };
    let name = template.name.clone();
    let gm = world.player_oid(client_id);
    let recipients: Vec<(u32, i32)> = world
        .in_game_clients()
        .filter(|&(_, oid)| Some(oid) != gm)
        .collect();
    let mut counter = 0;
    for (cid, oid) in recipients {
        if let Some(changes) = inventory::add_inventory_item_changes(world, oid, id, num) {
            inventory::send_inventory_update(world, oid, &changes);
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

const COINS: [(&str, i32); 8] = [
    ("adena", 57),
    ("ancientadena", 5575),
    ("festivaladena", 6673),
    ("blueeva", 4355),
    ("goldeinhasad", 4356),
    ("silvershilen", 4357),
    ("bloodypaagrio", 4358),
    ("fantasyislecoin", 13067),
];

fn coin_id(name: &str) -> Option<i32> {
    let mut coins = COINS.iter();
    coins.find(|c| c.0.eq_ignore_ascii_case(name)).map(|c| c.1)
}

pub(super) fn admin_item_menu(world: &mut World, client_id: u32, page: &str) {
    super::menu::show_admin_html(world, client_id, page);
}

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
    if changes.is_empty() {
        return;
    }
    inventory::send_inventory_update(world, object_id, &changes);
    // The GM's own paperdoll comes from `ExUserInfoEquipSlot`, which neither
    // the `InventoryUpdate` nor `broadcastUserInfo` carries.
    if include_equipped {
        crate::game_loop::items::refresh_equip_state(world, client_id, object_id);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
}

fn show_items_of(world: &World, client_id: u32, owner: i32) {
    let limit = crate::game_loop::stats::weight::inventory_limit(world, owner);
    if let Some(inv) = world.objects.get_component::<Inventory>(&owner) {
        let name = player_name_or_empty(world, owner);
        let unavailable =
            crate::game_loop::items::conditions::owner_rows(world, owner, inv.items());
        let pkt = network::enter_world::gm_view_item_list(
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

pub(super) fn admin_use_item(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(item_oid) = nth_arg::<i32>(args, 0) else {
        return;
    };
    let players: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    let found = players.into_iter().find_map(|oid| {
        let item = world
            .objects
            .get_component::<Inventory>(&oid)?
            .by_object_id(item_oid)?;
        Some((oid, item.item_id))
    });
    let Some((owner, item_id)) = found else {
        if world
            .objects
            .has_component::<data::model::components::commerce::GroundItem>(&item_oid)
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
        .is_some_and(data::item_data::template::ItemTemplate::is_worn_by_use)
    {
        crate::game_loop::items::use_equippable_item_now(world, owner_client, owner, item_oid);
    } else {
        crate::game_loop::items::use_etc_item(world, owner_client, owner, item_oid);
    }
    show_items_of(world, client_id, owner);
}

/// The argument is the item's object id, not its template id. A count of 0
/// destroys the whole stack.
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
    let found = players.into_iter().find_map(|oid| {
        let inv = world.objects.get_component::<Inventory>(&oid)?;
        let stack = inv.by_object_id(item_oid)?;
        Some((oid, stack.count))
    });
    let Some((owner, stack_count)) = found else {
        send_message(world, client_id, "Item doesn't have owner.");
        return;
    };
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
    inventory::send_inventory_update(world, owner, &[change]);
    show_items_of(world, client_id, owner);
    crate::game_loop::character::player_info::broadcast_user_info(world, owner);
    send_message(world, client_id, "Item deleted.");
}

/// Not gated on `is_quest_item`: most quest reagents carry no such flag.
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
    let (count_arg, name_arg) = match (args.get(1), args.get(2)) {
        (Some(a), Some(b)) => (a.parse::<i64>().ok(), Some(*b)),
        (Some(a), None) => match a.parse::<i64>() {
            Ok(n) => (Some(n), None),
            Err(_) => (None, Some(*a)),
        },
        _ => (None, None),
    };
    let target = match name_arg {
        Some(name) => {
            if let Some(oid) = super::lookup::find_online_player(world, name) {
                oid
            } else {
                send_message(world, client_id, &format!("Player '{name}' is not online."));
                return;
            }
        }
        None => target::current_player(world, gm_oid).unwrap_or(gm_oid),
    };
    let held = world
        .objects
        .get_component::<Inventory>(&target)
        .map_or(0, |inv| inv.count_of(item_id));
    let name = player_name_or_empty(world, target);
    if held <= 0 {
        send_message(
            world,
            client_id,
            &format!("{name} holds no item {item_id}."),
        );
        return;
    }
    let count = match count_arg {
        Some(n) if n > 0 => n.min(held),
        _ => held,
    };
    let changes = crate::game_loop::items::destroy_item_by_id(world, target, item_id, count);
    if changes.is_empty() {
        send_message(world, client_id, "Item could not be destroyed.");
        return;
    }
    inventory::send_inventory_update(world, target, &changes);
    show_items_of(world, client_id, target);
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

/// Slot 2 is the second option, anything else the first. The item is taken off
/// and put back around the change, or the option's stats stay off.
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
    if !world.objects.has_component::<data::model::Player>(&target) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::INVALID_TARGET,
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
        inv.set_augmentation(item.object_id, 0, option1, option2);
    });
    inventory::send_inventory_item_list(world, target);
}
