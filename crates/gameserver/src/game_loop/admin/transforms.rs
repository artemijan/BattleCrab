//! `AdminTransform`, ported against Java ([`admin_transform`]), and the
//! transform mechanics behind it, the `AdminRide` horse/bike, cursed weapons
//! and the `Transformation` effect.
//!
//! Java's quirks, kept as written:
//!
//! - **`//transform` needs a selected player**, the GM themself included only
//!   when self-targeted; `//untransform` falls back to the GM.
//! - **The sitting check is the GM's posture**, every other gate the target's.
//! - **`//transform` with no id on a transformed target untransforms them**;
//!   with an id it answers `YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN`.
//! - **`//transform_menu <x>` is a `//transform`**: only the bare command is
//!   the menu, and the rest fall to the `startsWith("admin_transform")` branch.
//! - **"Unknown transformation ID: …" goes to the target**, not the GM, and
//!   covers every refusal of `transform` (no template, a flying form east of
//!   `GRACIA_MAX_X`, a riding form in a siege).
//! - **An id past `int` passes `isNumeric`** and throws in `parseInt`.
//!
//! A transform is durable state on the `Player` (`transform_id` +
//! `transform_display_id`) that swaps the model (CharInfo display id + the
//! self-view abnormal-visual packet), overrides run/walk speed and collision
//! from the [`Transform`](crate::data::transform_data::Transform) template,
//! grants the template's transform skills, swaps the client's action bar for
//! the template's `<actions>` (`ExBasicActionList`, restored to the default
//! list on the way out), and applies the `<base>` combat overrides through
//! `Player::recalculate_stats`.
//!
//! Still not applied, deliberately: the `<stats>`/`<defense>`/`<magicDefense>`/
//! `<levels>` blocks and the additional-item inventory blocks. A reachability
//! census found no template carrying any of them is enterable on this dist —
//! the evidence lives in `data::transform_data`'s module header.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message_to_player, send_sm_bare_to_client, send_sys_message};
use crate::model::Player;
use crate::model::components::skills::SkillBook;
use crate::model::components::space::Collision;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Java `World.GRACIA_MAX_X`: a flying transform is refused east of it.
pub(crate) const GRACIA_MAX_X: i32 = -166168;

/// `AdminTransform.onCommand`.
pub(super) fn admin_transform(world: &mut World, client_id: u32, gm: i32, full: &str) {
    if full == "admin_transform_menu" {
        super::menu::show_admin_html(world, client_id, "transform.htm");
    } else if full.starts_with("admin_untransform") {
        let obj = target::current(world, gm).unwrap_or(gm);
        let transformed = world
            .objects
            .get_component::<Player>(&obj)
            .is_some_and(|p| p.transform_id != 0);
        if !crate::game_loop::npc::is_creature(world, obj) || !transformed {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        }
        stop_transformation(world, obj);
    } else if full.starts_with("admin_transform") {
        let Some(player) =
            target::current(world, gm).filter(|o| world.objects.has_component::<Player>(o))
        else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        // `activeChar.isSitting()` — the GM, not the target.
        if crate::game_loop::character::sit_stand::is_sitting(world, gm) {
            send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TRANSFORM_WHILE_SITTING);
            return;
        }
        if world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.transform_id != 0)
        {
            if !full.contains(' ') {
                remove_transform(world, player);
                return;
            }
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
            );
            return;
        }
        // `player.isInWater()` — the drowning task, not the zone flag.
        if crate::game_loop::space::water::is_drowning_task_active(world, player) {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_CANNOT_TRANSFORM_WHILE_IN_THE_WATER,
            );
            return;
        }
        // `isFlyingMounted() || isMounted()`; the first needs a transform,
        // which the branch above already answered.
        if world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(Player::is_mounted)
        {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_GUARDIAN,
            );
            return;
        }
        let parts = commons::util::java_split(full, " ");
        if parts.len() != 2 || !commons::util::is_numeric(parts[1]) {
            send_sys_message(world, client_id, "Usage: //transform <id>");
            return;
        }
        let Ok(id) = parts[1].parse::<i32>() else {
            super::handler_exception(
                world,
                client_id,
                full,
                &format!(
                    "java.lang.NumberFormatException: For input string: \"{}\"",
                    parts[1]
                ),
            );
            return;
        };
        if !transform(world, player, id) {
            send_message_to_player(world, player, &format!("Unknown transformation ID: {id}"));
        }
    }
}

/// Java `Creature.transform(id, true)`: no template, a flying form east of
/// `GRACIA_MAX_X` (which is nearly the whole map), or a riding form inside an
/// active siege zone with `AllowRideMountsDuringSiege` off all fail silently.
pub(crate) fn transform(world: &mut World, target: i32, transform_id: i32) -> bool {
    let Some(tf) = world.data.transforms.get(transform_id) else {
        return false;
    };
    let (flying, riding) = (tf.flying, tf.riding);
    let x = crate::game_loop::space::position::maybe_position(world, target).map_or(0, |p| p.x);
    if flying && x > GRACIA_MAX_X {
        return false;
    }
    if !world.cfg.feature.allow_ride_mounts_during_siege
        && riding
        && super::mounts::in_active_siege(world, target)
    {
        return false;
    }
    apply_transform(world, target, transform_id);
    true
}

/// Java `Creature.stopTransformation(true)`: stop the `TRANSFORM` effects, or
/// failing any the `CHANGEBODY` ones, untransform whatever is left, and
/// refresh the abnormal visuals.
pub(crate) fn stop_transformation(world: &mut World, target: i32) {
    use crate::game_loop::skills::effects::expire_buffs_where;
    if expire_buffs_where(world, target, |_, b| b.abnormal_type == "TRANSFORM") == 0 {
        expire_buffs_where(world, target, |_, b| b.abnormal_type == "CHANGEBODY");
    }
    if remove_transform_state(world, target) {
        broadcast_transform(world, target);
    }
    crate::game_loop::abnormal::schedule_visual_refresh(world, target);
}

/// Apply a transform: set the display state, override collision, grant the
/// template's transform skills, recompute speed, and broadcast. Used by the
/// admin `//transform`/`//ride_*` commands, which are instantaneous and want
/// the broadcast immediately; the `Transformation` skill effect
/// (`game_loop::skills::effects`) instead calls [`apply_transform_state`]
/// directly and lets the buff-landing path own the broadcast, since it's
/// already sending `UserInfo`/`CharInfo` for the buff that carries this.
/// `game_loop::items::cursed_weapon` also calls it for `CursedWeapon.doTransform`.
pub(crate) fn apply_transform(world: &mut World, target: i32, transform_id: i32) {
    apply_transform_state(world, target, transform_id);
    broadcast_transform(world, target);
    // Java `Transform.onTransform` ends with the delayed
    // `updateAbnormalVisualEffects` ("you need to broadcast this to trigger the
    // transformation client-side"): the inline packets above reach the actor
    // that is being replaced, so the visual list has to arrive a tick later.
    crate::game_loop::abnormal::schedule_visual_refresh(world, target);
}

/// The state half of [`apply_transform`], without the broadcast: set the
/// display state, override collision, grant the template's transform skills,
/// recompute speed.
pub(crate) fn apply_transform_state(world: &mut World, target: i32, transform_id: i32) {
    let is_female = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_female);
    let Some(tf) = world.data.transforms.get(transform_id) else {
        return;
    };
    let display_id = tf.display_id;
    let tmpl = tf.template(is_female);
    let (radius, height) = (tmpl.collision_radius, tmpl.collision_height);
    let skills = tmpl.skills.clone();
    let actions = tmpl.actions.clone();

    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.transform_id = transform_id;
        p.transform_display_id = display_id;
    }
    if radius > 0.0 || height > 0.0 {
        world
            .objects
            .add_components(&target, Collision { radius, height });
    }
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        for (id, level) in &skills {
            book.0.insert(*id, *level);
        }
    }
    // Java `Transform.onTransform`: `if (template.hasBasicActionList())` — swap
    // the client's action bar for the transform's own `<actions>` list. An
    // empty list means the template carried no block and Java sends nothing,
    // leaving the previous bar alone.
    if !actions.is_empty() {
        crate::game_loop::helpers::send_to_player(
            world,
            target,
            crate::network::enter_world::ex_basic_action_list_ids(&actions),
        );
    }
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
}

/// Remove a transform: clear the display state, restore the class collision,
/// drop the template's transform skills, recompute, and broadcast. Used by the
/// admin `//untransform`/dismount commands, which want the broadcast
/// immediately.
pub(crate) fn remove_transform(world: &mut World, target: i32) {
    if remove_transform_state(world, target) {
        broadcast_transform(world, target);
        // Untransforming swaps the model back, so the visual list needs the
        // same delayed resend — otherwise an invisible GM loses the STEALTH
        // glow reverting, exactly as on dismount.
        crate::game_loop::abnormal::schedule_visual_refresh(world, target);
    }
}

/// The state half of [`remove_transform`], without the broadcast: clear the
/// display state, restore the class collision, drop the template's transform
/// skills, recompute speed. Returns `false` (no-op) if the target wasn't
/// transformed. Used directly by the `Transformation` skill effect's
/// `BuffExpire`/dispel/death cleanup
/// (`game_loop::skills::effects::handle_buff_expire`), which folds the
/// broadcast into the generic buff-removal `UserInfo` it already sends rather
/// than sending a second one.
/// Put the player's own collision box back, from their class template — the
/// undo half of the transform/mount collision override.
///
/// Falls back to the base class's template when a subclass has none, and does
/// nothing at all when neither is loaded.
pub(super) fn restore_class_collision(world: &mut World, target: i32) {
    let (class_id, base_class_id) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| (p.class_id, p.base_class_id))
        .unwrap_or((0, 0));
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
    let transform_id = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.transform_id);
    if transform_id == 0 {
        return false;
    }
    // Skills the transform granted (removed on revert; Java tracks these in
    // `_transformSkills` — here we re-derive them from the template).
    let is_female = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_female);
    let skills: Vec<i32> = world
        .data
        .transforms
        .get(transform_id)
        .map(|tf| {
            tf.template(is_female)
                .skills
                .iter()
                .map(|(id, _)| *id)
                .collect()
        })
        .unwrap_or_default();
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        for id in &skills {
            book.0.remove(id);
        }
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.transform_id = 0;
        p.transform_display_id = 0;
    }
    restore_class_collision(world, target);
    // Java `Transform.onUntransform`: `player.sendPacket(
    // ExBasicActionList.STATIC_PACKET)` — unconditional, unlike the transform
    // side's `hasBasicActionList()` guard. A form whose template carried no
    // `<actions>` still restores the default bar on the way out, so a player
    // can never be left holding a previous transform's action list.
    let default_bar = crate::network::enter_world::ex_basic_action_list(&world.data);
    crate::game_loop::helpers::send_to_player(world, target, default_bar);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    true
}

/// Broadcast the transform change: UserInfo to self + CharInfo to nearby (via
/// `broadcast_user_info`), then [`refresh_transform_visuals`].
fn broadcast_transform(world: &mut World, target: i32) {
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    refresh_transform_visuals(world, target);
}

/// The self-view abnormal-visual packet carrying the transform model, and a
/// refreshed SkillList (the transform's granted skills need to show up in the
/// client's skill window immediately). Split out from [`broadcast_transform`]
/// so the `Transformation` skill effect can send these on top of the
/// `UserInfo`/`CharInfo` its buff-landing path already broadcasts, without a
/// second full `UserInfo` send.
pub(crate) fn refresh_transform_visuals(world: &mut World, target: i32) {
    let display_id = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.transform_display_id);
    let hidden = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&target)
        .is_some_and(|f| f.hidden);
    if let Some(cid) = super::helpers::client_for_player(world, target) {
        let visuals = crate::game_loop::abnormal::visual_effects(world, target);
        let ave = crate::network::user_info::ex_user_info_abnormal_visual_effect(
            target, hidden, display_id, &visuals,
        );
        crate::game_loop::helpers::send_to_client(world, cid, ave);
        // `Transform.onTransform`: the skill list and `SkillCoolTime` follow 1 s later.
        world.scheduler.schedule(
            world.tick + crate::scheduler::ms_to_ticks(1000),
            crate::scheduler::ScheduledTask::TransformSkillList { object_id: target },
        );
    }
}
