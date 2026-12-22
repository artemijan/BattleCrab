//! Soulshot/spiritshot/fishshot charging, the auto-shot toggle and the
//! shot visual broadcast.

use crate::data::item_data::kinds::ItemHandler;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::inventory::Inventory;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;
/// Java `SystemMessageId`s `sm_ids` does not carry yet.
const PETS_AND_SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME: i16 = 574;
const THAT_IS_THE_WRONG_GRADE_OF_SOULSHOT_FOR_THAT_FISHING_POLE: i16 = 1479;
const SOULSHOTS_AND_SPIRITSHOTS_ARE_NOT_AVAILABLE_FOR_A_DEAD_PET_OR_SERVITOR_SAD_ISN_T_IT: i16 =
    1598;
const YOU_DON_T_HAVE_ENOUGH_SPIRITSHOTS_NEEDED_FOR_A_PET_SERVITOR: i16 = 1700;

/// The Golden Fishing Shot, `FishShots`' "Gold Fish Shot".
const GOLD_FISH_SHOT: i32 = 29186;

/// Java `Player.addAutoSoulShot(itemId)` — arm auto-use for one shot item.
///
/// The list is a set: Java's `_activeSoulShots` is a `Set<Integer>`, and the
/// toggle packet can arrive twice for the same item (the client re-sends on a
/// re-login burst), so a second arm must not stack a duplicate that
/// `recharge_shots` would then charge twice.
pub(crate) fn add_auto_shot(world: &mut World, object_id: i32, item_id: i32) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
        && !p.auto_shots.contains(&item_id)
    {
        p.auto_shots.push(item_id);
    }
}

/// Java `Player.removeAutoSoulShot(itemId)` — disarm auto-use for one shot
/// item. `true` when it *was* armed.
///
/// Most callers drop the answer: running out of shots, or the item leaving the
/// inventory, disarms silently. The summon path
/// ([`servitor::shots`](crate::game_loop::servitor::shots)) needs it, because
/// it only echoes `ExAutoSoulShot` + the deactivation message when the toggle
/// actually went dark.
pub(crate) fn remove_auto_shot(world: &mut World, object_id: i32, item_id: i32) -> bool {
    world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
        .is_some_and(|p| {
            let before = p.auto_shots.len();
            p.auto_shots.retain(|&id| id != item_id);
            p.auto_shots.len() != before
        })
}

/// Java `Player.disableAutoShot(itemId)`: take one armed shot off the
/// auto-use list and tell the client — `ExAutoSoulShot(itemId, false, 0)` and
/// the deactivation message — so the lit toggle goes dark. `false`, and
/// nothing sent, when the item was not armed.
pub(crate) fn disable_auto_shot(world: &mut World, object_id: i32, item_id: i32) -> bool {
    if !remove_auto_shot(world, object_id, item_id) {
        return false;
    }
    crate::game_loop::helpers::send_to_player(
        world,
        object_id,
        server_packets::ex_auto_soul_shot(item_id, false, 0),
    );
    crate::game_loop::helpers::send_sm_to_player(
        world,
        object_id,
        sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED,
        &[SmParam::ItemName(item_id)],
    );
    true
}

/// Java `Player.disableAutoShotsAll`: every armed shot goes dark, each with
/// `ExAutoSoulShot(id, false, 0)` and the deactivation message.
pub(crate) fn disable_auto_shots_all(world: &mut World, object_id: i32) {
    for item_id in auto_shots(world, object_id) {
        crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            server_packets::ex_auto_soul_shot(item_id, false, 0),
        );
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED,
            &[SmParam::ItemName(item_id)],
        );
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
    {
        p.auto_shots.clear();
    }
}

/// The items armed for auto-use, cloned — every caller iterates the list while
/// mutating the world (charging shots, dropping entries), which a borrow of the
/// component cannot survive.
pub(crate) fn auto_shots(world: &World, object_id: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map(|p| p.auto_shots.clone())
        .unwrap_or_default()
}

/// Port of `handlers/itemhandlers/{SoulShots,SpiritShot,BlessedSpiritShot}.useItem`:
/// charge the matching shot on the equipped weapon. `auto` = true is the
/// `rechargeShots` re-entry (an item toggled for auto-use): it suppresses the
/// enable/error chat and the not-enough message, exactly like Java gating those
/// on `!getAutoSoulShot().contains(itemId)`. Returns whether a shot was charged.
pub(crate) fn charge_shot(
    world: &mut World,
    object_id: i32,
    shot_item_id: i32,
    handler: ItemHandler,
    auto: bool,
) -> bool {
    use crate::model::{Player, ShotType};

    let physical = handler.is_soulshot();
    let shot_type = match handler {
        ItemHandler::SoulShots => ShotType::Soulshots,
        ItemHandler::SpiritShot => ShotType::Spiritshots,
        ItemHandler::BlessedSpiritShot => ShotType::BlessedSpiritshots,
        _ => return false,
    };
    let client_id = crate::game_loop::helpers::client_for_player(world, object_id);
    // `!player.getAutoSoulShot().contains(itemId)`: an armed shot is silent
    // when clicked by hand as well.
    let auto = auto || auto_shots(world, object_id).contains(&shot_item_id);
    let send = |world: &World, msg: i16| {
        if !auto && let Some(cid) = client_id {
            crate::game_loop::helpers::send_sm_bare_to_client(world, cid, msg);
        }
    };

    // Equipped weapon + its per-charge shot count / grade.
    let Some(weapon_item_id) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
    else {
        return false;
    };
    let mut shot_count = if physical {
        world.data.item_data.soulshot_count(weapon_item_id)
    } else {
        world.data.item_data.spiritshot_count(weapon_item_id)
    };

    // No weapon, or a weapon that can't take this shot kind.
    if weapon_item_id == 0 || shot_count == 0 {
        send(
            world,
            if physical {
                sm_ids::CANNOT_USE_SOULSHOTS
            } else {
                sm_ids::YOU_MAY_NOT_USE_SPIRITSHOTS
            },
        );
        return false;
    }

    // Grade must match (`getCrystalTypePlus`).
    let weapon_grade = world
        .data
        .item_data
        .get(weapon_item_id)
        .map(|t| t.crystal_type.plus());
    let shot_grade = world
        .data
        .item_data
        .get(shot_item_id)
        .map(|t| t.crystal_type.plus());
    if weapon_grade != shot_grade {
        send(
            world,
            if physical {
                sm_ids::THE_SOULSHOT_YOU_ARE_ATTEMPTING_TO_USE_DOES_NOT_MATCH_THE_GRADE_OF_YOUR_EQUIPPED_WEAPON
            } else {
                sm_ids::YOUR_SPIRITSHOT_DOES_NOT_MATCH_THE_WEAPON_S_GRADE
            },
        );
        return false;
    }

    // Already charged → no-op (also how the auto path avoids re-spending).
    if world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.is_charged_shot(shot_type))
    {
        return false;
    }

    // `reduced_soulshot`: a chance that the weapon spends its lesser count.
    if physical
        && let Some((chance, reduced)) = world
            .data
            .item_data
            .get(weapon_item_id)
            .map(|t| (t.reduced_soulshot_chance, t.reduced_soulshot))
        && reduced > 0
        && world.roll(100) < chance
    {
        shot_count = reduced;
    }

    // Consume the shots. Not enough: `if (!player.disableAutoShot(itemId))`
    // — an armed shot goes dark with `ExAutoSoulShot(off)` and the
    // deactivation message, any other gets the not-enough line.
    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.count_of(shot_item_id))
        .unwrap_or(0);
    if have < shot_count as i64 {
        if !disable_auto_shot(world, object_id, shot_item_id)
            && let Some(cid) = client_id
        {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                cid,
                if physical {
                    sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SOULSHOTS_FOR_THAT
                } else {
                    sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SPIRITSHOT_FOR_THAT
                },
            );
        }
        return false;
    }
    let changes = world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map(|inv| inv.remove_item(shot_item_id, shot_count as i64))
        .unwrap_or_default();

    // Charge, notify, replay the count change, play the visual.
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.charge_shot(shot_type);
    }
    if !changes.is_empty() {
        inventory::send_inventory_update(world, object_id, changes);
    }
    send(
        world,
        if physical {
            sm_ids::YOUR_SOULSHOTS_ARE_ENABLED
        } else {
            sm_ids::YOUR_SPIRITSHOT_HAS_BEEN_ENABLED
        },
    );
    let visual = shot_visual(world, object_id, shot_item_id, physical);
    broadcast_shot_visual(world, object_id, &visual);
    true
}

/// Port of `clientpackets/RequestAutoSoulShot.runImpl`: toggle a shot item —
/// the player's own or a summon's — into the auto-use set.
/// Body: `itemId:i32, enable:i32(1/0), type:i32`.
pub(crate) fn handle_request_auto_soul_shot(world: &mut World, client_id: u32, ex_body: &[u8]) {
    if ex_body.len() < 12 {
        return;
    }
    let item_id = i32::from_le_bytes(ex_body[0..4].try_into().unwrap());
    let enable = i32::from_le_bytes(ex_body[4..8].try_into().unwrap()) == 1;
    let shot_type = i32::from_le_bytes(ex_body[8..12].try_into().unwrap());

    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `!isInStoreMode() && getActiveRequester() == null && !isDead()`.
    if is_dead(world, object_id)
        || world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::character::requests::active_requester(world, object_id).is_some()
    {
        return;
    }
    // The item must be in the inventory, and be a player shot we handle.
    let handler = {
        let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
        if inv.count_of(item_id) == 0 {
            return;
        }
        world
            .data
            .item_data
            .get(item_id)
            .map(|t| t.handler)
            .unwrap_or_default()
    };
    // `if (_enable) { if (!canManipulateWithItemId(item.getId())) … }`, ahead
    // of every shot-type test.
    if enable && !super::item_lock::can_manipulate(world, object_id, item_id) {
        crate::game_loop::helpers::send_message(world, client_id, "Cannot use this item.");
        return;
    }
    if !handler.is_soulshot() && !handler.is_spiritshot() && !handler.is_fishshot() {
        return;
    }

    let send = |world: &World, msg: i16, params: &[SmParam]| {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(msg, params),
        );
    };

    // A **summon** shot takes Java's `isSummonShot` branch, which checks that
    // the player *has* a summon and never looks at their weapon — the shots
    // are for the pet's swing or cast, not the owner's.
    let is_summon_shot = matches!(
        handler,
        ItemHandler::BeastSoulShot | ItemHandler::BeastSpiritShot
    );
    if enable && is_summon_shot {
        let summons: Vec<i32> = crate::game_loop::servitor::pet_of(world, object_id)
            .into_iter()
            .chain(crate::game_loop::servitor::servitors_of(world, object_id))
            .collect();
        if summons.is_empty() {
            send(world, sm_ids::YOU_DO_NOT_HAVE_A_SERVITOR_OR_PET_AND_THEREFORE_CANNOT_USE_THE_AUTOMATIC_USE_FUNCTION, &[]);
            return;
        }
        let physical = matches!(handler, ItemHandler::BeastSoulShot);
        // The count pre-check: one charge for the pet and every servitor
        // (`getSoulShotsPerHit` / `getSpiritShotsPerHit`) must fit the stack.
        // Java answers with the soulshot line for both kinds.
        let needed: i64 = summons
            .iter()
            .map(|&summon| summon_shots_per_hit(world, summon, physical))
            .sum();
        let have = world
            .objects
            .get_component::<Inventory>(&object_id)
            .map(|inv| inv.count_of(item_id))
            .unwrap_or(0);
        if needed > have {
            send(
                world,
                sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_PET_SERVITOR,
                &[],
            );
            return;
        }
        // Activate shots.
        add_auto_shot(world, object_id, item_id);
        send_to_client(
            world,
            client_id,
            server_packets::ex_auto_soul_shot(item_id, true, shot_type),
        );
        // Recharge the summons' shots: the pet, then every servitor. The
        // activation message goes out once per summon not charged yet.
        // `isChargedShot(SOULSHOTS)`, or for a spiritshot the item's own
        // type: `BLESSED_SPIRITSHOTS` for 6647 and 20334.
        let blessed = !physical && crate::game_loop::servitor::is_blessed_beast_spiritshot(item_id);
        for summon in summons {
            if !summon_shot_charged(world, summon, physical, blessed) {
                send(
                    world,
                    sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_ACTIVATED,
                    &[SmParam::ItemName(item_id)],
                );
            }
            if physical {
                crate::game_loop::servitor::recharge_shots(world, summon, true);
            } else {
                crate::game_loop::servitor::recharge_spiritshots(world, summon);
            }
        }
        return;
    }

    if enable {
        // Grade check (`item.getCrystalType() != weapon.getCrystalTypePlus()`,
        // or no weapon at all — fists).
        let weapon_item_id = world
            .objects
            .get_component::<Inventory>(&object_id)
            .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
            .unwrap_or(0);
        let weapon_grade = world
            .data
            .item_data
            .get(weapon_item_id)
            .map(|t| t.crystal_type.plus());
        let shot_grade = world.data.item_data.get(item_id).map(|t| t.crystal_type);
        if weapon_item_id == 0 || weapon_grade != shot_grade {
            send(
                world,
                if handler.is_soulshot() {
                    sm_ids::THE_SOULSHOT_YOU_ARE_ATTEMPTING_TO_USE_DOES_NOT_MATCH_THE_GRADE_OF_YOUR_EQUIPPED_WEAPON
                } else {
                    sm_ids::YOUR_SPIRITSHOT_DOES_NOT_MATCH_THE_WEAPON_S_GRADE
                },
                &[],
            );
            return;
        }
        // Activate.
        add_auto_shot(world, object_id, item_id);
        send_to_client(
            world,
            client_id,
            server_packets::ex_auto_soul_shot(item_id, true, shot_type),
        );
        send(
            world,
            sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_ACTIVATED,
            &[SmParam::ItemName(item_id)],
        );
        // Charge immediately (Java `player.rechargeShots(...)`).
        recharge_shots(
            world,
            object_id,
            handler.is_soulshot(),
            handler.is_spiritshot(),
            handler.is_fishshot(),
        );
    } else {
        // Deactivate.
        remove_auto_shot(world, object_id, item_id);
        send_to_client(
            world,
            client_id,
            server_packets::ex_auto_soul_shot(item_id, false, shot_type),
        );
        send(
            world,
            sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED,
            &[SmParam::ItemName(item_id)],
        );
    }
}

/// Java `Summon.getSoulShotsPerHit()` / `getSpiritShotsPerHit()`: a pet's
/// level row, one for a servitor — the same cost
/// [`servitor::recharge_shots`](crate::game_loop::servitor::recharge_shots)
/// charges.
fn summon_shots_per_hit(world: &World, summon_oid: i32, physical: bool) -> i64 {
    world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&summon_oid)
        .and_then(|p| {
            crate::game_loop::npc::npc_id_of(world, summon_oid)
                .and_then(|id| world.data.pet_data.get(id))
                .and_then(|t| t.levels.get(&p.level))
                .map(|l| {
                    if physical {
                        l.soulshot_count
                    } else {
                        l.spiritshot_count
                    }
                })
        })
        .unwrap_or(1)
        .max(1) as i64
}

/// `summon.isChargedShot(SOULSHOTS)` / `(SPIRITSHOTS)` /
/// `(BLESSED_SPIRITSHOTS)`.
fn summon_shot_charged(world: &World, summon_oid: i32, physical: bool, blessed: bool) -> bool {
    if blessed {
        return crate::game_loop::servitor::blessed_spiritshot_charged(world, summon_oid);
    }
    world
        .objects
        .get_component::<crate::model::components::combat::ChargedShots>(&summon_oid)
        .is_some_and(|c| if physical { c.soulshot } else { c.spiritshot })
}

/// Port of `handlers/items/BeastSoulShot.onItemUse` and `BeastSpiritShot`:
/// a Beast shot clicked by hand charges the pet and every living servitor
/// that is not charged yet, for one stack spend of all their per-hit costs.
/// Returns Java's answer.
///
/// A Blessed Beast Spiritshot (6647, 20334) charges `BLESSED_SPIRITSHOTS`
/// on the summon, and is refused only when that one is charged already.
pub(crate) fn use_beast_shot(
    world: &mut World,
    object_id: i32,
    shot_item_id: i32,
    handler: ItemHandler,
) -> bool {
    use crate::model::components::combat::ChargedShots;

    let physical = match handler {
        ItemHandler::BeastSoulShot => true,
        ItemHandler::BeastSpiritShot => false,
        _ => return false,
    };
    // `isBlessed`, and with it the shot type asked about and charged.
    let blessed =
        !physical && crate::game_loop::servitor::is_blessed_beast_spiritshot(shot_item_id);
    let pet = crate::game_loop::servitor::pet_of(world, object_id);
    let servitors = crate::game_loop::servitor::servitors_of(world, object_id);
    // `!hasSummon()`; then a dead pet, or no pet and no living servitor.
    if pet.is_none() && servitors.is_empty() {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            PETS_AND_SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME,
            &[],
        );
        return false;
    }
    if pet.is_some_and(|pet| is_dead(world, pet)) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            SOULSHOTS_AND_SPIRITSHOTS_ARE_NOT_AVAILABLE_FOR_A_DEAD_PET_OR_SERVITOR_SAD_ISN_T_IT,
            &[],
        );
        return false;
    }
    let alive: Vec<i32> = servitors
        .into_iter()
        .filter(|&s| !is_dead(world, s))
        .collect();
    if pet.is_none() && alive.is_empty() {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            SOULSHOTS_AND_SPIRITSHOTS_ARE_NOT_AVAILABLE_FOR_A_DEAD_PET_OR_SERVITOR_SAD_ISN_T_IT,
            &[],
        );
        return false;
    }
    // The pet first, then the servitors: whoever is not charged yet.
    let to_charge: Vec<(i32, bool)> = pet
        .into_iter()
        .map(|pet| (pet, true))
        .chain(alive.into_iter().map(|s| (s, false)))
        .filter(|&(summon, _)| !summon_shot_charged(world, summon, physical, blessed))
        .collect();
    let consumption: i64 = to_charge
        .iter()
        .map(|&(summon, _)| summon_shots_per_hit(world, summon, physical))
        .sum();
    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.count_of(shot_item_id))
        .unwrap_or(0);
    if have < consumption {
        // `if (!activeOwner.disableAutoShot(itemId))` the not-enough line.
        if !disable_auto_shot(world, object_id, shot_item_id) {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                object_id,
                if physical {
                    sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_PET_SERVITOR
                } else {
                    YOU_DON_T_HAVE_ENOUGH_SPIRITSHOTS_NEEDED_FOR_A_PET_SERVITOR
                },
                &[],
            );
        }
        return false;
    }
    if consumption > 0 {
        let changes = world
            .objects
            .get_component_mut::<Inventory>(&object_id)
            .map(|inv| inv.remove_item(shot_item_id, consumption))
            .unwrap_or_default();
        if !changes.is_empty() {
            inventory::send_inventory_update(world, object_id, changes);
        }
    }
    let client_id = crate::game_loop::helpers::client_for_player(world, object_id);
    for (summon, is_pet) in to_charge {
        if let Some(cid) = client_id {
            crate::game_loop::helpers::send_message(
                world,
                cid,
                match (is_pet, physical, blessed) {
                    (true, true, _) => "Your pet uses soulshot.",
                    (true, false, false) => "Your pet uses spiritshot.",
                    (true, false, true) => "Your pet uses blessed spiritshot.",
                    (false, true, _) => "Your servitor uses soulshot.",
                    (false, false, false) => "Your servitor uses spiritshot.",
                    (false, false, true) => "Your servitor uses blessed spiritshot.",
                },
            );
        }
        if blessed {
            crate::game_loop::servitor::charge_blessed_spiritshot(world, summon);
        } else {
            if world
                .objects
                .get_component::<ChargedShots>(&summon)
                .is_none()
            {
                world
                    .objects
                    .add_components(&summon, ChargedShots::default());
            }
            if let Some(c) = world.objects.get_component_mut::<ChargedShots>(&summon) {
                if physical {
                    c.soulshot = true;
                } else {
                    c.spiritshot = true;
                }
            }
        }
        // The owner's ruby or sapphire shows on the summon as on themselves.
        let visual = shot_visual(world, object_id, shot_item_id, physical);
        broadcast_shot_visual(world, summon, &visual);
    }
    true
}

/// Port of `Player.rechargeShots(physical, magic, fish)`: for each shot item
/// the player toggled for auto-use, if its category matches the requested one,
/// (re)charge it. Java runs this at the start of every attack (`physical`) and
/// cast (`magic`). A toggled item that's no longer in the inventory is dropped
/// from the auto set (Java's `removeAutoSoulShot` on `getItemByItemId == null`).
pub(crate) fn recharge_shots(
    world: &mut World,
    object_id: i32,
    physical: bool,
    magic: bool,
    fish: bool,
) {
    for item_id in auto_shots(world, object_id) {
        if world
            .objects
            .get_component::<Inventory>(&object_id)
            .map(|inv| inv.count_of(item_id))
            .unwrap_or(0)
            == 0
        {
            remove_auto_shot(world, object_id, item_id);
            continue;
        }
        let handler = world
            .data
            .item_data
            .get(item_id)
            .map(|t| t.handler)
            .unwrap_or_default();
        if (magic && handler.is_spiritshot()) || (physical && handler.is_soulshot()) {
            charge_shot(world, object_id, item_id, handler, true);
        } else if fish && handler.is_fishshot() {
            charge_fish_shot(world, object_id, item_id);
        }
    }
}

/// Port of `handlers/items/FishShots.onItemUse`: with a fishing rod in hand
/// and no fishing shot charged yet, a shot of the rod's grade charges
/// `FISH_SOULSHOTS` — the Golden Fishing Shot (29186) `GOLD_FISH_SOULSHOTS` —
/// for one item, and the item's skills are shown. Returns Java's answer.
///
/// Java also asks that the item's default action be `FISHINGSHOT`; every item
/// with this handler has it.
pub(crate) fn charge_fish_shot(world: &mut World, object_id: i32, shot_item_id: i32) -> bool {
    use crate::data::item_data::kinds::WeaponType;
    use crate::model::{Player, ShotType};

    // `weaponInst == null || weaponItem.getItemType() != FISHINGROD`.
    let weapon_item_id = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
        .unwrap_or(0);
    if weapon_item_id == 0
        || world.data.item_data.weapon_type(weapon_item_id) != WeaponType::FishingRod
    {
        return false;
    }
    let already = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| {
            p.is_charged_shot(ShotType::FishSoulshots)
                || p.is_charged_shot(ShotType::GoldFishSoulshots)
        });
    if already {
        return false;
    }
    // `gradeCheck`: the rod's and the shot's `getCrystalTypePlus()` agree.
    let weapon_grade = world
        .data
        .item_data
        .get(weapon_item_id)
        .map(|t| t.crystal_type.plus());
    let shot_grade = world
        .data
        .item_data
        .get(shot_item_id)
        .map(|t| t.crystal_type.plus());
    if weapon_grade != shot_grade {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            THAT_IS_THE_WRONG_GRADE_OF_SOULSHOT_FOR_THAT_FISHING_POLE,
            &[],
        );
        return false;
    }
    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.count_of(shot_item_id))
        .unwrap_or(0);
    if have < 1 {
        return false;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.charge_shot(if shot_item_id == GOLD_FISH_SHOT {
            ShotType::GoldFishSoulshots
        } else {
            ShotType::FishSoulshots
        });
    }
    let changes = world
        .objects
        .get_component_mut::<Inventory>(&object_id)
        .map(|inv| inv.remove_item(shot_item_id, 1))
        .unwrap_or_default();
    if !changes.is_empty() {
        inventory::send_inventory_update(world, object_id, changes);
    }
    // The item's own skills, no brooch jewel in between.
    let visual = world
        .data
        .item_data
        .get(shot_item_id)
        .map(|t| t.item_skills.clone())
        .unwrap_or_default();
    broadcast_shot_visual(world, object_id, &visual);
    true
}

/// What a charging shot shows: the skill of the best ruby (soulshots) or
/// sapphire (spiritshots) `owner` wears in the brooch, or else the shot item's
/// own `<skills>`.
pub(crate) fn shot_visual(
    world: &World,
    owner: i32,
    shot_item_id: i32,
    physical: bool,
) -> Vec<(i32, i32)> {
    use crate::model::brooch_jewel::{active_ruby, active_sapphire};
    let jewel = world
        .objects
        .get_component::<Inventory>(&owner)
        .and_then(|inv| {
            if physical {
                active_ruby(inv)
            } else {
                active_sapphire(inv)
            }
        });
    match jewel {
        Some(j) => vec![(j.skill_id, 1)],
        None => world
            .data
            .item_data
            .get(shot_item_id)
            .map(|t| t.item_skills.clone())
            .unwrap_or_default(),
    }
}

/// `broadcastSkillPacket(new MagicSkillUse(creature, creature, id, level, 0,
/// 0), creature)`: each visual skill as a self-targeted, zero-time
/// `MagicSkillUse` — the client renders the charge glow off it. `creature` is
/// the player, or the summon charged from their shots.
pub(crate) fn broadcast_shot_visual(world: &mut World, creature: i32, skills: &[(i32, i32)]) {
    let Some(pos) = maybe_position(world, creature) else {
        return;
    };
    let at = (creature, pos.x, pos.y, pos.z);
    for &(skill_id, skill_level) in skills {
        let pkt = server_packets::magic_skill_use_raw(at, at, skill_id, skill_level, 0);
        broadcast::broadcast_including_self(world, creature, &pkt);
    }
}
