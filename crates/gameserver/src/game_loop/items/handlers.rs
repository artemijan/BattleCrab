use super::finish_equip_change;
use super::unequip_if_worn;
use super::use_equipable_item;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::items::item_is_equipped;
use crate::game_loop::world::World;
use data::model::components::summons::PetOf;
use data::model::inventory::Inventory;
use network::client_packets as cp;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
pub(crate) fn handle_request_item_list(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // The client sends spurious item-list requests while a shop or warehouse
    // window opens; answering would redraw the inventory over it.
    if world.inventory_blocked.contains(&object_id) {
        return;
    }
    inventory::send_inventory_item_list(world, object_id);
}

const FISHING_USABLE_ITEMS: std::ops::RangeInclusive<i32> = 6535..=6540;

pub(crate) fn handle_use_item(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::helpers::{send_sm_bare_to_client, send_sm_to_client};
    use data::item_data::kinds::ActionType;

    let Some(pkt) = cp::items::UseItem::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if crate::game_loop::space::zones::in_zone(world, object_id, data::zone_data::ZoneKind::Jail) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You cannot use items while jailed.",
        );
        return;
    }
    if world
        .objects
        .has_component::<data::model::components::commerce::Trade>(&object_id)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
        );
        return;
    }
    if world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.store_type != 0)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_USE_ITEMS_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        send_action_failed(world, client_id);
        return;
    }
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(pkt.object_id))
        .copied()
    else {
        let is_item = |world: &World, oid: i32| {
            world
                .objects
                .has_component::<data::model::components::commerce::GroundItem>(&oid)
                || world
                    .in_game_player_oids()
                    .chain(world.offline_traders.keys().copied())
                    .any(|p| {
                        world
                            .objects
                            .get_component::<Inventory>(&p)
                            .is_some_and(|inv| inv.by_object_id(oid).is_some())
                    })
        };
        if world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data))
            && is_item(world, pkt.object_id)
        {
            crate::game_loop::admin::use_admin_command(
                world,
                client_id,
                &format!("admin_use_item {}", pkt.object_id),
                true,
            );
        }
        return;
    };
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    // A quest item whose job is to cast its skill is usable although no item
    // sets `is_questusable`.
    let casts_its_skill = template.handler == data::item_data::kinds::ItemHandler::ItemSkills
        && template.default_action == ActionType::SkillReduce;
    if template.is_quest_item
        && !casts_its_skill
        && !matches!(
            template.default_action,
            ActionType::None | ActionType::StartQuest
        )
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_QUEST_ITEMS);
        return;
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
        || crate::game_loop::helpers::is_alike_dead(world, object_id)
    {
        return;
    }
    if crate::game_loop::helpers::is_dead(world, object_id)
        || !super::item_lock::can_manipulate(world, object_id, item.item_id)
    {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[SmParam::ItemName(item.item_id)],
        );
        return;
    }
    if !item_is_equipped(world, object_id, pkt.object_id)
        && !condition_allows(world, object_id, pkt.object_id, true)
    {
        return;
    }
    if crate::game_loop::activities::fishing::is_fishing(world, object_id)
        && !FISHING_USABLE_ITEMS.contains(&item.item_id)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3);
        return;
    }
    if crate::game_loop::skills::cast::karma_forbids_teleport(world, object_id)
        && template.item_skills.iter().any(|&(id, level)| {
            crate::game_loop::skills::skill_by_id(world, id, level)
                .is_some_and(|s| s.has_teleport_effect())
        })
    {
        return;
    }
    let equipable = template.is_worn_by_use();
    if super::item_reuse::refuses_use(world, client_id, object_id, pkt.object_id, item.item_id) {
        return;
    }
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);
    if !equipable {
        if super::use_etc_item(world, client_id, object_id, pkt.object_id) {
            super::item_reuse::on_used(world, client_id, object_id, pkt.object_id, item.item_id);
        }
        return;
    }
    if !equip_allowed(world, client_id, object_id, &item) {
        return;
    }
    use_equipable_item(world, client_id, object_id, pkt.object_id);
}

fn equip_allowed(
    world: &World,
    client_id: u32,
    object_id: i32,
    item: &data::model::inventory::ItemInstance,
) -> bool {
    use crate::game_loop::helpers::{send_sm_bare_to_client, send_sm_to_client};
    use data::item_data::{
        SLOT_AGATHION, SLOT_BROOCH_JEWEL, SLOT_DECO, SLOT_L_HAND, SLOT_LR_HAND, SLOT_R_HAND,
    };

    let Some(template) = world.data.item_data.get(item.item_id) else {
        return false;
    };
    let cursed = super::cursed_weapon::is_cursed(world, object_id);
    if cursed && item.item_id == FORMAL_WEAR_ITEM_ID {
        return false;
    }
    let refuse = |sm: i16| {
        send_sm_bare_to_client(world, client_id, sm);
        false
    };
    if item.item_id == data::model::fort::COMBAT_FLAG
        || crate::game_loop::npc::teleporter::has_combat_flag(world, object_id)
    {
        return false;
    }
    if super::equip::item_slot_blocked(world, object_id, template.body_part) {
        return refuse(sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM);
    }
    let equipped = item_is_equipped(world, object_id, item.object_id);
    let open = super::equip::open_slots(world, object_id);
    match template.body_part {
        SLOT_LR_HAND | SLOT_L_HAND | SLOT_R_HAND => {
            let mounted = world
                .objects
                .get_component::<data::model::Player>(&object_id)
                .is_some_and(data::model::Player::is_mounted);
            let disarmed = crate::game_loop::skills::abnormal::flags_of(world, object_id)
                & data::model::skill::effect_flag::DISARMED
                != 0;
            if mounted || disarmed {
                return refuse(sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM);
            }
            !cursed
        }
        SLOT_DECO if !equipped && open.talisman == 0 => refuse(sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE),
        SLOT_BROOCH_JEWEL if !equipped && open.brooch_jewel == 0 => {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_CANNOT_EQUIP_S1_WITHOUT_EQUIPPING_A_BROOCH,
                &[SmParam::ItemName(item.item_id)],
            );
            false
        }
        SLOT_AGATHION if !equipped && open.agathion == 0 => {
            refuse(sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE)
        }
        _ => true,
    }
}

const FORMAL_WEAR_ITEM_ID: i32 = 6408;

/// A multi-slot run answers its first slot: dragging off the third talisman
/// clears the first.
pub(crate) fn handle_request_un_equip_item(world: &mut World, client_id: u32, body: &[u8]) {
    use data::model::inventory::PaperdollSlot;

    let Some(index) = cp::session::read_char_slot(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let Some(slot) = usize::try_from(index)
        .ok()
        .and_then(PaperdollSlot::from_index)
    else {
        return;
    };
    let body_part = Inventory::body_part_of_slot(slot);
    let worn = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            Inventory::body_part_index(body_part)
                .and_then(|s| inv.paperdoll_item(s).map(|i| i.item_id))
        });
    let Some(worn_item_id) = worn else {
        return;
    };
    let attacking = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&object_id)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    if attacking
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&object_id)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_CHANGE_WEAPONS_DURING_AN_ATTACK,
        );
        return;
    }
    if body_part == data::item_data::SLOT_L_HAND
        && world
            .data
            .item_data
            .get(worn_item_id)
            .is_some_and(|t| t.kind == data::item_data::kinds::ItemKind::Etc)
    {
        return;
    }
    // A combat flag cannot be taken off. The cursed-weapon guard below never
    // fires, since a paperdoll index never yields `LR_HAND`.
    if worn_item_id == data::model::fort::COMBAT_FLAG {
        return;
    }
    if body_part == data::item_data::SLOT_LR_HAND
        && world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        return;
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::helpers::is_alike_dead(world, object_id)
    {
        return;
    }
    let force_equip = world
        .data
        .item_data
        .get(worn_item_id)
        .is_some_and(|t| t.is_force_equip);
    if !super::item_lock::can_manipulate(world, object_id, worn_item_id)
        || (force_equip && !crate::game_loop::helpers::is_gm(world, object_id))
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_ITEM_CANNOT_BE_TAKEN_OFF,
        );
        return;
    }
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&object_id) else {
        return;
    };
    let worn_enchant = Inventory::body_part_index(body_part)
        .and_then(|s| inventory.paperdoll_item(s).map(|i| i.enchant_level))
        .unwrap_or(0);
    let changed = inventory.unequip_body_part(body_part);
    if !changed.is_empty() {
        super::send_equip_line(world, client_id, worn_item_id, worn_enchant, false);
    }
    finish_equip_change(world, client_id, object_id, &changed);
}

pub(crate) fn handle_request_destroy_item(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::helpers::{send_message, send_sm_bare_to_client, send_sm_to_client};

    let Some(pkt) = cp::items::RequestDestroyItem::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if pkt.count < 1 {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DESTROY_IT_BECAUSE_THE_NUMBER_IS_INCORRECT,
        );
        if pkt.count < 0 {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                object_id,
                &format!(
                    "[RequestDestroyItem] Player {object_id} tried to destroy item with oid {} but has count < 0!",
                    pkt.object_id
                ),
            );
        }
        return;
    }
    if !crate::game_loop::client::flood::allows_transaction(
        world,
        client_id,
        "You are destroying items too fast.",
    ) {
        return;
    }
    if crate::game_loop::character::requests::is_trading_or_in_store(world, object_id) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, object_id) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_DESTROY_OR_CRYSTALLIZE_ITEMS_WHILE_ENCHANTING_ATTRIBUTES,
        );
        return;
    }
    let is_gm = crate::game_loop::helpers::is_gm(world, object_id);
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(pkt.object_id).copied())
    else {
        if is_gm {
            let held: Vec<i32> = world.in_game_player_oids().collect();
            let found = held.into_iter().find_map(|oid| {
                world
                    .objects
                    .get_component::<Inventory>(&oid)
                    .and_then(|inv| inv.by_object_id(pkt.object_id).map(|i| i.count))
            });
            if let Some(stack) = found {
                crate::game_loop::admin::use_admin_command(
                    world,
                    client_id,
                    &format!(
                        "admin_delete_item {} {}",
                        pkt.object_id,
                        pkt.count.min(stack)
                    ),
                    true,
                );
            }
            return;
        }
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED);
        return;
    };
    let item_id = item.item_id;
    if super::item_lock::consumed_by_cast(world, object_id, item_id) {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED);
        return;
    }
    let Some(template) = world.data.item_data.get(item_id) else {
        return;
    };
    let (is_stackable, destroyable, hero, pet_item) = (
        template.is_stackable,
        super::item_lock::is_destroyable(world, &item, template),
        template.is_hero_item(),
        world.data.pet_data.is_pet_collar(item_id),
    );
    // The GM exemption does not reach a cursed weapon.
    if !world.cfg.general.destroy_all_items
        && ((!is_gm && !destroyable) || super::cursed_weapon::is_cursed_item(world, item_id))
    {
        let sm = if hero {
            sm_ids::HERO_WEAPONS_CANNOT_BE_DESTROYED
        } else {
            sm_ids::THIS_ITEM_CANNOT_BE_DESTROYED
        };
        send_sm_bare_to_client(world, client_id, sm);
        return;
    }
    if !is_stackable && pkt.count > 1 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            object_id,
            &format!(
                "[RequestDestroyItem] Player {object_id} tried to destroy a non-stackable item with oid {} but has count > 1!",
                pkt.object_id
            ),
        );
        return;
    }
    if !super::item_lock::can_manipulate(world, object_id, item_id) {
        send_message(world, client_id, "You cannot use this item.");
        return;
    }
    let count = pkt.count.min(item.count);

    if pet_item {
        let out = crate::game_loop::servitor::pet_of(world, object_id)
            .and_then(|pet| world.comp_opt::<PetOf>(pet).map(|p| p.collar_object_id))
            == Some(pkt.object_id);
        let ridden = world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .is_some_and(|p| p.mount_type != 0 && p.mount_collar_object_id == pkt.object_id);
        if out || ridden {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::AS_YOUR_PET_IS_CURRENTLY_OUT_ITS_SUMMONING_ITEM_CANNOT_BE_DESTROYED,
            );
            return;
        }
        world
            .objects
            .get_component_mut::<data::model::components::summons::PlayerPets>(&object_id)
            .map(|p| p.0.remove(&pkt.object_id));
        let _ = world.db.send(db::DbCommand::DeletePetRow {
            collar_object_id: pkt.object_id,
        });
    }

    let worn = world
        .objects
        .get_component::<Inventory>(&object_id)
        .is_some_and(|inv| inv.paperdoll_slot_of(pkt.object_id).is_some());
    if worn {
        if item.enchant_level > 0 {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_S2_HAS_BEEN_UNEQUIPPED,
                &[SmParam::Int(item.enchant_level), SmParam::ItemName(item_id)],
            );
        } else {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_HAS_BEEN_UNEQUIPPED,
                &[SmParam::ItemName(item_id)],
            );
        }
        unequip_if_worn(world, client_id, object_id, pkt.object_id);
    }

    let Some(change) =
        inventory::remove_inventory_item_change(world, object_id, pkt.object_id, count)
    else {
        return;
    };
    // No audit call here: `remove_by_object_id` already noted the loss, and
    // recording it again would double-count.
    inventory::send_inventory_update(world, object_id, &[change]);
    if count > 1 {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S2_S1_S_DISAPPEARED,
            &[SmParam::ItemName(item_id), SmParam::Long(count)],
        );
    } else {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HAS_DISAPPEARED,
            &[SmParam::ItemName(item_id)],
        );
    }
}

pub(crate) fn send_item_message(world: &World, client_id: u32, text: &str) {
    send_to_client(
        world,
        client_id,
        server_packets::system_message_with(sm_ids::S1_2, &[SmParam::Text(text.to_string())]),
    );
}

pub(crate) fn handle_request_save_inventory_order(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::items::RequestSaveInventoryOrder::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let Some(inventory) = world.objects.get_component_mut::<Inventory>(&object_id) else {
        return;
    };
    let order: Vec<(i32, i32)> = pkt
        .order
        .into_iter()
        .filter(|&(oid, _)| {
            inventory.items().iter().any(|i| i.object_id == oid)
                && inventory.paperdoll_slot_of(oid).is_none()
        })
        .collect();
    inventory.apply_inventory_order(&order);
}

fn condition_allows(
    world: &World,
    object_id: i32,
    item_object_id: i32,
    send_message: bool,
) -> bool {
    let Some(item_id) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(item_object_id).map(|it| it.item_id))
    else {
        return true;
    };
    let Some(template) = world.data.item_data.get(item_id) else {
        return true;
    };
    super::check_condition(world, object_id, template, send_message)
}
