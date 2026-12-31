use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_action_failed, spend_mp};
use crate::game_loop::world::World;
use data::item_data::kinds::{EtcItemType, WeaponType};
use data::model::inventory::{Inventory, PaperdollSlot};
use network::server_packets::{self, sm_ids};

use crate::game_loop::helpers::client_for_player;

const GAUGE_RED: i32 = 0;

pub(crate) fn equipped_weapon_type(world: &World, object_id: i32) -> Option<WeaponType> {
    let inv = world.objects.get_component::<Inventory>(&object_id)?;
    let rhand = inv.paperdoll_item_id(PaperdollSlot::RHand);
    if rhand == 0 {
        return None;
    }
    Some(world.data.item_data.weapon_type(rhand))
}

/// A bare-handed player is `NONE`, never the template's `FIST`. A pet's own
/// weapon counts, an NPC template's `rhand` does not.
pub(crate) fn attack_type(world: &World, object_id: i32) -> WeaponType {
    let weapon_id = super::attack::active_weapon_id(world, object_id);
    if weapon_id != 0 {
        return world.data.item_data.weapon_type(weapon_id);
    }
    if world
        .objects
        .has_component::<data::model::Player>(&object_id)
    {
        return WeaponType::None;
    }
    if let Some(t) = crate::game_loop::npc::npc_template(world, object_id)
        && let Some((transformed, _)) =
            crate::game_loop::admin::transforms::npc_transformed_template(world, object_id, t)
    {
        return transformed.attack_type();
    }
    crate::game_loop::npc::npc_template(world, object_id)
        .map_or(WeaponType::Fist, data::npc_data::NpcTemplate::attack_type)
}

pub(crate) fn is_ranged(t: WeaponType) -> bool {
    matches!(
        t,
        WeaponType::Bow | WeaponType::Crossbow | WeaponType::TwoHandCrossbow
    )
}

fn is_crossbow(t: WeaponType) -> bool {
    matches!(t, WeaponType::Crossbow | WeaponType::TwoHandCrossbow)
}

#[derive(Clone, Copy)]
pub(crate) enum RangedRefusal {
    Reloading,
    OutOfAmmo,
    NotEnoughMp,
}

pub(crate) fn prepare_ranged_shot(
    world: &mut World,
    attacker_oid: i32,
    weapon_type: WeaponType,
) -> Result<(), RangedRefusal> {
    if world
        .objects
        .get_component::<data::model::components::combat::RangedReload>(&attacker_oid)
        .is_some_and(|r| r.ready_at_tick > world.tick)
    {
        return Err(RangedRefusal::Reloading);
    }

    // Ammunition and MP are charged to players only; pets still arm the reload.
    let is_player = world
        .objects
        .has_component::<data::model::Player>(&attacker_oid);
    if is_player {
        player_shot_costs(world, attacker_oid, weapon_type)?;
    }

    let reuse_ms = reuse_time_ms(world, attacker_oid);
    world.objects.add_components(
        &attacker_oid,
        data::model::components::combat::RangedReload {
            ready_at_tick: world.tick + data::model::ticks::ms_to_ticks(reuse_ms),
        },
    );
    if !is_player {
        return Ok(());
    }
    if is_crossbow(weapon_type) {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            attacker_oid,
            sm_ids::YOUR_CROSSBOW_IS_PREPARING_TO_FIRE,
        );
    }
    crate::game_loop::helpers::send_to_player(
        world,
        attacker_oid,
        server_packets::setup_gauge(attacker_oid, GAUGE_RED, reuse_ms),
    );
    Ok(())
}

fn player_shot_costs(
    world: &mut World,
    attacker_oid: i32,
    weapon_type: WeaponType,
) -> Result<(), RangedRefusal> {
    let ammo_type = if is_crossbow(weapon_type) {
        EtcItemType::Bolt
    } else {
        EtcItemType::Arrow
    };

    let equipped = equipped_ammo(world, attacker_oid, ammo_type);
    let ammo_object_id = match equipped {
        Some(oid) => oid,
        None => match equip_ammunition(world, attacker_oid, ammo_type) {
            Some(oid) => oid,
            None => return Err(RangedRefusal::OutOfAmmo),
        },
    };

    let mp_cost = if crate::game_loop::skills::effects::is_cheap_shot(world, attacker_oid) {
        0.0
    } else {
        shot_mp_cost(world, attacker_oid)
    };
    if mp_cost > 0.0 {
        let cur_mp = world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&attacker_oid)
            .map_or(0.0, |v| v.cur_mp);
        if cur_mp < mp_cost {
            return Err(RangedRefusal::NotEnoughMp);
        }
        spend_mp(world, attacker_oid, mp_cost);
    }
    consume_one(world, attacker_oid, ammo_object_id);
    Ok(())
}

pub(crate) fn report_refusal(world: &mut World, attacker_oid: i32, why: RangedRefusal) {
    let Some(client_id) = client_for_player(world, attacker_oid) else {
        return;
    };
    let hold_ms = match why {
        RangedRefusal::Reloading => 300,
        RangedRefusal::NotEnoughMp => 1000,
        RangedRefusal::OutOfAmmo => 0,
    };
    if hold_ms > 0 {
        world.objects.add_components(
            &attacker_oid,
            data::model::components::combat::AttackThinkHold {
                until_tick: world.tick + data::model::ticks::ms_to_ticks(hold_ms),
            },
        );
    }
    match why {
        RangedRefusal::Reloading => {
            send_action_failed(world, client_id);
        }
        RangedRefusal::OutOfAmmo => {
            crate::game_loop::combat::set_player_idle_intention(world, attacker_oid);
            crate::game_loop::helpers::send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::YOU_HAVE_RUN_OUT_OF_ARROWS,
                &[],
            );
        }
        RangedRefusal::NotEnoughMp => {
            crate::game_loop::helpers::send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::NOT_ENOUGH_MP,
                &[],
            );
        }
    }
}

fn equipped_ammo(world: &World, object_id: i32, kind: EtcItemType) -> Option<i32> {
    let inv = world.objects.get_component::<Inventory>(&object_id)?;
    let lhand_id = inv.paperdoll_item_id(PaperdollSlot::LHand);
    if lhand_id == 0 {
        return None;
    }
    if world.data.item_data.get(lhand_id).map(|t| t.etc_item_type) != Some(kind) {
        return None;
    }
    inv.first_of_item(lhand_id).map(|i| i.object_id)
}

pub(crate) fn equip_picked_up_ammunition(world: &mut World, object_id: i32, item_id: i32) {
    let Some(kind) = world.data.item_data.get(item_id).map(|t| t.etc_item_type) else {
        return;
    };
    let Some(weapon) = equipped_weapon_type(world, object_id) else {
        return;
    };
    let wanted = match kind {
        EtcItemType::Arrow => weapon == WeaponType::Bow,
        EtcItemType::Bolt => is_crossbow(weapon),
        _ => false,
    };
    let lhand_free = world
        .objects
        .get_component::<Inventory>(&object_id)
        .is_some_and(|inv| inv.paperdoll_item_id(PaperdollSlot::LHand) == 0);
    if !wanted || !lhand_free {
        return;
    }
    let Some(equipped) = equip_ammunition(world, object_id, kind) else {
        return;
    };
    let Some(item) = inventory::item_copy(world, object_id, equipped) else {
        return;
    };
    inventory::send_inventory_update(
        world,
        object_id,
        &[data::model::inventory::ItemChange::Modified(item)],
    );
}

pub(crate) fn equip_ammunition(
    world: &mut World,
    object_id: i32,
    kind: EtcItemType,
) -> Option<i32> {
    let bow_grade = {
        let inv = world.objects.get_component::<Inventory>(&object_id)?;
        let rhand = inv.paperdoll_item_id(PaperdollSlot::RHand);
        world.data.item_data.get(rhand)?.crystal_type
    };
    // S80/S84 bows take S arrows and R95/R99 bows take R arrows.
    let bow_grade = bow_grade.plus();
    let found =
        {
            let inv = world.objects.get_component::<Inventory>(&object_id)?;
            inv.items()
                .iter()
                .find(|i| {
                    world.data.item_data.get(i.item_id).is_some_and(|t| {
                        t.etc_item_type == kind && t.crystal_type.plus() == bow_grade
                    })
                })
                .map(|i| i.object_id)
        }?;
    // Not the general equip path: it refuses `Etc` items and would displace the
    // two-handed bow.
    world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map(|inv| inv.equip_ammunition(found));
    Some(found)
}

/// The last arrow must go through item destruction (unequip and stat refresh);
/// earlier ones only update the stack.
fn consume_one(world: &mut World, object_id: i32, ammo_object_id: i32) {
    let Some((item_id, left)) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            inv.by_object_id(ammo_object_id)
                .map(|i| (i.item_id, i.count))
        })
    else {
        return;
    };
    if world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_infinite)
    {
        return;
    }

    if left > 1 {
        let changes = world
            .objects
            .get_component_mut::<Inventory>(&object_id)
            .map_or_default(|inv| inv.remove_item(item_id, 1));
        inventory::send_inventory_update(world, object_id, &changes);
        return;
    }
    let changes = crate::game_loop::items::destroy_item_by_id(world, object_id, item_id, 1);
    inventory::send_inventory_update(world, object_id, &changes);
}

fn shot_mp_cost(world: &mut World, object_id: i32) -> f64 {
    let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
        return 0.0;
    };
    let rhand = inv.paperdoll_item_id(PaperdollSlot::RHand);
    let Some(t) = world.data.item_data.get(rhand) else {
        return 0.0;
    };
    let (base, reduced, chance) = (
        t.mp_consume,
        t.reduced_mp_consume,
        t.reduced_mp_consume_chance,
    );
    if reduced > 0 && world.roll(100) < chance {
        f64::from(reduced)
    } else {
        f64::from(base)
    }
}

fn reuse_time_ms(world: &World, object_id: i32) -> i32 {
    let p_atk_spd = world
        .objects
        .get_component::<data::model::components::stats::CombatStats>(&object_id)
        .map_or(1, |c| c.p_atk_spd)
        .max(1);
    900_000 / p_atk_spd
}
