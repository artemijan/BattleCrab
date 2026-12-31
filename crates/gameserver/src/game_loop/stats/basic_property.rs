//! Each landed debuff with a basic property cuts the next one's chance (1.0,
//! 0.6, 0.3, 0), applied after the min/max clamp. On for every NPC, pet and
//! servitor, but for players only once awakened.

use crate::game_loop::helpers::stat_add;
use crate::game_loop::world::World;
use data::model::components::stats::BasicPropertyResists;
use data::model::skill::BasicProperty;

pub(crate) const RESIST_DURATION_TICKS: u64 = 150;

pub(crate) fn has_resist(world: &World, object_id: i32) -> bool {
    match world
        .objects
        .get_component::<data::model::Player>(&object_id)
    {
        Some(player) => world
            .data
            .categories
            .contains("SIXTH_CLASS_GROUP", player.class_id),
        None => true,
    }
}

pub(crate) fn resist_bonus(world: &World, object_id: i32, property: BasicProperty) -> f64 {
    if property == BasicProperty::None || !has_resist(world, object_id) {
        return 1.0;
    }
    match resist_level(world, object_id, property) {
        0 => 1.0,
        1 => 0.6,
        2 => 0.3,
        _ => 0.0,
    }
}

/// Expiry is checked on read, never swept.
pub(crate) fn resist_level(world: &World, object_id: i32, property: BasicProperty) -> i32 {
    world
        .objects
        .get_component::<BasicPropertyResists>(&object_id)
        .map(|r| r.get(property))
        .filter(|(_, end_tick)| world.tick <= *end_tick)
        .map_or(0, |(level, _)| level)
}

/// Call only when the debuff actually landed, so resisted casts build no
/// resistance.
pub(crate) fn increase_resist_level(world: &mut World, object_id: i32, property: BasicProperty) {
    if property == BasicProperty::None || !has_resist(world, object_id) {
        return;
    }
    let expired = resist_level(world, object_id, property) == 0;
    let end_tick = world.tick + RESIST_DURATION_TICKS;
    let mut resists = world
        .objects
        .get_component::<BasicPropertyResists>(&object_id)
        .copied()
        .unwrap_or_default();
    let level = if expired {
        1
    } else {
        resists.get(property).0 + 1
    };
    resists.set(property, level, end_tick);
    world.objects.add_components(&object_id, resists);
}

/// The stat half of the resistance: applied before the clamp, unlike
/// [`resist_bonus`], so it cannot push a rate to 0.
pub(crate) fn abnormal_resist(world: &World, object_id: i32, property: BasicProperty) -> f64 {
    let stat = match property {
        BasicProperty::None => return 0.0,
        BasicProperty::Physical => data::model::stats::Stat::AbnormalResistPhysical,
        BasicProperty::Magic => data::model::stats::Stat::AbnormalResistMagical,
    };
    stat_add(world, object_id, stat)
}
