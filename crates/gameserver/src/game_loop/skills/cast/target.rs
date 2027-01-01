use crate::game_loop::npc::is_chest;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::Collision;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::skill::target::TargetType;
use network::server_packets;

/// Refusal with no message: only `ActionFailed` goes out.
pub(crate) const SILENT_REFUSAL: i16 = 0;

/// `Err` is the system message to send with `ActionFailed`, or
/// `SILENT_REFUSAL`.
#[expect(
    clippy::match_same_arms,
    reason = "each arm names the Java target handler it ports"
)]
pub(crate) fn resolve_cast_target(
    world: &World,
    caster: &Player,
    caster_pos: &Position,
    caster_target: Option<i32>,
    skill: &Skill,
    ctrl: bool,
    shift: bool,
) -> Result<i32, i16> {
    use server_packets::sm_ids;

    let resolved = match skill.target_type {
        TargetType::None_ => return Ok(caster.object_id),
        TargetType::Ground => {
            let Some(gp) = world
                .objects
                .get_component::<data::model::components::space::GroundSkillTarget>(
                    &caster.object_id,
                )
                .copied()
            else {
                return Err(sm_ids::INVALID_TARGET);
            };
            if shift {
                let reach = f64::from(skill.cast_range)
                    + world
                        .objects
                        .get_component::<Collision>(&caster.object_id)
                        .map_or(0.0, |c| c.radius);
                let (dx, dy) = (
                    f64::from(gp.x - caster_pos.x),
                    f64::from(gp.y - caster_pos.y),
                );
                if dx * dx + dy * dy > reach * reach {
                    return Err(SILENT_REFUSAL);
                }
            }
            if !world.geo_of(caster.object_id).can_see_target(
                caster_pos.x,
                caster_pos.y,
                caster_pos.z,
                gp.x,
                gp.y,
                gp.z,
            ) {
                return Err(sm_ids::CANNOT_SEE_TARGET);
            }
            // Tested at five points (centre and N/S/E/W at `effectRange`),
            // never inside an instance.
            if skill.is_bad()
                && crate::game_loop::helpers::instance_of(world, caster.object_id) == 0
            {
                let r = skill.effect_range;
                let clips_peace =
                    [(0, 0), (0, r), (0, -r), (r, 0), (-r, 0)]
                        .iter()
                        .any(|&(ox, oy)| {
                            world
                                .data
                                .zone_data
                                .zones_at(gp.x + ox, gp.y + oy, gp.z)
                                .any(|z| z.kind == data::zone_data::ZoneKind::Peace)
                        });
                if clips_peace {
                    return Err(sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE);
                }
            }
            return Ok(caster.object_id);
        }
        TargetType::Self_ => {
            let in_peace = crate::game_loop::space::zones::has_zone_flag(
                world,
                caster.object_id,
                data::zone_data::ZoneKind::Peace,
            );
            if in_peace && skill.is_bad() {
                return Err(sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE);
            }
            return Ok(caster.object_id);
        }
        TargetType::MyParty => {
            return Ok(caster_target
                .filter(|&t| {
                    t != caster.object_id
                        && world.objects.has_component::<Player>(&t)
                        && crate::game_loop::party::same_party(world, caster.object_id, t)
                })
                .unwrap_or(caster.object_id));
        }
        // Friend or foe, alive or dead; a self target skips the line-of-sight
        // check.
        TargetType::Target => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            if t == caster.object_id {
                return Ok(t);
            }
            t
        }
        // A clean player needs Ctrl with `Enemy` and is refused outright with
        // `EnemyOnly`.
        TargetType::Enemy | TargetType::EnemyOnly => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            if t == caster.object_id {
                return Err(sm_ids::INVALID_TARGET);
            }
            let (.., dead) = target_state(world, t).ok_or(sm_ids::INVALID_TARGET)?;
            if dead && !skill.stay_after_death {
                return Err(sm_ids::INVALID_TARGET);
            }
            let auto_attackable = crate::game_loop::combat::target::attackable::is_auto_attackable(
                world,
                caster.object_id,
                t,
            );
            if !auto_attackable
                && (!ctrl
                    || skill.target_type == TargetType::EnemyOnly
                    || world.objects.has_component::<data::model::door::Door>(&t))
            {
                return Err(sm_ids::INVALID_TARGET);
            }
            finalize_target(world, caster.object_id, t, skill.target_type, skill)?;
            if ctrl
                && crate::game_loop::combat::pvp::is_siege_friend(
                    world,
                    caster.object_id,
                    crate::game_loop::combat::pvp::acting_player(world, t),
                )
            {
                return Err(
                    sm_ids::FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE,
                );
            }
            return Ok(t);
        }
        // Ctrl does not override.
        TargetType::EnemyNot => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            if t == caster.object_id {
                return Ok(t);
            }
            if crate::game_loop::combat::target::attackable::is_auto_attackable(
                world,
                caster.object_id,
                t,
            ) {
                return Err(sm_ids::INVALID_TARGET);
            }
            t
        }
        TargetType::NpcBody => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            let is_dead_npc = world
                .objects
                .get_component::<data::model::npc::Npc>(&t)
                .is_some()
                && world
                    .objects
                    .get_component::<Vitals>(&t)
                    .is_some_and(|v| v.dead);
            if !is_dead_npc {
                return Err(sm_ids::INVALID_TARGET);
            }
            t
        }
        TargetType::PcBody => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            let is_revivable = world.objects.has_component::<Player>(&t)
                || world
                    .objects
                    .has_component::<data::model::components::summons::PetOf>(&t);
            let is_dead = world
                .objects
                .get_component::<Vitals>(&t)
                .is_some_and(|v| v.dead);
            if !is_revivable || !is_dead {
                return Err(sm_ids::INVALID_TARGET);
            }
            t
        }
        TargetType::Summon => {
            return crate::game_loop::servitor::first_servitor(world, caster.object_id)
                .ok_or(SILENT_REFUSAL);
        }
        TargetType::Others => {
            let t = caster_target.ok_or(SILENT_REFUSAL)?;
            if t == caster.object_id {
                return Err(sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
            }
            return Ok(t);
        }
        TargetType::DoorTreasure => {
            let t = caster_target.ok_or(sm_ids::THAT_IS_AN_INCORRECT_TARGET)?;
            let is_door = world.objects.has_component::<data::model::door::Door>(&t);
            if !is_door && !is_chest(world, t) {
                return Err(sm_ids::THAT_IS_AN_INCORRECT_TARGET);
            }
            return Ok(t);
        }
        TargetType::OwnerPet => return Ok(caster.object_id),
        TargetType::HolyThing
        | TargetType::Artillery
        | TargetType::AdvanceBase
        | TargetType::FortressFlagpole => {
            return caster_target
                .filter(|&t| selection_fits(world, caster.object_id, t, skill.target_type))
                .ok_or(sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        }
        TargetType::MyMentor => {
            return my_mentor(world, caster.object_id).ok_or(sm_ids::INVALID_TARGET);
        }
        TargetType::Item | TargetType::WyvernTarget | TargetType::Other => {
            return Err(sm_ids::INVALID_TARGET);
        }
    };
    target_state(world, resolved).ok_or(sm_ids::INVALID_TARGET)?;
    finalize_target(world, caster.object_id, resolved, skill.target_type, skill)
}

pub(crate) fn my_mentor(world: &World, caster: i32) -> Option<i32> {
    world
        .mentoring
        .mentor_of(caster)
        .filter(|m| world.objects.has_component::<Player>(m))
}

const ADVANCE_BASE_NPC_ID: i32 = 36590;

pub(crate) fn is_artefact(world: &World, oid: i32) -> bool {
    npc_template(world, oid).is_some_and(|t| t.type_name == "Artefact")
}

pub(crate) fn selection_fits(
    world: &World,
    caster_oid: i32,
    selected: i32,
    target_type: TargetType,
) -> bool {
    match target_type {
        TargetType::HolyThing => is_artefact(world, selected),
        TargetType::Artillery => {
            let Some(door) = world
                .objects
                .get_component::<data::model::door::Door>(&selected)
            else {
                return false;
            };
            let shows_hp = world
                .data
                .door_data
                .get(door.door_id)
                .is_some_and(|t| t.show_hp);
            door.current_hp > 0
                && crate::game_loop::siege::attackable_door(world, caster_oid, selected)
                && crate::game_loop::npc::doors::door_siege(world, selected, shows_hp).enemy
        }
        TargetType::AdvanceBase => {
            world
                .objects
                .get_component::<data::model::npc::Npc>(&selected)
                .is_some_and(|n| n.npc_id == ADVANCE_BASE_NPC_ID)
                && !crate::game_loop::helpers::is_dead(world, selected)
        }
        TargetType::FortressFlagpole => {
            let zones = &world.data.zone_data;
            crate::game_loop::space::position::maybe_position(world, caster_oid).is_some_and(|p| {
                zones.in_hq_zone(p.x, p.y, p.z)
                    && zones
                        .zone_at(data::zone_data::ZoneKind::Fort, p.x, p.y, p.z)
                        .is_some()
            }) && world
                .objects
                .get_component::<data::model::static_object::StaticObj>(&selected)
                .and_then(|s| world.data.static_object_data.get(s.static_id))
                .is_some_and(|t| t.name.contains("flagpole"))
        }
        _ => false,
    }
}

/// For NPC AI casts and triggers: never forces, never messages. `target_type`
/// is separate because a trigger resolves its own.
#[expect(
    clippy::match_same_arms,
    reason = "each arm names the Java target handler it ports"
)]
pub(crate) fn resolve_handler_target(
    world: &World,
    caster_oid: i32,
    selected_oid: i32,
    target_type: TargetType,
    skill: &Skill,
    dont_move: bool,
) -> Option<i32> {
    use crate::game_loop::combat::target;
    use crate::game_loop::helpers;
    use crate::game_loop::servitor;
    use crate::game_loop::space::zones::in_zone;
    use data::zone_data::ZoneKind;

    let resolved = match target_type {
        TargetType::None_ => return Some(caster_oid),
        TargetType::MyParty => {
            let mate = selected_oid != caster_oid
                && world
                    .objects
                    .has_component::<data::model::Player>(&selected_oid)
                && crate::game_loop::party::same_party(world, caster_oid, selected_oid);
            return Some(if mate { selected_oid } else { caster_oid });
        }
        TargetType::Self_ => {
            if skill.is_bad() && in_zone(world, caster_oid, ZoneKind::Peace) {
                return None;
            }
            return Some(caster_oid);
        }
        TargetType::Ground => return None,
        TargetType::Others => {
            return (selected_oid != caster_oid).then_some(selected_oid);
        }
        TargetType::DoorTreasure => {
            let is_door = world
                .objects
                .has_component::<data::model::door::Door>(&selected_oid);
            return (is_door || is_chest(world, selected_oid)).then_some(selected_oid);
        }
        TargetType::Summon => return servitor::first_servitor(world, caster_oid),
        TargetType::Target => {
            if selected_oid == caster_oid {
                return Some(caster_oid);
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        TargetType::Enemy | TargetType::EnemyOnly => {
            if selected_oid == caster_oid {
                return None;
            }
            if helpers::is_dead(world, selected_oid) && !skill.stay_after_death {
                return None;
            }
            if !target::attackable::is_auto_attackable(world, caster_oid, selected_oid) {
                return None;
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        TargetType::EnemyNot => {
            if selected_oid == caster_oid {
                return Some(caster_oid);
            }
            if target::attackable::is_auto_attackable(world, caster_oid, selected_oid) {
                return None;
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        TargetType::NpcBody | TargetType::PcBody => {
            let kind = if target_type == TargetType::NpcBody {
                world
                    .objects
                    .has_component::<data::model::npc::Npc>(&selected_oid)
            } else {
                world
                    .objects
                    .has_component::<data::model::Player>(&selected_oid)
                    || world
                        .objects
                        .has_component::<data::model::components::summons::PetOf>(&selected_oid)
            };
            if !kind || !helpers::is_dead(world, selected_oid) {
                return None;
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        // A summon casting an `OWNER_PET` skill targets its owner, never its
        // selection; a plain NPC finds no target.
        TargetType::OwnerPet => {
            if world
                .objects
                .has_component::<data::model::Player>(&caster_oid)
            {
                caster_oid
            } else {
                crate::game_loop::servitor::owner_of(world, caster_oid)?
            }
        }
        TargetType::Other => selected_oid,
        TargetType::HolyThing
        | TargetType::Artillery
        | TargetType::AdvanceBase
        | TargetType::FortressFlagpole => {
            return selection_fits(world, caster_oid, selected_oid, target_type)
                .then_some(selected_oid);
        }
        TargetType::MyMentor => {
            if !world
                .objects
                .has_component::<data::model::Player>(&caster_oid)
            {
                return None;
            }
            return my_mentor(world, caster_oid);
        }
        TargetType::Item | TargetType::WyvernTarget => return None,
    };

    finalize_target(world, caster_oid, resolved, target_type, skill).ok()
}

/// 2D centre distance, no collision radii.
fn within_cast_range(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    crate::game_loop::space::distance::distance_2d(world, caster_oid, target_oid)
        .is_some_and(|d| d <= f64::from(skill.cast_range))
}

/// Line of sight is skipped for doors: a closed gate occludes the ray to its
/// own centre.
pub(crate) fn finalize_target(
    world: &World,
    caster_oid: i32,
    resolved: i32,
    target_type: TargetType,
    skill: &Skill,
) -> Result<i32, i16> {
    use server_packets::sm_ids;
    let Some((from, to)) = positions_of(world, caster_oid, resolved) else {
        return Err(sm_ids::CANNOT_SEE_TARGET);
    };
    // Only `Target` and `EnemyNot` check the walkable line for a rush.
    if skill.fly.is_some()
        && matches!(target_type, TargetType::Target | TargetType::EnemyNot)
        && resolved != caster_oid
        && !world
            .geo_of(caster_oid)
            .can_move_to_target(from.x, from.y, from.z, to.x, to.y, to.z)
    {
        return Err(sm_ids::THE_TARGET_IS_LOCATED_WHERE_YOU_CANNOT_CHARGE);
    }
    if !crate::game_loop::space::position::can_see_object(world, caster_oid, &from, resolved, &to) {
        return Err(sm_ids::CANNOT_SEE_TARGET);
    }
    if matches!(target_type, TargetType::Enemy | TargetType::EnemyOnly)
        && crate::game_loop::space::zones::is_inside_peace_zone(world, caster_oid, resolved)
    {
        return Err(sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE);
    }
    Ok(resolved)
}

pub(crate) fn target_state(world: &World, object_id: i32) -> Option<(i32, i32, i32, bool)> {
    if world.objects.get_component::<Player>(&object_id).is_some() {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        let vitals = world.objects.get_component::<Vitals>(&object_id)?;
        return Some((pos.x, pos.y, pos.z, vitals.dead));
    }
    // A breached door counts as dead, so a skill cannot re-hit it.
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        return Some((pos.x, pos.y, pos.z, door.current_hp <= 0));
    }
    if world
        .objects
        .has_component::<data::model::static_object::StaticObj>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        return Some((pos.x, pos.y, pos.z, false));
    }
    world
        .objects
        .get_component::<data::model::npc::Npc>(&object_id)?;
    let pos = world.objects.get_component::<Position>(&object_id)?;
    let vitals = world.objects.get_component::<Vitals>(&object_id)?;
    Some((pos.x, pos.y, pos.z, vitals.dead))
}

pub(crate) fn in_cast_range(
    world: &World,
    caster_oid: i32,
    caster_pos: &Position,
    target_oid: i32,
    range: i32,
    include_z: bool,
) -> bool {
    let Some((tx, ty, tz, _)) = target_state(world, target_oid) else {
        return false;
    };
    // A siege door has no `Collision`: use the template radius, as the
    // walk-to-cast geometry does.
    let target_radius = world
        .objects
        .get_component::<Collision>(&target_oid)
        .map_or_else(
            || {
                world
                    .objects
                    .get_component::<data::model::door::Door>(&target_oid)
                    .map_or(0.0, |d| {
                        crate::game_loop::combat::door_collision_radius(world, d.door_id)
                    })
            },
            |c| c.radius,
        );
    let caster_radius = world
        .objects
        .get_component::<Collision>(&caster_oid)
        .map_or(0.0, |c| c.radius);
    let (dx, dy, dz) = (
        f64::from(tx - caster_pos.x),
        f64::from(ty - caster_pos.y),
        f64::from(tz - caster_pos.z),
    );
    let d2 = dx * dx + dy * dy + if include_z { dz * dz } else { 0.0 };
    let reach = f64::from(range) + caster_radius + target_radius;
    d2 <= reach * reach
}
