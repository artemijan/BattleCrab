//! Vitals, zones, stats and death checks.

use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model;
use data::model::Player;
use data::model::components::social::Friends;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use data::model::inventory::Inventory;
use data::model::stats::Stat;

/// Java's `(value * percent) / 100` in whole numbers. Its `int` product turns
/// negative from 21,474,837 at 100 %; here it is counted in `i64`.
pub(crate) fn whole_percent(value: i32, percent: i32) -> i32 {
    (i64::from(value) * i64::from(percent) / 100).to_i32()
}

/// Whether an object currently stands inside `zone` — Java
/// `ZoneType.isInsideZone(object)`.
///
/// `false` for an object that has left the world. Every caller is sweeping a
/// boss lair for "who is in here", and something with no position is not in
/// here.
///
/// Takes a resolved `&Zone` rather than a zone id because the callers are
/// filters over a region's worth of objects: the lookup is hoisted out of the
/// loop, which is also what makes the missing-zone case theirs to decide. Those
/// that keep an id-based check split on it deliberately —
/// `is_some_and` for "is this player in the boss zone?" (no zone ⇒ no) against
/// `is_none_or` for "has the boss left its lair?" (no zone ⇒ don't drag it
/// back) — so folding them in here would have to pick one and silently change
/// the other.
pub(crate) fn in_zone(world: &World, object_id: i32, zone: &data::zone_data::Zone) -> bool {
    world
        .objects
        .get_component::<model::components::space::Position>(&object_id)
        .is_some_and(|p| zone.contains(p.x, p.y, p.z))
}

/// A creature's `(current, maximum)` HP, the maximum widened to `f64` so the
/// pair can be divided or compared without a cast at every use.
///
/// `None` once the object has left the world. Callers that only want the ratio
/// should take [`hp_fraction`], which also handles a zero maximum.
pub(crate) fn hp_pair(world: &World, object_id: i32) -> Option<(f64, f64)> {
    world
        .objects
        .get_component::<Vitals>(&object_id)
        .map(|v| (v.cur_hp, f64::from(v.max_hp)))
}

/// A creature's HP as a fraction of its maximum, `0.0..=1.0` — Java's
/// `getCurrentHp() / getMaxHp()`, the number behind every "below N%" gate.
///
/// `None` for a departed object **and** for a zero maximum. That second case is
/// not paranoia: `max_hp` is 0 between an NPC's spawn and its first stat
/// recompute, and dividing there yields a `NaN` that compares `false` against
/// every threshold — so a boss script silently behaves as though the mob were
/// at full health. Every caller guarded it separately, in four different ways,
/// and one had missed it.
///
/// The fraction is canonical rather than a percentage on purpose: what each
/// caller does with a missing answer is *theirs*. `npc_cast` treats it as
/// "healthy, don't heal", `cubic` as "dead, skip", and those are opposite
/// defaults that must not be folded into one helper.
pub(crate) fn hp_fraction(world: &World, object_id: i32) -> Option<f64> {
    world
        .objects
        .get_component::<Vitals>(&object_id)
        .filter(|v| v.max_hp > 0)
        .map(|v| v.cur_hp / f64::from(v.max_hp))
}

/// Java `getCurrentHpPercent()` over a creature or a door, which keeps its HP
/// on the `Door` itself: `(int) ((currentHp * 100) / maxHp)`, truncated. 0 for
/// an object with neither.
pub(crate) fn current_hp_percent(world: &World, object_id: i32) -> i32 {
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        // `Door.getMaxHp()`, the castle upgrade included.
        let max = crate::game_loop::npc::doors::door_max_hp(world, door);
        return model::max_vitals::hp_percent_of(f64::from(door.current_hp), max);
    }
    world
        .objects
        .get_component::<Vitals>(&object_id)
        .map_or(0, |v| model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp))
}

/// Whether a creature counts as dead — **`true` when it has no [`Vitals`] at
/// all**.
///
/// [`Vitals`] is attached once at NPC spawn and player load and is never
/// removed on its own, so "no Vitals" means the object has left the world or
/// was never a creature (a dropped item, a door). Every caller is a
/// "may I still act on this target?" guard, and for those, an object that
/// isn't there must answer the same way a corpse does.
pub(crate) fn is_dead(world: &World, object_id: i32) -> bool {
    world.comp_opt::<Vitals>(object_id).is_none_or(|v| v.dead)
}
/// Java `Creature.isAlikeDead()` — really dead, or playing dead.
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

/// What `other` is to `player`, as the trade window and a whisper show it: 0x01
/// on the friend list, 0x02 same clan, 0x04 mentor or mentee, 0x08 same
/// alliance. `None` when either is not a player.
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

/// Charge a creature's MP, floored at zero — the write half of every "does it
/// have the MP for this?" check (skill and shot costs, NPC buff casts, zone and
/// toggle upkeep).
///
/// No-op for an object that has left the world, and deliberately **not** a
/// check: Java's callers compare against the cost themselves, each with its own
/// refusal (a system message, a toggle that switches off, a different HTML
/// page), so the affordability test stays with the caller and only the clamped
/// subtraction lives here.
///
/// An NPC whose MP changed broadcasts its status (`CreatureStatus.setCurrentMp`
/// → `broadcastStatusUpdate`: `(int)` old MP against the new value, nothing
/// for a dead one), so its MP bar follows a cast.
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

/// Re-run [`Player::recalculate_stats`] for a player, folding the current
/// `BaseStats`/`StatModifiers`/paperdoll into `Speeds` + `CombatStats`.
///
/// No-op for anything that isn't a player with the full stat component set
/// (NPCs recompute through `recompute_npc_stats_from_buffs` instead).
///
/// Callers that mutate one of the inputs (`StatModifiers`, `BaseStats`) have to
/// do that in their own borrow *before* calling this; the recompute reads them
/// back through a fresh lookup.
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

/// [`recalculate_player_stats`] plus the max HP/MP/CP pass, which Java runs
/// inside the same `recalculateStats` but which lives on a separate path here
/// (`Vitals`/`PlayerVitals` aren't touched by `recalculate_stats`).
///
/// This is the one to call after anything that can move both the combat stats
/// and the vitals caps — transform/mount speed overrides, `//set` stat edits.
pub(crate) fn recalculate_player_stats_and_vitals(world: &mut World, object_id: i32) {
    recalculate_player_stats(world, object_id);
    crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
}

/// A player's [`Vitals`] and `PlayerVitals`, both copied out.
///
/// `None` unless **both** are present, which is what every caller wants: they
/// are feeding a `StatusUpdate` that carries HP, MP and CP together, and half a
/// gauge set is not a packet worth sending.
///
/// Copied rather than borrowed because every caller then needs `&mut World` to
/// broadcast.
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
/// The additive modifier standing on `stat`, defaulting to the additive
/// identity. Nothing with no [`StatModifiers`] has been buffed, so "absent"
/// and "zero" are the same answer.
pub(crate) fn stat_add(world: &World, object_id: i32, stat: Stat) -> f64 {
    world.comp_or(object_id, 0.0, |m: &StatModifiers| m.add_of(stat))
}

/// The multiplicative modifier standing on `stat`, defaulting to the
/// multiplicative identity — the [`stat_add`] counterpart, and the reason the
/// two cannot share one function: 0.0 and 1.0 are not interchangeable defaults.
pub(crate) fn stat_mul(world: &World, object_id: i32, stat: Stat) -> f64 {
    world.comp_or(object_id, 1.0, |m: &StatModifiers| m.mul_of(stat))
}

/// Java `getStat().getValue(stat)`, with no base: the finished value of a
/// finalized stat, read where the port caches it, and otherwise
/// `Stat.defaultValue`'s base-less `mul × add`. `None` for a finalized stat
/// the creature doesn't carry.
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

/// Java `getValue(stat, base)` for a stat no finalizer reshapes —
/// [`data::model::stat_finalize::finalize`] over the creature's modifiers,
/// `base` itself when it carries none.
pub(crate) fn stat_value(world: &World, object_id: i32, stat: Stat, base: f64) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&object_id)
        .map_or(base, |m| {
            data::model::stat_finalize::finalize(m, stat, base)
        })
}
