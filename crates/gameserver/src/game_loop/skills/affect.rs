use crate::game_loop::clans;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::npc_template;
use crate::game_loop::party::command_channel::party_id_of;
use crate::game_loop::space::distance::collision_radius;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::space::{Position, RegionCell};
use data::model::region::regions_adjacent;
use data::model::skill::Skill;
use data::model::skill::target::{AffectObject, AffectScope, TargetType};

/// The geometric scopes, `PointBlank` and `Ground` may leave the primary target
/// out, so the result can be empty.
pub(crate) fn targets_affected(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> Vec<i32> {
    // The limit is rolled once per cast, before the sweep.
    let limit = skill.affect_limit(|bound| world.roll(bound));

    let mut out = match skill.affect_scope {
        AffectScope::Single => single(world, caster_oid, target_oid, skill),
        // A scope with no handler hits the target alone.
        AffectScope::Other => vec![target_oid],
        AffectScope::Range if skill.target_type == TargetType::Ground => {
            sweep_ground(world, caster_oid, skill, limit, Centre::Target)
        }
        AffectScope::Range => {
            sweep_radius(world, caster_oid, target_oid, skill, limit, Centre::Target)
        }
        AffectScope::PointBlank if skill.target_type == TargetType::Ground => {
            sweep_ground(world, caster_oid, skill, limit, Centre::PointBlank)
        }
        AffectScope::PointBlank => sweep_radius(
            world,
            caster_oid,
            target_oid,
            skill,
            limit,
            Centre::PointBlank,
        ),
        AffectScope::Party => {
            sweep_group(world, caster_oid, target_oid, skill, limit, Group::Party)
        }
        AffectScope::Pledge => {
            sweep_group(world, caster_oid, target_oid, skill, limit, Group::Clan)
        }
        AffectScope::Fan | AffectScope::FanPointBlank => {
            sweep_fan(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::Square | AffectScope::SquarePointBlank => {
            sweep_square(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::RingRange => sweep_ring(world, caster_oid, target_oid, skill, limit),
        AffectScope::DeadPledge => {
            sweep_dead_group(world, caster_oid, target_oid, skill, limit, Group::Clan)
        }
        AffectScope::DeadParty => {
            sweep_dead_group(world, caster_oid, target_oid, skill, limit, Group::Party)
        }
        AffectScope::DeadUnion => {
            sweep_dead_group(world, caster_oid, target_oid, skill, limit, Group::Alliance)
        }
        AffectScope::PartyPledge => sweep_group(
            world,
            caster_oid,
            target_oid,
            skill,
            limit,
            Group::PartyOrClan,
        ),
        AffectScope::DeadPartyPledge => sweep_dead_group(
            world,
            caster_oid,
            target_oid,
            skill,
            limit,
            Group::PartyOrClan,
        ),
        AffectScope::RangeSortByHp => {
            sweep_sorted_by_hp(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::SummonExceptMaster => {
            sweep_summons(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::StaticObject => {
            sweep_static_objects(world, caster_oid, target_oid, skill, limit)
        }
        // `ValakasScope.java` / `WyvernScope.java` — `// TODO Unknown affect
        // scope.` and nothing else: `forEachAffected` never calls `action`.
        AffectScope::Valakas | AffectScope::Wyvern => Vec::new(),
    };
    let world: &World = world;
    // Monsters do not buff playables, except the target the cast was aimed at.
    if !skill.is_bad() && is_monster(world, caster_oid) {
        out.retain(|&oid| oid == target_oid || !crate::game_loop::helpers::is_playable(world, oid));
    }
    out
}

/// A GROUND cast adds the caster, whose stored position the effects read, and
/// lands on it once.
fn single(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> Vec<i32> {
    if skill.target_type == TargetType::Ground {
        return vec![caster_oid];
    }
    if passes_affect_object(world, caster_oid, target_oid, skill.affect_object) {
        vec![target_oid]
    } else {
        Vec::new()
    }
}

/// Both centre on the target. `Range` adds the primary target and exempts it
/// from the affect-object filter; `PointBlank` never affects the object at the
/// centre.
#[derive(Clone, Copy, PartialEq)]
enum Centre {
    Target,
    PointBlank,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Party,
    Clan,
    Alliance,
    PartyOrClan,
}

fn sweep_radius(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    centre: Centre,
) -> Vec<i32> {
    let seeds_target = centre == Centre::Target;
    let keeps_dead = match centre {
        Centre::Target => corpse_skill(skill),
        Centre::PointBlank => skill.affect_object == AffectObject::DeadNpcBody,
    };
    // The dead test and the limit apply to the primary target; the affect
    // object and line of sight do not.
    let mut out = if seeds_target && (keeps_dead || !creature_dead(world, target_oid)) {
        vec![target_oid]
    } else {
        Vec::new()
    };
    let range = skill.affect_range;
    if range <= 0 {
        return out;
    }
    let centre_oid = target_oid;
    let Some(origin) = maybe_position(world, centre_oid) else {
        return out;
    };
    // Line of sight is measured from the target, for PointBlank too.
    let los_from = maybe_position(world, target_oid);

    let mut affected = out.len().to_i32();
    for candidate in candidates(world, centre_oid) {
        if candidate == target_oid {
            continue;
        }
        if limit > 0 && affected >= limit {
            break;
        }
        if seeds_target && candidate == caster_oid && target_oid != caster_oid {
            continue;
        }
        if creature_dead(world, candidate) && !keeps_dead {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if !within(&origin, &pos, range) {
            continue;
        }
        if !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        if let Some(from) = los_from
            && !crate::game_loop::space::position::can_see_object(
                world, caster_oid, &from, candidate, &pos,
            )
        {
            continue;
        }
        out.push(candidate);
        affected += 1;
    }
    out
}

/// The sweep is over playables, a summon judged by its owner; a radius of 0
/// finds nobody. Only `Party` leaves out a caster who is not the target.
fn sweep_group(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    group: Group,
) -> Vec<i32> {
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let range = skill.affect_range;
    if !crate::game_loop::helpers::is_playable(world, target_oid) {
        return if group == Group::Party && crate::game_loop::helpers::is_npc(world, target_oid) {
            sweep_npc_party(world, caster_oid, target_oid, skill, limit, &origin)
        } else {
            Vec::new()
        };
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, target_oid);
    let clan_id = clan_of_or_zero(world, player);

    let mut affected = 0;
    let mut filter = |c: i32| -> bool {
        if group == Group::Party && c == caster_oid && target_oid != caster_oid {
            return false;
        }
        if limit > 0 && affected >= limit {
            return false;
        }
        let p = crate::game_loop::combat::pvp::acting_player(world, c);
        if !world.objects.has_component::<Player>(&p) || is_dead(world, p) {
            return false;
        }
        if p != player {
            let p_clan = clan_of_or_zero(world, p);
            let fits = match group {
                Group::Party => same_party(world, p, player),
                Group::Clan => p_clan != 0 && p_clan == clan_id,
                Group::PartyOrClan => {
                    (clan_id != 0 && p_clan == clan_id) || same_party(world, p, player)
                }
                Group::Alliance => false,
            };
            if !fits {
                return false;
            }
        }
        if !passes_affect_object(world, caster_oid, p, skill.affect_object) {
            return false;
        }
        affected += 1;
        true
    };

    let mut out = Vec::new();
    if filter(target_oid) {
        out.push(target_oid);
    }
    for candidate in candidates(world, target_oid) {
        if candidate == target_oid || !crate::game_loop::helpers::is_playable(world, candidate) {
            continue;
        }
        let in_range =
            maybe_position(world, candidate).is_some_and(|pos| within(&origin, &pos, range));
        if in_range && filter(candidate) {
            out.push(candidate);
        }
    }
    out
}

fn sweep_npc_party(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    origin: &Position,
) -> Vec<i32> {
    let mut affected = 0;
    let mut filter = |n: i32| -> bool {
        if limit > 0 && affected >= limit {
            return false;
        }
        if is_dead(world, n)
            || crate::game_loop::combat::target::attackable::is_auto_attackable(
                world, target_oid, n,
            )
            || !passes_affect_object(world, caster_oid, n, skill.affect_object)
        {
            return false;
        }
        affected += 1;
        true
    };
    let mut out = Vec::new();
    if filter(target_oid) {
        out.push(target_oid);
    }
    let Some(region) = region_cell_of(world, target_oid) else {
        return out;
    };
    for n in world.npcs_visible_from(region) {
        if n == target_oid || n == caster_oid || !crate::game_loop::helpers::is_npc(world, n) {
            continue;
        }
        let in_range =
            maybe_position(world, n).is_some_and(|pos| within(origin, &pos, skill.affect_range));
        if in_range && filter(n) {
            out.push(n);
        }
    }
    out
}

/// Mass resurrection: only dead players qualify, the origin is tested like
/// anyone (a living caster is left out) and the limit counts from 0.
fn sweep_dead_group(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    group: Group,
) -> Vec<i32> {
    if !crate::game_loop::helpers::is_playable(world, target_oid) {
        return Vec::new();
    }
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let player = crate::game_loop::combat::pvp::acting_player(world, target_oid);
    let range = skill.affect_range;

    let same_group = |oid: i32| -> bool {
        if oid == player {
            return true;
        }
        match group {
            Group::Clan => same_clan(world, oid, player),
            Group::Party => same_party(world, oid, player),
            Group::Alliance => {
                same_party(world, oid, player) || same_command_channel(world, oid, player)
            }
            Group::PartyOrClan => same_clan(world, oid, player) || same_party(world, oid, player),
        }
    };

    let others = world.in_game_player_oids().filter(|&oid| oid != target_oid);
    let mut out = Vec::new();
    let mut affected = 0;
    for oid in std::iter::once(target_oid).chain(others) {
        if limit > 0 && affected >= limit {
            break;
        }
        if !world.objects.has_component::<Player>(&oid) || !is_dead(world, oid) || !same_group(oid)
        {
            continue;
        }
        if oid != target_oid
            && !maybe_position(world, oid).is_some_and(|pos| within(&origin, &pos, range))
        {
            continue;
        }
        if !passes_affect_object(world, caster_oid, oid, skill.affect_object) {
            continue;
        }
        out.push(oid);
        affected += 1;
    }
    out
}

/// The limit is spent while collecting, before the sort, and the target is
/// tested last, so it is the one that drops off.
fn sweep_sorted_by_hp(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let mut affected = 0;
    let mut filter = |c: i32| -> bool {
        if limit > 0 && affected >= limit {
            return false;
        }
        if creature_dead(world, c) {
            return false;
        }
        if c == caster_oid && target_oid != caster_oid {
            return false;
        }
        if !passes_affect_object(world, caster_oid, c, skill.affect_object) {
            return false;
        }
        affected += 1;
        true
    };

    let mut out = Vec::new();
    for candidate in candidates(world, target_oid) {
        if candidate == target_oid {
            continue;
        }
        let in_range = maybe_position(world, candidate)
            .is_some_and(|pos| within(&origin, &pos, skill.affect_range));
        if in_range && filter(candidate) {
            out.push(candidate);
        }
    }
    if filter(target_oid) {
        out.push(target_oid);
    }
    // Percent is `(int) (currentHp * 100 / maxHp)`, multiplied before dividing.
    out.sort_by_key(|&oid| crate::game_loop::helpers::current_hp_percent(world, oid));
    out
}

/// `affect_range` is 3D and padded with both collision radii; 0 means no range
/// test. The owner is never included.
fn sweep_summons(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let owner = crate::game_loop::servitor::owner_of(world, target_oid).unwrap_or(target_oid);
    if !world.objects.has_component::<Player>(&owner) {
        return Vec::new();
    }
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let range = skill.affect_range;
    let summons = crate::game_loop::servitor::servitors_of(world, owner)
        .into_iter()
        .chain(crate::game_loop::servitor::pet_of(world, owner));

    let radius = |oid: i32| collision_radius(world, oid).to_i32();
    let mut out = Vec::new();
    for summon in summons {
        if is_dead(world, summon) {
            continue;
        }
        let reach = range + radius(summon) + radius(target_oid);
        let in_range =
            maybe_position(world, summon).is_some_and(|pos| within(&origin, &pos, reach));
        if range > 0 && !in_range {
            continue;
        }
        if !passes_affect_object(world, caster_oid, summon, skill.affect_object) {
            continue;
        }
        out.push(summon);
        if limit > 0 && out.len().to_i32() >= limit {
            break;
        }
    }
    out
}

fn sweep_static_objects(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let (Some(origin), Some(region)) = (
        maybe_position(world, target_oid),
        region_cell_of(world, target_oid),
    ) else {
        return Vec::new();
    };
    let is_static = |oid: i32| {
        world.objects.has_component::<data::model::door::Door>(&oid)
            || world
                .objects
                .has_component::<data::model::static_object::StaticObj>(&oid)
    };

    let mut out = Vec::new();
    let mut statics = world.doors_visible_from(region);
    statics.extend(world.statics_visible_from(region));
    statics.retain(|&d| d != target_oid);
    for candidate in std::iter::once(target_oid).chain(statics) {
        if limit > 0 && out.len().to_i32() >= limit {
            break;
        }
        if !is_static(candidate) || creature_dead(world, candidate) {
            continue;
        }
        let in_range = maybe_position(world, candidate)
            .is_some_and(|pos| within(&origin, &pos, skill.affect_range));
        if candidate != target_oid && !in_range {
            continue;
        }
        if !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        out.push(candidate);
    }
    out
}

/// Never contains the caster, the ground cast's stand-in target.
fn sweep_ground(
    world: &World,
    caster_oid: i32,
    skill: &Skill,
    limit: i32,
    centre: Centre,
) -> Vec<i32> {
    let keeps_dead = match centre {
        Centre::Target => corpse_skill(skill),
        Centre::PointBlank => skill.affect_object == AffectObject::DeadNpcBody,
    };
    let Some(gp) = world
        .objects
        .get_component::<data::model::components::space::GroundSkillTarget>(&caster_oid)
        .copied()
    else {
        return Vec::new();
    };
    let point = Position {
        x: gp.x,
        y: gp.y,
        z: gp.z,
        heading: 0,
    };
    // Line of sight is measured from the caster.
    let Some(caster_pos) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut affected = 0;
    for candidate in candidates(world, caster_oid) {
        if candidate == caster_oid {
            continue;
        }
        if limit > 0 && affected >= limit {
            break;
        }
        if creature_dead(world, candidate) && !keeps_dead {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if !within(&point, &pos, skill.affect_range) {
            continue;
        }
        if taken_in_sight(world, caster_oid, skill, &caster_pos, candidate, &pos) {
            out.push(candidate);
            affected += 1;
        }
    }
    out
}

/// No wrap-around across 0/360 degrees in the angle test, and the half angle is
/// an integer division; both are intentional. Line of sight is from the caster.
fn sweep_fan(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let Some(origin) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };
    let heading_deg = heading_to_degree(origin.heading);
    let start_deg = f64::from(skill.fan_range[1]);
    let radius = skill.fan_range[2];
    let half_angle = f64::from(skill.fan_range[3] / 2);

    sweep_shape(world, caster_oid, target_oid, skill, limit, radius, |pos| {
        (angle_from(&origin, pos) - (heading_deg + start_deg)).abs() <= half_angle
    })
}

/// The integer division of `width / 2`, the truncation of the rotated
/// coordinates and the strict `>` are intentional.
fn sweep_square(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let Some(origin) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };
    let length = skill.fan_range[2];
    let width = skill.fan_range[3];
    // The radius is truncated to an integer.
    let radius = f64::from((length * length) + (width * width))
        .sqrt()
        .to_i32();
    let rect_x = origin.x;
    let rect_y = origin.y - (width / 2);
    let heading = (f64::from(skill.fan_range[1]) + heading_to_degree(origin.heading)).to_radians();
    let (sin, cos) = (-heading).sin_cos();

    sweep_shape(world, caster_oid, target_oid, skill, limit, radius, |pos| {
        let xp = f64::from(pos.x - origin.x);
        let yp = f64::from(pos.y - origin.y);
        let xr = (f64::from(origin.x) + (xp * cos) - (yp * sin)).to_i32();
        let yr = (f64::from(origin.y) + (xp * sin) + (yp * cos)).to_i32();
        xr > rect_x && xr < rect_x + length && yr > rect_y && yr < rect_y + width
    })
}

/// The plain shapes test the caster too, spare the dead for a corpse skill and
/// bypass the friend/foe filter for the primary target; the `_PB` ones do none
/// of it.
fn sweep_shape(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    radius: i32,
    in_shape: impl Fn(&Position) -> bool,
) -> Vec<i32> {
    let pb = matches!(
        skill.affect_scope,
        AffectScope::FanPointBlank | AffectScope::SquarePointBlank
    );
    let Some(origin) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut pool = if pb { Vec::new() } else { vec![caster_oid] };
    pool.extend(
        candidates(world, caster_oid)
            .into_iter()
            .filter(|&c| c != caster_oid),
    );
    for candidate in pool {
        if limit > 0 && out.len().to_i32() >= limit {
            break;
        }
        if creature_dead(world, candidate) && (pb || !corpse_skill(skill)) {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if candidate != caster_oid && !within(&origin, &pos, radius) {
            continue;
        }
        if !in_shape(&pos) {
            continue;
        }
        let bypassed = !pb && candidate == target_oid;
        if !bypassed && !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        if crate::game_loop::space::position::can_see_object(
            world, caster_oid, &origin, candidate, &pos,
        ) {
            out.push(candidate);
        }
    }
    out
}

/// Inside `affect_range` (3D) but outside `fan_range[2]` (2D) of the target;
/// the target itself is never affected.
fn sweep_ring(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let Some(centre) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let range = skill.affect_range;
    let start_range = skill.fan_range[2];

    let mut out = Vec::new();
    let mut affected = 0;
    for candidate in candidates(world, target_oid) {
        if candidate == target_oid {
            continue;
        }
        if limit > 0 && affected >= limit {
            break;
        }
        if creature_dead(world, candidate) {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if !within(&centre, &pos, range) {
            continue;
        }
        if within_2d(&centre, &pos, start_range) {
            continue;
        }
        if taken_in_sight(world, caster_oid, skill, &centre, candidate, &pos) {
            out.push(candidate);
            affected += 1;
        }
    }
    out
}

fn taken_in_sight(
    world: &World,
    caster_oid: i32,
    skill: &Skill,
    eye: &Position,
    candidate: i32,
    pos: &Position,
) -> bool {
    passes_affect_object(world, caster_oid, candidate, skill.affect_object)
        && crate::game_loop::space::position::can_see_object(world, caster_oid, eye, candidate, pos)
}

/// Heading units are 0..65536, 0 = east, counter-clockwise.
pub(crate) fn heading_to_degree(heading: i32) -> f64 {
    f64::from(heading) / 182.044_444_444
}

fn angle_from(a: &Position, b: &Position) -> f64 {
    let mut deg = f64::from(b.y - a.y)
        .atan2(f64::from(b.x - a.x))
        .to_degrees();
    if deg < 0.0 {
        deg += 360.0;
    }
    deg
}

fn within_2d(a: &Position, b: &Position, range: i32) -> bool {
    let (dx, dy) = (f64::from(a.x - b.x), f64::from(a.y - b.y));
    dx * dx + dy * dy <= f64::from(range) * f64::from(range)
}

fn candidates(world: &World, centre_oid: i32) -> Vec<i32> {
    let Some(region) = region_cell_of(world, centre_oid) else {
        return Vec::new();
    };
    let mut out = world.npcs_visible_from(region);
    out.extend(world.in_game_player_oids().filter(|oid| {
        world
            .objects
            .get_component::<RegionCell>(oid)
            .is_some_and(|r| regions_adjacent(region, r.0))
    }));
    out.extend(world.doors_visible_from(region));
    out.extend(world.statics_visible_from(region));
    out
}

/// Only `NPC_BODY` and `PC_BODY` keep the dead; the `*_PB` scopes drop them
/// regardless.
fn corpse_skill(skill: &Skill) -> bool {
    matches!(skill.target_type, TargetType::NpcBody | TargetType::PcBody)
}

/// A tamed beast does not count as a monster here: it would lose every buff it
/// casts on its owner.
fn is_monster(world: &World, oid: i32) -> bool {
    npc_template(world, oid).is_some_and(|t| t.is_monster() && t.type_name != "TamedBeast")
}

fn creature_dead(world: &World, oid: i32) -> bool {
    if let Some(door) = world.objects.get_component::<data::model::door::Door>(&oid) {
        return door.current_hp <= 0;
    }
    if world
        .objects
        .has_component::<data::model::static_object::StaticObj>(&oid)
    {
        return false;
    }
    is_dead(world, oid)
}

fn within(a: &Position, b: &Position, range: i32) -> bool {
    crate::game_loop::space::distance::dist3d_xyz(a.x, a.y, a.z, b.x, b.y, b.z) <= f64::from(range)
}

pub(crate) fn passes_affect_object(
    world: &World,
    caster_oid: i32,
    candidate: i32,
    object: AffectObject,
) -> bool {
    match object {
        AffectObject::All | AffectObject::Other => true,
        AffectObject::NotFriend => not_friend(world, caster_oid, candidate, false),
        AffectObject::Friend => is_friend(world, caster_oid, candidate),
        // `FriendPc` and `NotFriendPc` take players only: never a summon,
        // monster or NPC.
        AffectObject::NotFriendPc => {
            world.objects.has_component::<Player>(&candidate)
                && not_friend(world, caster_oid, candidate, true)
        }
        AffectObject::FriendPc => {
            world.objects.has_component::<Player>(&candidate)
                && is_friend(world, caster_oid, candidate)
        }
        AffectObject::Clan => clan_object(world, caster_oid, candidate),
        AffectObject::UndeadRealEnemy => {
            caster_oid != candidate
                && world
                    .objects
                    .get_component::<data::model::npc::Npc>(&candidate)
                    .and_then(|n| world.data.npc_data.get(n.npc_id))
                    .is_some_and(|t| t.race == Some(data::enums::Race::Undead.ordinal()))
                && crate::game_loop::combat::target::attackable::is_auto_attackable(
                    world, caster_oid, candidate,
                )
        }
        // Also takes traps the caster cannot see.
        AffectObject::Invisible => {
            world
                .objects
                .get_component::<data::model::components::player::AdminFlags>(&candidate)
                .is_some_and(|f| f.hidden)
                || (crate::game_loop::skills::trap::is_trap(world, candidate)
                    && !crate::game_loop::skills::trap::can_be_seen(world, candidate, caster_oid))
        }
        AffectObject::DeadNpcBody => {
            caster_oid != candidate
                && crate::game_loop::helpers::is_npc(world, candidate)
                && is_dead(world, candidate)
        }
        AffectObject::HiddenPlace => false,
        AffectObject::WyvernObject => world
            .objects
            .get_component::<data::model::npc::Npc>(&candidate)
            .is_some_and(|n| world.data.categories.contains("WYVERN_GROUP", n.npc_id)),
    }
}

fn clan_object(world: &World, caster_oid: i32, candidate: i32) -> bool {
    if caster_oid == candidate {
        return true;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
    if world.objects.has_component::<Player>(&player) {
        let clan = clan_of_or_zero(world, player);
        return clan != 0 && clan == clan_of_or_zero(world, candidate);
    }
    if !crate::game_loop::helpers::is_npc(world, caster_oid)
        || !crate::game_loop::helpers::is_npc(world, candidate)
    {
        return false;
    }
    let (Some(mine), Some(theirs)) = (
        npc_template(world, caster_oid),
        npc_template(world, candidate),
    ) else {
        return false;
    };
    !mine.clans.is_empty()
        && !theirs.clans.is_empty()
        && mine
            .clans
            .iter()
            .any(|c| c == "ALL" || theirs.clans.contains(c))
}

/// Not the complement of `is_friend`: a neutral player is a target only when
/// flagged or PK.
fn not_friend(world: &World, caster_oid: i32, candidate: i32, players_only: bool) -> bool {
    if caster_oid == candidate {
        return false;
    }
    let caster = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
    let target = crate::game_loop::combat::pvp::acting_player(world, candidate);
    let both_players = world.objects.has_component::<Player>(&caster)
        && world.objects.has_component::<Player>(&target);
    if !both_players {
        // A `Folk` caster's harmful sweep takes playables: the script hazards
        // (poison cloud, fire region) would otherwise touch nobody.
        if !crate::game_loop::helpers::is_playable(world, caster_oid)
            && crate::game_loop::helpers::is_playable(world, candidate)
            && crate::game_loop::npc::npc_template(world, caster_oid)
                .is_some_and(|t| t.type_name == "Folk")
        {
            return true;
        }
        return crate::game_loop::combat::target::attackable::is_auto_attackable(
            world, caster_oid, candidate,
        );
    }
    if caster == target {
        return false;
    }
    // Auto play hunting monsters (1) or NPCs (3) takes no player.
    let auto_play_spares_players =
        crate::game_loop::automation::play::is_auto_playing(world, caster)
            && crate::game_loop::automation::play::settings(world, caster)
                .is_some_and(|s| matches!(s.next_target_mode, 1 | 3));
    if auto_play_spares_players && !players_only {
        return false;
    }
    // The candidate itself (a summon too) is tested against the acting player,
    // either side's zone counting.
    if crate::game_loop::space::zones::is_inside_peace_zone(world, caster, candidate) {
        return false;
    }
    if world.cfg.character.alt_command_channel_friends
        && same_command_channel(world, caster, target)
    {
        return false;
    }
    if same_party(world, caster, target) {
        return false;
    }
    if crate::game_loop::events::tvt::same_team(world, caster, target) {
        return false;
    }
    if world
        .objects
        .has_component::<data::model::components::player::OlympiadObserver>(&target)
        || world
            .objects
            .has_component::<data::model::components::player::Observing>(&target)
    {
        return false;
    }
    // A siege zone decides on its own and short-circuits the rest.
    if crate::game_loop::combat::pvp::active_siege_residence(world, candidate).is_some() {
        return !crate::game_loop::combat::pvp::is_siege_friend(world, caster, target);
    }
    let arena = |oid: i32| {
        crate::game_loop::combat::pvp::in_pvp_zone(world, oid)
            && crate::game_loop::combat::pvp::active_siege_residence(world, oid).is_none()
    };
    if arena(caster_oid) && arena(candidate) {
        return true;
    }
    if crate::game_loop::combat::duel::are_dueling(world, caster, target) {
        return true;
    }
    if crate::game_loop::olympiad::matches::same_match(world, caster, target) {
        return true;
    }
    if same_clan(world, caster, target) {
        return false;
    }
    if mutual_clan_war(world, caster, target) {
        return true;
    }
    let ally_of = |oid: i32| clans::ally_of_or_zero(world, oid);
    let (a, b) = (ally_of(caster), ally_of(target));
    if a != 0 && a == b {
        return false;
    }
    let flagged = crate::game_loop::combat::pvp::flag_of(world, target) > 0;
    let pk = crate::game_loop::combat::pvp::is_pk(world, target);
    // Only a flagged target is spared here; a flagged player is still caught
    // above when at war, duelling or in an arena.
    if auto_play_spares_players && (!flagged || !pk) {
        return false;
    }
    // A summon's cast target is an enemy once no friendly rule above has
    // matched.
    if players_only {
        return flagged || pk;
    }
    let summons_aim = crate::game_loop::servitor::owner_of(world, caster_oid).and_then(|_| {
        world
            .objects
            .get_component::<data::model::components::combat::Casting>(&caster_oid)
            .map(|c| c.0.target_object_id)
    });
    if summons_aim == Some(candidate) {
        return true;
    }
    flagged || pk
}

fn command_channel_of(world: &World, party_id: u32) -> Option<u32> {
    world
        .command_channels
        .iter()
        .find(|(_, cc)| cc.parties.contains(&party_id))
        .map(|(&id, _)| id)
}

fn same_command_channel(world: &World, a: i32, b: i32) -> bool {
    let channel = |oid: i32| party_id_of(world, oid).and_then(|p| command_channel_of(world, p));
    matches!((channel(a), channel(b)), (Some(x), Some(y)) if x == y)
}

fn mutual_clan_war(world: &World, a: i32, b: i32) -> bool {
    let (Some(x), Some(y)) = (clans::clan_of(world, a), clans::clan_of(world, b)) else {
        return false;
    };
    clans::wars::at_war_between(world, x, y)
}

/// With an NPC on either side, a friend is whoever the caster may not attack; a
/// monster is never a player's friend.
fn is_friend(world: &World, caster_oid: i32, candidate: i32) -> bool {
    let (raw_caster, raw_candidate) = (caster_oid, candidate);
    // An owned summon (totem, servitor) counts as its owner, so its effects
    // never hit the owner's own side.
    let caster_oid = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
    let candidate = crate::game_loop::combat::pvp::acting_player(world, candidate);
    if caster_oid == candidate {
        return true;
    }
    let is_player = |oid: i32| world.objects.has_component::<Player>(&oid);
    if !is_player(caster_oid) || !is_player(candidate) {
        let monster =
            npc_template(world, candidate).is_some_and(data::npc_data::NpcTemplate::is_monster);
        return !(crate::game_loop::combat::target::attackable::is_auto_attackable(
            world, caster_oid, candidate,
        ) || is_player(caster_oid) && monster);
    }
    let (caster, target) = (caster_oid, candidate);
    if world.cfg.character.alt_command_channel_friends
        && same_command_channel(world, caster, target)
    {
        return true;
    }
    if same_party(world, caster, target) {
        return true;
    }
    if crate::game_loop::combat::pvp::inside_pvp_zone(world, raw_caster)
        && crate::game_loop::combat::pvp::inside_pvp_zone(world, raw_candidate)
    {
        return false;
    }
    if crate::game_loop::combat::duel::are_dueling(world, caster, target) {
        return false;
    }
    if crate::game_loop::olympiad::matches::same_match(world, caster, target) {
        return false;
    }
    if clans::clan_of(world, caster).is_some() {
        if same_clan(world, caster, target) {
            return true;
        }
        if mutual_clan_war(world, caster, target) {
            return false;
        }
    }
    let ally_of = |oid: i32| clans::ally_of_or_zero(world, oid);
    let ally = ally_of(caster);
    if ally != 0 && ally == ally_of(target) {
        return true;
    }
    if crate::game_loop::combat::pvp::active_siege_residence(world, raw_candidate).is_some() {
        return crate::game_loop::combat::pvp::is_siege_friend(world, caster, target);
    }
    let flagged = crate::game_loop::combat::pvp::flag_of(world, target) > 0;
    let pk = crate::game_loop::combat::pvp::is_pk(world, target);
    !flagged && !pk
}

fn same_party(world: &World, a: i32, b: i32) -> bool {
    matches!((party_id_of(world, a), party_id_of(world, b)), (Some(x), Some(y)) if x == y)
}

fn same_clan(world: &World, a: i32, b: i32) -> bool {
    let ca = clan_of_or_zero(world, a);
    let cb = clan_of_or_zero(world, b);
    ca > 0 && ca == cb
}
