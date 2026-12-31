use super::movement_disabled;
use crate::game_loop::combat;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::is_raid_npc;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::can_see_object;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::npc::AggroList;
/// Only an immobilised mob is also required to have reach and line of sight: a
/// mobile one may chase an unseen target, e.g. around a corner.
pub(super) fn check_target(world: &World, npc_oid: i32, target_oid: i32) -> bool {
    if is_dead(world, target_oid) {
        return false;
    }
    if movement_disabled(world, npc_oid) {
        let (Some(me), Some(target)) = (
            combat::combatant(world, npc_oid),
            combat::combatant(world, target_oid),
        ) else {
            return false;
        };
        let reach = f64::from(me.atk_range) + me.collision_radius + target.collision_radius;
        let (dx, dy) = (f64::from(target.x - me.x), f64::from(target.y - me.y));
        if dx * dx + dy * dy > reach * reach {
            return false;
        }
        let Some((from, to)) = positions_of(world, npc_oid, target_oid) else {
            return false;
        };
        if !crate::game_loop::space::position::can_see_object(
            world, npc_oid, &from, target_oid, &to,
        ) {
            return false;
        }
    }
    target::attackable::is_auto_attackable(world, npc_oid, target_oid)
}

pub(super) fn target_reconsider(world: &mut World, npc_oid: i32) -> Option<i32> {
    let candidates: Vec<(i32, f64)> = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .map_or_default(|a| a.0.iter().map(|(&oid, i)| (oid, i.hate)).collect());
    let best = candidates
        .iter()
        .filter(|&&(oid, _)| check_target(world, npc_oid, oid))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|&(oid, _)| oid);
    if best.is_some() {
        return best;
    }
    aggro_range_candidates(world, npc_oid)
        .into_iter()
        .find(|&oid| check_target(world, npc_oid, oid))
}

pub(super) fn target_reconsider_random(world: &mut World, npc_oid: i32) -> Option<i32> {
    let mut valid: Vec<i32> = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .map_or_default(|a| a.0.keys().copied().collect());
    valid.extend(aggro_range_candidates(world, npc_oid));
    valid.retain(|&oid| check_target(world, npc_oid, oid));
    if valid.is_empty() {
        return None;
    }
    Some(*world.pick(&valid))
}

pub(super) fn aggro_range_candidates(world: &mut World, npc_oid: i32) -> Vec<i32> {
    let Some(template) = npc_template(world, npc_oid) else {
        return Vec::new();
    };
    if !template.is_aggressive {
        return Vec::new();
    }
    let range = f64::from(template.aggro_range);
    let (Some(pos), Some(region)) = (
        maybe_position(world, npc_oid),
        region_cell_of(world, npc_oid),
    ) else {
        return Vec::new();
    };
    // Deliberately without the LOS and liveness filters of the aggro scan:
    // `target_reconsider` does its own checks.
    let mut out = Vec::new();
    for pid in world.players_visible_from(region) {
        let Some(player_pos) = world.objects.get_component::<Position>(&pid) else {
            continue;
        };
        if player_pos.distance_3d(&pos) <= range {
            out.push(pid);
        }
    }
    out
}

pub(crate) fn notices_target(world: &World, npc_oid: i32, target_oid: i32) -> bool {
    use crate::game_loop::skills::abnormal;
    use data::model::skill::effect_flag;
    if world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&target_oid)
        .is_some_and(|f| f.hidden)
    {
        return false;
    }
    if crate::game_loop::combat::spawn_protection::is_protected(world, target_oid) {
        return false;
    }
    let flags = abnormal::flags_of(world, target_oid);
    if flags & effect_flag::FAKE_DEATH != 0 {
        return false;
    }
    if flags & effect_flag::SILENT_MOVE != 0 {
        let sees = is_raid_npc(world, npc_oid)
            || world
                .objects
                .has_component::<data::model::components::combat::SeesSilentMove>(&npc_oid);
        if !sees {
            return false;
        }
    }
    true
}

/// The range is 3D, so a player a floor above is out of a ground mob's reach.
/// Unattended shops are included.
pub(super) fn players_in_range_los(
    world: &World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
    nx: i32,
    ny: i32,
    nz: i32,
    range: f64,
) -> Vec<i32> {
    let range_sq = range * range;
    let from = Position {
        x: nx,
        y: ny,
        z: nz,
        heading: 0,
    };
    let mut out = Vec::new();
    for pid in world.players_visible_from(region) {
        let Some(player) = world.objects.object(&pid) else {
            continue;
        };
        let Some(pos) = player.get::<Position>() else {
            continue;
        };
        if f64::from(pos.x - nx).powi(2)
            + f64::from(pos.y - ny).powi(2)
            + f64::from(pos.z - nz).powi(2)
            <= range_sq
            && player.get::<Vitals>().is_some_and(|v| !v.dead)
            && can_see_object(world, npc_oid, &from, pid, pos)
        {
            out.push(pid);
        }
    }
    out
}

pub(super) fn summons_in_range_los(
    world: &World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
    (nx, ny, nz): (i32, i32, i32),
    range: i32,
) -> Vec<i32> {
    let range_sq = f64::from(range) * f64::from(range);
    let from = Position {
        x: nx,
        y: ny,
        z: nz,
        heading: 0,
    };
    world
        .summons_visible_from(region)
        .filter(|&summon| {
            let Some(owner) = crate::game_loop::servitor::owner_of(world, summon) else {
                return false;
            };
            let Some(pos) = world.objects.get_component::<Position>(&summon) else {
                return false;
            };
            !is_dead(world, summon)
                && f64::from(pos.x - nx).powi(2)
                    + f64::from(pos.y - ny).powi(2)
                    + f64::from(pos.z - nz).powi(2)
                    <= range_sq
                && can_see_object(world, npc_oid, &from, summon, pos)
                && notices_target(world, npc_oid, summon)
                && !world
                    .objects
                    .get_component::<data::model::components::player::AdminFlags>(&owner)
                    .is_some_and(|f| f.hidden)
                && !crate::game_loop::combat::spawn_protection::is_protected(world, owner)
        })
        .collect()
}

/// A fixed 500, deliberately not the template's aggro range.
const GUARD_AGGRO_RANGE: f64 = 500.0;

pub(super) fn set_hate_for(world: &mut World, npc_oid: i32, in_range: Vec<i32>) {
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        for player_oid in in_range {
            let entry = aggro.0.entry(player_oid).or_default();
            if entry.hate == 0.0 {
                entry.hate = 1.0;
            }
        }
    }
}
pub(super) fn guard_aggro_scan(
    world: &mut World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
) {
    let (nx, ny, nz) = {
        let Some(pos) = maybe_position(world, npc_oid) else {
            return;
        };
        (pos.x, pos.y, pos.z)
    };
    let mut pks = players_in_range_los(world, npc_oid, region, nx, ny, nz, GUARD_AGGRO_RANGE);
    pks.retain(|&pid| guard_hates(world, npc_oid, pid));
    let mut players = players_in_range_los(world, npc_oid, region, nx, ny, nz, GUARD_AGGRO_RANGE);
    players.retain(|&pid| notices_target(world, npc_oid, pid));
    let guards = guards_in_range(
        world,
        npc_oid,
        region,
        (nx, ny, nz),
        data::model::npc::Npc::is_guard,
    );
    for &pid in &players {
        guard_assist(world, npc_oid, &guards, pid);
    }
    pks.retain(|pid| players.contains(pid));
    // For a summon the assist and reputation test read the owner, but the hate
    // goes on the summon.
    for summon in summons_in_range_los(
        world,
        npc_oid,
        region,
        (nx, ny, nz),
        GUARD_AGGRO_RANGE.to_i32(),
    ) {
        let Some(owner) = crate::game_loop::servitor::owner_of(world, summon) else {
            continue;
        };
        guard_assist(world, npc_oid, &guards, owner);
        if guard_hates(world, npc_oid, owner) {
            pks.push(summon);
        }
    }
    set_hate_for(world, npc_oid, pks.clone());
    rouse_guards(world, &guards, &pks);
}

fn rouse_guards(world: &mut World, guards: &[i32], targets: &[i32]) {
    for &target in targets {
        for &guard in guards {
            if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&guard) {
                aggro.0.entry(target).or_default().hate += 10.0;
            }
        }
    }
}

/// A clean player is left alone, unless faction guards are on and the player is
/// of the other side.
fn guard_hates(world: &World, guard_oid: i32, player_oid: i32) -> bool {
    use crate::game_loop::combat::pvp;
    pvp::is_pk(world, player_oid) || pvp::faction_guard_hostile(world, player_oid, guard_oid)
}

pub(super) fn guard_mob_scan(
    world: &mut World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
) {
    if !world.cfg.npc.guard_attack_aggro_mob {
        return;
    }
    let Some(from) = maybe_position(world, npc_oid) else {
        return;
    };
    let at = (from.x, from.y, from.z);
    let monster = |n: &data::model::npc::Npc, data: &data::GameData| {
        n.template(data)
            .is_some_and(data::npc_data::NpcTemplate::is_monster)
    };
    let mobs: Vec<i32> = guards_in_range(world, npc_oid, region, at, monster)
        .into_iter()
        .filter(|&t| {
            !crate::game_loop::npc::fake_player::is_fake(world, t)
                && !crate::game_loop::helpers::is_alike_dead(world, t)
                && !crate::game_loop::combat::damage_message::is_invul(world, t)
                && maybe_position(world, t)
                    .is_some_and(|to| can_see_object(world, npc_oid, &from, t, &to))
        })
        .collect();
    let open: Vec<i32> = mobs
        .into_iter()
        .filter(|&t| target::attackable::is_auto_attackable(world, npc_oid, t))
        .collect();
    let guards = guards_in_range(world, npc_oid, region, at, data::model::npc::Npc::is_guard);
    set_hate_for(world, npc_oid, open.clone());
    rouse_guards(world, &guards, &open);
}

fn guard_assist(world: &mut World, npc_oid: i32, guards: &[i32], player_oid: i32) {
    let assisted = guards.iter().any(|&guard| {
        world
            .objects
            .get_component::<data::model::components::combat::AttackState>(&guard)
            .is_some_and(|st| st.attack_end_tick > world.tick)
            && world
                .objects
                .get_component::<AggroList>(&guard)
                .and_then(AggroList::most_hated)
                == Some(player_oid)
    });
    if assisted && let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        aggro.0.entry(player_oid).or_default().hate += 10.0;
    }
}

pub(crate) fn guards_in_range(
    world: &World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
    (nx, ny, nz): (i32, i32, i32),
    kind: fn(&data::model::npc::Npc, &data::GameData) -> bool,
) -> Vec<i32> {
    world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&other| {
            other != npc_oid
                && !is_dead(world, other)
                && world
                    .objects
                    .get_component::<data::model::npc::Npc>(&other)
                    .is_some_and(|n| kind(n, &world.data))
                && world
                    .objects
                    .get_component::<Position>(&other)
                    .is_some_and(|p| {
                        f64::from(p.x - nx).powi(2)
                            + f64::from(p.y - ny).powi(2)
                            + f64::from(p.z - nz).powi(2)
                            <= GUARD_AGGRO_RANGE * GUARD_AGGRO_RANGE
                    })
        })
        .collect()
}
