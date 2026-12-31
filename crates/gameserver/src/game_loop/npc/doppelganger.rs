use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::{AttackState, PvpState};
use data::model::components::space::{InstanceId, Position};
use data::model::components::summons::{Doppelganger, SummonedNpcs, SummonerRef};
use data::model::ticks::ms_to_ticks;

const ATTACK_PERIOD_MS: u64 = 1000;

pub(crate) fn summon(
    world: &mut World,
    caster: i32,
    target: i32,
    npc_id: i32,
    npc_count: i32,
    despawn_ms: i32,
) {
    if helpers::is_alike_dead(world, target) || npc_id <= 0 || npc_count <= 0 {
        return;
    }
    let Some(owner) = world.objects.get_component::<Player>(&caster) else {
        return;
    };
    if owner.is_mounted() {
        return;
    }
    let clan_id = owner.clan_id;
    if world.data.npc_data.get(npc_id).is_none() {
        return;
    }
    let Some(pos) = world.objects.get_component::<Position>(&target).copied() else {
        return;
    };
    let pvp_flag = world
        .objects
        .get_component::<PvpState>(&caster)
        .map_or(0, |s| s.flag);
    let instance = helpers::instance_of(world, caster);
    let (mut x, mut y) = (pos.x, pos.y);
    for _ in 0..npc_count {
        x += if world.roll(2) == 0 {
            world.roll(21)
        } else {
            -world.roll(21)
        };
        y += if world.roll(2) == 0 {
            world.roll(21)
        } else {
            -world.roll(21)
        };
        let Some(oid) = super::spawn::spawn_minion_npc_at(world, npc_id, x, y, pos.z, 0, None)
        else {
            continue;
        };
        if let Some(npc) = world.objects.get_component_mut::<super::Npc>(&oid) {
            npc.clone_object_id = caster;
            npc.crest_clan_id = clan_id;
            npc.pvp_flag = pvp_flag;
        }
        world.objects.add_components(
            &oid,
            (
                Doppelganger {
                    owner: caster,
                    target: Some(target),
                    expires_tick: world.tick + ms_to_ticks(despawn_ms),
                    hunting: None,
                },
                SummonerRef(caster),
            ),
        );
        if instance != 0 {
            world.objects.add_components(&oid, InstanceId(instance));
            world.instances.record_npc(instance, oid);
        }
        super::add_summoned_npc(world, caster, oid);
        copy_buffs(world, caster, oid);
        super::introduce_npc(world, oid);
        super::ai::set_running(world, oid);
        super::ai::follow::start_follow_intention(world, oid, caster);
        world.scheduler.schedule(
            world.tick + ms_to_ticks(ATTACK_PERIOD_MS),
            ScheduledTask::DoppelgangerTick { npc_oid: oid },
        );
    }
}

/// Each buff is given its total duration, not what is left.
fn copy_buffs(world: &mut World, owner: i32, clone: i32) {
    let buffs: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&owner)
        .map_or_default(|b| {
            b.0.iter()
                .filter(|x| x.abnormal_time > 0)
                .map(|x| (x.skill_id, x.skill_level, x.abnormal_time))
                .collect()
        });
    for (id, level, secs) in buffs {
        if let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level) {
            crate::game_loop::skills::effects::apply_continuous_effects(
                world,
                owner,
                clone,
                &skill,
                Some(secs),
            );
        }
    }
}

pub(crate) fn is_doppelganger(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Doppelganger>(&oid)
}

pub(crate) fn owner_of(world: &World, oid: i32) -> Option<i32> {
    world.comp_opt::<Doppelganger>(oid).map(|d| d.owner)
}

pub(crate) fn handle_tick(world: &mut World, npc_oid: i32) {
    let Some(d) = world
        .objects
        .get_component::<Doppelganger>(&npc_oid)
        .copied()
    else {
        return;
    };
    if world.tick >= d.expires_tick {
        remove(world, npc_oid);
        return;
    }
    if let Some(target) = d.target {
        attack(world, npc_oid, target);
    }
    if let Some(prey) = d.hunting {
        hunt(world, npc_oid, d.owner, prey);
    }
    let next = (world.tick + ms_to_ticks(ATTACK_PERIOD_MS)).min(d.expires_tick);
    world
        .scheduler
        .schedule(next, ScheduledTask::DoppelgangerTick { npc_oid });
}

fn attack(world: &mut World, clone: i32, target: i32) {
    if helpers::is_alike_dead(world, clone) {
        return;
    }
    if let Some(t) = super::npc_template(world, target)
        && !t.targetable
    {
        return;
    }
    let swinging = world
        .objects
        .get_component::<AttackState>(&clone)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    if swinging || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, clone) {
        return;
    }
    // The clone is already following, so there is nothing more to do.
    if helpers::is_alike_dead(world, target) || !surrounding(world, clone, target) {
        return;
    }
    if world.objects.has_component::<Player>(&target) && in_peace(world, clone, target) {
        return;
    }
    // Swings only within attack range.
    if within_reach(world, clone, target) != Some(true) {
        return;
    }
    crate::game_loop::combat::do_auto_attack(world, clone, target);
}

fn within_reach(world: &World, clone: i32, target: i32) -> Option<bool> {
    let me = crate::game_loop::combat::combatant(world, clone)?;
    let them = crate::game_loop::combat::combatant(world, target)?;
    let (dx, dy) = (f64::from(them.x - me.x), f64::from(them.y - me.y));
    let reach = f64::from(me.atk_range) + me.collision_radius + them.collision_radius;
    Some((dx * dx + dy * dy).sqrt() <= reach)
}

const INCARNATIONS: [i32; 9] = [
    13302, 13303, 13304, 13305, 13455, 13456, 13457, 13578, 13579,
];

/// Offensive skills only, or a buff on a party member would send the clones at
/// him.
pub(crate) fn on_summoner_offense(world: &mut World, summoner: i32, target: i32) {
    if target == summoner || target == 0 {
        return;
    }
    let Some(list) = world.objects.get_component::<SummonedNpcs>(&summoner) else {
        return;
    };
    let clones: Vec<i32> = list
        .0
        .iter()
        .copied()
        .filter(|&oid| {
            is_doppelganger(world, oid)
                && super::npc_id_of(world, oid).is_some_and(|id| INCARNATIONS.contains(&id))
        })
        .collect();
    for clone in clones {
        if let Some(d) = world.objects.get_component_mut::<Doppelganger>(&clone) {
            d.hunting = Some(target);
        }
        // The follow must stop, or it pulls the clone back each second.
        super::ai::follow::stop_follow(world, clone);
        super::ai::set_running(world, clone);
        hunt(world, clone, summoner, target);
    }
}

fn hunt(world: &mut World, clone: i32, owner: i32, prey: i32) {
    if helpers::is_alike_dead(world, clone) {
        return;
    }
    let reach = within_reach(world, clone, prey);
    if reach.is_none() || helpers::is_alike_dead(world, prey) || !surrounding(world, clone, prey) {
        if let Some(d) = world.objects.get_component_mut::<Doppelganger>(&clone) {
            d.hunting = None;
        }
        super::ai::follow::start_follow_intention(world, clone, owner);
        return;
    }
    if reach == Some(false) {
        let Some((pos, range)) = world
            .objects
            .get_component::<Position>(&prey)
            .copied()
            .zip(crate::game_loop::combat::combatant(world, clone).map(|c| c.atk_range))
        else {
            return;
        };
        let offset = range.max(10);
        let x = pos.x + world.roll(offset * 2 + 1) - offset;
        let y = pos.y + world.roll(offset * 2 + 1) - offset;
        super::ai::move_npc_to(world, clone, x, y, pos.z);
        return;
    }
    attack(world, clone, prey);
}

fn surrounding(world: &World, a: i32, b: i32) -> bool {
    let cell = |oid| crate::game_loop::space::position::region_cell_of(world, oid);
    matches!((cell(a), cell(b)), (Some(x), Some(y)) if data::model::region::regions_adjacent(x, y))
        && helpers::instance_of(world, a) == helpers::instance_of(world, b)
}

fn in_peace(world: &World, a: i32, b: i32) -> bool {
    use crate::game_loop::space::zones::in_zone;
    use data::zone_data::ZoneKind;
    in_zone(world, a, ZoneKind::Peace) || in_zone(world, b, ZoneKind::Peace)
}

pub(crate) fn remove(world: &mut World, clone: i32) {
    let Some(d) = world.objects.get_component::<Doppelganger>(&clone).copied() else {
        return;
    };
    world.objects.remove_component::<Doppelganger>(&clone);
    if let Some(list) = world.objects.get_component_mut::<SummonedNpcs>(&d.owner) {
        list.0.retain(|&oid| oid != clone);
    }
    super::death::despawn_npc_by_oid(world, clone);
}

fn clones_of(world: &World, owner: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<SummonedNpcs>(&owner)
        .map_or_default(|l| {
            l.0.iter()
                .copied()
                .filter(|&oid| is_doppelganger(world, oid))
                .collect()
        })
}

fn for_each_clone(world: &mut World, owner: i32, act: impl Fn(&mut World, i32)) {
    for clone in clones_of(world, owner) {
        act(world, clone);
    }
}

pub(crate) fn remove_all_of(world: &mut World, owner: i32) {
    for_each_clone(world, owner, remove);
}

pub(crate) fn sync_pvp_flag(world: &mut World, owner: i32, value: u8) {
    for_each_clone(world, owner, |world, clone| {
        world.comp_edit(clone, |npc: &mut super::Npc| npc.pvp_flag = value);
    });
}
