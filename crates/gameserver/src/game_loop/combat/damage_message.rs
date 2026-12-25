//! Java `sendDamageMessage` — the attacker's side of a hit, sent from the end
//! of `Creature.reduceCurrentHp` with the amount it landed (after the damage
//! cap and the damage-taken stats), once the HP cut and any death are done.
//! The `Hp` and `HealPercent` damage branches send it a second time.
//!
//! Each attacker kind has its own override — `Player`, `Summon` (to its owner)
//! and `Cubic` (to its owner); every other creature's is empty.
//!
//! Java's `miss` argument is `false` at every Salvation caller, so the miss
//! branches (`C1_S_ATTACK_WENT_ASTRAY`, `C1_HAS_EVADED_C2_S_ATTACK`, the
//! `EVADED` popup) never run and are not ported.
//!
//! `OlympiadGameManager.notifyCompetitorDamage` is not ported yet: the port's
//! matches keep no per-competitor damage tally to feed (R22 in docs/PLAN_SALVATION.md).

use super::DamageHit;
use crate::game_loop::{helpers, npc, servitor};
use crate::model::components::player::AdminFlags;
use crate::model::components::summons::{CubicOf, PetOf};
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `attacker.sendDamageMessage(target, skill, (int) amount, critical, false)`.
pub(crate) fn send_damage_message(
    world: &World,
    attacker: i32,
    target: i32,
    damage: i32,
    hit: DamageHit,
) {
    if world
        .objects
        .has_component::<crate::model::Player>(&attacker)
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

/// `Player.sendDamageMessage`.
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
    // `(target.isHpBlocked() && !target.isNpc()) || (target.isPlayer() &&
    // target.isAffected(DUELIST_FURY) && !isAffected(FACEOFF)) ||
    // target.isInvul()`.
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

/// `Summon.sendDamageMessage` — to the owner, and not at all when the summon
/// hit its own owner ("Prevents the double spam of system messages").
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
    // The fury term asks the **owner** for `FACEOFF`.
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
                SmParam::NpcName(npc::npc_id_of(world, summon).unwrap_or(0)),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker: summon,
                    damage: -damage,
                },
            ],
        );
    }
}

/// `Cubic.sendDamageMessage` — to the owner, under the owner's name
/// (`Cubic.getName()` returns it).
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

/// `Trap.sendDamageMessage`: the owner hears what their trap did, under the
/// trap's name.
fn trap_damage_message(world: &World, trap: i32, target: i32, damage: i32) {
    let Some(owner) = world
        .objects
        .get_component::<crate::model::components::summons::Trap>(&trap)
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

/// `Doppelganger.sendDamageMessage`: to the summoner, under the clone's name,
/// unless the summoner is the one hit. Sent once (F45: Java sends it twice).
fn doppelganger_damage_message(world: &World, clone: i32, owner: i32, target: i32, damage: i32) {
    if target == owner {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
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
                SmParam::NpcName(npc::npc_id_of(world, clone).unwrap_or(0)),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker: clone,
                    damage: -damage,
                },
            ],
        );
    }
}

/// The three-argument `reduceCurrentHp` overrides, after the hit:
/// - `Summon`: unless it died or is HP-blocked, and unless the owner is in
///   Duelist Fury against an attacker without Face Off, the owner hears
///   "$c1 has received $s3 damage from $c2".
/// - `Doppelganger`: the same line to its player summoner, without the
///   Fury term.
///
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

/// `target.isPlayer() && target.isAffected(DUELIST_FURY) &&
/// !faced.isAffected(FACEOFF)`.
fn fury_blocks(world: &World, target: i32, faced: i32) -> bool {
    world.objects.has_component::<crate::model::Player>(&target)
        && crate::game_loop::skills::abnormal::fury_unfaced(world, target, faced)
}

/// Java `Creature.isInvul()`: the invul flag or a teleport in progress; for a
/// player its teleport protection too (`Player.isInvul`), and for a summon
/// its owner's spawn protection (`Summon.isInvul`).
pub(crate) fn is_invul(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
        || world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some_and(|p| p.teleporting)
        || super::spawn_protection::is_teleport_protected(world, oid)
        || servitor::owner_of(world, oid)
            .is_some_and(|owner| super::spawn_protection::is_protected(world, owner))
}

/// Java `Creature.isUndying()`: the GM `//undying` flag, [`is_invul`], or an
/// `IgnoreDeath` effect. A hit floors such a creature at 1 HP. (Java's
/// `UNDYING` zone term has no zone of that type on this dist.)
pub(crate) fn is_undying(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.undying)
        || is_invul(world, oid)
        || crate::game_loop::skills::abnormal::flags_of(world, oid)
            & crate::model::skill::effect_flag::IGNORE_DEATH
            != 0
}

fn is_door_or_control_tower(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::door::Door>(&oid)
        || npc::npc_template(world, oid).is_some_and(|t| t.type_name == "ControlTower")
}

/// `target.getName()`, which every override sends as a plain string.
fn target_name(world: &World, oid: i32) -> String {
    crate::game_loop::skills::effects::creature_name(world, oid)
}
