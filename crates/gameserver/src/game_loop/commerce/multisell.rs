//! Multisell exchange: `MultisellData.separateAndSend` (open the window) and
//! `clientpackets/MultiSellChoose` (the purchase/exchange transaction).
//!
//! Reached two ways: the community board (`separateAndSend(id, player, null,
//! …)`) and, since G22's `ai/others` sweep, the `multisell` / `exc_multisell`
//! NPC bypass (`handlers/bypasshandlers/Multisell`), which passes the NPC so
//! its `<npcs>` allow-list matches — every merchant exchange window in the
//! game comes through there.
//!
//! A window is built as **prepared rows** (Java `PreparedMultisellListHolder`):
//! a normal list is one row per entry, an **inventory-only** (`exc_multisell`)
//! list one row per unequipped weapon/armor the player holds that matches an
//! entry's ingredient — the Mammon and town-blacksmith exchange windows. The row
//! carries the paired item instance, so the exchange consumes *that* item and
//! `maintainEnchantment` can carry its enchant onto the product.
//!
//! All of `MultiSellChoose` is ported: chance lists (one product rolled per
//! exchange), enchanted (`enchantmentLevel`) ingredients matched at their
//! exact level, and the five `SpecialItemType` currencies both as ingredients
//! and as products.
//!
//! The weight/slot capacity gates **are** ported now (they were the "same G5
//! deferral as `shop.rs`", and `shop.rs` has them too).

use crate::game_loop::helpers::send_to_client;
use tracing::warn;

use crate::data::multisell_data::{MultisellEntry, MultisellList, PAGE_SIZE, Product};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_sm_to_client as send_sm;
use crate::game_loop::items::ensoul;
use crate::model::components::commerce::{ActiveMultisell, PreparedRow};
use crate::model::inventory::{Inventory, ItemChange, ItemInstance};
use crate::network::client_packets as cp;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// Port of `MultisellData.separateAndSend(listId, player, npc, inventoryOnly)`:
/// send one `MultiSellList` per page and record the open list on the player.
///
/// `npc_oid` is the **object** id of the NPC the list was opened from (Java's
/// `Npc npc`), `None` for the npc-less community-board path. Its template id
/// checks the `<npcs>` allow-list and its position resolves the castle tax.
pub(crate) fn separate_and_send(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: Option<i32>,
    list_id: i32,
    inventory_only: bool,
) {
    separate_and_send_typed(
        world,
        client_id,
        player,
        npc_oid,
        list_id,
        inventory_only,
        0,
    );
}

/// `RequestMultisellList` (0xD0:0x1A1): `listId`, opened with no npc and
/// list type 4.
pub(crate) fn handle_multisell_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(list_id) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    separate_and_send_typed(world, client_id, player, None, list_id, false, 4);
}

/// The seven-argument `separateAndSend`: `list_type` is `MultiSellList`'s
/// type byte (4 from `RequestMultisellList`, 0 everywhere else).
pub(crate) fn separate_and_send_typed(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: Option<i32>,
    list_id: i32,
    inventory_only: bool,
    list_type: u8,
) {
    let npc_id = npc_oid.map(|oid| {
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&oid)
            .map_or(0, |n| n.npc_id)
    });
    // Java `PreparedMultisellListHolder`: the rate is captured when the window
    // opens and reused for the exchange, so a castle changing hands mid-window
    // can't change the price the player was quoted.
    let tax_rate = npc_oid.map_or(0.0, |_| {
        crate::game_loop::siege::treasury::castle_tax_rate(
            world,
            crate::game_loop::siege::treasury::TaxType::Buy,
        )
    });
    let Some(list) = world.data.multisells.get(list_id) else {
        warn!("Multisell: list {list_id} not found (player {player}).");
        return;
    };

    // `!isNpcAllowed(-1) && ((npc == null) || !isNpcAllowed(npc.getId()))`:
    // a list without the `-1` sentinel opens only from its `<npcs>`, and a GM
    // is told so and gets it anyway.
    if !list.is_npc_allowed(-1) && npc_id.is_none_or(|id| !list.is_npc_allowed(id)) {
        let is_gm = world
            .objects
            .get_component::<crate::model::Player>(&player)
            .is_some_and(|p| p.is_gm(&world.data));
        if !is_gm {
            warn!(
                "Multisell: list {list_id} is not allowed from npc {npc_id:?} (player {player}).",
            );
            return;
        }
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            &format!(
                "Multisell {list_id} is restricted. Under current conditions cannot be used. Only GMs are allowed to use it."
            ),
        );
    }

    let rows = if inventory_only {
        inventory_rows(world, player, list)
    } else {
        (0..list.entries.len())
            .map(|entry_index| PreparedRow {
                entry_index,
                ..PreparedRow::default()
            })
            .collect()
    };

    let infos = item_infos(world, player, list, &rows);
    let pages = build_pages(
        list,
        &rows,
        &infos,
        &world.data.item_data,
        tax_rate,
        list_type,
    );
    for page in pages {
        send_to_client(world, client_id, page);
    }
    world.objects.add_components(
        &player,
        ActiveMultisell {
            list_id,
            npc_oid: npc_oid.unwrap_or(0),
            tax_rate,
            rows,
            inventory_only,
        },
    );
}

/// Java `PreparedMultisellListHolder`'s inventory-only match-up: walk the
/// player's items and, for every **unequipped weapon or armor**, emit one row
/// per entry that names it as an ingredient. One item held twice gives two rows;
/// an item matching two entries gives two rows — Java's nested loops verbatim,
/// which is what lets the window show each instance with its own enchant.
fn inventory_rows(world: &World, player: i32, list: &MultisellList) -> Vec<PreparedRow> {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for item in inv.items() {
        let Some(template) = world.data.item_data.get(item.item_id).filter(|t| {
            matches!(
                t.kind,
                crate::data::item_data::kinds::ItemKind::Weapon
                    | crate::data::item_data::kinds::ItemKind::Armor
            )
        }) else {
            continue;
        };
        if inv.paperdoll_slot_of(item.object_id).is_some() {
            continue;
        }
        for (entry_index, entry) in list.entries.iter().enumerate() {
            if entry.ingredients.iter().any(|ing| ing.id == item.item_id) {
                rows.push(PreparedRow {
                    entry_index,
                    item_object_id: item.object_id,
                    item_id: item.item_id,
                    enchant_level: item.enchant_level,
                    attributes: item.attribute_block(template),
                    augment_options: item.augment_options(),
                    ensoul_options: item.ensoul_options,
                    ensoul_special_option: item.ensoul_special_option,
                });
            }
        }
    }
    rows
}

/// `maintainEnchantment`'s attribute carry, from the row's `ItemInfo`
/// snapshot: a weapon product takes the attack attribute when its power is
/// above 0, any other the defences above 0, each through `setAttribute`.
fn carry_attributes(world: &mut World, player: i32, oid: i32, product_id: i32, block: &[i16; 8]) {
    use crate::model::stats::Element;
    let weapon = world
        .data
        .item_data
        .get(product_id)
        .is_some_and(|t| t.kind == crate::data::item_data::kinds::ItemKind::Weapon);
    let Some(elementals) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.elementals_mut(oid))
    else {
        return;
    };
    if weapon {
        if block[1] > 0
            && let Some(&element) = usize::try_from(block[0])
                .ok()
                .and_then(|i| Element::ALL.get(i))
        {
            elementals.set(element, i32::from(block[1]));
        }
    } else {
        for element in Element::ALL {
            let value = block[2 + element.index()];
            if value > 0 {
                elementals.set(element, i32::from(value));
            }
        }
    }
}

/// Each row's `itemEnchantment` for the window, parallel to `rows`: the paired
/// instance, or on a `maintainEnchantment` list without one, the first
/// ingredient whose first instance in the bag (`getItemByItemId`) is
/// equipable and not worn. Java's stand-in is display only: `MultiSellChoose`
/// neither checks the echo against it nor carries it onto the product.
fn item_infos(
    world: &World,
    player: i32,
    list: &MultisellList,
    rows: &[PreparedRow],
) -> Vec<Option<ItemInstance>> {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return vec![None; rows.len()];
    };
    rows.iter()
        .map(|row| {
            if row.item_object_id != 0 {
                return inv.by_object_id(row.item_object_id).copied();
            }
            if !list.maintain_enchantment {
                return None;
            }
            let entry = list.entries.get(row.entry_index)?;
            entry.ingredients.iter().find_map(|ing| {
                let item = inv.first_of_item(ing.id)?;
                let equipable = world
                    .data
                    .item_data
                    .get(item.item_id)
                    .is_some_and(|t| t.body_part != crate::data::item_data::SLOT_NONE);
                (equipable && inv.paperdoll_slot_of(item.object_id).is_none()).then_some(*item)
            })
        })
        .collect()
}

/// Build every `MultiSellList` page (Java's `do … while index < size` loop —
/// at least one page, even for an empty list).
fn build_pages(
    list: &MultisellList,
    rows: &[PreparedRow],
    infos: &[Option<ItemInstance>],
    items: &crate::data::item_data::ItemData,
    tax_rate: f64,
    list_type: u8,
) -> Vec<Vec<u8>> {
    let mut pages = Vec::new();
    let mut index = 0;
    loop {
        pages.push(sp::multi_sell_list(
            list, rows, infos, index, items, tax_rate, list_type,
        ));
        index += PAGE_SIZE;
        if index >= rows.len() {
            break;
        }
    }
    pages
}

/// Port of `clientpackets/MultiSellChoose.runImpl`.
pub(crate) fn handle_multi_sell_choose(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::MultiSellChoose::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };

    // `(_amount < 1) || (_amount > MULTISELL_AMOUNT_LIMIT)`, before any
    // per-product count math.
    if pkt.amount < 1 || pkt.amount > world.cfg.general.multisell_amount_limit {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
            &[],
        );
        return;
    }

    // The open list must match the one the client claims.
    let active = world
        .objects
        .get_component::<ActiveMultisell>(&player)
        .cloned();
    let Some(active) = active.filter(|a| a.list_id == pkt.list_id) else {
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };
    let Some(list) = world.data.multisells.get(active.list_id) else {
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };
    let (ing_mult, prod_mult, apply_taxes, maintain_enchantment, is_chance) = (
        list.ingredient_multiplier,
        list.product_multiplier,
        list.apply_taxes,
        list.maintain_enchantment,
        list.is_chance_multisell,
    );

    // A list without the `-1` sentinel is re-checked against the last folk NPC
    // the player talked to: allowed, the one the window opened from, same
    // instance, within `INTERACTION_DISTANCE` in 3D. A GM is told and passes.
    if !list.is_npc_allowed(-1) {
        let npc = world
            .objects
            .get_component::<crate::model::components::player::LastFolkNpc>(&player)
            .map(|&crate::model::components::player::LastFolkNpc(oid)| oid)
            .filter(|oid| world.objects.has_component::<crate::model::npc::Npc>(oid));
        let refused = npc.is_none_or(|npc| {
            let npc_id = world
                .objects
                .get_component::<crate::model::npc::Npc>(&npc)
                .map_or(0, |n| n.npc_id);
            !list.is_npc_allowed(npc_id)
                || (active.npc_oid != 0 && active.npc_oid != npc)
                || crate::game_loop::helpers::instance_of(world, player)
                    != crate::game_loop::helpers::instance_of(world, npc)
                || !crate::geo::distance::inside_radius_3d(
                    world,
                    player,
                    npc,
                    crate::game_loop::combat::target::INTERACTION_DISTANCE,
                )
        });
        if refused {
            let is_gm = world
                .objects
                .get_component::<crate::model::Player>(&player)
                .is_some_and(|p| p.is_gm(&world.data));
            if !is_gm {
                world.objects.remove_component::<ActiveMultisell>(&player);
                return;
            }
            crate::game_loop::helpers::send_message(
                world,
                client_id,
                &format!(
                    "Multisell {} is restricted. Under current conditions cannot be used. Only GMs are allowed to use it.",
                    pkt.list_id
                ),
            );
        }
    }

    // Every soul crystal option id the client echoed has to exist.
    let ensoul = &world.data.ensoul;
    if pkt
        .ensoul_options
        .iter()
        .chain(&pkt.ensoul_special_options)
        .any(|&id| ensoul.option(id).is_none())
    {
        warn!(
            "Multisell: player {player} requested list {} entry {} with invalid soul crystal options.",
            pkt.list_id, pkt.entry_id
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    }

    // `entryId` is 1-based and indexes the **rows the window displayed**, which
    // for an inventory-only list are item-paired duplicates of the entries.
    // An empty window or an out-of-range id is logged and dropped; the open
    // list stays.
    let Some(&row) = usize::try_from(pkt.entry_id - 1)
        .ok()
        .and_then(|i| active.rows.get(i))
    else {
        warn!(
            "Multisell: player {player} chose out-of-range entry {} in list {}.",
            pkt.entry_id, pkt.list_id
        );
        return;
    };
    let Some(entry) = world
        .data
        .multisells
        .get(active.list_id)
        .and_then(|l| l.entries.get(row.entry_index))
    else {
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };
    let entry: MultisellEntry = entry.clone();
    // Java `PreparedMultisellListHolder.getTaxRate()`: 0 unless the list applies
    // taxes. The rate itself was latched when the window opened.
    let tax_rate = if apply_taxes { active.tax_rate } else { 0.0 };

    // `!entry.isStackable() && (_amount > 1)`.
    if !entry.stackable && pkt.amount > 1 {
        warn!(
            "Multisell: player {player} set amount > 1 on non-stackable entry (list {}).",
            pkt.list_id
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    }

    // Java's `itemEnchantment` guard: a row bound to one item instance can only
    // be exchanged once at a time, and the client must echo that item's stats
    // back as the window showed them, attributes included.
    //
    // **Java's soul crystal match is one-way, kept:** every option on the item
    // has to be among those echoed, but extra echoed options pass, and the
    // product below is given the *echoed* set. A client that appends options
    // gets them on the product for free, within the product's slot counts.
    let subset = |item: &[i32], echoed: &[i32]| {
        item.iter()
            .filter(|&&id| id != 0)
            .all(|id| echoed.contains(id))
    };
    if row.item_object_id != 0
        && (pkt.amount > 1
            || pkt.enchant_level != row.enchant_level
            || pkt.attributes != row.attributes
            || pkt.augment_options != row.augment_options
            || !subset(&row.ensoul_options, &pkt.ensoul_options)
            || !subset(&[row.ensoul_special_option], &pkt.ensoul_special_options))
    {
        warn!(
            "Multisell: player {player} sent mismatched item stats for list {} entry {}.",
            pkt.list_id, pkt.entry_id
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    }

    let clan_id = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map_or(0, |p| p.clan_id);

    // --- Validate products (templates exist, counts in range, room to carry).
    //
    // Java accumulates weight and slots *inside* this loop and checks after
    // each product, so a list whose first product already overflows refuses
    // before the later ones are even costed. The slot rule is
    // `!isStackable() || getItemByItemId(id) == null` — one slot per product
    // *entry*, never multiplied by count, and unlike `RequestBuyItem` there is
    // **no GM exemption** here. A chance list grants one product, so it zeroes
    // the running totals after each: every product must fit on its own. A
    // special product (negative id) is only checked for the clan behind
    // clan reputation. ---
    let (mut weight, mut slots): (i64, i64) = (0, 0);
    for product in &entry.products {
        if product.id < 0 {
            if clan_id == 0 && product.id == CLAN_REPUTATION {
                send_sm(world, client_id, sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_2, &[]);
                return;
            }
            continue;
        }
        let Some(template) = world.data.item_data.get(product.id) else {
            world.objects.remove_component::<ActiveMultisell>(&player);
            return;
        };
        let (template_weight, stackable) = (i64::from(template.weight), template.is_stackable);
        let count = mul(product_count(product.count, prod_mult), pkt.amount);
        let Some(count) = count.filter(|&c| (1..=i32::MAX as i64).contains(&c)) else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            return;
        };
        let holds_none = world
            .objects
            .get_component::<Inventory>(&player)
            .is_none_or(|i| i.count_of(product.id) == 0);
        if !stackable || holds_none {
            slots += 1;
        }
        weight = weight.saturating_add(count.saturating_mul(template_weight));
        if !crate::game_loop::stats::weight::validate_weight(world, player, weight) {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT,
                &[],
            );
            return;
        }
        if slots > 0 && !crate::game_loop::stats::weight::validate_capacity(world, player, slots) {
            send_sm(world, client_id, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
            return;
        }
        if is_chance {
            slots = 0;
            weight = 0;
        }
    }

    // The paired instance must still be in the inventory.
    let mut carried = if row.item_object_id != 0 {
        let held = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(row.item_object_id).copied());
        if held.is_none() {
            send_sm(
                world,
                client_id,
                sm_ids::REQUIRED_S1,
                &[SmParam::ItemName(row.item_id)],
            );
            return;
        }
        held
    } else {
        None
    };

    // --- Check the ingredients, summed by (id, enchant level). Java checks
    // the **raw** `count × amount` here — no list multiplier, no tax — and
    // includes the maintained ones; the take below uses the multiplied, taxed
    // count. Kept from Java. ---
    let mut summed: Vec<(i32, i16, i64)> = Vec::new();
    for ing in &entry.ingredients {
        if let Some(s) = summed
            .iter_mut()
            .find(|(id, ench, _)| *id == ing.id && *ench == ing.enchant_level)
        {
            s.2 += ing.count;
        } else {
            summed.push((ing.id, ing.enchant_level, ing.count));
        }
    }
    for &(id, enchant, count) in &summed {
        if enchant > 0 {
            // `getAllItemsByItemId(id, enchant)` is exact-level, equipped ones
            // included, and the count is **not** multiplied by the amount.
            let found = crate::game_loop::commerce::limit_shop::instances_of(
                world,
                player,
                id,
                i32::from(enchant),
            )
            .len() as i64;
            if found < count {
                let name = world
                    .data
                    .item_data
                    .get(id)
                    .map_or_else(String::new, |t| t.name.clone());
                send_sm(
                    world,
                    client_id,
                    sm_ids::REQUIRED_S1,
                    &[SmParam::Text(format!("+{enchant} {name}"))],
                );
                return;
            }
            continue;
        }
        let Some(total) = mul(count, pkt.amount) else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            return;
        };
        if !check_ingredient(
            world,
            client_id,
            player,
            clan_id,
            maintain_enchantment,
            id,
            total,
        ) {
            return;
        }
    }

    // --- Take the ingredients, in the entry's order. ---
    // Java consumes ingredients through `destroyItem`, whose `Inventory.removeItem`
    // override unequips whatever it takes out — dropping the item's bonuses,
    // recalculating stats and pushing `ExUserInfoEquipSlot`. The by-item-id
    // branch is `PlayerInventory.destroyItemByItemId` (see
    // [`destroy_by_item_id`]), which prefers an unequipped instance but falls
    // back to a worn one; the enchanted and paired branches take the exact
    // instance, worn or not.
    //
    // `processed` is Java's `itemEnchantmentProcessed`: true from the start on
    // an unpaired row. The instance the product may inherit from (`carried`,
    // Java's `itemEnchantment`) becomes the last equippable ingredient taken
    // once processed. A take that fails returns with the earlier takes
    // standing, as in Java.
    let equipped_before = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| inv.equipped_object_ids())
        .unwrap_or_default();
    let mut changes: Vec<ItemChange> = Vec::new();
    let mut processed = row.item_object_id == 0;
    let mut failed = false;
    for ing in &entry.ingredients {
        if ing.maintain {
            continue;
        }
        let Some(total) = mul(
            ingredient_count(ing.id, ing.count, ing_mult, tax_rate),
            pkt.amount,
        ) else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            failed = true;
            break;
        };
        if ing.id < 0 {
            if !take_special(world, client_id, player, clan_id, ing.id, total) {
                failed = true;
                break;
            }
            continue;
        }
        // The enchanted and the paired branches answer a failed take with
        // REQUIRED_S1, the by-id branch with YOU_NEED_S1_X_S2.
        let mut required = true;
        let taken = if ing.enchant_level > 0 {
            let first = crate::game_loop::commerce::limit_shop::instances_of(
                world,
                player,
                ing.id,
                i32::from(ing.enchant_level),
            )
            .first()
            .map(|&(oid, _)| oid);
            let change = first.and_then(|oid| {
                world
                    .objects
                    .get_component_mut::<Inventory>(&player)
                    .and_then(|inv| inv.remove_by_object_id(oid, total))
            });
            if change.is_some() {
                processed = true;
            }
            change.map(|c| vec![c])
        } else if !processed && carried.is_some_and(|c| c.item_id == ing.id) {
            let change = world
                .objects
                .get_component_mut::<Inventory>(&player)
                .and_then(|inv| inv.remove_by_object_id(row.item_object_id, total));
            if change.is_some() {
                processed = true;
            }
            change.map(|c| vec![c])
        } else {
            required = false;
            destroy_by_item_id(world, player, ing.id, total)
        };
        let Some(taken) = taken else {
            if required {
                send_sm(
                    world,
                    client_id,
                    sm_ids::REQUIRED_S1,
                    &[SmParam::ItemName(ing.id)],
                );
            } else {
                send_sm(
                    world,
                    client_id,
                    sm_ids::YOU_NEED_S2_S1_S,
                    &[SmParam::ItemName(ing.id), SmParam::Long(total)],
                );
            }
            failed = true;
            break;
        };
        if processed
            && let Some(last) = taken.last().map(|c| *c.instance())
            && world
                .data
                .item_data
                .get(last.item_id)
                .is_some_and(|t| t.is_equipable())
        {
            carried = Some(last);
        }
        changes.extend(taken);
    }
    // One refresh for the whole exchange rather than one per ingredient line.
    let unequipped = crate::game_loop::items::unequipped_by_removal(&equipped_before, &changes);
    crate::game_loop::items::finish_equipped_item_destroyed(world, client_id, player, &unequipped);
    if failed {
        return;
    }

    // --- Give the products: one, drawn by chance, on a chance list. ---
    let products: Vec<Product> = if is_chance {
        random_product(world, &entry.products).into_iter().collect()
    } else {
        entry.products.clone()
    };
    for product in &products {
        let Some(total) = mul(product_count(product.count, prod_mult), pkt.amount) else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            return;
        };
        if product.id < 0 {
            if !give_special(world, player, clan_id, product.id, total) {
                warn!(
                    "Multisell: player {player} suffered possible item loss in list {}: unimplemented special product {}.",
                    pkt.list_id, product.id
                );
                return;
            }
            continue;
        }
        let added =
            inventory::add_inventory_item(world, player, product.id, total).unwrap_or_default();
        // Java's `addedItem` is the last instance `addItem` made.
        let Some(&added_oid) = added.last() else {
            continue;
        };
        // `maintainEnchantment` copies the inherited instance's enchant,
        // augmentation, attributes and the echoed soul crystal options onto
        // the product — once, and only between items of the same class
        // (weapon to weapon, armor to armor).
        let product_kind = world
            .data
            .item_data
            .get(product.id)
            .map(|t| (t.kind, t.is_equipable()));
        if processed
            && maintain_enchantment
            && let Some(src) = carried
            && let Some((kind, true)) = product_kind
            && world
                .data
                .item_data
                .get(src.item_id)
                .is_some_and(|t| t.kind == kind)
        {
            if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
                inv.set_item_enchant(added_oid, src.enchant_level);
                inv.set_augmentation(added_oid, src.augment_mineral, src.augment_options());
            }
            let block = world
                .data
                .item_data
                .get(src.item_id)
                .map_or([0; 8], |t| src.attribute_block(t));
            carry_attributes(world, player, added_oid, product.id, &block);
            // `addSpecialAbility` for each echoed option: the regular ones at
            // positions 0, 1, …, the special ones all at 0, so the last
            // special wins.
            for (position, &option_id) in pkt.ensoul_options.iter().enumerate() {
                ensoul::add_special_ability(world, player, added_oid, option_id, position, 1);
            }
            for &option_id in &pkt.ensoul_special_options {
                ensoul::add_special_ability(world, player, added_oid, option_id, 0, 2);
            }
            processed = false;
        }
        if product.enchant_level > 0
            && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
        {
            inv.set_item_enchant(added_oid, i32::from(product.enchant_level));
        }
        let added_item = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(added_oid).copied());
        for oid in &added {
            if let Some(item) = world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.by_object_id(*oid).copied())
            {
                changes.push(ItemChange::Modified(item));
            }
        }
        let (stack, enchant) = added_item.map_or((total, 0), |i| (i.count, i.enchant_level));
        // Acquisition message, on the added item: its count, then its enchant.
        if stack > 1 {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
                &[SmParam::ItemName(product.id), SmParam::Long(total)],
            );
        } else if enchant > 0 {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_OBTAINED_S1_S2_2,
                &[
                    SmParam::Long(i64::from(enchant)),
                    SmParam::ItemName(product.id),
                ],
            );
        } else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EARNED_S1,
                &[SmParam::ItemName(product.id)],
            );
        }
        send_to_client(
            world,
            client_id,
            sp::ex_multi_sell_result(true, 0, stack.min(i32::MAX as i64) as i32),
        );
    }

    // `ON_MULTISELL_BUY_ITEM`: the entry's own ingredient counts, unscaled.
    let ingredients: Vec<(i32, i64)> = entry.ingredients.iter().map(|i| (i.id, i.count)).collect();
    crate::game_loop::events::golden_wheel::on_multisell_buy(
        world,
        player,
        pkt.list_id,
        pkt.amount,
        &ingredients,
    );

    // One InventoryUpdate + adena/weight refresh for the whole exchange.
    inventory::send_inventory_update(world, player, changes);

    // "Finally, give the tax to the castle": the tax slice of every adena
    // ingredient, times the amount exchanged. Only the *tax* part is paid —
    // the rest of the price is the exchange's own cost and simply vanishes.
    if active.npc_oid != 0 && tax_rate > 0.0 {
        let tax_paid: i64 = entry
            .ingredients
            .iter()
            .filter(|ing| ing.id == crate::data::item_data::ADENA_ID)
            .map(|ing| {
                ((ing.count as f64 * ing_mult * tax_rate).round() as i64).saturating_mul(pkt.amount)
            })
            .sum();
        if tax_paid > 0 {
            crate::game_loop::siege::treasury::handle_tax_payment(world, tax_paid);
        }
    }

    // An inventory-only or enchant-keeping window is re-sent, so its rows
    // reflect the items just traded.
    if active.inventory_only || maintain_enchantment {
        let npc = (active.npc_oid != 0).then_some(active.npc_oid);
        separate_and_send(
            world,
            client_id,
            player,
            npc,
            pkt.list_id,
            active.inventory_only,
        );
    }
}

/// `SpecialItemType` client ids.
const PC_CAFE_POINTS: i32 = -100;
const CLAN_REPUTATION: i32 = -200;
const FAME: i32 = -300;
const RAIDBOSS_POINTS: i32 = -500;
const HONOR_COINS: i32 = -700;

/// Java `PlayerInventory.destroyItemByItemId`: the first unequipped instance
/// of `item_id`, else the last one iterated (worn). A non-stackable `count`
/// above 1 needs that many unequipped instances (`getInventoryItemCount(id,
/// -1, false)`) and destroys them one by one; anything else goes through
/// `destroyItem`, which refuses a `count` above the instance's own. `None` is
/// Java's `null`.
fn destroy_by_item_id(
    world: &mut World,
    player: i32,
    item_id: i32,
    count: i64,
) -> Option<Vec<ItemChange>> {
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let inv = world.objects.get_component_mut::<Inventory>(&player)?;
    let instances: Vec<(i32, i64, bool)> = inv
        .items()
        .iter()
        .filter(|i| i.item_id == item_id)
        .map(|i| {
            (
                i.object_id,
                i.count,
                inv.paperdoll_slot_of(i.object_id).is_some(),
            )
        })
        .collect();
    let chosen = instances
        .iter()
        .find(|&&(_, _, worn)| !worn)
        .or(instances.last())
        .copied()?;
    if !stackable && count > 1 {
        let loose: Vec<i32> = instances
            .iter()
            .filter(|&&(_, _, worn)| !worn)
            .map(|&(oid, _, _)| oid)
            .collect();
        if (loose.len() as i64) < count {
            return None;
        }
        return Some(
            loose
                .into_iter()
                .take(count as usize)
                .filter_map(|oid| inv.remove_by_object_id(oid, 1))
                .collect(),
        );
    }
    let (oid, held, _) = chosen;
    if held < count {
        return None;
    }
    inv.remove_by_object_id(oid, count).map(|c| vec![c])
}

/// `MultiSellChoose.checkIngredients`: the five special currencies, then an
/// item — unequipped instances only, unenchanted ones unless the list keeps
/// enchantment (`getInventoryItemCount(id, maintain ? -1 : 0, false)`).
fn check_ingredient(
    world: &mut World,
    client_id: u32,
    player: i32,
    clan_id: i32,
    maintain_enchantment: bool,
    id: i32,
    total: i64,
) -> bool {
    let p = world.objects.get_component::<crate::model::Player>(&player);
    let refusal = match id {
        CLAN_REPUTATION => {
            if clan_id == 0 {
                Some(sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_2)
            } else if !p.is_some_and(|p| p.clan_leader) {
                Some(sm_ids::ONLY_THE_CLAN_LEADER_IS_ENABLED)
            } else if world
                .clans
                .get(&clan_id)
                .is_none_or(|c| i64::from(c.reputation_score) < total)
            {
                Some(sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW)
            } else {
                None
            }
        }
        FAME => (p.map_or(0, |p| i64::from(p.fame)) < total)
            .then_some(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REPUTATION_POINTS),
        RAIDBOSS_POINTS => (p.map_or(0, |p| i64::from(p.raidboss_points)) < total)
            .then_some(sm_ids::NOT_ENOUGH_RAID_POINTS),
        PC_CAFE_POINTS => (i64::from(crate::game_loop::character::pc_cafe::points_of(
            world, player,
        )) < total)
            .then_some(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ABUNDANCE_POINTS),
        HONOR_COINS => {
            if crate::game_loop::clans::pledge_donation::honor_coins(world, player) < total {
                crate::game_loop::helpers::send_message(
                    world,
                    client_id,
                    "You are short of Honor Points.",
                );
                return false;
            }
            None
        }
        _ if id < 0 => {
            warn!("Multisell: non-implemented special ingredient {id}.");
            return false;
        }
        _ => {
            let held = crate::game_loop::commerce::limit_shop::inventory_item_count(
                world,
                player,
                id,
                if maintain_enchantment { -1 } else { 0 },
                false,
            );
            if held < total {
                send_sm(
                    world,
                    client_id,
                    sm_ids::YOU_NEED_S2_S1_S,
                    &[SmParam::ItemName(id), SmParam::Long(total)],
                );
                return false;
            }
            None
        }
    };
    if let Some(sm) = refusal {
        send_sm(world, client_id, sm, &[]);
        return false;
    }
    true
}

/// The take leg of a special ingredient. `false` (with Java's possible-loss
/// warning) for an id none of the branches implements.
fn take_special(
    world: &mut World,
    client_id: u32,
    player: i32,
    clan_id: i32,
    id: i32,
    total: i64,
) -> bool {
    match id {
        CLAN_REPUTATION => {
            if clan_id != 0 {
                crate::game_loop::clans::add_clan_reputation(world, clan_id, -(total as i32));
                send_sm(
                    world,
                    client_id,
                    sm_ids::S1_POINTS_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_REPUTATION,
                    &[SmParam::Long(total)],
                );
            }
        }
        FAME => {
            crate::game_loop::siege::set_fame_clamped(world, player, |f| f - total as i32);
            crate::game_loop::character::player_info::update_user_info(world, player);
        }
        RAIDBOSS_POINTS => {
            if let Some(p) = world
                .objects
                .get_component_mut::<crate::model::Player>(&player)
            {
                p.raidboss_points = set_raidboss_points(p.raidboss_points - total as i32);
            }
            crate::game_loop::character::player_info::update_user_info(world, player);
            send_sm(
                world,
                client_id,
                sm_ids::YOU_CONSUMED_S1_RAID_POINTS,
                &[SmParam::Long(total)],
            );
        }
        PC_CAFE_POINTS => {
            let points = crate::game_loop::character::pc_cafe::points_of(world, player);
            crate::game_loop::character::pc_cafe::set_points(
                world,
                player,
                (i64::from(points) - total) as i32,
            );
            let points = crate::game_loop::character::pc_cafe::points_of(world, player);
            send_to_client(
                world,
                client_id,
                sp::ex_pccafe_point_info(points, -(total as i32), 1),
            );
        }
        HONOR_COINS => {
            let coins = crate::game_loop::clans::pledge_donation::honor_coins(world, player);
            crate::game_loop::clans::pledge_donation::set_honor_coins(world, player, coins - total);
        }
        _ => {
            warn!(
                "Multisell: player {player} suffered possible item loss: unimplemented special ingredient {id}."
            );
            return false;
        }
    }
    true
}

/// The give leg of a special product; PC café points are not one. `false`
/// for an id none of the branches implements.
fn give_special(world: &mut World, player: i32, clan_id: i32, id: i32, total: i64) -> bool {
    match id {
        CLAN_REPUTATION => {
            if clan_id != 0 {
                crate::game_loop::clans::add_clan_reputation(world, clan_id, total as i32);
            }
        }
        FAME => {
            crate::game_loop::siege::set_fame_clamped(world, player, |f| f + total as i32);
            crate::game_loop::character::player_info::update_user_info(world, player);
        }
        RAIDBOSS_POINTS => {
            if let Some(p) = world
                .objects
                .get_component_mut::<crate::model::Player>(&player)
            {
                p.raidboss_points = set_raidboss_points(p.raidboss_points + total as i32);
            }
            crate::game_loop::character::player_info::update_user_info(world, player);
        }
        HONOR_COINS => {
            let coins = crate::game_loop::clans::pledge_donation::honor_coins(world, player);
            crate::game_loop::clans::pledge_donation::set_honor_coins(world, player, coins + total);
        }
        _ => return false,
    }
    true
}

/// `Player.setRaidbossPoints`: clamped to `[0, 2_000_000_000]`.
fn set_raidboss_points(points: i32) -> i32 {
    points.clamp(0, 2_000_000_000)
}

/// `ItemChanceHolder.getRandomHolder`: one roll in `[0, 100)`, walked down
/// the products that declare a chance; `None` when the roll outlasts them.
fn random_product(world: &mut World, products: &[Product]) -> Option<Product> {
    let mut roll = 100.0 * world.roll_f64();
    for p in products {
        let Some(chance) = p.chance else {
            continue;
        };
        if chance > roll {
            return Some(p.clone());
        }
        roll -= chance;
    }
    None
}

/// `PreparedMultisellListHolder.getIngredientCount` — the castle tax rides on
/// the adena ingredient only. `tax_rate` has already been zeroed for a list
/// that doesn't apply taxes.
fn ingredient_count(item_id: i32, count: i64, multiplier: f64, tax_rate: f64) -> i64 {
    if item_id == crate::data::item_data::ADENA_ID {
        (count as f64 * multiplier * (1.0 + tax_rate)).round() as i64
    } else {
        (count as f64 * multiplier).round() as i64
    }
}

/// `PreparedMultisellListHolder.getProductCount`.
fn product_count(count: i64, multiplier: f64) -> i64 {
    (count as f64 * multiplier).round() as i64
}

/// `Math.multiplyExact` — `None` on overflow (Java throws → "quantity exceeded").
fn mul(a: i64, b: i64) -> Option<i64> {
    a.checked_mul(b)
}
