use super::attribute_mod;
use super::calc_general_trait_bonus;
use super::expire_buffs_where;
use super::player_or_npc_level;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::ai::force_attack_target;
use crate::game_loop::space::distance::within_3d;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets;

pub(crate) fn confuse_chance_passes(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) -> bool {
    let level = player_or_npc_level(world, target_oid);
    let attribute = attribute_mod(world, caster_oid, target_oid, skill);
    let trait_mod =
        calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false);
    let abnormal_resist = crate::game_loop::stats::basic_property::abnormal_resist(
        world,
        target_oid,
        skill.basic_property,
    );
    let roll = world.roll(100);
    formulas::magic::calc_probability(
        skill.magic_level,
        chance,
        level,
        abnormal_resist,
        attribute,
        trait_mod,
        roll,
    )
}

pub(crate) fn random_bystander(
    world: &mut World,
    victim_oid: i32,
    caster_oid: i32,
    exclude_caster_and_clan: bool,
) -> Option<i32> {
    let mut candidates = crate::game_loop::space::visibility::visible_creatures(world, victim_oid);
    if exclude_caster_and_clan {
        candidates.retain(|&oid| oid != caster_oid && !same_npc_faction(world, victim_oid, oid));
    }
    if candidates.is_empty() {
        return None;
    }
    let idx = world.roll_index(candidates.len());
    candidates.get(idx).copied()
}

pub(crate) fn distrust_start(world: &mut World, caster_oid: i32, target_oid: i32) {
    let excluded = |world: &World, oid: i32| {
        npc::npc_template(world, oid)
            .is_none_or(|t| !t.is_monster() || t.type_name == "Chest" || t.is_raid())
            || npc::minions::is_raid_minion(world, oid)
    };
    let dead = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&target_oid)
        .is_none_or(|v| v.dead);
    if dead || excluded(world, target_oid) {
        helpers::send_sm_bare_to_player(world, caster_oid, server_packets::sm_ids::INVALID_TARGET);
        return;
    }
    if maybe_position(world, target_oid).is_none() {
        return;
    }
    let mut candidates = crate::game_loop::space::visibility::visible_creatures(world, target_oid);
    candidates.retain(|&oid| !excluded(world, oid) && within_3d(world, target_oid, oid, 1100.0));
    if candidates.is_empty() {
        return;
    }
    let forced = *world.pick(&candidates);
    world.objects.add_components(
        &target_oid,
        data::model::components::combat::DistrustTarget(forced),
    );
}

pub(crate) fn air_bind_start(world: &mut World, effected: i32) {
    use data::model::components::combat::AirBound;
    if world.objects.has_component::<AirBound>(&effected) {
        return;
    }
    world.objects.add_components(&effected, AirBound);
    crate::game_loop::skills::alter::offer_chain_skill(
        world,
        effected,
        crate::game_loop::skills::alter::air_bind_chain_skill,
        5,
    );
}

pub(crate) fn distrust_exit(world: &mut World, npc_oid: i32) {
    let alive = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead);
    if !crate::game_loop::combat::is_npc_oid(npc_oid) || !alive {
        return;
    }
    world
        .objects
        .remove_component::<data::model::components::combat::DistrustTarget>(&npc_oid);
    npc::ai::hate::clear_target(world, npc_oid);
    npc::ai::set_active(world, npc_oid);
}

fn same_npc_faction(world: &World, victim_oid: i32, cha_oid: i32) -> bool {
    match (
        npc::npc_template(world, victim_oid),
        npc::npc_template(world, cha_oid),
    ) {
        (Some(victim), Some(cha)) => cha.is_attackable_class() && cha.is_clan(&victim.clans),
        _ => false,
    }
}

pub(crate) fn retarget_onto(world: &mut World, victim_oid: i32, new_target_oid: i32) {
    if crate::game_loop::combat::is_npc_oid(victim_oid) {
        force_attack_target(world, victim_oid, new_target_oid);
    } else if let Some(client_id) = helpers::client_for_player(world, victim_oid) {
        crate::game_loop::combat::target::set_target(
            world,
            client_id,
            victim_oid,
            Some(new_target_oid),
        );
        if crate::game_loop::combat::target::current(world, victim_oid) == Some(new_target_oid) {
            crate::game_loop::combat::resume_attack_intent(world, victim_oid, new_target_oid);
        }
    }
}

/// Removes the fake-death effect itself, not just the pose.
pub(crate) fn break_fake_death_on_damage(world: &mut World, object_id: i32) {
    use data::model::skill::effect_flag;
    if crate::game_loop::skills::abnormal::flags_of(world, object_id) & effect_flag::FAKE_DEATH == 0
    {
        return;
    }
    expire_buffs_where(world, object_id, |_, buff| {
        buff.effect_flags & effect_flag::FAKE_DEATH != 0
    });
}

pub(crate) fn stop_effects_on_damage(world: &mut World, object_id: i32) {
    stop_buffs_of(world, object_id, |skill| skill.removed_on_damage);
}

pub(crate) fn stop_effects_on_action(world: &mut World, object_id: i32) {
    stop_buffs_of(world, object_id, |skill| {
        skill.removed_on_any_action_except_move
    });
}

fn stop_buffs_of(world: &mut World, object_id: i32, picked: fn(&Skill) -> bool) {
    expire_buffs_where(world, object_id, |world, buff| {
        let skill = world.data.skill_data.get(buff.skill_id, buff.skill_level);
        skill.is_some_and(picked)
    });
}

const FEAR_RANGE: f64 = 500.0;

pub(crate) fn fear_can_start(world: &World, target_oid: i32) -> bool {
    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&target_oid)
    else {
        return true;
    };
    let Some(t) = npc.template(&world.data) else {
        return false;
    };
    if t.is_raid() {
        return false;
    }
    if npc::is_summon(world, target_oid) {
        return true;
    }
    t.is_attackable_class()
        && !matches!(
            t.type_name.as_str(),
            "Defender" | "FortCommander" | "SiegeFlag"
        )
        && t.race != Some(data::enums::Race::SiegeWeapon as i32)
}

pub(crate) fn fear_action(world: &mut World, effector: Option<i32>, effected: i32) {
    let client_id = helpers::client_for_player(world, effected);
    if client_id.is_none()
        && (crate::game_loop::skills::abnormal::is_movement_disabled(world, effected)
            || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, effected))
    {
        return;
    }
    let Some(pos) = maybe_position(world, effected) else {
        return;
    };
    let radians = match effector.and_then(|e| maybe_position(world, e)) {
        Some(src) => f64::from(pos.y - src.y).atan2(f64::from(pos.x - src.x)),
        None => (f64::from(pos.heading) / 182.044_444_444).to_radians(),
    };
    let dest_x = (f64::from(pos.x) + FEAR_RANGE * radians.cos()).to_i32();
    let dest_y = (f64::from(pos.y) + FEAR_RANGE * radians.sin()).to_i32();
    let (vx, vy, vz) = world
        .geo_of(effected)
        .get_valid_location(pos.x, pos.y, pos.z, dest_x, dest_y, pos.z);

    // A player goes through the move intention, which answers sitting, stun,
    // cast, swing and root itself.
    if let Some(client_id) = client_id {
        crate::game_loop::space::position::requests::on_intention_move_to(
            world,
            client_id,
            effected,
            (vx, vy, vz),
        );
    } else {
        crate::game_loop::npc::ai::set_move_to_intention(world, effected, vx, vy, vz);
    }
}

/// Run once the buff is on, so a resisted or out-stacked skill starts nothing;
/// buffs restored or stolen start again.
fn passive_start(world: &mut World, npc_oid: i32) {
    let was_active = world
        .objects
        .get_component::<data::model::npc::NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention == data::model::npc::NpcIntention::Active);
    npc::ai::hate::clear_target(world, npc_oid);
    npc::ai::set_active(world, npc_oid);
    if !was_active {
        npc::ai::stop_npc(world, npc_oid);
    }
}

pub(crate) fn start_effects(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use data::model::punishment::PunishmentType;
    use data::model::skill::effects::SkillEffect;
    let is_player = world
        .objects
        .has_component::<data::model::Player>(&target_oid);
    for effect in &skill.effects {
        match effect {
            SkillEffect::BlockActions { .. } => apply_block_actions_interrupt(world, target_oid),
            SkillEffect::Root => root_start(world, target_oid),
            // Raid bosses are immune to the cast abort.
            SkillEffect::Mute => {
                if !npc::is_raid_npc(world, target_oid) {
                    crate::game_loop::skills::cast::abort_all_skill_casters(world, target_oid);
                }
            }
            SkillEffect::PhysicalDamageMute => {
                crate::game_loop::combat::abort_attack(world, target_oid);
            }
            SkillEffect::Fear { .. } if fear_can_start(world, target_oid) => {
                fear_action(world, Some(caster_oid), target_oid);
            }
            SkillEffect::FakeDeath { .. } => fake_death(world, target_oid),
            SkillEffect::Passive
                if !is_player
                    && !npc::is_raid_npc(world, target_oid)
                    && world
                        .objects
                        .get_component::<data::model::npc::Npc>(&target_oid)
                        .is_some_and(|n| n.attackable(&world.data)) =>
            {
                passive_start(world, target_oid);
            }
            SkillEffect::Betray => super::summoning::betray(world, caster_oid, target_oid),
            SkillEffect::Transform { transformation_id }
                if !world
                    .objects
                    .has_component::<data::model::door::Door>(&target_oid) =>
            {
                crate::game_loop::admin::transforms::apply_transform_state(
                    world,
                    target_oid,
                    *transformation_id,
                    true,
                );
            }
            SkillEffect::ChangeBody { templates }
                if !world
                    .objects
                    .has_component::<data::model::door::Door>(&target_oid) =>
            {
                let roll = world.roll(100);
                if let Some(&(id, ..)) = templates
                    .iter()
                    .find(|&&(_, min, max)| max > roll && roll >= min)
                {
                    crate::game_loop::admin::transforms::apply_transform_state(
                        world, target_oid, id, false,
                    );
                }
            }
            SkillEffect::BlockChat if is_player => super::start_bot_report_punishment(
                world,
                target_oid,
                PunishmentType::ChatBan,
                "Chat banned bot report",
            ),
            SkillEffect::BlockParty if is_player => super::start_bot_report_punishment(
                world,
                target_oid,
                PunishmentType::PartyBan,
                "Party banned by bot report",
            ),
            SkillEffect::BlockAction { blocked_actions } if is_player => {
                use crate::game_loop::moderation::bot_report;
                for (id, ptype) in [
                    (bot_report::PARTY_ACTION_BLOCK_ID, PunishmentType::PartyBan),
                    (bot_report::CHAT_BLOCK_ID, PunishmentType::ChatBan),
                ] {
                    if blocked_actions.contains(&id) {
                        super::start_bot_report_punishment(
                            world,
                            target_oid,
                            ptype,
                            "block action debuff",
                        );
                    }
                }
            }
            SkillEffect::PvpFlag if is_player => {
                crate::game_loop::combat::pvp::update_pvp_flag(world, target_oid, 1);
            }
            SkillEffect::DisableTargeting => disable_targeting_start(world, target_oid),
            SkillEffect::Untargetable if is_player => untargetable_start(world, target_oid),
            SkillEffect::AbnormalShield { times } => world.objects.add_components(
                &target_oid,
                data::model::components::combat::AbnormalShieldBlocks(*times),
            ),
            SkillEffect::Distrust => distrust_start(world, caster_oid, target_oid),
            SkillEffect::Compelling => compelling_start(world, caster_oid, target_oid),
            SkillEffect::DisableSkill { skill_ids } => {
                crate::game_loop::skills::cast::disable_known_skills(world, target_oid, skill_ids);
            }
            SkillEffect::Hide => hide_start(world, target_oid),
            SkillEffect::ReplaceSkillBySkill { .. } => {
                crate::game_loop::skills::replace::start(world, target_oid, effect);
            }
            // Only a landed taunt locks: a resisted one would leave a lock no
            // expiry clears.
            SkillEffect::TargetMe => {
                super::aggro::target_me(world, caster_oid, target_oid, skill, None);
            }
            _ => {}
        }
    }
}

pub(crate) fn consume_abnormal_shield(world: &mut World, target_oid: i32) -> bool {
    match world
        .objects
        .get_component_mut::<data::model::components::combat::AbnormalShieldBlocks>(&target_oid)
    {
        Some(blocks) if blocks.0 > 0 => {
            blocks.0 -= 1;
            true
        }
        _ => false,
    }
}

fn root_start(world: &mut World, target_oid: i32) {
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    position::stop_movement(world, target_oid);
}

fn disable_targeting_start(world: &mut World, target_oid: i32) {
    crate::game_loop::combat::target::drop_target_notify(world, target_oid);
    if world
        .objects
        .has_component::<data::model::npc::NpcAi>(&target_oid)
    {
        npc::ai::hate::clear_target(world, target_oid);
    }
    world
        .objects
        .remove_component::<data::model::components::combat::Intent>(&target_oid);
    crate::game_loop::combat::abort_attack(world, target_oid);
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, target_oid);
}

fn untargetable_start(world: &mut World, target_oid: i32) {
    crate::game_loop::combat::target::release_target_holders(world, target_oid);
    npc::ai::hate::release_npc_target_holders(world, target_oid);
}

/// A raid boss is never interrupted (a raid minion is). The abort must send
/// `MagicSkillCanceled`, which alone stops the client animation.
fn apply_block_actions_interrupt(world: &mut World, target_oid: i32) {
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    // Abort the cast before clearing movement: `stop_casting` resumes the
    // stashed move.
    crate::game_loop::skills::cast::abort_all_skill_casters(world, target_oid);
    start_paralyze(world, target_oid);
}

pub(crate) fn block_actions_summon_exit(world: &mut World, summon_oid: i32, effector: i32) {
    let Some(owner) = crate::game_loop::servitor::owner_of(world, summon_oid) else {
        return;
    };
    let effector_alive = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&effector)
        .is_some_and(|v| !v.dead);
    let owner_flagged = crate::game_loop::combat::pvp::flag_of(world, owner) != 0;
    if effector == summon_oid
        || !effector_alive
        || (helpers::is_playable(world, effector) && !owner_flagged)
    {
        return;
    }
    crate::game_loop::servitor::summon_attack(world, summon_oid, effector);
}

/// No raid check of its own.
pub(crate) fn start_paralyze(world: &mut World, target_oid: i32) {
    // The cast before the movement: stopping the cast resumes the stashed move.
    crate::game_loop::skills::cast::abort_cast(world, target_oid);
    crate::game_loop::combat::abort_attack(world, target_oid);
    position::stop_movement(world, target_oid);
    crate::game_loop::combat::on_action_blocked(world, target_oid);
}

pub(crate) fn casting_resists_abnormal(
    world: &World,
    target_oid: i32,
    abnormal_type: &str,
) -> bool {
    if abnormal_type.is_empty() {
        return false;
    }
    let Some(casting) = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&target_oid)
    else {
        return false;
    };
    world
        .data
        .skill_data
        .get(casting.0.skill_id, casting.0.skill_level)
        .is_some_and(|s| {
            s.abnormal_resists
                .iter()
                .any(|t| t.eq_ignore_ascii_case(abnormal_type))
        })
}

const SIEGE_HEADQUARTERS_NPC: i32 = 35062;

pub(crate) fn bluff(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    // A minion inherits its master's raid immunity.
    if npc::npc_id_of(world, target_oid) == Some(SIEGE_HEADQUARTERS_NPC)
        || npc::is_raid_npc(world, target_oid)
        || crate::game_loop::npc::minions::is_raid_minion(world, target_oid)
    {
        return;
    }
    let Some(caster_heading) = world
        .objects
        .get_component::<data::model::components::space::Position>(&caster_oid)
        .map(|p| p.heading)
    else {
        return;
    };
    let target_heading = world
        .objects
        .get_component::<data::model::components::space::Position>(&target_oid)
        .map_or(0, |p| p.heading);
    for pkt in [
        server_packets::start_rotation(target_oid, target_heading, 1, 65535),
        server_packets::stop_rotation(target_oid, caster_heading, 65535),
    ] {
        broadcast::broadcast_from(world, target_oid, &pkt);
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::components::space::Position>(&target_oid)
    {
        p.heading = caster_heading;
    }
}

pub(crate) fn fake_death(world: &mut World, target_oid: i32) {
    if helpers::client_for_player(world, target_oid).is_none() {
        return;
    }
    crate::game_loop::combat::clear_player_ai(world, target_oid);
    start_paralyze(world, target_oid);
    crate::game_loop::character::sit_stand::broadcast_wait_type(
        world,
        target_oid,
        server_packets::wait_type::START_FAKEDEATH,
    );
    if world.cfg.character.fake_death_untarget
        && let Some(region) = crate::game_loop::space::position::region_cell_of(world, target_oid)
    {
        crate::game_loop::combat::target::release_target_holders_around(world, target_oid, region);
        npc::ai::hate::release_npc_target_holders(world, target_oid);
    }
}

pub(crate) fn skill_turning(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
    static_chance: bool,
) {
    let is_raid = npc::is_raid_npc(world, target_oid);
    if caster_oid == target_oid || is_raid {
        return;
    }
    let passes = if static_chance {
        confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
    } else {
        world.roll(100) < chance
    };
    if passes {
        crate::game_loop::skills::cast::break_cast(world, target_oid);
    }
}

/// A 1-in-14 chance. Only `STUN` is removed (not sleep or paralyze), and a stun
/// doubled by Skill Mastery only once back within its normal time.
pub(crate) fn try_break_stun(world: &mut World, object_id: i32) {
    if !world.cfg.character.alt_game_stun_break {
        return;
    }
    if crate::game_loop::skills::abnormal::flags_of(world, object_id)
        & data::model::skill::effect_flag::BLOCK_ACTIONS
        == 0
    {
        return;
    }
    if world.roll(14) != 0 {
        return;
    }
    let now = world.tick;
    let breakable = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&object_id)
        .is_some_and(|b| {
            b.0.iter().any(|buff| {
                buff.abnormal_type.eq_ignore_ascii_case("STUN")
                    && (buff.expires_at_tick == u64::MAX
                        || world
                            .data
                            .skill_data
                            .get(buff.skill_id, buff.skill_level)
                            .is_some_and(|skill| {
                                // Remaining seconds, rounded up.
                                let left = buff
                                    .expires_at_tick
                                    .saturating_sub(now)
                                    .div_ceil(data::model::ticks::ms_to_ticks(1000u64));
                                left <= skill.abnormal_time.to_u64()
                            }))
            })
        });
    if !breakable {
        return;
    }
    expire_buffs_where(world, object_id, |_, buff| {
        buff.abnormal_type.eq_ignore_ascii_case("STUN")
    });
}

pub(crate) fn try_break_real_target(world: &mut World, object_id: i32) {
    if world.roll(100) > 3 {
        return;
    }
    expire_buffs_where(world, object_id, |_, buff| {
        buff.abnormal_type.eq_ignore_ascii_case("REAL_TARGET")
    });
}

pub(crate) fn fly_creature_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) {
    world
        .objects
        .remove_component::<data::model::components::combat::Intent>(&object_id);
    fly_to(world, object_id, dest, fly_type, timing);
}

fn fly_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) {
    position::slide_to_timed(world, object_id, dest, fly_type, timing);
    if let Some(at) = maybe_position(world, object_id) {
        broadcast::broadcast_including_self(
            world,
            object_id,
            &server_packets::validate_location(object_id, at.x, at.y, at.z, at.heading),
        );
    }
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
}

/// A knock-down holds its victim until the debuff ends; an instant push
/// releases after `max(300, delay + animationSpeed + 200)` ms.
pub(crate) fn knock_back(
    world: &mut World,
    effector_oid: i32,
    effected_oid: i32,
    distance: i32,
    knock_down: bool,
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) {
    use data::model::components::combat::KnockbackLock;
    if world
        .objects
        .get_component::<KnockbackLock>(&effected_oid)
        .is_some_and(|l| l.until_tick > world.tick)
        || (!knock_down && held_by_knock_down(world, effected_oid))
    {
        return;
    }
    if raid_or_town_npc(world, effected_oid)
        || world
            .objects
            .has_component::<data::model::components::combat::Immobilized>(&effected_oid)
        || crate::game_loop::combat::damage_message::is_invul(world, effected_oid)
    {
        return;
    }
    let Some((from, at)) = position::positions_of(world, effector_oid, effected_oid) else {
        return;
    };
    let radians = f64::from(at.y - from.y).atan2(f64::from(at.x - from.x));
    let x = (f64::from(at.x) + f64::from(distance) * radians.cos()).to_i32();
    let y = (f64::from(at.y) + f64::from(distance) * radians.sin()).to_i32();
    let dest = world
        .geo_of(effected_oid)
        .get_valid_location(at.x, at.y, at.z, x, y, at.z);
    if knock_down {
        let heading = data::model::movement::calculate_heading(
            f64::from(from.x - at.x),
            f64::from(from.y - at.y),
        );
        position::set_position_heading(world, effected_oid, (at.x, at.y, at.z), heading);
    }
    fly_creature_to(world, effected_oid, dest, fly_type, timing);
    crate::game_loop::skills::alter::offer_chain_skill(
        world,
        effected_oid,
        crate::game_loop::skills::alter::knock_back_chain_skill,
        3,
    );
    if !knock_down {
        let unlock_ms = (timing.delay + timing.animation_speed + 200).max(300);
        world.objects.add_components(
            &effected_oid,
            KnockbackLock {
                until_tick: world.tick + data::model::ticks::ms_to_ticks(unlock_ms),
            },
        );
    }
}

/// A victim on the effector's own x/y stays where it is.
pub(crate) fn fly_away(world: &mut World, effector_oid: i32, effected_oid: i32, radius: i32) {
    let Some((from, at)) = position::positions_of(world, effector_oid, effected_oid) else {
        return;
    };
    let (dx, dy) = (f64::from(from.x - at.x), f64::from(from.y - at.y));
    let distance = from.distance_2d(&at);
    if distance == 0.0 {
        return;
    }
    let collision = |oid: i32| {
        crate::game_loop::combat::combatant(world, oid).map_or(0.0, |c| c.collision_radius)
    };
    let n_radius = collision(effector_oid) + collision(effected_oid) + f64::from(radius);
    let x = (f64::from(from.x) - n_radius * (dx / distance)).to_i32();
    let y = (f64::from(from.y) - n_radius * (dy / distance)).to_i32();
    let dest = world
        .geo_of(effected_oid)
        .get_valid_location(at.x, at.y, at.z, x, y, from.z);
    fly_to(
        world,
        effected_oid,
        dest,
        data::enums::FlyType::ThrowUp,
        data::model::skill::effects::FlyTiming::default(),
    );
}

fn raid_or_town_npc(world: &World, oid: i32) -> bool {
    npc::is_raid_npc(world, oid)
        || (!npc::is_summon(world, oid)
            && npc::npc_template(world, oid).is_some_and(|t| !t.is_attackable_class()))
}

/// The packet carries the landing z, and the victim's intention is left alone.
pub(crate) fn pull_back(
    world: &mut World,
    effector_oid: i32,
    effected_oid: i32,
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) {
    if raid_or_town_npc(world, effected_oid)
        || crate::game_loop::skills::abnormal::is_debuff_blocked(world, effected_oid)
    {
        return;
    }
    let Some((to, at)) = position::positions_of(world, effector_oid, effected_oid) else {
        return;
    };
    if !world
        .geo_of(effected_oid)
        .can_move_to_target(at.x, at.y, at.z, to.x, to.y, to.z)
    {
        return;
    }
    let dest = (to.x, to.y, world.geo.get_height(to.x, to.y, to.z + 20));
    position::slide_to_timed(world, effected_oid, dest, fly_type, timing);
    if let Some(at) = maybe_position(world, effected_oid) {
        broadcast::broadcast_to_others(
            world,
            effected_oid,
            &server_packets::validate_location(effected_oid, at.x, at.y, at.z, at.heading),
        );
    }
    crate::game_loop::space::zones::revalidate_zone(world, effected_oid, true);
}

pub(crate) fn held_by_knock_down(world: &World, oid: i32) -> bool {
    super::buffs_snapshot(world, oid, |b| Some((b.skill_id, b.skill_level)))
        .into_iter()
        .any(|(id, level)| knocks_down(world, id, level))
}

pub(super) fn knocks_down(world: &World, skill_id: i32, level: i32) -> bool {
    use data::model::skill::effects::SkillEffect::KnockBack;
    crate::game_loop::skills::has_effect(
        world,
        skill_id,
        level,
        |e| matches!(e, KnockBack { knock_down, .. } if *knock_down),
    )
}

pub(crate) fn hide_start(world: &mut World, oid: i32) {
    use data::model::components::combat::TargetRef;
    if !world.objects.has_component::<data::model::Player>(&oid) {
        return;
    }
    // Read before `setInvisible`, which drops the players' selections.
    let watchers: Vec<i32> = crate::game_loop::space::visibility::visible_creatures(world, oid)
        .into_iter()
        .filter(|&c| {
            world
                .objects
                .get_component::<TargetRef>(&c)
                .is_some_and(|t| t.0 == Some(oid))
                || world
                    .objects
                    .get_component::<data::model::npc::NpcAi>(&c)
                    .is_some_and(|ai| ai.target == oid)
        })
        .collect();
    crate::game_loop::space::visibility::set_invisible(world, oid, true);
    for watcher in watchers {
        if world
            .objects
            .has_component::<data::model::npc::AggroList>(&watcher)
        {
            crate::game_loop::ai::go_calm(world, watcher);
        }
        if let Some(ai) = world
            .objects
            .get_component_mut::<data::model::npc::NpcAi>(&watcher)
            && ai.target == oid
        {
            ai.target = 0;
        }
        crate::game_loop::combat::abort_attack(world, watcher);
        crate::game_loop::skills::cast::abort_cast_when_untargeted(world, watcher);
        world
            .objects
            .remove_component::<data::model::components::combat::Intent>(&watcher);
    }
    super::refresh_abnormal_visuals(world, oid);
}

pub(crate) fn hide_exit(world: &mut World, oid: i32) {
    if !world.objects.has_component::<data::model::Player>(&oid)
        || crate::game_loop::space::observation::is_observing(world, oid)
        || crate::game_loop::olympiad::is_observing(world, oid)
    {
        return;
    }
    crate::game_loop::space::visibility::set_invisible(world, oid, false);
}

pub(crate) fn detection(world: &mut World, caster_oid: i32, target_oid: i32) {
    use data::model::Player;
    let (Some(me), Some(them)) = (
        world.objects.get_component::<Player>(&caster_oid),
        world.objects.get_component::<Player>(&target_oid),
    ) else {
        return;
    };
    let (my_clan, my_ally, their_clan, their_ally) =
        (me.clan_id, me.ally_id, them.clan_id, them.ally_id);
    let invisible = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&target_oid)
        .is_some_and(|f| f.hidden);
    if !invisible
        || crate::game_loop::party::same_party(world, caster_oid, target_oid)
        || (my_clan > 0 && my_clan == their_clan)
        || (my_ally > 0 && my_ally == their_ally)
    {
        return;
    }
    expire_buffs_where(world, target_oid, |_, buff| buff.abnormal_type == "HIDE");
}

/// A blink is refused under an escape block.
pub(crate) fn blink(
    world: &mut World,
    effected_oid: i32,
    angle: i32,
    range: i32,
    fly_type: data::enums::FlyType,
    timing: data::model::skill::effects::FlyTiming,
) {
    if crate::game_loop::skills::abnormal::cannot_escape(world, effected_oid) {
        return;
    }
    let Some(at) = maybe_position(world, effected_oid) else {
        return;
    };
    let (x, y, z) = position::heading_offset(
        &at,
        at.heading,
        f64::from(angle).to_radians(),
        f64::from(range),
    );
    let dest = world
        .geo_of(effected_oid)
        .get_valid_location(at.x, at.y, at.z, x, y, z);
    fly_creature_to(world, effected_oid, dest, fly_type, timing);
}

pub(crate) fn compelling_start(world: &mut World, caster_oid: i32, target_oid: i32) {
    let attackable = npc::npc_template(world, target_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    if npc::is_raid_npc(world, target_oid)
        || !(helpers::is_playable(world, target_oid) || attackable)
    {
        return;
    }
    let Some((_, dest)) = position::positions_of(world, target_oid, caster_oid) else {
        return;
    };
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        crate::game_loop::client::actions::set_running(world, target_oid, true);
        crate::game_loop::space::position::requests::on_intention_move_to(
            world,
            client_id,
            target_oid,
            (dest.x, dest.y, dest.z),
        );
    } else {
        npc::ai::set_running(world, target_oid);
        npc::ai::set_move_to_intention(world, target_oid, dest.x, dest.y, dest.z);
    }
}
