//! Abnormal-state flags — the crowd-control gates.
//!
//! Java keeps a cached `EffectFlag` bitmask on `EffectList`, recomputed on
//! every effect add/remove (`computeEffectFlags`), and reads it through
//! `Creature.isAffected(flag)`. This port stamps each [`ActiveBuff`] with the
//! flags its skill contributes ([`Skill::effect_flags`]) and ORs the live buff
//! list here instead: the same answer with no cached value that could go stale
//! across the several places buffs are added and removed (skill application,
//! NPC buffs, expiry, dispel, toggle-off).
//!
//! The three predicates below are the ported subset of `Creature`'s gate
//! family:
//!
//! | Java | here | blocks |
//! |---|---|---|
//! | `hasBlockActions()` | [`is_blocked_from_actions`] | attack, cast, move |
//! | `isRooted()` | (folded into the below) | move |
//! | `isMovementDisabled()` | [`is_movement_disabled`] | move |
//!
//! Java's `isMovementDisabled` also ORs `_isOverloaded`, `_isImmobilized`,
//! `isAlikeDead()` and `_isTeleporting`. Overload/immobilise have no ported
//! source; death and teleport are already gated separately at every call site
//! here, so only the two effect-driven terms are folded in.

use crate::game_loop::world::World;
use data::model::components::player::AdminFlags;
use data::model::components::skills::Buffs;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effect_flag;
use data::store::ObjectRef;

/// The creature's live abnormal-state mask — Java `EffectList.getEffectFlags`.
pub(crate) fn flags_of(world: &World, object_id: i32) -> u64 {
    world.objects.object(&object_id).map_or(0, flags_on)
}

/// [`flags_of`] for an object already looked up.
pub(crate) fn flags_on(object: ObjectRef<'_>) -> u64 {
    object.get::<Buffs>().map_or(0, |b| {
        b.0.iter().fold(0, |acc, buff| acc | buff.effect_flags)
    })
}

/// Java `Creature.hasBlockActions()` — stunned, asleep or paralyzed. Blocks
/// attacking, casting **and** moving.
pub(crate) fn is_blocked_from_actions(world: &World, object_id: i32) -> bool {
    world
        .objects
        .object(&object_id)
        .is_some_and(has_block_actions)
}

/// [`is_blocked_from_actions`] for an object already looked up.
pub(crate) fn has_block_actions(object: ObjectRef<'_>) -> bool {
    object
        .get::<data::model::components::player::AdminFlags>()
        .is_some_and(|f| f.paralyzed)
        // Java `hasBlockActions()` is `_blockActions || BLOCK_ACTIONS || …`, and
        // `_blockActions` is exactly what `sitDown` sets for its 2.5 s
        // animation — so a character mid-sit is action-blocked here too.
        || object.has::<data::model::components::combat::SitBlock>()
        // …and what `setObserving(true)` sets for a Broadcasting Tower
        // spectator until `leaveObserverMode` (the Olympiad spectator's
        // `enterOlympiadObserverMode` does not).
        || object.has::<data::model::components::player::Observing>()
        || flags_on(object) & effect_flag::BLOCK_ACTIONS != 0
}

/// Java `Creature.isBuffBlocked()` — read by `EffectList.add`:
/// `if (isBuffBlocked() && !skill.isBad()) return;`. The exact mirror of
/// [`is_debuff_blocked`], and note which way round it is: a **buff** is
/// refused, a debuff still lands.
pub(crate) fn is_buff_blocked(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::BUFF_BLOCK != 0
}

/// `Creature.hasAbnormalType(type)`: does `object_id` carry a buff of this
/// abnormal type?
pub(crate) fn has_abnormal_type(world: &World, object_id: i32, abnormal_type: &str) -> bool {
    find_buff(world, object_id, |b| b.abnormal_type == abnormal_type).is_some()
}

/// `EffectList.hasAbnormalType(type, i -> i.getSkill().getAbnormalLevel() >= level)`.
pub(crate) fn has_abnormal_at_least(
    world: &World,
    object_id: i32,
    abnormal_type: &str,
    level: i32,
) -> bool {
    let fits = |b: &ActiveBuff| b.abnormal_type == abnormal_type && b.abnormal_level >= level;
    find_buff(world, object_id, fits).is_some()
}

/// The first buff on `object_id` that passes `test`.
pub(crate) fn find_buff(
    world: &World,
    object_id: i32,
    test: impl Fn(&ActiveBuff) -> bool,
) -> Option<&ActiveBuff> {
    let buffs = world.comp_opt::<Buffs>(object_id)?;
    buffs.0.iter().find(|&b| test(b))
}

/// The `BuffInfo` of `skill_id` that `effector` landed: each caster's copy of a
/// skill is its own.
pub(crate) fn buff_from(
    world: &World,
    object_id: i32,
    skill_id: i32,
    effector: i32,
) -> Option<&ActiveBuff> {
    find_buff(world, object_id, |b| {
        b.skill_id == skill_id && b.effector_oid == effector
    })
}

/// Java `Creature.getEffectList().isAffectedBySkill(id)` — whether a specific
/// skill's buff is currently up, by skill id and ignoring its level.
///
/// The `effect_flag` predicates above ask "is *some* buff imposing this state";
/// this asks about one named skill, which is what the auto-use scan and the
/// boss self-buff ladders need.
pub(crate) fn has_buff(world: &World, object_id: i32, skill_id: i32) -> bool {
    find_buff(world, object_id, |b| b.skill_id == skill_id).is_some()
}

/// Java `Formulas.calcShldUse`'s `degreeside`: 360° instead of the usual 120°
/// frontal arc, so a back attack can be shield-blocked too (Aegis).
pub(crate) fn shields_from_all_angles(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::PHYSICAL_SHIELD_ANGLE_ALL != 0
}

/// Java `Monster.isAggressive()`'s second term — a pacified monster does not
/// aggro, whatever its template says.
pub(crate) fn is_pacified(object: ObjectRef<'_>) -> bool {
    flags_on(object) & effect_flag::PASSIVE != 0
}

/// Java `Creature.isTargetable()`'s effect term — the bearer cannot be
/// selected by anyone.
pub(crate) fn is_untargetable(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::UNTARGETABLE != 0
}

/// Java `Creature.isTargetingDisabled()` — the caster-side twin: the *bearer*
/// cannot select anything.
pub(crate) fn is_targeting_disabled(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::TARGETING_DISABLED != 0
}

/// Java `Creature.isPhysicalAttackMuted()`, folded into `isAttackDisabled()`.
/// **Not** the same as [`is_physical_muted`]: this refuses the auto-attack,
/// that one refuses non-magic *skills*.
pub(crate) fn is_physical_attack_muted(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::PSYCHICAL_ATTACK_MUTED != 0
}

/// Java `Creature.cannotEscape()` — read by the `OpCanEscape` skill condition
/// and the escape/teleport paths. See [`effect_flag::CANNOT_ESCAPE`] for why
/// nothing raises it yet.
pub(crate) fn cannot_escape(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::CANNOT_ESCAPE != 0
}

/// Java `EffectList.getCurrentAbnormalVisualEffects()` — every visual effect
/// the creature's live buffs contribute, de-duplicated (two poisons draw one
/// tint). Order is the buff order, which is what Java's `LinkedHashSet`
/// preserves.
pub(crate) fn visual_effects(world: &World, object_id: i32) -> Vec<i16> {
    let mut out: Vec<i16> = Vec::new();
    // GM-pinned effects first, so `//ave_abnormal` shows even on a buff-less
    // creature.
    if let Some(admin) = world
        .objects
        .get_component::<data::model::components::player::AdminVisuals>(&object_id)
    {
        out.extend(admin.0.iter().copied());
    }
    if let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) {
        // Java's visual recalculation loop (`EffectList.updateEffectFlags`)
        // runs under the same `isDisplayedForEffected()` gate as the icon
        // list, so a buff hidden from the effected shows them no visual
        // either.
        for buff in buffs.0.iter().filter(|b| b.displayed) {
            for &id in &buff.abnormal_visuals {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// `ExUserInfoAbnormalVisualEffect`: the player's own view of their abnormal
/// visuals, with the transform id and the STEALTH entry an invisible GM needs.
pub(crate) fn own_visuals_packet(world: &World, object_id: i32) -> Vec<u8> {
    let transform = world.comp_or(object_id, 0, |p: &data::model::Player| p.transform_id);
    network::user_info::ex_user_info_abnormal_visual_effect(
        object_id,
        world.admin_flags(object_id).hidden,
        transform,
        &visual_effects(world, object_id),
    )
}

/// Java `Player.updateAbnormalVisualEffects` — resend the visual list to the
/// owner (`ExUserInfoAbnormalVisualEffect`, carrying the transform id and the
/// STEALTH entry an invisible GM needs) and re-broadcast `CharInfo` to everyone
/// else. Java runs it off a 50 ms `ThreadPool.schedule`; the delay is the whole
/// point, see [`schedule_visual_refresh`].
pub(crate) fn refresh_visuals(world: &mut World, object_id: i32) {
    if !world
        .objects
        .has_component::<data::model::Player>(&object_id)
    {
        return;
    }
    crate::game_loop::skills::effects::refresh_abnormal_visuals(world, object_id);
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
}

/// Arm Java's `_abnormalVisualEffectTask`: the visual list goes out **one tick
/// later** (Java: 50 ms), never in the same batch as the packet that swapped the
/// model.
///
/// Mount, dismount and transform each make the client rebuild the actor, and the
/// rebuilt actor starts with no visual effects — so anything sent alongside the
/// swap is applied to the actor being torn down. That is why a GM who mounts a
/// strider and dismounts is still invisible but has lost the STEALTH glow: Java's
/// `dismount()` never refreshes the visuals at all, so the owner's client never
/// hears about them again. Scheduling the refresh fixes both halves — the delay
/// and the missing call.
pub(crate) fn schedule_visual_refresh(world: &mut World, object_id: i32) {
    let task = crate::game_loop::scheduler::ScheduledTask::RefreshVisuals { object_id };
    world.schedule_in(1, task);
}

/// Java `Creature.isMuted()` — silenced against **magic** skills.
pub(crate) fn is_muted(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::MUTED != 0
}

/// Java `Creature.isPhysicalMuted()` — the non-magic twin.
pub(crate) fn is_physical_muted(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::PHYSICAL_MUTED != 0
}

/// Whether the mute that fits the skill holds its caster: silence for a magic
/// skill, the physical one for the rest, neither for a static one.
pub(crate) fn is_muted_for(
    world: &World,
    object_id: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    match skill.magic_type {
        2 => false,
        1 => is_muted(world, object_id),
        _ => is_physical_muted(world, object_id),
    }
}

/// Java `Creature.isMpBlocked()` — MP cannot be drained *or restored* while
/// this is up.
///
/// **This flag was previously documented as having no callers.** That grep
/// covered `java/` only; every effect handler lives under
/// `dist/game/data/scripts/handlers/effecthandlers/`, and five of them read it
/// (`MagicalAttackMp`, `Mp`, `ManaHeal`, `ManaHealByLevel`, `ManaHealPercent`).
/// The `MP_BLOCK` doc comment has been corrected accordingly.
///
/// `isInvul() || isAffected(MP_BLOCK)`: an invulnerable creature (GM
/// `//invul`, mid-teleport, spawn-protected) is MP-blocked too.
pub(crate) fn is_mp_blocked(world: &World, object_id: i32) -> bool {
    crate::game_loop::combat::damage_message::is_invul(world, object_id)
        || flags_of(world, object_id) & effect_flag::MP_BLOCK != 0
}

/// Java `Creature.isDebuffBlocked()` — incoming debuffs fail outright:
/// `isInvul() || isAffected(DEBUFF_BLOCK)`.
pub(crate) fn is_debuff_blocked(world: &World, object_id: i32) -> bool {
    crate::game_loop::combat::damage_message::is_invul(world, object_id)
        || flags_of(world, object_id) & effect_flag::DEBUFF_BLOCK != 0
}

/// `effector.isPlayer() && effected.isPlayer() &&
/// effected.isAffected(DUELIST_FURY) && !effector.isAffected(DUELIST_FURY)` —
/// the gate `Lethal`, `MagicalDamageMp`, `ModifyVital` and `EffectList.add`'s
/// debuffs share.
pub(crate) fn duelist_fury_shields(world: &World, effector: i32, effected: i32) -> bool {
    world
        .objects
        .has_component::<data::model::Player>(&effector)
        && world
            .objects
            .has_component::<data::model::Player>(&effected)
        && flags_of(world, effected) & effect_flag::DUELIST_FURY != 0
        && flags_of(world, effector) & effect_flag::DUELIST_FURY == 0
}

/// `target.isAffected(DUELIST_FURY) && !attacker.isAffected(FACEOFF)` — a
/// Duelist's Fury bearer is out of reach of anyone not faced off with them
/// (`PlayerStatus.reduceHp`, and the "blocked" damage line).
pub(crate) fn fury_unfaced(world: &World, target: i32, attacker: i32) -> bool {
    flags_of(world, target) & effect_flag::DUELIST_FURY != 0
        && flags_of(world, attacker) & effect_flag::FACEOFF == 0
}

/// Java `Creature.isControlBlocked()` — "out of control"; blocks item use here.
pub(crate) fn is_control_blocked(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::BLOCK_CONTROL != 0
}

/// Java `Creature.isHpBlocked()`: `isInvul() || isAffected(HP_BLOCK)` —
/// incoming HP damage is refused outright (Celestial Shield, Flames of
/// Invincibility, a GM's `//invul`, a teleport in progress, …).
pub(crate) fn is_hp_blocked(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::HP_BLOCK != 0
        || crate::game_loop::combat::damage_message::is_invul(world, object_id)
}

/// Java `Creature.isMovementDisabled()`, effect-driven terms only: a stun
/// blocks movement, and so does a root (which leaves attacking and casting
/// alone).
/// `//para`'s GM paralysis (`AdminFlags.paralyzed`) — a state flag beside the
/// buff-folded mask, so a GM freeze needs no synthetic buff.
fn admin_paralyzed(world: &World, object_id: i32) -> bool {
    world.comp_is::<AdminFlags>(object_id, |f| f.paralyzed)
}

/// Java `Creature.isAllSkillsDisabled()` — `_allSkillsDisabled ||
/// hasBlockActions()`. The cast gate; movement and melee are governed
/// separately.
pub(crate) fn all_skills_disabled(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<data::model::components::combat::SkillsDisabled>(&object_id)
        || is_blocked_from_actions(world, object_id)
}

/// `isAllSkillsDisabled() || isCastingNow()`: the gate Java's intentions and
/// thinks open with.
pub(crate) fn skills_disabled_or_casting(world: &World, object_id: i32) -> bool {
    all_skills_disabled(world, object_id)
        || world.has::<data::model::components::combat::Casting>(object_id)
}

pub(crate) fn is_movement_disabled(world: &World, object_id: i32) -> bool {
    admin_paralyzed(world, object_id)
        || world
            .objects
            .has_component::<data::model::components::combat::Immobilized>(&object_id)
        // Java `Creature.isMovementDisabled()` ORs `_isOverloaded` in with the
        // crowd-control flags: carrying past your limit roots you where you
        // stand until you drop something. This is the enforcement half of the
        // weight system — the 4270 passive only slows you down.
        || crate::game_loop::stats::weight::is_overloaded(world, object_id)
        || flags_of(world, object_id)
            & (effect_flag::BLOCK_ACTIONS | effect_flag::ROOTED | effect_flag::IMMOBILIZED)
            != 0
        // `Player.isMovementDisabled()`: `|| (_movieHolder != null) ||
        // _fishing.isFishing()`.
        || world
            .objects
            .has_component::<data::model::components::space::InMovie>(&object_id)
        || crate::game_loop::activities::fishing::is_fishing(world, object_id)
}
