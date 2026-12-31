use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::stats::{BaseStats, StatModifiers};
use data::model::stat_finalize::compose_base_stats_from;

/// Class template plus worn hennas and complete armor sets; `None` without a
/// `Player`. Any new flat base-stat source belongs here and nowhere else.
pub(crate) fn compose_base_stats(world: &World, oid: i32) -> Option<BaseStats> {
    let (class_id, base_class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.class_id, p.base_class_id))?;
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    let hs = crate::game_loop::character::henna::worn_stat_sums(world, oid);
    let sets = crate::game_loop::items::armor_sets::set_stat_sums(world, oid);
    let mut base = compose_base_stats_from(&t, &hs, &sets);
    if let Some(mods) = world.objects.get_component::<StatModifiers>(&oid) {
        base.refinalize(mods);
    }
    Some(base)
}
