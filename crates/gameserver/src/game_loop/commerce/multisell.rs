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
//! Deliberately not ported, each with a `SKIP(census)` at its site carrying the
//! evidence: chance multisells (one random product) and `SpecialItemType`
//! products. Both were censused across the dist's lists and cannot be reached
//! here; the one *reachable* special case — the ten `-200` clan-reputation
//! ingredients on the spawned Clan Traders' list — is implemented. Enchanted
//! (`enchantmentLevel`) ingredients are ported: 177 `<ingredient>` rows carry
//! one.
//!
//! The weight/slot capacity gates **are** ported now (they were the "same G5
//! deferral as `shop.rs`", and `shop.rs` has them too).

use crate::game_loop::helpers::send_to_client;
use tracing::warn;

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_sm_to_client as send_sm;
use crate::game_loop::items::ensoul;
use crate::game_loop::world::World;
use data::model::components::commerce::{ActiveMultisell, PreparedRow};
use data::model::inventory::{Inventory, ItemChange, ItemInstance};
use data::multisell_data::{MultisellEntry, MultisellList, PAGE_SIZE};
use network::client_packets as cp;
use network::server_packets::{self as sp, SmParam, sm_ids};

use network::server_packets::sm_ids::YOU_NEED_A_N_S1;

/// `SpecialItemType.CLAN_REPUTATION`.
const CLAN_REPUTATION: i32 = -200;

/// One of Java's `summedIngredients`: the entry's ingredients added up by
/// item id and enchant level. `required` is what the player must hold —
/// kept (`maintainIngredient`) ingredients included — and `consumed` what the
/// exchange takes.
struct IngredientLine {
    id: i32,
    enchant_level: i32,
    required: i64,
    consumed: i64,
}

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
    let npc_id = npc_oid.map(|oid| {
        world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .map_or(0, |n| n.npc_id)
    });
    // Java `PreparedMultisellListHolder`: the rate is captured when the window
    // opens and reused for the exchange, so a castle changing hands mid-window
    // can't change the price the player was quoted.
    let tax_rate = npc_oid.map_or(0.0, |oid| {
        crate::game_loop::siege::treasury::npc_tax_rate(world, oid)
    });
    let Some(list) = world.data.multisells.get(list_id) else {
        warn!("Multisell: list {list_id} not found (player {player}).");
        return;
    };

    // `!isNpcAllowed(-1) && ((npc == null) || !isNpcAllowed(npc.getId()))` —
    // a list without the `-1` sentinel is restricted to its `<npcs>`
    // allow-list, and with no npc at all it is out of reach. A GM is told so
    // and gets the list all the same (`player.isGM()`).
    let restricted = match npc_id {
        Some(id) => !list.is_npc_allowed(id),
        None => true,
    };
    if !list.is_npc_allowed(-1) && restricted {
        if crate::game_loop::helpers::is_gm(world, player) {
            crate::game_loop::helpers::send_message(
                world,
                client_id,
                &format!(
                    "Multisell {list_id} is restricted. Under current conditions cannot be used. Only GMs are allowed to use it."
                ),
            );
        } else {
            warn!(
                "Multisell: list {list_id} is not allowed from npc {npc_id:?} (player {player}).",
            );
            return;
        }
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
    let pages = build_pages(list, &rows, &infos, &world.data.item_data, tax_rate);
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
                data::item_data::kinds::ItemKind::Weapon | data::item_data::kinds::ItemKind::Armor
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
                    enchant_level: item.enchant_level,
                    augment_options: [item.augment_option1, item.augment_option2],
                    ensoul_options: item.ensoul_options,
                    ensoul_special_option: item.ensoul_special_option,
                    attributes: network::enter_world::item_elementals(item, template),
                });
            }
        }
    }
    rows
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
                    .is_some_and(|t| t.body_part != data::item_data::SLOT_NONE);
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
    items: &data::item_data::ItemData,
    tax_rate: f64,
) -> Vec<Vec<u8>> {
    let mut pages = Vec::new();
    let mut index = 0;
    loop {
        pages.push(sp::multi_sell_list(
            list, rows, infos, index, items, tax_rate,
        ));
        index += PAGE_SIZE;
        if index >= rows.len() {
            break;
        }
    }
    pages
}

/// Port of `clientpackets/MultiSellChoose.runImpl` for the community-board path.
pub(crate) fn handle_multi_sell_choose(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::MultiSellChoose::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };

    // `(_amount < 1) || (_amount > GeneralConfig.MULTISELL_AMOUNT_LIMIT)`.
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

    // The NPC is validated again on every exchange; Java lets a GM through
    // with a notice.
    let npc_ok = npc_allows_exchange(world, player, &active);
    if !npc_ok {
        if crate::game_loop::helpers::is_gm(world, player) {
            crate::game_loop::helpers::send_message(
                world,
                client_id,
                &format!(
                    "Multisell {} is restricted. Under current conditions cannot be used. Only GMs are allowed to use it.",
                    pkt.list_id
                ),
            );
        } else {
            world.objects.remove_component::<ActiveMultisell>(&player);
            return;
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
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "multisell",
            &format!(
                "Multisell: player {player} requested list {} entry {} with invalid soul crystal options.",
                pkt.list_id, pkt.entry_id
            ),
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    }

    // `entryId` is 1-based and indexes the **rows the window displayed**, which
    // for an inventory-only list are item-paired duplicates of the entries.
    let Some(&row) = active.rows.get((pkt.entry_id - 1) as usize) else {
        warn!(
            "Multisell: player {player} chose out-of-range entry {} in list {}.",
            pkt.entry_id, pkt.list_id
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };
    // Snapshot the entry (clone so we can drop the `world.data` borrow before
    // mutating the inventory).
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
    let (ing_mult, prod_mult, apply_taxes, maintain_enchantment) = world
        .data
        .multisells
        .get(active.list_id)
        .map(|l| {
            (
                l.ingredient_multiplier,
                l.product_multiplier,
                l.apply_taxes,
                l.maintain_enchantment,
            )
        })
        .unwrap_or((1.0, 1.0, false, false));
    // Java `PreparedMultisellListHolder.getTaxRate()`: 0 unless the list applies
    // taxes. The rate itself was latched when the window opened.
    let tax_rate = if apply_taxes { active.tax_rate } else { 0.0 };

    // Java's `itemEnchantment` guard: a row bound to one item instance can only
    // be exchanged once at a time, and the client must echo that item's stats
    // back as the window showed them.
    //
    // Java's soul crystal match is one-way: every option on the item has to be
    // among those echoed, but extra echoed options pass. They buy nothing here,
    // since the product takes the item's own (`carry_enchantment`).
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
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "multisell",
            &format!(
                "Multisell: player {player} sent mismatched item stats for list {} entry {}.",
                pkt.list_id, pkt.entry_id
            ),
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    }

    // `!entry.isStackable() && (_amount > 1)`.
    if !entry.stackable && pkt.amount > 1 {
        warn!(
            "Multisell: player {player} set amount > 1 on non-stackable entry (list {}).",
            pkt.list_id
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    }

    if !validate_products(
        world,
        client_id,
        player,
        &entry,
        prod_mult,
        pkt.amount,
        pkt.list_id,
    ) {
        return;
    }

    // Check for the paired item if it is still in the inventory. Java names
    // it in the refusal; the row keeps no item id, so the name is the
    // entry's weapon or armor ingredient, which is what rows are paired on.
    if row.item_object_id != 0
        && world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(row.item_object_id))
            .is_none()
    {
        let paired_id = entry.ingredients.iter().map(|ing| ing.id).find(|&id| {
            world.data.item_data.get(id).is_some_and(|t| {
                matches!(
                    t.kind,
                    data::item_data::kinds::ItemKind::Weapon
                        | data::item_data::kinds::ItemKind::Armor
                )
            })
        });
        if let Some(id) = paired_id {
            send_sm(world, client_id, YOU_NEED_A_N_S1, &[SmParam::ItemName(id)]);
        }
        return;
    }

    let Some(lines) = sum_ingredients(world, client_id, &entry, ing_mult, tax_rate, pkt.amount)
    else {
        return;
    };
    if !check_ingredients(world, client_id, player, &lines, maintain_enchantment) {
        return;
    }

    // --- Commit: take ingredients, then give products (all validated). ---
    let (mut changes, mut carried) = take_ingredients(
        world,
        client_id,
        player,
        &lines,
        row.item_object_id,
        maintain_enchantment,
    );

    for product in &entry.products {
        let total = product_count(product.count, prod_mult) * pkt.amount;
        let added =
            inventory::add_inventory_item(world, player, product.id, total).unwrap_or_default();
        // Java: `maintainEnchantment` copies the consumed equipable's enchant,
        // augmentation and attributes onto the new item, once, when the
        // product is equipable and of the same template class (weapon to
        // weapon, armor to armor).
        let same_class = carried.is_some_and(|src| {
            match (
                world.data.item_data.get(product.id),
                world.data.item_data.get(src.item_id),
            ) {
                (Some(new), Some(old)) => new.is_equipable() && new.kind == old.kind,
                _ => false,
            }
        });
        if maintain_enchantment
            && same_class
            && let Some(src) = carried.take()
        {
            carry_enchantment(world, player, product.id, src, &added);
        }
        // `if (product.getEnchantmentLevel() > 0)
        // addedItem.setEnchantLevel(...)` — after the carry-over, so the
        // product's own level wins.
        if product.enchant_level > 0
            && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
        {
            for oid in &added {
                inv.set_item_enchant(*oid, i32::from(product.enchant_level));
            }
        }
        let added_instance = |oid: &i32| {
            world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.by_object_id(*oid))
                .copied()
        };
        // `addedItem.isEnchanted()`: the level the product ended up with.
        let enchanted = added
            .first()
            .and_then(added_instance)
            .map_or(0, |it| it.enchant_level);
        // `addedItem.getCount()`: the whole stack after the add (Java's
        // `addItem` hands back the last instance it made, count 1 for a
        // non-stackable product).
        let stack_count = added
            .last()
            .and_then(added_instance)
            .map_or(total, |it| it.count);
        for oid in &added {
            if let Some(item) = world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.items().iter().find(|i| i.object_id == *oid).copied())
            {
                changes.push(ItemChange::Modified(item));
            }
        }
        // Acquisition message (Java's stack > 1 / enchant > 0 / else split).
        if stack_count > 1 {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EARNED_S2_S1_S,
                &[SmParam::ItemName(product.id), SmParam::Long(total)],
            );
        } else if enchanted > 0 {
            send_sm(
                world,
                client_id,
                sm_ids::ACQUIRED_S1_S2,
                &[
                    SmParam::Long(i64::from(enchanted)),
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
            // `(int) addedItem.getCount()`: a narrowing cast, so it wraps.
            sp::ex_multi_sell_result(true, 0, stack_count as i32),
        );
    }

    // One InventoryUpdate + adena/weight refresh for the whole exchange.
    inventory::send_inventory_update(world, player, changes);

    // "Finally, give the tax to the castle": the tax slice of every adena
    // ingredient, times the amount exchanged. Only the *tax* part is paid —
    // the rest of the price is the exchange's own cost and simply vanishes.
    if active.npc_oid != 0 && tax_rate > 0.0 {
        let tax_paid: i64 = entry
            .ingredients
            .iter()
            .filter(|ing| ing.id == data::item_data::ADENA_ID)
            .map(|ing| {
                ((ing.count as f64 * ing_mult * tax_rate).round() as i64).saturating_mul(pkt.amount)
            })
            .sum();
        crate::game_loop::siege::treasury::handle_tax_payment(world, active.npc_oid, tax_paid);
    }

    // "Re-send multisell after successful exchange of inventory-only shown
    // items": `if (list.isInventoryOnly() || list.isMaintainEnchantment())`.
    // Only an inventory-only window pairs its rows with an item, so the
    // chosen row tells which kind this one was.
    let inventory_only = row.item_object_id != 0;
    if inventory_only || maintain_enchantment {
        separate_and_send(
            world,
            client_id,
            player,
            (active.npc_oid != 0).then_some(active.npc_oid),
            active.list_id,
            inventory_only,
        );
    }
}

/// The NPC is validated again on every exchange. A list without the `-1`
/// sentinel needs the player's last folk NPC to be allowed for it, to be
/// the one the window was opened from (`checkNpcObjectId`), to stand in
/// the same instance and within `INTERACTION_DISTANCE`. (Java lets a GM
/// through with a notice; the caller does that.)
fn npc_allows_exchange(world: &World, player: i32, active: &ActiveMultisell) -> bool {
    use data::model::components::player::LastFolkNpc;
    let list = world.data.multisells.get(active.list_id);
    list.is_none_or(|l| l.is_npc_allowed(-1))
        || world
            .objects
            .get_component::<LastFolkNpc>(&player)
            .is_some_and(|&LastFolkNpc(npc)| {
                world
                    .objects
                    .get_component::<data::model::npc::Npc>(&npc)
                    .is_some_and(|n| list.is_some_and(|l| l.is_npc_allowed(n.npc_id)))
                    && (active.npc_oid == 0 || active.npc_oid == npc)
                    && crate::game_loop::helpers::instance_of(world, player)
                        == crate::game_loop::helpers::instance_of(world, npc)
                    && crate::game_loop::space::distance::within_3d_collision(
                        world,
                        player,
                        npc,
                        crate::game_loop::combat::target::INTERACTION_DISTANCE,
                    )
            })
}

/// Validate products (templates exist, counts in range, room to carry).
///
/// Java accumulates weight and slots *inside* this loop and checks after
/// each product, so a list whose first product already overflows refuses
/// before the later ones are even costed. The slot rule is
/// `!isStackable() || getItemByItemId(id) == null` — one slot per product
/// *entry*, never multiplied by count, and unlike `RequestBuyItem` there is
/// **no GM exemption** here.
///
/// Returns `false` when a product is refused.
fn validate_products(
    world: &mut World,
    client_id: u32,
    player: i32,
    entry: &MultisellEntry,
    prod_mult: f64,
    amount: i64,
    list_id: i32,
) -> bool {
    let (mut weight, mut slots): (i64, i64) = (0, 0);
    for product in &entry.products {
        if product.id < 0 {
            // SKIP(census): `SpecialItemType` **products** — a negative id in a
            // `<production>`. The dist has none: every negative id in the whole
            // multisell tree is an `<ingredient>`, all ten of them `-200`
            // (clan reputation), which *is* handled (`check_ingredients`).
            // Refusing here keeps a hand-added list from silently granting
            // nothing.
            warn!(
                "Multisell: list {} has an unported special product {}.",
                list_id, product.id
            );
            return false;
        }
        if world.data.item_data.get(product.id).is_none() {
            world.objects.remove_component::<ActiveMultisell>(&player);
            return false;
        }
        let count = mul(product_count(product.count, prod_mult), amount);
        let Some(count) = count.filter(|&c| (1..=i32::MAX as i64).contains(&c)) else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            return false;
        };
        let template_weight = world
            .data
            .item_data
            .get(product.id)
            .map_or(0, |t| i64::from(t.weight));
        let stackable = world
            .data
            .item_data
            .get(product.id)
            .is_some_and(|t| t.is_stackable);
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
            return false;
        }
        if slots > 0 && !crate::game_loop::stats::weight::validate_capacity(world, player, slots) {
            send_sm(world, client_id, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
            return false;
        }
        // SKIP(census): chance multisell, where Java grants **one** product
        // drawn by weight instead of all of them. Censused across all 104
        // lists: only two entries are non-degenerate (3426201, 3426202), both
        // `isChanceMultisell="true"`, both owned by NPC 34262 (the HappyHours
        // Sibi Manager) — which has no spawn row anywhere in the dist and no
        // ported script, so neither list can be opened. Every other
        // chance-bearing entry declares a single product at `chance="100"`,
        // where "pick one at random" and "grant them all" are the same thing.
    }
    true
}

/// Sum the ingredients (Java `summedIngredients`). Java checks the
/// bare `ingredient.getCount() * _amount` here and only meets the list
/// multiplier and the tax when it takes the items, so an exchange could
/// fail half way with ingredients already gone; the counts checked here
/// are the ones taken. `None` when a count overflows (answered).
fn sum_ingredients(
    world: &mut World,
    client_id: u32,
    entry: &MultisellEntry,
    ing_mult: f64,
    tax_rate: f64,
    amount: i64,
) -> Option<Vec<IngredientLine>> {
    let mut lines: Vec<IngredientLine> = Vec::new();
    for ing in &entry.ingredients {
        // The tax rides on the adena ingredient only; `SpecialItemType`
        // ingredients (a negative id) are not items and carry none.
        let Some(total) = mul(
            ingredient_count(ing.id, ing.count, ing_mult, tax_rate),
            amount,
        ) else {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
                &[],
            );
            return None;
        };
        let enchant_level = i32::from(ing.enchant_level).max(0);
        let consumed = if ing.maintain { 0 } else { total };
        if let Some(line) = lines
            .iter_mut()
            .find(|l| l.id == ing.id && l.enchant_level == enchant_level)
        {
            line.required = line.required.saturating_add(total);
            line.consumed = line.consumed.saturating_add(consumed);
        } else {
            lines.push(IngredientLine {
                id: ing.id,
                enchant_level,
                required: total,
                consumed,
            });
        }
    }
    Some(lines)
}

/// Check the player holds every summed ingredient line: the special ones
/// (clan reputation), the enchanted ones at their exact level, and the rest
/// counted from the usable copies. Answers the first shortfall and returns
/// `false`.
fn check_ingredients(
    world: &mut World,
    client_id: u32,
    player: i32,
    lines: &[IngredientLine],
    maintain_enchantment: bool,
) -> bool {
    for line in lines {
        // `SpecialItemType` ingredients — a negative id. Clan reputation is
        // the only one the dist uses (10 entries, all on the Clan Traders'
        // list 1235, both of whose NPCs spawn), so it is the only one
        // implemented; the rest refuse rather than trade for nothing. Only
        // checked here: it is deducted with the other ingredients, once
        // every check has passed.
        if line.id < 0 {
            if !check_special_ingredient(world, client_id, player, line.id, line.required) {
                return false;
            }
            continue;
        }
        // An enchanted ingredient: `getAllItemsByItemId(id, enchantLevel)`,
        // the copies at exactly that level, worn ones included. (Java's
        // `>=` test over that result never widens it.) Java compares the
        // bare ingredient count whatever the amount; here it is the count
        // taken.
        if line.enchant_level > 0 {
            let found = enchanted_instances(world, player, line.id, line.enchant_level).len();
            if (found as i64) < line.required {
                let name = world
                    .data
                    .item_data
                    .get(line.id)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                send_sm(
                    world,
                    client_id,
                    YOU_NEED_A_N_S1,
                    &[SmParam::Text(format!("+{} {name}", line.enchant_level))],
                );
                return false;
            }
            continue;
        }
        // `getInventoryItemCount(id, maintainEnchantment ? -1 : 0, false)`:
        // worn copies never count, and unless the list maintains enchantment
        // only +0 ones do.
        if usable_count(world, player, line.id, maintain_enchantment) < line.required {
            send_sm(
                world,
                client_id,
                sm_ids::YOU_NEED_S2_S1_S,
                &[SmParam::ItemName(line.id), SmParam::Long(line.required)],
            );
            return false;
        }
    }
    true
}

/// Take every consumed ingredient line — the paired instance by object id,
/// an enchanted line's copies at its level, the rest from the usable copies —
/// then refresh whatever the removal unequipped. Returns the inventory
/// changes and the equipable ingredient a `maintainEnchantment` list carries
/// onto the product.
fn take_ingredients(
    world: &mut World,
    client_id: u32,
    player: i32,
    lines: &[IngredientLine],
    paired_object_id: i32,
    maintain_enchantment: bool,
) -> (Vec<ItemChange>, Option<ItemInstance>) {
    let paired_item_id = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(paired_object_id))
        .map_or(0, |it| it.item_id);

    // Java consumes ingredients through `destroyItem`, whose `Inventory.removeItem`
    // override unequips whatever it takes out — dropping the item's bonuses,
    // recalculating stats and pushing `ExUserInfoEquipSlot`. Only an enchanted
    // ingredient can still be a worn copy here (see `usable_instances`).
    let equipped_before = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| inv.equipped_object_ids())
        .unwrap_or_default();

    let mut changes: Vec<ItemChange> = Vec::new();
    // Java's `itemEnchantment` once the ingredients are taken: the consumed
    // equipable ingredient whose enchant, augmentation and attributes a
    // `maintainEnchantment` list carries onto the product — on any such list,
    // not only an inventory-only one. Java comments "will only consider first
    // equipable ingredient" but lets every later one overwrite it; the first
    // is kept here.
    let mut carried: Option<ItemInstance> = None;
    // `itemEnchantmentProcessed`: false while a paired instance is still to
    // be taken.
    let mut paired_taken = paired_object_id == 0;
    for line in lines {
        if line.consumed == 0 {
            continue;
        }
        if line.id < 0 {
            take_special_ingredient(world, client_id, player, line.id, line.consumed);
            continue;
        }
        // The instances this line takes from, in inventory order.
        let sources: Vec<ItemInstance> = if line.enchant_level > 0 {
            paired_taken = true;
            enchanted_instances(world, player, line.id, line.enchant_level)
        } else if !paired_taken && line.id == paired_item_id {
            // The line naming the paired item destroys *that* instance.
            paired_taken = true;
            world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.by_object_id(paired_object_id).copied())
                .into_iter()
                .collect()
        } else {
            // Java bug, fixed: `destroyItemByItemId` takes the first copy of
            // the id, worn or enchanted, although `check_ingredients` counted
            // neither. The copies counted are the ones taken.
            usable_instances(world, player, line.id, maintain_enchantment)
        };
        let mut remaining = line.consumed;
        let mut first_taken: Option<ItemInstance> = None;
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
            for src in &sources {
                if remaining <= 0 {
                    break;
                }
                let take = src.count.min(remaining);
                if let Some(change) = inv.remove_by_object_id(src.object_id, take) {
                    changes.push(change);
                    remaining -= take;
                    if first_taken.is_none() {
                        first_taken = Some(*src);
                    }
                }
            }
        }
        if paired_taken
            && carried.is_none()
            && let Some(src) = first_taken
            && world
                .data
                .item_data
                .get(src.item_id)
                .is_some_and(|t| t.is_equipable())
        {
            carried = Some(src);
        }
    }
    // One refresh for the whole exchange rather than one per ingredient line.
    let unequipped = crate::game_loop::items::unequipped_by_removal(&equipped_before, &changes);
    crate::game_loop::items::finish_equipped_item_destroyed(world, client_id, player, &unequipped);
    (changes, carried)
}

/// Java `maintainEnchantment`: copy the consumed equipable `src`'s enchant,
/// attributes, augmentation and soul crystal options onto every instance the
/// product added.
///
/// J, fixed on purpose: Java gives the product the soul crystal options the
/// **client echoed**, so a request that names extra ones is handed crystals
/// nobody paid for. They come from the consumed item here.
fn carry_enchantment(
    world: &mut World,
    player: i32,
    product_id: i32,
    src: ItemInstance,
    added: &[i32],
) {
    // The consumed item's attributes, in `writeItemElemental` order.
    let a = world
        .data
        .item_data
        .get(src.item_id)
        .map_or([0; 8], |t| network::enter_world::item_elementals(&src, t));
    for oid in added {
        let product_weapon = world
            .data
            .item_data
            .get(product_id)
            .is_some_and(|t| t.kind == data::item_data::kinds::ItemKind::Weapon);
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
            inv.set_item_enchant(*oid, src.enchant_level);
            // A weapon takes the attack attribute, anything else each
            // defence above 0.
            if let Some(held) = inv.attributes_mut(*oid) {
                if product_weapon {
                    if a[1] > 0
                        && let Some(el) = data::model::stats::Element::from_index(a[0].into())
                    {
                        held.set(el, a[1].into());
                    }
                } else {
                    for el in data::model::stats::Element::ALL {
                        if a[2 + el.index()] > 0 {
                            held.set(el, a[2 + el.index()].into());
                        }
                    }
                }
            }
            if src.augment_option1 != 0 || src.augment_option2 != 0 {
                inv.set_augmentation(
                    *oid,
                    src.augment_mineral,
                    src.augment_option1,
                    src.augment_option2,
                );
            }
        }
        // `addSpecialAbility` for each option, within the product's own slots.
        let regular = src.ensoul_options.iter().filter(|&&id| id != 0);
        for (position, &option_id) in regular.enumerate() {
            ensoul::add_special_ability(world, player, *oid, option_id, position, 1);
        }
        if src.ensoul_special_option != 0 {
            ensoul::add_special_ability(world, player, *oid, src.ensoul_special_option, 0, 2);
        }
    }
}

/// The copies of `item_id` at exactly `enchant_level`, worn ones included —
/// Java `PlayerInventory.getAllItemsByItemId(itemId, enchantment)`, what an
/// enchanted ingredient is counted against and taken from.
fn enchanted_instances(
    world: &World,
    player: i32,
    item_id: i32,
    enchant_level: i32,
) -> Vec<ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| it.item_id == item_id && it.enchant_level == enchant_level)
                .copied()
                .collect()
        })
        .unwrap_or_default()
}

/// The copies of `item_id` a plain ingredient may be paid with — the filter
/// of Java `getInventoryItemCount(itemId, enchantLevel, includeEquipped =
/// false)`: not worn, and +0 unless `any_enchant` (a `maintainEnchantment`
/// list passes -1, any level).
fn usable_instances(
    world: &World,
    player: i32,
    item_id: i32,
    any_enchant: bool,
) -> Vec<ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| {
                    it.item_id == item_id
                        && (any_enchant || it.enchant_level == 0)
                        && inv.paperdoll_slot_of(it.object_id).is_none()
                })
                .copied()
                .collect()
        })
        .unwrap_or_default()
}

/// Java `getInventoryItemCount(itemId, enchantLevel, false)` over
/// [`usable_instances`]: a stackable answers with its stack's count, anything
/// else with the number of copies.
fn usable_count(world: &World, player: i32, item_id: i32, any_enchant: bool) -> i64 {
    let usable = usable_instances(world, player, item_id, any_enchant);
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    if stackable {
        usable.first().map_or(0, |it| it.count)
    } else {
        usable.len() as i64
    }
}

/// `MultiSellChoose.checkIngredients`' special-item leg: whether the player
/// can pay `total` of a `SpecialItemType` ingredient. Nothing is deducted
/// here — Java checks every ingredient first and takes them afterwards
/// ([`take_special_ingredient`]), so a refusal further down the list costs
/// nothing.
///
/// Only clan reputation is implemented, because it is the only special
/// ingredient in the dist — the other four (`PC_CAFE_POINTS`, `FAME`,
/// `FIELD_CYCLE_POINTS`, `RAIDBOSS_POINTS`) appear in no list. An unknown one
/// refuses, matching Java's `default` branch, rather than trading for free.
fn check_special_ingredient(
    world: &World,
    client_id: u32,
    player: i32,
    ingredient_id: i32,
    total: i64,
) -> bool {
    if ingredient_id != CLAN_REPUTATION {
        warn!("Multisell: unimplemented special ingredient {ingredient_id}.",);
        return false;
    }
    let (clan_id, is_leader) = world
        .objects
        .get_component::<data::model::Player>(&player)
        .map(|p| (p.clan_id, p.clan_id != 0 && p.clan_leader))
        .unwrap_or((0, false));
    if clan_id == 0 {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION,
            &[],
        );
        return false;
    }
    // Java checks leadership *after* membership and before the balance, and
    // the order shows: a non-leader in a poor clan is told they are not the
    // leader, not that the clan is broke.
    if !is_leader {
        send_sm(
            world,
            client_id,
            sm_ids::ONLY_THE_CLAN_LEADER_IS_ENABLED,
            &[],
        );
        return false;
    }
    if world
        .clans
        .get(&clan_id)
        .is_none_or(|c| (c.reputation_score as i64) < total)
    {
        send_sm(
            world,
            client_id,
            sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW,
            &[],
        );
        return false;
    }
    true
}

/// The "take special item" leg of `MultiSellChoose`'s ingredient loop:
/// `clan.takeReputationScore(totalCount)` and its message, once every check
/// has passed.
fn take_special_ingredient(
    world: &mut World,
    client_id: u32,
    player: i32,
    ingredient_id: i32,
    total: i64,
) {
    if ingredient_id != CLAN_REPUTATION {
        return;
    }
    let clan_id = world
        .objects
        .get_component::<data::model::Player>(&player)
        .map_or(0, |p| p.clan_id);
    if clan_id == 0 {
        return;
    }
    crate::game_loop::clans::add_clan_reputation(world, clan_id, -(total as i32));
    send_sm(
        world,
        client_id,
        sm_ids::S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION,
        &[SmParam::Long(total)],
    );
}

/// `PreparedMultisellListHolder.getIngredientCount` — the castle tax rides on
/// the adena ingredient only. `tax_rate` has already been zeroed for a list
/// that doesn't apply taxes.
fn ingredient_count(item_id: i32, count: i64, multiplier: f64, tax_rate: f64) -> i64 {
    if item_id == data::item_data::ADENA_ID {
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
