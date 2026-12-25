//! A player's `BaseStats` as the class template plus every flat bonus that
//! stacks onto it, read off the live world.

use crate::game_loop::world::World;
use data::model::Player;
use data::model::components;
use data::model::components::stats::{BaseStats, StatModifiers};
use data::model::stat_finalize::compose_base_stats_from;

/// The armor-conditioned passive buffs currently in effect for a player: for
/// every known passive skill carrying stat effects, the subset whose
/// `<armorType>` condition passes against the worn gear, as a hidden permanent
/// `ActiveBuff` (Java's `Player.addSkill` passive effects, re-evaluated at pump
/// time). Skills whose effects are all gated out contribute nothing. Shared by
/// `from_char` (enter-world) and `game_loop::stats::passive_skills` (equip changes).
/// `BaseStats` = the class template's eight values **plus every flat bonus that
/// stacks onto them**: worn hennas (Java `recalcHennaStats`) and complete armor
/// sets (`BaseStatFinalizer`'s `getBaseStatValue`).
///
/// This exists because the composition had drifted into three hand-rolled
/// copies — the login build, the henna redraw, and (once sets landed) the
/// paperdoll change — and a term added to one is invisible to the others. Any
/// new flat base-stat source belongs here and nowhere else.
///
/// `None` when the object has no `Player`, i.e. nothing to compose for.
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
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.0)
        .unwrap_or_default();
    let hs = world.data.hennas.stat_sums(&slots);
    let sets = crate::game_loop::items::armor_sets::set_stat_sums(world, oid);
    let mut base = compose_base_stats_from(&t, &hs, &sets);
    if let Some(mods) = world.objects.get_component::<StatModifiers>(&oid) {
        base.refinalize(mods);
    }
    Some(base)
}
