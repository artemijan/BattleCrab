//! `AdminTransform` (`//transform`/`//untransform`) and the transform-based
//! `AdminRide` rides (`//ride_horse` = transform 106, `//ride_bike` = 20001).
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
//! The template's `<items>` set the inventory block (whitelist, then
//! blacklist) and the revert clears it.
//!
//! Still not applied, deliberately: the `<stats>`/`<defense>`/`<magicDefense>`/
//! `<levels>` blocks. A reachability
//! census found no template carrying any of them is enterable on this dist —
//! the evidence lives in `data::transform_data`'s module header.

use super::mounts::ride_target;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::model::Player;
use crate::model::components::skills::{SkillBook, TransformGrantedSkills};
use crate::model::components::space::Collision;
use crate::world::World;

/// `//transform <id>` — transform the targeted **player** (Java: no player
/// target is `INVALID_TARGET`, no self fallback). Java's gate order: the GM
/// seated, the target already transformed (a bare `//transform` then reverts
/// it), in water, mounted, then exactly one numeric argument ("Usage:
/// //transform <id>"); an id with no template tells the *target* "Unknown
/// transformation ID: N".
pub(super) fn admin_transform(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::network::server_packets::sm_ids;
    let Some(target) = crate::game_loop::combat::target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // `activeChar.isSitting()` is the **GM issuing the command**, while the
    // transformed / in-water / mounted checks are the **target**.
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
    // `player.isInWater()`, and the predicate matters: Java's `Player`
    // method is `_taskWater != null` — the **drowning task is running** —
    // not "standing in a WATER zone". `position::is_in_water` is the zone
    // test (used for swim speed and geodata) and says so in its own doc;
    // using it here would refuse the transform for anyone in a castle moat
    // or wading where no breath timer ever started.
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
    // `parts.length != 2 || !StringUtil.isNumeric(parts[1])`: digits only.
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

/// `//untransform` — the current target, else the GM; anything that is not a
/// transformed creature is `INVALID_TARGET` (Java does not fall back to the GM
/// when an NPC is targeted). `stopTransformation(true)`.
pub(super) fn admin_untransform(world: &mut World, client_id: u32, object_id: i32) {
    let target = crate::game_loop::combat::target::current(world, object_id).unwrap_or(object_id);
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.transform_id != 0)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            crate::network::server_packets::sm_ids::INVALID_TARGET,
        );
        return;
    }
    stop_transformation(world, target);
}

/// `AdminRide`'s transform-based rides — `//ride_horse` (106) / `//ride_bike`
/// (20001). Refused if already mounted or with a summon out (Java's shared
/// `isMounted() || hasSummon()` gate runs before every `//ride_*` branch), or
/// if already transformed (Java sends the polymorph message).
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
            crate::network::server_packets::sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
        );
        return;
    }
    if world.data.transforms.get(transform_id).is_none() {
        send_message(world, client_id, "Transform data missing.");
        return;
    }
    apply_transform(world, target, transform_id);
}

/// `AdminRide`'s `//unride*` — Java untransforms a horse (106) or jet bike
/// (20001) ride and otherwise dismounts; any other transform stays on.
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

/// Apply a transform: set the display state, override collision, grant the
/// template's transform skills, recompute speed, and broadcast. Used by the
/// admin `//transform`/`//ride_*` commands, which are instantaneous and want
/// the broadcast immediately; the `Transformation` skill effect
/// (`game_loop::skills::effects`) instead calls [`apply_transform_state`]
/// directly and lets the buff-landing path own the broadcast, since it's
/// already sending `UserInfo`/`CharInfo` for the buff that carries this.
/// `game_loop::items::cursed_weapon` also calls it for `CursedWeapon.doTransform`.
pub(crate) fn apply_transform(world: &mut World, target: i32, transform_id: i32) {
    apply_transform_state(world, target, transform_id, true);
    broadcast_transform(world, target);
    // Java `Transform.onTransform` ends with the delayed
    // `updateAbnormalVisualEffects` ("you need to broadcast this to trigger the
    // transformation client-side"): the inline packets above reach the actor
    // that is being replaced, so the visual list has to arrive a tick later.
    crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
}

/// `Creature.transform(id, addSkills)` with `addSkills` false: the
/// transform's skills were withheld (`ChangeBody`), so the revert has none to
/// take back.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct TransformSkillsWithheld;

/// The state half of [`apply_transform`], without the broadcast: set the
/// display state, override collision, grant the template's transform skills
/// (unless `add_skills` is false), recompute speed.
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
    // `Creature.transform`'s refusals: a flying form east of Gracia, and a
    // riding form inside an active siege unless `AllowRideMountsDuringSiege`.
    let x = world
        .objects
        .get_component::<crate::model::components::space::Position>(&target)
        .map_or(0, |p| p.x);
    if (tf.flying && x > GRACIA_MAX_X)
        || (tf.riding
            && !world.cfg.feature.allow_ride_mounts_during_siege
            && super::mounts::in_active_siege(world, target))
    {
        return;
    }
    // Java `getTransformationDisplayId()`: 0 for a non-visual transform
    // (`is_visual="0"`), which keeps the character's own model.
    let display_id = if tf.visual { tf.display_id } else { 0 };
    // A summon: `Transform.getTemplate` is null for it (neither a player nor
    // an `Npc`), so `onTransform` only aborts the swing and the cast; the
    // transform itself is what `SummonInfo` reads.
    if crate::game_loop::servitor::owner_of(world, target).is_some() {
        crate::game_loop::combat::abort_attack(world, target);
        crate::game_loop::skills::cast::abort_cast(world, target);
        world.objects.add_components(
            &target,
            crate::model::components::summons::SummonTransform {
                transform_id,
                display_id,
            },
        );
        return;
    }
    // A plain NPC: `getTemplate` answers by the NPC template's sex.
    if let Some(npc_id) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&target)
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

    // `Transform.onTransform`: "Abort attacking and casting", then off the
    // strider.
    crate::game_loop::combat::abort_attack(world, target);
    crate::game_loop::skills::cast::abort_cast(world, target);
    super::mounts::dismount(world, target);

    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.transform_id = transform_id;
        p.transform_display_id = display_id;
        p.transform_flying = flying;
    }
    // "Get player a bit higher so he doesn't drops underground after
    // transformation happens": `z + getCollisionHeight(creature, 0)`.
    if let Some(pos) = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&target)
    {
        pos.z = (f64::from(pos.z) + height) as i32;
    }
    if radius > 0.0 || height > 0.0 {
        world
            .objects
            .add_components(&target, Collision { radius, height });
    }
    if !add_skills {
        world
            .objects
            .add_components(&target, TransformSkillsWithheld);
    } else {
        grant_transform_skills(world, target, &skills);
    }
    // `Set inventory blocks if needed`: the allowed ids as a whitelist, then
    // the others as a blacklist, which replaces it when both are present.
    if !items.is_empty()
        && let Some(inv) = world
            .objects
            .get_component_mut::<crate::model::inventory::Inventory>(&target)
    {
        use crate::model::inventory::InventoryBlockType;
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
    // `player.getEffectList().stopAllToggles()`.
    super::mounts::stop_all_toggles(world, target);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
}

/// `Transform.onTransform` for an NPC (round 25; only players and summons
/// had a transform state). The swing and the cast are aborted; the template
/// is the transform's female one for a `<sex>FEMALE</sex>` NPC, else the
/// male one; a flying form sets the NPC flying; the NPC is lifted by the
/// template's collision height; its collision becomes the template's where
/// the template names one (`getCollisionRadius/Height`); its stats are
/// recomputed over the transform's base values and level mod
/// ([`npc_transformed_template`]); then `broadcastInfo` (its `NpcInfo`
/// carries the display id) and `updateAbnormalVisualEffects`. No skills, no
/// name or title: those branches are `isPlayer()` only.
fn transform_npc(world: &mut World, npc_oid: i32, npc_id: i32, transform_id: i32, display_id: i32) {
    let Some(t) = world.data.npc_data.get(npc_id) else {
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
        .get_component_mut::<crate::model::npc::Npc>(&npc_oid)
    {
        n.transform_id = transform_id;
        n.transform_display_id = display_id;
        n.transform_flying = flying;
    }
    if let Some(pos) = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&npc_oid)
    {
        pos.z = (f64::from(pos.z) + height) as i32;
    }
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

/// `Transform.onUntransform` for an NPC: abort the swing and the cast, stop
/// flying, and `broadcastInfo`; the collision and stats go back to the
/// template's. Then `stopTransformation`'s `notifyAction(THINK)` for a
/// non-player: the NPC thinks at once. False when the NPC was not
/// transformed.
fn untransform_npc(world: &mut World, npc_oid: i32) -> bool {
    let Some(npc_id) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .filter(|n| n.transform_id != 0)
        .map(|n| n.npc_id)
    else {
        return false;
    };
    crate::game_loop::combat::abort_attack(world, npc_oid);
    crate::game_loop::skills::cast::abort_cast(world, npc_oid);
    if let Some(n) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc_oid)
    {
        n.transform_id = 0;
        n.transform_display_id = 0;
        n.transform_flying = false;
    }
    if let Some(t) = world.data.npc_data.get(npc_id) {
        let collision = Collision {
            radius: t.collision_radius,
            height: t.collision_height,
        };
        world.objects.add_components(&npc_oid, collision);
    }
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, npc_oid);
    crate::game_loop::npc::introduce_npc(world, npc_oid);
    // `if (!isPlayer()) getAI().notifyAction(Action.THINK)`.
    crate::game_loop::npc::ai::on_npc_attacked_think(world, npc_oid);
    true
}

/// Java `getTransformationId()` for any creature: a player's, a summon's
/// ([`crate::model::components::summons::SummonTransform`]) or a plain
/// NPC's; 0 when untransformed.
pub(crate) fn transform_id_of(world: &World, oid: i32) -> i32 {
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        return p.transform_id;
    }
    if let Some(s) = world
        .objects
        .get_component::<crate::model::components::summons::SummonTransform>(&oid)
    {
        return s.transform_id;
    }
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&oid)
        .map_or(0, |n| n.transform_id)
}

/// The template a transformed NPC's stats are finalized over, and its level
/// mod: `calcWeaponBaseValue` reads `transform.getStats(creature, stat,
/// base)` for the `<base>` values (pAtk, mAtk, attack speed, crit rate,
/// range, random damage), `calcWeaponPlusBaseValue` the `<moving>` speeds for
/// a non-stance form, and `getLevelMod` the level row's `levelMod`
/// (`Transform::level_mod`). `None` for an NPC that is not transformed.
///
/// J, fixed: Java's `Transform.getStats` overwrites the form's value with
/// `data.getStats(stat, defaultValue)` whenever the creature's level has a
/// `<level>` row (levels 1–99 on most forms), and those rows carry only
/// hp/mp/cp and regen, so the NPC's own base comes back for every other stat.
/// The port keeps the form's value, as the player path does.
pub(crate) fn npc_transformed_template(
    world: &World,
    npc_oid: i32,
    t: &crate::data::npc_data::NpcTemplate,
) -> Option<(crate::data::npc_data::NpcTemplate, Option<f64>)> {
    let transform_id = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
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
            out.base_atk_range = v as i32;
        }
        if let Some(v) = b.random_damage {
            out.base_rnd_dam = v as i32;
        }
        if let Some(v) = &b.attack_type {
            // `Transform.getBaseAttackType`, `getAttackType`'s fallback.
            out.base_attack_type = v.clone();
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

/// Java `World.GRACIA_MAX_X`: a flying transform is refused east of it.
const GRACIA_MAX_X: i32 = -166_168;

/// Java `Transform.onLevelUp`, from `PlayerStat.addLevel`: each
/// `<additionalSkills>` row the new level reaches whose skill the player holds
/// below its level is granted. Nothing while the transform's skills are
/// withheld (`addSkills = false`), as none were added.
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

/// Java `Player._transformSkills` while the player is transformed and it is
/// not empty: the ids the form granted, plus the collection skills the player
/// knows (`Transform.onTransform` adds those as transform skills too, with
/// the form's own). `None` when the form's skills were withheld
/// (`ChangeBody`) or there are none. The collection skills are read live
/// rather than recorded in [`TransformGrantedSkills`], whose untransform
/// would put back the level they had at the transform.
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
        .map(|g| g.0.iter().map(|&(id, _)| id).collect())
        .unwrap_or_default();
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

/// `addTransformSkill` for each `(id, level)`, recording in
/// [`TransformGrantedSkills`] what the book held before.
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
        crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
    }
}

/// Java `Creature.stopTransformation(true)`: stop the TRANSFORM effects (else
/// the CHANGEBODY ones) — their expiry reverts the form and drops the icon —
/// then untransform whatever form is still on. Plain [`remove_transform`]
/// would leave the buff running, and its later expiry could revert a newer
/// form.
pub(crate) fn stop_transformation(world: &mut World, target: i32) {
    use crate::game_loop::skills::effects::expire_buffs_where;
    if expire_buffs_where(world, target, |_, b| b.abnormal_type == "TRANSFORM") == 0 {
        expire_buffs_where(world, target, |_, b| b.abnormal_type == "CHANGEBODY");
    }
    remove_transform(world, target);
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
    // A summon's untransform: `onUntransform` aborts the swing and the cast,
    // and with no template there is nothing else to undo or broadcast. Then
    // `stopTransformation`'s `if (!isPlayer()) getAI().notifyAction(THINK)`:
    // the summon thinks at once, through the NPC think entry every other
    // out-of-band summon event takes (its `ServitorOf` branch is the
    // `SummonAI` think; the region gate holds wherever its owner stands).
    if world
        .objects
        .remove_component::<crate::model::components::summons::SummonTransform>(&target)
        .is_some()
    {
        crate::game_loop::combat::abort_attack(world, target);
        crate::game_loop::skills::cast::abort_cast(world, target);
        crate::game_loop::npc::ai::on_npc_attacked_think(world, target);
        return false;
    }
    // A plain NPC's untransform resends its own `NpcInfo`; the player-side
    // broadcast is not for it.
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
    // `Transform.onUntransform`: "Abort attacking and casting."
    crate::game_loop::combat::abort_attack(world, target);
    crate::game_loop::skills::cast::abort_cast(world, target);
    let is_female = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_female);
    world
        .objects
        .remove_component::<TransformSkillsWithheld>(&target);
    // `Remove inventory blocks if needed`.
    let had_items = world
        .data
        .transforms
        .get(transform_id)
        .is_some_and(|tf| !tf.template(is_female).items.is_empty());
    if had_items
        && let Some(inv) = world
            .objects
            .get_component_mut::<crate::model::inventory::Inventory>(&target)
    {
        inv.unblock();
    }
    // `removeAllTransformSkills`: each granted id back to its level from
    // before the transform (a learned skill sharing the id survives), or out.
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
    // Java `Transform.onUntransform`: `player.sendPacket(
    // ExBasicActionList.STATIC_PACKET)` — unconditional, unlike the transform
    // side's `hasBasicActionList()` guard. A form whose template carried no
    // `<actions>` still restores the default bar on the way out, so a player
    // can never be left holding a previous transform's action list.
    let default_bar = crate::network::enter_world::ex_basic_action_list(&world.data);
    crate::game_loop::helpers::send_to_player(world, target, default_bar);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    // `player.sendPacket(new ExUserInfoEquipSlot(player))`.
    crate::game_loop::character::player_info::send_user_info_equip_slot(world, target, None);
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
pub(crate) fn refresh_transform_visuals(world: &World, target: i32) {
    let transform_id = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.transform_id);
    let hidden = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&target)
        .is_some_and(|f| f.hidden);
    if let Some(cid) = super::helpers::client_for_player(world, target) {
        let visuals = crate::game_loop::skills::abnormal::visual_effects(world, target);
        let ave = crate::network::user_info::ex_user_info_abnormal_visual_effect(
            target,
            hidden,
            transform_id,
            &visuals,
        );
        crate::game_loop::helpers::send_to_client(world, cid, ave);
        refresh_skill_list(world, target);
        // `if (player.hasTransformSkills()) { sendSkillList();
        // sendPacket(new SkillCoolTime(player)); }`.
        if transform_skill_ids(world, target).is_some()
            && let Some(reuses) = world
                .objects
                .get_component::<crate::model::components::skills::Reuses>(&target)
        {
            crate::game_loop::helpers::send_to_client(
                world,
                cid,
                crate::network::server_packets::skill_cool_time(
                    reuses,
                    world.tick,
                    &world.data.skill_data,
                ),
            );
        }
    }
}
