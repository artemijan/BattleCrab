//! Reconnect resummon: restoring the pet or servitor that was out when the
//! owner logged off.

use super::PetInfoKind;
use super::broadcast_summon_info;
use super::send_pet_info;
use super::servitors_of;
use super::summon_pet;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::Vitals;
use data::model::components::summons::ServitorOf;
/// Java `CharSummonTable.restorePet` — bring back the pet that was out when the
/// owner logged off.
///
/// `RestorePetOnReconnect` is **True** on this dist, so this is the normal
/// path, not an opt-in. The saved row's `restore` flag is what marks a pet as
/// "was out"; a pet deliberately unsummoned before logout has it cleared, and
/// stays in its collar.
///
/// Called at enter-world, after the inventory exists — the collar has to be
/// found before the pet can be rebuilt from it.
pub(crate) fn restore_pet_on_login(world: &mut World, owner_oid: i32) {
    if !world.cfg.character.restore_pet_on_reconnect {
        return;
    }
    let collar = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.values().find(|r| r.restore).map(|r| r.collar_object_id));
    let Some(collar) = collar else { return };
    // The row's restore mark is spent by this attempt (`Summon.onSpawn` →
    // `setRestoreSummon(false)`; a collar gone since is not retried either).
    if let Some(row) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.get_mut(&collar))
    {
        row.restore = false;
    }
    // The collar must still be there: it can have been traded or destroyed
    // between sessions, and `summon_pet` re-checks anyway — but setting the
    // holder for a collar that is gone would leave it dangling.
    let have_collar = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&owner_oid)
        .is_some_and(|inv| inv.items().iter().any(|i| i.object_id == collar));
    if !have_collar {
        return;
    }
    // Reuse the normal summon path rather than a parallel one, so a restored
    // pet is identical to a freshly summoned one — same stats, same feed clock,
    // same packets. It reads its state from the saved row exactly as it does
    // after a mid-session re-summon.
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&owner_oid)
    {
        p.pending_pet_collar = Some(collar);
    }
    summon_pet(world, owner_oid);
}

/// Capture the owner's live servitors into `PlayerSummons` (Java's
/// `character_summons` write, one row per `Servitor.storeMe`). The pet
/// counterpart is `sync_pet_row`; this runs in the same place, before the
/// summons leave the world. A dead servitor stores nothing (`storeMe`'s
/// `removeServitor`), and with none out any stale rows go, or a servitor
/// dismissed before logout would come back anyway.
pub(crate) fn sync_summon_row(world: &mut World, owner_oid: i32) {
    if !world.cfg.character.restore_servitor_on_reconnect {
        return;
    }
    let rows: Vec<data::model::rows::SummonRow> = servitors_of(world, owner_oid)
        .into_iter()
        .filter(|&oid| !crate::game_loop::helpers::is_dead(world, oid))
        .filter_map(|oid| summon_row(world, oid))
        .collect();
    if world
        .objects
        .get_component::<data::model::components::summons::PlayerSummons>(&owner_oid)
        .is_none()
    {
        world.objects.add_components(
            &owner_oid,
            data::model::components::summons::PlayerSummons::default(),
        );
    }
    if let Some(s) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerSummons>(&owner_oid)
    {
        s.0 = rows;
    }
}

/// One servitor's `character_summons` row.
fn summon_row(world: &World, servitor_oid: i32) -> Option<data::model::rows::SummonRow> {
    let link = world
        .objects
        .get_component::<ServitorOf>(&servitor_oid)
        .copied()?;
    // `_referenceSkill == 0` stores nothing.
    if link.reference_skill == 0 {
        return None;
    }
    // A servitor summoned with no lifetime (`lifeTime <= 0` → `u64::MAX`) has
    // nothing to count down; store 0 and let the re-cast decide again.
    let remaining_secs = if link.expires_at_tick == u64::MAX {
        0
    } else {
        (link.expires_at_tick.saturating_sub(world.tick) / TICKS_PER_SECOND).to_i32()
    };
    let (cur_hp, cur_mana) = world
        .objects
        .get_component::<Vitals>(&servitor_oid)
        .map_or((0, 0), |v| (v.cur_hp.to_i32(), v.cur_mp.to_i32()));
    Some(data::model::rows::SummonRow {
        summon_skill_id: link.reference_skill,
        cur_hp,
        cur_mp: cur_mana,
        remaining_secs,
    })
}

/// Java `CharSummonTable.restoreServitor` — bring back the servitor that was
/// out when the owner logged off.
///
/// Java restores by **re-casting the summoning skill**
/// (`skill.applyEffects(player, player)`) and then stamping the saved vitals
/// and remaining lifetime onto the result. Doing the same here means a restored
/// servitor is built by the ordinary summon path, so it can never drift from a
/// freshly summoned one — and it comes back at the player's *current* level of
/// the skill, so levelling up between sessions is not punished.
pub(crate) fn restore_servitor_on_login(world: &mut World, owner_oid: i32) {
    if !world.cfg.character.restore_servitor_on_reconnect {
        return;
    }
    // The rows are consumed either way (Java `removeServitor` before each
    // recast): a skill the player no longer knows must not be retried every
    // login.
    let Some(rows) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerSummons>(&owner_oid)
        .map(|s| std::mem::take(&mut s.0))
    else {
        return;
    };
    for row in rows {
        // `getSkill(skillId, getSkillLevel(skillId))` is null for a skill
        // unlearned across a subclass change, and Java's loop `return`s there,
        // abandoning the rows after it.
        let Some(skill) = world
            .objects
            .get_component::<data::model::components::skills::SkillBook>(&owner_oid)
            .and_then(|b| b.0.get(&row.summon_skill_id).copied())
            .and_then(|level| skill_by_id(world, row.summon_skill_id, level))
        else {
            return;
        };
        crate::game_loop::skills::effects::apply_skill_effects(world, owner_oid, owner_oid, &skill);
        restore_servitor_state(world, owner_oid, &row);
    }
}

/// Stamp a saved row back over the servitor its recast produced — the first
/// whose reference skill matches, as Java's loop finds it.
fn restore_servitor_state(world: &mut World, owner_oid: i32, row: &data::model::rows::SummonRow) {
    let Some(servitor_oid) = servitors_of(world, owner_oid).into_iter().find(|oid| {
        world
            .objects
            .get_component::<ServitorOf>(oid)
            .is_some_and(|l| l.reference_skill == row.summon_skill_id)
    }) else {
        return;
    };
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&servitor_oid) {
        v.cur_hp = f64::from(row.cur_hp).clamp(1.0, f64::from(v.max_hp));
        v.cur_mp = f64::from(row.cur_mp).clamp(0.0, f64::from(v.max_mp));
    }
    // `setLifeTimeRemaining(time)`, unconditionally: a servitor saved in its
    // last seconds comes back with those seconds, not a fresh lifetime. One
    // summoned without a lifetime keeps none (`hasLifetime` is false in Java
    // whatever the counter says).
    if let Some(s) = world.objects.get_component_mut::<ServitorOf>(&servitor_oid)
        && s.life_time_secs > 0
    {
        s.expires_at_tick = world.tick + row.remaining_secs.to_u64() * TICKS_PER_SECOND;
    }
    send_pet_info(world, owner_oid, servitor_oid, PetInfoKind::Summoned);
    broadcast_summon_info(world, servitor_oid, true);
}

/// Where a summon's stored buffs live in [`StoredSummonEffects`]: a pet's by
/// its collar, a servitor's by its owner's class index and reference skill.
///
/// [`StoredSummonEffects`]: data::model::components::summons::StoredSummonEffects
enum EffectsKey {
    Pet(i32),
    Servitor(i32, i32),
}

/// The key for `summon_oid`, or `None` where Java stores and restores nothing:
/// `SummonStoreSkillCooltime` off, or — for a servitor only — its owner in an
/// Olympiad match (`Servitor.storeEffect` / `restoreEffects`).
fn effects_key(world: &World, summon_oid: i32) -> Option<(i32, EffectsKey)> {
    if !world.cfg.character.summon_store_skill_cooltime {
        return None;
    }
    let link = world.objects.get_component::<ServitorOf>(&summon_oid)?;
    let owner = link.owner_object_id;
    if let Some(pet) = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&summon_oid)
    {
        return Some((owner, EffectsKey::Pet(pet.collar_object_id)));
    }
    if crate::game_loop::olympiad::matches::in_match(world, owner) {
        return None;
    }
    let class_index = world
        .objects
        .get_component::<data::model::Player>(&owner)?
        .class_index;
    Some((
        owner,
        EffectsKey::Servitor(class_index, link.reference_skill),
    ))
}

/// Java `Servitor.storeEffect` / `Pet.storeEffect`: overwrite what the summon
/// is remembered to carry — with its current buffs when `store`, with nothing
/// otherwise (a death without Noblesse, `storeEffect(false)`).
pub(crate) fn store_effects(world: &mut World, summon_oid: i32, store: bool) {
    let Some((owner, key)) = effects_key(world, summon_oid) else {
        return;
    };
    let buffs = if store {
        buffs_to_store(world, summon_oid)
    } else {
        Vec::new()
    };
    if !world
        .objects
        .has_component::<data::model::components::summons::StoredSummonEffects>(&owner)
    {
        world.objects.add_components(
            &owner,
            data::model::components::summons::StoredSummonEffects::default(),
        );
    }
    let Some(stored) = world
        .objects
        .get_component_mut::<data::model::components::summons::StoredSummonEffects>(&owner)
    else {
        return;
    };
    match key {
        EffectsKey::Pet(collar) => {
            stored.0.pets.insert(collar, buffs);
        }
        EffectsKey::Servitor(class_index, skill) => {
            stored.0.servitors.insert((class_index, skill), buffs);
        }
    }
}

/// Java `Summon.onSpawn` → `restoreEffects()`: what the summon was last put
/// away with lands on it again, self-cast with the time it had left. The
/// entry is kept (Java's table keeps it until the next store overwrites it).
pub(crate) fn restore_effects(world: &mut World, summon_oid: i32) {
    let Some((owner, key)) = effects_key(world, summon_oid) else {
        return;
    };
    let Some(stored) = world
        .objects
        .get_component::<data::model::components::summons::StoredSummonEffects>(&owner)
    else {
        return;
    };
    let rows = match key {
        EffectsKey::Pet(collar) => stored.0.pets.get(&collar),
        EffectsKey::Servitor(class_index, skill) => stored.0.servitors.get(&(class_index, skill)),
    };
    let Some(rows) = rows.filter(|r| !r.is_empty()).cloned() else {
        return;
    };
    crate::game_loop::skills::effects::restore_persisted_buffs(world, summon_oid, &rows);
}

/// The buffs `storeEffect` keeps, in its order of refusals:
/// `isDeleteAbnormalOnLeave() || !isSharedWithSummon()`, the heal herbs
/// (`LIFE_FORCE_OTHERS`), a toggle that is not a necessary one, a dance
/// without `AltStoreDances`, and a second row for the same skill. Only the
/// effect list's actives are walked — never a passive.
fn buffs_to_store(world: &World, summon_oid: i32) -> Vec<data::model::rows::SkillBuffRow> {
    let now = world.tick;
    let mut seen = rustc_hash::FxHashSet::default();
    world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&summon_oid)
        .map_or_default(|b| {
            b.0.iter()
                .filter(|buf| !buf.passive && buf.expires_at_tick > now)
                .filter(|buf| buf.abnormal_type != "LIFE_FORCE_OTHERS")
                .filter(|buf| {
                    buf.slot != data::model::skill::BuffSlot::Dance
                        || world.cfg.character.alt_store_dances
                })
                .filter(|buf| {
                    world
                        .data
                        .skill_data
                        .get(buf.skill_id, buf.skill_level)
                        .is_none_or(|s| {
                            !s.delete_abnormal_on_leave
                                && s.shared_with_summon
                                && (s.operate_type
                                    != data::model::skill::target::OperateType::Toggle
                                    || s.necessary_toggle)
                        })
                })
                .filter(|buf| seen.insert(buf.skill_id))
                .map(|buf| data::model::rows::SkillBuffRow {
                    skill_id: buf.skill_id,
                    skill_level: buf.skill_level,
                    remaining_time_secs: crate::game_loop::net::buff_secs_left(
                        buf.expires_at_tick,
                        now,
                    ),
                    suppressed_secs: 0,
                })
                .collect()
        })
}
