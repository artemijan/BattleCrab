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
/// Must run after the inventory is loaded: the pet is rebuilt from its collar.
pub(crate) fn restore_pet_on_login(world: &mut World, owner_oid: i32) {
    if !world.cfg.character.restore_pet_on_reconnect {
        return;
    }
    let collar = world
        .objects
        .get_component::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.values().find(|r| r.restore).map(|r| r.collar_object_id));
    let Some(collar) = collar else { return };
    if let Some(row) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.get_mut(&collar))
    {
        row.restore = false;
    }
    let have_collar = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&owner_oid)
        .is_some_and(|inv| inv.items().iter().any(|i| i.object_id == collar));
    if !have_collar {
        return;
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&owner_oid)
    {
        p.pending_pet_collar = Some(collar);
    }
    summon_pet(world, owner_oid);
}

/// With no servitor out the stale rows are removed, or a dismissed servitor
/// would come back.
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

fn summon_row(world: &World, servitor_oid: i32) -> Option<data::model::rows::SummonRow> {
    let link = world
        .objects
        .get_component::<ServitorOf>(&servitor_oid)
        .copied()?;
    if link.reference_skill == 0 {
        return None;
    }
    // 0 stands for no lifetime.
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

/// Re-casts the summoning skill at the player's current level, then stamps the
/// saved vitals and lifetime on the result.
pub(crate) fn restore_servitor_on_login(world: &mut World, owner_oid: i32) {
    if !world.cfg.character.restore_servitor_on_reconnect {
        return;
    }
    // The rows are consumed either way, so an unlearned skill is not retried at
    // every login.
    let Some(rows) = world
        .objects
        .get_component_mut::<data::model::components::summons::PlayerSummons>(&owner_oid)
        .map(|s| std::mem::take(&mut s.0))
    else {
        return;
    };
    for row in rows {
        // A skill no longer known ends the loop, abandoning the rows after it.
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
    if let Some(s) = world.objects.get_component_mut::<ServitorOf>(&servitor_oid)
        && s.life_time_secs > 0
    {
        s.expires_at_tick = world.tick + row.remaining_secs.to_u64() * TICKS_PER_SECOND;
    }
    send_pet_info(world, owner_oid, servitor_oid, PetInfoKind::Summoned);
    broadcast_summon_info(world, servitor_oid, true);
}

enum EffectsKey {
    Pet(i32),
    Servitor(i32, i32),
}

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

/// `store` false remembers nothing.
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
