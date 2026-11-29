//! The delayed half of Java's `CreatureStat.recalculateStats`.
//!
//! Java schedules every recompute 50 ms out and folds the requests made
//! meanwhile into it; its delayed pumps (`TriggerSkillByStat`, and here
//! `TriggerSkillByMaxHp`) run after every other pump, so they read the
//! finished stats. This port recomputes in place, so only those pumps wait:
//! every path that refolds a creature's stats calls [`request`], and
//! [`run`] fires them once per pending task.

use crate::model::components::stats::StatPumpPending;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// A creature's stats were just recomputed: run the delayed pumps 50 ms out,
/// unless a run is already pending.
pub(crate) fn request(world: &mut World, object_id: i32) {
    if world.objects.has_component::<StatPumpPending>(&object_id) {
        return;
    }
    world.objects.add_components(&object_id, StatPumpPending);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(50),
        ScheduledTask::StatPump { object_id },
    );
}

/// The scheduled run: refold the gated pumps while the pending mark still
/// swallows the refold's own request, then clear it, so a cast the triggers
/// fire (which recomputes again) can request the next one.
pub(crate) fn run(world: &mut World, object_id: i32) {
    // `_attackSpeedMultiplier = Formulas.calcAtkSpdMultiplier(…)` ends the
    // pumps of the recalculation task.
    if let Some(combat) = world
        .objects
        .get_component_mut::<crate::model::components::stats::CombatStats>(&object_id)
        && combat.atk_speed_mult_calc > 0.0
    {
        combat.atk_speed_mult = combat.atk_speed_mult_calc;
    }
    refold_gated(world, object_id);
    crate::game_loop::character::player_info::send_defence_type_changes(world, object_id);
    // `CreatureStat.recalculateStats`' task: after the pumps, the modified
    // stats go to the client…
    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id);
    // …and the pumps of the passives that ask for these have run: `EnlargeSlot`
    // resends the capacities, `ExpModify` the exp tooltip.
    resend_pumped_counters(world, object_id);
    world
        .objects
        .remove_component::<StatPumpPending>(&object_id);
    crate::game_loop::character::combat_power::refresh(world, object_id);
    crate::game_loop::character::magic_lamp::on_stats_recomputed(world, object_id);
    crate::game_loop::character::status_bonus::on_stats_recomputed(world, object_id);
    crate::game_loop::skills::effects::pump_stat_triggers(world, object_id);
    // `PlayerStat.onRecalculateStats`' tail.
    if crate::game_loop::skills::effects::has_any_abnormal(
        world,
        object_id,
        &["ABILITY_CHANGE".to_string()],
    ) {
        crate::game_loop::servitor::recompute_servitors(world, object_id);
    }
}

/// What `EnlargeSlot.pump` and `ExpModify.pump` send from inside a recompute.
fn resend_pumped_counters(world: &mut World, object_id: i32) {
    use crate::model::stats::Stat;
    let Some(mods) = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&object_id)
    else {
        return;
    };
    let enlarges = [
        Stat::InventoryNormal,
        Stat::StoragePrivate,
        Stat::TradeSell,
        Stat::TradeBuy,
        Stat::RecipeDwarven,
        Stat::RecipeCommon,
    ]
    .iter()
    .any(|s| mods.add.contains_key(s));
    let boosts = mods.add.contains_key(&Stat::BonusExpBuffs)
        || mods.add.contains_key(&Stat::BonusExpPassives);
    if enlarges {
        crate::game_loop::character::inventory::send_storage_max_count(world, object_id);
    }
    if boosts {
        crate::game_loop::character::vitality::send_user_boost_stat(world, object_id);
    }
}

/// Java re-runs every pump on each recompute; the port refolds only on a
/// buff change. So a `StatAddFor*` contribution whose test moved without one
/// (a level gained, max MP crossing its line) is refolded here, and the
/// client hears about it only if the maps moved.
fn refold_gated(world: &mut World, object_id: i32) {
    use crate::model::components::skills::Buffs;
    use crate::model::components::stats::StatModifiers;
    let gated = world
        .objects
        .get_component::<Buffs>(&object_id)
        .is_some_and(|b| {
            b.0.iter()
                .flat_map(|b| &b.effects)
                .any(|e| e.gate.is_some())
        });
    if !gated {
        return;
    }
    let maps = |world: &World| {
        world
            .objects
            .get_component::<StatModifiers>(&object_id)
            .map(|m| (m.add.clone(), m.mul.clone()))
    };
    let before = maps(world);
    crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| ctx.rebuild());
    if maps(world) != before {
        crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
        crate::game_loop::character::player_info::send_user_info(world, object_id);
    }
}
