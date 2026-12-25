//! NPC skill casting — the "Cast skills" block of `AttackableAI.thinkAttack`
//! plus an NPC-side `SkillCaster.startCasting`.
//!
//! Until this slice a monster could only swing: 4831 of this dist's NPCs carry
//! at least one castable skill and none of them ever used it. The AI walks the
//! [`AiSkillScope`] buckets built at load
//! ([`crate::data::npc_ai_skills`]) in Java's priority order — heal, buff,
//! immobilize a fleeing target, mute a casting one, then short/long range, then
//! anything — casting the first skill that passes its conditions.
//!
//! What once sat here as narrowings has closed: `skillTargetReconsider`
//! re-picks heal/buff targets across the caster's faction
//! ([`skill_target_reconsider`], with one argued deviation at its doc), the
//! `ARCHER` kite and raid target-chaos live in `npc_ai`, and the `SUICIDE`
//! bucket is wired (`isSuicideAttack` parses; bombers detonate below 30 %
//! HP). Still inert by data, not by gap: `RES` — a Resurrection effect *is*
//! ported, but no NPC on this dist carries a resurrect skill in its
//! `<skillList>`.

use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc, skills};

use crate::data::npc_ai_skills::AiSkillScope;
use crate::data::npc_data::AiType;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::distance::{distance_2d, distance_2d_xy, distance_3d, position_of};
use crate::game_loop::{combat, servitor};
use crate::model::components::combat::Casting;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::model::npc::AggroList;
use crate::model::npc::NpcAi;
use crate::model::skill::Skill;
use crate::network::server_packets;
use crate::world::World;

use crate::game_loop::skills::cast::set_skill_reuse;
use crate::game_loop::space::position;

/// Java's literal cut between the SHORT_RANGE and LONG_RANGE buckets.
const SHORT_RANGE: f64 = 150.0;

/// The cast block of `thinkAttack`. Returns `true` if a cast started, in which
/// case the caller skips the move/swing tail for this think.
pub(crate) fn try_cast(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    // Already casting — one cast at a time.
    if world.objects.has_component::<Casting>(&npc_oid) {
        return false;
    }

    let Some(npc_id) = npc::npc_id_of(world, npc_oid) else {
        return false;
    };
    let Some(template) = world.data.npc_data.get(npc_id) else {
        return false;
    };
    let (ai_type, min_chance, max_chance) = (
        template.ai_type,
        template.min_skill_chance,
        template.max_skill_chance,
    );

    let Some(ai_skills) = world.data.npc_ai_skills.get(npc_id).cloned() else {
        return false;
    };

    // `(!npc.isMoving() && npc.hasSkillChance()) || (npc.getAiType() == AIType.MAGE)`
    // — a mage casts on every think, regardless of movement or the roll. 402
    // NPCs on this dist are MAGE.
    let moving = world
        .objects
        .has_component::<crate::model::components::space::Movement>(&npc_oid);
    let mage = ai_type == AiType::Mage;
    if !mage && (moving || !has_skill_chance(world, min_chance, max_chance)) {
        return false;
    }

    // --- Java's priority ladder, in order. ---

    // 1. Heal — the most important skill, and Java reconsiders the target for
    //    it: the pack's healer looks for whoever is worst off, not just itself.
    //    The chance scales off *that* target's HP so it's certain below 33 %:
    //    `(100 - hpPercent) * 1.5`.
    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::Heal, npc_oid)
        && let Some(heal_target) = skill_target_reconsider(world, npc_oid, &skill, false)
    {
        let hp_pct = hp_percent(world, heal_target);
        let heal_chance = (100.0 - hp_pct) * 1.5;
        if world.draw_chance(heal_chance)
            && cast_at(world, npc_oid, heal_target, &skill, Rung::Support)
        {
            return true;
        }
    }

    // 2. Buff — same reconsider, so a support mob buffs its pack rather than
    //    only itself. Java passes `insideCastRange = true` here.
    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::Buff, npc_oid)
        && let Some(buff_target) = skill_target_reconsider(world, npc_oid, &skill, true)
        && cast_at(world, npc_oid, buff_target, &skill, Rung::Support)
    {
        return true;
    }

    // 3. Immobilize a target that's running (kiting or fleeing).
    let target_moving = world
        .objects
        .has_component::<crate::model::components::space::Movement>(&target_oid);
    if target_moving
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::Immobilize, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    // 4. Mute a target that's mid-cast (Java's COT bucket).
    if world.objects.has_component::<Casting>(&target_oid)
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::Cot, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    // 5/6. Range-matched attack skills.
    let dist = distance_2d(world, npc_oid, target_oid).unwrap_or(f64::MAX);
    if dist <= SHORT_RANGE
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::ShortRange, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }
    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::LongRange, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    // 7. Anything at all.
    if let Some(skill) = pick(world, &ai_skills, AiSkillScope::General, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }

    false
}

/// The two shapes of a ladder rung in `thinkAttack`.
#[derive(Clone, Copy)]
enum Rung {
    /// Heal and buff: the reconsidered target passes `checkSkillTarget`,
    /// then `setTarget(selected)`; no `allowsParameterizedCast`.
    Support,
    /// Every other rung (and the suicide block): `checkSkillTarget` and
    /// `allowsParameterizedCast` on the most hated; the AI target stays.
    Offensive,
}

/// One rung of the ladder: Java's `checkSkillTarget(skill, selected)` gate
/// followed by `npc.doCast(skill)`.
///
/// The two steps do **not** aim at the same object, and that is the whole point
/// of this helper. The AI checks the skill against the creature it is *thinking
/// about* — the most hated player, or the faction-mate `skillTargetReconsider`
/// picked — but `doCast` goes through `SkillCaster.castSkill`, which re-runs
/// `Skill.getTarget` and casts at whatever the **target-type handler** returns.
/// For a `SELF` skill that is the caster itself, no matter who the AI was
/// looking at.
///
/// Collapsing the two was a live parity bug: Catherok (21035) carries Stun
/// (4072), which is `targetType=SELF` / `affectScope=POINT_BLANK` /
/// `affectRange=150` — a self-centred shockwave. Casting it *at the player*
/// made the player the primary affected target, so the stun landed at any
/// distance; retail (and Java) sweep 150 units around the mob and hit nobody
/// when the player is out of that ring. 1332 of this dist's NPC skill entries
/// are `SELF`+`POINT_BLANK`, so this was every point-blank mob skill in the
/// game, not one monster.
///
/// `rung` says which of Java's two rung shapes this is (see [`Rung`]).
fn cast_at(world: &mut World, npc_oid: i32, selected_oid: i32, skill: &Skill, rung: Rung) -> bool {
    if !check_skill_target(world, npc_oid, selected_oid, skill) {
        return false;
    }
    match rung {
        // `setTarget(healTarget)` / `setTarget(buffTarget)` ahead of
        // `doCast`: the AI target (`NpcAi.target`, the actor's own) is now the
        // creature helped, which the move broadcast and the resend read until
        // the next `thinkAttack` points it back at the most hated.
        Rung::Support => {
            if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
                ai.target = selected_oid;
            }
        }
        Rung::Offensive => {
            if !allows_parameterized_cast(world, npc_oid, skill, selected_oid) {
                return false;
            }
        }
    }
    let Some(cast_target) = resolve_npc_cast_target(world, npc_oid, selected_oid, skill) else {
        return false;
    };
    // `Monster.doCast`: "it will prevent the monster buffing player bug" — a
    // monster aimed at a player casts nothing but a negative skill. Java tests
    // `hasNegativeEffect()` (`effectPoint < 0`) alone, which also stops the
    // debuffs the datapack gives a positive point (Mark of Despair 5894,
    // Absolute Curse 4694, the Stun 14936 rows with none): the `isDebuff`
    // flag counts as negative here too (J, fixed). Like Java's `thinkAttack`,
    // the think ends either way.
    //
    // J, fixed: Java's gate sits in `doCast`, so it also refuses a script that
    // has a monster cast a good skill straight at a player on purpose (the Seed
    // of Annihilation Maguen's plasma, `Maguen.java` `setTarget(player);
    // doCast(…)`), which then never lands. The port applies it to the AI's own
    // casts only, as it does the affect-scope filter (round 11).
    if monster_buff_on_player(world, npc_oid, cast_target, skill) {
        return true;
    }
    start_cast(world, npc_oid, cast_target, skill);
    true
}

/// `Monster.doCast`'s refusal (see [`cast_at`]): a monster's good skill
/// aimed at a player.
pub(crate) fn monster_buff_on_player(
    world: &World,
    npc_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    npc::npc_template(world, npc_oid).is_some_and(|t| t.is_monster())
        && !(skill.is_bad() || skill.is_debuff)
        && world
            .objects
            .has_component::<crate::model::Player>(&target_oid)
}

/// `thinkAttack`'s SUICIDE block, which Java runs right after the
/// line-of-sight gate — ahead of the crowd shuffle, the archer kite, the
/// raid target chaos and the moving/mage gate of the cast ladder — with its
/// own `hasSkillChance()` roll: below 30 % HP a bomber detonates on whoever
/// it is fighting. Returns `true` when the think ends here.
pub(crate) fn try_suicide(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    let Some(npc_id) = npc::npc_id_of(world, npc_oid) else {
        return false;
    };
    let Some((min_chance, max_chance)) = world
        .data
        .npc_data
        .get(npc_id)
        .map(|t| (t.min_skill_chance, t.max_skill_chance))
    else {
        return false;
    };
    let Some(ai_skills) = world.data.npc_ai_skills.get(npc_id).cloned() else {
        return false;
    };
    if !ai_skills.get(AiSkillScope::Suicide).is_empty()
        && (hp_percent(world, npc_oid) as i32) < 30
        && has_skill_chance(world, min_chance, max_chance)
        && let Some(skill) = pick(world, &ai_skills, AiSkillScope::Suicide, npc_oid)
        && cast_at(world, npc_oid, target_oid, &skill, Rung::Offensive)
    {
        return true;
    }
    false
}

/// `AttackableAI.MAX_PARAMETERIZED_SKILL_SLOTS`.
const MAX_PARAMETERIZED_SKILL_SLOTS: i32 = 6;

/// `AttackableAI.SKILL_PROBABILITY_SCALE`: `Skill0N_Probablity` is out of
/// 10000.
const SKILL_PROBABILITY_SCALE: i32 = 10_000;

/// `AttackableAI.allowsParameterizedCast`: a skill the template names in a
/// `Skill01_ID` … `Skill06_ID` parameter obeys that slot's gates. With no
/// `Skill0N_Probablity` it is cast only when the slot also asks for a
/// distance check, a high-HP gate or an attack hint (`AttackSplash`,
/// `MainAttack`, `Target`); otherwise it is never an AI pick. With one, it
/// passes `Rnd.get(10000) < probability`. Then `Dist_Min`/`Dist_Max` (2D,
/// truncated) when `Check_Dist` is 1, and the HP of the caster
/// (`HPTarget` 1) or the target must stay above `HighHP`. A skill in no
/// slot, or a template with no parameters at all, passes.
fn allows_parameterized_cast(world: &World, npc_oid: i32, skill: &Skill, target_oid: i32) -> bool {
    let Some(t) = npc::npc_template(world, npc_oid) else {
        return true;
    };
    let Some(slot) = (1..=MAX_PARAMETERIZED_SKILL_SLOTS).find(|slot| {
        t.ai_skill_params
            .get(&format!("Skill0{slot}_ID"))
            .is_some_and(|&(id, _)| id == skill.id)
    }) else {
        return true;
    };
    let param = |name: &str, default: i32| t.ai_param_i32(&format!("Skill0{slot}_{name}"), default);
    let probability = param("Probablity", 0);
    let checks_distance = param("Check_Dist", 0) == 1;
    let high_hp = param("HighHP", 0);
    if probability == 0 {
        let attack_hint =
            param("AttackSplash", 0) == 1 || param("MainAttack", 0) == 1 || param("Target", 0) > 0;
        if !checks_distance && high_hp == 0 && !attack_hint {
            return false;
        }
    } else if world.roll(SKILL_PROBABILITY_SCALE) >= probability {
        return false;
    }
    if checks_distance {
        let distance = distance_2d(world, npc_oid, target_oid).unwrap_or(f64::MAX) as i64;
        if distance < i64::from(param("Dist_Min", 0))
            || distance > i64::from(param("Dist_Max", i32::MAX))
        {
            return false;
        }
    }
    if high_hp > 0 {
        let hp_source = if param("HPTarget", 0) == 1 {
            npc_oid
        } else {
            target_oid
        };
        let Some(fraction) = crate::game_loop::helpers::hp_fraction(world, hp_source) else {
            return false;
        };
        if fraction * 100.0 <= f64::from(high_hp) {
            return false;
        }
    }
    true
}

/// `thinkActive`'s idle buff, which Java runs on the random-walk roll (and,
/// for a minion beside its leader, on the same 1-in-30 roll): each BUFF skill
/// in list order goes to whoever `skillTargetReconsider(skill, true)` picks.
/// The random walk casts the first one that finds somebody and `return`s
/// (even when `doCast` refuses); the minion's loop has no `return`
/// (`every`), so each further buff that finds a target is `setTarget` and
/// cast as well — in practice the next one starts only when the one before
/// did not leave a cast running (`checkUseConditions`' `isCastingNow`).
/// Returns whether one found a target.
pub(crate) fn try_idle_buff(world: &mut World, npc_oid: i32, every: bool) -> bool {
    let Some(npc_id) = npc::npc_id_of(world, npc_oid) else {
        return false;
    };
    let Some(ai_skills) = world.data.npc_ai_skills.get(npc_id).cloned() else {
        return false;
    };
    let mut found = false;
    for &(id, level) in ai_skills.get(AiSkillScope::Buff) {
        let Some(skill) = world.data.skill_data.get(id, level).cloned() else {
            continue;
        };
        // `skillTargetReconsider` opens with `checkUseConditions`.
        if !check_use_conditions(world, npc_oid, &skill) {
            continue;
        }
        let Some(target) = skill_target_reconsider(world, npc_oid, &skill, true) else {
            continue;
        };
        // `setTarget(target)` ahead of `npc.doCast(sk)`, whether or not the
        // cast then starts: the AI target is the creature buffed (often the
        // mob itself), which keeps a mob past its drift radius from walking
        // home until something clears it.
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.target = target;
        }
        if let Some(cast_target) = resolve_npc_cast_target(world, npc_oid, target, &skill) {
            start_cast(world, npc_oid, cast_target, &skill);
        }
        found = true;
        if !every {
            break;
        }
    }
    found
}

/// `Summon.useMagic` — a summon's owner-ordered cast: `skill.checkCondition(
/// this, target)`, then the cast.
///
/// Java evaluates a skill's `<conditions>` in exactly two places,
/// `Player.useMagic` and here. A monster's AI cast (`AttackableAI` →
/// `doCast`) and a script's `doCast` never do, so those keep going through
/// [`cast_checked`] unconditioned. What this gates is the siege machines — the
/// Siege Golem's hammer and the cannons fire only inside a running siege
/// (`OpSiegeHammer`, `CanUseSwoopCannon`) — and a pet's rush, which wants its
/// minimum run-up (`OpCheckCastRange`).
///
/// Returns whether the cast started; a refusal is silent beyond Java's bare
/// `ActionFailed`, which a summon has no client to receive.
pub(crate) fn cast_ordered_by_owner(
    world: &mut World,
    summon_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    if crate::game_loop::skills::conditions::check_cast(world, summon_oid, skill, target_oid)
        .is_err()
    {
        return false;
    }
    cast_checked(world, summon_oid, target_oid, skill)
}

/// `Npc.hasSkillChance()` — `Rnd.get(100) < Rnd.get(min, max)`.
fn has_skill_chance(world: &World, min: i32, max: i32) -> bool {
    let ceiling = world.draw_range(min, max);
    world.draw_chance(ceiling as f64)
}

/// Pick a random skill from a bucket (Java `Rnd.get(list.size())`) and resolve
/// it, dropping any that fail `SkillCaster.checkUseConditions` (dead, already
/// casting, on reuse, not enough MP).
fn pick(
    world: &World,
    ai_skills: &crate::data::npc_ai_skills::NpcAiSkills,
    scope: AiSkillScope,
    npc_oid: i32,
) -> Option<Skill> {
    let bucket = ai_skills.get(scope);
    if bucket.is_empty() {
        return None;
    }
    let (id, level) = bucket[world.draw(bucket.len() as i32) as usize];
    let skill = world.data.skill_data.get(id, level)?;
    check_use_conditions(world, npc_oid, skill).then(|| skill.clone())
}

/// `npc.setTarget(target); npc.doCast(skill)` for a skill the caller already
/// holds — the use-condition gate (MP, mutes, cooldown) plus the cast it must
/// always precede, said once.
///
/// Exporting the gate on its own is what let thirteen call sites each re-spell
/// this; the pairing is the invariant, so this is the only way out. The
/// owner-ordered [`ServitorSkillUse`] path comes through here too, so a
/// commanded skill obeys the same rules as an AI-chosen one.
///
/// Returns whether the cast started. Java's `doCast` runs its own checks and
/// quietly does nothing on failure, so a caller that ignores the result matches
/// it.
///
/// [`ServitorSkillUse`]: servitor::use_servitor_skill
pub(crate) fn cast_checked(
    world: &mut World,
    npc_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    if !check_use_conditions(world, npc_oid, skill) {
        return false;
    }
    start_cast(world, npc_oid, target_oid, skill);
    true
}

/// [`cast_checked`] with the datapack lookup in front — the shape almost every
/// script and boss AI wants, since they name a skill by id rather than carrying
/// one.
///
/// `false` when the id is absent from this dist as well as when the conditions
/// refuse; the two are indistinguishable to Java's scripts, which call
/// `SkillData.getSkill(...)` straight into `doCast`.
pub(crate) fn cast_skill(
    world: &mut World,
    npc_oid: i32,
    target_oid: i32,
    skill_id: i32,
    level: i32,
) -> bool {
    let Some(skill) = skills::skill_by_id(world, skill_id, level) else {
        return false;
    };
    cast_checked(world, npc_oid, target_oid, &skill)
}

/// Test hook.
#[cfg(test)]
pub(crate) fn check_use_conditions_for_test(world: &World, npc_oid: i32, skill: &Skill) -> bool {
    check_use_conditions(world, npc_oid, skill)
}

/// `SkillCaster.checkUseConditions`, narrowed to what an NPC can trip: a
/// running cast, MP and the reuse timer. (No shield/weapon conditions — those
/// are item-gated player checks — and no `isSkillDisabled` silence handling
/// beyond the abnormal flags below.)
pub(crate) fn check_use_conditions(world: &World, npc_oid: i32, skill: &Skill) -> bool {
    let Some(vitals) = world.objects.get_component::<Vitals>(&npc_oid) else {
        return false;
    };
    if vitals.dead || vitals.cur_mp < skill.mp_consume as f64 {
        return false;
    }
    // `caster.isCastingNow(castingType)`: one cast at a time.
    if world.objects.has_component::<Casting>(&npc_oid) {
        return false;
    }
    // A muted NPC can't cast — the same abnormal gate players go through.
    if skill.magic_type == 1 {
        if abnormal::is_muted(world, npc_oid) {
            return false;
        }
    } else if abnormal::is_physical_muted(world, npc_oid) {
        return false;
    }
    if abnormal::is_blocked_from_actions(world, npc_oid) {
        return false;
    }
    // `ON_CREATURE_SKILL_USE` → `BlockSkill`.
    if crate::game_loop::skills::effects::skill_use_blocked(world, npc_oid, skill) {
        return false;
    }
    // `skill.isFlyType() && caster.isMovementDisabled()` — a rooted NPC, or
    // one whose template cannot move at all, does not rush.
    if skill.fly.is_some() && super::ai::tactics::movement_disabled(world, npc_oid) {
        return false;
    }
    !skills::cast::is_reuse_locked(world, npc_oid, skill)
}

/// `AttackableAI.checkSkillTarget` — the target-side conditions.
fn check_skill_target(world: &World, npc_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    let Some(vitals) = world.objects.get_component::<Vitals>(&target_oid) else {
        return false;
    };
    if vitals.dead {
        return false;
    }

    // Java's *first* line: `if (skill.getTarget(npc, target, false,
    // npc.isMovementDisabled(), false) == null) return false`. Routing through
    // the target-type handlers is what puts an NPC's casts under the same
    // geodata rules as a player's — every non-self handler ends in
    // `GeoEngine.canSeeTarget`, so a mob can no more nuke through a wall than
    // you can. It also refuses the target types that simply don't resolve for
    // an NPC (GROUND), and the friend/foe mismatches.
    if resolve_npc_cast_target(world, npc_oid, target_oid, skill).is_none() {
        return false;
    }

    // Cast range — `AttackableAI.checkSkillTarget`'s
    // `Util.checkIfInRange(skill.getCastRange(), npc, target, true)`. Collision
    // radii included, and the `true` is `includeZAxis`: unlike the player's
    // `SkillCaster.castSkill` gate (2D), a mob measures in **3D**, so it won't
    // start a spell at something far above or below it on a cliff or a tower.
    if skill.cast_range > 0 {
        let reach = skill.cast_range as f64
            + collision_radius(world, npc_oid)
            + collision_radius(world, target_oid);
        if distance_3d(world, npc_oid, target_oid).is_none_or(|d| d > reach) {
            return false;
        }
    }

    if skill.is_continuous {
        // Don't re-apply an abnormal the target already has at >= this level.
        if has_abnormal_at_least(
            world,
            target_oid,
            &skill.abnormal_type,
            skill.abnormal_level,
        ) {
            return false;
        }
        // Java: "there are cases where bad skills (negative effect points) are
        // actually buffs and NPCs cast them on players, but they shouldn't."
        // The test is `target.isAutoAttackable(caster)` — refuse a *good*
        // continuous skill on an **enemy**. This read `target_oid != npc_oid`
        // while heal/buff were self-only (slice 1), which silently blocked
        // buffing a faction-mate once reconsider landed.
        if !(skill.is_debuff || skill.is_bad()) && is_auto_attackable_by_npc(world, target_oid) {
            return false;
        }
    }

    // A heal on an undamaged target is wasted.
    let heals = skill
        .effects
        .iter()
        .any(|e| matches!(e, crate::model::skill::effects::SkillEffect::Heal { .. }));
    !(heals && vitals.cur_hp >= vitals.max_hp as f64)
}

/// `Skill.getTarget(npc, selected, false, npc.isMovementDisabled(), false)`.
///
/// Java passes `getActiveChar().isMovementDisabled()` as `dontMove`, which
/// turns the TARGET/ENEMY handlers' "walk into cast range" into a refusal — a
/// rooted mob can't close, so an out-of-range skill is dropped instead of being
/// cast from where it stands.
fn resolve_npc_cast_target(
    world: &World,
    npc_oid: i32,
    selected_oid: i32,
    skill: &Skill,
) -> Option<i32> {
    skills::cast::resolve_handler_target(
        world,
        npc_oid,
        selected_oid,
        skill.target_type,
        skill,
        abnormal::is_movement_disabled(world, npc_oid),
    )
}

/// NPC-side `SkillCaster.startCasting`. Much shorter than the player path:
/// no shots, no queued action, no cast bar or `YOU_USE_S1` (nobody to send
/// them to), no MP-initial-consume message — just face, broadcast, schedule.
pub(crate) fn start_cast(world: &mut World, npc_oid: i32, target_oid: i32, skill: &Skill) {
    // `Creature.doCast`'s first statement: "Attackables cannot cast while
    // moving." — `if (isAttackable() && isMoving()) return;`. Every entry into
    // an NPC cast funnels through `doCast` in Java, boss and quest scripts
    // included, so the refusal is here rather than in `try_cast`.
    //
    // This is the gate that matters for `AiType::Mage`. `thinkAttack`'s own
    // ladder guard is `(!npc.isMoving() && npc.hasSkillChance()) || (aiType ==
    // MAGE)` — the mage arm deliberately bypasses the `isMoving()` test (it is
    // there to skip the skill-chance roll), and `doCast` is the only thing that
    // then stops a running mage from casting. Without it all 402 MAGE templates
    // on this dist cast mid-sprint.
    //
    // Java's `thinkAttack` `return`s whether or not `doCast` actually cast, so
    // `cast_at` reporting `true` on a refusal is correct: the think ends, the
    // move already in flight carries the mob on, and the next think — by which
    // time it has arrived and dropped `Movement` — casts for real.
    if world
        .objects
        .has_component::<crate::model::components::space::Movement>(&npc_oid)
        && npc::npc_template(world, npc_oid).is_some_and(|t| t.is_attackable_class())
    {
        return;
    }

    // `SkillCaster.startCasting`: "Stop movement when casting. Except instant
    // cast." → `caster.getAI().clientStopMoving(null)`, which drops the move
    // data and broadcasts `StopMove` so every observer pins the caster in
    // place. Attackables never reach this with move data (the `doCast` refusal
    // above already sent them away), but a servitor or pet does — `Summon` is
    // `Playable`, not `Attackable`, so only this half applies to it.
    //
    // SKIP(unreachable): Java skips the stop for an instant cast
    // (`SIMULTANEOUS` casting type, `abnormalInstant`, or `withoutAction`).
    // Censused against the whole datapack: 57 skills carry one of those
    // markers and **none** of them appears in any NPC's `<skillList>` (2159
    // distinct ids) or in any datapack script's `getSkill(...)`. So the
    // unconditional stop is not merely exact for today's callers — there is no
    // data on this dist that can reach the other branch.
    super::ai::stop_npc(world, npc_oid);

    // Java `Summon.doCast` → `rechargeShots(false, true, false)`: a summon
    // charges its magic shot before casting, the mirror of the soulshot charge
    // the attack loop does before swinging. No-op for a plain monster.
    if skill.magic_type == 1 {
        servitor::recharge_spiritshots(world, npc_oid);
    }
    let Some((tx, ty, tz)) = position_of(world, target_oid) else {
        return;
    };
    let Some((cx, cy, cz)) = position_of(world, npc_oid) else {
        return;
    };

    // Cast timing from the NPC's own finalized speeds. The player path routes
    // through `calc_skill_time_factor` (class template + DEX/WIT bonuses);
    // an NPC's `CombatStats` already hold the finalized values, so the factor
    // is Java's plain `getMAtkSpd() / 333` (or `getPAtkSpd() / 300`).
    let Some(combat) = world
        .objects
        .get_component::<crate::model::components::stats::CombatStats>(&npc_oid)
    else {
        return;
    };
    let factor = if skill.magic_type == 1 {
        (combat.m_atk_spd.max(1) as f64 / 333.0).max(0.01)
    } else {
        (combat.p_atk_spd.max(1) as f64 / 300.0).max(0.01)
    };
    let hit_ms = if skill.magic_type == 2 || skill.magic_type == 4 || skill.magic_type == 21 {
        skill.hit_time
    } else {
        (skill.hit_time as f64 / factor) as i32
    };
    let cool_ms =
        crate::model::formulas::timing::calc_atk_spd(combat, skill, skill.cool_time as f64);

    // Face the target.
    let heading = crate::model::movement::calculate_heading((tx - cx) as f64, (ty - cy) as f64);
    if let Some(pos) = world.objects.get_component_mut::<Position>(&npc_oid) {
        pos.heading = heading;
    }

    // `SkillCaster.startCasting`: `stopEffectsOnAction` unless the skill is
    // `isWithoutAction`, before the MP consume.
    if !skill.without_action {
        crate::game_loop::skills::effects::control::stop_effects_on_action(world, npc_oid);
    }

    // Only the *initial* consume happens here. The cast then rides the shared
    // `handle_skill_launch` -> `handle_skill_finish` path, which charges
    // `mp_consume` at landing exactly as it does for a player — charging it
    // here too would bill the NPC twice for one spell.
    if skill.mp_initial_consume > 0 {
        crate::game_loop::helpers::spend_mp(world, npc_oid, skill.mp_initial_consume as f64);
    }

    // `startCasting`'s `reuseDelay` (after Skill Mastery) also rides the
    // `MagicSkillUse` below, with the skill's reuse group.
    let reuse_delay = set_skill_reuse(world, npc_oid, skill);

    // `caster.isSummon() ? ActionData.getSkillActionId(skill) : -1` — a
    // summon's cast names the action-bar button that casts it, so the owner's
    // client greys that button for the reuse.
    let action_id = if servitor::owner_of(world, npc_oid).is_some() {
        world.data.action_data.skill_action_id(skill.id)
    } else {
        -1
    };
    if !skill.not_broadcastable
        && let Some(region) = position::region_cell_of(world, npc_oid)
    {
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::magic_skill_use_with_action(
                (npc_oid, cx, cy, cz),
                (target_oid, tx, ty, tz),
                skill.id,
                skill.level,
                hit_ms,
                reuse_delay,
                skill.reuse_delay_group,
                action_id,
                None,
            ),
        );
    }

    let seq = {
        let ai = world
            .objects
            .get_component_mut::<crate::model::npc::NpcAi>(&npc_oid);
        match ai {
            Some(ai) => {
                ai.cast_seq += 1;
                ai.cast_seq
            }
            None => return,
        }
    };
    // Through the shared `begin_cast`, with `cancel_ms = 0`: NPCs have no
    // interrupt window of their own to model yet — the whole cast is the hit
    // phase, and the launch task lands the effects immediately after.
    crate::game_loop::skills::cast::begin_cast(
        world, npc_oid, target_oid, skill, seq, hit_ms, 0, cool_ms,
    );
}

fn collision_radius(world: &World, oid: i32) -> f64 {
    combat::combatant(world, oid)
        .map(|c| c.collision_radius)
        .unwrap_or(0.0)
}

/// `100.0` when the answer is unavailable — a departed target or one whose
/// stats have not been computed yet reads as *healthy*, so the heal and
/// self-buff gates below it decline rather than fire blind.
fn hp_percent(world: &World, oid: i32) -> f64 {
    crate::game_loop::helpers::hp_fraction(world, oid).map_or(100.0, |f| f * 100.0)
}

/// `EffectList.hasAbnormalType(type, i -> i.getSkill().getAbnormalLevel() >= level)`
/// — don't overwrite an abnormal the target already carries at this level or
/// better. Untyped skills ("NONE") never match, matching the stacking rule in
/// [`crate::model`].
fn has_abnormal_at_least(world: &World, oid: i32, abnormal_type: &str, level: i32) -> bool {
    if abnormal_type.is_empty() || abnormal_type == "NONE" {
        return false;
    }
    world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&oid)
        .is_some_and(|b| {
            b.0.iter()
                .any(|e| e.abnormal_type == abnormal_type && e.abnormal_level >= level)
        })
}

/// Java `AttackableAI.skillTargetReconsider` — who should this skill actually
/// land on? Until now heal and buff resolved to the caster itself, because the
/// port had no faction data; slice 2 added it, so a pack's healer can now look
/// after the pack. **1040 NPCs on this dist carry a buff-bucket skill and 305 a
/// heal-bucket one**, so this is the difference between a support mob being
/// decorative and being a real problem to fight.
///
/// - **Bad skill** → the caster's own aggro list (whoever is fighting it).
/// - **Good skill** → nearby faction-mates plus itself; a *heal* picks the
///   lowest HP percentage, anything else picks at random.
///
/// **Deviation from Java, deliberate.** Java's good-skill candidate set is
/// `getVisibleObjectsInRange(npc, Creature.class, range)` — *every* creature
/// nearby. Its `checkSkillTarget` only rejects auto-attackable targets **inside
/// the `isContinuous()` branch**, and a heal is not continuous, so as written a
/// healer mob would happily heal a wounded **player** fighting it. That is
/// almost certainly unintended and would read as a port bug in-game, so the
/// candidate set here is scoped to the caster's faction (`shares_clan_with`)
/// plus itself. The scoping makes the AI do *less* than Java, never more.
/// Revisit only if a retail capture ever shows mobs healing players.
fn skill_target_reconsider(
    world: &World,
    npc_oid: i32,
    skill: &Skill,
    inside_cast_range: bool,
) -> Option<i32> {
    // `isBad`: for a continuous skill the debuff flag decides, otherwise the
    // effect points do.
    let is_bad = if skill.is_continuous {
        skill.is_debuff
    } else {
        skill.is_bad()
    };

    if is_bad {
        // Anything already fighting this NPC is fair game.
        let candidates: Vec<i32> = world
            .objects
            .get_component::<AggroList>(&npc_oid)
            .map(|a| a.0.keys().copied().collect())
            .unwrap_or_default();
        let valid: Vec<i32> = candidates
            .into_iter()
            .filter(|&oid| check_skill_target(world, npc_oid, oid, skill))
            .collect();
        return pick_random(world, &valid);
    }

    // `insideCastRange ? castRange + collisionRadius : 2000` (Java's own
    // constant, which Java's own comment flags as needing a real forget range).
    let range = if inside_cast_range {
        skill.cast_range as f64 + collision_radius(world, npc_oid)
    } else {
        2000.0
    };

    let mut valid: Vec<i32> = faction_mates_in_range(world, npc_oid, range)
        .into_iter()
        .filter(|&oid| check_skill_target(world, npc_oid, oid, skill))
        .collect();
    // Java adds self explicitly — `getVisibleObjects` never returns you.
    if check_skill_target(world, npc_oid, npc_oid, skill) {
        valid.push(npc_oid);
    }
    if valid.is_empty() {
        return None;
    }

    // A heal goes to whoever is worst off, not to a random member.
    if skill
        .effects
        .iter()
        .any(|e| matches!(e, crate::model::skill::effects::SkillEffect::Heal { .. }))
    {
        return valid
            .into_iter()
            .min_by(|&a, &b| hp_percent(world, a).total_cmp(&hp_percent(world, b)));
    }
    pick_random(world, &valid)
}

fn pick_random(world: &World, candidates: &[i32]) -> Option<i32> {
    match candidates.len() {
        0 => None,
        n => Some(candidates[world.draw(n as i32) as usize]),
    }
}

/// Living NPCs within `range` that share a faction with this one (the same
/// `shares_clan_with` test the help-call uses), excluding the caller.
fn faction_mates_in_range(world: &World, npc_oid: i32, range: f64) -> Vec<i32> {
    let Some(npc_id) = npc::npc_id_of(world, npc_oid) else {
        return Vec::new();
    };
    let (Some(mine), Some(pos), Some(region)) = (
        world.data.npc_data.get(npc_id),
        maybe_position(world, npc_oid),
        position::region_cell_of(world, npc_oid),
    ) else {
        return Vec::new();
    };
    if mine.clans.is_empty() {
        return Vec::new();
    }

    world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&other| other != npc_oid)
        .filter(|&other| {
            world
                .objects
                .get_component::<Vitals>(&other)
                .is_some_and(|v| !v.dead)
                && world
                    .objects
                    .get_component::<Position>(&other)
                    .is_some_and(|p| {
                        let d = distance_2d_xy(p.x, p.y, pos.x, pos.y);
                        d <= range
                    })
                && world
                    .objects
                    .get_component::<crate::model::npc::Npc>(&other)
                    .and_then(|n| world.data.npc_data.get(n.npc_id))
                    .is_some_and(|theirs| mine.shares_clan_with(theirs))
        })
        .collect()
}

/// `target.isAutoAttackable(npc)` from a monster's point of view: players are,
/// other NPCs are not. That's what keeps a support mob from "buffing" the
/// player it's fighting while still letting it buff its pack.
fn is_auto_attackable_by_npc(world: &World, target_oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::Player>(&target_oid)
}

/// Java `SkillCaster.triggerCast(npc, target, skill)` — an NPC's instant,
/// cost-free cast on a player (the chamberlain's, the fortress console's and
/// the TvT manager's buffs).
pub(crate) fn cast_from_npc(
    world: &mut World,
    npc_object_id: i32,
    target_oid: i32,
    (skill_id, skill_level): (i32, i32),
) {
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, skill_level) else {
        tracing::warn!("NPC cast: skill {skill_id}/{skill_level} missing from skill data.");
        return;
    };
    crate::game_loop::skills::cast::trigger_cast(world, npc_object_id, target_oid, skill);
}
