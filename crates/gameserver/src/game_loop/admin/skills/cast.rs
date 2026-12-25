//! `admin_cast` and `admin_cast_now`: casting a skill as the GM.

use crate::game_loop::helpers;
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::Player;
use network::server_packets::sm_ids;

use crate::game_loop::admin::send_message;
use crate::game_loop::combat::target;

/// `AdminSkill`'s `//cast` / `//castnow <id> [level]` — apply a skill's effects
/// to the GM's current target (or self). Java's `//cast` runs the full cast
/// (`doCast`, with animation delay) and `//castnow` activates on every target
/// the skill's own target type picks; both land on the same effect pipeline
/// here (Left: no cast bar for the admin path, no target-type resolution).
pub(in crate::game_loop::admin) fn admin_cast(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    let usage = "Usage: //cast <skillId> <skillLevel>";
    let Some(first) = args.first() else {
        send_message(world, client_id, "Skill Id and level are not specified.");
        send_message(world, client_id, usage);
        return;
    };
    let level = match args.get(1) {
        None => Ok(None),
        Some(l) => l.parse::<i32>().map(Some),
    };
    let (Ok(id), Ok(level)) = (first.parse::<i32>(), level) else {
        // Java's `NumberFormatException` message.
        let bad = if first.parse::<i32>().is_err() {
            first
        } else {
            args[1]
        };
        send_message(
            world,
            client_id,
            &format!("Failed casting: For input string: \"{bad}\""),
        );
        send_message(world, client_id, usage);
        return;
    };
    let level = level.unwrap_or_else(|| world.data.skill_data.max_level(id));
    let Some(skill) = skill_by_id(world, id, level) else {
        send_message(
            world,
            client_id,
            &format!("Skill with id: {id}, level: {level} not found."),
        );
        return;
    };
    if command == "admin_castnow" {
        send_message(
            world,
            client_id,
            &format!("Admin instant casting {} ({id},{level})", skill.name),
        );
        admin_cast_now(world, client_id, object_id, &skill);
    } else {
        send_message(
            world,
            client_id,
            &format!("Admin casting {} ({id},{level})", skill.name),
        );
        if !admin_do_cast(world, client_id, object_id, &skill) {
            // `Creature.doCast`: a refused `castSkill` answers a player with
            // `ActionFailed` (and an `ACTIVE` intention).
            helpers::send_action_failed(world, client_id);
        }
    }
}

/// `//castnow`: `skill.getTarget(gm, forceUse, !dontMove, sendMessage)`, then
/// `skill.activateSkill(gm, o)` for every creature `forEachTargetAffected`
/// finds — no cast bar, no conditions, no consumption. Each target's
/// activation is a whole `activateSkill(caster, target)` call: the effects,
/// the SELF scope and the shot spend.
fn admin_cast_now(world: &mut World, client_id: u32, gm: i32, skill: &data::model::skill::Skill) {
    use crate::game_loop::skills::cast;
    let Some(target) = resolve_admin_cast_target(world, gm, skill, true) else {
        return;
    };
    let target = match target {
        Ok(t) => t,
        Err(sm) => {
            if sm != cast::target::SILENT_REFUSAL {
                send_sm_bare_to_client(world, client_id, sm);
            }
            return;
        }
    };
    for t in crate::game_loop::skills::affect::targets_affected(world, gm, target, skill) {
        if !crate::game_loop::npc::is_creature(world, t) {
            continue;
        }
        cast::activate_on_target(world, gm, t, skill);
        cast::apply_self_effects(world, gm, skill);
        crate::game_loop::skills::effects::shots::uncharge_cast_shot(world, gm, skill);
    }
}

/// `skill.getTarget(gm, gm.getTarget(), forceUse, false, …)` for a GM caster.
/// `None` when the GM has no position or player state.
fn resolve_admin_cast_target(
    world: &World,
    gm: i32,
    skill: &data::model::skill::Skill,
    force_use: bool,
) -> Option<Result<i32, i16>> {
    let player = world.objects.get_component::<Player>(&gm)?;
    let pos = crate::game_loop::space::position::maybe_position(world, gm)?;
    let selected = target::current(world, gm);
    Some(crate::game_loop::skills::cast::resolve_cast_target(
        world, player, &pos, selected, skill, force_use, false,
    ))
}

/// `//cast`: `activeChar.doCast(skill)` — `SkillCaster.castSkill(gm,
/// gm.getTarget(), skill, null, NORMAL, false, false)`: `checkUseConditions`
/// (reuse, a rooted rush, `BlockSkill`, a cast in progress, MP, HP, the mute
/// pair, the weapon-skill lock, the reagent), the skill's own target
/// (`getTarget` without force or messages), the buff-a-monster refusal, the
/// cast range (no walking in), then the cast — an instant one
/// (`abnormalInstant`, `withoutAction`, a toggle) straight to `triggerCast`.
/// `false` when `castSkill` would answer null.
fn admin_do_cast(
    world: &mut World,
    client_id: u32,
    gm: i32,
    skill: &data::model::skill::Skill,
) -> bool {
    use crate::game_loop::skills::cast;
    use data::model::skill::target::OperateType;
    if cast::is_skill_disabled(world, gm, skill)
        || (skill.fly.is_some()
            && crate::game_loop::skills::abnormal::is_movement_disabled(world, gm))
        || crate::game_loop::skills::effects::skill_use_blocked(world, gm, skill)
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&gm)
    {
        return false;
    }
    let mp_needed = skill.mp_initial_consume
        + crate::game_loop::skills::effects::mp_consume_for(world, gm, skill);
    let Some((cur_hp, cur_mp)) = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&gm)
        .map(|v| (v.cur_hp, v.cur_mp))
    else {
        return false;
    };
    if cur_mp < f64::from(mp_needed) {
        send_sm_bare_to_client(world, client_id, sm_ids::NOT_ENOUGH_MP);
        return false;
    }
    if cur_hp <= f64::from(skill.hp_consume) {
        send_sm_bare_to_client(world, client_id, sm_ids::NOT_ENOUGH_HP);
        return false;
    }
    if skill.magic_type != 2 {
        let muted = if skill.magic_type == 1 {
            crate::game_loop::skills::abnormal::is_muted(world, gm)
        } else {
            crate::game_loop::skills::abnormal::is_physical_muted(world, gm)
        };
        if muted {
            return false;
        }
    }
    // The weapon-skill lock spares a GM, and only GMs reach this command.
    if skill.item_consume_id > 0 && skill.item_consume_count > 0 {
        let have = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&gm)
            .map_or(0, |inv| inv.count_of(skill.item_consume_id));
        if have < i64::from(skill.item_consume_count) {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THERE_ARE_NOT_ENOUGH_NECESSARY_ITEMS_TO_USE_THE_SKILL,
            );
            return false;
        }
    }
    let Some(Ok(target)) = resolve_admin_cast_target(world, gm, skill, false) else {
        return false;
    };
    // "You should not heal/buff monsters without pressing the ctrl button."
    if skill.effect_point > 0
        && crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_monster())
    {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return false;
    }
    if skill.cast_range > 0 {
        let Some(pos) = crate::game_loop::space::position::maybe_position(world, gm) else {
            return false;
        };
        if !cast::in_cast_range(world, gm, &pos, target, skill.cast_range, false) {
            return false;
        }
    }
    if skill.abnormal_instant || skill.without_action || skill.operate_type == OperateType::Toggle {
        cast::trigger_cast_at_own_target(world, gm, target, skill.clone());
    } else {
        cast::start_casting(world, client_id, gm, skill, target);
    }
    true
}
