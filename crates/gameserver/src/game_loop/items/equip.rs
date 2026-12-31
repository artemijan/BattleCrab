use super::{held_item, use_etc_item};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_any_to_player, send_to_client};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::inventory::Inventory;
/// While casting or swinging, the equip is queued rather than dropped, and no
/// packet is sent.
pub(crate) fn use_equipable_item(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
) {
    use data::model::components::combat::{AttackState, Casting, PendingEquip};

    let is_equipable = {
        let Some((_, template)) = held_item(world, object_id, item_object_id) else {
            return;
        };
        template.is_worn_by_use()
    };
    if !is_equipable {
        use_etc_item(world, client_id, object_id, item_object_id);
        return;
    }
    if crate::game_loop::items::enchant::over_enchant_on_use(world, object_id, item_object_id) {
        return;
    }

    let mid_swing = world
        .objects
        .get_component::<AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if mid_swing || world.objects.has_component::<Casting>(&object_id) {
        world
            .objects
            .add_components(&object_id, PendingEquip { item_object_id });
        return;
    }
    use_equippable_item_now(world, client_id, object_id, item_object_id);
}

/// Does no busy or over-enchant check.
pub(crate) fn use_equippable_item_now(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
) {
    let open = open_slots(world, object_id);
    let old_inventory_limit = crate::game_loop::stats::weight::inventory_limit(world, object_id);
    let Some((item_id, enchant, is_agathion, first_agathion_worn)) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            let item = inv.by_object_id(item_object_id)?;
            let t = world.data.item_data.get(item.item_id)?;
            Some((
                item.item_id,
                item.enchant_level,
                t.body_part == data::item_data::SLOT_AGATHION,
                inv.paperdoll_item(data::model::inventory::PaperdollSlot::Agathion1)
                    .is_some(),
            ))
        })
    else {
        return;
    };
    let refused = !may_equip(world, object_id, item_id);
    let catalog = &world.data.item_data;
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&object_id) else {
        return;
    };

    // Unequip by the slot the item occupies: the template's body part is a
    // combined mask for rings and earrings and would silently do nothing.
    let was_equipped = inventory.paperdoll_slot_of(item_object_id).is_some();
    let changed = if was_equipped {
        inventory.unequip_item(item_object_id)
    } else if refused {
        Vec::new()
    } else {
        inventory.equip_item(catalog, item_object_id, open)
    };
    if was_equipped {
        send_unequip_line(world, client_id, item_id, enchant, is_agathion);
    } else if world
        .objects
        .get_component::<Inventory>(&object_id)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_object_id).is_some())
    {
        send_equip_lines(
            world,
            client_id,
            item_id,
            enchant,
            is_agathion,
            first_agathion_worn,
        );
    } else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE,
        );
    }
    finish_equip_change(world, client_id, object_id, &changed);
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(100),
        crate::game_loop::scheduler::ScheduledTask::EquipSlotResend { object_id },
    );
    if crate::game_loop::stats::weight::inventory_limit(world, object_id) != old_inventory_limit
        && let Some(v) = crate::game_loop::character::player_info::player_view(world, object_id)
    {
        let packet = network::enter_world::ex_storage_max_count(
            v.p.race,
            v.p.is_gm(&world.data),
            &world.cfg.character,
            v.mods,
        );
        send_to_client(world, client_id, packet);
    }
    // Only the clicked item pays shadow mana, and only when it went on. Must
    // stay last: at mana 1 it destroys the item and re-enters
    // `finish_equip_change`.
    if !was_equipped
        && world
            .objects
            .get_component::<Inventory>(&object_id)
            .is_some_and(|inv| inv.paperdoll_slot_of(item_object_id).is_some())
    {
        // Read first: at mana 1 the next call destroys the item.
        let body_part = held_item(world, object_id, item_object_id)
            .map_or(data::item_data::SLOT_NONE, |(_, t)| t.body_part);
        crate::game_loop::items::item_mana::on_item_equipped(world, object_id, item_object_id);
        if body_part == data::item_data::SLOT_R_HAND || body_part == data::item_data::SLOT_LR_HAND {
            super::recharge_shots(world, object_id, true, true, false);
        }
    }
}

pub(crate) fn unwear_hero_items_at_restore(
    world: &World,
    chr: &mut data::model::char_data::CharData,
) {
    if world.data.admin.is_gm(chr.access_level) || world.olympiad.is_hero(chr.object_id) {
        return;
    }
    for row in &mut chr.items {
        if row.loc == "PAPERDOLL"
            && world
                .data
                .item_data
                .get(row.item_id)
                .is_some_and(data::item_data::template::ItemTemplate::is_hero_item)
        {
            row.loc = "INVENTORY".to_string();
        }
    }
}

pub(crate) fn may_equip(world: &World, object_id: i32, item_id: i32) -> bool {
    use data::item_data::kinds::{EtcItemType, WeaponType};
    let Some(p) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
    else {
        return true;
    };
    if p.store_type != 0 {
        return false;
    }
    if let Some(t) = world.data.item_data.get(item_id)
        && let Some((weapon_type, weapon)) = world
            .objects
            .get_component::<Inventory>(&object_id)
            .map(|inv| inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand))
            .and_then(|id| {
                Some((
                    world.data.item_data.weapon_type(id),
                    world.data.item_data.get(id)?,
                ))
            })
    {
        let ammunition = match weapon_type {
            WeaponType::Bow => t.etc_item_type == EtcItemType::Arrow,
            WeaponType::Crossbow | WeaponType::TwoHandCrossbow => {
                t.etc_item_type == EtcItemType::Bolt
            }
            _ => false,
        };
        if ammunition && weapon.crystal_type.plus() != t.crystal_type.plus() {
            return false;
        }
    }
    let hero_item = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(data::item_data::template::ItemTemplate::is_hero_item);
    !hero_item || p.is_hero || p.is_gm(&world.data)
}

pub(crate) fn open_slots(world: &World, object_id: i32) -> data::model::inventory::OpenSlots {
    use data::model::components::stats::StatModifiers;
    use data::model::inventory::OpenSlots;

    let entered = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.entered_world);
    match world.objects.get_component::<StatModifiers>(&object_id) {
        Some(mods) => OpenSlots::of_player(entered, mods),
        None => OpenSlots::of_player(entered, &StatModifiers::default()),
    }
}

/// Send order: `ExUserInfoEquipSlot`, `UserInfo`, `InventoryUpdate`. Without
/// `ExUserInfoEquipSlot` new rings and earrings stay invisible on the
/// paperdoll.
pub(crate) fn finish_equip_change(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    changed: &[i32],
) {
    if changed.is_empty() {
        return;
    }
    let unavailable_before = super::conditions::unavailable_in_bag(world, object_id);
    let changed = settle_equip_change(world, client_id, object_id, changed);

    let updates = inventory::modified_changes(world, object_id, &changed);
    inventory::send_inventory_update(world, object_id, &updates);
    refresh_after_paperdoll_change(world, object_id);
    super::conditions::resend_availability(world, object_id, &unavailable_before);
    // No shadow mana is spent here: this also serves refreshes the player did
    // not click.
}

fn settle_equip_change(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    changed: &[i32],
) -> Vec<i32> {
    let mut changed = changed.to_vec();
    changed.extend(take_off_loose_ammunition(world, object_id, &changed));
    changed.extend(load_ammunition(world, object_id, &changed));
    changed.sort_unstable();
    changed.dedup();
    apply_paperdoll_change(world, client_id, object_id, &changed);
    changed
}

/// Like [`unequip_if_worn`] but sends no `InventoryUpdate`: returns the moved
/// object ids for the caller's own.
pub(crate) fn unequip_recording(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_oid: i32,
) -> Vec<i32> {
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map_or_default(|inv| inv.unequip_item(item_oid));
    if changed.is_empty() {
        return changed;
    }
    let changed = settle_equip_change(world, client_id, object_id, &changed);
    refresh_after_paperdoll_change(world, object_id);
    changed
}

/// Call after the move. Ammunition put on in this same move, with no weapon
/// yet, stays.
fn take_off_loose_ammunition(world: &mut World, object_id: i32, changed: &[i32]) -> Vec<i32> {
    use data::item_data::kinds::{EtcItemType, WeaponType};
    use data::model::inventory::PaperdollSlot;

    let World { data, objects, .. } = world;
    let Some(inv) = objects.get_component_mut::<Inventory>(&object_id) else {
        return Vec::new();
    };
    let weapon = data
        .item_data
        .weapon_type(inv.paperdoll_item_id(PaperdollSlot::RHand));
    let loose = inv
        .paperdoll_item(PaperdollSlot::LHand)
        .filter(|i| !changed.contains(&i.object_id))
        .filter(|i| {
            data.item_data
                .get(i.item_id)
                .is_some_and(|t| match t.etc_item_type {
                    EtcItemType::Lure => weapon != WeaponType::FishingRod,
                    EtcItemType::Arrow => weapon != WeaponType::Bow,
                    EtcItemType::Bolt => {
                        !matches!(weapon, WeaponType::Crossbow | WeaponType::TwoHandCrossbow)
                    }
                    _ => false,
                })
        })
        .map(|i| i.object_id);
    match loose {
        Some(ammo) => inv.unequip_item(ammo),
        None => Vec::new(),
    }
}

fn load_ammunition(world: &mut World, object_id: i32, changed: &[i32]) -> Vec<i32> {
    use data::item_data::kinds::{EtcItemType, WeaponType};
    use data::model::inventory::PaperdollSlot;

    let Some(weapon) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.paperdoll_object_id(PaperdollSlot::RHand))
        .filter(|oid| changed.contains(oid))
        .and_then(|oid| crate::game_loop::character::inventory::item_id_of(world, object_id, oid))
    else {
        return Vec::new();
    };
    let kind = match world.data.item_data.weapon_type(weapon) {
        WeaponType::Bow => EtcItemType::Arrow,
        WeaponType::Crossbow | WeaponType::TwoHandCrossbow => EtcItemType::Bolt,
        _ => return Vec::new(),
    };
    crate::game_loop::combat::ranged::equip_ammunition(world, object_id, kind)
        .into_iter()
        .collect()
}

/// Takes the worn item off at the old level and puts it back at the new one, so
/// the equip listeners see both.
pub(crate) fn reequip_at_enchant(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    item_oid: i32,
    level: i32,
) {
    reequip_with(world, client_id, owner_oid, item_oid, |inv| {
        inv.set_item_enchant(item_oid, level);
    });
}

pub(crate) fn reequip_with(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    item_oid: i32,
    change: impl FnOnce(&mut Inventory),
) {
    let open = open_slots(world, owner_oid);
    let allowed = crate::game_loop::character::inventory::item_id_of(world, owner_oid, item_oid)
        .is_some_and(|item_id| may_equip(world, owner_oid, item_id));
    let World { data, objects, .. } = world;
    let Some(inv) = objects.get_component_mut::<Inventory>(&owner_oid) else {
        return;
    };
    let mut changed = inv.unequip_item(item_oid);
    change(inv);
    if allowed {
        changed.extend(inv.equip_item(&data.item_data, item_oid, open));
    }
    finish_equip_change(world, client_id, owner_oid, &changed);
}

/// Safe to call for an item that is not worn.
pub(crate) fn unequip_if_worn(world: &mut World, client_id: u32, object_id: i32, item_oid: i32) {
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map_or_default(|inv| inv.unequip_item(item_oid));
    finish_equip_change(world, client_id, object_id, &changed);
}

/// Option bonuses must be added or removed before stats are recomputed. An id
/// no longer in the bag counts as removed.
fn apply_paperdoll_change(world: &mut World, client_id: u32, object_id: i32, changed: &[i32]) {
    super::item_skills::run_paperdoll_events(world, object_id);
    let mut seen = Vec::with_capacity(changed.len());
    for &item_oid in changed {
        if seen.contains(&item_oid) {
            continue;
        }
        seen.push(item_oid);
        let equipped = world
            .objects
            .get_component::<Inventory>(&object_id)
            .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some());
        if equipped {
            // Clear first, or an item that came off and went back on carries
            // its options twice.
            crate::game_loop::stats::options::remove_item_options(world, object_id, item_oid);
            super::enchant_options::clear(world, object_id, item_oid);
            grant_item_bonuses(world, object_id, item_oid);
            super::agathion::on_equip(world, object_id, item_oid);
        } else {
            drop_item_bonuses(world, object_id, item_oid);
            let item = world
                .objects
                .get_component::<Inventory>(&object_id)
                .and_then(|inv| inv.by_object_id(item_oid))
                .copied();
            // A weapon leaving the hand drops the shot charges. A destroyed
            // item cannot be asked what it was, so an empty right hand answers
            // for it.
            let was_weapon = match &item {
                Some(item) => world
                    .data
                    .item_data
                    .get(item.item_id)
                    .is_some_and(|t| t.kind == data::item_data::kinds::ItemKind::Weapon),
                None => world
                    .objects
                    .get_component::<Inventory>(&object_id)
                    .is_some_and(|inv| {
                        inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand) == 0
                    }),
            };
            if was_weapon
                && let Some(p) = world
                    .objects
                    .get_component_mut::<data::model::Player>(&object_id)
            {
                p.charged_shots = 0;
            }
            if let Some(item) = item {
                super::agathion::on_unequip(world, object_id, &item);
            }
        }
    }
    refresh_equip_state(world, client_id, object_id);
}

pub(crate) fn reload_equipped_items(world: &mut World, client_id: u32, object_id: i32) {
    let worn = super::item_skills::reload_equipped(world, object_id);
    let mut weapon = false;
    for &item_oid in &worn {
        drop_item_bonuses(world, object_id, item_oid);
        grant_item_bonuses(world, object_id, item_oid);
        weapon |= held_item(world, object_id, item_oid)
            .is_some_and(|(_, t)| t.kind == data::item_data::kinds::ItemKind::Weapon);
    }
    if weapon
        && let Some(p) = world
            .objects
            .get_component_mut::<data::model::Player>(&object_id)
    {
        p.charged_shots = 0;
    }
    reload_ammunition(world, object_id);
    refresh_equip_state(world, client_id, object_id);
    refresh_after_paperdoll_change(world, object_id);
}

fn reload_ammunition(world: &mut World, object_id: i32) {
    use data::item_data::kinds::{EtcItemType, WeaponType};
    use data::model::inventory::PaperdollSlot;

    let Some((rhand, lhand)) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| {
            (
                inv.paperdoll_item_id(PaperdollSlot::RHand),
                inv.paperdoll_object_id(PaperdollSlot::LHand),
            )
        })
    else {
        return;
    };
    let kind = match world.data.item_data.weapon_type(rhand) {
        WeaponType::Bow => EtcItemType::Arrow,
        WeaponType::Crossbow | WeaponType::TwoHandCrossbow => EtcItemType::Bolt,
        _ => return,
    };
    if lhand != 0
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&object_id)
    {
        inv.unequip_item(lhand);
    }
    crate::game_loop::combat::ranged::equip_ammunition(world, object_id, kind);
}

fn drop_item_bonuses(world: &mut World, object_id: i32, item_oid: i32) {
    crate::game_loop::stats::options::remove_item_options(world, object_id, item_oid);
    super::enchant_options::clear(world, object_id, item_oid);
    super::ensoul::clear_item(world, object_id, item_oid);
}

/// Nothing at all is granted when the item's grade is above the wearer's
/// expertise.
fn grant_item_bonuses(world: &mut World, object_id: i32, item_oid: i32) {
    if grade_permits_item_skills(world, object_id, item_oid) {
        crate::game_loop::stats::options::apply_item_options(world, object_id, item_oid);
        super::enchant_options::apply(world, object_id, item_oid);
        super::ensoul::apply_item(world, object_id, item_oid);
    }
}

fn grade_permits_item_skills(world: &World, object_id: i32, item_oid: i32) -> bool {
    let grade = held_item(world, object_id, item_oid).map_or(0, |(_, t)| t.crystal_type.level());
    grade <= crate::game_loop::skills::expertise::expertise_level(world, object_id)
}

fn settle_destroyed(
    world: &mut World,
    owner_oid: i32,
    worn_before: &[i32],
    changes: &[data::model::inventory::ItemChange],
) {
    drop_pet_rows_of_destroyed(world, owner_oid, changes);
    let unequipped = unequipped_by_removal(worn_before, changes);
    if !unequipped.is_empty() {
        // An offline owner has no client: the packet halves no-op on id 0, but
        // the stat and option halves must still run.
        let client_id = crate::game_loop::helpers::client_for_player(world, owner_oid).unwrap_or(0);
        finish_equipped_item_destroyed(world, client_id, owner_oid, &unequipped);
    }
}

/// Use instead of `Inventory::remove_item` whenever the item could be worn: it
/// also unequips it and drops its bonuses.
pub(crate) fn destroy_item_by_id(
    world: &mut World,
    owner_oid: i32,
    item_id: i32,
    count: i64,
) -> Vec<data::model::inventory::ItemChange> {
    use data::model::inventory::Inventory;
    let before = world.comp_or(owner_oid, Vec::new(), Inventory::equipped_object_ids);
    let changes = world
        .objects
        .get_component_mut::<Inventory>(&owner_oid)
        .map_or_default(|inv| inv.remove_item(item_id, count));
    settle_destroyed(world, owner_oid, &before, &changes);
    changes
}

fn drop_pet_rows_of_destroyed(
    world: &mut World,
    owner_oid: i32,
    changes: &[data::model::inventory::ItemChange],
) {
    for change in changes {
        let data::model::inventory::ItemChange::Removed(item) = change else {
            continue;
        };
        if !world.data.pet_data.is_pet_collar(item.item_id) {
            continue;
        }
        if let Some(p) = world
            .objects
            .get_component_mut::<data::model::components::summons::PlayerPets>(&owner_oid)
        {
            p.0.remove(&item.object_id);
        }
        let _ = world.db.send(db::DbCommand::DeletePetRow {
            collar_object_id: item.object_id,
        });
    }
}

pub(crate) fn destroy_with_message(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_oid: i32,
    count: i64,
) -> Option<data::model::inventory::ItemChange> {
    let item_id = crate::game_loop::character::inventory::item_id_of(world, player_oid, item_oid)?;
    let Some(change) = destroy_item_by_object_id(world, player_oid, item_oid, count) else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::INCORRECT_ITEM_COUNT_2,
        );
        return None;
    };
    crate::game_loop::character::inventory::send_inventory_update(world, player_oid, &[change]);
    crate::game_loop::character::inventory::send_disappeared(world, client_id, item_id, count);
    Some(change)
}

/// Use where the rule is about one item: destroying by item id also takes every
/// duplicate of that id.
pub(crate) fn destroy_item_by_object_id(
    world: &mut World,
    owner_oid: i32,
    object_id: i32,
    count: i64,
) -> Option<data::model::inventory::ItemChange> {
    use data::model::inventory::Inventory;
    let before = world.comp_or(owner_oid, Vec::new(), Inventory::equipped_object_ids);
    let change = world
        .objects
        .get_component_mut::<Inventory>(&owner_oid)
        .and_then(|inv| inv.remove_by_object_id(object_id, count))?;
    settle_destroyed(world, owner_oid, &before, std::slice::from_ref(&change));
    Some(change)
}

pub(crate) fn refresh_after_paperdoll_change(world: &mut World, object_id: i32) {
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    // Runs last: it re-pumps the conditioned passives itself when the granted
    // set moves.
    crate::game_loop::items::armor_sets::refresh_armor_sets(world, object_id);
}

/// Every path that removes a worn item must call this, before its own
/// `InventoryUpdate`, or the client keeps drawing the item and its bonuses
/// stay.
pub(crate) fn finish_equipped_item_destroyed(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    unequipped: &[data::model::inventory::ItemInstance],
) {
    if unequipped.is_empty() {
        return;
    }
    let cascaded: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or_default(|inv| {
            inv.paperdoll_events()
                .iter()
                .filter(|e| !e.equipped && inv.by_object_id(e.item.object_id).is_some())
                .map(|e| e.item.object_id)
                .collect()
        });
    super::item_skills::run_paperdoll_events(world, object_id);
    // Takes the instances, not ids: the item has left the bag, so its option
    // ids can only be read off the snapshot.
    for it in unequipped {
        crate::game_loop::stats::options::remove_option_ids(
            world,
            object_id,
            &[it.augment_option1, it.augment_option2],
        );
        super::enchant_options::clear(world, object_id, it.object_id);
        super::ensoul::clear_options(world, object_id, &super::ensoul::option_ids(it));
        super::agathion::on_unequip(world, object_id, it);
    }
    apply_paperdoll_change(world, client_id, object_id, &cascaded);
    refresh_after_paperdoll_change(world, object_id);
}

/// `before` must be an [`Inventory::equipped_object_ids`] snapshot taken before
/// the removal.
pub(crate) fn unequipped_by_removal(
    before: &[i32],
    changes: &[data::model::inventory::ItemChange],
) -> Vec<data::model::inventory::ItemInstance> {
    use data::model::inventory::ItemChange;
    changes
        .iter()
        .filter_map(|c| match c {
            ItemChange::Removed(it) if before.contains(&it.object_id) => Some(*it),
            _ => None,
        })
        .collect()
}

/// Any path that changes the paperdoll must call this: `UserInfo` carries no
/// paperdoll item ids, so the client would keep drawing the old item.
pub(crate) fn refresh_equip_state(world: &mut World, client_id: u32, object_id: i32) {
    super::attributes::refresh_gear_elements(world, object_id);
    if let Some((player, base, mods, inventory, mut vitals, mut speeds, mut combat)) =
        world.objects.get_many_mut::<(
            &data::model::Player,
            &data::model::components::stats::BaseStats,
            &data::model::components::stats::StatModifiers,
            &Inventory,
            &mut data::model::components::stats::Vitals,
            &mut data::model::components::stats::Speeds,
            &mut data::model::components::stats::CombatStats,
        )>(&object_id)
    {
        player.recalculate_stats(&world.data, base, mods, inventory, &mut speeds, &mut combat);
        // Max HP/MP item bonuses live in `Vitals`, outside `recalculate_stats`:
        // recompute and clamp here.
        let t = world
            .data
            .player_templates
            .get_or_base(player.class_id, player.base_class_id)
            .cloned()
            .unwrap_or_default();
        vitals.max_hp = data::model::max_vitals::calc_max_hp(
            &world.data,
            &t,
            base,
            player.level,
            Some(inventory),
            mods,
        )
        .to_i32();
        vitals.max_mp = data::model::max_vitals::calc_max_mp(
            &world.data,
            &t,
            base,
            player.level,
            Some(inventory),
            mods,
        )
        .to_i32();
        vitals.cur_hp = vitals.cur_hp.min(f64::from(vitals.max_hp));
        vitals.cur_mp = vitals.cur_mp.min(f64::from(vitals.max_mp));
    }

    let Some(packet) = equip_slot_packet(world, object_id) else {
        return;
    };
    send_to_client(world, client_id, packet);
    crate::game_loop::character::player_info::send_user_info(world, object_id);
}

fn equip_slot_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    Some(network::enter_world::ex_user_info_equip_slot(
        object_id,
        world.comp_opt::<Inventory>(object_id)?,
        &world.data.appearance,
        world.comp_or(object_id, 0, |p: &data::model::Player| p.race),
        None,
    ))
}

pub(crate) fn send_equip_slot_snapshot(world: &World, object_id: i32) {
    send_any_to_player(world, object_id, equip_slot_packet(world, object_id));
}

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct DisarmedWeapon(pub i32);

pub(crate) fn disarm_start(world: &mut World, target: i32) {
    use data::model::inventory::PaperdollSlot;
    let Some(weapon) = world
        .objects
        .get_component::<Inventory>(&target)
        .map(|inv| inv.paperdoll_object_id(PaperdollSlot::RHand))
        .filter(|&oid| oid != 0)
    else {
        return;
    };
    if !world.objects.has_component::<data::model::Player>(&target) {
        return;
    }
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    unequip_if_worn(world, client_id, target, weapon);
    world
        .objects
        .add_components(&target, DisarmedWeapon(weapon));
}

fn put_back_on(
    world: &mut World,
    target: i32,
    item_oid: i32,
) -> Option<data::model::inventory::ItemInstance> {
    let item = inventory::item_copy(world, target, item_oid)?;
    if !may_equip(world, target, item.item_id) {
        return None;
    }
    let open = open_slots(world, target);
    let catalog = &world.data.item_data;
    let bag = world.objects.get_component_mut::<Inventory>(&target)?;
    let changed = bag.equip_item(catalog, item_oid, open);
    let equipped = bag.equipped_object_ids().contains(&item_oid);
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    finish_equip_change(world, client_id, target, &changed);
    equipped.then_some(item)
}

pub(crate) fn disarm_exit(world: &mut World, target: i32) {
    let Some(DisarmedWeapon(weapon)) = world
        .objects
        .get_component::<DisarmedWeapon>(&target)
        .copied()
    else {
        return;
    };
    world.objects.remove_component::<DisarmedWeapon>(&target);
    put_back_on(world, target, weapon);
}

/// Body-part mask: an item cannot be equipped when every bit of its body part
/// is set.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct BlockedItemSlots(pub i64);

pub(crate) fn item_slot_blocked(world: &World, object_id: i32, body_part: i64) -> bool {
    world
        .objects
        .get_component::<BlockedItemSlots>(&object_id)
        .is_some_and(|b| b.0 & body_part == body_part)
}

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct DisarmoredItem(pub i32);

pub(crate) fn disarmor_start(world: &mut World, target: i32, slot: i64) {
    if !world.objects.has_component::<data::model::Player>(&target) {
        return;
    }
    let Some(changed) = world
        .objects
        .get_component_mut::<Inventory>(&target)
        .map(|inv| inv.unequip_body_part(slot))
    else {
        return;
    };
    let Some(&first) = changed.first() else {
        return;
    };
    let (item_id, enchant) = world
        .objects
        .get_component::<Inventory>(&target)
        .and_then(|inv| inv.by_object_id(first))
        .map_or((0, 0), |i| (i.item_id, i.enchant_level));
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    finish_equip_change(world, client_id, target, &changed);
    send_equip_line(world, client_id, item_id, enchant, false);
    let blocked = world
        .objects
        .get_component::<BlockedItemSlots>(&target)
        .map_or(0, |b| b.0);
    world.objects.add_components(
        &target,
        (BlockedItemSlots(blocked | slot), DisarmoredItem(first)),
    );
}

pub(crate) fn disarmor_exit(world: &mut World, target: i32, slot: i64) {
    let Some(DisarmoredItem(item)) = world
        .objects
        .get_component::<DisarmoredItem>(&target)
        .copied()
    else {
        return;
    };
    world.objects.remove_component::<DisarmoredItem>(&target);
    if let Some(b) = world.objects.get_component_mut::<BlockedItemSlots>(&target) {
        b.0 &= !slot;
    }
    if let Some(worn) = put_back_on(world, target, item) {
        let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
        send_equip_line(world, client_id, worn.item_id, worn.enchant_level, true);
    }
}

pub(crate) fn send_equip_line(
    world: &mut World,
    client_id: u32,
    item_id: i32,
    enchant: i32,
    equipped: bool,
) {
    use network::server_packets::{SmParam, sm_ids};
    let (enchanted_sm, plain_sm) = if equipped {
        (sm_ids::EQUIPPED_S1_S2, sm_ids::EQUIPPED_S1)
    } else {
        (
            sm_ids::S1_S2_HAS_BEEN_UNEQUIPPED,
            sm_ids::S1_HAS_BEEN_UNEQUIPPED,
        )
    };
    if enchant > 0 {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            enchanted_sm,
            &[SmParam::Int(enchant), SmParam::ItemName(item_id)],
        );
    } else {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            plain_sm,
            &[SmParam::ItemName(item_id)],
        );
    }
}

fn send_unequip_line(
    world: &mut World,
    client_id: u32,
    item_id: i32,
    enchant: i32,
    is_agathion: bool,
) {
    use network::server_packets::{SmParam, sm_ids};
    if !is_agathion {
        send_equip_line(world, client_id, item_id, enchant, false);
        return;
    }
    if enchant > 0 {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_S2_S_POWER_WAS_SEALED,
            &[SmParam::Int(enchant), SmParam::ItemName(item_id)],
        );
    } else {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_S_POWER_WAS_SEALED,
            &[SmParam::ItemName(item_id)],
        );
    }
}

fn send_equip_lines(
    world: &mut World,
    client_id: u32,
    item_id: i32,
    enchant: i32,
    is_agathion: bool,
    first_agathion_worn: bool,
) {
    use network::server_packets::{SmParam, sm_ids};
    if !is_agathion {
        send_equip_line(world, client_id, item_id, enchant, true);
        return;
    }
    let (ability, summoned) = match (enchant > 0, first_agathion_worn) {
        (true, true) => (
            sm_ids::ONLY_S1_S2_S_UNIQUE_ABILITY_BECOMES_ACTIVE,
            sm_ids::S1_S2_WAS_SUMMONED_AS_A_SECONDARY_AGATHION,
        ),
        (true, false) => (
            sm_ids::S1_S2_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES,
            sm_ids::S1_S2_WAS_SUMMONED_AS_A_PRIMARY_AGATHION,
        ),
        (false, true) => (
            sm_ids::ONLY_S1_S_UNIQUE_ABILITY_BECOMES_ACTIVE,
            sm_ids::S1_WAS_SUMMONED_AS_A_SECONDARY_AGATHION,
        ),
        (false, false) => (
            sm_ids::S1_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES,
            sm_ids::S1_WAS_SUMMONED_AS_A_PRIMARY_AGATHION,
        ),
    };
    let enchanted = [SmParam::Int(enchant), SmParam::ItemName(item_id)];
    let plain = [SmParam::ItemName(item_id)];
    let params: &[SmParam] = if enchant > 0 { &enchanted } else { &plain };
    for sm in [ability, summoned] {
        crate::game_loop::helpers::send_sm_to_client(world, client_id, sm, params);
    }
}

pub(crate) fn convert_weapon(world: &mut World, target: i32) {
    use data::item_data::kinds::ItemKind;
    use data::model::inventory::PaperdollSlot;
    if !world.objects.has_component::<data::model::Player>(&target)
        || crate::game_loop::helpers::is_alike_dead(world, target)
        || crate::game_loop::helpers::has_item_request(world, target)
    {
        return;
    }
    let Some(inv) = world.objects.get_component::<Inventory>(&target) else {
        return;
    };
    let Some(active) = world
        .data
        .item_data
        .get(inv.paperdoll_item_id(PaperdollSlot::RHand))
        .filter(|t| t.kind == ItemKind::Weapon)
    else {
        return;
    };
    let new_item_id = active.change_weapon_id;
    let Some(wpn) = inv
        .paperdoll_item(PaperdollSlot::RHand)
        .or_else(|| inv.paperdoll_item(PaperdollSlot::LHand))
        .copied()
    else {
        return;
    };
    if inv.is_augmented(wpn.object_id) || new_item_id == 0 || new_item_id == -1 {
        return;
    }
    let Some(body_part) = world.data.item_data.get(wpn.item_id).map(|t| t.body_part) else {
        return;
    };
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    let unequipped = world
        .objects
        .get_component_mut::<Inventory>(&target)
        .map_or_default(|inv| inv.unequip_body_part(body_part));
    finish_equip_change(world, client_id, target, &unequipped);
    if unequipped.is_empty() {
        return;
    }
    let mut weapons = 0;
    for &oid in &unequipped {
        let Some(item) = inventory::item_copy(world, target, oid) else {
            continue;
        };
        if world
            .data
            .item_data
            .get(item.item_id)
            .is_some_and(|t| t.kind == ItemKind::Weapon)
        {
            weapons += 1;
            send_equip_line(world, client_id, item.item_id, item.enchant_level, false);
        }
    }
    if weapons == 0 {
        return;
    }
    let elemental = world
        .data
        .item_data
        .get(wpn.item_id)
        .filter(|_| !wpn.attributes.is_empty())
        .and_then(|t| data::model::attributes::attack_attribute(&wpn, t));
    let Some(removed) = destroy_item_by_object_id(world, target, wpn.object_id, 1) else {
        return;
    };
    let Some(added) = inventory::add_inventory_item_tracked(world, target, new_item_id, 1) else {
        return;
    };
    let Some(&(new_oid, _)) = added.first() else {
        return;
    };
    let open = open_slots(world, target);
    let catalog = &world.data.item_data;
    let changed = match world.objects.get_component_mut::<Inventory>(&target) {
        Some(inv) => {
            if let Some((el, value)) = elemental
                && let Some(a) = inv.attributes_mut(new_oid)
            {
                a.set(el, value);
            }
            inv.set_item_enchant(new_oid, wpn.enchant_level);
            inv.equip_item(catalog, new_oid, open)
        }
        None => return,
    };
    send_equip_line(world, client_id, new_item_id, wpn.enchant_level, true);
    let mut updates = vec![removed];
    updates.extend(inventory::added_changes(world, target, &added));
    inventory::send_inventory_update(world, target, &updates);
    apply_paperdoll_change(world, client_id, target, &changed);
}
