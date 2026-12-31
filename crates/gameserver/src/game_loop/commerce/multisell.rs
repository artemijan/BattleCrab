use crate::game_loop::helpers::send_to_client;
use commons::number::ToNumber;
use data::item_data::template::ItemTemplate;
use data::model::npc::Npc;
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

const CLAN_REPUTATION: i32 = -200;

/// `required` is what the player must hold, kept (`maintainIngredient`)
/// ingredients included; `consumed` is what the exchange takes.
struct IngredientLine {
    id: i32,
    enchant_level: i32,
    required: i64,
    consumed: i64,
}

pub(crate) fn separate_and_send(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: Option<i32>,
    list_id: i32,
    inventory_only: bool,
) {
    let template_id = npc_oid.map(|oid| world.comp_or(oid, 0, |n: &Npc| n.npc_id));
    // The tax rate is captured when the window opens and reused for the
    // exchange, so the quoted price holds.
    let tax_rate = npc_oid.map_or(0.0, |oid| {
        crate::game_loop::siege::treasury::npc_tax_rate(world, oid)
    });
    let Some(list) = world.data.multisells.get(list_id) else {
        warn!("Multisell: list {list_id} not found (player {player}).");
        return;
    };

    // A list without the `-1` sentinel is restricted to its `<npcs>`
    // allow-list; a GM is told so and gets it anyway.
    let restricted = match template_id {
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
                "Multisell: list {list_id} is not allowed from npc {template_id:?} (player {player}).",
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

fn inventory_rows(world: &World, player: i32, list: &MultisellList) -> Vec<PreparedRow> {
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for item in inv.items() {
        let Some(template) = world
            .data
            .item_data
            .get(item.item_id)
            .filter(|t| t.is_weapon_or_armor())
        else {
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

/// The stand-in enchantment is display only: the exchange neither checks it nor
/// carries it onto the product.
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

fn refuse_forged(world: &mut World, client_id: u32, player: i32, detail: &str) {
    crate::game_loop::client::dispatch::report_refused(world, client_id, "multisell", detail);
    world.objects.remove_component::<ActiveMultisell>(&player);
}

pub(crate) fn handle_multi_sell_choose(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::MultiSellChoose::read(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };

    if pkt.amount < 1 || pkt.amount > world.cfg.general.multisell_amount_limit {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
            &[],
        );
        return;
    }

    let active = world
        .objects
        .get_component::<ActiveMultisell>(&player)
        .cloned();
    let Some(active) = active.filter(|a| a.list_id == pkt.list_id) else {
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };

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

    let ensoul = &world.data.ensoul;
    if pkt
        .ensoul_options
        .iter()
        .chain(&pkt.ensoul_special_options)
        .any(|&id| ensoul.option(id).is_none())
    {
        return refuse_forged(
            world,
            client_id,
            player,
            &format!(
                "Multisell: player {player} requested list {} entry {} with invalid soul crystal options.",
                pkt.list_id, pkt.entry_id
            ),
        );
    }

    // `entry_id` is 1-based and indexes the rows the window displayed, not the
    // list's entries.
    let row = usize::try_from(i64::from(pkt.entry_id) - 1)
        .ok()
        .and_then(|at| active.rows.get(at));
    let Some(&row) = row else {
        warn!(
            "Multisell: player {player} chose out-of-range entry {} in list {}.",
            pkt.entry_id, pkt.list_id
        );
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };
    let Some((list, entry)) = world
        .data
        .multisells
        .get(active.list_id)
        .and_then(|l| Some((l, l.entries.get(row.entry_index)?)))
    else {
        world.objects.remove_component::<ActiveMultisell>(&player);
        return;
    };
    let entry: MultisellEntry = entry.clone();
    let (ing_mult, prod_mult) = (list.ingredient_multiplier, list.product_multiplier);
    let (apply_taxes, maintain_enchantment) = (list.apply_taxes, list.maintain_enchantment);
    let tax_rate = if apply_taxes { active.tax_rate } else { 0.0 };

    // The client must echo the row item's stats. Soul crystal options need only
    // be among those echoed, since the product takes the item's own.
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
        return refuse_forged(
            world,
            client_id,
            player,
            &format!(
                "Multisell: player {player} sent mismatched item stats for list {} entry {}.",
                pkt.list_id, pkt.entry_id
            ),
        );
    }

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

    if row.item_object_id != 0
        && world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(row.item_object_id))
            .is_none()
    {
        let paired_id = entry
            .ingredients
            .iter()
            .map(|ing| ing.id)
            .find(|&id| world.item_is(id, ItemTemplate::is_weapon_or_armor));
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
        // After the carry-over, so the product's own enchant level wins.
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
        let enchanted = added
            .first()
            .and_then(added_instance)
            .map_or(0, |it| it.enchant_level);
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
            sp::ex_multi_sell_result(true, 0, stack_count.to_i32()),
        );
    }

    inventory::send_inventory_update(world, player, &changes);

    if active.npc_oid != 0 && tax_rate > 0.0 {
        let tax_paid: i64 = entry
            .ingredients
            .iter()
            .filter(|ing| ing.id == data::item_data::ADENA_ID)
            .map(|ing| {
                (ing.count.to_f64() * ing_mult * tax_rate)
                    .round()
                    .to_i64()
                    .saturating_mul(pkt.amount)
            })
            .sum();
        crate::game_loop::siege::treasury::handle_tax_payment(world, active.npc_oid, tax_paid);
    }

    // Only an inventory-only window pairs its rows with an item, so the chosen
    // row tells which kind this was.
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

/// Weight and slots are checked after each product. A slot counts once per
/// product entry, not per count, and GMs get no exemption.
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
        let Some(count) = count.filter(|&c| (1..=i64::from(i32::MAX)).contains(&c)) else {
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
    }
    true
}

/// The counts checked must include multiplier and tax, the same ones taken, or
/// an exchange fails half way with ingredients gone.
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

fn check_ingredients(
    world: &mut World,
    client_id: u32,
    player: i32,
    lines: &[IngredientLine],
    maintain_enchantment: bool,
) -> bool {
    for line in lines {
        // Only checked here: it is deducted with the other ingredients, once
        // every check has passed.
        if line.id < 0 {
            if !check_special_ingredient(world, client_id, player, line.id, line.required) {
                return false;
            }
            continue;
        }
        // Enchanted ingredients are counted at exactly that level, worn copies
        // included.
        if line.enchant_level > 0 {
            let found = enchanted_instances(world, player, line.id, line.enchant_level).len();
            if found.to_i64() < line.required {
                let name = world
                    .data
                    .item_data
                    .get(line.id)
                    .map_or_default(|t| t.name.clone());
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
        // Worn copies never count, and only +0 ones do unless the list
        // maintains enchantment.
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

    // A consumed worn copy must be unequipped, with stats and paperdoll
    // refreshed.
    let equipped_before = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or_default(data::model::inventory::Inventory::equipped_object_ids);

    let mut changes: Vec<ItemChange> = Vec::new();
    // The first consumed equipable is the one carried onto the product.
    let mut carried: Option<ItemInstance> = None;
    let mut paired_taken = paired_object_id == 0;
    for line in lines {
        if line.consumed == 0 {
            continue;
        }
        if line.id < 0 {
            take_special_ingredient(world, client_id, player, line.id, line.consumed);
            continue;
        }
        let sources: Vec<ItemInstance> = if line.enchant_level > 0 {
            paired_taken = true;
            enchanted_instances(world, player, line.id, line.enchant_level)
        } else if !paired_taken && line.id == paired_item_id {
            paired_taken = true;
            world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.by_object_id(paired_object_id).copied())
                .into_iter()
                .collect()
        } else {
            // Take only copies that `check_ingredients` counted, never a worn
            // or enchanted one.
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
                .is_some_and(data::item_data::template::ItemTemplate::is_equipable)
        {
            carried = Some(src);
        }
    }
    let unequipped = crate::game_loop::items::unequipped_by_removal(&equipped_before, &changes);
    crate::game_loop::items::finish_equipped_item_destroyed(world, client_id, player, &unequipped);
    (changes, carried)
}

/// Soul crystal options come from the consumed item, never from the client's
/// echo, which could name ones nobody paid for.
fn carry_enchantment(
    world: &mut World,
    player: i32,
    product_id: i32,
    src: ItemInstance,
    added: &[i32],
) {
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
        let regular = src.ensoul_options.iter().filter(|&&id| id != 0);
        for (position, &option_id) in regular.enumerate() {
            ensoul::add_special_ability(world, player, *oid, option_id, position, 1);
        }
        if src.ensoul_special_option != 0 {
            ensoul::add_special_ability(world, player, *oid, src.ensoul_special_option, 0, 2);
        }
    }
}

fn enchanted_instances(
    world: &World,
    player: i32,
    item_id: i32,
    enchant_level: i32,
) -> Vec<ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map_or_default(|inv| {
            inv.items()
                .iter()
                .filter(|it| it.item_id == item_id && it.enchant_level == enchant_level)
                .copied()
                .collect()
        })
}

fn usable_instances(
    world: &World,
    player: i32,
    item_id: i32,
    any_enchant: bool,
) -> Vec<ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map_or_default(|inv| {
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
}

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
        usable.len().to_i64()
    }
}

/// Nothing is deducted here. An unknown special ingredient refuses rather than
/// trade for free.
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
        .map_or((0, false), |p| (p.clan_id, p.clan_id != 0 && p.clan_leader));
    if clan_id == 0 {
        send_sm(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION,
            &[],
        );
        return false;
    }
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
        .is_none_or(|c| i64::from(c.reputation_score) < total)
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
    crate::game_loop::clans::add_clan_reputation(world, clan_id, -total.to_i32());
    send_sm(
        world,
        client_id,
        sm_ids::S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION,
        &[SmParam::Long(total)],
    );
}

fn ingredient_count(item_id: i32, count: i64, multiplier: f64, tax_rate: f64) -> i64 {
    if item_id == data::item_data::ADENA_ID {
        (count.to_f64() * multiplier * (1.0 + tax_rate))
            .round()
            .to_i64()
    } else {
        (count.to_f64() * multiplier).round().to_i64()
    }
}

fn product_count(count: i64, multiplier: f64) -> i64 {
    (count.to_f64() * multiplier).round().to_i64()
}

fn mul(a: i64, b: i64) -> Option<i64> {
    a.checked_mul(b)
}
