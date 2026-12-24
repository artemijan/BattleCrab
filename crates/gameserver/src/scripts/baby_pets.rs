//! Baby pets' auto-heal — port of
//! `dist/game/data/scripts/ai/areas/BeastFarm/BabyPets.java` — and the
//! improved ones that buff as well, `ImprovedBabyPets.java`, at the end.
//!
//! A Baby Buffalo, Kookaburra or Cougar watches its owner's health and heals
//! them without being asked. Every 5 s it rolls twice: a 25 % chance at Heal
//! Trick, which only fires below 80 % HP, and a 75 % chance at Greater Heal
//! Trick, which only fires below 15 %. The second is the emergency heal and is
//! the one players actually notice.
//!
//! Both skills auto-scale with the *pet's* level on the same curve
//! `PetData.getAvailableLevel` uses for a `skillLevel="0"` row — which is
//! exactly what these two are in the pets' XML, and why row 2's pet-skill
//! loader had to land before this could.
//!
//! Java hangs the timer on the **owner** (`startQuestTimer("HEAL", 5000, null,
//! owner, true)`) and cancels it on logout; this port keys it on the pet and
//! lets it lapse when the pet is gone, which needs no logout hook — the pet is
//! despawned before the player leaves in every path that removes either.

use crate::game_loop::combat::has_attack_stance;
use crate::game_loop::npc::cast::check_use_conditions;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::servitor::{summon_cast_intention, summon_follows};
use crate::game_loop::skills::abnormal::has_abnormal_type;
use crate::game_loop::skills::skill_by_id;
use crate::model::components::stats::Vitals;
use crate::model::components::summons::PetOf;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `BABY_PETS` — Baby Buffalo, Baby Kookaburra, Baby Cougar.
pub(crate) const BABY_PETS: &[i32] = &[12780, 12781, 12782];

/// `HEAL_1` / `HEAL_2`.
const HEAL_TRICK: i32 = 4717;
const GREATER_HEAL_TRICK: i32 = 4718;

/// `startQuestTimer("HEAL", 5000, …, repeating)`.
const HEAL_PERIOD_SECS: u64 = 5;

/// Java `getHealLv`: the pet's level on the standard auto-scaling curve,
/// clamped to the skills' twelve levels.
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

/// Whether this npc is one of the three baby pets — the `addSummonSpawnId` set.
pub(crate) fn is_baby_pet(npc_id: i32) -> bool {
    BABY_PETS.contains(&npc_id)
}

/// `onSummonSpawn` — arm the repeating heal for a baby pet that has just come
/// out. A no-op for every other summon.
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

/// The `HEAL` timer's body.
///
/// Java re-reads the pet off the owner each tick (`player.getPet()`) and
/// cancels the timer when it is gone; keying on the pet makes that the same
/// check, and letting the chain lapse is the cancellation.
pub(crate) fn handle_heal_tick(world: &mut World, pet_oid: i32) {
    let Some(link) = world.objects.get_component::<PetOf>(&pet_oid).copied() else {
        return; // pet gone — the chain ends here
    };
    let Some(owner_oid) = crate::game_loop::servitor::owner_of(world, pet_oid) else {
        return;
    };
    if crate::game_loop::servitor::pet_of(world, owner_oid) != Some(pet_oid) {
        return; // no longer this owner's pet
    }

    let level = heal_level(link.level);
    // `if (getRandom(100) <= 25)` then `if (getRandom(100) <= 75)` — two
    // independent rolls each tick, and both may fire.
    if world.roll(100) <= 25 {
        cast_heal(world, pet_oid, owner_oid, HEAL_TRICK, level, 80.0);
    }
    if world.roll(100) <= 75 {
        cast_heal(world, pet_oid, owner_oid, GREATER_HEAL_TRICK, level, 15.0);
    }

    schedule(world, pet_oid);
}

/// Java `castHeal(summon, skill, maxHpPer)`.
///
/// The HP gate is a **percentage of the owner's maximum**, which is what makes
/// the two rolls different skills rather than the same one twice: Heal Trick
/// tops up anyone under 80 %, Greater Heal Trick is held back for under 15 %.
///
/// SKIP(census): Java saves and restores `getFollowStatus()` around the cast,
/// because `AI_INTENTION_CAST` clears it. The port's cast order never touches
/// the follow flag, so there is nothing to restore.
fn cast_heal(
    world: &mut World,
    pet_oid: i32,
    owner_oid: i32,
    skill_id: i32,
    level: i32,
    max_hp_percent: f64,
) {
    // `!owner.isDead()`.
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
    // `!summon.isHungry()` — a starving pet does not heal.
    if crate::game_loop::servitor::is_hungry(world, pet_oid) {
        return;
    }
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, level) else {
        return;
    };
    // `SkillCaster.checkUseConditions` (MP, mute, reuse, a cast running),
    // then `setIntention(CAST)`: the pet walks up to an owner out of reach.
    // The "Your pet uses" line only follows a cast that was let through.
    if !crate::game_loop::npc::cast::check_use_conditions(world, pet_oid, &skill) {
        return;
    }
    crate::game_loop::servitor::summon_cast_intention(world, pet_oid, owner_oid, &skill);
    crate::game_loop::helpers::send_sm_to_player(
        world,
        owner_oid,
        crate::network::server_packets::sm_ids::YOUR_PET_USES_S1,
        &[crate::network::server_packets::SmParam::SkillName {
            id: skill_id,
            level,
        }],
    );
}

/// Improved Baby Buffalo, Kookaburra and Cougar.
const IMPROVED: [i32; 3] = [16034, 16035, 16036];
/// The owner's order not to buff.
const PET_CONTROL: i32 = 5771;

/// The improved baby pets: every five seconds they look whether their owner,
/// fighting, needs health or mana, and every ten whether a buff of theirs has
/// run out. What they know at each step of five levels from 55 on is among the
/// parameters of their NPC.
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
                1 if hp < 0.3 => heal_owner(ctx, step.clamp(0, 3), 2),
                1 if hp < 0.7 => heal_owner(ctx, step.clamp(0, 3), 1),
                0 if hp < 0.3 => heal_owner(ctx, step.clamp(0, 3), 2),
                0 if mp < 0.6 => heal_owner(ctx, step.clamp(0, 5), 1),
                _ => {}
            }
        }
    }
}

/// One of the spells among the pet's parameters.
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

/// The pet casts `name` on its owner, or on itself where `target` is 1, unless
/// the owner has something of the kind already. Java's order: the skill's use
/// conditions; then, for a pet on Hold, the owner within cast range (a
/// following pet walks up, `setIntention(CAST)`); then the owner's abnormal;
/// then a target type of 0–2.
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
        crate::network::server_packets::sm_ids::YOUR_PET_USES_S1,
        &[crate::network::server_packets::SmParam::SkillName { id, level }],
    );
    true
}
