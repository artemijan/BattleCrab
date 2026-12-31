//! Sitting has two phases: sitting down sets the seated flag at once, standing
//! up clears it only after the animation. "Is seated" reads the flag, "may act"
//! reads the action block.

use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::Player;
use network::server_packets;

const WT_SITTING: i32 = 0;
const WT_STANDING: i32 = 1;

const ANIMATION_TICKS: u64 = 25;

/// While set, both sit and stand return at once, so a stale finish task cannot
/// unseat a player who has sat down again.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
struct SittingInProgress;

fn sitting_in_progress(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<SittingInProgress>(&object_id)
}

pub(crate) fn is_sitting(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.sitting)
}

/// The seated flag stands for the rest intention: while it is set, move,
/// follow, pick up, interact, attack and cast are refused.
pub(crate) fn is_resting(world: &World, object_id: i32) -> bool {
    is_sitting(world, object_id)
}

pub(crate) fn handle_sit_stand(world: &mut World, object_id: i32) {
    let moving = world
        .objects
        .has_component::<data::model::components::space::Movement>(&object_id);
    let fake_death = crate::game_loop::skills::abnormal::flags_of(world, object_id)
        & data::model::skill::effect_flag::FAKE_DEATH
        != 0;
    if moving && !is_sitting(world, object_id) && !fake_death {
        world
            .objects
            .remove_component::<data::model::components::social::CoupleAskNext>(&object_id);
        world
            .objects
            .add_components(&object_id, data::model::components::social::SitOnArrival);
        return;
    }
    use_sit(world, object_id);
}

pub(crate) fn on_arrived(world: &mut World, object_id: i32) {
    if world
        .objects
        .remove_component::<data::model::components::social::SitOnArrival>(&object_id)
        .is_some()
    {
        use_sit(world, object_id);
    }
}

pub(crate) fn on_move_intention(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<data::model::components::social::SitOnArrival>(&object_id);
}

const CHAIR_DISTANCE: f64 = 150.0;

fn use_sit(world: &mut World, object_id: i32) {
    if world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_mounted)
    {
        return;
    }
    // `ChairSit` goes to the player and is then broadcast including them, so
    // the sitter gets it twice. It is sent even when sitting is refused.
    let chair = crate::game_loop::combat::target::current(world, object_id).and_then(|t| {
        let static_id = world
            .objects
            .get_component::<data::model::static_object::StaticObj>(&t)?
            .static_id;
        let kind = world.data.static_object_data.get(static_id)?.kind;
        let (a, b) = (maybe_position(world, object_id)?, maybe_position(world, t)?);
        let near = f64::from(a.x - b.x).hypot(f64::from(a.y - b.y)) <= CHAIR_DISTANCE;
        (kind == 1 && near).then_some(static_id)
    });
    if let Some(static_id) = chair
        && !is_sitting(world, object_id)
    {
        let pkt = server_packets::chair_sit(object_id, static_id);
        crate::game_loop::helpers::send_to_player(world, object_id, pkt.clone());
        sit_down(world, object_id);
        broadcast::broadcast_including_self(world, object_id, &pkt);
        return;
    }
    // The fake death effect itself is removed, not only the pose, or the player
    // stays alike-dead. This does not also sit them down.
    if crate::game_loop::skills::abnormal::flags_of(world, object_id)
        & data::model::skill::effect_flag::FAKE_DEATH
        != 0
    {
        crate::game_loop::skills::effects::break_fake_death_on_damage(world, object_id);
        return;
    }
    if is_sitting(world, object_id) {
        stand_up(world, object_id);
    } else {
        sit_down(world, object_id);
    }
}

pub(crate) fn sit_down(world: &mut World, object_id: i32) {
    if sitting_in_progress(world, object_id) {
        return;
    }
    if world
        .objects
        .has_component::<data::model::components::combat::Casting>(&object_id)
    {
        send_sm_to_player(
            world,
            object_id,
            server_packets::sm_ids::S1_2,
            &[server_packets::SmParam::Text(
                "Cannot sit while casting.".into(),
            )],
        );
        return;
    }
    let mid_swing = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if is_sitting(world, object_id)
        || mid_swing
        || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
        || crate::game_loop::activities::fishing::is_fishing(world, object_id)
    {
        return;
    }

    // Clear only `attack_end_tick`: removing the whole `AttackState` also drops
    // `stance_until_tick`, and the combat stance would never end.
    if let Some(st) = world
        .objects
        .get_component_mut::<data::model::components::combat::AttackState>(&object_id)
    {
        st.attack_end_tick = 0;
    }
    world
        .objects
        .remove_component::<data::model::components::combat::Intent>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.sitting = true;
    }
    // Only the AI's own target (the `Intent`) is dropped; the player's
    // selection survives sitting down.
    world
        .objects
        .remove_component::<data::model::components::combat::AiTarget>(&object_id);
    world
        .objects
        .remove_component::<data::model::components::combat::MoveToIntent>(&object_id);
    world
        .objects
        .remove_component::<data::model::components::space::Movement>(&object_id);
    world.objects.add_components(&object_id, SittingInProgress);
    broadcast_wait_type(world, object_id, WT_SITTING);
    set_action_block(world, object_id, true);
    world.scheduler.schedule(
        world.tick + ANIMATION_TICKS,
        ScheduledTask::SitDownFinish { object_id },
    );
}

pub(crate) fn stand_up(world: &mut World, object_id: i32) {
    if sitting_in_progress(world, object_id) {
        return;
    }
    // A private store keeps its owner seated; closing the store stands them up.
    let refuses = !is_sitting(world, object_id)
        || world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.store_type != 0)
        || is_dead(world, object_id);
    if refuses {
        return;
    }
    // The sitting-in-progress flag is set before the Relax toggle ends.
    world.objects.add_components(&object_id, SittingInProgress);
    stop_relaxing(world, object_id);
    broadcast_wait_type(world, object_id, WT_STANDING);
    world.scheduler.schedule(
        world.tick + ANIMATION_TICKS,
        ScheduledTask::StandUpFinish { object_id },
    );
}

fn stop_relaxing(world: &mut World, object_id: i32) {
    use data::model::skill::effects::SkillEffect;
    let relaxes = |e: &SkillEffect| {
        matches!(
            e,
            SkillEffect::Relax { .. } | SkillEffect::ChameleonRest { .. }
        )
    };
    crate::game_loop::skills::effects::expire_buffs_where(world, object_id, |world, buff| {
        !buff.passive
            && crate::game_loop::skills::has_effect(world, buff.skill_id, buff.skill_level, relaxes)
    });
}

pub(crate) fn handle_sit_down_finish(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<SittingInProgress>(&object_id);
    set_action_block(world, object_id, false);
}

pub(crate) fn handle_stand_up_finish(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<SittingInProgress>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.sitting = false;
    }
    super::player_info::broadcast_user_info(world, object_id);
}

fn set_action_block(world: &mut World, object_id: i32, blocked: bool) {
    use data::model::components::combat::SitBlock;
    if blocked {
        world.objects.add_components(&object_id, SitBlock);
    } else {
        world.objects.remove_component::<SitBlock>(&object_id);
    }
}

pub(crate) fn broadcast_wait_type(world: &World, object_id: i32, wait_type: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let pkt = server_packets::change_wait_type(object_id, wait_type, pos.x, pos.y, pos.z);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}
