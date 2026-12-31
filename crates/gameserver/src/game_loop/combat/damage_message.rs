use super::DamageHit;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc, servitor};
use data::model::components::player::AdminFlags;
use data::model::components::summons::{CubicOf, PetOf};
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

pub(crate) fn send_damage_message(
    world: &World,
    attacker: i32,
    target: i32,
    damage: i32,
    hit: DamageHit,
) {
    if world
        .objects
        .has_component::<data::model::Player>(&attacker)
    {
        player_damage_message(world, attacker, target, damage, hit);
    } else if let Some(owner) = servitor::owner_of(world, attacker) {
        summon_damage_message(world, attacker, owner, target, damage, hit);
    } else if crate::game_loop::skills::trap::is_trap(world, attacker) {
        trap_damage_message(world, attacker, target, damage);
    } else if let Some(owner) = crate::game_loop::npc::doppelganger::owner_of(world, attacker) {
        doppelganger_damage_message(world, attacker, owner, target, damage);
    } else if let Some(owner) = world
        .objects
        .get_component::<CubicOf>(&attacker)
        .map(|c| c.owner_object_id)
    {
        cubic_damage_message(world, owner, target, damage);
    }
}

fn player_damage_message(world: &World, attacker: i32, target: i32, damage: i32, hit: DamageHit) {
    let Some(client_id) = helpers::client_for_player(world, attacker) else {
        return;
    };
    let name = helpers::shown_name_or_empty(world, attacker);
    if hit.critical {
        if !hit.skill || !hit.magic {
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::C1_LANDED_A_CRITICAL_HIT,
                &[SmParam::PlayerName(name.clone())],
            );
        } else {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::M_CRITICAL);
        }
        if hit.skill {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::ex_magic_attack_info(
                    attacker,
                    target,
                    server_packets::magic_attack_info::CRITICAL,
                ),
            );
        }
    }
    if (crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
        && !helpers::is_npc(world, target))
        || fury_blocks(world, target, attacker)
        || is_invul(world, target)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else if is_door_or_control_tower(world, target) {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HIT_FOR_S1_DAMAGE,
            &[SmParam::Int(damage)],
        );
    } else if attacker != target {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2,
            &[
                SmParam::PlayerName(name),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker,
                    damage: -damage,
                },
            ],
        );
    }
}

fn summon_damage_message(
    world: &World,
    summon: i32,
    owner: i32,
    target: i32,
    damage: i32,
    hit: DamageHit,
) {
    if target == owner {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
    if hit.critical {
        let message = if world.objects.has_component::<PetOf>(&summon) {
            sm_ids::PET_S_CRITICAL_HIT
        } else {
            sm_ids::SUMMONED_MONSTER_S_CRITICAL_HIT
        };
        helpers::send_sm_bare_to_client(world, client_id, message);
    }
    send_npc_hit_line(world, client_id, summon, owner, target, damage);
}

fn send_npc_hit_line(
    world: &World,
    client_id: u32,
    hitter: i32,
    owner: i32,
    target: i32,
    damage: i32,
) {
    if (crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
        && !helpers::is_npc(world, target))
        || fury_blocks(world, target, owner)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2,
            &[
                SmParam::NpcName(npc::npc_id_of(world, hitter).unwrap_or(0)),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker: hitter,
                    damage: -damage,
                },
            ],
        );
    }
}

fn cubic_damage_message(world: &World, owner: i32, target: i32, damage: i32) {
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
        && !helpers::is_npc(world, target)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2,
            &[
                SmParam::Text(helpers::player_name_or_empty(world, owner)),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker: owner,
                    damage: -damage,
                },
            ],
        );
    }
}

fn trap_damage_message(world: &World, trap: i32, target: i32, damage: i32) {
    let Some(owner) = world
        .objects
        .get_component::<data::model::components::summons::Trap>(&trap)
        .and_then(|t| t.owner)
    else {
        return;
    };
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
        && !helpers::is_npc(world, target)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2,
            &[
                SmParam::Text(crate::game_loop::npc::npc_name_or_empty(world, trap)),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker: trap,
                    damage: -damage,
                },
            ],
        );
    }
}

/// Sent once, under the clone's name, unless the summoner is the one hit.
fn doppelganger_damage_message(world: &World, clone: i32, owner: i32, target: i32, damage: i32) {
    if target == owner {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
    send_npc_hit_line(world, client_id, clone, owner, target, damage);
}

/// `damage` is the amount the call was given, not what landed.
pub(crate) fn creature_received_damage(world: &World, target: i32, attacker: i32, damage: i32) {
    let owner = if let Some(owner) = servitor::owner_of(world, target) {
        if fury_blocks(world, owner, attacker) {
            return;
        }
        owner
    } else if let Some(owner) = npc::doppelganger::owner_of(world, target) {
        owner
    } else {
        return;
    };
    if helpers::is_dead(world, target)
        || crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
    {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2,
        &[
            SmParam::NpcName(npc::npc_id_of(world, target).unwrap_or(0)),
            SmParam::Text(target_name(world, attacker)),
            SmParam::Int(damage),
            SmParam::Popup {
                target,
                attacker,
                damage: -damage,
            },
        ],
    );
}

fn fury_blocks(world: &World, target: i32, faced: i32) -> bool {
    world.objects.has_component::<data::model::Player>(&target)
        && crate::game_loop::skills::abnormal::fury_unfaced(world, target, faced)
}

pub(crate) fn is_invul(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
        || world
            .objects
            .get_component::<data::model::Player>(&oid)
            .is_some_and(|p| p.teleporting)
        || super::spawn_protection::is_teleport_protected(world, oid)
        || servitor::owner_of(world, oid)
            .is_some_and(|owner| super::spawn_protection::is_protected(world, owner))
}

pub(crate) fn is_undying(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.undying)
        || is_invul(world, oid)
        || crate::game_loop::skills::abnormal::flags_of(world, oid)
            & data::model::skill::effect_flag::IGNORE_DEATH
            != 0
}

fn is_door_or_control_tower(world: &World, oid: i32) -> bool {
    world.objects.has_component::<data::model::door::Door>(&oid)
        || npc::npc_template(world, oid).is_some_and(|t| t.type_name == "ControlTower")
}

fn target_name(world: &World, oid: i32) -> String {
    crate::game_loop::skills::effects::creature_name(world, oid)
}
