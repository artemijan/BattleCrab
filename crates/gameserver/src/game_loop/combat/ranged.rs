//! Bow and crossbow attacks — ammunition, MP upkeep and the reload gauge.
//!
//! Java keeps this inside `Creature.doAttack`'s `WeaponType.BOW`/`CROSSBOW`
//! branches plus `Player.checkAndEquipAmmunition` and
//! `Inventory.findArrowForBow`/`reduceArrowCount`; it lives here so
//! `combat::do_auto_attack` keeps one short ranged branch instead of the whole
//! thing inline.
//!
//! A ranged swing differs from a melee one in four ways:
//!
//! 1. it needs **ammunition** of the weapon's own grade, auto-equipped into the
//!    left hand,
//! 2. it costs **MP** per shot,
//! 3. it is followed by a **reload delay** (`_disableRangedAttackEndTime`)
//!    during which no further shot is allowed, shown to the player as a red
//!    `SetupGauge`, and
//! 4. it consumes one arrow when it fires.
//!
//! The attack *range* already works — bows declare `pAtkRange` 500, which the
//! item-stat path has applied to `CombatStats.atk_range` since G14.

use crate::data::item_data::kinds::{EtcItemType, WeaponType};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_action_failed, spend_mp};
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

use crate::game_loop::helpers::client_for_player;

/// Java `SetupGauge.RED` — the bar colour a reloading bow uses.
const GAUGE_RED: i32 = 0;

/// The equipped weapon's type, or `None` when unarmed.
pub(crate) fn equipped_weapon_type(world: &World, object_id: i32) -> Option<WeaponType> {
    let inv = world.objects.get_component::<Inventory>(&object_id)?;
    let rhand = inv.paperdoll_item_id(PaperdollSlot::RHand);
    if rhand == 0 {
        return None;
    }
    Some(world.data.item_data.weapon_type(rhand))
}

/// `Creature.getAttackType` for an NPC template: the weapon in its right
/// hand, else the template's `<attack type>` (Java's `baseAtkType`, `FIST`
/// when the row names none).
pub(crate) fn npc_attack_type(world: &World, t: &crate::data::npc_data::NpcTemplate) -> WeaponType {
    let held = if t.rhand != 0 {
        world.data.item_data.weapon_type(t.rhand)
    } else {
        WeaponType::None
    };
    match held {
        WeaponType::None => match WeaponType::from_name(&t.base_attack_type) {
            WeaponType::None => WeaponType::Fist,
            base => base,
        },
        held => held,
    }
}

/// `Creature.getAttackType`: the active weapon's type, else the template's
/// base attack type, which a transform replaces with its own `<base
/// attackType>` when it declares one (`Transform.getBaseAttackType`).
///
/// A player is never weaponless in Java: bare-handed, `getActiveWeaponItem()`
/// is the fist template (`findFistsWeaponItem`), whose XML names no
/// `weapon_type`, so the answer is `NONE` — the template's `FIST` and the
/// transform's type are never reached (round 25; the port answered `FIST`).
/// `NONE` maps to no weapon trait and matches no `weaponBonus` entry.
pub(crate) fn attack_type(world: &World, object_id: i32) -> WeaponType {
    if let Some(held) = equipped_weapon_type(world, object_id).filter(|&t| t != WeaponType::None) {
        return held;
    }
    if world
        .objects
        .has_component::<crate::model::Player>(&object_id)
    {
        return WeaponType::None;
    }
    // A transformed NPC: `Transform.getBaseAttackType`, when its template
    // names one, replaces the NPC template's base type (round 25).
    if let Some(t) = crate::game_loop::npc::npc_template(world, object_id)
        && let Some((transformed, _)) =
            crate::game_loop::admin::transforms::npc_transformed_template(world, object_id, t)
    {
        return npc_attack_type(world, &transformed);
    }
    crate::game_loop::npc::npc_template(world, object_id)
        .map_or(WeaponType::Fist, |t| npc_attack_type(world, t))
}

/// Java `WeaponType.isRanged()` — bows and crossbows in all their variants.
pub(crate) fn is_ranged(t: WeaponType) -> bool {
    matches!(
        t,
        WeaponType::Bow | WeaponType::Crossbow | WeaponType::TwoHandCrossbow
    )
}

fn is_crossbow(t: WeaponType) -> bool {
    matches!(t, WeaponType::Crossbow | WeaponType::TwoHandCrossbow)
}

/// Why a ranged swing was refused, so the caller can send the right reply.
pub(crate) enum RangedRefusal {
    /// The reload delay has not elapsed — Java sends a bare `ActionFailed`.
    Reloading,
    /// No matching ammunition; the attack intention is dropped.
    OutOfAmmo,
    /// Not enough MP for the shot.
    NotEnoughMp,
}

/// The whole pre-shot gate for a ranged weapon (Java's `BOW`/`CROSSBOW` block
/// in `doAttack`): reload delay, ammunition, MP. On success the arrow is
/// consumed, the MP spent, the gauge sent and the next-shot time armed, and the
/// caller proceeds with an ordinary swing.
pub(crate) fn prepare_ranged_shot(
    world: &mut World,
    attacker_oid: i32,
    weapon_type: WeaponType,
) -> Result<(), RangedRefusal> {
    // 1. Reload delay (`_disableRangedAttackEndTime > now`) — any creature
    // with a ranged weapon in hand, NPC archers included.
    if world
        .objects
        .get_component::<crate::model::components::combat::RangedReload>(&attacker_oid)
        .is_some_and(|r| r.ready_at_tick > world.tick)
    {
        return Err(RangedRefusal::Reloading);
    }

    // Ammunition and MP are `isPlayer()`-only; an NPC archer then arms its
    // reload like anyone else.
    let is_player = world
        .objects
        .has_component::<crate::model::Player>(&attacker_oid);
    if is_player {
        player_shot_costs(world, attacker_oid, weapon_type)?;
    }

    // 4. Fire: arm the reload, show the gauge.
    let reuse_ms = reuse_time_ms(world, attacker_oid);
    world.objects.add_components(
        &attacker_oid,
        crate::model::components::combat::RangedReload {
            ready_at_tick: world.tick + crate::scheduler::ms_to_ticks(reuse_ms),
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

/// A player's shot costs, in Java's order: find (or equip) the ammunition,
/// pay the MP, spend one arrow.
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

    // 2. Ammunition: already equipped, or find + equip a matching stack.
    let equipped = equipped_ammo(world, attacker_oid, ammo_type);
    let ammo_object_id = match equipped {
        Some(oid) => oid,
        None => match equip_ammunition(world, attacker_oid, ammo_type) {
            Some(oid) => oid,
            None => return Err(RangedRefusal::OutOfAmmo),
        },
    };

    // 3. MP for the shot; `CHEAPSHOT` makes it free.
    let mp_cost = if crate::game_loop::skills::effects::is_cheap_shot(world, attacker_oid) {
        0.0
    } else {
        shot_mp_cost(world, attacker_oid)
    };
    if mp_cost > 0.0 {
        let cur_mp = world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&attacker_oid)
            .map(|v| v.cur_mp)
            .unwrap_or(0.0);
        if cur_mp < mp_cost {
            return Err(RangedRefusal::NotEnoughMp);
        }
        spend_mp(world, attacker_oid, mp_cost);
    }
    consume_one(world, attacker_oid, ammo_object_id);
    Ok(())
}

/// Tell the player why the shot didn't happen, with Java's packet for each case.
///
/// A reload refusal re-thinks after 300 ms and a NOT_ENOUGH_MP one after
/// 1000 ms (Java's `NotifyAITask(READY_TO_ACT)` delays), not on the next tick.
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
            crate::model::components::combat::AttackThinkHold {
                until_tick: world.tick + crate::scheduler::ms_to_ticks(hold_ms),
            },
        );
    }
    match why {
        // Java schedules the AI re-think and sends ActionFailed.
        RangedRefusal::Reloading => {
            send_action_failed(world, client_id);
        }
        RangedRefusal::OutOfAmmo => {
            world
                .objects
                .remove_component::<crate::model::components::combat::Intent>(&attacker_oid);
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

/// The object id of the currently equipped ammunition, when it is of `kind`.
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

/// `Player.doPickupItem`'s "Auto-Equip arrows/bolts if player has a
/// bow/crossbow and player picks up arrows/bolts": arrows under a bow, bolts
/// under a crossbow, then `checkAndEquipAmmunition(type)` — with the left hand
/// empty, the first matching stack goes into it and the client gets it as a
/// modified item.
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
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| inv.by_object_id(equipped).copied())
    else {
        return;
    };
    inventory::send_inventory_update(
        world,
        object_id,
        vec![crate::model::inventory::ItemChange::Modified(item)],
    );
}

/// Java `Inventory.findArrowForBow` / `findBoltForCrossBow` + the equip half of
/// `checkAndEquipAmmunition`: the first stack of the right kind whose **grade
/// matches the bow's**, moved into the left hand.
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
    // Java matches on `getCrystalTypePlus()` on both sides: an S80/S84 bow
    // takes S arrows and an R95/R99 bow R arrows, the only grades ammunition
    // comes in.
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
    // Ammunition goes straight into the left hand: the general equip path
    // refuses `Etc` items and would displace the two-handed bow.
    world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map(|inv| inv.equip_ammunition(found));
    Some(found)
}

/// `PlayerInventory.reduceArrowCount` — one arrow per shot.
///
/// Java splits on what the stack has left (`updateItemCountNoDbUpdate`), and
/// the two halves cost very different things:
///
/// * **still arrows left** — decrement, refresh the weight, and send an
///   `InventoryUpdate` naming the modified stack. No unequip, no stat
///   recompute: the quiver stays in the left hand.
/// * **that was the last one** — `destroyItem`, whose `Inventory.removeItem`
///   unequips the empty quiver and runs the full paperdoll refresh. Once per
///   stack, not once per shot.
///
/// An *infinite* quiver bails before the decrement entirely.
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
    // Java `arrows.getEtcItem().isInfinite()` — the quiver is never spent.
    if world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_infinite)
    {
        return;
    }

    if left > 1 {
        // The ordinary shot: decrement and tell the client, nothing more.
        let changes = world
            .objects
            .get_component_mut::<Inventory>(&object_id)
            .map(|inv| inv.remove_item(item_id, 1))
            .unwrap_or_default();
        inventory::send_inventory_update(world, object_id, changes);
        return;
    }
    // The last arrow: the quiver leaves the left hand, so this takes the
    // destroy protocol (paperdoll, options, stats) like any other worn item.
    let changes = crate::game_loop::items::destroy_item_by_id(world, object_id, item_id, 1);
    inventory::send_inventory_update(world, object_id, changes);
}

/// The MP a single shot costs — `weapon.getMpConsume()`, with Java's
/// `reducedMpConsume` roll when the weapon declares one.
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
        reduced as f64
    } else {
        base as f64
    }
}

/// Java `Formulas.calculateReuseTime`: ranged weapons only, `900000 / pAtkSpd`.
fn reuse_time_ms(world: &World, object_id: i32) -> i32 {
    let p_atk_spd = world
        .objects
        .get_component::<crate::model::components::stats::CombatStats>(&object_id)
        .map(|c| c.p_atk_spd)
        .unwrap_or(1)
        .max(1);
    900_000 / p_atk_spd
}
