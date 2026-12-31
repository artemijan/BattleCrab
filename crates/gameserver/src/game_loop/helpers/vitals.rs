use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model;
use data::model::Player;
use data::model::components::social::Friends;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use data::model::inventory::Inventory;
use data::model::stats::Stat;

/// Counted in `i64`: the `i32` product overflows from 21,474,837 at 100 %.
pub(crate) fn whole_percent(value: i32, percent: i32) -> i32 {
    (i64::from(value) * i64::from(percent) / 100).to_i32()
}

pub(crate) fn in_zone(world: &World, object_id: i32, zone: &data::zone_data::Zone) -> bool {
    world
        .objects
        .get_component::<model::components::space::Position>(&object_id)
        .is_some_and(|p| zone.contains(p.x, p.y, p.z))
}

pub(crate) fn hp_pair(world: &World, object_id: i32) -> Option<(f64, f64)> {
    world
        .objects
        .get_component::<Vitals>(&object_id)
        .map(|v| (v.cur_hp, f64::from(v.max_hp)))
}

/// `None` also for a zero maximum (an NPC before its first stat recompute),
/// which would divide to `NaN`.
pub(crate) fn hp_fraction(world: &World, object_id: i32) -> Option<f64> {
    world
        .objects
        .get_component::<Vitals>(&object_id)
        .filter(|v| v.max_hp > 0)
        .map(|v| v.cur_hp / f64::from(v.max_hp))
}

/// Truncated; 0 for an object with no HP.
pub(crate) fn current_hp_percent(world: &World, object_id: i32) -> i32 {
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        let max = crate::game_loop::npc::doors::door_max_hp(world, door);
        return model::max_vitals::hp_percent_of(f64::from(door.current_hp), max);
    }
    world
        .objects
        .get_component::<Vitals>(&object_id)
        .map_or(0, |v| model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp))
}

/// Also `true` without [`Vitals`]: the object left the world or was never a
/// creature.
pub(crate) fn is_dead(world: &World, object_id: i32) -> bool {
    world.comp_opt::<Vitals>(object_id).is_none_or(|v| v.dead)
}
pub(crate) fn is_alike_dead(world: &World, object_id: i32) -> bool {
    is_dead(world, object_id) || is_fake_death(world, object_id)
}

pub(crate) fn is_fake_death(world: &World, object_id: i32) -> bool {
    crate::game_loop::skills::abnormal::flags_of(world, object_id)
        & data::model::skill::effect_flag::FAKE_DEATH
        != 0
}

pub(crate) fn is_friend(world: &World, owner_oid: i32, target_oid: i32) -> bool {
    world.comp_is::<Friends>(owner_oid, |fl| fl.0.iter().any(|f| f.char_id == target_oid))
}

/// 0x01 friend, 0x02 same clan, 0x04 mentor or mentee, 0x08 same alliance.
/// `None` when either is not a player.
pub(crate) fn relation_mask(world: &World, player: i32, other: i32) -> Option<u8> {
    let of = |oid| world.comp_opt::<data::model::Player>(oid);
    let (me, them) = (of(player)?, of(other)?);
    let mentoring =
        world.mentoring.is_pair(player, other) || world.mentoring.is_pair(other, player);
    let relations = [
        (0x01, is_friend(world, player, other)),
        (0x02, me.clan_id > 0 && me.clan_id == them.clan_id),
        (0x04, mentoring),
        (0x08, me.ally_id > 0 && me.ally_id == them.ally_id),
    ];
    let held = relations.iter().filter(|(_, holds)| *holds);
    Some(held.map(|(bit, _)| bit).sum())
}

pub(crate) fn spend_mp(world: &mut World, object_id: i32, amount: f64) {
    let changed = match world.objects.get_component_mut::<Vitals>(&object_id) {
        Some(v) => {
            let before = v.cur_mp.to_i32();
            v.cur_mp = (v.cur_mp - amount).max(0.0);
            #[expect(clippy::float_cmp, reason = "Java compares the two exactly")]
            let changed = f64::from(before) != v.cur_mp;
            !v.dead && changed
        }
        None => false,
    };
    if changed
        && world
            .objects
            .has_component::<data::model::npc::Npc>(&object_id)
    {
        crate::game_loop::stats::regen::broadcast_npc_status(world, object_id);
    }
}

pub(crate) fn restore_hp_mp(world: &mut World, object_id: i32) {
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&object_id) {
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
}

pub(crate) fn recalculate_player_stats(world: &mut World, object_id: i32) {
    use data::model::components::stats::{BaseStats, CombatStats, Speeds};
    if let Some((p, base, mods, inventory, mut speeds, mut combat)) = world.objects.get_many_mut::<(
        &Player,
        &BaseStats,
        &StatModifiers,
        &Inventory,
        &mut Speeds,
        &mut CombatStats,
    )>(&object_id)
    {
        p.recalculate_stats(&world.data, base, mods, inventory, &mut speeds, &mut combat);
    }
    crate::game_loop::space::position::stop_if_halted(world, object_id);
}

/// [`recalculate_player_stats`] leaves max HP/MP/CP alone; use this after
/// anything that can move them too.
pub(crate) fn recalculate_player_stats_and_vitals(world: &mut World, object_id: i32) {
    recalculate_player_stats(world, object_id);
    crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
}

pub(crate) fn vitals_pair(
    world: &World,
    player_oid: i32,
) -> Option<(Vitals, model::components::stats::PlayerVitals)> {
    Some((
        world
            .objects
            .get_component::<Vitals>(&player_oid)
            .copied()?,
        world
            .objects
            .get_component::<model::components::stats::PlayerVitals>(&player_oid)
            .copied()?,
    ))
}

pub(crate) fn absorb_into_hp(world: &mut World, attacker: i32, absorbed: f64) {
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&attacker) {
        v.cur_hp = (v.cur_hp + absorbed).min(f64::from(v.max_hp));
    }
}
pub(crate) fn stat_add(world: &World, object_id: i32, stat: Stat) -> f64 {
    world.comp_or(object_id, 0.0, |m: &StatModifiers| m.add_of(stat))
}

pub(crate) fn stat_mul(world: &World, object_id: i32, stat: Stat) -> f64 {
    world.comp_or(object_id, 1.0, |m: &StatModifiers| m.mul_of(stat))
}

pub(crate) fn get_value(world: &World, object_id: i32, stat: Stat) -> Option<f64> {
    use data::model::components::stats::{BaseStats, CombatStats};
    let base = || world.objects.get_component::<BaseStats>(&object_id);
    let combat = || world.objects.get_component::<CombatStats>(&object_id);
    let vitals = || world.objects.get_component::<Vitals>(&object_id);
    Some(match stat {
        Stat::StatStr => f64::from(base()?.str_),
        Stat::StatDex => f64::from(base()?.dex),
        Stat::StatCon => f64::from(base()?.con),
        Stat::StatInt => f64::from(base()?.int_),
        Stat::StatWit => f64::from(base()?.wit),
        Stat::StatMen => f64::from(base()?.men),
        Stat::MaxHp => f64::from(vitals()?.max_hp),
        Stat::MaxMp => f64::from(vitals()?.max_mp),
        Stat::PhysicalAttack => combat()?.p_atk,
        Stat::MagicalAttack => combat()?.m_atk,
        Stat::PhysicalDefence => combat()?.p_def,
        Stat::MagicalDefence => combat()?.m_def,
        Stat::PhysicalAttackSpeed => f64::from(combat()?.p_atk_spd),
        Stat::MagicAttackSpeed => f64::from(combat()?.m_atk_spd),
        Stat::AccuracyCombat => f64::from(combat()?.accuracy),
        Stat::AccuracyMagic => f64::from(combat()?.magic_accuracy),
        Stat::CriticalRate => combat()?.crit_hit,
        Stat::CriticalRateSkill => combat()?.p_skill_crit_rate,
        Stat::MagicCriticalRate => combat()?.m_crit_hit,
        _ => stat_mul(world, object_id, stat) * stat_add(world, object_id, stat),
    })
}

pub(crate) fn stat_value(world: &World, object_id: i32, stat: Stat, base: f64) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&object_id)
        .map_or(base, |m| {
            data::model::stat_finalize::finalize(m, stat, base)
        })
}
