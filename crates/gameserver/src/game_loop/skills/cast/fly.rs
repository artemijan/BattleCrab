use crate::game_loop::space::distance::collision_radius;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components;
use data::model::skill::Skill;
use data::model::skill::target::SkillFly;

pub(super) fn handle_skill_fly(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    fly: SkillFly,
) {
    use std::f64::consts::PI;
    let Some(from) = maybe_position(world, caster_oid) else {
        return;
    };
    let offset = position::heading_offset;
    let mut fly_type = data::enums::FlyType::Charge;
    let (x, y, z) = match fly {
        SkillFly::ToTarget if caster_oid == target_oid => {
            // A course of 180 degrees plus PI is a full turn: straight ahead by
            // `castRange`.
            offset(&from, from.heading, PI, f64::from(skill.cast_range))
        }
        SkillFly::ToTarget => {
            let Some(to) = maybe_position(world, target_oid) else {
                return;
            };
            (to.x, to.y, to.z)
        }
        SkillFly::Back => {
            fly_type = data::enums::FlyType::WarpBack;
            offset(&from, from.heading, 0.0, f64::from(skill.cast_range))
        }
        SkillFly::TargetLeft | SkillFly::TargetRight => {
            let Some(to) = maybe_position(world, target_oid) else {
                return;
            };
            let course = if fly == SkillFly::TargetLeft {
                270f64.to_radians()
            } else {
                90f64.to_radians()
            };
            offset(
                &to,
                to.heading,
                course,
                collision_radius(world, caster_oid) + collision_radius(world, target_oid),
            )
        }
    };

    // A flying caster is not held to the ground mesh.
    let flying = world
        .objects
        .get_component::<Player>(&caster_oid)
        .is_some_and(Player::is_flying);
    let dest = if flying {
        (x, y, z)
    } else {
        world
            .geo_of(caster_oid)
            .get_valid_location(from.x, from.y, from.z, x, y, z)
    };

    world
        .objects
        .remove_component::<components::combat::Intent>(&caster_oid);

    let timing = data::model::skill::effects::FlyTiming {
        animation_speed: 333,
        ..Default::default()
    };
    position::slide_to_timed(world, caster_oid, dest, fly_type, timing);
    // Forced: the unforced check in `slide_to` skips a landing under 100 units
    // from the last one.
    crate::game_loop::space::zones::revalidate_zone(world, caster_oid, true);
}
