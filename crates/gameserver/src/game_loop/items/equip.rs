//! The equip/paperdoll lifecycle: equip clicks, unequip, slot displacement
//! refresh and equipped-item destruction.

use super::use_etc_item;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_client;
use crate::model::inventory::Inventory;
use crate::world::World;
/// The equipable branch of `UseItem.runImpl`, entered from the packet handler
/// and from the queued replay (`run_queued_action`): while busy, Java defers
/// the equip instead of dropping it — to cast end via
/// `setNextAction(NextAction(EVT_FINISH_CASTING, …))`, to swing end via a
/// schedule at `attackEndTime` — sending no packet either way. Non-equipable
/// items never get queued this way (dispatched to `use_etc_item` immediately,
/// same as Java's else-branch which has no busy check).
pub(crate) fn use_equipable_item(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
) {
    use crate::model::components::combat::{AttackState, Casting, PendingEquip};

    let is_equipable = {
        let catalog = &world.data.item_data;
        let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
        let Some(item) = inventory.by_object_id(item_object_id) else {
            return;
        };
        let Some(template) = catalog.get(item.item_id) else {
            return;
        };
        template.is_worn_by_use()
    };
    if !is_equipable {
        use_etc_item(world, client_id, object_id, item_object_id);
        return;
    }
    // Java `UseItem`'s over-enchant protection, after the slot gates and
    // before the mid-cast queueing.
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

/// Java `Player.useEquippableItem`: put the item on, or take it off. Also what
/// `//use_item` runs, with no busy or over-enchant check before it.
pub(crate) fn use_equippable_item_now(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_object_id: i32,
) {
    let open = open_slots(world, object_id);
    let old_inventory_limit = crate::game_loop::stats::weight::inventory_limit(world, object_id);
    // What the equip and unequip lines need, read before the move:
    // `isFirstSlotAgathion` is the first agathion slot as it was before.
    let Some((item_id, enchant, is_agathion, first_agathion_worn)) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            let item = inv.by_object_id(item_object_id)?;
            let t = world.data.item_data.get(item.item_id)?;
            Some((
                item.item_id,
                item.enchant_level,
                t.body_part == crate::data::item_data::SLOT_AGATHION,
                inv.paperdoll_item(crate::model::inventory::PaperdollSlot::Agathion1)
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

    // Java resolves the item's *currently occupied* single-bit slot
    // (`getSlotFromItem`) before unequipping — not the item's raw template
    // body part, which is a combined bitmask for rings/earrings and would
    // silently no-op. `unequip_item` clears the exact slot we already know
    // the object id is in, sidestepping that resolution entirely.
    let was_equipped = inventory.paperdoll_slot_of(item_object_id).is_some();
    let changed = if was_equipped {
        inventory.unequip_item(item_object_id)
    } else if refused {
        Vec::new()
    } else {
        inventory.equip_item(catalog, item_object_id, open)
    };
    // Java sends its line before the unequip and right after the equip; both
    // land ahead of every packet the move makes, which `finish_equip_change`
    // sends below.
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
        // `items = equipItemAndRecord(item)` left it off: no slot for it.
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            crate::network::server_packets::sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE,
        );
    }
    finish_equip_change(world, client_id, object_id, &changed);
    // `ThreadPool.schedule(() -> sendPacket(new ExUserInfoEquipSlot(this)),
    // 100)`, after `broadcastUserInfo`, whatever the click changed.
    world.scheduler.schedule(
        world.tick + crate::model::ticks::ms_to_ticks(100),
        crate::scheduler::ScheduledTask::EquipSlotResend { object_id },
    );
    // `if (getInventoryLimit() != oldInvLimit) sendStorageMaxCount()`: an
    // item whose passive raises the bag size.
    if crate::game_loop::stats::weight::inventory_limit(world, object_id) != old_inventory_limit
        && let Some(v) = crate::game_loop::character::player_info::player_view(world, object_id)
    {
        let packet = crate::network::enter_world::ex_storage_max_count(
            v.p.race,
            v.p.is_gm(&world.data),
            &world.cfg.character,
            v.mods,
        );
        send_to_client(world, client_id, packet);
    }
    // Java `Player.useEquipableItem`, right after the "you have equipped"
    // message: "Consume mana - will start a task if required; returns if item
    // is not a shadow item". It is the *clicked* item that pays, and only on
    // the equip half of the branch — Java's `if (item.isEquipped())` after
    // `equipItemAndRecord`, which is why a swap's displaced items never pay
    // and taking something off never does either. A shadow weapon therefore
    // burns its first point the moment it goes on, and that call is what arms
    // the 60 s beat. Last, because at mana 1 it destroys the item and
    // re-enters `finish_equip_change` for the unequip.
    if !was_equipped
        && world
            .objects
            .get_component::<Inventory>(&object_id)
            .is_some_and(|inv| inv.paperdoll_slot_of(item_object_id).is_some())
    {
        // The body part is read first: at mana 1 the next call destroys the
        // item.
        let body_part = world
            .objects
            .get_component::<Inventory>(&object_id)
            .and_then(|inv| inv.by_object_id(item_object_id))
            .and_then(|it| world.data.item_data.get(it.item_id))
            .map_or(crate::data::item_data::SLOT_NONE, |t| t.body_part);
        crate::game_loop::items::item_mana::on_item_equipped(world, object_id, item_object_id);
        // `if ((bodyPart == R_HAND) || (bodyPart == LR_HAND))
        // rechargeShots(true, true, false)`: a weapon put on charges the
        // armed shots at once.
        if body_part == crate::data::item_data::SLOT_R_HAND
            || body_part == crate::data::item_data::SLOT_LR_HAND
        {
            super::recharge_shots(world, object_id, true, true, false);
        }
    }
}

/// `Inventory.restore`: a worn hero item of a character who is neither a GM
/// nor a hero (`Hero.isHero`, known before the restore) is loaded into the
/// bag instead (`setItemLocation(INVENTORY)`).
pub(crate) fn unwear_hero_items_at_restore(
    world: &World,
    chr: &mut crate::model::char_data::CharData,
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
                .is_some_and(|t| t.is_hero_item())
        {
            row.loc = "INVENTORY".to_string();
        }
    }
}

/// The player half of `Inventory.equipItem`, ahead of its slot rules: nothing
/// goes on while a private store is open, arrows (bolts) only of the bow's
/// (crossbow's) own grade when one is in the right hand, and a hero item only
/// on a hero or a GM.
pub(crate) fn may_equip(world: &World, object_id: i32, item_id: i32) -> bool {
    use crate::data::item_data::kinds::{EtcItemType, WeaponType};
    let Some(p) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return true;
    };
    if p.store_type != 0 {
        return false;
    }
    // "Equip only identical grade arrows."
    if let Some(t) = world.data.item_data.get(item_id)
        && let Some((weapon_type, weapon)) = world
            .objects
            .get_component::<Inventory>(&object_id)
            .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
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
        .is_some_and(|t| t.is_hero_item());
    !hero_item || p.is_hero || p.is_gm(&world.data)
}

/// The owner's open talisman, brooch-jewel and agathion slots, as
/// `Inventory.equipItem` reads them off `PlayerStat`.
pub(crate) fn open_slots(world: &World, object_id: i32) -> crate::model::inventory::OpenSlots {
    use crate::model::components::stats::StatModifiers;
    use crate::model::inventory::OpenSlots;

    let entered = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.entered_world);
    match world.objects.get_component::<StatModifiers>(&object_id) {
        Some(mods) => OpenSlots::of_player(entered, mods),
        None => OpenSlots::of_player(entered, &StatModifiers::default()),
    }
}

/// Shared tail of the equip/unequip handlers: persist each changed slot
/// (`items.loc`/`loc_data`), then resend `ExUserInfoEquipSlot` + `UserInfo` +
/// `InventoryUpdate` — in that order, mirroring Java's equip flow:
///   1. `Inventory.setPaperdollItem` sends `ExUserInfoEquipSlot` synchronously
///      *during* the equip, once per paperdoll slot it mutates;
///   2. `Player.useEquippableItem` then calls `broadcastUserInfo` (`UserInfo`);
///   3. …and finally `sendInventoryUpdate` (`InventoryUpdate`).
///      `ExUserInfoEquipSlot` — not just `InventoryUpdate` — is what drives the
///      client's own paperdoll rendering; skipping it leaves newly equipped
///      rings/earrings invisible on the paperdoll even though the inventory list is
///      correct. Two deliberate divergences from Java, both verified in-game:
///   * We send one `ExUserInfoEquipSlot` for the whole action instead of one
///     per `setPaperdollItem` call. The packet is a full 33-slot paperdoll
///     snapshot, so a single send after all slot mutations already carries the
///     final state; Java's per-slot sends only differ in transient intermediate
///     snapshots the client immediately overwrites.
///   * Java's *extra* `ThreadPool.schedule(new ExUserInfoEquipSlot, 100)` is
///     `useEquippableItem`'s own, armed there (`EquipSlotResend`), not here.
pub(crate) fn finish_equip_change(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    changed: &[i32],
) {
    if changed.is_empty() {
        return;
    }
    let changed = settle_equip_change(world, client_id, object_id, changed);

    // …and finally Java's `sendInventoryUpdate` — the `InventoryUpdate` plus the
    // adena counter and weight bar it always drags along.
    let changes = inventory::modified_changes(world, object_id, &changed);
    inventory::send_inventory_update(world, object_id, changes);
    refresh_after_paperdoll_change(world, object_id);
    // NB: no shadow-item mana is spent here. Java burns a point in
    // `Player.useEquipableItem` alone — for the one item the player clicked —
    // and this helper stands in for a good deal more than that click: an
    // enchant refreshing a worn item's glow, an augment re-applying its
    // options, `//mount` stripping a weapon. Charging mana from here made a
    // shadow weapon die early for reasons Java never charges for; the call
    // lives at the `use_equipable_item` equip branch instead. See
    // [`super::item_mana`].
}

/// The ammunition and bait that follow a bow, crossbow or rod, then
/// [`apply_paperdoll_change`]; returns every object id that moved.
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

/// `unEquipItemInSlotAndRecord` into an `InventoryUpdate` the caller sends
/// later (`RequestRefine`, `RequestRefineCancel`): [`unequip_if_worn`] without
/// its `InventoryUpdate`, returning the object ids that moved for the
/// caller's own.
pub(crate) fn unequip_recording(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_oid: i32,
) -> Vec<i32> {
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map(|inv| inv.unequip_item(item_oid))
        .unwrap_or_default();
    if changed.is_empty() {
        return changed;
    }
    let changed = settle_equip_change(world, client_id, object_id, &changed);
    refresh_after_paperdoll_change(world, object_id);
    changed
}

/// `BowCrossRodListener.notifyUnequiped`: a bow, crossbow or rod coming off
/// the right hand takes the left hand's arrows, bolts or bait with it. Read
/// after the move: what the left hand holds no longer has its weapon. Ammunition
/// just put on in this move, with no weapon yet, stays (Java's `L_HAND` equip
/// keeps bait hooked before the rod).
fn take_off_loose_ammunition(world: &mut World, object_id: i32, changed: &[i32]) -> Vec<i32> {
    use crate::data::item_data::kinds::{EtcItemType, WeaponType};
    use crate::model::inventory::PaperdollSlot;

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

/// `BowCrossRodListener.notifyEquiped`: a bow or crossbow put in the right hand
/// in this move loads the first arrows or bolts of its grade
/// (`findArrowForBow` / `findBoltForCrossBow`).
fn load_ammunition(world: &mut World, object_id: i32, changed: &[i32]) -> Vec<i32> {
    use crate::data::item_data::kinds::{EtcItemType, WeaponType};
    use crate::model::inventory::PaperdollSlot;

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

/// Java `AdminEnchant`'s `unEquipItemInSlot` → `setEnchantLevel` →
/// `equipItem` on a worn item, so the equip listeners see the item come off at
/// its old level and go back on at the new one; then the usual refresh.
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

/// [`reequip_at_enchant`] for any change to the item: off, `change`, back on.
/// `AdminElement` sets attributes this way.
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

/// Take `item_oid` off the paperdoll if the owner is wearing it, with the full
/// client refresh [`finish_equip_change`] owes. The shared prologue of every
/// path that takes an item away from under its owner — destroy, crystallize,
/// drop, a failed enchant, a shadow item hitting mana 0, `//mount` disarming a
/// hand.
///
/// No `paperdoll_slot_of` guard: [`Inventory::unequip_item`] already returns an
/// empty change list for an item that isn't on the paperdoll, and
/// [`finish_equip_change`] early-returns on one — so the guard call sites used
/// to write only repeated the lookup `unequip_item` does internally.
pub(crate) fn unequip_if_worn(world: &mut World, client_id: u32, object_id: i32, item_oid: i32) {
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map(|inv| inv.unequip_item(item_oid))
        .unwrap_or_default();
    finish_equip_change(world, client_id, object_id, &changed);
}

/// The head of [`finish_equip_change`]: re-apply or drop each changed item's
/// option bonuses, then recompute stats and push the paperdoll to the client.
///
/// Java's equip/unequip listeners fire the augment bonuses first
/// (`Inventory.equipItem`: "Apply augmentation bonuses on equip";
/// `unEquipItemInBodySlot`: "Remove augmentation bonuses on unequip"), and
/// *then* recalculate stats — so an option's modifiers are already in the maps
/// when the recompute runs. `changed` carries the object ids whose paperdoll
/// slot moved either way; which direction it went is read off the inventory
/// here, so an id that has since left the bag entirely (a destroy) correctly
/// takes the "remove" branch.
fn apply_paperdoll_change(world: &mut World, client_id: u32, object_id: i32, changed: &[i32]) {
    // `ItemSkillsListener`, for the moves this action actually made.
    super::item_skills::run_paperdoll_events(world, object_id);
    // An item can be listed twice — `reequip_at_enchant` takes it off and puts
    // it back on. Each item is settled once, at where it ended up.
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
            // Java `ItemSkillsListener.notifyEquiped` returns before any of its
            // grants when the item's grade is above the wearer's expertise —
            // the augment bonus and the soul crystal skills alike. Unequip has
            // no such check.
            // Clear first: an item that came off and went back on (Java's
            // unequip then equip listener) must not carry its options twice.
            crate::game_loop::stats::options::remove_item_options(world, object_id, item_oid);
            super::enchant_options::clear(world, object_id, item_oid);
            if grade_permits_item_skills(world, object_id, item_oid) {
                crate::game_loop::stats::options::apply_item_options(world, object_id, item_oid);
                super::enchant_options::apply(world, object_id, item_oid);
                super::ensoul::apply_item(world, object_id, item_oid);
            }
            // `setPaperdollItem`'s own agathion block, outside the listener:
            // no grade check.
            super::agathion::on_equip(world, object_id, item_oid);
        } else {
            crate::game_loop::stats::options::remove_item_options(world, object_id, item_oid);
            super::enchant_options::clear(world, object_id, item_oid);
            super::ensoul::clear_item(world, object_id, item_oid);
            let item = world
                .objects
                .get_component::<Inventory>(&object_id)
                .and_then(|inv| inv.by_object_id(item_oid))
                .cloned();
            // `ItemSkillsListener.notifyUnequiped`: `if (item.isWeapon())
            // player.unchargeAllShots()` — a charge does not carry over to the
            // next weapon. An item that has left the bag altogether (a
            // destroy) cannot be asked what it was; an empty right hand
            // answers for it.
            let was_weapon = match &item {
                Some(item) => world
                    .data
                    .item_data
                    .get(item.item_id)
                    .is_some_and(|t| t.kind == crate::data::item_data::kinds::ItemKind::Weapon),
                None => world
                    .objects
                    .get_component::<Inventory>(&object_id)
                    .is_some_and(|inv| {
                        inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand) == 0
                    }),
            };
            if was_weapon
                && let Some(p) = world
                    .objects
                    .get_component_mut::<crate::model::Player>(&object_id)
            {
                p.charged_shots = 0;
            }
            if let Some(item) = item {
                super::agathion::on_unequip(world, object_id, &item);
            }
        }
    }
    // Memory-first: the paperdoll change already lives in the `Inventory`
    // component; the new `loc`/`loc_data` of each changed slot persists on the
    // next flush (`Inventory::to_rows`), so equip/unequip spam can't drive DB
    // writes.
    refresh_equip_state(world, client_id, object_id);
}

/// `Inventory.reloadEquippedItems`, the tail of `regiveTemporarySkills` on
/// a subclass switch: every listener is told each worn item came off and went
/// back on. The item skills follow the new expertise (and re-fire their
/// `ON_UNEQUIP`/`ON_EQUIP` skills), the augment bonus is dropped and put back
/// only where the grade now allows it, a weapon's shots are uncharged, the
/// armor sets are re-derived, and `ExUserInfoEquipSlot` goes out.
pub(crate) fn reload_equipped_items(world: &mut World, client_id: u32, object_id: i32) {
    let worn = super::item_skills::reload_equipped(world, object_id);
    let mut weapon = false;
    for &item_oid in &worn {
        crate::game_loop::stats::options::remove_item_options(world, object_id, item_oid);
        super::enchant_options::clear(world, object_id, item_oid);
        super::ensoul::clear_item(world, object_id, item_oid);
        if grade_permits_item_skills(world, object_id, item_oid) {
            crate::game_loop::stats::options::apply_item_options(world, object_id, item_oid);
            super::enchant_options::apply(world, object_id, item_oid);
            super::ensoul::apply_item(world, object_id, item_oid);
        }
        weapon |= world
            .objects
            .get_component::<Inventory>(&object_id)
            .and_then(|inv| inv.by_object_id(item_oid))
            .and_then(|it| world.data.item_data.get(it.item_id))
            .is_some_and(|t| t.kind == crate::data::item_data::kinds::ItemKind::Weapon);
    }
    if weapon
        && let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&object_id)
    {
        p.charged_shots = 0;
    }
    reload_ammunition(world, object_id);
    refresh_equip_state(world, client_id, object_id);
    refresh_after_paperdoll_change(world, object_id);
}

/// `BowCrossRodListener` under `reloadEquippedItems`: a worn bow or crossbow
/// lets go of its left hand and loads the first arrows or bolts of its grade
/// again (`findArrowForBow` / `findBoltForCrossBow`).
///
/// J, fixed: for a fishing rod Java's unequip half empties the left hand and
/// its equip half puts nothing back, so a subclass switch takes the lure off;
/// the reload keeps it. The bracelet, brooch and agathion-bracelet listeners
/// return at once while `isChangingClass()` (`_subclassLock`, held by
/// `setActiveClass` around this reload), so they do nothing here.
fn reload_ammunition(world: &mut World, object_id: i32) {
    use crate::data::item_data::kinds::{EtcItemType, WeaponType};
    use crate::model::inventory::PaperdollSlot;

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

/// `!item.getCrystalType().isGreater(player.getExpertiseLevel())`.
fn grade_permits_item_skills(world: &World, object_id: i32, item_oid: i32) -> bool {
    let grade = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(item_oid))
        .and_then(|it| world.data.item_data.get(it.item_id))
        .map_or(0, |t| t.crystal_type.level());
    grade <= crate::game_loop::skills::expertise::expertise_level(world, object_id)
}

/// Destroy `count` of `item_id` from `owner_oid`'s bag, running everything the
/// removal implies when the instance was **worn**.
///
/// The whole `equipped_object_ids` protocol in one call. It used to be four
/// hand-rolled steps at each destroy site — snapshot, remove, intersect,
/// finish — and predictably most sites did one or two of them: of the eight
/// paths that can destroy a worn item, exactly one had all four. Prefer this
/// over calling `Inventory::remove_item` directly whenever the item could
/// plausibly be equipped.
///
/// Returns the removal's `ItemChange`s so the caller can still build its own
/// `InventoryUpdate`.
pub(crate) fn destroy_item_by_id(
    world: &mut World,
    owner_oid: i32,
    item_id: i32,
    count: i64,
) -> Vec<crate::model::inventory::ItemChange> {
    use crate::model::inventory::Inventory;
    let before = world
        .objects
        .get_component::<Inventory>(&owner_oid)
        .map(|inv| inv.equipped_object_ids())
        .unwrap_or_default();
    let changes = world
        .objects
        .get_component_mut::<Inventory>(&owner_oid)
        .map(|inv| inv.remove_item(item_id, count))
        .unwrap_or_default();
    drop_pet_rows_of_destroyed(world, owner_oid, &changes);
    let unequipped = unequipped_by_removal(&before, &changes);
    if !unequipped.is_empty() {
        // An offline owner has no client; the packet halves no-op on id 0 while
        // the stat and option halves still run, which is what matters for a
        // character whose inventory is being edited out from under them.
        let client_id = crate::game_loop::helpers::client_for_player(world, owner_oid).unwrap_or(0);
        finish_equipped_item_destroyed(world, client_id, owner_oid, &unequipped);
    }
    changes
}

/// `ItemManager.destroyItem`'s "If it's a pet control item, delete the pet as
/// well": every collar a destroy takes whole drops its `pets` row (and the
/// owner's in-memory pet record) with it.
fn drop_pet_rows_of_destroyed(
    world: &mut World,
    owner_oid: i32,
    changes: &[crate::model::inventory::ItemChange],
) {
    for change in changes {
        let crate::model::inventory::ItemChange::Removed(item) = change else {
            continue;
        };
        if !world.data.pet_data.is_pet_collar(item.item_id) {
            continue;
        }
        if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::components::summons::PlayerPets>(&owner_oid)
        {
            p.0.remove(&item.object_id);
        }
        let _ = world.db.send(crate::db::DbCommand::DeletePetRow {
            collar_object_id: item.object_id,
        });
    }
}

/// Java `Player.destroyItem(…, item, count, …, sendMessage = true)`: its own
/// `InventoryUpdate`, then the disappear message. Returns the change, or
/// `None` when nothing was taken (Java's `INCORRECT_ITEM_COUNT_2` branch).
pub(crate) fn destroy_with_message(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_oid: i32,
    count: i64,
) -> Option<crate::model::inventory::ItemChange> {
    let item_id = crate::game_loop::character::inventory::item_id_of(world, player_oid, item_oid)?;
    let Some(change) = destroy_item_by_object_id(world, player_oid, item_oid, count) else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            crate::network::server_packets::sm_ids::INCORRECT_ITEM_COUNT_2,
        );
        return None;
    };
    crate::game_loop::character::inventory::send_inventory_update(world, player_oid, vec![change]);
    crate::game_loop::character::inventory::send_disappeared(world, client_id, item_id, count);
    Some(change)
}

/// [`destroy_item_by_id`] keyed on a single **instance** instead of an item id.
///
/// The distinction matters wherever the rule is about one item rather than a
/// kind of item: destroying by id takes every stack and every duplicate of that
/// id, so a player holding a `+30` ring and a plain one of the same id would
/// lose both. Java's own over-enchant sweep passes the `Item` instance for
/// exactly this reason.
pub(crate) fn destroy_item_by_object_id(
    world: &mut World,
    owner_oid: i32,
    object_id: i32,
    count: i64,
) -> Option<crate::model::inventory::ItemChange> {
    use crate::model::inventory::Inventory;
    let before = world
        .objects
        .get_component::<Inventory>(&owner_oid)
        .map(|inv| inv.equipped_object_ids())
        .unwrap_or_default();
    let change = world
        .objects
        .get_component_mut::<Inventory>(&owner_oid)
        .and_then(|inv| inv.remove_by_object_id(object_id, count))?;
    drop_pet_rows_of_destroyed(world, owner_oid, std::slice::from_ref(&change));
    let unequipped = unequipped_by_removal(&before, std::slice::from_ref(&change));
    if !unequipped.is_empty() {
        let client_id = crate::game_loop::helpers::client_for_player(world, owner_oid).unwrap_or(0);
        finish_equipped_item_destroyed(world, client_id, owner_oid, &unequipped);
    }
    Some(change)
}

/// The tail of [`finish_equip_change`]: the owner-wide penalties and passives
/// a paperdoll change can flip. Each sends its own packets, and only when the
/// value it owns actually moved.
pub(crate) fn refresh_after_paperdoll_change(world: &mut World, object_id: i32) {
    // Java `Inventory.equipItem`/`unEquipItemInBodySlot` fire
    // `refreshExpertisePenalty` on the owner: a newly equipped over-grade item
    // (or one just removed) changes the grade penalty. It sends its own
    // EtcStatusUpdate + UserInfo when the penalty actually changed.
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    // Java re-pumps passive skill effects on the same equip listeners: an
    // armor-conditioned passive (Spellcraft/Magician's Movement) flips as a
    // robe is worn or removed. Resends its own UserInfo when the set changed.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    // Java `Inventory.ArmorSetListener` — the same paperdoll listener chain.
    // Runs last because it re-pumps the conditioned passives itself once the
    // granted set actually moved, and re-composes `BaseStats` for a `<stats>`
    // set completing or breaking.
    crate::game_loop::items::armor_sets::refresh_armor_sets(world, object_id);
}

/// The unequip Java runs for free when a *worn* item leaves the bag:
/// `Inventory.removeItem` is overridden to `unEquipItemInSlot` whatever it is
/// about to take out, so `setPaperdollItem(slot, null)` drops the item's
/// bonuses, recalculates the wearer's stats and pushes `ExUserInfoEquipSlot`
/// before the destroy's own `InventoryUpdate` goes out. Here the paperdoll is
/// a plain data component that cannot reach the client, so each destroy path
/// has to call this with the object ids the removal unequipped — snapshot
/// [`Inventory::equipped_object_ids`] before the
/// removal and intersect it with the removal's result via
/// [`unequipped_by_removal`].
///
/// Skipping it is not a cosmetic inventory-window bug: `UserInfo` carries only
/// the right-hand *enchant level*, never the paperdoll item ids, so the client
/// keeps rendering a weapon the character no longer owns while the inventory
/// window correctly shows nothing equipped. Q229 `Test of Witchcraft` hits
/// this — the Sword of Seal is a registered quest item *and* a weapon, so the
/// hand-in's `exitQuest` destroys it straight out of the player's hand.
///
/// Call before the caller's own `InventoryUpdate`, matching Java's ordering.
pub(crate) fn finish_equipped_item_destroyed(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    unequipped: &[crate::model::inventory::ItemInstance],
) {
    if unequipped.is_empty() {
        return;
    }
    // What the destroyed piece took off with it — the talismans behind a
    // bracelet, the jewels behind a brooch — is still in the bag and settles
    // as any unequip does.
    let cascaded: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| {
            inv.paperdoll_events()
                .iter()
                .filter(|e| !e.equipped && inv.by_object_id(e.item.object_id).is_some())
                .map(|e| e.item.object_id)
                .collect()
        })
        .unwrap_or_default();
    super::item_skills::run_paperdoll_events(world, object_id);
    // Takes the *instances*, not their ids, because the option ids have to be
    // read off the snapshot: routing through `apply_paperdoll_change` here
    // looked right — the item is absent, so it takes the "unequipped" branch —
    // but that branch then looks the instance up in the bag to find its option
    // ids, finds nothing, and silently removes no bonuses at all. A destroyed
    // augmented weapon left its stats and granted skills on the wearer.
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
    // Ends in `refresh_equip_state`.
    apply_paperdoll_change(world, client_id, object_id, &cascaded);
    refresh_after_paperdoll_change(world, object_id);
}

/// The object ids in `changes` that were worn before the removal ran — i.e.
/// the ones [`finish_equipped_item_destroyed`] has to be told about. `before`
/// is an `Inventory::equipped_object_ids` snapshot taken *before* the removal.
pub(crate) fn unequipped_by_removal(
    before: &[i32],
    changes: &[crate::model::inventory::ItemChange],
) -> Vec<crate::model::inventory::ItemInstance> {
    use crate::model::inventory::ItemChange;
    changes
        .iter()
        .filter_map(|c| match c {
            // Only a full removal clears a paperdoll slot; a partial
            // decrement leaves the instance — and its slot — in place.
            // The whole instance travels on: it is the last record of the
            // augment options that have to come off with it.
            ItemChange::Removed(it) if before.contains(&it.object_id) => Some(*it),
            _ => None,
        })
        .collect()
}

/// The stat-and-paperdoll half of [`finish_equip_change`]: recompute the
/// wearer's stats, then push the client's own paperdoll snapshot
/// (`ExUserInfoEquipSlot`) and `UserInfo`.
///
/// Java emits `ExUserInfoEquipSlot` from inside `Inventory.setPaperdollItem`,
/// the single choke point *every* paperdoll mutation goes through — including
/// the implicit ones, where nobody called "unequip" at all: `ItemContainer`'s
/// `removeItem` is overridden by `Inventory.removeItem` to unequip whatever it
/// is about to take out of the bag, so dropping, destroying or transferring a
/// worn item refreshes the paperdoll for free. Here the paperdoll lives in a
/// plain data component that cannot reach the client, so each of those paths
/// has to call this itself.
///
/// Forgetting it is not a cosmetic inventory-window bug: `UserInfo` carries
/// only the right-hand *enchant level*, never the paperdoll item ids, so the
/// client keeps rendering a weapon the character no longer owns while the
/// inventory window correctly shows nothing equipped.
pub(crate) fn refresh_equip_state(world: &mut World, client_id: u32, object_id: i32) {
    super::attributes::refresh_gear_elements(world, object_id);
    // Recompute combat stats now that the paperdoll changed: a newly equipped
    // weapon's pAtk / armor's pDef must reach the `UserInfo` below (Java
    // `Inventory.equipItem`/`unEquipItemInBodySlot` → `Creature.recalculateStats`
    // before `broadcastUserInfo`). Without it the client shows the item on the
    // paperdoll but the stat panel never moves.
    if let Some((player, base, mods, inventory, mut vitals, mut speeds, mut combat)) =
        world.objects.get_many_mut::<(
            &crate::model::Player,
            &crate::model::components::stats::BaseStats,
            &crate::model::components::stats::StatModifiers,
            &Inventory,
            &mut crate::model::components::stats::Vitals,
            &mut crate::model::components::stats::Speeds,
            &mut crate::model::components::stats::CombatStats,
        )>(&object_id)
    {
        player.recalculate_stats(&world.data, base, mods, inventory, &mut speeds, &mut combat);
        // Max HP/MP can carry item bonuses (e.g. +MP jewelry), which live in
        // `Vitals` on a separate path from `recalculate_stats`. Recompute them
        // and clamp current values down if a bonus was just removed (Java's
        // MaxHp/MaxMp finalizers run inside the same `recalculateStats`).
        let t = world
            .data
            .player_templates
            .get_or_base(player.class_id, player.base_class_id)
            .cloned()
            .unwrap_or_default();
        vitals.max_hp = crate::model::max_vitals::calc_max_hp(
            &world.data,
            &t,
            base,
            player.level,
            Some(inventory),
            mods,
        ) as i32;
        vitals.max_mp = crate::model::max_vitals::calc_max_mp(
            &world.data,
            &t,
            base,
            player.level,
            Some(inventory),
            mods,
        ) as i32;
        vitals.cur_hp = vitals.cur_hp.min(vitals.max_hp as f64);
        vitals.cur_mp = vitals.cur_mp.min(vitals.max_mp as f64);
    }

    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return;
    };
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_user_info_equip_slot(
            object_id,
            inventory,
            &world.data.appearance,
            world
                .objects
                .get_component::<crate::model::Player>(&object_id)
                .map_or(0, |p| p.race),
            None,
        ),
    );
    crate::game_loop::character::player_info::send_user_info(world, object_id);
}

/// The delayed `ExUserInfoEquipSlot` of `useEquippableItem` (all 33 slots),
/// to a player still in the game.
pub(crate) fn send_equip_slot_snapshot(world: &World, object_id: i32) {
    let (Some(client_id), Some(inventory)) = (
        crate::game_loop::helpers::client_for_player(world, object_id),
        world.objects.get_component::<Inventory>(&object_id),
    ) else {
        return;
    };
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_user_info_equip_slot(
            object_id,
            inventory,
            &world.data.appearance,
            world
                .objects
                .get_component::<crate::model::Player>(&object_id)
                .map_or(0, |p| p.race),
            None,
        ),
    );
}

/// The weapon `Disarm` took off (Java's static `_disarmedPlayers` map); a
/// second disarm overwrites it.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct DisarmedWeapon(pub i32);

/// `Disarm.onStart`: the right-hand weapon comes off, with no message, and
/// is remembered for the exit.
pub(crate) fn disarm_start(world: &mut World, target: i32) {
    use crate::model::inventory::PaperdollSlot;
    let Some(weapon) = world
        .objects
        .get_component::<Inventory>(&target)
        .map(|inv| inv.paperdoll_object_id(PaperdollSlot::RHand))
        .filter(|&oid| oid != 0)
    else {
        return;
    };
    if !world.objects.has_component::<crate::model::Player>(&target) {
        return;
    }
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    unequip_if_worn(world, client_id, target, weapon);
    world
        .objects
        .add_components(&target, DisarmedWeapon(weapon));
}

/// `Disarm.onExit`: the remembered weapon goes back on if it is still in the
/// bag.
pub(crate) fn disarm_exit(world: &mut World, target: i32) {
    let Some(DisarmedWeapon(weapon)) = world
        .objects
        .get_component::<DisarmedWeapon>(&target)
        .copied()
    else {
        return;
    };
    world.objects.remove_component::<DisarmedWeapon>(&target);
    if !crate::game_loop::character::inventory::item_id_of(world, target, weapon)
        .is_some_and(|item_id| may_equip(world, target, item_id))
    {
        return;
    }
    let open = open_slots(world, target);
    let catalog = &world.data.item_data;
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&target) else {
        return;
    };
    if inventory.by_object_id(weapon).is_none() {
        return;
    }
    let changed = inventory.equip_item(catalog, weapon, open);
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    finish_equip_change(world, client_id, target, &changed);
}

/// Java `Inventory._blockedItemSlotsMask`: body parts `UseItem` refuses to
/// equip (`isItemSlotBlocked` — every bit of the item's body part blocked).
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct BlockedItemSlots(pub i64);

/// `Inventory.isItemSlotBlocked(bodyPart)`.
pub(crate) fn item_slot_blocked(world: &World, object_id: i32, body_part: i64) -> bool {
    world
        .objects
        .get_component::<BlockedItemSlots>(&object_id)
        .is_some_and(|b| b.0 & body_part == body_part)
}

/// The item `Disarmor` took off (Java's per-effect `_unequippedItems` map).
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct DisarmoredItem(pub i32);

/// `Disarmor.continuousInstant`: whatever `slot` holds comes off
/// (`unEquipItemInBodySlotAndRecord`), with the `InventoryUpdate`, UserInfo
/// and an "unequipped" line for the first item; then the slot is blocked and
/// the item remembered. Nothing at all when the slot is empty.
pub(crate) fn disarmor_start(world: &mut World, target: i32, slot: i64) {
    if !world.objects.has_component::<crate::model::Player>(&target) {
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

/// `Disarmor.onExit`: the slot is unblocked and the remembered item, if
/// still in the bag, is put back on — the "equipped" line only if it
/// actually went on.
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
    if !crate::game_loop::character::inventory::item_id_of(world, target, item)
        .is_some_and(|item_id| may_equip(world, target, item_id))
    {
        return;
    }
    let open = open_slots(world, target);
    let catalog = &world.data.item_data;
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&target) else {
        return;
    };
    let Some((item_id, enchant)) = inventory
        .by_object_id(item)
        .map(|i| (i.item_id, i.enchant_level))
    else {
        return;
    };
    let changed = inventory.equip_item(catalog, item, open);
    let equipped = inventory.equipped_object_ids().contains(&item);
    let client_id = crate::game_loop::helpers::client_for_player(world, target).unwrap_or(0);
    finish_equip_change(world, client_id, target, &changed);
    if equipped {
        send_equip_line(world, client_id, item_id, enchant, true);
    }
}

/// `EQUIPPED_S1_S2`/`EQUIPPED_S1` or `S1_S2_HAS_BEEN_UNEQUIPPED`/
/// `S1_HAS_BEEN_UNEQUIPPED`, the enchanted form for a `+N` item.
pub(crate) fn send_equip_line(
    world: &mut World,
    client_id: u32,
    item_id: i32,
    enchant: i32,
    equipped: bool,
) {
    use crate::network::server_packets::{SmParam, sm_ids};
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

/// `Player.useEquippableItem`'s line for taking an item off: an agathion's
/// power is "sealed", anything else is "unequipped" ([`send_equip_line`]).
fn send_unequip_line(
    world: &mut World,
    client_id: u32,
    item_id: i32,
    enchant: i32,
    is_agathion: bool,
) {
    use crate::network::server_packets::{SmParam, sm_ids};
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

/// `Player.useEquippableItem`'s lines for an item put on. An agathion is
/// summoned as the primary one when the first agathion slot was empty before
/// (its power unlocked in full), else as a secondary one (only its unique
/// ability); Java sends that second line first. Anything else is "equipped"
/// ([`send_equip_line`]).
///
/// J: Java's plain secondary agathion uses the `+$s1$s2` message
/// (`S1_S2_WAS_SUMMONED_AS_A_SECONDARY_AGATHION`, 4530) with only the item
/// name; the port sends the plain one, 4523, which is what the enchanted and
/// primary branches show it means.
fn send_equip_lines(
    world: &mut World,
    client_id: u32,
    item_id: i32,
    enchant: i32,
    is_agathion: bool,
    first_agathion_worn: bool,
) {
    use crate::network::server_packets::{SmParam, sm_ids};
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

/// `ConvertItem.instant` — the effected player's weapon becomes its
/// template's `change_weapon_id`: the worn weapon comes off (an "unequipped"
/// line per weapon it took off), is destroyed, and a fresh one of the new id
/// is made with the same enchant, put on, and announced.
///
/// Refused: a dead player, one with an enchant window open
/// (`hasItemRequest`), no weapon, an augmented weapon, a `change_weapon_id`
/// of 0 or -1, or when nothing that came off was a weapon. The attack
/// attribute Java carries across is not modelled on items here yet.
pub(crate) fn convert_weapon(world: &mut World, target: i32) {
    use crate::data::item_data::kinds::ItemKind;
    use crate::model::inventory::PaperdollSlot;
    if !world.objects.has_component::<crate::model::Player>(&target)
        || crate::game_loop::helpers::is_alike_dead(world, target)
        || crate::game_loop::helpers::has_item_request(world, target)
    {
        return;
    }
    let Some(inv) = world.objects.get_component::<Inventory>(&target) else {
        return;
    };
    // `getActiveWeaponItem()`, the right hand's template.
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
        .cloned()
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
        .map(|inv| inv.unequip_body_part(body_part))
        .unwrap_or_default();
    finish_equip_change(world, client_id, target, &unequipped);
    if unequipped.is_empty() {
        return;
    }
    let mut weapons = 0;
    for &oid in &unequipped {
        let Some((item_id, enchant)) = world
            .objects
            .get_component::<Inventory>(&target)
            .and_then(|inv| inv.by_object_id(oid))
            .map(|i| (i.item_id, i.enchant_level))
        else {
            continue;
        };
        if world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.kind == ItemKind::Weapon)
        {
            weapons += 1;
            send_equip_line(world, client_id, item_id, enchant, false);
        }
    }
    if weapons == 0 {
        return;
    }
    // `wpn.getAttributes() == null ? null : wpn.getAttackAttribute()`: an
    // instance that has its own attributes hands its attack one on.
    let elemental = world
        .data
        .item_data
        .get(wpn.item_id)
        .filter(|_| !wpn.attributes.is_empty())
        .and_then(|t| crate::model::attributes::attack_attribute(&wpn, t));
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
    let mut changes = vec![removed];
    changes.extend(inventory::added_changes(world, target, &added));
    inventory::send_inventory_update(world, target, changes);
    // `broadcastUserInfo`, with the paperdoll change it reports.
    apply_paperdoll_change(world, client_id, target, &changed);
}
