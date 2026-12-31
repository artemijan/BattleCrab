//! The flags are `ORed` from the live buff list on every read, so there is no
//! cached mask to go stale.

use crate::game_loop::world::World;
use data::model::components::player::AdminFlags;
use data::model::components::skills::Buffs;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effect_flag;
use data::store::ObjectRef;

pub(crate) fn flags_of(world: &World, object_id: i32) -> u64 {
    world.objects.object(&object_id).map_or(0, flags_on)
}

pub(crate) fn flags_on(object: ObjectRef<'_>) -> u64 {
    object.get::<Buffs>().map_or(0, |b| {
        b.0.iter().fold(0, |acc, buff| acc | buff.effect_flags)
    })
}

pub(crate) fn is_blocked_from_actions(world: &World, object_id: i32) -> bool {
    world
        .objects
        .object(&object_id)
        .is_some_and(has_block_actions)
}

pub(crate) fn has_block_actions(object: ObjectRef<'_>) -> bool {
    object
        .get::<data::model::components::player::AdminFlags>()
        .is_some_and(|f| f.paralyzed)
        // Includes a character in the sit-down animation.
        || object.has::<data::model::components::combat::SitBlock>()
        || object.has::<data::model::components::player::Observing>()
        || flags_on(object) & effect_flag::BLOCK_ACTIONS != 0
}

/// Refuses buffs only; a debuff still lands.
pub(crate) fn is_buff_blocked(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::BUFF_BLOCK != 0
}

pub(crate) fn has_abnormal_type(world: &World, object_id: i32, abnormal_type: &str) -> bool {
    find_buff(world, object_id, |b| b.abnormal_type == abnormal_type).is_some()
}

pub(crate) fn has_abnormal_at_least(
    world: &World,
    object_id: i32,
    abnormal_type: &str,
    level: i32,
) -> bool {
    let fits = |b: &ActiveBuff| b.abnormal_type == abnormal_type && b.abnormal_level >= level;
    find_buff(world, object_id, fits).is_some()
}

pub(crate) fn find_buff(
    world: &World,
    object_id: i32,
    test: impl Fn(&ActiveBuff) -> bool,
) -> Option<&ActiveBuff> {
    let buffs = world.comp_opt::<Buffs>(object_id)?;
    buffs.0.iter().find(|&b| test(b))
}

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

pub(crate) fn has_buff(world: &World, object_id: i32, skill_id: i32) -> bool {
    find_buff(world, object_id, |b| b.skill_id == skill_id).is_some()
}

pub(crate) fn shields_from_all_angles(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::PHYSICAL_SHIELD_ANGLE_ALL != 0
}

pub(crate) fn is_pacified(object: ObjectRef<'_>) -> bool {
    flags_on(object) & effect_flag::PASSIVE != 0
}

pub(crate) fn is_untargetable(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::UNTARGETABLE != 0
}

pub(crate) fn is_targeting_disabled(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::TARGETING_DISABLED != 0
}

pub(crate) fn is_physical_attack_muted(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::PSYCHICAL_ATTACK_MUTED != 0
}

pub(crate) fn cannot_escape(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::CANNOT_ESCAPE != 0
}

pub(crate) fn visual_effects(world: &World, object_id: i32) -> Vec<i16> {
    let mut out: Vec<i16> = Vec::new();
    if let Some(admin) = world
        .objects
        .get_component::<data::model::components::player::AdminVisuals>(&object_id)
    {
        out.extend(admin.0.iter().copied());
    }
    if let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) {
        // A buff hidden from the effected shows them no visual either.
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

pub(crate) fn own_visuals_packet(world: &World, object_id: i32) -> Vec<u8> {
    let transform = world.comp_or(object_id, 0, |p: &data::model::Player| p.transform_id);
    network::user_info::ex_user_info_abnormal_visual_effect(
        object_id,
        world.admin_flags(object_id).hidden,
        transform,
        &visual_effects(world, object_id),
    )
}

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

/// The list goes out one tick after a mount, dismount or transform: sent
/// together with the model swap, the client applies it to the actor being torn
/// down.
pub(crate) fn schedule_visual_refresh(world: &mut World, object_id: i32) {
    let task = crate::game_loop::scheduler::ScheduledTask::RefreshVisuals { object_id };
    world.schedule_in(1, task);
}

pub(crate) fn is_muted(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::MUTED != 0
}

pub(crate) fn is_physical_muted(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::PHYSICAL_MUTED != 0
}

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

/// An invulnerable creature is MP-blocked too: MP can be neither drained nor
/// restored.
pub(crate) fn is_mp_blocked(world: &World, object_id: i32) -> bool {
    crate::game_loop::combat::damage_message::is_invul(world, object_id)
        || flags_of(world, object_id) & effect_flag::MP_BLOCK != 0
}

/// True for invulnerable creatures too.
pub(crate) fn is_debuff_blocked(world: &World, object_id: i32) -> bool {
    crate::game_loop::combat::damage_message::is_invul(world, object_id)
        || flags_of(world, object_id) & effect_flag::DEBUFF_BLOCK != 0
}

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

pub(crate) fn fury_unfaced(world: &World, target: i32, attacker: i32) -> bool {
    flags_of(world, target) & effect_flag::DUELIST_FURY != 0
        && flags_of(world, attacker) & effect_flag::FACEOFF == 0
}

pub(crate) fn is_control_blocked(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::BLOCK_CONTROL != 0
}

/// True for invulnerable creatures too.
pub(crate) fn is_hp_blocked(world: &World, object_id: i32) -> bool {
    flags_of(world, object_id) & effect_flag::HP_BLOCK != 0
        || crate::game_loop::combat::damage_message::is_invul(world, object_id)
}

/// Includes the GM paralysis flag of `//para`.
fn admin_paralyzed(world: &World, object_id: i32) -> bool {
    world.comp_is::<AdminFlags>(object_id, |f| f.paralyzed)
}

pub(crate) fn all_skills_disabled(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<data::model::components::combat::SkillsDisabled>(&object_id)
        || is_blocked_from_actions(world, object_id)
}

pub(crate) fn skills_disabled_or_casting(world: &World, object_id: i32) -> bool {
    all_skills_disabled(world, object_id)
        || world.has::<data::model::components::combat::Casting>(object_id)
}

pub(crate) fn is_movement_disabled(world: &World, object_id: i32) -> bool {
    admin_paralyzed(world, object_id)
        || world
            .objects
            .has_component::<data::model::components::combat::Immobilized>(&object_id)
        || crate::game_loop::stats::weight::is_overloaded(world, object_id)
        || flags_of(world, object_id)
            & (effect_flag::BLOCK_ACTIONS | effect_flag::ROOTED | effect_flag::IMMOBILIZED)
            != 0
        || world
            .objects
            .has_component::<data::model::components::space::InMovie>(&object_id)
        || crate::game_loop::activities::fishing::is_fishing(world, object_id)
}
