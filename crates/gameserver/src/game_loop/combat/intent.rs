use super::combatant;
use super::do_auto_attack;
use super::target;
use super::target_is_dead;
use crate::game_loop::helpers;
use crate::game_loop::space::position::maybe_position;
use data::model::components;

use crate::game_loop::space::position;
use data::model::PlayerIntent;

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets::sm_ids;

pub(crate) mod ai_target;
pub(crate) mod chase;
pub(crate) mod door;
pub(crate) mod interact;
use ai_target::{
    cast_target_reachable, gone_target_spot, left_world, set_player_idle_intention,
    set_player_intention,
};
use chase::{maybe_move_to_pawn, maybe_move_to_pawn_oid, stop_follow};
use door::do_door_swing;
use interact::{player_follow_think, player_interact_think, player_pickup_think};

pub(crate) fn handle_attack_request(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::AttackRequest::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world
        .objects
        .has_component::<data::model::Player>(&object_id)
    {
        return;
    }

    if crate::game_loop::activities::fishing::in_boat(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THIS_IS_NOT_ALLOWED_WHILE_RIDING_A_FERRY_OR_BOAT,
            &[],
        );
        return;
    }
    if crate::game_loop::moderation::bot_report::is_action_blocked(world, object_id, -1) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            &[],
        );
        return;
    }
    if maybe_position(world, pkt.object_id).is_none() {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if (crate::game_loop::skills::abnormal::is_targeting_disabled(world, object_id)
        || !target::is_targetable(world, pkt.object_id))
        && !helpers::is_gm(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if helpers::instance_of(world, pkt.object_id) != helpers::instance_of(world, object_id)
        || (world
            .objects
            .has_component::<data::model::Player>(&pkt.object_id)
            && crate::game_loop::space::visibility::char_info_sight(
                world,
                pkt.object_id,
                object_id,
            )
            .is_none())
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);

    // A request on an unselected object only selects it; the next request
    // attacks.
    if target::current(world, object_id) != Some(pkt.object_id)
        && world
            .objects
            .get_component::<data::model::components::combat::ItemTargetRef>(&object_id)
            .is_none_or(|t| t.0 != pkt.object_id)
    {
        target::on_action(world, client_id, object_id, pkt.object_id, false);
        return;
    }

    if helpers::is_dead(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::skills::abnormal::is_physical_attack_muted(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if crate::game_loop::events::block_checker::arena_of(world, object_id).is_some() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if pkt.object_id == object_id
        || world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::character::requests::active_requester(world, object_id).is_some()
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // The shift byte is ignored: a shift-click walks the target down like a
    // plain one.
    attack_intent(world, client_id, object_id, pkt.object_id, true);
}

pub(crate) fn start_attack_intent(world: &mut World, client_id: u32, object_id: i32, target: i32) {
    attack_intent(world, client_id, object_id, target, false);
}

/// `forced` lets a non-auto-attackable NPC be engaged when it can be attacked
/// or the access level allows peace attacks.
pub(crate) fn attack_intent(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target_object_id: i32,
    forced: bool,
) {
    if crate::game_loop::space::observation::refuse_spectator(world, client_id, object_id) {
        return;
    }
    let target_is_playable = world
        .objects
        .has_component::<data::model::Player>(&target_object_id)
        || world
            .objects
            .has_component::<components::summons::ServitorOf>(&target_object_id);
    if target_is_playable
        && (crate::game_loop::combat::pvp::protection_blessing_blocks(
            world,
            object_id,
            target_object_id,
        ) || crate::game_loop::combat::pvp::cursed_weapon_blocks(
            world,
            object_id,
            target_object_id,
            false,
        ))
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THAT_IS_AN_INCORRECT_TARGET,
            &[],
        );
        return;
    }
    if target_is_playable && crate::game_loop::olympiad::in_match(world, object_id) {
        use crate::game_loop::olympiad::matches::{is_fighting, same_match};
        let owner = crate::game_loop::combat::pvp::acting_player(world, target_object_id);
        if crate::game_loop::olympiad::in_match(world, owner)
            && (!is_fighting(world, object_id) || !same_match(world, object_id, owner))
        {
            helpers::send_action_failed(world, client_id);
            return;
        }
    }
    let target_is_player = world
        .objects
        .has_component::<data::model::Player>(&target_object_id);
    let target_dead = target_is_dead(world, target_object_id);
    if target_is_player {
        if target_dead {
            helpers::send_action_failed(world, client_id);
            return;
        }
        if crate::game_loop::space::zones::is_inside_peace_zone(world, object_id, target_object_id)
        {
            if let Some(client_id) = helpers::client_for_player(world, object_id) {
                helpers::send_sm_and_action_failed(
                    world,
                    client_id,
                    sm_ids::YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE,
                    &[],
                );
            }
            return;
        }
    } else {
        let attackable = target::attackable::is_auto_attackable(world, object_id, target_object_id)
            || (forced && forced_npc_attack_allowed(world, object_id, target_object_id));
        if !attackable || target_dead {
            helpers::send_action_failed(world, client_id);
            return;
        }
    }
    if crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || crate::game_loop::skills::abnormal::skills_disabled_or_casting(world, object_id)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Attacking the same target again only answers `ActionFailed` (the client
    // freezes without it); the chase and swing loop are left as they are.
    if is_attacking(world, object_id, target_object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    resume_attack_intent(world, object_id, target_object_id);
}

fn is_attacking(world: &World, object_id: i32, target_object_id: i32) -> bool {
    world.comp_is::<components::combat::Intent>(object_id, |i| {
        i.0 == PlayerIntent::Attack { target_object_id }
    })
}

fn forced_npc_attack_allowed(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if crate::game_loop::npc::npc_template(world, target_oid)
        .is_some_and(|t| t.type_name == "Artefact")
    {
        return false;
    }
    target::attackable::npc_can_be_attacked(world, target_oid)
        || world
            .objects
            .get_component::<data::model::Player>(&attacker_oid)
            .is_some_and(|p| p.access_level_def(&world.data).allow_peace_attack)
}

pub(crate) fn resume_attack_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    set_player_intention(world, object_id, PlayerIntent::Attack { target_object_id });
    player_attack_think(world, object_id);
}

pub(crate) fn player_combat_tick(world: &mut World) {
    // A follow latch is cleared here when its intention is gone, so every
    // switch of intention does not have to do it.
    let mut orphaned: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::Player, &components::space::Following)>(|(p, _)| {
            orphaned.push(p.object_id);
        });
    for object_id in orphaned {
        if !world
            .objects
            .has_component::<components::combat::Intent>(&object_id)
        {
            stop_follow(world, object_id);
        }
    }

    let mut ids: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::Player, &components::combat::Intent)>(|(p, _)| {
            ids.push(p.object_id);
        });
    for object_id in ids {
        // A move clicked mid-swing is replayed when the swing ends, before the
        // think, so a target dying with the swing does not drop it.
        if matches!(
            world
                .objects
                .get_component::<components::combat::QueuedAction>(&object_id),
            Some(components::combat::QueuedAction::Move { .. })
        ) && !world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
            && !helpers::is_dead(world, object_id)
        {
            let (swing_end, finish_cancelled) = world
                .objects
                .get_component::<components::combat::AttackState>(&object_id)
                .map_or((0, false), |st| (st.attack_end_tick, st.finish_cancelled));
            if swing_end > world.tick
                || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
            {
                continue;
            }
            // A swing aborted by anything else gets no replay: the move stays
            // saved and the intention thinks on.
            if swing_end == world.tick && !finish_cancelled {
                run_queued_action(world, object_id, false);
                if !world
                    .objects
                    .has_component::<components::combat::Intent>(&object_id)
                {
                    continue;
                }
            }
        }
        match world
            .objects
            .get_component::<components::combat::Intent>(&object_id)
            .copied()
        {
            Some(components::combat::Intent(PlayerIntent::Attack { .. })) => {
                player_attack_think(world, object_id);
            }
            Some(components::combat::Intent(PlayerIntent::Cast { .. })) => {
                player_cast_think(world, object_id);
            }
            Some(components::combat::Intent(PlayerIntent::Interact { .. })) => {
                player_interact_think(world, object_id);
            }
            Some(components::combat::Intent(PlayerIntent::PickUp { .. })) => {
                player_pickup_think(world, object_id);
            }
            Some(components::combat::Intent(PlayerIntent::Follow { .. })) => {
                player_follow_think(world, object_id);
            }
            None => {}
        }
    }
}

fn player_attack_think(world: &mut World, object_id: i32) {
    let Some(player) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
    else {
        return;
    };
    let Some(components::combat::Intent(PlayerIntent::Attack { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };

    if world
        .objects
        .has_component::<components::combat::AttackDormant>(&object_id)
    {
        return;
    }
    let dead = helpers::is_dead(world, object_id);
    if dead
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    // The think runs every tick, so a stunned, asleep or paralysed player must
    // be stopped here or keeps swinging.
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id) {
        return;
    }
    let gone = gone_target_spot(world, object_id, target_object_id);
    if gone.is_none() && target_is_dead(world, target_object_id) {
        set_player_idle_intention(world, object_id);
        world
            .objects
            .remove_component::<components::combat::AiTarget>(&object_id);
        return;
    }
    let _ = player;
    if world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick)
    {
        return;
    }
    if world
        .objects
        .get_component::<components::combat::AttackThinkHold>(&object_id)
        .is_some_and(|h| h.until_tick > world.tick)
    {
        return;
    }
    if matches!(
        world
            .objects
            .get_component::<components::combat::QueuedAction>(&object_id),
        Some(components::combat::QueuedAction::Skill { .. })
    ) {
        run_queued_action(world, object_id, false);
        if world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
            || !is_attacking(world, object_id, target_object_id)
        {
            return;
        }
    }

    let Some(attacker) = combatant(world, object_id) else {
        return;
    };
    let Some(target) = combatant(world, target_object_id).or(gone) else {
        return;
    };
    if maybe_move_to_pawn(
        world,
        object_id,
        target_object_id,
        &target,
        attacker.atk_range,
    ) {
        return;
    }
    position::stop_movement(world, object_id);
    if left_world(world, target_object_id) {
        set_player_idle_intention(world, object_id);
        if let Some(cid) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, cid);
        }
        return;
    }
    if world
        .objects
        .has_component::<data::model::door::Door>(&target_object_id)
    {
        do_door_swing(world, object_id, target_object_id);
    } else {
        do_auto_attack(world, object_id, target_object_id);
    }
}

pub(crate) fn player_cast_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::Cast {
        skill_id,
        skill_level,
        skill_sub_level,
        ctrl,
        shift,
        target_object_id,
    })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    if helpers::is_dead(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    let Some(skill) =
        crate::game_loop::skills::skill_as_known(world, skill_id, skill_level, skill_sub_level)
    else {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
        return;
    };
    // The geodata reachability test applies only to a skill with a negative
    // effect and an affect range.
    if skill.is_bad()
        && skill.affect_range > 0
        && !cast_target_reachable(world, object_id, target_object_id)
    {
        set_player_idle_intention(world, object_id);
        world
            .objects
            .remove_component::<components::combat::AiTarget>(&object_id);
        return;
    }
    // A cast target that left the world is walked to at its last spot, and the
    // arrival's cast refuses it.
    let walking = if maybe_position(world, target_object_id).is_some() {
        maybe_move_to_pawn_oid(world, object_id, target_object_id, skill.cast_range)
    } else if let Some(pawn) = gone_target_spot(world, object_id, target_object_id) {
        maybe_move_to_pawn(world, object_id, target_object_id, &pawn, skill.cast_range)
    } else {
        position::is_moving(world, object_id)
    };
    if walking {
        return;
    }
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::CastTargetLastSeen>(&object_id);
    position::stop_movement(world, object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    crate::game_loop::skills::cast::do_cast(
        world,
        client_id,
        object_id,
        &skill,
        target_object_id,
        ctrl,
        shift,
    );
}

/// Replays go through the normal handlers, so they are re-validated like a
/// fresh click. Does nothing while casting, mid-swing or dead.
pub(crate) fn run_queued_action(world: &mut World, object_id: i32, after_cast: bool) {
    use data::model::components::combat::{AttackState, Casting, PendingEquip, QueuedAction};
    let action = world
        .objects
        .get_component::<QueuedAction>(&object_id)
        .copied();
    let equip = world
        .objects
        .get_component::<PendingEquip>(&object_id)
        .copied();
    if action.is_none() && equip.is_none() {
        return;
    }
    if world.objects.has_component::<Casting>(&object_id)
        || world
            .objects
            .get_component::<AttackState>(&object_id)
            .is_some_and(|st| st.attack_end_tick > world.tick)
        || helpers::is_dead(world, object_id)
    {
        return;
    }
    world.objects.remove_component::<QueuedAction>(&object_id);
    world.objects.remove_component::<PendingEquip>(&object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    if let Some(PendingEquip { item_object_id }) = equip
        && !(after_cast && matches!(action, Some(QueuedAction::Skill { .. })))
    {
        crate::game_loop::items::use_equipable_item(world, client_id, object_id, item_object_id);
    }
    let Some(action) = action else {
        return;
    };
    match action {
        QueuedAction::Move { x, y, z } => {
            // Still unable to act, it answers `ActionFailed` and saves the move
            // again: it survives after a cast but not after a swing.
            position::requests::on_intention_move_to(world, client_id, object_id, (x, y, z));
            if !after_cast {
                world.objects.remove_component::<QueuedAction>(&object_id);
            }
        }
        QueuedAction::Skill {
            skill_id,
            ctrl,
            shift,
        } => {
            if !after_cast {
                let level =
                    crate::game_loop::skills::known_level(world, object_id, skill_id).unwrap_or(1);
                let needed = world
                    .data
                    .skill_data
                    .get(skill_id, level)
                    .map_or(0, |s| s.mp_initial_consume);
                let mp = world
                    .objects
                    .get_component::<components::stats::Vitals>(&object_id)
                    .map_or(0.0, |v| v.cur_mp);
                if mp < f64::from(needed) {
                    return;
                }
                super::attack::recharge_soulshots(world, object_id);
            }
            crate::game_loop::skills::cast::use_magic(
                world, client_id, object_id, skill_id, ctrl, shift,
            );
        }
    }
}
