//! The templates' `<stats>`, `<defense>`, `<magicDefense>` and `<levels>`
//! blocks are not applied: no template that can be entered carries them.

use super::mounts::ride_target;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::skills::{SkillBook, TransformGrantedSkills};
use data::model::components::space::Collision;

pub(super) fn admin_transform(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use network::server_packets::sm_ids;
    let Some(target) = crate::game_loop::combat::target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // The sitting check is on the GM; the transformed, water and mounted checks
    // are on the target.
    if crate::game_loop::character::sit_stand::is_sitting(world, object_id) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TRANSFORM_WHILE_SITTING);
        return;
    }
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.transform_id != 0)
    {
        if args.is_empty() {
            remove_transform(world, target);
        } else {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
            );
        }
        return;
    }
    // "In water" here means the drowning timer is running, not merely standing
    // in a water zone.
    if crate::game_loop::space::water::is_drowning_task_active(world, target) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER,
        );
        return;
    }
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET,
        );
        return;
    }
    let transform_id = match args {
        [id] if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => id.parse::<i32>().ok(),
        _ => None,
    };
    let Some(transform_id) = transform_id else {
        send_message(world, client_id, "Usage: //transform <id>");
        return;
    };
    if world.data.transforms.get(transform_id).is_none() {
        crate::game_loop::helpers::send_text(
            world,
            target,
            &format!("Unknown transformation ID: {transform_id}"),
        );
        return;
    }
    apply_transform(world, target, transform_id);
}

pub(super) fn admin_untransform(world: &mut World, client_id: u32, object_id: i32) {
    let target = crate::game_loop::combat::target::current(world, object_id).unwrap_or(object_id);
    if world
        .objects
        .get_component::<Player>(&target)
        .is_none_or(|p| p.transform_id == 0)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::INVALID_TARGET,
        );
        return;
    }
    stop_transformation(world, target);
}

pub(super) fn admin_ride_transform(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    transform_id: i32,
) {
    let target = ride_target(world, object_id);
    if super::mounts::has_mount_or_summon(world, target) {
        send_message(world, client_id, "Target already have a summon.");
        return;
    }
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.transform_id != 0)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
        );
        return;
    }
    if world.data.transforms.get(transform_id).is_none() {
        send_message(world, client_id, "Transform data missing.");
        return;
    }
    apply_transform(world, target, transform_id);
}

pub(super) fn admin_dismount_or_untransform(world: &mut World, object_id: i32) {
    let target = ride_target(world, object_id);
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| matches!(p.transform_id, 106 | 20001))
    {
        remove_transform(world, target);
    } else {
        super::mounts::dismount(world, target);
    }
}

pub(crate) fn apply_transform(world: &mut World, target: i32, transform_id: i32) {
    apply_transform_state(world, target, transform_id, true);
    broadcast_transform(world, target);
    // The packets above reach the model being replaced, so the visual list must
    // be sent again a tick later.
    crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
}

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct TransformSkillsWithheld;

pub(crate) fn apply_transform_state(
    world: &mut World,
    target: i32,
    transform_id: i32,
    add_skills: bool,
) {
    let (is_female, level) = world
        .objects
        .get_component::<Player>(&target)
        .map_or((false, 1), |p| (p.is_female, p.level));
    let Some(tf) = world.data.transforms.get(transform_id) else {
        return;
    };
    let x = world
        .objects
        .get_component::<data::model::components::space::Position>(&target)
        .map_or(0, |p| p.x);
    if (tf.flying && x > GRACIA_MAX_X)
        || (tf.riding
            && !world.cfg.feature.allow_ride_mounts_during_siege
            && super::mounts::in_active_siege(world, target))
    {
        return;
    }
    let display_id = if tf.visual { tf.display_id } else { 0 };
    if crate::game_loop::servitor::owner_of(world, target).is_some() {
        crate::game_loop::combat::abort_attack(world, target);
        crate::game_loop::skills::cast::abort_cast(world, target);
        world.objects.add_components(
            &target,
            data::model::components::summons::SummonTransform {
                transform_id,
                display_id,
            },
        );
        return;
    }
    if let Some(npc_id) = world
        .objects
        .get_component::<data::model::npc::Npc>(&target)
        .map(|n| n.npc_id)
    {
        transform_npc(world, target, npc_id, transform_id, display_id);
        return;
    }
    let flying = tf.flying;
    let tmpl = tf.template(is_female);
    let (radius, height) = (tmpl.collision_radius, tmpl.collision_height);
    let skills: Vec<(i32, i32)> = tmpl.skills_at(level).collect();
    let actions = tmpl.actions.clone();
    let items = tmpl.items.clone();

    crate::game_loop::combat::abort_attack(world, target);
    crate::game_loop::skills::cast::abort_cast(world, target);
    super::mounts::dismount(world, target);

    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.transform_id = transform_id;
        p.transform_display_id = display_id;
        p.transform_flying = flying;
    }
    // Raised so the creature does not drop underground when the model changes.
    raise_by(world, target, height);
    if radius > 0.0 || height > 0.0 {
        world
            .objects
            .add_components(&target, Collision { radius, height });
    }
    if add_skills {
        grant_transform_skills(world, target, &skills);
    } else {
        world
            .objects
            .add_components(&target, TransformSkillsWithheld);
    }
    // Allowed ids form a whitelist and the others a blacklist, which wins when
    // both are present.
    if !items.is_empty()
        && let Some(inv) = world
            .objects
            .get_component_mut::<data::model::inventory::Inventory>(&target)
    {
        use data::model::inventory::InventoryBlockType;
        let (allowed, not_allowed): (Vec<_>, Vec<_>) = items.iter().partition(|(_, a)| *a);
        if !allowed.is_empty() {
            inv.set_block(
                allowed.iter().map(|(id, _)| *id).collect(),
                InventoryBlockType::Whitelist,
            );
        }
        if !not_allowed.is_empty() {
            inv.set_block(
                not_allowed.iter().map(|(id, _)| *id).collect(),
                InventoryBlockType::Blacklist,
            );
        }
    }
    if !actions.is_empty() {
        crate::game_loop::helpers::send_to_player(
            world,
            target,
            network::enter_world::ex_basic_action_list_ids(&actions),
        );
    }
    super::mounts::stop_all_toggles(world, target);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
}

fn raise_by(world: &mut World, oid: i32, height: f64) {
    if let Some(pos) = world
        .objects
        .get_component_mut::<data::model::components::space::Position>(&oid)
    {
        pos.z = (f64::from(pos.z) + height).to_i32();
    }
}

fn transform_npc(
    world: &mut World,
    npc_oid: i32,
    template_id: i32,
    transform_id: i32,
    display_id: i32,
) {
    let Some(t) = world.data.npc_data.get(template_id) else {
        return;
    };
    let (is_female, base_radius, base_height) =
        (t.is_female, t.collision_radius, t.collision_height);
    let Some(tf) = world.data.transforms.get(transform_id) else {
        return;
    };
    let tmpl = tf.template(is_female);
    let (radius, height, flying) = (tmpl.collision_radius, tmpl.collision_height, tf.flying);
    crate::game_loop::combat::abort_attack(world, npc_oid);
    crate::game_loop::skills::cast::abort_cast(world, npc_oid);
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&npc_oid)
    {
        n.transform_id = transform_id;
        n.transform_display_id = display_id;
        n.transform_flying = flying;
    }
    raise_by(world, npc_oid, height);
    world.objects.add_components(
        &npc_oid,
        Collision {
            radius: if radius > 0.0 { radius } else { base_radius },
            height: if height > 0.0 { height } else { base_height },
        },
    );
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, npc_oid);
    crate::game_loop::npc::introduce_npc(world, npc_oid);
    crate::game_loop::npc::object_info::update_abnormal_visual_effects(world, npc_oid);
}

fn untransform_npc(world: &mut World, npc_oid: i32) -> bool {
    let Some(template_id) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .filter(|n| n.transform_id != 0)
        .map(|n| n.npc_id)
    else {
        return false;
    };
    crate::game_loop::combat::abort_attack(world, npc_oid);
    crate::game_loop::skills::cast::abort_cast(world, npc_oid);
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&npc_oid)
    {
        n.transform_id = 0;
        n.transform_display_id = 0;
        n.transform_flying = false;
    }
    if let Some(t) = world.data.npc_data.get(template_id) {
        let collision = Collision {
            radius: t.collision_radius,
            height: t.collision_height,
        };
        world.objects.add_components(&npc_oid, collision);
    }
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, npc_oid);
    crate::game_loop::npc::introduce_npc(world, npc_oid);
    crate::game_loop::npc::ai::on_npc_attacked_think(world, npc_oid);
    true
}

pub(crate) fn transform_id_of(world: &World, oid: i32) -> i32 {
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        return p.transform_id;
    }
    if let Some(s) = world
        .objects
        .get_component::<data::model::components::summons::SummonTransform>(&oid)
    {
        return s.transform_id;
    }
    world
        .objects
        .get_component::<data::model::npc::Npc>(&oid)
        .map_or(0, |n| n.transform_id)
}

pub(crate) fn npc_transformed_template(
    world: &World,
    npc_oid: i32,
    t: &data::npc_data::NpcTemplate,
) -> Option<(data::npc_data::NpcTemplate, Option<f64>)> {
    let transform_id = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|n| n.transform_id)
        .filter(|&id| id != 0)?;
    let tf = world.data.transforms.get(transform_id)?;
    let tmpl = tf.template(t.is_female);
    let mut out = t.clone();
    if let Some(b) = &tmpl.base {
        if let Some(v) = b.p_atk {
            out.base_p_atk = v;
        }
        if let Some(v) = b.m_atk {
            out.base_m_atk = v;
        }
        if let Some(v) = b.attack_speed {
            out.base_p_atk_spd = v;
        }
        if let Some(v) = b.crit_rate {
            out.base_crit_rate = v;
        }
        if let Some(v) = b.attack_range {
            out.base_atk_range = v.to_i32();
        }
        if let Some(v) = b.random_damage {
            out.base_rnd_dam = v.to_i32();
        }
        if let Some(v) = &b.attack_type {
            out.base_attack_type.clone_from(v);
        }
    }
    if !tf.kind.is_stance() {
        if let Some(v) = tmpl.run_spd {
            out.base_run_spd = v;
        }
        if let Some(v) = tmpl.walk_spd {
            out.base_walk_spd = v;
        }
    }
    Some((out, tf.level_mod(t.is_female, t.level)))
}

const GRACIA_MAX_X: i32 = -166_168;

pub(crate) fn on_transform_level_up(world: &mut World, target: i32) {
    let Some((transform_id, is_female, level)) = world
        .objects
        .get_component::<Player>(&target)
        .filter(|p| p.transform_id != 0)
        .map(|p| (p.transform_id, p.is_female, p.level))
    else {
        return;
    };
    if world
        .objects
        .has_component::<TransformSkillsWithheld>(&target)
    {
        return;
    }
    let Some(tf) = world.data.transforms.get(transform_id) else {
        return;
    };
    let rows = tf.template(is_female).additional_skills.clone();
    let book = world.objects.get_component::<SkillBook>(&target);
    let due: Vec<(i32, i32)> = rows
        .into_iter()
        .filter(|&(id, skill_level, min_level)| {
            level >= min_level
                && book.and_then(|b| b.0.get(&id)).copied().unwrap_or(0) < skill_level
        })
        .map(|(id, skill_level, _)| (id, skill_level))
        .collect();
    grant_transform_skills(world, target, &due);
}

pub(crate) fn current_form(
    world: &World,
    object_id: i32,
) -> Option<&data::transform_data::Transform> {
    let id = world.comp_opt::<Player>(object_id)?.transform_id;
    (id != 0).then(|| world.data.transforms.get(id))?
}

/// Collection skills are read live, not recorded in [`TransformGrantedSkills`]:
/// untransform would put back the level they had at the transform.
pub(crate) fn transform_skill_ids(world: &World, object_id: i32) -> Option<Vec<i32>> {
    let transformed = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.transform_id != 0);
    if !transformed
        || world
            .objects
            .has_component::<TransformSkillsWithheld>(&object_id)
    {
        return None;
    }
    let mut ids: Vec<i32> = world
        .objects
        .get_component::<TransformGrantedSkills>(&object_id)
        .map_or_default(|g| g.0.iter().map(|&(id, _)| id).collect());
    if let Some(book) = world.objects.get_component::<SkillBook>(&object_id) {
        ids.extend(
            world
                .data
                .skill_trees
                .all_collect()
                .iter()
                .map(|s| s.skill_id)
                .filter(|id| book.0.contains_key(id) && !ids.contains(id))
                .collect::<Vec<_>>(),
        );
    }
    (!ids.is_empty()).then_some(ids)
}

fn grant_transform_skills(world: &mut World, target: i32, skills: &[(i32, i32)]) {
    if skills.is_empty() {
        return;
    }
    let Some(mut book) = world.objects.get_component::<SkillBook>(&target).cloned() else {
        return;
    };
    let mut granted = world
        .objects
        .get_component::<TransformGrantedSkills>(&target)
        .cloned()
        .unwrap_or_default();
    for &(id, level) in skills {
        granted.grant(&mut book, id, level);
    }
    world.objects.add_components(&target, (book, granted));
}

pub(crate) fn remove_transform(world: &mut World, target: i32) {
    if remove_transform_state(world, target) {
        broadcast_transform(world, target);
        // The model swaps back, so the visual list must be resent a tick later,
        // or an invisible GM loses the stealth glow.
        crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
    }
}

/// Stops the transform effects first: a buff left running could later revert a
/// newer form.
pub(crate) fn stop_transformation(world: &mut World, target: i32) {
    use crate::game_loop::skills::effects::expire_buffs_where;
    if expire_buffs_where(world, target, |_, b| b.abnormal_type == "TRANSFORM") == 0 {
        expire_buffs_where(world, target, |_, b| b.abnormal_type == "CHANGEBODY");
    }
    remove_transform(world, target);
}

pub(super) fn restore_class_collision(world: &mut World, target: i32) {
    let (class_id, base_class_id) = world
        .objects
        .get_component::<Player>(&target)
        .map_or((0, 0), |p| (p.class_id, p.base_class_id));
    if let Some(t) = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
    {
        world.objects.add_components(
            &target,
            Collision {
                radius: t.collision_radius,
                height: t.collision_height,
            },
        );
    }
}

pub(crate) fn remove_transform_state(world: &mut World, target: i32) -> bool {
    if world
        .objects
        .remove_component::<data::model::components::summons::SummonTransform>(&target)
        .is_some()
    {
        crate::game_loop::combat::abort_attack(world, target);
        crate::game_loop::skills::cast::abort_cast(world, target);
        crate::game_loop::npc::ai::on_npc_attacked_think(world, target);
        return false;
    }
    if untransform_npc(world, target) {
        return false;
    }
    let transform_id = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.transform_id);
    if transform_id == 0 {
        return false;
    }
    crate::game_loop::combat::abort_attack(world, target);
    crate::game_loop::skills::cast::abort_cast(world, target);
    let is_female = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_female);
    world
        .objects
        .remove_component::<TransformSkillsWithheld>(&target);
    let had_items = world
        .data
        .transforms
        .get(transform_id)
        .is_some_and(|tf| !tf.template(is_female).items.is_empty());
    if had_items
        && let Some(inv) = world
            .objects
            .get_component_mut::<data::model::inventory::Inventory>(&target)
    {
        inv.unblock();
    }
    // Each granted id goes back to its level from before the transform, so a
    // learned skill sharing the id survives.
    if let Some(granted) = world
        .objects
        .get_component::<TransformGrantedSkills>(&target)
        .cloned()
    {
        world
            .objects
            .remove_component::<TransformGrantedSkills>(&target);
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
            granted.restore(book);
        }
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.transform_id = 0;
        p.transform_display_id = 0;
        p.transform_flying = false;
    }
    restore_class_collision(world, target);
    // Sent even when the form had no actions, so a player can never keep a
    // transform's action bar.
    let default_bar = network::enter_world::ex_basic_action_list(&world.data);
    crate::game_loop::helpers::send_to_player(world, target, default_bar);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    crate::game_loop::character::player_info::send_user_info_equip_slot(world, target, None);
    true
}

fn broadcast_transform(world: &mut World, target: i32) {
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    refresh_transform_visuals(world, target);
}

pub(crate) fn refresh_transform_visuals(world: &World, target: i32) {
    if let Some(cid) = super::helpers::client_for_player(world, target) {
        let visuals = crate::game_loop::skills::abnormal::own_visuals_packet(world, target);
        crate::game_loop::helpers::send_to_client(world, cid, visuals);
        refresh_skill_list(world, target);
        if transform_skill_ids(world, target).is_some()
            && let Some(reuses) = world
                .objects
                .get_component::<data::model::components::skills::Reuses>(&target)
        {
            crate::game_loop::helpers::send_to_client(
                world,
                cid,
                network::server_packets::skill_cool_time(
                    reuses,
                    world.tick,
                    &world.data.skill_data,
                ),
            );
        }
    }
}
