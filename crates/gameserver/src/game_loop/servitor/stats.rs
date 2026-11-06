//! Pet stats: per-level template substitution and stat recalculation.

use super::npc_template_id;
use crate::model::components::stats::Vitals;
use crate::world::World;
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
    t: &crate::data::npc_data::NpcTemplate,
    row: &crate::data::pet_data::PetLevel,
    level: i32,
) -> crate::data::npc_data::NpcTemplate {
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

/// The summon pass of `CreatureStat.recalculateStats`: while the owner holds
/// an `ABILITY_CHANGE` buff (Servitor Share), every effect of it pumps onto
/// the summon — its stat modifiers as they stand, and each `ServitorShare`
/// as `mergeAdd(stat, owner.getValue(stat) × fraction)`. Folded as one
/// synthetic pump; `None` when the owner holds no such buff.
pub(crate) fn ability_change_pump(
    world: &World,
    summon_oid: i32,
) -> Option<crate::model::skill::active_buff::ActiveBuff> {
    use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
    let owner = super::owner_of(world, summon_oid)
        .or_else(|| crate::game_loop::skills::guardian::guardian_owner(world, summon_oid))?;
    let buffs = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&owner)?;
    let mut effects = Vec::new();
    let mut first = None;
    for buff in buffs
        .0
        .iter()
        .filter(|b| b.abnormal_type == "ABILITY_CHANGE")
    {
        first.get_or_insert((buff.skill_id, buff.skill_level));
        effects.extend(buff.effects.iter().cloned());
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
                    mode: crate::model::stats::StatModifierType::Diff,
                    amount: owner_value * fraction,
                    armor_condition: 0,
                    weapon_condition: 0,
                    qualifier: None,
                    two_handed: false,
                    hp_percent: 0,
                    gate: None,
                });
            }
        }
    }
    let (skill_id, skill_level) = first?;
    Some(crate::model::skill::active_buff::ActiveBuff::passive_pump(
        skill_id,
        skill_level,
        effects,
    ))
}

/// `ServitorShareSkills.SERVITOR_SHARE_PASSIVE_SKILLS` — the jewel passives
/// Powerful Servitor Share (45054) hands to the servitors.
const SHARE_PASSIVE_SKILLS: [i32; 12] = [
    50189, 50468, 50190, 50353, 50446, 50444, 50555, 50445, 50449, 50448, 50447, 50450,
];

/// The stat pumps of the passives a servitor took from its owner, one per
/// skill, like the passive it is on Java's summon.
pub(crate) fn shared_passive_pumps(
    world: &World,
    summon_oid: i32,
) -> Vec<crate::model::skill::active_buff::ActiveBuff> {
    world
        .objects
        .get_component::<crate::model::components::summons::SharedPassives>(&summon_oid)
        .map(|s| s.0.clone())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, level)| {
            let skill = world.data.skill_data.get(id, level)?;
            Some(crate::model::skill::active_buff::ActiveBuff::passive_pump(
                id,
                level,
                skill.stat_modifier_effects(),
            ))
        })
        .collect()
}

fn defence_traits_of(
    world: &World,
    id: i32,
    level: i32,
) -> Vec<(crate::model::skill::traits::TraitType, f64)> {
    world
        .data
        .skill_data
        .get(id, level)
        .map(|s| {
            s.effects
                .iter()
                .filter_map(|e| match e {
                    crate::model::skill::effects::SkillEffect::DefenceTrait { traits } => {
                        Some(traits.clone())
                    }
                    _ => None,
                })
                .flatten()
                .collect()
        })
        .unwrap_or_default()
}

/// `ServitorShareSkills.onStart` — an in-game player's servitors take each
/// listed passive the player has running (`summon.addSkill`), then
/// `broadcastInfo`.
///
/// Only the passive's stat modifiers and defence traits reach the servitor.
pub(crate) fn share_passives(world: &mut World, owner_oid: i32) {
    if crate::game_loop::helpers::client_for_player(world, owner_oid).is_none() {
        return;
    }
    let servitors = super::all_servitors(world, owner_oid);
    if servitors.is_empty() {
        return;
    }
    let running = crate::game_loop::skills::effects::started_skills(world, owner_oid);
    for id in SHARE_PASSIVE_SKILLS {
        let Some(level) = running
            .iter()
            .find(|s| {
                s.id == id && s.operate_type == crate::model::skill::target::OperateType::Passive
            })
            .map(|s| s.level)
        else {
            continue;
        };
        for &servitor in &servitors {
            add_shared_passive(world, servitor, id, level);
            crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, servitor);
            crate::game_loop::skills::effects::refresh_summon_info(world, servitor);
        }
    }
}

/// `summon.addSkill(passive)` for one of the owner's passives: into the
/// summon's [`SharedPassives`](crate::model::components::summons::SharedPassives)
/// (replacing a copy of the same id) with its defence traits merged. The
/// caller recomputes the stats.
pub(crate) fn add_shared_passive(world: &mut World, summon_oid: i32, id: i32, level: i32) {
    use crate::model::components::summons::SharedPassives;
    if !world.objects.has_component::<SharedPassives>(&summon_oid) {
        world
            .objects
            .add_components(&summon_oid, SharedPassives::default());
    }
    let Some(shared) = world
        .objects
        .get_component_mut::<SharedPassives>(&summon_oid)
    else {
        return;
    };
    let old = shared
        .0
        .iter()
        .position(|&(i, _)| i == id)
        .map(|at| shared.0.remove(at));
    shared.0.push((id, level));
    if let Some((_, old_level)) = old {
        let traits = defence_traits_of(world, id, old_level);
        crate::game_loop::skills::effects::remove_defence_traits(world, summon_oid, &traits);
    }
    let traits = defence_traits_of(world, id, level);
    crate::game_loop::skills::effects::merge_defence_traits(world, summon_oid, &traits);
}

/// `ServitorShareSkills.onExit` — each servitor gives back every listed
/// passive it holds (`removeSkill`), then `broadcastInfo`.
pub(crate) fn unshare_passives(world: &mut World, owner_oid: i32) {
    use crate::model::components::summons::SharedPassives;
    for servitor in super::all_servitors(world, owner_oid) {
        for id in SHARE_PASSIVE_SKILLS {
            let Some((_, level)) = world
                .objects
                .get_component_mut::<SharedPassives>(&servitor)
                .and_then(|s| {
                    let at = s.0.iter().position(|&(i, _)| i == id)?;
                    Some(s.0.remove(at))
                })
            else {
                continue;
            };
            let traits = defence_traits_of(world, id, level);
            crate::game_loop::skills::effects::remove_defence_traits(world, servitor, &traits);
            crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, servitor);
            crate::game_loop::skills::effects::refresh_summon_info(world, servitor);
        }
    }
}

/// `PlayerStat.onRecalculateStats`: an owner holding an `ABILITY_CHANGE`
/// buff recomputes its servitors (not its pet) along with itself. Also
/// `ServitorShare.onExit`, which recomputes them once the buff is gone.
pub(crate) fn recompute_servitors(world: &mut World, owner_oid: i32) {
    for servitor in super::all_servitors(world, owner_oid) {
        crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, servitor);
        crate::game_loop::skills::effects::refresh_summon_info(world, servitor);
    }
    // `CreatureStat`'s pump covers a `Guardian` the same way.
    for guardian in crate::game_loop::skills::guardian::guardians_of(world, owner_oid) {
        crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, guardian);
    }
}

/// Recompute a live pet's stats for its current level, preserving the HP/MP
/// *fraction* across a max-HP change so levelling neither heals nor wounds it.
pub(crate) fn recalculate_pet_stats(world: &mut World, pet_oid: i32) {
    let Some(level) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.level)
    else {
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
    let petted = pet_template_at_level(&template, &row, level);

    let mut buffs = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&pet_oid)
        .cloned()
        .unwrap_or_default();
    // A pet is a `Summon` too, so it takes the owner's Servitor Share on its
    // own recomputes (only servitors follow the owner's).
    buffs.0.extend(ability_change_pump(world, pet_oid));
    buffs
        .0
        .extend(super::essence::learned_passive_pumps(world, pet_oid));
    let (mut combat, mut speeds, max_hp, max_mp) =
        // A pet is a `Summon`, not an `Attackable`, so it can never be a
        // champion — neutral mods.
        crate::model::npc_stats::npc_finalized_stats(
            &world.data,
            &petted,
            &buffs,
            crate::model::npc_stats::NpcStatMods {
                playable: true,
                ..Default::default()
            },
        );

    // A pet's worn armour adds to its defences. Java runs pets through the same
    // finalizers as everyone else, which sum the paperdoll; the port's NPC
    // pipeline has no inventory step, so the sum is done here against the
    // **pet's own** paperdoll (`PetInventory`, held on the owner).
    //
    // Only the defensive stats are folded: the 96 pet-armour items on this dist
    // are armour, and a pet has no weapon slot to speak of.
    let owner = super::owner_of(world, pet_oid);
    if let Some(owner) = owner
        && let Some(pi) = world
            .objects
            .get_component::<crate::model::inventory::PetInventory>(&owner)
    {
        for item in pi.0.equipped_items() {
            let Some(stats) = world.data.item_data.item_stats(item.item_id) else {
                continue;
            };
            for &(stat, val) in &stats.bonuses {
                match stat {
                    crate::model::stats::Stat::PhysicalDefence => combat.p_def += val,
                    crate::model::stats::Stat::MagicalDefence => combat.m_def += val,
                    _ => {}
                }
            }
        }
    }

    if let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid) {
        // Keep the bar where it was proportionally — Java's stat recompute does
        // not refill a pet on level-up.
        let hp_frac = if v.max_hp > 0 {
            v.cur_hp / v.max_hp as f64
        } else {
            1.0
        };
        let mp_frac = if v.max_mp > 0 {
            v.cur_mp / v.max_mp as f64
        } else {
            1.0
        };
        v.max_hp = max_hp.round() as i32;
        v.max_mp = max_mp.round() as i32;
        v.cur_hp = (v.max_hp as f64 * hp_frac).min(v.max_hp as f64);
        v.cur_mp = (v.max_mp as f64 * mp_frac).min(v.max_mp as f64);
    }
    world.objects.add_components(&pet_oid, combat);
    // `SummonStat.getRunSpeed`/`getWalkSpeed`: a summon clamps to
    // `MaxRunSpeedSummon` (350) plus `SPEED_LIMIT`, not the player's
    // `MaxRunSpeed` (300) — Java's
    // comment at the site is *"In retail maximum run speed is 350 for summons
    // and 300 for players"*. The shared NPC finalizer applies no cap at all,
    // because a plain NPC has none.
    let summon_cap = world.data.combat_caps.max_run_speed_summon
        + crate::game_loop::helpers::stat_value(
            world,
            pet_oid,
            crate::model::stats::Stat::SpeedLimit,
            0.0,
        );
    speeds.run_spd = speeds.run_spd.min(summon_cap);
    speeds.walk_spd = speeds.walk_spd.min(summon_cap);
    world.objects.add_components(&pet_oid, speeds);
}
