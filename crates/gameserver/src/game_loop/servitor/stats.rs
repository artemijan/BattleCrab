//! Pet stats: per-level template substitution and stat recalculation.

use super::npc_template_id;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::Vitals;
use data::model::components::summons::PetOf;
/// A pet's NPC template with its **per-level pet stats substituted in**.
///
/// Java does this at the finalizer level: `MaxHpFinalizer`, `PDefenseFinalizer`,
/// `MDefenseFinalizer`, `MaxMpFinalizer` and
/// `IStatFunction.calcWeaponBaseValue` each check `isPet()` and read
/// `getPetLevelData()` **instead of** the template base, then run the *same*
/// bonus math. Substituting the bases up front reproduces that exactly while
/// reusing the whole existing NPC stat pipeline (STR/INT/CON/MEN bonuses,
/// levelMod, the m.atk 2.2072 power, passive skills, buffs).
///
/// The **level is substituted too** — a pet's `levelMod` follows its own level,
/// not the NPC template's, which is most of why a levelled pet gets stronger.
fn pet_template_at_level(
    t: &data::npc_data::NpcTemplate,
    row: &data::pet_data::PetLevel,
    level: i32,
) -> data::npc_data::NpcTemplate {
    let mut t = t.clone();
    t.level = level;
    // A row that does not carry a given stat keeps the NPC template's value
    // rather than substituting a zero. Java reads the pet row unconditionally
    // and every shipped species populates all of these, so this never fires on
    // real data — but a single missing `org_hp` would otherwise give the pet
    // **0 max HP**, and it is not worth losing a pet to a datapack typo.
    let or_template = |v: f64, fallback: f64| if v > 0.0 { v } else { fallback };
    t.base_p_atk = or_template(row.p_atk, t.base_p_atk);
    t.base_m_atk = or_template(row.m_atk, t.base_m_atk);
    t.base_p_def = or_template(row.p_def, t.base_p_def);
    t.base_m_def = or_template(row.m_def, t.base_m_def);
    t.base_hp_max = or_template(row.max_hp, t.base_hp_max);
    t.base_mp_max = or_template(row.max_mp, t.base_mp_max);
    t
}

/// `IStatFunction.calcWeaponBaseValue`'s pet branch: `baseVal + (weapon !=
/// null ? weapon.getTemplate().getStats(stat, baseVal) : 0)`, where `baseVal`
/// is the pet level's P./M.Atk or the template base — the pet's weapon is
/// added to its bases for P./M.Atk, both attack speeds, critical rate,
/// attack range and random damage (`PAttack`, `MAttack`, `PAttackSpeed`,
/// `MAttackSpeed`, `PCriticalRate`, `PRange`, `RandomDamage` finalizers).
///
/// J, fixed: `getStats(stat, baseVal)` answers `baseVal` for a stat the
/// weapon does not carry, so Java adds the base a second time (every pet
/// weapon on this dist lacks `mAtkSpd`, which doubles the pet's casting speed
/// while it wears one). The port adds nothing for a missing stat.
fn add_pet_weapon_bases(world: &World, pet_oid: i32, t: &mut data::npc_data::NpcTemplate) {
    use data::model::stats::Stat;
    let weapon = crate::game_loop::combat::attack::active_weapon_id(world, pet_oid);
    let Some(stats) = (weapon != 0)
        .then(|| world.data.item_data.item_stats(weapon))
        .flatten()
    else {
        return;
    };
    let stat = |s: Stat| {
        stats
            .bonuses
            .iter()
            .find(|(b, _)| *b == s)
            .map_or(0.0, |(_, v)| *v)
    };
    t.base_p_atk += stat(Stat::PhysicalAttack);
    t.base_m_atk += stat(Stat::MagicalAttack);
    t.base_p_atk_spd += stat(Stat::PhysicalAttackSpeed);
    t.base_m_atk_spd += stat(Stat::MagicAttackSpeed).to_i32();
    t.base_crit_rate += stat(Stat::CriticalRate);
    t.base_atk_range += stats.atk_range.unwrap_or(0);
    t.base_rnd_dam += stats.random_damage.unwrap_or(0);
}

/// The summon pass of `CreatureStat.recalculateStats`: while the owner holds
/// an `ABILITY_CHANGE` buff (Servitor Share), every effect of it pumps onto
/// the summon — its stat modifiers as they stand, and each `ServitorShare`
/// as `mergeAdd(stat, owner.getValue(stat) × fraction)`. Folded as one
/// synthetic pump; `None` when the owner holds no such buff.
///
/// F27: Ultimate Servitor Share (11288) is shared with the summons as well,
/// and Java pumps the summon's own copy on top of the owner's, sharing every
/// stat twice. The summon's copy carries no stat modifier here, so the share
/// lands once.
pub(crate) fn ability_change_pump(
    world: &World,
    summon_oid: i32,
) -> Option<data::model::skill::active_buff::ActiveBuff> {
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    let owner = super::owner_of(world, summon_oid)?;
    let buffs = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&owner)?;
    let mut effects = Vec::new();
    let mut first = None;
    for buff in buffs
        .0
        .iter()
        .filter(|b| b.abnormal_type == "ABILITY_CHANGE")
    {
        first.get_or_insert((buff.skill_id, buff.skill_level));
        effects.extend(buff.effects.iter().copied());
        let Some(skill) = world.data.skill_data.get(buff.skill_id, buff.skill_level) else {
            continue;
        };
        for effect in &skill.effects {
            let SkillEffect::ServitorShare { shares } = effect else {
                continue;
            };
            for &(stat, fraction) in shares {
                let owner_value =
                    crate::game_loop::helpers::get_value(world, owner, stat).unwrap_or(0.0);
                effects.push(StatModifierEffect {
                    stat,
                    mode: data::model::stats::StatModifierType::Diff,
                    amount: owner_value * fraction,
                    armor_condition: 0,
                    weapon_condition: 0,
                    qualifier: None,
                    two_handed: false,
                    hp_percent: 0,
                });
            }
        }
    }
    let (skill_id, skill_level) = first?;
    Some(data::model::skill::active_buff::ActiveBuff::passive_pump(
        skill_id,
        skill_level,
        effects,
    ))
}

/// `PlayerStat.onRecalculateStats`: an owner holding an `ABILITY_CHANGE`
/// buff recomputes its servitors (not its pet) along with itself. Also
/// `ServitorShare.onExit`, which recomputes them once the buff is gone.
pub(crate) fn recompute_servitors(world: &mut World, owner_oid: i32) {
    for servitor in super::servitors_of(world, owner_oid) {
        crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, servitor);
        crate::game_loop::skills::effects::refresh_summon_info(world, servitor);
    }
}

/// Recompute a live pet's stats for its current level, preserving the HP/MP
/// *fraction* across a max-HP change (a level-up's refill is the caller's).
///
/// The hunger penalties are folded in here: Java halves the attack speeds in
/// `PetStat.getPAtkSpd`/`getMAtkSpd` while `isHungry()`, and the run and walk
/// speeds in `Pet.getRunSpeed`/`getWalkSpeed` while `isUncontrollable()`.
pub(crate) fn recalculate_pet_stats(world: &mut World, pet_oid: i32) {
    let Some(level) = world.comp_opt::<PetOf>(pet_oid).map(|p| p.level) else {
        return;
    };
    let Some(npc_id) = npc_template_id(world, pet_oid) else {
        return;
    };
    let Some(row) = world
        .data
        .pet_data
        .get(npc_id)
        .and_then(|t| t.levels.get(&level).cloned())
    else {
        return;
    };
    let Some(template) = world.data.npc_data.get(npc_id).cloned() else {
        return;
    };
    let mut petted = pet_template_at_level(&template, &row, level);
    add_pet_weapon_bases(world, pet_oid, &mut petted);

    let buffs = summon_buffs(world, pet_oid);
    let (mut combat, mut speeds, max_hp, max_mana) =
        // A pet is a `Summon`, not an `Attackable`, so it can never be a
        // champion — neutral mods.
        data::model::npc_stats::npc_finalized_stats(
            &world.data,
            &petted,
            &buffs,
            data::model::npc_stats::NpcStatMods {
                playable: true,
                def_floor_base: Some((template.base_p_def, template.base_m_def)),
                gm_speed: world
                    .objects
                    .get_component::<data::model::components::stats::GmSpeedFixed>(&pet_oid)
                    .map(|g| g.0),
                swamp: world
                    .objects
                    .get_component::<data::model::components::stats::Speeds>(&pet_oid)
                    .map_or(1.0, |s| s.swamp_multiplier),
                ..Default::default()
            },
        );

    // A pet's worn armour adds to its defences. Java runs pets through the same
    // finalizers as everyone else, which sum the paperdoll; the port's NPC
    // pipeline has no inventory step, so the sum is done here against the
    // **pet's own** paperdoll (`PetInventory`, held on the owner).
    //
    // Only the defensive stats are folded here; the weapon's attack stats are
    // its bases (`add_pet_weapon_bases`).
    let owner = super::owner_of(world, pet_oid);
    if let Some(owner) = owner
        && let Some(pi) = world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner)
    {
        for item in pi.0.equipped_items() {
            let Some(stats) = world.data.item_data.item_stats(item.item_id) else {
                continue;
            };
            for &(stat, val) in &stats.bonuses {
                match stat {
                    data::model::stats::Stat::PhysicalDefence => combat.p_def += val,
                    data::model::stats::Stat::MagicalDefence => combat.m_def += val,
                    _ => {}
                }
            }
        }
    }

    if super::is_hungry(world, pet_oid) {
        combat.p_atk_spd /= 2;
        combat.m_atk_spd /= 2;
    }

    if let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid) {
        // Keep the bar where it was proportionally.
        let hp_frac = if v.max_hp > 0 {
            v.cur_hp / f64::from(v.max_hp)
        } else {
            1.0
        };
        let mp_frac = if v.max_mp > 0 {
            v.cur_mp / f64::from(v.max_mp)
        } else {
            1.0
        };
        v.max_hp = max_hp.round().to_i32();
        v.max_mp = max_mana.round().to_i32();
        v.cur_hp = (f64::from(v.max_hp) * hp_frac).min(f64::from(v.max_hp));
        v.cur_mp = (f64::from(v.max_mp) * mp_frac).min(f64::from(v.max_mp));
    }
    world.objects.add_components(&pet_oid, combat);
    // The `MaxRunSpeedSummon` cap is the shared NPC finalizer's, for every
    // playable (`npc_finalized_stats`). `super.getRunSpeed() * (isUncontrollable() ? 0.5d : 1.0d)`, after the cap.
    if super::is_uncontrollable(world, pet_oid) {
        speeds.run_spd *= 0.5;
        speeds.walk_spd *= 0.5;
    }
    // The movement state is not a stat: it outlives the recompute.
    if let Some(old) = world
        .objects
        .get_component::<data::model::components::stats::Speeds>(&pet_oid)
    {
        speeds.running = old.running;
        speeds.swimming = old.swimming;
        speeds.swamp_multiplier = old.swamp_multiplier;
    }
    world.objects.add_components(&pet_oid, speeds);
}

/// A summon's own buffs and what it takes of its owner's Servitor Share: a pet
/// is a `Summon` too.
pub(super) fn summon_buffs(
    world: &World,
    summon_oid: i32,
) -> data::model::components::skills::Buffs {
    let mut buffs: data::model::components::skills::Buffs = world.comp_or_default(summon_oid);
    buffs.0.extend(ability_change_pump(world, summon_oid));
    buffs
}
