use super::check_skill_reuse;
use super::in_cast_range;
use super::known_skill_level;
use super::resolve_cast_target;
use super::start_casting;
use super::target_state;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use data::model::components;

use crate::game_loop::space::position;
use data::model::Player;

use crate::game_loop::world::World;
use data::model::skill::target::OperateType;
use data::model::skill::target::TargetType;
use network::client_packets as cp;
use network::server_packets;
const HAIR_ACCESSORY_SET: i32 = 17192;

pub(crate) fn handle_request_magic_skill_use(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestMagicSkillUse::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // A form that cannot use weapon stats casts only its transform skills. This
    // gate is the packet's own: the queued replay and the ground packet skip
    // it.
    let transform_refuses = crate::game_loop::admin::transforms::current_form(world, object_id)
        .is_some_and(|t| !t.kind.weapon_overrides_base())
        && !crate::game_loop::admin::transforms::transform_skill_ids(world, object_id)
            .is_some_and(|ids| ids.contains(&pkt.magic_id));
    let packet_refuses = known_skill_level(world, object_id, pkt.magic_id)
        .or(
            (pkt.magic_id == HAIR_ACCESSORY_SET || (1566..=1569).contains(&pkt.magic_id))
                .then_some(1),
        )
        .and_then(|level| world.data.skill_data.get(pkt.magic_id, level))
        .is_none_or(|s| s.block_action_use_skill)
        || crate::game_loop::space::airships::in_air_ship(world, object_id);
    if !packet_refuses {
        if transform_refuses {
            helpers::send_action_failed(world, client_id);
            return;
        }
        // Before `use_magic`, so a refused cast still ends spawn protection.
        crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);
    }
    use_magic(
        world,
        client_id,
        object_id,
        pkt.magic_id,
        pkt.ctrl_pressed,
        pkt.shift_pressed,
    );
}

pub(crate) fn op_exist_npc_around(
    world: &World,
    caster_oid: i32,
    cond: &data::model::skill::condition::OpExistNpcCondition,
) -> bool {
    let Some(region) = position::region_cell_of(world, caster_oid) else {
        return false;
    };
    let Some(origin) = maybe_position(world, caster_oid) else {
        return false;
    };
    let range = f64::from(cond.range);
    world.npcs_visible_from(region).into_iter().any(|oid| {
        let listed = world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .is_some_and(|n| cond.npc_ids.contains(&n.npc_id));
        listed
            && crate::game_loop::space::distance::within_3d_xyz(
                world, oid, origin.x, origin.y, origin.z, range,
            )
    })
}

pub(crate) fn skill_world_position(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    let ground = world
        .objects
        .get_component::<data::model::components::space::GroundSkillTarget>(&object_id)?;
    Some((ground.x, ground.y, ground.z))
}

/// The aimed position is never cleared, only overwritten.
pub(crate) fn handle_request_magic_skill_use_ground(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some(pkt) = cp::combat::RequestExMagicSkillUseGround::read(ex_body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // An unknown skill is refused before the aimed point is stored or the
    // caster turns.
    let known = known_skill_level(world, object_id, pkt.skill_id)
        .is_some_and(|level| level > 0 && world.data.skill_data.get(pkt.skill_id, level).is_some());
    // A point off the map is not stored.
    if !known || !position::reported::in_world((pkt.x, pkt.y, pkt.z)) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    world.objects.add_components(
        &object_id,
        data::model::components::space::GroundSkillTarget {
            x: pkt.x,
            y: pkt.y,
            z: pkt.z,
        },
    );
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = data::model::movement::calculate_heading(
            f64::from(pkt.x - pos.x),
            f64::from(pkt.y - pos.y),
        );
    }
    if let Some(pos) = maybe_position(world, object_id) {
        broadcast::broadcast_to_others(
            world,
            object_id,
            &server_packets::validate_location(object_id, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    use_magic(
        world,
        client_id,
        object_id,
        pkt.skill_id,
        pkt.ctrl_pressed,
        pkt.shift_pressed,
    );
}

pub(crate) fn karma_forbids_teleport(world: &World, object_id: i32) -> bool {
    !world.cfg.character.alt_karma_player_can_teleport
        && world.comp_is::<Player>(object_id, |p| p.reputation < 0)
}

pub(crate) fn attached_skill(
    world: &World,
    object_id: i32,
    skill: &data::model::skill::Skill,
) -> Option<data::model::skill::Skill> {
    if skill.attach_toggle_group_id <= 0 || skill.attach_skills.is_empty() {
        return None;
    }
    let buffs = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&object_id)?;
    let toggle = buffs.0.iter().find(|b| {
        world
            .data
            .skill_data
            .get(b.skill_id, b.skill_level)
            .is_some_and(|s| s.toggle_group_id == skill.attach_toggle_group_id)
    })?;
    let &(_, attached_id) = skill
        .attach_skills
        .iter()
        .find(|&&(required, _)| required == toggle.skill_id)?;
    let data = &world.data.skill_data;
    let level = data.max_level(attached_id).min(skill.level);
    crate::game_loop::skills::skill_as_known(world, attached_id, level, skill.sub_level)
}

pub(crate) fn use_magic(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    magic_id: i32,
    ctrl: bool,
    shift: bool,
) {
    use_magic_on(world, client_id, object_id, magic_id, ctrl, shift, None);
}

/// Ends in `set_cast_intention`; the cast's own checks run in `do_cast`, at
/// once when in range, otherwise on arrival.
pub(crate) fn use_magic_on(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    magic_id: i32,
    ctrl: bool,
    shift: bool,
    forced_target: Option<i32>,
) {
    use server_packets::sm_ids;

    if helpers::is_dead(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Transient grants are kept apart from the learned book, so both are
    // consulted. The hair accessory toggle (17192) and the class-change skills
    // 1566-1569 are cast at level 1 without being learned.
    let Some(skill_level) = known_skill_level(world, object_id, magic_id)
        .or((magic_id == HAIR_ACCESSORY_SET || (1566..=1569).contains(&magic_id)).then_some(1))
    else {
        helpers::send_action_failed(world, client_id);
        return;
    };
    let sub_level = crate::game_loop::skills::enchant_sub_level(world, object_id, magic_id);
    let Some(skill) =
        crate::game_loop::skills::skill_as_known(world, magic_id, skill_level, sub_level)
    else {
        return;
    };
    if skill.block_action_use_skill {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Under a stance every check below is the variant's; the queue keeps the
    // clicked id, so its replay resolves the variant anew.
    let skill = attached_skill(world, object_id, &skill).unwrap_or(skill);

    if super::reuse::is_disabled_by_state(world, object_id, &skill) {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if crate::game_loop::space::airships::in_air_ship(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THIS_ACTION_IS_PROHIBITED_WHILE_MOUNTED_OR_ON_AN_AIRSHIP,
            &[],
        );
        return;
    }
    if skill.operate_type == OperateType::Passive {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if karma_forbids_teleport(world, object_id) && skill.has_teleport_effect() {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if skill.operate_type == OperateType::Toggle
        && world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.mount_type != 0)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    crate::game_loop::skills::alter::clear_on_use(world, object_id);
    // While fishing every skill is refused, with the message and no
    // `ActionFailed`.
    if crate::game_loop::activities::fishing::is_fishing(world, object_id) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME,
        );
        return;
    }
    if is_observer(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::OBSERVERS_CANNOT_PARTICIPATE,
            &[],
        );
        return;
    }
    if !check_skill_reuse(world, client_id, object_id, &skill) {
        return;
    }
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_CANNOT_MOVE_WHILE_SITTING,
            &[],
        );
        return;
    }
    // Recasting a live toggle switches it off, except a necessary toggle
    // (stances), which stays on.
    if skill.operate_type == OperateType::Toggle {
        let already_on = world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&object_id)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == skill.id));
        if already_on {
            if !skill.necessary_toggle {
                crate::game_loop::skills::effects::handle_buff_expire(world, object_id, skill.id);
            }
            helpers::send_action_failed(world, client_id);
            return;
        }
        if skill.toggle_group_id > 0 {
            let siblings: Vec<i32> = world
                .objects
                .get_component::<data::model::components::skills::Buffs>(&object_id)
                .map_or_default(|b| {
                    b.0.iter()
                        .map(|x| x.skill_id)
                        .filter(|&id| {
                            world
                                .data
                                .skill_data
                                .get(id, 1)
                                .is_some_and(|s| s.toggle_group_id == skill.toggle_group_id)
                        })
                        .collect()
                });
            for sibling in siblings {
                crate::game_loop::skills::effects::handle_buff_expire(world, object_id, sibling);
            }
        }
    } else if !matches!(
        skill.operate_type,
        OperateType::Active | OperateType::Channeling
    ) {
        return;
    }
    // Must not run before the toggle reset.
    if helpers::is_fake_death(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if skill.target_type.resolves_to_nothing()
        || (skill.target_type == TargetType::MyMentor
            && super::target::my_mentor(world, object_id).is_none())
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if skill.target_type == TargetType::Ground
        && !world
            .objects
            .has_component::<data::model::components::space::GroundSkillTarget>(&object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    let Some(caster_pos) = maybe_position(world, object_id) else {
        return;
    };
    let caster_target =
        forced_target.or_else(|| crate::game_loop::combat::target::current(world, object_id));
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let target_oid = match resolve_cast_target(
        world,
        player,
        &caster_pos,
        caster_target,
        &skill,
        ctrl,
        shift,
    ) {
        Ok(oid) => oid,
        Err(crate::game_loop::skills::cast::target::SILENT_REFUSAL) => {
            helpers::send_action_failed(world, client_id);
            return;
        }
        Err(sm_id) => {
            helpers::send_sm_and_action_failed(world, client_id, sm_id, &[]);
            return;
        }
    };

    // The shift-cast range test is centre-to-centre 2D with no collision radii,
    // stricter than the walk gate.
    if shift
        && skill.cast_range > 0
        && target_oid != object_id
        && let Some((tx, ty, _, _)) = target_state(world, target_oid)
    {
        let (dx, dy) = (f64::from(tx - caster_pos.x), f64::from(ty - caster_pos.y));
        if dx * dx + dy * dy > f64::from(skill.cast_range).powi(2) {
            helpers::send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
                &[],
            );
            return;
        }
    }

    if let Err(refusal) =
        crate::game_loop::skills::conditions::check_cast(world, object_id, &skill, target_oid)
    {
        crate::game_loop::skills::conditions::send_refusal(
            world, client_id, object_id, &skill, target_oid, &refusal,
        );
        // A refused cast does not run its `nextAction CAST`, which would skip
        // the conditions.
        if skill.next_action == data::model::skill::NextAction::Attack
            && target_oid != object_id
            && crate::game_loop::combat::target::attackable::is_auto_attackable(
                world, object_id, target_oid,
            )
        {
            crate::game_loop::combat::resume_attack_intent(world, object_id, target_oid);
        }
        return;
    }

    // MP is checked only after queueing, so a low-MP click still queues.
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if mid_swing
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        world.objects.add_components(
            &object_id,
            components::combat::QueuedAction::Skill {
                skill_id: magic_id,
                ctrl,
                shift,
            },
        );
        helpers::send_action_failed(world, client_id);
        return;
    }

    set_cast_intention(world, client_id, object_id, &skill, target_oid, ctrl, shift);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn set_cast_intention(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    if skill.is_bad()
        && (world.objects.has_component::<Player>(&target_oid)
            || world
                .objects
                .has_component::<data::model::components::summons::ServitorOf>(&target_oid))
        && (crate::game_loop::combat::pvp::protection_blessing_blocks(world, object_id, target_oid)
            || crate::game_loop::combat::pvp::cursed_weapon_blocks(
                world, object_id, target_oid, true,
            ))
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET,
            &[],
        );
        return;
    }

    if let Some(attack_end_tick) = world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .map(|st| st.attack_end_tick)
        .filter(|&end| end > world.tick)
    {
        world.scheduler.schedule(
            attack_end_tick,
            crate::game_loop::scheduler::ScheduledTask::CastTask {
                object_id,
                skill_id: skill.id,
                skill_level: skill.level,
                skill_sub_level: skill.sub_level,
                target_object_id: target_oid,
                ctrl,
                shift,
            },
        );
        return;
    }
    change_intention_to_cast(world, client_id, object_id, skill, target_oid, ctrl, shift);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_cast_task(
    world: &mut World,
    object_id: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    let Some(skill) =
        crate::game_loop::skills::skill_as_known(world, skill_id, skill_level, skill_sub_level)
    else {
        return;
    };
    crate::game_loop::combat::attack::abort_attack(world, object_id);
    change_intention_to_cast(world, client_id, object_id, &skill, target_oid, ctrl, shift);
}

#[allow(clippy::too_many_arguments)]
fn change_intention_to_cast(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    world
        .objects
        .remove_component::<components::combat::CastTargetLastSeen>(&object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    crate::game_loop::social::couple_action::on_intention(world, object_id, true);

    let Some(caster_pos) = maybe_position(world, object_id) else {
        return;
    };
    // The range includes both collision radii.
    let out_of_range = skill.cast_range > 0
        && target_oid != object_id
        && !in_cast_range(
            world,
            object_id,
            &caster_pos,
            target_oid,
            skill.cast_range,
            false,
        );

    if !out_of_range
        && skill.target_type != TargetType::Ground
        && skill.is_bad()
        && skill.affect_range > 0
        && !crate::game_loop::combat::cast_target_reachable(world, object_id, target_oid)
    {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
        world
            .objects
            .remove_component::<data::model::components::combat::AiTarget>(&object_id);
        return;
    }

    if out_of_range {
        crate::game_loop::combat::stop_follow(world, object_id);
        world.objects.add_components(
            &object_id,
            components::combat::Intent(data::model::PlayerIntent::Cast {
                skill_id: skill.id,
                skill_level: skill.level,
                skill_sub_level: skill.sub_level,
                ctrl,
                shift,
                target_object_id: target_oid,
            }),
        );
        crate::game_loop::combat::player_cast_think(world, object_id);
        return;
    }

    do_cast(world, client_id, object_id, skill, target_oid, ctrl, shift);
}

/// Re-checks and refuses on its own; `use_magic` does not run again for a
/// walk's arrival or a `nextAction CAST`.
pub(crate) fn do_cast(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    let Some(target_oid) = cast_skill(world, client_id, object_id, skill, target_oid, ctrl, shift)
    else {
        helpers::send_action_failed(world, client_id);
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
        return;
    };
    if skill.operate_type == OperateType::Toggle {
        // A toggle is never launched: it goes straight to the trigger cast.
        super::trigger::trigger_cast_at_own_target(world, object_id, target_oid, skill.clone());
        // A toggle never finishes casting, so the trigger ends the intention:
        // resume the saved one, or go idle for an offensive toggle or a saved
        // cast.
        let ends_intention = skill.is_bad()
            || matches!(
                world
                    .objects
                    .get_component::<components::combat::Intent>(&object_id),
                Some(components::combat::Intent(
                    data::model::PlayerIntent::Cast { .. }
                ))
            );
        if ends_intention {
            crate::game_loop::combat::set_player_idle_intention(world, object_id);
        }
        return;
    }
    crate::game_loop::combat::stop_follow(world, object_id);
    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(
            data::model::PlayerIntent::Cast { .. }
        ))
    ) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
    }
    start_casting(world, client_id, object_id, skill, target_oid);
    if let Some(cast) = world
        .objects
        .get_component_mut::<components::combat::Casting>(&object_id)
    {
        cast.0.shift = shift;
    }
}

fn cast_skill(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) -> Option<i32> {
    use server_packets::sm_ids;

    if olympiad_held_back(world, object_id, target_oid, skill) {
        return None;
    }

    if super::reuse::is_skill_disabled(world, object_id, skill)
        || (skill.fly.is_some()
            && crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id))
    {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    if crate::game_loop::skills::effects::skill_use_blocked(world, object_id, skill) {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    if world
        .objects
        .has_component::<components::combat::Casting>(&object_id)
    {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    // The consume is rate-scaled, the initial consume is not.
    let scaled_mp_consume =
        crate::game_loop::skills::effects::mp_consume_for(world, object_id, skill);
    let v = world
        .objects
        .get_component::<components::stats::Vitals>(&object_id)?;
    if v.cur_mp < f64::from(skill.mp_initial_consume + scaled_mp_consume) {
        helpers::send_sm_and_action_failed(world, client_id, sm_ids::NOT_ENOUGH_MP, &[]);
        return None;
    }
    if v.cur_hp <= f64::from(skill.hp_consume) {
        helpers::send_sm_and_action_failed(world, client_id, sm_ids::NOT_ENOUGH_HP, &[]);
        return None;
    }
    if crate::game_loop::skills::abnormal::is_muted_for(world, object_id, skill) {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    // With a `useWeaponSkillsOnly` weapon a non-GM casts only its NORMAL item
    // skills; a weapon with no skills at all does not gate.
    let rhand = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&object_id)
        .map_or(0, |inv| {
            inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand)
        });
    if rhand != 0
        && world.data.item_data.uses_weapon_skills_only(rhand)
        && !world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data))
        && let Some(weapon) = world.data.item_data.get(rhand)
        && !(weapon.item_skills.is_empty() && weapon.typed_skills.is_empty())
        && !weapon.item_skills.iter().any(|&(id, _)| id == skill.id)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_WEAPON_CANNOT_USE_ANY_OTHER_SKILL_EXCEPT_THE_WEAPON_S_SKILL,
        );
        return None;
    }
    if skill.item_consume_id > 0 && skill.item_consume_count > 0 {
        let have = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&object_id)
            .map_or(0, |inv| inv.count_of(skill.item_consume_id));
        if have < i64::from(skill.item_consume_count) {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THERE_ARE_NOT_ENOUGH_NECESSARY_ITEMS_TO_USE_THE_SKILL,
            );
            return None;
        }
    }
    if is_observer(world, object_id)
        || refused_blocked_in_olympiad(world, client_id, object_id, skill)
        || refused_in_sayune_zone(world, client_id, object_id)
        || refused_on_air_ship(world, client_id, object_id, skill)
        || refused_for_fame_or_clan_reputation(world, client_id, object_id, skill)
        || refused_on_event(world, client_id, object_id, skill)
    {
        return None;
    }

    let (Some(player), Some(caster_pos)) = (
        world.objects.get_component::<Player>(&object_id),
        maybe_position(world, object_id),
    ) else {
        return None;
    };
    let Ok(target_oid) = resolve_cast_target(
        world,
        player,
        &caster_pos,
        Some(target_oid),
        skill,
        ctrl,
        shift,
    ) else {
        return None;
    };
    if skill.effect_point > 0
        && !ctrl
        && crate::game_loop::npc::npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_monster)
        && !crate::game_loop::npc::fake_player::is_fake(world, target_oid)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return None;
    }
    let out_of_range = skill.cast_range > 0
        && target_oid != object_id
        && !in_cast_range(
            world,
            object_id,
            &caster_pos,
            target_oid,
            skill.cast_range,
            false,
        );
    (!out_of_range).then_some(target_oid)
}

fn is_observer(world: &World, object_id: i32) -> bool {
    crate::game_loop::space::observation::is_observing(world, object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id)
}

fn refused_for_fame_or_clan_reputation(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    use server_packets::sm_ids;
    let Some(player) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
    else {
        return false;
    };
    let refusal = if player.fame < skill.fame_point_consume {
        Some(sm_ids::YOU_DON_T_HAVE_ENOUGH_CLAN_REPUTATION_POINTS_TO_DO_THAT)
    } else if skill.clan_rep_consume > 0
        && world
            .clans
            .get(&player.clan_id)
            .is_none_or(|c| c.reputation_score < skill.clan_rep_consume)
    {
        Some(sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW)
    } else {
        None
    };
    let Some(sm) = refusal else {
        return false;
    };
    helpers::send_sm_bare_to_client(world, client_id, sm);
    true
}

fn olympiad_held_back(
    world: &World,
    object_id: i32,
    target: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    skill.is_bad()
        && crate::game_loop::olympiad::in_match(world, object_id)
        && crate::game_loop::olympiad::matches::is_held_back(world, object_id)
        && crate::game_loop::npc::npc_id_of(world, target)
            != Some(crate::game_loop::olympiad::stadium::OLYMPIAD_BUFFER)
}

fn refused_blocked_in_olympiad(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    if !skill.blocked_in_olympiad || !crate::game_loop::olympiad::in_match(world, object_id) {
        return false;
    }
    helpers::send_sm_bare_to_client(
        world,
        client_id,
        server_packets::sm_ids::YOU_CANNOT_USE_THAT_SKILL_IN_A_OLYMPIAD_MATCH,
    );
    true
}

pub(crate) fn refused_on_air_ship(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    let refuels = skill.effects.iter().any(|e| {
        matches!(
            e,
            data::model::skill::effects::SkillEffect::RefuelAirship { .. }
        )
    });
    if refuels || !crate::game_loop::space::airships::in_air_ship(world, object_id) {
        return false;
    }
    helpers::send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            server_packets::sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[skill.name_param()],
        ),
    );
    true
}

pub(crate) fn refused_on_event(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    if !skill.has_teleport_effect() || !crate::game_loop::events::tvt::is_on_event(world, object_id)
    {
        return false;
    }
    helpers::send_message(
        world,
        client_id,
        &format!("You cannot use {} while attending an event.", skill.name),
    );
    true
}

fn refused_in_sayune_zone(world: &World, client_id: u32, object_id: i32) -> bool {
    if !crate::game_loop::space::sayune::in_sayune_zone(world, object_id) {
        return false;
    }
    helpers::send_sm_bare_to_client(
        world,
        client_id,
        server_packets::sm_ids::YOU_CANNOT_USE_SKILLS_IN_THE_CORRESPONDING_REGION,
    );
    true
}
