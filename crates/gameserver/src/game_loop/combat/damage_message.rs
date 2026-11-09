//! Java `sendDamageMessage` — the attacker's side of a hit, sent from the end
//! of `Creature.reduceCurrentHp` with the amount it landed (after the damage
//! cap and the damage-taken stats), once the HP cut and any death are done.
//! The `Hp` and `HealPercent` damage branches send it a second time.
//!
//! Each attacker kind has its own override — `Player`, `Summon` (to its owner)
//! and `Cubic` (to its owner); every other creature's is empty.
//!
//! Each also floats the number over the target with an `ExDamagePopUp`, to the
//! attacker's side and to the target (a summon's goes to its owner).
//!
//! Java's `miss` argument is `false` at every caller, so the miss branches
//! (`C1_S_ATTACK_WENT_ASTRAY`, `C1_HAS_EVADED_C2_S_ATTACK`, the `DODGE` and
//! `EVADED` popups) never run and are not ported. Only `Player`'s reads the
//! spirit part of the hit: its spirit-critical line, and the damage line
//! naming the attribute damage when there is any. The `DUELIST_FURY` term of
//! the blocked check is always false here: the `DuelistFury` effect is on no
//! skill in this datapack.
//!
//! Each also feeds `OlympiadGameManager.notifyCompetitorDamage` when the
//! attacker (or its owner) and the target are in olympiad mode in the same
//! game; a summon's and a shadow's only when the target is not the owner.
//! `Trap` and `Doppelganger` have the same tail, but the port spawns neither
//! as an attacker.

use super::DamageHit;
use crate::data::elemental_spirit_data::element_name;
use crate::game_loop::character::elemental_spirits::SpiritHit;
use crate::game_loop::{helpers, npc, servitor};
use crate::model::components::player::AdminFlags;
use crate::model::components::summons::{CubicOf, PetOf};
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `attacker.sendDamageMessage(target, skill, (int) amount, elementalDamage,
/// critical, false, elementalCrit)`.
pub(crate) fn send_damage_message(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: i32,
    hit: DamageHit,
    spirit: SpiritHit,
) {
    if world
        .objects
        .has_component::<crate::model::Player>(&attacker)
    {
        player_damage_message(world, attacker, target, damage, hit, spirit);
        // The tail of `Player.sendDamageMessage`: a hit on the opponent of
        // the same olympiad game is counted.
        if crate::game_loop::olympiad::matches::same_match(world, attacker, target) {
            crate::game_loop::olympiad::matches::add_damage(world, attacker, damage);
        }
    } else if let Some(owner) = servitor::owner_of(world, attacker) {
        notify_competitor_damage(world, owner, target, damage, target != owner);
        summon_damage_message(world, attacker, owner, target, damage, hit);
    } else if crate::game_loop::skills::shadow::is_shadow(world, attacker)
        && let Some(owner) = world
            .objects
            .get_component::<crate::model::components::summons::SummonerRef>(&attacker)
            .map(|s| s.0)
    {
        notify_competitor_damage(world, owner, target, damage, target != owner);
        shadow_damage_message(world, attacker, owner, target, damage, hit);
    } else if let Some(owner) = world
        .objects
        .get_component::<CubicOf>(&attacker)
        .map(|c| c.owner_object_id)
    {
        notify_competitor_damage(world, owner, target, damage, true);
        cubic_damage_message(world, attacker, owner, target, damage, hit);
    }
}

/// The olympiad line of a summon's, shadow's or cubic's `sendDamageMessage`:
/// the owner and the target in the same game → `notifyCompetitorDamage(owner)`.
/// `reached` is the override's own guard ahead of it (target not the owner).
fn notify_competitor_damage(
    world: &mut World,
    owner: i32,
    target: i32,
    damage: i32,
    reached: bool,
) {
    if reached && crate::game_loop::olympiad::matches::same_match(world, owner, target) {
        crate::game_loop::olympiad::matches::add_damage(world, owner, damage);
    }
}

/// `Player.sendDamageMessage`.
fn player_damage_message(
    world: &World,
    attacker: i32,
    target: i32,
    damage: i32,
    hit: DamageHit,
    spirit: SpiritHit,
) {
    let Some(client_id) = helpers::client_for_player(world, attacker) else {
        return;
    };
    let name = helpers::player_name_or_empty(world, attacker);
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
            let kind = if hit.magic {
                server_packets::magic_attack_info::M_CRITICAL
            } else if hit.physical {
                server_packets::magic_attack_info::P_CRITICAL
            } else {
                server_packets::magic_attack_info::CRITICAL
            };
            helpers::send_to_client(
                world,
                client_id,
                server_packets::ex_magic_attack_info(attacker, target, kind),
            );
        }
    }
    if spirit.crit {
        let active = world
            .objects
            .get_component::<crate::model::components::player::ElementalSpirits>(&attacker)
            .map_or(0, |s| s.active);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_ATTACK_CRITICAL_IS_ACTIVATED,
            &[SmParam::Text(element_name(active).into())],
        );
    }
    // `(target.isHpBlocked() && !target.isNpc()) || target.isInvul()`.
    if (is_hp_blocked(world, target) && !helpers::is_npc(world, target)) || is_invul(world, target)
    {
        helpers::send_to_client(
            world,
            client_id,
            blocked_popup(world, attacker, target, hit),
        );
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else if is_door_or_control_tower(world, target) {
        let popup = pop_up(
            world,
            attacker,
            target,
            damage,
            server_packets::damage_pop_up::NORMAL_ATTACK,
            hit,
        );
        helpers::send_to_client(world, client_id, popup.clone());
        send_to_creature(world, target, popup);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HIT_FOR_S1_DAMAGE,
            &[SmParam::Int(damage)],
        );
    } else if attacker != target {
        let popup = hit_pop_up(world, attacker, target, damage, hit);
        helpers::send_to_client(world, client_id, popup.clone());
        send_to_creature(world, target, popup);
        let mut params = vec![
            SmParam::PlayerName(name),
            SmParam::Text(crate::game_loop::social::lang::creature_name_for(
                world, attacker, target,
            )),
            SmParam::Int(damage),
        ];
        let message = if spirit.damage != 0.0 {
            params.push(SmParam::Int(spirit.damage as i32));
            sm_ids::S1_HAS_DEALT_S3_DAMAGE_TO_S2_S4_ATTRIBUTE_DAMAGE
        } else {
            sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2
        };
        params.push(SmParam::Popup {
            target,
            attacker,
            damage: -damage,
        });
        helpers::send_sm_to_client(world, client_id, message, &params);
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
    if is_hp_blocked(world, target) && !helpers::is_npc(world, target) {
        helpers::send_to_client(world, client_id, blocked_popup(world, summon, target, hit));
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else {
        let popup = hit_pop_up(world, summon, target, damage, hit);
        helpers::send_to_client(world, client_id, popup.clone());
        send_to_creature(world, target, popup);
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
/// (`Cubic.getName()` returns it); the popups carry the cubic's own id.
/// `Shadow.sendDamageMessage`: everything goes to the owner, nothing when
/// the target is the owner. Java's `C1_HAS_DEALT_S3_DAMAGE_TO_C2` is id 2261,
/// the port's `C1_HAS_INFLICTED_S3_DAMAGE_ON_C2`.
fn shadow_damage_message(
    world: &World,
    shadow: i32,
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
    if is_hp_blocked(world, target) && !helpers::is_npc(world, target) {
        helpers::send_to_client(world, client_id, blocked_popup(world, shadow, target, hit));
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else {
        let popup = hit_pop_up(world, shadow, target, damage, hit);
        helpers::send_to_client(world, client_id, popup.clone());
        send_to_creature(world, target, popup);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2,
            &[
                SmParam::NpcName(npc::npc_id_of(world, shadow).unwrap_or(0)),
                SmParam::Text(target_name(world, target)),
                SmParam::Int(damage),
                SmParam::Popup {
                    target,
                    attacker: shadow,
                    damage: -damage,
                },
            ],
        );
    }
}

fn cubic_damage_message(
    world: &World,
    cubic: i32,
    owner: i32,
    target: i32,
    damage: i32,
    hit: DamageHit,
) {
    let Some(client_id) = helpers::client_for_player(world, owner) else {
        return;
    };
    if is_hp_blocked(world, target) && !helpers::is_npc(world, target) {
        helpers::send_to_client(world, client_id, blocked_popup(world, cubic, target, hit));
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED);
    } else {
        let popup = hit_pop_up(world, cubic, target, damage, hit);
        helpers::send_to_client(world, client_id, popup.clone());
        send_to_creature(world, target, popup);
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

/// The blocked hit's mark, to the attacker's side only: `IMMUNE` with no
/// skill, `RESISTED` for one.
fn blocked_popup(world: &World, attacker: i32, target: i32, hit: DamageHit) -> Vec<u8> {
    if hit.skill {
        server_packets::ex_magic_attack_info(
            attacker,
            target,
            server_packets::magic_attack_info::RESISTED,
        )
    } else {
        pop_up(
            world,
            attacker,
            target,
            0,
            server_packets::damage_pop_up::IMMUNE,
            hit,
        )
    }
}

/// A landed hit's popup: `CRITICAL`, else `SKILL_HIT` for a skill, else
/// `NORMAL_ATTACK`.
fn hit_pop_up(world: &World, attacker: i32, target: i32, damage: i32, hit: DamageHit) -> Vec<u8> {
    let kind = if hit.critical {
        server_packets::damage_pop_up::CRITICAL
    } else if hit.skill {
        server_packets::damage_pop_up::SKILL_HIT
    } else {
        server_packets::damage_pop_up::NORMAL_ATTACK
    };
    pop_up(world, attacker, target, damage, kind, hit)
}

fn pop_up(
    world: &World,
    attacker: i32,
    target: i32,
    damage: i32,
    kind: u8,
    hit: DamageHit,
) -> Vec<u8> {
    let skill_id = if hit.skill_id > 0 {
        world.data.skill_data.display_id(hit.skill_id)
    } else {
        0
    };
    server_packets::ex_damage_pop_up(attacker, target, damage, kind, skill_id)
}

/// `target.sendPacket` — a player's client, a summon's owner (`Summon`
/// forwards), nobody for anything else.
fn send_to_creature(world: &World, oid: i32, packet: Vec<u8>) {
    let player = if world.objects.has_component::<crate::model::Player>(&oid) {
        Some(oid)
    } else {
        servitor::owner_of(world, oid)
    };
    if let Some(player) = player {
        helpers::send_to_player(world, player, packet);
    }
}

/// Java `Creature.isHpBlocked()`: `isInvul() || isAffected(HP_BLOCK)`.
fn is_hp_blocked(world: &World, oid: i32) -> bool {
    crate::game_loop::abnormal::is_hp_blocked(world, oid) || is_invul(world, oid)
}

/// Java `Creature.isInvul()`: the invul flag or a teleport in progress, and for
/// a summon its owner's spawn protection (`Summon.isInvul`).
pub(crate) fn is_invul(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
        || world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some_and(|p| p.teleporting)
        || servitor::owner_of(world, oid)
            .is_some_and(|owner| super::spawn_protection::is_protected(world, owner))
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
