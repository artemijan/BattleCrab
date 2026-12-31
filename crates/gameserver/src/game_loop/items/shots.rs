use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{is_dead, player_and_ints};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::item_data::kinds::ItemHandler;
use data::model::inventory::Inventory;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

const GOLD_FISH_SHOT: i32 = 29186;

/// The toggle packet can arrive twice, so a second arm must not add a duplicate
/// that would be charged twice.
pub(crate) fn add_auto_shot(world: &mut World, object_id: i32, item_id: i32) {
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&object_id)
        && !p.auto_shots.contains(&item_id)
    {
        p.auto_shots.push(item_id);
    }
}

pub(crate) fn remove_auto_shot(world: &mut World, object_id: i32, item_id: i32) -> bool {
    world
        .objects
        .get_component_mut::<data::model::Player>(&object_id)
        .is_some_and(|p| {
            let before = p.auto_shots.len();
            p.auto_shots.retain(|&id| id != item_id);
            p.auto_shots.len() != before
        })
}

fn tell_auto_shot_off(world: &World, object_id: i32, item_id: i32) {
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

fn weapon_in_hand(world: &World, object_id: i32) -> i32 {
    world.comp_or(object_id, 0, |inv: &Inventory| {
        inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand)
    })
}

pub(crate) fn weapon_template(
    world: &World,
    object_id: i32,
) -> Option<&data::item_data::template::ItemTemplate> {
    world.data.item_data.get(weapon_in_hand(world, object_id))
}

fn shot_fits_weapon(world: &World, weapon_item_id: i32, shot_item_id: i32) -> bool {
    let grade = |item_id: i32| {
        let template = world.data.item_data.get(item_id);
        template.map(|t| t.crystal_type.plus())
    };
    grade(weapon_item_id) == grade(shot_item_id)
}

pub(crate) fn disable_auto_shot(world: &mut World, object_id: i32, item_id: i32) -> bool {
    if !remove_auto_shot(world, object_id, item_id) {
        return false;
    }
    tell_auto_shot_off(world, object_id, item_id);
    true
}

pub(crate) fn disable_auto_shots_all(world: &mut World, object_id: i32) {
    for item_id in auto_shots(world, object_id) {
        tell_auto_shot_off(world, object_id, item_id);
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&object_id)
    {
        p.auto_shots.clear();
    }
}

pub(crate) fn auto_shots(world: &World, object_id: i32) -> Vec<i32> {
    world
        .comp_opt::<data::model::Player>(object_id)
        .map_or_default(|p| p.auto_shots.clone())
}

/// `auto` marks the recharge of an armed shot, which sends no chat messages.
/// Returns whether a shot was charged.
pub(crate) fn charge_shot(
    world: &mut World,
    object_id: i32,
    shot_item_id: i32,
    handler: ItemHandler,
    auto: bool,
) -> bool {
    use data::model::{Player, ShotType};

    let physical = handler.is_soulshot();
    let shot_type = match handler {
        ItemHandler::SoulShots => ShotType::Soulshots,
        ItemHandler::SpiritShot => ShotType::Spiritshots,
        ItemHandler::BlessedSpiritShot => ShotType::BlessedSpiritshots,
        _ => return false,
    };
    let client_id = crate::game_loop::helpers::client_for_player(world, object_id);
    // An armed shot is silent when clicked by hand too.
    let auto = auto || auto_shots(world, object_id).contains(&shot_item_id);
    let send = |world: &World, msg: i16| {
        if !auto && let Some(cid) = client_id {
            crate::game_loop::helpers::send_sm_bare_to_client(world, cid, msg);
        }
    };

    let Some(weapon_item_id) = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map(|inv| inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand))
    else {
        return false;
    };
    let mut shot_count = if physical {
        world.data.item_data.soulshot_count(weapon_item_id)
    } else {
        world.data.item_data.spiritshot_count(weapon_item_id)
    };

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

    if !shot_fits_weapon(world, weapon_item_id, shot_item_id) {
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

    if world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.is_charged_shot(shot_type))
    {
        return false;
    }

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

    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or(0, |inv| inv.count_of(shot_item_id));
    if have < i64::from(shot_count) {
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
        .map_or_default(|inv| inv.remove_item(shot_item_id, i64::from(shot_count)));

    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.charge_shot(shot_type);
    }
    if !changes.is_empty() {
        inventory::send_inventory_update(world, object_id, &changes);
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

pub(crate) fn handle_request_auto_soul_shot(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some((object_id, [item_id, enable, shot_type])) =
        player_and_ints(world, client_id, ex_body)
    else {
        return;
    };
    let enable = enable == 1;
    if is_dead(world, object_id)
        || world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::character::requests::active_requester(world, object_id).is_some()
    {
        return;
    }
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
            .map_or_default(|t| t.handler)
    };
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
        let needed: i64 = summons
            .iter()
            .map(|&summon| crate::game_loop::servitor::shots_per_hit(world, summon, physical))
            .sum();
        let have = world
            .objects
            .get_component::<Inventory>(&object_id)
            .map_or(0, |inv| inv.count_of(item_id));
        if needed > have {
            send(
                world,
                sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_PET_SERVITOR,
                &[],
            );
            return;
        }
        add_auto_shot(world, object_id, item_id);
        send_to_client(
            world,
            client_id,
            server_packets::ex_auto_soul_shot(item_id, true, shot_type),
        );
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
        let weapon_item_id = weapon_in_hand(world, object_id);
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
        recharge_shots(
            world,
            object_id,
            handler.is_soulshot(),
            handler.is_spiritshot(),
            handler.is_fishshot(),
        );
    } else {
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

pub(crate) fn summon_shot_charged(
    world: &World,
    summon_oid: i32,
    physical: bool,
    blessed: bool,
) -> bool {
    if blessed {
        return crate::game_loop::servitor::blessed_spiritshot_charged(world, summon_oid);
    }
    world
        .objects
        .get_component::<data::model::components::combat::ChargedShots>(&summon_oid)
        .is_some_and(|c| if physical { c.soulshot } else { c.spiritshot })
}

/// A Beast shot clicked by hand charges the pet and every uncharged servitor
/// with one stack spend. A Blessed Beast Spiritshot charges, and is refused by,
/// only `BLESSED_SPIRITSHOTS`.
pub(crate) fn use_beast_shot(
    world: &mut World,
    object_id: i32,
    shot_item_id: i32,
    handler: ItemHandler,
) -> bool {
    let physical = match handler {
        ItemHandler::BeastSoulShot => true,
        ItemHandler::BeastSpiritShot => false,
        _ => return false,
    };
    let blessed =
        !physical && crate::game_loop::servitor::is_blessed_beast_spiritshot(shot_item_id);
    let pet = crate::game_loop::servitor::pet_of(world, object_id);
    let servitors = crate::game_loop::servitor::servitors_of(world, object_id);
    if pet.is_none() && servitors.is_empty() {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            sm_ids::PETS_AND_SERVITORS_ARE_NOT_AVAILABLE_AT_THIS_TIME,
            &[],
        );
        return false;
    }
    if pet.is_some_and(|pet| is_dead(world, pet)) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            sm_ids::SOULSHOTS_AND_SPIRITSHOTS_ARE_NOT_AVAILABLE_FOR_A_DEAD_PET_OR_SERVITOR_SAD_ISN_T_IT,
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
            sm_ids::SOULSHOTS_AND_SPIRITSHOTS_ARE_NOT_AVAILABLE_FOR_A_DEAD_PET_OR_SERVITOR_SAD_ISN_T_IT,
            &[],
        );
        return false;
    }
    let to_charge: Vec<(i32, bool)> = pet
        .into_iter()
        .map(|pet| (pet, true))
        .chain(alive.into_iter().map(|s| (s, false)))
        .filter(|&(summon, _)| !summon_shot_charged(world, summon, physical, blessed))
        .collect();
    let consumption: i64 = to_charge
        .iter()
        .map(|&(summon, _)| crate::game_loop::servitor::shots_per_hit(world, summon, physical))
        .sum();
    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or(0, |inv| inv.count_of(shot_item_id));
    if have < consumption {
        if !disable_auto_shot(world, object_id, shot_item_id) {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                object_id,
                if physical {
                    sm_ids::YOU_DON_T_HAVE_ENOUGH_SOULSHOTS_NEEDED_FOR_A_PET_SERVITOR
                } else {
                    sm_ids::YOU_DON_T_HAVE_ENOUGH_SPIRITSHOTS_NEEDED_FOR_A_PET_SERVITOR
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
            .map_or_default(|inv| inv.remove_item(shot_item_id, consumption));
        if !changes.is_empty() {
            inventory::send_inventory_update(world, object_id, &changes);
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
            crate::game_loop::npc::shots::charge(world, summon, physical);
        }
        let visual = shot_visual(world, object_id, shot_item_id, physical);
        broadcast_shot_visual(world, summon, &visual);
    }
    true
}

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
            .map_or(0, |inv| inv.count_of(item_id))
            == 0
        {
            remove_auto_shot(world, object_id, item_id);
            continue;
        }
        let handler = world
            .data
            .item_data
            .get(item_id)
            .map_or_default(|t| t.handler);
        if (magic && handler.is_spiritshot()) || (physical && handler.is_soulshot()) {
            charge_shot(world, object_id, item_id, handler, true);
        } else if fish && handler.is_fishshot() {
            charge_fish_shot(world, object_id, item_id);
        }
    }
}

pub(crate) fn charge_fish_shot(world: &mut World, object_id: i32, shot_item_id: i32) -> bool {
    use data::item_data::kinds::WeaponType;
    use data::model::{Player, ShotType};

    let weapon_item_id = weapon_in_hand(world, object_id);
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
    if !shot_fits_weapon(world, weapon_item_id, shot_item_id) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            object_id,
            sm_ids::THAT_IS_THE_WRONG_GRADE_OF_SOULSHOT_FOR_THAT_FISHING_POLE,
            &[],
        );
        return false;
    }
    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or(0, |inv| inv.count_of(shot_item_id));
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
        .map_or_default(|inv| inv.remove_item(shot_item_id, 1));
    if !changes.is_empty() {
        inventory::send_inventory_update(world, object_id, &changes);
    }
    let visual = world
        .data
        .item_data
        .get(shot_item_id)
        .map_or_default(|t| t.item_skills.clone());
    broadcast_shot_visual(world, object_id, &visual);
    true
}

pub(crate) fn shot_visual(
    world: &World,
    owner: i32,
    shot_item_id: i32,
    physical: bool,
) -> Vec<(i32, i32)> {
    use data::model::brooch_jewel::{active_ruby, active_sapphire};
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
            .map_or_default(|t| t.item_skills.clone()),
    }
}

pub(crate) fn broadcast_shot_visual(world: &mut World, creature: i32, skills: &[(i32, i32)]) {
    let Some(pos) = maybe_position(world, creature) else {
        return;
    };
    let at = (creature, pos.x, pos.y, pos.z);
    for &(skill_id, skill_level) in skills {
        let pkt = server_packets::magic_skill_use_raw(
            at,
            at,
            skill_id,
            skill_level,
            0,
            0,
            crate::game_loop::skills::cast::skill_world_position(world, creature),
        );
        broadcast::broadcast_including_self(world, creature, &pkt);
    }
}
