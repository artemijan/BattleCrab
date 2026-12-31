use super::is_hungry;
use super::is_uncontrollable;
use super::npc_template_id;
use super::pet_of;
use super::servitors_of;
use super::sync_pet_row;
use super::unsummon;
use crate::game_loop::combat::target;
use crate::game_loop::npc::ai::force_attack_target;
use crate::game_loop::space::distance::collision_radius;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;
use data::model::components::space::Position;
use data::model::components::summons::{ServitorOf, SummonCastOrder, SummonHold};
use network::server_packets;

/// Sin Eater, Big Boom and Wyverns can't attack with the attack button.
fn is_passive_summon(npc_id: i32) -> bool {
    npc_id == 12564 || npc_id == 12621 || (14702..=14736).contains(&npc_id)
}

fn is_on_hold(world: &World, summon_oid: i32) -> bool {
    world.objects.has_component::<SummonHold>(&summon_oid)
}

fn is_attacking(world: &World, summon_oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::npc::NpcAi>(&summon_oid)
        .is_some_and(|ai| ai.intention == data::model::npc::NpcIntention::Attack)
}

/// `false` also puts the summon on Hold and stops it where it stands.
fn set_follow_status(world: &mut World, summon_oid: i32, value: bool) {
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = value;
    }
    if !value {
        world.objects.add_components(&summon_oid, SummonHold);
        crate::game_loop::npc::ai::stop_npc(world, summon_oid);
    }
}

pub(crate) fn set_immobilized_follow(world: &mut World, summon_oid: i32, value: bool) {
    use data::model::components::summons::SummonPreviousFollow;
    if value {
        let following = world
            .objects
            .get_component::<ServitorOf>(&summon_oid)
            .is_some_and(|l| l.following);
        world
            .objects
            .add_components(&summon_oid, SummonPreviousFollow(following));
        if following {
            set_follow_status(world, summon_oid, false);
        }
    } else {
        let previous = world
            .objects
            .get_component::<SummonPreviousFollow>(&summon_oid)
            .is_none_or(|p| p.0);
        set_follow_status(world, summon_oid, previous);
    }
}

pub(crate) fn drop_orders(world: &mut World, summon_oid: i32) {
    crate::game_loop::npc::ai::clear_aggro(world, summon_oid);
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    crate::game_loop::npc::ai::set_active_intention(world, summon_oid);
}

/// The Hold toggle is not touched.
pub(super) fn set_follow_intention(world: &mut World, summon_oid: i32) {
    drop_orders(world, summon_oid);
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = true;
    }
}

pub(crate) fn servitor_follow_tick(world: &mut World, servitor_oid: i32) {
    if !world.objects.has_component::<ServitorOf>(&servitor_oid) {
        return;
    }
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&servitor_oid)
    {
        return;
    }
    if world
        .objects
        .has_component::<data::model::components::summons::SummonPickup>(&servitor_oid)
    {
        return;
    }
    if is_attacking(world, servitor_oid) {
        let target_alive = world
            .objects
            .get_component::<data::model::npc::AggroList>(&servitor_oid)
            .and_then(data::model::npc::AggroList::most_hated)
            .is_some_and(|t| !helpers::is_dead(world, t));
        if target_alive {
            return;
        }
        crate::game_loop::npc::ai::clear_aggro(world, servitor_oid);
        crate::game_loop::npc::ai::set_active_intention(world, servitor_oid);
    }
    let following = world
        .objects
        .get_component::<ServitorOf>(&servitor_oid)
        .is_some_and(|l| l.following);
    if !following {
        if is_on_hold(world, servitor_oid) {
            return;
        }
        set_follow_status(world, servitor_oid, true);
    }
    let Some(owner_oid) = super::owner_of(world, servitor_oid) else {
        return;
    };
    if world
        .objects
        .has_component::<data::model::components::summons::SummonAvoidPending>(&servitor_oid)
    {
        world.scheduler.schedule(
            world.tick + 1,
            crate::game_loop::scheduler::ScheduledTask::SummonAvoid {
                summon_oid: servitor_oid,
            },
        );
    }
    // An owner gone or more than 3000 away ends the follow and puts the summon
    // on Hold.
    if !crate::game_loop::npc::ai::follow::follow_step(world, servitor_oid, owner_oid) {
        set_follow_status(world, servitor_oid, false);
    }
}

/// Returns whether the ordered cast is still what the summon is doing; the
/// caller then thinks about nothing else this pass.
pub(crate) fn summon_cast_think(world: &mut World, summon_oid: i32) -> bool {
    let Some(order) = world
        .objects
        .get_component::<SummonCastOrder>(&summon_oid)
        .copied()
    else {
        return false;
    };
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&summon_oid)
    {
        return true;
    }
    let skill = skills::skill_by_id(world, order.skill_id, order.skill_level);
    let target_here = world
        .objects
        .has_component::<Position>(&order.target_object_id);
    let (Some(skill), true) = (skill, target_here) else {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        set_follow_status(world, summon_oid, true);
        return false;
    };
    if !in_cast_range(world, summon_oid, order.target_object_id, &skill) {
        walk_to(world, summon_oid, order.target_object_id);
        return true;
    }
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    crate::game_loop::npc::ai::stop_npc(world, summon_oid);
    crate::game_loop::npc::cast::cast_ordered_by_owner(
        world,
        summon_oid,
        order.target_object_id,
        &skill,
    );
    true
}

fn in_cast_range(
    world: &World,
    summon_oid: i32,
    target_oid: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    if skill.cast_range <= 0 || summon_oid == target_oid {
        return true;
    }
    let reach = f64::from(skill.cast_range)
        + collision_radius(world, summon_oid)
        + collision_radius(world, target_oid);
    crate::game_loop::space::distance::distance_2d(world, summon_oid, target_oid)
        .is_none_or(|d| d <= reach)
}

fn walk_to(world: &mut World, summon_oid: i32, target_oid: i32) {
    if let Some(dest) = world
        .objects
        .get_component::<Position>(&target_oid)
        .copied()
    {
        crate::game_loop::npc::ai::move_npc_to(world, summon_oid, dest.x, dest.y, dest.z);
    }
}

/// Also orders pets, which carry the same `ServitorOf` link. Checks nothing:
/// callers run `can_attack` first (Betray deliberately does not).
pub(crate) fn summon_attack(world: &mut World, summon_oid: i32, target_oid: i32) -> bool {
    if super::owner_of(world, summon_oid).is_none() {
        return false;
    }
    world
        .objects
        .remove_component::<SummonCastOrder>(&summon_oid);
    // An ordered attack stops the trailing, or the summon would drift home
    // between swings.
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = false;
    }
    force_attack_target(world, summon_oid, target_oid);
    crate::game_loop::npc::fake_player::flag_striker(world, summon_oid, target_oid);
    true
}

/// The 3000 range is measured from the owner, the path check from `geo_from`.
/// Returns whether the attack was ordered.
pub(crate) fn summon_attack_order(
    world: &mut World,
    summon_oid: i32,
    target_oid: i32,
    ctrl_pressed: bool,
    geo_from: i32,
) -> bool {
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return false;
    };
    let Some(distance) =
        crate::game_loop::space::distance::distance_3d(world, owner_oid, target_oid)
    else {
        return false;
    };
    let reachable = positions_of(world, geo_from, target_oid).is_some_and(|(f, t)| {
        world
            .geo_of(geo_from)
            .can_move_to_target(f.x, f.y, f.z, t.x, t.y, t.z)
    });
    if distance > 3000.0 || !reachable {
        set_follow_intention(world, summon_oid);
        return false;
    }
    if !can_attack(world, summon_oid, owner_oid, target_oid, ctrl_pressed) {
        return false;
    }
    summon_attack(world, summon_oid, target_oid)
}

fn can_attack(
    world: &mut World,
    summon_oid: i32,
    owner_oid: i32,
    target_oid: i32,
    ctrl_pressed: bool,
) -> bool {
    use network::server_packets::sm_ids;

    if target_oid == summon_oid || target_oid == owner_oid {
        return false;
    }
    let npc_id = npc_template_id(world, summon_oid).unwrap_or(0);
    if is_passive_summon(npc_id) {
        helpers::send_to_player(world, owner_oid, server_packets::action_failed());
        return false;
    }
    let refuse = |world: &World, sm: i16| {
        helpers::send_sm_bare_to_player(world, owner_oid, sm);
        helpers::send_to_player(world, owner_oid, server_packets::action_failed());
    };
    if crate::game_loop::skills::abnormal::flags_of(world, summon_oid)
        & data::model::skill::effect_flag::BETRAYED
        != 0
    {
        refuse(
            world,
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
        );
        return false;
    }
    let owner_level = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map_or(0, |p| p.level);
    if world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&summon_oid)
        .is_some_and(|p| p.level - owner_level > 20)
    {
        refuse(world, sm_ids::YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL);
        return false;
    }
    if crate::game_loop::olympiad::matches::is_held_back(world, owner_oid) {
        helpers::send_to_player(world, owner_oid, server_packets::action_failed());
        return false;
    }
    if crate::game_loop::combat::pvp::is_siege_friend(world, owner_oid, target_oid) {
        refuse(
            world,
            sm_ids::FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE,
        );
        return false;
    }
    if crate::game_loop::space::zones::is_inside_peace_zone(world, summon_oid, target_oid) {
        helpers::send_sm_bare_to_player(
            world,
            owner_oid,
            sm_ids::YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE,
        );
        return false;
    }
    if world
        .objects
        .has_component::<data::model::components::combat::LockedTarget>(&summon_oid)
    {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::FAILED_TO_CHANGE_ENMITY);
        return false;
    }
    // Summons can attack NPCs even when the owner cannot. Other targets not
    // open to attack need Ctrl, else the summon only goes to them.
    if !auto_attackable_by(world, target_oid, owner_oid)
        && !ctrl_pressed
        && !helpers::is_npc(world, target_oid)
    {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        crate::game_loop::npc::ai::clear_aggro(world, summon_oid);
        crate::game_loop::npc::ai::set_active_intention(world, summon_oid);
        set_follow_status(world, summon_oid, false);
        walk_to(world, summon_oid, target_oid);
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::INVALID_TARGET);
        return false;
    }
    !world
        .objects
        .has_component::<data::model::door::Door>(&target_oid)
        || crate::game_loop::npc::npc_template(world, summon_oid)
            .and_then(|t| t.race)
            .is_some_and(|r| r == data::enums::Race::SiegeWeapon as i32)
}

fn auto_attackable_by(world: &World, target_oid: i32, attacker_oid: i32) -> bool {
    match super::owner_of(world, target_oid) {
        Some(target_owner) => crate::game_loop::combat::pvp::is_player_auto_attackable(
            world,
            attacker_oid,
            target_owner,
        ),
        None => target::attackable::is_auto_attackable(world, attacker_oid, target_oid),
    }
}

fn held_back_before_battle(
    world: &World,
    owner_oid: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    let held =
        skill.is_bad() && crate::game_loop::olympiad::matches::is_held_back(world, owner_oid);
    if held {
        helpers::send_to_player(world, owner_oid, server_packets::action_failed());
    }
    held
}

/// Drops the target and any pending cast. A rooted or stunned summon ignores
/// the order.
pub(crate) fn summon_stop(world: &mut World, summon_oid: i32) -> bool {
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, summon_oid) {
        return false;
    }
    crate::game_loop::npc::ai::stop_npc(world, summon_oid);
    set_active(world, summon_oid);
    true
}

pub(super) fn set_active(world: &mut World, summon_oid: i32) {
    drop_orders(world, summon_oid);
    let follow = !is_on_hold(world, summon_oid);
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&summon_oid) {
        l.following = follow;
    }
}

/// Also puts the summon on Hold.
pub(crate) fn summon_idle(world: &mut World, summon_oid: i32) {
    set_follow_intention(world, summon_oid);
    set_follow_status(world, summon_oid, false);
}

pub(crate) fn on_owner_death(world: &mut World, owner_oid: i32) {
    use network::server_packets::sm_ids;
    for servitor in servitors_of(world, owner_oid) {
        if crate::game_loop::skills::abnormal::flags_of(world, servitor)
            & data::model::skill::effect_flag::BETRAYED
            != 0
        {
            helpers::send_sm_bare_to_player(
                world,
                owner_oid,
                sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
            );
            continue;
        }
        summon_stop(world, servitor);
    }
}

/// Returns the new follow flag. While the summon attacks or casts, only the
/// flag flips; it decides what happens afterwards.
pub(crate) fn summon_toggle_follow(world: &mut World, summon_oid: i32) -> Option<bool> {
    if !world.objects.has_component::<ServitorOf>(&summon_oid) {
        return None;
    }
    let start_follow = is_on_hold(world, summon_oid);
    if start_follow {
        world.objects.remove_component::<SummonHold>(&summon_oid);
    } else {
        world.objects.add_components(&summon_oid, SummonHold);
    }
    let busy = is_attacking(world, summon_oid)
        || world.objects.has_component::<SummonCastOrder>(&summon_oid)
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&summon_oid);
    if !busy {
        set_follow_status(world, summon_oid, start_follow);
    }
    Some(start_follow)
}

/// Walks to where the target stands now, without chasing, and leaves the summon
/// on Hold. The caller does the refusal checks.
pub(crate) fn summon_move_to_target(world: &mut World, summon_oid: i32, target_oid: i32) -> bool {
    let Some(dest) = world
        .objects
        .get_component::<Position>(&target_oid)
        .copied()
    else {
        return false;
    };
    drop_orders(world, summon_oid);
    set_follow_status(world, summon_oid, false);
    crate::game_loop::npc::ai::move_npc_to(world, summon_oid, dest.x, dest.y, dest.z);
    true
}

/// Also releases Hold.
pub(super) fn follow_after_teleport(world: &mut World, summon_oid: i32) {
    set_follow_intention(world, summon_oid);
    world.objects.remove_component::<SummonHold>(&summon_oid);
}

/// A betrayed servitor obeys nothing and is skipped, except in `ServitorMove`
/// and `UnsummonServitor`, where it ends the loop.
pub(crate) fn handle_servitor_action(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    handler: &str,
    option: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    use network::server_packets::sm_ids;

    let servitors = servitors_of(world, owner_oid);
    if servitors.is_empty() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_A_SERVITOR);
        return;
    }
    let betrayed = |world: &World, servitor: i32| {
        crate::game_loop::skills::abnormal::flags_of(world, servitor)
            & data::model::skill::effect_flag::BETRAYED
            != 0
    };
    let unresponsive = |world: &World| {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
        );
    };
    match handler {
        // Betrayal is checked on the first servitor, not the one being ordered.
        "ServitorSkillUse" => {
            let any = servitors[0];
            for servitor in servitors {
                if betrayed(world, any) {
                    unresponsive(world);
                    continue;
                }
                use_servitor_skill(
                    world,
                    owner_oid,
                    servitor,
                    option,
                    ctrl_pressed,
                    shift_pressed,
                );
            }
        }
        "ServitorAttack" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            for servitor in servitors {
                summon_attack_order(world, servitor, target_oid, ctrl_pressed, owner_oid);
            }
        }
        "ServitorStop" => {
            for servitor in servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    continue;
                }
                summon_stop(world, servitor);
            }
        }
        "ServitorMove" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            for servitor in servitors {
                if target_oid == servitor
                    || crate::game_loop::skills::abnormal::is_movement_disabled(world, servitor)
                {
                    continue;
                }
                if betrayed(world, servitor) {
                    unresponsive(world);
                    return;
                }
                summon_move_to_target(world, servitor, target_oid);
            }
        }
        // Option 1 is passive, 2 is defending.
        "ServitorMode" => {
            let defending = match option {
                1 => false,
                2 => true,
                _ => return,
            };
            for servitor in servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    continue;
                }
                if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&servitor) {
                    l.defending = defending;
                }
            }
        }
        "UnsummonServitor" => {
            for &servitor in &servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    return;
                }
                if is_engaged(world, servitor) {
                    helpers::send_sm_bare_to_client(
                        world,
                        client_id,
                        sm_ids::A_SERVITOR_WHOM_IS_ENGAGED_IN_BATTLE_CANNOT_BE_DE_ACTIVATED,
                    );
                    return;
                }
            }
            match target::current(world, owner_oid) {
                Some(target) if servitors.contains(&target) => {
                    unsummon(world, target);
                }
                _ => {
                    for servitor in servitors {
                        unsummon(world, servitor);
                    }
                }
            }
        }
        "ServitorHold" => {
            for servitor in servitors {
                if betrayed(world, servitor) {
                    unresponsive(world);
                    continue;
                }
                summon_toggle_follow(world, servitor);
            }
        }
        other => tracing::warn!("servitor action: no arm for handler {other}"),
    }
}

fn is_engaged(world: &World, summon_oid: i32) -> bool {
    let mid_swing = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&summon_oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    mid_swing
        || crate::game_loop::client::user_commands::in_combat(world, summon_oid)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, summon_oid)
}

pub(crate) fn handle_pet_action(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    handler: &str,
    option: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    use network::server_packets::sm_ids;

    if handler == "PetSkillUse" && target::current(world, owner_oid).is_none() {
        return;
    }

    let Some(pet_oid) = pet_of(world, owner_oid) else {
        helpers::send_sm_and_action_failed(world, client_id, sm_ids::YOU_DO_NOT_HAVE_A_PET, &[]);
        return;
    };
    if is_uncontrollable(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET,
            &[],
        );
        return;
    }
    let betrayed = crate::game_loop::skills::abnormal::flags_of(world, pet_oid)
        & data::model::skill::effect_flag::BETRAYED
        != 0;
    if betrayed {
        // `UnsummonPet` deliberately answers with the hunger message here; the
        // other pet orders send the unresponsive one.
        let msg = if handler == "UnsummonPet" {
            sm_ids::WHEN_YOUR_PET_S_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET
        } else {
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS
        };
        helpers::send_sm_and_action_failed(world, client_id, msg, &[]);
        return;
    }

    match handler {
        "PetAttack" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            summon_attack_order(world, pet_oid, target_oid, ctrl_pressed, pet_oid);
        }
        "PetStop" => {
            summon_stop(world, pet_oid);
        }
        "PetMove" => {
            let Some(target_oid) = target::current(world, owner_oid) else {
                return;
            };
            if target_oid == pet_oid
                || crate::game_loop::skills::abnormal::is_movement_disabled(world, pet_oid)
            {
                return;
            }
            summon_move_to_target(world, pet_oid, target_oid);
        }
        "UnsummonPet" => unsummon_pet(world, client_id, owner_oid, pet_oid),
        "PetSkillUse" => use_pet_skill(
            world,
            client_id,
            owner_oid,
            pet_oid,
            option,
            ctrl_pressed,
            shift_pressed,
        ),
        "PetHold" => {
            summon_toggle_follow(world, pet_oid);
        }
        other => tracing::warn!("pet action: no arm for handler {other}"),
    }
}

fn unsummon_pet(world: &mut World, client_id: u32, owner_oid: i32, pet_oid: i32) {
    use network::server_packets::sm_ids;
    if helpers::is_dead(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::DEAD_PETS_CANNOT_BE_RETURNED_TO_THEIR_SUMMONING_ITEM,
            &[],
        );
        return;
    }
    if is_engaged(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::A_PET_CANNOT_BE_UNSUMMONED_DURING_BATTLE,
            &[],
        );
        return;
    }
    if is_hungry(world, pet_oid) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_MAY_NOT_RESTORE_A_HUNGRY_PET,
            &[],
        );
        return;
    }
    // Must run before the unsummon, or the session's hp, exp and food changes
    // are lost.
    sync_pet_row(world, owner_oid);
    unsummon(world, pet_oid);
}

/// The level comes from `PetData` by pet level, not from the NPC template; 0
/// means not this pet's skill.
fn use_pet_skill(
    world: &mut World,
    client_id: u32,
    owner_oid: i32,
    pet_oid: i32,
    skill_id: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    use network::server_packets::sm_ids;

    let (pet_level, owner_level) = (
        world
            .objects
            .get_component::<data::model::components::summons::PetOf>(&pet_oid)
            .map_or(0, |p| p.level),
        world
            .objects
            .get_component::<data::model::Player>(&owner_oid)
            .map_or(0, |p| p.level),
    );
    if pet_level - owner_level > 20 {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOUR_PET_IS_TOO_HIGH_LEVEL_TO_CONTROL,
            &[],
        );
        return;
    }

    let max_skill_level = world.data.skill_data.max_level(skill_id);
    let level = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .map_or(0, |t| {
            t.available_level(skill_id, pet_level, max_skill_level)
        });
    if level > 0
        && let Some(skill) = skills::skill_by_id(world, skill_id, level)
    {
        let force_use =
            skill.target_type == data::model::skill::target::TargetType::Self_ || ctrl_pressed;
        summon_use_magic(world, owner_oid, pet_oid, &skill, force_use, shift_pressed);
    }
}

/// A player or summon target the owner could not attack needs `forceUse`. With
/// `dont_move`, a target out of cast range counts as no target.
pub(crate) fn summon_use_magic(
    world: &mut World,
    owner_oid: i32,
    summon_oid: i32,
    skill: &data::model::skill::Skill,
    force_use: bool,
    dont_move: bool,
) -> bool {
    use data::model::skill::target::{OperateType, TargetType};
    use network::server_packets::sm_ids;

    if helpers::is_dead(world, summon_oid) || skill.operate_type == OperateType::Passive {
        return false;
    }
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&summon_oid)
    {
        return false;
    }

    let self_targeted = matches!(skill.target_type, TargetType::Self_ | TargetType::None_);
    let target_oid = if skill.target_type == TargetType::OwnerPet {
        Some(owner_oid)
    } else {
        match target::current(world, owner_oid) {
            Some(current) => {
                let current_player = world
                    .objects
                    .has_component::<data::model::Player>(&current)
                    .then_some(current)
                    .or_else(|| super::owner_of(world, current));
                if !force_use
                    && let Some(tp) = current_player
                    && !crate::game_loop::combat::pvp::is_player_auto_attackable(
                        world, owner_oid, tp,
                    )
                {
                    helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::INVALID_TARGET);
                    return false;
                }
                if self_targeted {
                    Some(summon_oid)
                } else if dont_move && !in_cast_range(world, summon_oid, current, skill) {
                    None
                } else {
                    Some(current)
                }
            }
            None => self_targeted.then_some(summon_oid),
        }
    };
    let Some(target_oid) = target_oid else {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return false;
    };

    if skills::cast::is_reuse_locked(world, summon_oid, skill) {
        helpers::send_sm_bare_to_player(
            world,
            owner_oid,
            sm_ids::THAT_PET_SERVITOR_SKILL_CANNOT_BE_USED_BECAUSE_IT_IS_RECHARGING,
        );
        return false;
    }
    let (cur_hp, cur_mana) = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&summon_oid)
        .map_or((0.0, 0.0), |v| (v.cur_hp, v.cur_mp));
    if cur_mana < f64::from(skill.mp_consume + skill.mp_initial_consume) {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::NOT_ENOUGH_MP);
        return false;
    }
    if cur_hp <= f64::from(skill.hp_consume) {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::NOT_ENOUGH_HP);
        return false;
    }
    if skills::conditions::check_cast(world, summon_oid, skill, target_oid).is_err() {
        helpers::send_to_player(world, owner_oid, server_packets::action_failed());
        return false;
    }
    if held_back_before_battle(world, owner_oid, skill) {
        return false;
    }

    if in_cast_range(world, summon_oid, target_oid, skill) {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        crate::game_loop::npc::ai::stop_npc(world, summon_oid);
        return crate::game_loop::npc::cast::cast_ordered_by_owner(
            world, summon_oid, target_oid, skill,
        );
    }
    world.objects.add_components(
        &summon_oid,
        SummonCastOrder {
            skill_id: skill.id,
            skill_level: skill.level,
            target_object_id: target_oid,
        },
    );
    walk_to(world, summon_oid, target_oid);
    true
}

/// The skill and its level come from `PetSkillData`, not the NPC template; a
/// skill not listed there does nothing.
pub(crate) fn use_servitor_skill(
    world: &mut World,
    owner_oid: i32,
    servitor_oid: i32,
    skill_id: i32,
    ctrl_pressed: bool,
    shift_pressed: bool,
) {
    let level = npc_template_id(world, servitor_oid)
        .and_then(|id| world.data.npc_data.get(id))
        .map_or(0, |t| {
            let max = world.data.skill_data.max_level(skill_id);
            world
                .data
                .pet_skills
                .available_level(t.id, t.level, skill_id, max)
        });
    if level == 0 {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, level) else {
        return;
    };
    let force_use =
        skill.target_type == data::model::skill::target::TargetType::Self_ || ctrl_pressed;
    summon_use_magic(
        world,
        owner_oid,
        servitor_oid,
        &skill,
        force_use,
        shift_pressed,
    );
}

const AVOID_RADIUS: i32 = 70;

pub(crate) fn avoid_attack(world: &mut World, summon_oid: i32, attacker_oid: i32) {
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&summon_oid)
    {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return;
    };
    if owner_oid == attacker_oid {
        return;
    }
    let Some((owner, me)) = positions_of(world, owner_oid, summon_oid) else {
        return;
    };
    if owner.distance_3d(&me) > f64::from(2 * AVOID_RADIUS) {
        return;
    }
    world.objects.add_components(
        &summon_oid,
        data::model::components::summons::SummonAvoidPending,
    );
    world.scheduler.schedule(
        world.tick + 1,
        crate::game_loop::scheduler::ScheduledTask::SummonAvoid { summon_oid },
    );
}

pub(crate) fn summon_avoid_run(world: &mut World, summon_oid: i32) {
    if !world
        .objects
        .has_component::<data::model::components::summons::SummonAvoidPending>(&summon_oid)
    {
        return;
    }
    let following = world
        .objects
        .get_component::<ServitorOf>(&summon_oid)
        .is_some_and(|l| l.following);
    if !following
        || is_attacking(world, summon_oid)
        || world.objects.has_component::<SummonCastOrder>(&summon_oid)
        || world
            .objects
            .has_component::<data::model::components::summons::SummonPickup>(&summon_oid)
    {
        return;
    }
    world
        .objects
        .remove_component::<data::model::components::summons::SummonAvoidPending>(&summon_oid);
    if world
        .objects
        .has_component::<data::model::components::space::Movement>(&summon_oid)
        || helpers::is_dead(world, summon_oid)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, summon_oid)
        || world
            .objects
            .get_component::<data::model::components::stats::Speeds>(&summon_oid)
            .is_none_or(|s| s.move_speed() <= 0.0)
    {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return;
    };
    let Some((owner, me)) = positions_of(world, owner_oid, summon_oid) else {
        return;
    };
    let (dx, dy) = (f64::from(owner.x - me.x), f64::from(owner.y - me.y));
    let turn = f64::from(world.roll(181) - 90).to_radians();
    let angle = turn + dy.atan2(dx);
    let tx = owner.x + (f64::from(AVOID_RADIUS) * angle.cos()).to_i32();
    let ty = owner.y + (f64::from(AVOID_RADIUS) * angle.sin()).to_i32();
    crate::game_loop::npc::ai::movement::walk_if_clear(world, summon_oid, &me, tx, ty);
}

fn defend_attack(world: &mut World, summon_oid: i32, attacker_oid: i32) {
    let swinging = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&summon_oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if swinging
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&summon_oid)
    {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, summon_oid) else {
        return;
    };
    let Some(distance) =
        crate::game_loop::space::distance::distance_3d(world, summon_oid, owner_oid)
    else {
        return;
    };
    if distance > 3000.0 {
        set_follow_intention(world, summon_oid);
    } else if owner_oid != attacker_oid
        && !world
            .objects
            .has_component::<data::model::components::space::Movement>(&summon_oid)
        && can_attack(world, summon_oid, owner_oid, attacker_oid, false)
    {
        summon_attack(world, summon_oid, attacker_oid);
    }
}

pub(crate) fn defend_owner(world: &mut World, owner_oid: i32, attacker_oid: i32) {
    for summon_oid in servitors_of(world, owner_oid) {
        let defending = world
            .objects
            .get_component::<ServitorOf>(&summon_oid)
            .is_some_and(|l| l.defending);
        if defending {
            defend_attack(world, summon_oid, attacker_oid);
        }
    }
}

/// When the owner has servitors, only the defending servitors react (a struck
/// pet does not); with none, the struck summon defends alone.
pub(crate) fn all_servitors_defend(world: &mut World, summon_oid: i32, attacker_oid: i32) {
    match super::owner_of(world, summon_oid) {
        Some(owner_oid) if !servitors_of(world, owner_oid).is_empty() => {
            defend_owner(world, owner_oid, attacker_oid);
        }
        _ => defend_attack(world, summon_oid, attacker_oid),
    }
}

pub(crate) fn summon_follows(world: &World, summon_oid: i32) -> bool {
    world.comp_is::<ServitorOf>(summon_oid, |l| l.following)
}

/// The caller has already run the use-condition checks. Returns whether the
/// cast started or the order was taken.
pub(crate) fn summon_cast_intention(
    world: &mut World,
    summon_oid: i32,
    target_oid: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    if in_cast_range(world, summon_oid, target_oid, skill) {
        world
            .objects
            .remove_component::<SummonCastOrder>(&summon_oid);
        crate::game_loop::npc::ai::stop_npc(world, summon_oid);
        return crate::game_loop::npc::cast::cast_checked(world, summon_oid, target_oid, skill);
    }
    world.objects.add_components(
        &summon_oid,
        SummonCastOrder {
            skill_id: skill.id,
            skill_level: skill.level,
            target_object_id: target_oid,
        },
    );
    walk_to(world, summon_oid, target_oid);
    true
}
