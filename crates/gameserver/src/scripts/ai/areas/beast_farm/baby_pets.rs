use crate::game_loop::combat::has_attack_stance;
use crate::game_loop::npc::cast::check_use_conditions;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::servitor::{summon_cast_intention, summon_follows};
use crate::game_loop::skills::abnormal::has_abnormal_type;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;
use data::model::components::summons::PetOf;

pub(crate) const BABY_PETS: &[i32] = &[12780, 12781, 12782];

const HEAL_TRICK: i32 = 4717;
const GREATER_HEAL_TRICK: i32 = 4718;

const HEAL_PERIOD_SECS: u64 = 5;

fn heal_level(pet_level: i32) -> i32 {
    let lvl = if pet_level < 70 {
        pet_level / 10
    } else {
        7 + ((pet_level - 70) / 5)
    };
    lvl.clamp(1, 12)
}

#[cfg(test)]
pub(crate) fn heal_level_for_test(pet_level: i32) -> i32 {
    heal_level(pet_level)
}

pub(crate) fn is_baby_pet(npc_id: i32) -> bool {
    BABY_PETS.contains(&npc_id)
}

pub(crate) fn on_summon_spawn(world: &mut World, pet_oid: i32) {
    let is_baby = crate::game_loop::npc::npc_id_of(world, pet_oid).is_some_and(is_baby_pet);
    if !is_baby {
        return;
    }
    schedule(world, pet_oid);
}

fn schedule(world: &mut World, pet_oid: i32) {
    world.scheduler.schedule(
        world.tick + HEAL_PERIOD_SECS * crate::game_loop::time::TICKS_PER_SECOND,
        ScheduledTask::BabyPetHealTick { pet_oid },
    );
}

pub(crate) fn handle_heal_tick(world: &mut World, pet_oid: i32) {
    let Some(link) = world.objects.get_component::<PetOf>(&pet_oid).copied() else {
        return;
    };
    let Some(owner_oid) = crate::game_loop::servitor::owner_of(world, pet_oid) else {
        return;
    };
    if crate::game_loop::servitor::pet_of(world, owner_oid) != Some(pet_oid) {
        return;
    }

    let level = heal_level(link.level);
    if world.roll(100) <= 25 {
        cast_heal(world, pet_oid, owner_oid, HEAL_TRICK, level, 80.0);
    }
    if world.roll(100) <= 75 {
        cast_heal(world, pet_oid, owner_oid, GREATER_HEAL_TRICK, level, 15.0);
    }

    schedule(world, pet_oid);
}

/// The HP gate is a percentage of the owner's maximum HP.
fn cast_heal(
    world: &mut World,
    pet_oid: i32,
    owner_oid: i32,
    skill_id: i32,
    level: i32,
    max_hp_percent: f64,
) {
    if crate::game_loop::helpers::is_dead(world, owner_oid) {
        return;
    }
    let Some(vitals) = world.objects.get_component::<Vitals>(&owner_oid) else {
        return;
    };
    if vitals.max_hp <= 0 {
        return;
    }
    let percent = (vitals.cur_hp / f64::from(vitals.max_hp)) * 100.0;
    if percent >= max_hp_percent {
        return;
    }
    if crate::game_loop::servitor::is_hungry(world, pet_oid) {
        return;
    }
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, level) else {
        return;
    };
    if !crate::game_loop::npc::cast::check_use_conditions(world, pet_oid, &skill) {
        return;
    }
    crate::game_loop::servitor::summon_cast_intention(world, pet_oid, owner_oid, &skill);
    crate::game_loop::helpers::send_sm_to_player(
        world,
        owner_oid,
        network::server_packets::sm_ids::YOUR_PET_USES_S1,
        &[skill.name_param()],
    );
}

const IMPROVED: [i32; 3] = [16034, 16035, 16036];
const PET_CONTROL: i32 = 5771;

pub struct ImprovedBabyPets;

impl QuestScript for ImprovedBabyPets {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "ImprovedBabyPets"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/BeastFarm"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn summon_spawn_npcs(&self) -> &[i32] {
        &IMPROVED
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_summon_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_repeating_timer("HEAL", 5000, ctx.npc, ctx.player);
        ctx.add_repeating_timer("BUFF", 10_000, ctx.npc, ctx.player);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (pet, owner) = (ctx.npc, ctx.player);
        if crate::game_loop::servitor::pet_of(ctx.world, owner) != Some(pet) {
            ctx.cancel_timer(event, pet, owner);
            return;
        }
        let level = ctx.world.objects.get_component::<PetOf>(&pet);
        let step = level.map_or(0, |p| p.level / 5 - 11);
        if crate::game_loop::servitor::is_hungry(ctx.world, pet)
            || ctx.is_oid_dead(owner)
            || ctx.is_oid_dead(pet)
        {
            return;
        }
        if event == "BUFF" {
            let step = step.clamp(0, 3);
            if !ctx.is_affected_by_skill(pet, PET_CONTROL) {
                let _ = (1..=2 * (1 + step)).any(|n| buff_owner(ctx, step, n));
            }
        } else if has_attack_stance(ctx.world, owner) {
            let (hp, mp) = (ctx.hp_fraction_of(owner), ctx.mp_fraction_of(owner));
            match ctx.npc_param_int(pet, "heal_type", 0) {
                0 | 1 if hp < 0.3 => heal_owner(ctx, step.clamp(0, 3), 2),
                1 if hp < 0.7 => heal_owner(ctx, step.clamp(0, 3), 1),
                0 if mp < 0.6 => heal_owner(ctx, step.clamp(0, 5), 1),
                _ => {}
            }
        }
    }
}

fn spell(ctx: &QuestCtx, name: &str) -> Option<(i32, i32)> {
    let template = ctx.world.data.npc_data.get(ctx.npc_id)?;
    template.ai_skill_params.get(name).copied()
}

fn buff_owner(ctx: &mut QuestCtx, step: i32, n: i32) -> bool {
    let merged = spell(ctx, &format!("step{step}_merged_buff0{n}"))
        .and_then(|(id, level)| skill_by_id(ctx.world, id, level));
    if merged.is_some_and(|m| has_abnormal_type(ctx.world, ctx.player, &m.abnormal_type)) {
        return false;
    }
    pet_casts(
        ctx,
        &format!("step{step}_buff0{n}"),
        &format!("step{step}_buff_target0{n}"),
    )
}

fn heal_owner(ctx: &mut QuestCtx, step: i32, n: i32) {
    pet_casts(
        ctx,
        &format!("step{step}_heal0{n}"),
        &format!("step{step}_heal_target0{n}"),
    );
}

/// A `target` of 1 casts on the pet itself.
fn pet_casts(ctx: &mut QuestCtx, name: &str, target: &str) -> bool {
    let (pet, owner) = (ctx.npc, ctx.player);
    let Some((id, level)) = spell(ctx, name) else {
        return false;
    };
    let Some(skill) = skill_by_id(ctx.world, id, level) else {
        return false;
    };
    if !check_use_conditions(ctx.world, pet, &skill) {
        return false;
    }
    if !summon_follows(ctx.world, pet) && !ctx.in_range_of_npc(owner, skill.cast_range, true) {
        return false;
    }
    if has_abnormal_type(ctx.world, owner, &skill.abnormal_type) {
        return false;
    }
    let target = match ctx.npc_param_int(pet, target, 0) {
        0 | 2 => owner,
        1 => pet,
        _ => return false,
    };
    summon_cast_intention(ctx.world, pet, target, &skill);
    crate::game_loop::helpers::send_sm_to_player(
        ctx.world,
        owner,
        network::server_packets::sm_ids::YOUR_PET_USES_S1,
        &[skill.name_param()],
    );
    true
}
