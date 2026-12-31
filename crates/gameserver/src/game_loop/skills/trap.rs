//! A trap is an NPC with a [`Trap`] component and a [`SummonerRef`], so
//! friend/foe checks act as its owner. Until it goes off, only [`can_be_seen`]
//! viewers get its packets.

use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::player::AdminFlags;
use data::model::components::space::{Position, RegionCell};
use data::model::components::summons::{SummonedNpcs, SummonerRef, Trap};
use data::model::region::regions_adjacent;
use data::model::skill::Skill;
use data::model::skill::target::{AffectObject, AffectScope};
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self, sm_ids};

const TICK_MS: i32 = 1000;

pub(crate) fn trap_of(world: &World, player_oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SummonedNpcs>(&player_oid)?
        .0
        .iter()
        .copied()
        .find(|oid| world.objects.has_component::<Trap>(oid))
}

pub(crate) fn is_trap(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Trap>(&oid)
}

/// A triggered trap's damage makes no hate.
pub(crate) fn is_triggered_trap(world: &World, oid: i32) -> bool {
    world.comp_is::<Trap>(oid, |t| t.triggered)
}

pub(crate) fn summon(world: &mut World, effected: i32, npc_id: i32, despawn_ms: i32) {
    if npc_id <= 0 {
        return;
    }
    let alive_player = world.objects.has_component::<Player>(&effected)
        && !helpers::is_alike_dead(world, effected);
    if !alive_player
        || crate::game_loop::space::observation::is_observing(world, effected)
        || crate::game_loop::olympiad::is_observing(world, effected)
        || world
            .objects
            .get_component::<Player>(&effected)
            .is_some_and(Player::is_mounted)
    {
        return;
    }
    if let Some(old) = trap_of(world, effected) {
        unsummon(world, old);
    }
    let Some(template) = world.data.npc_data.get(npc_id) else {
        return;
    };
    let skill = template.ai_skill_params.get("trap_skill").copied();
    let Some(pos) = world.objects.get_component::<Position>(&effected).copied() else {
        return;
    };
    let Some(oid) = crate::game_loop::npc::spawn::spawn_minion_npc_at(
        world,
        npc_id,
        pos.x,
        pos.y,
        pos.z,
        pos.heading,
        None,
    ) else {
        return;
    };
    let in_arena = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .any(|z| z.kind == data::zone_data::ZoneKind::Pvp)
        && crate::game_loop::combat::pvp::active_siege_residence(world, oid).is_none();
    let life_time_ms = if despawn_ms != 0 { despawn_ms } else { 30_000 };
    world.objects.add_components(
        &oid,
        (
            Trap {
                owner: Some(effected),
                skill,
                has_life_time: despawn_ms >= 0,
                life_time_ms,
                remaining_ms: life_time_ms,
                triggered: false,
                detected_by: Vec::new(),
                in_arena,
            },
            SummonerRef(effected),
            data::model::components::combat::TargetRef(None),
            AdminFlags {
                invul: true,
                ..Default::default()
            },
        ),
    );
    let owner_name = helpers::player_name_or_empty(world, effected);
    crate::game_loop::npc::set_npc_title(world, oid, owner_name);
    crate::game_loop::npc::add_summoned_npc(world, effected, oid);
    if skill.is_some() {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(TICK_MS),
            ScheduledTask::TrapTick { npc_oid: oid },
        );
    }
    if let Some(info) = crate::game_loop::space::visibility::npc_info_bytes(world, oid) {
        send_to_viewers(world, oid, &info);
    }
}

/// A trap with no owner waits for good and is hidden from everyone.
pub(crate) fn lay(
    world: &mut World,
    npc_id: i32,
    (x, y, z, heading): (i32, i32, i32, i32),
    instance: i32,
) -> Option<i32> {
    let template = world.data.npc_data.get(npc_id)?;
    let skill = template.ai_skill_params.get("trap_skill").copied();
    let oid =
        crate::game_loop::npc::spawn::spawn_minion_npc_at(world, npc_id, x, y, z, heading, None)?;
    world.objects.add_components(
        &oid,
        (
            Trap {
                skill,
                ..Default::default()
            },
            data::model::components::combat::TargetRef(None),
            AdminFlags {
                invul: true,
                ..Default::default()
            },
        ),
    );
    if instance != 0 {
        world
            .objects
            .add_components(&oid, data::model::components::space::InstanceId(instance));
        world.instances.record_npc(instance, oid);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(TICK_MS),
        ScheduledTask::TrapTick { npc_oid: oid },
    );
    Some(oid)
}

pub(crate) fn can_be_seen(world: &World, trap_oid: i32, viewer: i32) -> bool {
    let Some(trap) = world.objects.get_component::<Trap>(&trap_oid) else {
        return true;
    };
    if trap.detected_by.contains(&viewer) {
        return true;
    }
    let Some(owner) = trap.owner else {
        return false;
    };
    if viewer == owner {
        return true;
    }
    if world.objects.has_component::<Player>(&viewer) {
        if crate::game_loop::space::observation::is_observing(world, viewer)
            || crate::game_loop::olympiad::is_observing(world, viewer)
        {
            return false;
        }
        let side = |oid| world.olympiad.match_of(oid).and_then(|m| m.side_of(oid));
        if crate::game_loop::olympiad::matches::in_match(world, owner)
            && crate::game_loop::olympiad::matches::in_match(world, viewer)
            && side(viewer) != side(owner)
        {
            return false;
        }
    }
    trap.in_arena || crate::game_loop::party::same_party(world, owner, viewer)
}

pub(crate) fn shown_to(world: &World, npc_oid: i32, viewer: i32) -> bool {
    if world
        .objects
        .has_component::<data::model::components::space::HiddenNpc>(&npc_oid)
        && !helpers::is_gm(world, viewer)
    {
        return false;
    }
    world
        .objects
        .get_component::<Trap>(&npc_oid)
        .is_none_or(|t| t.triggered || can_be_seen(world, npc_oid, viewer))
}

pub(crate) fn send_to_viewers(world: &World, trap_oid: i32, packet: &bytes::Bytes) {
    let Some(region) = world.objects.get_component::<RegionCell>(&trap_oid) else {
        return;
    };
    let instance = helpers::instance_of(world, trap_oid);
    for player in world.in_game_player_oids() {
        let near = world
            .objects
            .get_component::<RegionCell>(&player)
            .is_some_and(|r| regions_adjacent(region.0, r.0));
        if near
            && helpers::instance_of(world, player) == instance
            && shown_to(world, trap_oid, player)
            && let Some(session) = world.clients.session_of_player(player)
        {
            session.send(packet.clone());
        }
    }
}

pub(crate) fn handle_tick(world: &mut World, trap_oid: i32) {
    let Some(trap) = world.objects.get_component::<Trap>(&trap_oid).cloned() else {
        return;
    };
    if trap.triggered || helpers::is_dead(world, trap_oid) {
        return;
    }
    if trap.has_life_time {
        let remaining = trap.remaining_ms - TICK_MS;
        if let Some(t) = world.objects.get_component_mut::<Trap>(&trap_oid) {
            t.remaining_ms = remaining;
        }
        if remaining < trap.life_time_ms - 15_000 {
            let packet = bytes::Bytes::from(server_packets::social_action(trap_oid, 2));
            send_to_viewers(world, trap_oid, &packet);
        }
        if remaining <= 0 {
            trigger(world, trap_oid, trap_oid);
            return;
        }
    }
    if let Some(target) = trigger_target(world, trap_oid) {
        trigger(world, trap_oid, target);
        return;
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(TICK_MS),
        ScheduledTask::TrapTick { npc_oid: trap_oid },
    );
}

/// Area traps go off at themselves once a non-friend is in range; single-target
/// traps wait for the nearest non-friend in aggro range and cast at it. An
/// ownerless trap goes off only for players and their summons.
fn trigger_target(world: &mut World, trap_oid: i32) -> Option<i32> {
    if world
        .objects
        .get_component::<Trap>(&trap_oid)?
        .owner
        .is_none()
    {
        return intruder(world, trap_oid);
    }
    let (skill_id, level) = world.objects.get_component::<Trap>(&trap_oid)?.skill?;
    let skill = crate::game_loop::skills::skill_by_id(world, skill_id, level)?;
    if skill.affect_scope != AffectScope::Single {
        let hit =
            crate::game_loop::skills::affect::targets_affected(world, trap_oid, trap_oid, &skill);
        return (!hit.is_empty()).then_some(trap_oid);
    }
    let range = crate::game_loop::npc::npc_template(world, trap_oid)?.aggro_range;
    let probe = Skill {
        affect_scope: AffectScope::PointBlank,
        affect_object: AffectObject::NotFriend,
        affect_range: range,
        affect_limit: (0, 0),
        ..skill.clone()
    };
    let me = *world.objects.get_component::<Position>(&trap_oid)?;
    crate::game_loop::skills::affect::targets_affected(world, trap_oid, trap_oid, &probe)
        .into_iter()
        .filter_map(|oid| {
            let p = world.objects.get_component::<Position>(&oid)?;
            let d = i64::from(p.x - me.x).pow(2) + i64::from(p.y - me.y).pow(2);
            Some((d, oid))
        })
        .min()
        .map(|(_, oid)| oid)
}

/// Reach is the skill's affect range, or the template's aggro range without
/// one.
fn intruder(world: &World, trap_oid: i32) -> Option<i32> {
    let trap = world.objects.get_component::<Trap>(&trap_oid)?;
    let skill = trap
        .skill
        .and_then(|(id, level)| crate::game_loop::skills::skill_by_id(world, id, level));
    let range = match &skill {
        Some(s) if s.affect_scope != AffectScope::Single => s.affect_range,
        _ => crate::game_loop::npc::npc_template(world, trap_oid)?.aggro_range,
    };
    let me = *world.objects.get_component::<Position>(&trap_oid)?;
    let region = world.objects.get_component::<RegionCell>(&trap_oid)?.0;
    let instance = helpers::instance_of(world, trap_oid);
    let (_, target) = world
        .players_visible_from(region)
        .flat_map(|p| {
            let summons = crate::game_loop::servitor::servitors_of(world, p);
            let pet = crate::game_loop::servitor::pet_of(world, p);
            std::iter::once(p).chain(summons).chain(pet)
        })
        .filter(|&oid| helpers::instance_of(world, oid) == instance)
        .filter(|&oid| !helpers::is_dead(world, oid))
        .filter(|oid| {
            let flags = world.objects.get_component::<AdminFlags>(oid);
            !flags.is_some_and(|f| f.hidden)
        })
        .filter_map(|oid| {
            let p = world.objects.get_component::<Position>(&oid)?;
            let d = crate::game_loop::space::distance::dist3d_xyz(me.x, me.y, me.z, p.x, p.y, p.z);
            (d <= f64::from(range)).then_some((d.to_i32(), oid))
        })
        .min()?;
    Some(match &skill {
        Some(s) if s.affect_scope != AffectScope::Single => trap_oid,
        _ => target,
    })
}

pub(crate) fn trigger(world: &mut World, trap_oid: i32, target: i32) {
    let Some(t) = world.objects.get_component_mut::<Trap>(&trap_oid) else {
        return;
    };
    t.triggered = true;
    if let Some(info) = crate::game_loop::space::visibility::npc_info_bytes(world, trap_oid) {
        send_to_viewers(world, trap_oid, &info);
    }
    crate::game_loop::combat::target::set_ref(world, trap_oid, Some(target));
    crate::game_loop::quests::dispatch::notify_trap_triggered(world, trap_oid);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(500),
        ScheduledTask::TrapTrigger { npc_oid: trap_oid },
    );
}

pub(crate) fn handle_trigger(world: &mut World, trap_oid: i32) {
    let skill = world
        .objects
        .get_component::<Trap>(&trap_oid)
        .and_then(|t| t.skill)
        .and_then(|(id, level)| crate::game_loop::skills::skill_by_id(world, id, level));
    let Some(skill) = skill else {
        unsummon(world, trap_oid);
        return;
    };
    let target = crate::game_loop::combat::target::current(world, trap_oid).unwrap_or(trap_oid);
    crate::game_loop::npc::cast::start_cast(world, trap_oid, target, &skill);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(skill.hit_time + 300),
        ScheduledTask::TrapUnsummon { npc_oid: trap_oid },
    );
}

pub(crate) fn unsummon(world: &mut World, trap_oid: i32) {
    let Some(trap) = world.objects.get_component_mut::<Trap>(&trap_oid) else {
        return;
    };
    let owner = trap.owner.take();
    if let Some(list) = owner.and_then(|o| world.objects.get_component_mut::<SummonedNpcs>(&o)) {
        list.0.retain(|&oid| oid != trap_oid);
    }
    if !helpers::is_dead(world, trap_oid) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, trap_oid);
    }
}

fn set_detected(world: &mut World, trap_oid: i32, detector: i32) {
    let Some(trap) = world.objects.get_component::<Trap>(&trap_oid) else {
        return;
    };
    if !trap.in_arena {
        let innocent = trap.owner.is_some_and(|o| {
            let flag = world
                .objects
                .get_component::<data::model::components::combat::PvpState>(&o)
                .map_or(0, |s| s.flag);
            world
                .objects
                .get_component::<Player>(&o)
                .is_some_and(|p| flag == 0 && p.reputation >= 0)
        });
        if innocent {
            return;
        }
        if let Some(t) = world.objects.get_component_mut::<Trap>(&trap_oid) {
            t.detected_by.push(detector);
        }
    }
    let viewer = crate::game_loop::combat::pvp::acting_player(world, detector);
    if world.objects.has_component::<Player>(&viewer)
        && shown_to(world, trap_oid, viewer)
        && let (Some(session), Some(info)) = (
            world.clients.session_of_player(viewer),
            crate::game_loop::space::visibility::npc_info_bytes(world, trap_oid),
        )
    {
        session.send(info);
    }
}

pub(crate) fn detect(world: &mut World, effector: i32, effected: i32, power: i32) {
    if !is_trap(world, effected) || helpers::is_dead(world, effected) {
        return;
    }
    if trap_level(world, effected) <= power {
        set_detected(world, effected, effector);
    }
}

pub(crate) fn remove(world: &mut World, effector: i32, effected: i32, power: i32) {
    if !is_trap(world, effected) || helpers::is_dead(world, effected) {
        return;
    }
    let is_player = world.objects.has_component::<Player>(&effector);
    if !can_be_seen(world, effected, effector) {
        if is_player {
            helpers::send_sm_bare_to_player(world, effector, sm_ids::INVALID_TARGET);
        }
        return;
    }
    if trap_level(world, effected) > power {
        return;
    }
    unsummon(world, effected);
    if is_player {
        helpers::send_sm_bare_to_player(world, effector, sm_ids::THE_TRAP_DEVICE_HAS_BEEN_STOPPED);
    }
}

fn trap_level(world: &World, trap_oid: i32) -> i32 {
    crate::game_loop::npc::npc_template(world, trap_oid).map_or(0, |t| t.level)
}
