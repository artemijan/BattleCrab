//! The shot items: Java's `SoulShots`, `BlessedSoulShots`, `SpiritShot`,
//! `BlessedSpiritShot`, `BeastSoulShot`, `BeastSpiritShot` and `FishShots`
//! handlers, the auto-use toggle (`RequestAutoSoulShot`) and
//! `Player.rechargeShots`.
//!
//! Java quirks kept:
//! - There is no grade check: any soulshot charges any weapon with a
//!   soulshot count (`RequestAutoSoulShot` only refuses bare hands).
//! - Using a player shot while that shot is already charged feeds the
//!   summons instead (`summonUseItem`), the same body as the Beast handlers,
//!   and with no summon it answers "Servitors are not available at this
//!   time." `Summon.rechargeShots` runs the owner's *player* shot handlers
//!   too, so a summon's swing charges its owner first.
//! - Blessed soulshots feed a summon plain soulshots; blessed spiritshots
//!   feed it blessed ones only for item ids 6647 and 20334.
//! - The "enabled" and "cannot use" lines are skipped while the item is on
//!   the auto-use list, whoever triggered the use.
//! - `RequestAutoSoulShot` checks a summon shot's per-hit cost against the
//!   stack and then answers a short spiritshot stack with the *soulshot*
//!   line.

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

use crate::game_loop::combat::charged;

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

/// `Player.getActiveRubyJewel()`.
pub(crate) fn active_ruby(
    world: &World,
    oid: i32,
) -> Option<&'static crate::model::brooch_jewel::BroochJewel> {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .and(world.objects.get_component::<Inventory>(&oid))
        .and_then(crate::model::brooch_jewel::active_ruby)
}

/// `Player.getActiveShappireJewel()`.
pub(crate) fn active_sapphire(
    world: &World,
    oid: i32,
) -> Option<&'static crate::model::brooch_jewel::BroochJewel> {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .and(world.objects.get_component::<Inventory>(&oid))
        .and_then(crate::model::brooch_jewel::active_sapphire)
}

/// `Player.disableAutoShot(itemId)`: drop an armed item and tell the client,
/// so the lit toggle goes dark. True when it was armed.
pub(crate) fn disable_auto_shot(world: &mut World, oid: i32, item_id: i32) -> bool {
    if !remove_auto_shot(world, oid, item_id) {
        return false;
    }
    crate::game_loop::helpers::send_to_player(
        world,
        oid,
        server_packets::ex_auto_soul_shot(item_id, false, 0),
    );
    crate::game_loop::helpers::send_sm_to_player(
        world,
        oid,
        sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED,
        &[SmParam::ItemName(item_id)],
    );
    true
}

fn is_auto(world: &World, oid: i32, item_id: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.auto_shots.contains(&item_id))
}

fn send_sm(world: &World, oid: i32, msg: i16) {
    crate::game_loop::helpers::send_sm_to_player(world, oid, msg, &[]);
}

/// `player.destroyItem(itemId, count, sendMessage = false)`: false, and
/// nothing spent, when the stack is short.
fn destroy_shots(world: &mut World, oid: i32, item_id: i32, count: i64) -> bool {
    let have = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| inv.count_of(item_id));
    if count < 0 || have < count {
        return false;
    }
    if count == 0 {
        return true;
    }
    let changes = world
        .objects
        .get_component_mut::<Inventory>(&oid)
        .map(|inv| inv.remove_item(item_id, count))
        .unwrap_or_default();
    if !changes.is_empty() {
        inventory::send_inventory_update(world, oid, changes);
    }
    true
}

/// The item's `NORMAL` skills, `None` when it has none (Java's
/// `getSkills(NORMAL) == null`, which logs and refuses).
fn shot_skills(world: &World, item_id: i32) -> Option<Vec<(i32, i32)>> {
    world
        .data
        .item_data
        .get(item_id)
        .map(|t| t.item_skills.clone())
        .filter(|s| !s.is_empty())
}

/// The handler `UseItem` and both `rechargeShots` overrides call for a shot
/// item. `oid` is always the owning player. True when something charged.
pub(crate) fn use_shot_item(
    world: &mut World,
    oid: i32,
    item_id: i32,
    handler: ItemHandler,
) -> bool {
    use crate::model::ShotType;
    match handler {
        ItemHandler::SoulShots => soulshot(world, oid, item_id, ShotType::Soulshots),
        ItemHandler::BlessedSoulShots => soulshot(world, oid, item_id, ShotType::BlessedSoulshots),
        ItemHandler::SpiritShot => spiritshot(world, oid, item_id, ShotType::Spiritshots),
        ItemHandler::BlessedSpiritShot => {
            spiritshot(world, oid, item_id, ShotType::BlessedSpiritshots)
        }
        ItemHandler::BeastSoulShot => summon_use_item(world, oid, item_id, SummonShot::Soul),
        ItemHandler::BeastSpiritShot => summon_use_item(world, oid, item_id, SummonShot::Spirit),
        ItemHandler::FishShots => fish_shot(world, oid, item_id),
        _ => false,
    }
}

/// `SoulShots` / `BlessedSoulShots.onItemUse`, which differ only in `shot`.
fn soulshot(world: &mut World, oid: i32, item_id: i32, shot: crate::model::ShotType) -> bool {
    let Some(skills) = shot_skills(world, item_id) else {
        return false;
    };
    let weapon = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| {
            inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand)
        });
    let ss_count = world.data.item_data.soulshot_count(weapon);
    if weapon == 0 || ss_count == 0 {
        if !is_auto(world, oid, item_id) {
            send_sm(world, oid, sm_ids::YOU_CANNOT_USE_SOULSHOTS);
        }
        return false;
    }
    if charged::is_charged(world, oid, shot) {
        return summon_use_item(world, oid, item_id, SummonShot::Soul);
    }
    let mut count = ss_count;
    let (reduced_chance, reduced) = world.data.item_data.reduced_soulshot(weapon);
    if reduced > 0 && world.roll(100) < reduced_chance {
        count = reduced;
    }
    if !destroy_shots(world, oid, item_id, count as i64) {
        if !disable_auto_shot(world, oid, item_id) {
            send_sm(world, oid, sm_ids::NOT_ENOUGH_SOULSHOTS);
        }
        return false;
    }
    charged::charge(world, oid, shot);
    if !is_auto(world, oid, item_id) {
        send_sm(world, oid, sm_ids::YOUR_SOULSHOTS_ARE_ENABLED);
    }
    let visual = match active_ruby(world, oid) {
        Some(j) => vec![(j.skill_id, j.skill_level)],
        None => skills,
    };
    broadcast_shot_visual(world, oid, &visual);
    true
}

/// `SpiritShot` / `BlessedSpiritShot.onItemUse`: no reduced-shot perk, the
/// sapphire visual.
fn spiritshot(world: &mut World, oid: i32, item_id: i32, shot: crate::model::ShotType) -> bool {
    let Some(skills) = shot_skills(world, item_id) else {
        return false;
    };
    let weapon = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| {
            inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand)
        });
    let sps_count = world.data.item_data.spiritshot_count(weapon);
    if weapon == 0 || sps_count == 0 {
        if !is_auto(world, oid, item_id) {
            send_sm(world, oid, sm_ids::YOU_CANNOT_USE_SPIRITSHOTS);
        }
        return false;
    }
    if charged::is_charged(world, oid, shot) {
        return summon_use_item(world, oid, item_id, SummonShot::Spirit);
    }
    if !destroy_shots(world, oid, item_id, sps_count as i64) {
        if !disable_auto_shot(world, oid, item_id) {
            send_sm(
                world,
                oid,
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SPIRITSHOT_FOR_THAT,
            );
        }
        return false;
    }
    charged::charge(world, oid, shot);
    if !is_auto(world, oid, item_id) {
        send_sm(world, oid, sm_ids::YOUR_SPIRITSHOT_HAS_BEEN_ENABLED);
    }
    let visual = match active_sapphire(world, oid) {
        Some(j) => vec![(j.skill_id, j.skill_level)],
        None => skills,
    };
    broadcast_shot_visual(world, oid, &visual);
    true
}

/// The two shot kinds a summon is fed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SummonShot {
    Soul,
    Spirit,
}

/// `Summon.getSoulShotsPerHit()` / `getSpiritShotsPerHit()`: a pet's level
/// row, else the template's count, else 1.
fn summon_shots_per_hit(world: &World, summon: i32, soul: bool) -> i64 {
    let template = crate::game_loop::npc::npc_id_of(world, summon);
    if let Some(level) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&summon)
        .map(|p| p.level)
    {
        return template
            .and_then(|id| world.data.pet_data.get(id))
            .and_then(|t| t.levels.get(&level))
            .map_or(0, |l| {
                if soul {
                    l.soulshot_count
                } else {
                    l.spiritshot_count
                }
            }) as i64;
    }
    let declared = template
        .and_then(|id| world.data.npc_data.get(id))
        .map_or(0, |t| if soul { t.soul_shot } else { t.spirit_shot });
    if declared > 0 { declared as i64 } else { 1 }
}

/// `summonUseItem` and the Beast handlers' `onItemUse`: charge every live
/// summon that is not charged yet, for their summed per-hit cost.
fn summon_use_item(world: &mut World, oid: i32, item_id: i32, kind: SummonShot) -> bool {
    use crate::game_loop::servitor::{pet_of, servitor_of};
    use crate::model::ShotType;
    let pet = pet_of(world, oid);
    let servitor = servitor_of(world, oid);
    if pet.is_none() && servitor.is_none() {
        send_sm(world, oid, sm_ids::SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME);
        return false;
    }
    if pet.is_some_and(|p| is_dead(world, p)) {
        send_sm(
            world,
            oid,
            sm_ids::A_DEAD_SERVITOR_CANNOT_USE_SOULSHOTS_SPIRITSHOTS,
        );
        return false;
    }
    let alive_servitors: Vec<i32> = servitor
        .into_iter()
        .filter(|&s| !is_dead(world, s))
        .collect();
    if pet.is_none() && alive_servitors.is_empty() {
        send_sm(
            world,
            oid,
            sm_ids::A_DEAD_SERVITOR_CANNOT_USE_SOULSHOTS_SPIRITSHOTS,
        );
        return false;
    }
    let blessed = kind == SummonShot::Spirit && (item_id == 6647 || item_id == 20334);
    let shot = match kind {
        SummonShot::Soul => ShotType::Soulshots,
        SummonShot::Spirit if blessed => ShotType::BlessedSpiritshots,
        SummonShot::Spirit => ShotType::Spiritshots,
    };
    let soul = kind == SummonShot::Soul;
    let mut consumption: i64 = 0;
    for s in pet.into_iter().chain(alive_servitors.iter().copied()) {
        if !charged::is_charged(world, s, shot) {
            consumption += summon_shots_per_hit(world, s, soul);
        }
    }
    let Some(skills) = shot_skills(world, item_id) else {
        return false;
    };
    let short = if soul {
        sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_SERVITOR
    } else {
        sm_ids::YOU_DON_T_HAVE_ENOUGH_SPIRITSHOTS_FOR_THE_SERVITOR
    };
    let have = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| inv.count_of(item_id));
    if have < consumption || !destroy_shots(world, oid, item_id, consumption) {
        if !disable_auto_shot(world, oid, item_id) {
            send_sm(world, oid, short);
        }
        return false;
    }
    let jewel = if soul {
        active_ruby(world, oid)
    } else {
        active_sapphire(world, oid)
    };
    let visual = match jewel {
        Some(j) => vec![(j.skill_id, j.skill_level)],
        None => skills,
    };
    let noun = match kind {
        SummonShot::Soul => "soulshot",
        SummonShot::Spirit if blessed => "blessed spiritshot",
        SummonShot::Spirit => "spiritshot",
    };
    if let Some(p) = pet
        && !charged::is_charged(world, p, shot)
    {
        crate::game_loop::helpers::send_message_to_player(
            world,
            oid,
            &format!("Your pet uses {noun}."),
        );
        charged::charge(world, p, shot);
        broadcast_summon_shot_visual(world, oid, p, &visual);
    }
    for s in alive_servitors {
        if !charged::is_charged(world, s, shot) {
            crate::game_loop::helpers::send_message_to_player(
                world,
                oid,
                &format!("Your servitor uses {noun}."),
            );
            charged::charge(world, s, shot);
            broadcast_summon_shot_visual(world, oid, s, &visual);
        }
    }
    true
}

/// `activeOwner.broadcastSkillPacket(new MagicSkillUse(summon, summon, …))`:
/// the owner's broadcast, showing the glow on the summon.
fn broadcast_summon_shot_visual(world: &World, owner: i32, summon: i32, skills: &[(i32, i32)]) {
    let Some(pos) = maybe_position(world, summon) else {
        return;
    };
    let me = (summon, pos.x, pos.y, pos.z);
    for &(skill_id, level) in skills {
        broadcast::broadcast_including_self(
            world,
            owner,
            &server_packets::magic_skill_use_raw(me, me, skill_id, level, 0),
        );
    }
}

/// `FishShots.onItemUse`: a fishing rod, the shot's grade matching the rod's,
/// one shot spent.
fn fish_shot(world: &mut World, oid: i32, item_id: i32) -> bool {
    use crate::data::item_data::kinds::{ActionType, WeaponType};
    let weapon = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| {
            inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand)
        });
    if weapon == 0 || world.data.item_data.weapon_type(weapon) != WeaponType::FishingRod {
        return false;
    }
    if charged::is_charged(world, oid, crate::model::ShotType::FishSoulshots) {
        return false;
    }
    let grade = |id: i32| world.data.item_data.get(id).map(|t| t.crystal_type.plus());
    let grade_ok = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.default_action == ActionType::Fishingshot)
        && grade(weapon) == grade(item_id);
    if !grade_ok {
        send_sm(
            world,
            oid,
            sm_ids::THAT_IS_THE_WRONG_GRADE_OF_SOULSHOT_FOR_THAT_FISHING_POLE,
        );
        return false;
    }
    if world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| inv.count_of(item_id))
        < 1
    {
        return false;
    }
    let Some(skills) = shot_skills(world, item_id) else {
        return false;
    };
    charged::charge(world, oid, crate::model::ShotType::FishSoulshots);
    destroy_shots(world, oid, item_id, 1);
    broadcast_shot_visual(world, oid, &skills);
    true
}

/// `RequestAutoSoulShot.runImpl`. Body: `itemId:i32, enable:i32, type:i32`.
pub(crate) fn handle_request_auto_soul_shot(world: &mut World, client_id: u32, ex_body: &[u8]) {
    use crate::data::item_data::kinds::ActionType;
    if ex_body.len() < 12 {
        return;
    }
    let item_id = i32::from_le_bytes(ex_body[0..4].try_into().unwrap());
    let enable = i32::from_le_bytes(ex_body[4..8].try_into().unwrap()) == 1;
    let shot_type = i32::from_le_bytes(ex_body[8..12].try_into().unwrap());
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let in_store = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.store_type != 0);
    if in_store || has_active_requester(world, oid) || is_dead(world, oid) {
        return;
    }
    let count = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| inv.count_of(item_id));
    if count == 0 {
        return;
    }
    let send = |world: &World, msg: i16, params: &[SmParam]| {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(msg, params),
        );
    };
    if !enable {
        remove_auto_shot(world, oid, item_id);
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
        return;
    }
    if !crate::game_loop::character::inventory::can_manipulate(world, oid, item_id) {
        crate::game_loop::items::send_item_message(world, client_id, "Cannot use this item.");
        return;
    }
    let action = world
        .data
        .item_data
        .get(item_id)
        .map(|t| t.default_action)
        .unwrap_or_default();
    match action {
        ActionType::SummonSoulshot | ActionType::SummonSpiritshot => {
            let pet = crate::game_loop::servitor::pet_of(world, oid);
            let servitor = crate::game_loop::servitor::servitor_of(world, oid);
            if pet.is_none() && servitor.is_none() {
                send(
                    world,
                    sm_ids::YOU_DO_NOT_HAVE_A_SERVITOR_AND_THEREFORE_CANNOT_USE_THE_AUTOMATIC_USE_FUNCTION,
                    &[],
                );
                return;
            }
            let soul = action == ActionType::SummonSoulshot;
            let needed: i64 = pet
                .into_iter()
                .chain(servitor)
                .map(|s| summon_shots_per_hit(world, s, soul))
                .sum();
            if needed > count {
                send(
                    world,
                    sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_SERVITOR,
                    &[],
                );
                return;
            }
            add_auto_shot(world, oid, item_id);
            send_to_client(
                world,
                client_id,
                server_packets::ex_auto_soul_shot(item_id, true, shot_type),
            );
            let shown = if soul {
                crate::model::ShotType::Soulshots
            } else if item_id == 6647 || item_id == 20334 {
                crate::model::ShotType::BlessedSpiritshots
            } else {
                crate::model::ShotType::Spiritshots
            };
            for summon in pet.into_iter().chain(servitor) {
                if !charged::is_charged(world, summon, shown) {
                    send(
                        world,
                        sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_ACTIVATED,
                        &[SmParam::ItemName(item_id)],
                    );
                }
                crate::game_loop::servitor::recharge_shots(world, summon, soul, !soul);
            }
        }
        ActionType::Soulshot | ActionType::Spiritshot | ActionType::Fishingshot => {
            let has_weapon = world
                .objects
                .get_component::<Inventory>(&oid)
                .is_some_and(|inv| {
                    inv.paperdoll_item(crate::model::inventory::PaperdollSlot::RHand)
                        .is_some()
                });
            if !has_weapon {
                send(
                    world,
                    if action == ActionType::Soulshot {
                        sm_ids::THE_SOULSHOT_YOU_ARE_ATTEMPTING_TO_USE_DOES_NOT_MATCH_THE_GRADE_OF_YOUR_EQUIPPED_WEAPON
                    } else {
                        sm_ids::YOUR_SPIRITSHOT_DOES_NOT_MATCH_THE_WEAPON_S_GRADE
                    },
                    &[],
                );
                return;
            }
            add_auto_shot(world, oid, item_id);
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
            recharge_shots(
                world,
                oid,
                action == ActionType::Soulshot,
                action == ActionType::Spiritshot,
                action == ActionType::Fishingshot,
            );
        }
        _ => {}
    }
}

/// `Player.getActiveRequester() != null`: the answering side of a pending
/// request, or a trade in progress.
fn has_active_requester(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::social::PendingRequest>(&oid)
        .is_some_and(|r| r.answerer)
        || world
            .objects
            .has_component::<crate::model::components::commerce::PendingTrade>(&oid)
}

/// `Player.rechargeShots(physical, magic, fish)`: run the handler of every
/// armed item whose `default_action` is a requested kind. An armed item no
/// longer in the bag is disarmed silently.
pub(crate) fn recharge_shots(world: &mut World, oid: i32, physical: bool, magic: bool, fish: bool) {
    use crate::data::item_data::kinds::ActionType;
    for item_id in auto_shots(world, oid) {
        if world
            .objects
            .get_component::<Inventory>(&oid)
            .map_or(0, |inv| inv.count_of(item_id))
            == 0
        {
            remove_auto_shot(world, oid, item_id);
            continue;
        }
        let Some((handler, action)) = world
            .data
            .item_data
            .get(item_id)
            .map(|t| (t.handler, t.default_action))
        else {
            continue;
        };
        if (magic && action == ActionType::Spiritshot)
            || (physical && action == ActionType::Soulshot)
            || (fish && action == ActionType::Fishingshot)
        {
            use_shot_item(world, oid, item_id, handler);
        }
    }
}

/// `Broadcast.toSelfAndKnownPlayersInRadius(player, new MagicSkillUse(...))`:
/// the shot's `<skills>` (NORMAL) entries as a self-targeted, zero-time
/// `MagicSkillUse` — the client renders the charge glow off it.
fn broadcast_shot_visual(world: &mut World, object_id: i32, skills: &[(i32, i32)]) {
    let Some((player, pos)) = ({
        let p = world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .cloned();
        let pos = maybe_position(world, object_id);
        p.zip(pos)
    }) else {
        return;
    };
    for &(skill_id, skill_level) in skills {
        let pkt = server_packets::magic_skill_use(
            &player,
            &pos,
            (object_id, pos.x, pos.y, pos.z),
            skill_id,
            skill_level,
            0,
            0,
            0,
        );
        broadcast::broadcast_including_self(world, object_id, &pkt);
    }
}
