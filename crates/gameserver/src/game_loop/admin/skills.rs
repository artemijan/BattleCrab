//! Skill & buff commands — `AdminSkill`'s `//add_skill`/`//remove_skill` and
//! `AdminBuffs`' `//buff`/`//getbuffs`/`//stopbuff`/`//stopallbuffs`.

use super::guard::{self, Guard, OrReject};
use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{nth_arg, send_sm_bare_to_client};
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::{clans, helpers};
use crate::model::Player;
use crate::model::components::skills::{Buffs, SkillBook};
use crate::network::server_packets::sm_ids;
use crate::world::World;

use super::send_message;
use crate::game_loop::combat::target;

/// `AdminSkill.adminSkills`: the GM's own skill set, parked by `//get_skills`
/// so `//reset_skills` can give it back. Java keeps one static array for the
/// whole server, so a second GM's `//get_skills` overwrote the first one's
/// skills (J, fixed: one per GM).
#[derive(bevy_ecs::component::Component, Debug, Clone, Default)]
pub struct AdminSavedSkills(pub std::collections::HashMap<i32, i32>);

/// `AdminSkill`'s `//add_skill <id> [level]` — grant a skill to the targeted
/// player and refresh their skill list. No player target is `INVALID_TARGET`;
/// a token count other than 1 or 2 only reopens the main page; an unknown
/// skill is "Error: there is no such skill.". Always ends on `charskills.htm`.
///
/// (A marker here claimed passives only applied on the next recompute. They
/// have applied immediately since the `refresh_conditioned_passives` call
/// below — the marker was describing the code as it was before its own
/// function body.)
pub(super) fn admin_add_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(target) = target::current_player(world, object_id) else {
        // Java sends `INVALID_TARGET` and then `showMainPage`, which sends it
        // again; once is enough (J, fixed).
        show_char_skills(world, client_id, object_id);
        return;
    };
    if !matches!(args.len(), 1 | 2) {
        show_char_skills(world, client_id, object_id);
        return;
    }
    let skill = match (
        args[0].parse::<i32>(),
        args.get(1).map(|l| l.parse::<i32>()),
    ) {
        (Ok(id), None) => world.data.skill_data.get(id, 1),
        (Ok(id), Some(Ok(level))) => world.data.skill_data.get(id, level),
        _ => None,
    }
    .map(|s| (s.id, s.level, s.name.clone()));
    let Some((skill_id, level, skill_name)) = skill else {
        send_message(world, client_id, "Error: there is no such skill.");
        show_char_skills(world, client_id, object_id);
        return;
    };
    helpers::send_text(
        world,
        target,
        &format!("Admin gave you the skill {skill_name}."),
    );
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        book.0.insert(skill_id, level);
    }
    // Java's `addSkill` applies a passive's effects as it is learned. Without
    // this a `//add_skill`-ed passive sat inert until the next equip change or
    // relog, which makes testing one look like the skill is broken.
    super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
    refresh_skill_list(world, target);
    let target_name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You gave the skill {skill_name} to {target_name}."),
    );
    // `activeChar.sendSkillList()` — harmless when the GM granted to someone
    // else, load-bearing when they granted to themselves through a target.
    refresh_skill_list(world, object_id);
    show_char_skills(world, client_id, object_id);
}

/// `AdminSkill`'s `//remove_skill <id>` — remove a skill the targeted player
/// knows (no player target: `INVALID_TARGET`; a skill they do not know:
/// "Error: there is no such skill."; a bad id: the usage line), then reopen
/// the per-character remove list at its first page.
///
/// Java refreshes only the GM's skill list; the player keeps showing the
/// removed skill until the next refresh (J, fixed: the player's list too).
pub(super) fn admin_remove_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    // `Integer.parseInt(command.substring(19))`: the whole rest of the line.
    let Some(skill_id) = (match args {
        [id] => id.parse::<i32>().ok(),
        _ => None,
    }) else {
        send_message(world, client_id, "Usage: //remove_skill <skill_id>");
        return;
    };
    let Some(target) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let known = world
        .objects
        .get_component::<SkillBook>(&target)
        .and_then(|b| b.0.get(&skill_id).copied());
    let skill_name = known
        .and_then(|lvl| world.data.skill_data.get(skill_id, lvl))
        .map(|s| s.name.clone());
    if let Some(skill_name) = skill_name {
        helpers::send_text(
            world,
            target,
            &format!("Admin removed the skill {skill_name} from your skills list."),
        );
        crate::game_loop::skills::remove_player_skill(world, target, skill_id);
        refresh_skill_list(world, target);
        let target_name = player_name_or_empty(world, target);
        send_message(
            world,
            client_id,
            &format!("You removed the skill {skill_name} from {target_name}."),
        );
        refresh_skill_list(world, object_id);
    } else {
        send_message(world, client_id, "Error: there is no such skill.");
    }
    remove_skills_page(world, client_id, 0);
}

/// `AdminSkill`'s `//setskill <id> <level>` — add a skill to the GM
/// themselves (Java always targets `activeChar`), then refresh their list.
/// Java throws on a missing or bad number (nothing said); the port answers
/// nothing either.
pub(super) fn admin_setskill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let (Some(id), Some(level)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1)) else {
        return;
    };
    let Some(name) = world.data.skill_data.get(id, level).map(|s| s.name.clone()) else {
        send_message(
            world,
            client_id,
            &format!("No such skill found. Id: {id} Level: {level}"),
        );
        return;
    };
    // `addSkill(skill)` with no store: session-only (`AdminSessionSkills`).
    let Some(before) = world
        .objects
        .get_component_mut::<SkillBook>(&object_id)
        .map(|book| book.0.insert(id, level))
    else {
        return;
    };
    let mut session = world
        .objects
        .remove_component::<crate::model::components::skills::AdminSessionSkills>(&object_id)
        .unwrap_or_default();
    session.0.entry(id).or_insert((level, before)).0 = level;
    world.objects.add_components(&object_id, session);
    super::super::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    refresh_skill_list(world, object_id);
    send_message(
        world,
        client_id,
        &format!("You added yourself skill {name}({id}) level {level}"),
    );
}

/// `AdminSkill`'s `//give_all_skills` / `//give_all_skills_fs` — Java
/// `giveAvailableSkills(includeByFs, true, includeRequiredItems)`: every skill
/// the targeted player's class tree reaches at their level, auto-get entries
/// included; the `_fs` form adds the forgotten-scroll and book-gated entries.
/// "You gave N skills to NAME", N being the skills not known before.
pub(super) fn admin_give_all_skills(world: &mut World, client_id: u32, object_id: i32, fs: bool) {
    let result = give_all_skills(world, client_id, object_id, fs);
    guard::finish(world, client_id, result);
}

fn give_all_skills(world: &mut World, client_id: u32, object_id: i32, fs: bool) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    let count = give_available_skills(world, target, fs, fs);
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You gave {count} skills to {name}"),
    );
    refresh_skill_list(world, target);
    Ok(())
}

/// `Player.giveAvailableSkills(includeByFs, includeAutoGet = true,
/// includeRequiredItems)`: learn what `getAllAvailableSkills` returns (and drop
/// what its `<removeSkill>` entries take), returning how many were new.
fn give_available_skills(
    world: &mut World,
    target: i32,
    include_by_fs: bool,
    items: bool,
) -> usize {
    let Some(p) = world.objects.get_component::<Player>(&target) else {
        return 0;
    };
    let (class_id, race, level, is_gm, dual) = (
        p.class_id,
        p.race,
        p.level,
        p.is_gm(&world.data),
        p.is_dual_class_active(),
    );
    let known = world
        .objects
        .get_component::<SkillBook>(&target)
        .map(|b| b.0.clone())
        .unwrap_or_default();
    let replaced: std::collections::HashSet<i32> = world
        .objects
        .get_component::<crate::model::components::skills::ReplacedSkills>(&target)
        .map(|r| r.replaced.keys().copied().collect())
        .unwrap_or_default();
    // `getAllAvailableSkills(includeByFs, includeRequiredItems)` is the
    // auto-learn selection `rewardSkills` makes, with the two flags in place
    // of the config's.
    let mut cfg = world.cfg.character.clone();
    cfg.auto_learn_skills = true;
    cfg.auto_learn_fs_skills = include_by_fs;
    cfg.auto_learn_skills_without_items = items;
    let (granted, removed) = crate::game_loop::death::reward_skill_grants(
        &world.data,
        &cfg,
        class_id,
        race,
        level,
        &known,
        is_gm,
        dual,
        &|id| replaced.contains(&id),
    );
    for id in removed {
        crate::game_loop::skills::remove_player_skill(world, target, id);
    }
    let granted: Vec<(i32, i32)> = granted
        .into_iter()
        .filter(|(id, _)| !replaced.contains(id))
        .collect();
    let count = super::death::new_skill_count(&granted, &known);
    super::death::stop_replaced_toggles(world, target, &granted);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        for &(id, lvl) in &granted {
            book.0.insert(id, lvl);
        }
    }
    super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
    if world.cfg.character.auto_learn_skills && count > 0 {
        helpers::send_text(
            world,
            target,
            &format!("You have learned {count} new skills."),
        );
    }
    count
}

/// `AdminSkill`'s `//give_clan_skills` / `//give_all_clan_skills` — grant the
/// targeted clan member's clan every pledge skill it qualifies for at its level
/// (Java `adminGiveClanSkills`; `include_squad` also grants squad/sub-pledge
/// skills). Each granted skill applies to the qualifying online members.
pub(super) fn admin_give_clan_skills(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    include_squad: bool,
) {
    let result = give_clan_skills(world, client_id, object_id, include_squad);
    guard::finish(world, client_id, result);
}

fn give_clan_skills(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    include_squad: bool,
) -> Guard<()> {
    use crate::network::server_packets::SmParam;
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    let clan_id = clans::clan_of(world, target).or_sm(sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER)?;
    let target_name = player_name_or_empty(world, target);
    // Java warns when the target isn't the leader but grants to the clan anyway.
    if world
        .clans
        .get(&clan_id)
        .map(|c| c.leader_id != target)
        .unwrap_or(true)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_IS_NOT_A_CLAN_LEADER,
            &[SmParam::Text(target_name.clone())],
        );
    }
    let count = clans::give_clan_skills(world, clan_id, include_squad);
    let clan_name = clan_name_or_empty(world, clan_id);
    send_message(
        world,
        client_id,
        &format!("You gave {count} skills to {target_name}'s clan {clan_name}."),
    );
    if let Some(cid) = helpers::client_for_player(world, target) {
        send_message(world, cid, &format!("Your clan received {count} skills."));
    }
    Ok(())
}

/// `AdminSkill`'s `//remove_all_skills` — stop every effect on the targeted
/// player (`stopAllEffectsWithoutExclusions`), strip every skill, and tell
/// both sides.
pub(super) fn admin_remove_all_skills(world: &mut World, client_id: u32, object_id: i32) {
    let result = remove_all_skills(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn remove_all_skills(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    crate::game_loop::skills::effects::expire_buffs_where(world, target, |_, _| true);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        book.0.clear();
    }
    // Java `getAllSkills()` includes clan/residence/siege skills (added via
    // `addSkill`), so `removeSkill` strips them too. Those live in the transient
    // `ClanSkills` channel here (not `SkillBook`), so clear it and revert the
    // passive buffs it applied — otherwise //remove_all_skills leaves the clan
    // passives on the character. Player-only (like Java): the clan still owns
    // them, so they re-apply on relog.
    clans::remove_clan_skills_from_member(world, target);
    super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You have removed all skills from {name}."),
    );
    helpers::send_text(world, target, "Admin removed all skills from you.");
    refresh_skill_list(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    Ok(())
}

/// `AdminSkill`'s `//get_skills` — park the GM's own skills and take the
/// targeted player's (Java `adminGetSkills`). A GM targeting itself gets
/// `YOU_CANNOT_USE_THIS_ON_YOURSELF`. Ends on the char-skills window.
pub(super) fn admin_get_skills(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if target == object_id {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
    } else {
        let src = world
            .objects
            .get_component::<SkillBook>(&target)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        let own = world
            .objects
            .get_component_mut::<SkillBook>(&object_id)
            .map(|book| std::mem::replace(&mut book.0, src))
            .unwrap_or_default();
        world
            .objects
            .add_components(&object_id, AdminSavedSkills(own));
        super::super::stats::passive_skills::refresh_conditioned_passives(world, object_id);
        let name = player_name_or_empty(world, target);
        send_message(
            world,
            client_id,
            &format!("You now have all the skills of {name}."),
        );
        refresh_skill_list(world, object_id);
    }
    show_char_skills(world, client_id, object_id);
}

/// Java `AdminSkill.showMainPage` — the `charskills.htm` management window for
/// the GM's current target (name / level / class name); no player target is
/// `INVALID_TARGET`. Several skill commands end by reopening it.
pub(super) fn show_char_skills(world: &mut World, client_id: u32, gm_oid: i32) {
    let Some(p) = target::current_player(world, gm_oid)
        .and_then(|t| world.objects.get_component::<Player>(&t).cloned())
    else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("class", super::editchar::class_name(world, p.class_id)),
    ];
    super::menu::show_admin_html_replace(world, client_id, "charskills.htm", &r);
}

/// `AdminSkill`'s `//reset_skills` — the other half of `//get_skills`: the
/// targeted player takes the GM's current skills, the GM gets its parked set
/// back ("You must get the skills of someone in order to do this." without
/// one), "[GM]NAME updated your skills." / "You now have all your skills
/// back.". Ends on the char-skills window.
pub(super) fn admin_reset_skills(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let saved = world
        .objects
        .get_component::<AdminSavedSkills>(&object_id)
        .map(|s| s.0.clone());
    if let Some(saved) = saved {
        let gm_skills = world
            .objects
            .get_component::<SkillBook>(&object_id)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        // The player's own skills, swapped for the GM's current set.
        let theirs = world
            .objects
            .get_component_mut::<SkillBook>(&target)
            .map(|book| std::mem::replace(&mut book.0, gm_skills))
            .unwrap_or_default();
        // The GM drops those ids, then takes its own set back.
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id) {
            for id in theirs.keys() {
                book.0.remove(id);
            }
            book.0.extend(saved);
        }
        world
            .objects
            .remove_component::<AdminSavedSkills>(&object_id);
        super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
        super::super::stats::passive_skills::refresh_conditioned_passives(world, object_id);
        let gm_name = player_name_or_empty(world, object_id);
        helpers::send_text(
            world,
            target,
            &format!("[GM]{gm_name} updated your skills."),
        );
        send_message(world, client_id, "You now have all your skills back.");
        refresh_skill_list(world, object_id);
        refresh_skill_list(world, target);
    } else {
        send_message(
            world,
            client_id,
            "You must get the skills of someone in order to do this.",
        );
    }
    show_char_skills(world, client_id, object_id);
}

/// `AdminSkill`'s `//cast` / `//castnow <id> [level]` — apply a skill's effects
/// to the GM's current target (or self). Java's `//cast` runs the full cast
/// (`doCast`, with animation delay) and `//castnow` activates on every target
/// the skill's own target type picks; both land on the same effect pipeline
/// here (Left: no cast bar for the admin path, no target-type resolution).
pub(super) fn admin_cast(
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
fn admin_cast_now(world: &mut World, client_id: u32, gm: i32, skill: &crate::model::skill::Skill) {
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
        crate::game_loop::skills::effects::uncharge_cast_shot(world, gm, skill);
    }
}

/// `skill.getTarget(gm, gm.getTarget(), forceUse, false, …)` for a GM caster.
/// `None` when the GM has no position or player state.
fn resolve_admin_cast_target(
    world: &World,
    gm: i32,
    skill: &crate::model::skill::Skill,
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
    skill: &crate::model::skill::Skill,
) -> bool {
    use crate::game_loop::skills::cast;
    use crate::model::skill::target::OperateType;
    if cast::is_skill_disabled(world, gm, skill)
        || (skill.fly.is_some() && crate::game_loop::abnormal::is_movement_disabled(world, gm))
        || crate::game_loop::skills::effects::skill_use_blocked(world, gm, skill)
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&gm)
    {
        return false;
    }
    let mp_needed = skill.mp_initial_consume
        + crate::game_loop::skills::effects::mp_consume_for(world, gm, skill);
    let Some((cur_hp, cur_mp)) = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&gm)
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
            crate::game_loop::abnormal::is_muted(world, gm)
        } else {
            crate::game_loop::abnormal::is_physical_muted(world, gm)
        };
        if muted {
            return false;
        }
    }
    // The weapon-skill lock spares a GM, and only GMs reach this command.
    if skill.item_consume_id > 0 && skill.item_consume_count > 0 {
        let have = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&gm)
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

/// Java `PlayerClass.getRace()` enum names, by race ordinal, for the races a
/// player class can have (`StringUtil.enumToString` spells them for display).
const PLAYER_RACES: [&str; 7] = [
    "HUMAN", "ELF", "DARK_ELF", "ORC", "DWARF", "KAMAEL", "ERTHEIA",
];

/// `StringUtil.enumToString`: `DARK_ELF` → `Dark Elf`.
fn enum_to_string(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + &c.as_str().to_ascii_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `AdminSkill`'s skill-browser pages and HTML-menu commands:
/// `//skill_list` (`charskills_add.htm`, one button per race),
/// `//skill_race <RACE>` (its classes, coloured by class level),
/// `//skill_class <CLASS> [page]` (the class's complete skill tree, seven per
/// page), `//skill_add_list <CLASS> <skillId> [page]` (the levels of one skill,
/// each an `admin_add_skill` link), `//skill_index <n>` (`skills/<n>.htm`) and
/// `//remove_skills <page>` (the per-character remove list). A bare
/// `//skill_index` or `//remove_skills` does nothing (Java's
/// `StringIndexOutOfBoundsException`); an unknown race or class name likewise.
pub(super) fn admin_skill_menu(world: &mut World, client_id: u32, command: &str, args: &[&str]) {
    match command {
        "admin_remove_skills" => {
            if let Some(page) = args.first().and_then(|p| p.parse::<i64>().ok()) {
                remove_skills_page(world, client_id, page.max(0) as usize);
            }
        }
        "admin_skill_index" => {
            if !args.is_empty() {
                super::menu::show_admin_html(
                    world,
                    client_id,
                    &format!("skills/{}.htm", args.join(" ")),
                );
            }
        }
        "admin_skill_race" => match args {
            [race] => {
                if let Some(ordinal) = PLAYER_RACES.iter().position(|r| r == race) {
                    skill_race_page(world, client_id, ordinal as i32);
                }
            }
            _ => skill_list_page(world, client_id),
        },
        "admin_skill_class" => match args.first() {
            Some(name) => {
                let page = match args.get(1).map(|p| p.parse::<i32>()) {
                    None => 0,
                    Some(Ok(p)) => p,
                    Some(Err(_)) => return,
                };
                if let Some(class_id) = crate::model::class_names::class_id_by_name(name) {
                    skill_class_page(world, client_id, class_id, page);
                }
            }
            None => skill_list_page(world, client_id),
        },
        "admin_skill_add_list" => match args.first() {
            Some(name) => {
                let skill_id = match args.get(1).map(|p| p.parse::<i32>()) {
                    None => 1,
                    Some(Ok(p)) => p,
                    Some(Err(_)) => return,
                };
                let page = match args.get(2).map(|p| p.parse::<i32>()) {
                    None => 0,
                    Some(Ok(p)) => p,
                    Some(Err(_)) => return,
                };
                if let Some(class_id) = crate::model::class_names::class_id_by_name(name) {
                    skill_add_list_page(world, client_id, class_id, skill_id, page);
                }
            }
            None => skill_list_page(world, client_id),
        },
        // `admin_skill_list`.
        _ => skill_list_page(world, client_id),
    }
}

/// `adminAddSkills`: the races in `PlayerClass.values()` order of first
/// appearance.
fn skill_list_page(world: &World, client_id: u32) {
    let mut races: Vec<i32> = Vec::new();
    for class_id in crate::model::class_names::all_class_ids() {
        if let Some(race) = crate::model::class_names::class_race(class_id)
            && race >= 0
            && !races.contains(&race)
        {
            races.push(race);
        }
    }
    let mut sb = String::new();
    for race in races {
        let Some(name) = PLAYER_RACES.get(race as usize) else {
            continue;
        };
        sb.push_str(&format!(
            "<tr><td><Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass admin_skill_race {name}\">{}</Button></td></tr>",
            enum_to_string(name)
        ));
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_add.htm",
        &[("racelist", sb)],
    );
}

/// `adminAddRaceSkills`: the race's classes that have a skill tree.
fn skill_race_page(world: &World, client_id: u32, race: i32) {
    let mut sb = String::new();
    for class_id in crate::model::class_names::all_class_ids() {
        if crate::model::class_names::class_race(class_id) != Some(race)
            || world.data.skill_trees.complete_entries(class_id).is_empty()
        {
            continue;
        }
        let color = match crate::model::class_names::class_level(class_id) {
            1 => "999999",
            2 => "F2B705",
            3 => "F26005",
            4 => "FF0022",
            _ => "777777",
        };
        let enum_name = crate::model::class_names::class_name(class_id).unwrap_or_default();
        sb.push_str(&format!(
            "<tr><td><Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass admin_skill_class {enum_name}\"><font color=\"{color}\">{}</font></Button></td></tr>",
            super::editchar::class_name(world, class_id)
        ));
    }
    let race_name = enum_to_string(PLAYER_RACES.get(race as usize).copied().unwrap_or_default());
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_race.htm",
        &[("racename", race_name), ("classlist", sb)],
    );
}

/// `AdminSkill.PAGE_LIMIT`.
const SKILL_PAGE_LIMIT: usize = 7;

/// `PageBuilder.build()` with the default page handler and `ButtonsStyle`
/// over `rows` (already rendered): the body for `page` and the `%pages%`
/// fill (empty for a single page). Java's body handler never advances its
/// `row` counter, so every row came out on the black background; the port
/// stripes them as the counter means to (J, fixed).
fn paged(rows: &[String], page: i32, bypass: &str) -> (String, String) {
    let n = rows.len();
    let pages = n.div_ceil(SKILL_PAGE_LIMIT) as i32;
    let current = if page > pages { pages - 1 } else { page.max(0) };
    let start = (SKILL_PAGE_LIMIT as i32 * current).max(0) as usize;
    let mut body = String::new();
    for (i, row) in rows.iter().skip(start).take(SKILL_PAGE_LIMIT).enumerate() {
        body.push_str(if i % 2 == 0 {
            "<table width=\"295\" bgcolor=\"000000\">"
        } else {
            "<table width=\"295\">"
        });
        body.push_str(row);
    }
    let pager = if pages > 1 {
        format!(
            "<table width=280 cellspacing=0><tr>{}</tr></table>",
            super::spawn::default_pager(bypass, current, pages)
        )
    } else {
        String::new()
    };
    (body, pager)
}

/// `adminAddClassSkills`: one row per skill id of the class's complete tree
/// (Java collects them in a `HashSet`, so its order is unspecified; sorted by
/// id here so the pages read the same twice running).
fn skill_class_page(world: &World, client_id: u32, class_id: i32, page: i32) {
    let enum_name = crate::model::class_names::class_name(class_id).unwrap_or_default();
    let mut ids: Vec<i32> = world
        .data
        .skill_trees
        .complete_entries(class_id)
        .iter()
        .map(|s| s.skill_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let rows: Vec<String> = ids
        .into_iter()
        .filter_map(|id| world.data.skill_data.get(id, 1))
        .map(|skill| {
            format!(
                "<tr><td height=40 width=40><img src=\"{}\" width=32 height=32></td><td width=190><font color=\"B09878\"><a action=\"bypass admin_skill_add_list {enum_name} {}\">{} ({})</a></font></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>",
                skill.icon, skill.id, skill.name, skill.id
            )
        })
        .collect();
    let (body, pages) = paged(
        &rows,
        page,
        &format!("bypass admin_skill_class {enum_name}"),
    );
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_class.htm",
        &[
            ("classname", super::editchar::class_name(world, class_id)),
            ("skilllist", body),
            ("pages", pages),
        ],
    );
}

/// `adminAddClassSkillList`: the levels of `skill_id` in the class's complete
/// tree, in level order, each an `admin_add_skill <id> <level>` link.
fn skill_add_list_page(world: &World, client_id: u32, class_id: i32, skill_id: i32, page: i32) {
    let enum_name = crate::model::class_names::class_name(class_id).unwrap_or_default();
    let mut levels: Vec<i32> = world
        .data
        .skill_trees
        .complete_entries(class_id)
        .iter()
        .filter(|s| s.skill_id == skill_id)
        .map(|s| s.skill_level)
        .collect();
    levels.sort_unstable();
    levels.dedup();
    let rows: Vec<String> = levels
        .into_iter()
        .filter_map(|lvl| world.data.skill_data.get(skill_id, lvl))
        .map(|skill| {
            format!(
                "<tr><td height=40 width=40><img src=\"{}\" width=32 height=32></td><td width=190><font color=\"B09878\"><a action=\"bypass admin_add_skill {} {}\">{} ({})</a></font></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>",
                skill.icon, skill.id, skill.level, skill.name, skill.level
            )
        })
        .collect();
    let (body, pages) = paged(
        &rows,
        page,
        &format!("bypass admin_skill_add_list {enum_name} {skill_id}"),
    );
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_add_list.htm",
        &[
            ("skillid", skill_id.to_string()),
            ("skilllist", body),
            ("classId", enum_name.to_string()),
            ("pages", pages),
        ],
    );
}

/// Java `AdminSkill.removeSkillsPage` — the per-character, paginated skill list
/// a GM clicks a skill out of. It is built in code rather than from a file
/// because every row is a `bypass -h admin_remove_skill <id>` for a skill that
/// particular character happens to know.
///
/// Java's paging is off-by-one in a way worth keeping: `maxPages` counts pages
/// from 0, the links are written `P1..Pn` but pass `x` (0-based), and a `page`
/// past the end is clamped to `maxPages` — which is one *past* the last valid
/// index, so the highest link yields an empty table rather than the last page.
/// Reproduced as-is; a GM clicking the last link sees what they see upstream.
///
/// The GM's target must be a player (`THAT_IS_AN_INCORRECT_TARGET` otherwise —
/// a different message from the `INVALID_TARGET` the sibling pages use).
fn remove_skills_page(world: &mut World, client_id: u32, page: usize) {
    let gm = world.player_oid(client_id).unwrap_or(0);
    let Some(target) = target::current_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&target).cloned() else {
        send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    // Java iterates `getAllSkills()`, whose order is the skill map's. Sort so a
    // GM sees a stable list between refreshes rather than hash order.
    let mut skills: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&target)
        .map(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect())
        .unwrap_or_default();
    skills.sort_unstable();

    const PER_PAGE: usize = 30;
    let mut max_pages = skills.len() / PER_PAGE;
    if skills.len() > (PER_PAGE * max_pages) {
        max_pages += 1;
    }
    let page = page.min(max_pages);
    let start = (PER_PAGE * page).min(skills.len());
    let end = (start + PER_PAGE).min(skills.len());

    let mut html = String::with_capacity(600 + (end - start) * 120);
    html.push_str(
        "<html><body><table width=260><tr><td width=40><button value=\"Main\" action=\"bypass admin_admin\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center>Character Selection Menu</center></td><td width=40><button value=\"Back\" action=\"bypass -h admin_show_skills\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br><br><center>Editing <font color=\"LEVEL\">",
    );
    html.push_str(&p.name);
    html.push_str("</font></center><br><table width=270><tr><td>Lv: ");
    html.push_str(&p.level.to_string());
    html.push(' ');
    html.push_str(&super::editchar::class_name(world, p.class_id));
    html.push_str("</td></tr></table><br><table width=270><tr><td>Note: Do not forget that modifying players skills can</td></tr><tr><td>ruin the game...</td></tr></table><br><center>Click on the skill you wish to remove:</center><br><center><table width=270><tr>");
    for x in 0..max_pages {
        html.push_str(&format!(
            "<td><a action=\"bypass -h admin_remove_skills {x}\">P{}</a></td>",
            x + 1
        ));
    }
    html.push_str("</tr></table></center><br><table width=270><tr><td width=80>Name:</td><td width=60>Level:</td><td width=40>Id:</td></tr>");
    for &(id, lvl) in &skills[start..end] {
        let name = world
            .data
            .skill_data
            .get(id, lvl)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        html.push_str(&format!(
            "<tr><td width=80><a action=\"bypass -h admin_remove_skill {id}\">{name}</a></td><td width=60>{lvl}</td><td width=40>{id}</td></tr>"
        ));
    }
    html.push_str("</table><br><center><table>Remove skill by ID :<tr><td>Id: </td><td><edit var=\"id_to_remove\" width=110></td></tr></table></center><center><button value=\"Remove skill\" action=\"bypass -h admin_remove_skill $id_to_remove\" width=110 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center><br><center><button value=\"Back\" action=\"bypass -h admin_current_player\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>");
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// Java `Player.sendSkillList()`: the `SkillList`, then the `AcquireSkillList`
/// (the learnable skills at the player's level now). Without the second the
/// client's skill window keeps the learn tree it built at login: after a
/// level-up the skills that became learnable stayed under "Skill to be
/// Learned", where a click does nothing.
pub(crate) fn refresh_skill_list(world: &World, target: i32) {
    let Some(cid) = helpers::client_for_player(world, target) else {
        return;
    };
    let Some(packet) = helpers::skill_list_packet(world, target) else {
        return;
    };
    send_to_client(world, cid, packet);
    crate::game_loop::character::subclass::send_acquire_skill_list(world, target);
}

/// Java's `e.getMessage()` for a token read that failed: a missing token is a
/// `NoSuchElementException` with no message ("null"), a non-number Java's
/// `NumberFormatException` text.
fn java_parse_error(token: Option<&str>) -> String {
    match token {
        None => "null".to_string(),
        Some(t) => format!("For input string: \"{t}\""),
    }
}

/// The first of `tokens` that does not parse as an `i32` (or `None` past the
/// end), for [`java_parse_error`].
fn first_bad<'a>(args: &[&'a str], wanted: usize) -> Option<&'a str> {
    (0..wanted)
        .map(|i| args.get(i).copied())
        .find(|t| t.is_none_or(|t| t.parse::<i32>().is_err()))
        .flatten()
}

/// `AdminBuffs`'s `//buff <skillId> [level]` — Java `skill.applyEffects(gm,
/// target)` (instant and continuous effects) on the GM's **creature target**
/// (`THAT_IS_AN_INCORRECT_TARGET` without one). The level defaults to the
/// skill's highest; "Admin buffing NAME (id,level)".
pub(super) fn admin_buff(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(target) = target::current(world, object_id).filter(|t| {
        world
            .objects
            .has_component::<crate::model::components::stats::Vitals>(t)
    }) else {
        send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    let usage = "Usage: //buff <skillId> <skillLevel>";
    if args.is_empty() {
        send_message(world, client_id, "Skill Id and level are not specified.");
        send_message(world, client_id, usage);
        return;
    }
    let wanted = args.len().min(2);
    let (Some(skill_id), level) = (
        nth_arg::<i32>(args, 0),
        args.get(1).map(|l| l.parse::<i32>().ok()),
    ) else {
        send_message(
            world,
            client_id,
            &format!(
                "Failed buffing: {}",
                java_parse_error(first_bad(args, wanted))
            ),
        );
        send_message(world, client_id, usage);
        return;
    };
    let level = match level {
        None => world.data.skill_data.max_level(skill_id),
        Some(Some(l)) => l,
        Some(None) => {
            send_message(
                world,
                client_id,
                &format!(
                    "Failed buffing: {}",
                    java_parse_error(first_bad(args, wanted))
                ),
            );
            send_message(world, client_id, usage);
            return;
        }
    };
    let Some(skill) = skill_by_id(world, skill_id, level) else {
        send_message(
            world,
            client_id,
            &format!("Skill with id: {skill_id}, level: {level} not found."),
        );
        return;
    };
    send_message(
        world,
        client_id,
        &format!("Admin buffing {} ({skill_id},{level})", skill.name),
    );
    crate::game_loop::skills::effects::apply_skill_effects(world, object_id, target, &skill);
}

/// `AdminBuffs`'s `//getbuffs` — the target's active buffs (Java
/// `showBuffs`).
pub(super) fn admin_getbuffs(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    show_buffs(world, client_id, object_id, args, false);
}

/// `AdminBuffs`'s `//getbuffs_ps` — the passive page of the same window.
pub(super) fn admin_getbuffs_ps(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    show_buffs(world, client_id, object_id, args, true);
}

/// Java `AdminBuffs.PAGE_LIMIT`.
const BUFF_PAGE_SIZE: usize = 7;

/// A creature's display name for the buff windows (player or NPC).
fn creature_name(world: &World, oid: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        return Some(p.name.clone());
    }
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&oid)?;
    Some(npc.template(world)?.name.clone())
}

/// `PageBuilder`'s window over `total` entries: the clamped current page,
/// the page count, and the first entry index.
fn buff_page(page: i32, total: usize) -> (i32, i32, usize) {
    let pages = total.div_ceil(BUFF_PAGE_SIZE) as i32;
    // Java's clamp tests `>`, not `>=` (see `flags::show_ave_menu`).
    let current = if page > pages { pages - 1 } else { page.max(0) };
    let start = (BUFF_PAGE_SIZE as i32 * current).max(0) as usize;
    (current, pages, start)
}

fn pager_html(bypass: &str, current: i32, pages: i32) -> String {
    if pages > 1 {
        format!(
            "<table width=280 cellspacing=0><tr>{}</tr></table>",
            super::spawn::default_pager(bypass, current, pages)
        )
    } else {
        String::new()
    }
}

/// Java `AdminBuffs.showBuffs`: the target's buffs (or passives) **grouped
/// by skill**, seven to a page, each linking to `//viewskilleffects` and
/// carrying an `X` cancel button, in `getbuff_skills.htm`.
fn show_buffs(world: &mut World, client_id: u32, object_id: i32, args: &[&str], passive: bool) {
    // `//getbuffs <playername> [page]` wins over the target; otherwise any
    // Creature target (the shift-click NPC window's `Buffs` button).
    let target = match args.first() {
        Some(name) => match super::find_online_player(world, name) {
            Some(oid) => oid,
            None => {
                send_message(
                    world,
                    client_id,
                    &format!("The player {name} is not online."),
                );
                return;
            }
        },
        None => match target::current(world, object_id).filter(|oid| {
            world.objects.has_component::<Player>(oid)
                || world.objects.has_component::<crate::model::npc::Npc>(oid)
        }) {
            Some(oid) => oid,
            None => {
                crate::game_loop::helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    crate::network::server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET,
                );
                return;
            }
        },
    };
    let page: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    show_buffs_of(world, client_id, target, page, passive);
}

/// The body of Java `showBuffs` for a resolved creature.
fn show_buffs_of(world: &mut World, client_id: u32, target: i32, page: i32, passive: bool) {
    let name = creature_name(world, target).unwrap_or_default();
    let now = world.tick;

    // `Map<Skill, Integer>`: one entry per skill (id and level), holding the
    // longest remaining time among its entries (F19).
    let mut skills: Vec<(i32, i32, u64)> = Vec::new();
    if let Some(buffs) = world.objects.get_component::<Buffs>(&target) {
        for b in buffs.0.iter().filter(|x| x.passive == passive) {
            let secs = b.expires_at_tick.saturating_sub(now) / 10;
            match skills
                .iter_mut()
                .find(|(id, lvl, _)| *id == b.skill_id && *lvl == b.skill_level)
            {
                Some(entry) => entry.2 = entry.2.max(secs),
                None => skills.push((b.skill_id, b.skill_level, secs)),
            }
        }
    }
    let (current, pages, start) = buff_page(page, skills.len());
    let mut rows = String::new();
    for (row, (id, level, secs)) in skills.iter().skip(start).take(BUFF_PAGE_SIZE).enumerate() {
        let skill = world.data.skill_data.get(*id, *level);
        let sname = skill.map(|s| s.name.clone()).unwrap_or_default();
        let icon = skill.map(|s| s.icon.clone()).unwrap_or_default();
        let op = skill.map(|s| s.operate_type);
        let is_passive = op == Some(crate::model::skill::target::OperateType::Passive);
        let is_toggle = op == Some(crate::model::skill::target::OperateType::Toggle);
        rows.push_str(if row % 2 == 0 {
            "<table width=\"295\" bgcolor=\"000000\">"
        } else {
            "<table width=\"295\">"
        });
        rows.push_str(&format!(
            "<tr><td height=40 width=40><img src=\"{icon}\" width=32 height=32></td><td width={}><font color=\"B09878\"><a action=\"bypass admin_viewskilleffects{} {target} {id} {level}\">{sname}",
            if is_passive { "850" } else { "650" },
            if passive { "_ps" } else { "" },
        ));
        if !sname.contains("Lv") && !sname.contains("Level") {
            rows.push_str(&format!(" Lv. {level}"));
        }
        let time = if is_passive {
            String::new()
        } else if is_toggle {
            "T".to_string()
        } else {
            format!("{secs}s")
        };
        rows.push_str(&format!(
            " ({id})</a></font></td><td fixwidth={} height=32 valign=\"center\" align=\"center\">{time}</td><td><table><tr><td height=5></td></tr><tr><td fixwidth=360><button value=\"X\" action=\"bypass admin_stopbuff {target} {id}\" width=30 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>",
            if is_passive { "1" } else { "200" },
        ));
    }
    let r: Vec<(&str, String)> = vec![
        (
            "pages",
            pager_html(
                &format!(
                    "bypass admin_getbuffs{}{name}",
                    if passive { "_ps " } else { " " }
                ),
                current,
                pages,
            ),
        ),
        (
            "buffsText",
            if passive {
                "Hide Passives".into()
            } else {
                "Show Passives".into()
            },
        ),
        (
            "passives",
            if passive { String::new() } else { "_ps".into() },
        ),
        ("targetName", name),
        ("targetObjId", target.to_string()),
        ("buffs", rows),
        ("skillSize", skills.len().to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "getbuff_skills.htm", &r);
}

/// `AdminBuffs`'s `//viewskilleffects[_ps] <objectId> <skillId> <skillLevel>
/// [page]`: one row per effect of that skill's entries on the target, in
/// `getbuff_effects.htm`.
pub(super) fn admin_viewskilleffects(
    world: &mut World,
    client_id: u32,
    args: &[&str],
    passive: bool,
) {
    let parsed = (|| {
        Some((
            args.first()?.parse::<i32>().ok()?,
            args.get(1)?.parse::<i32>().ok()?,
            args.get(2)?.parse::<i32>().ok()?,
            args.get(3).map_or(Some(0), |p| p.parse::<i32>().ok())?,
        ))
    })();
    let Some((target, skill_id, skill_level, page)) = parsed else {
        let bad = (0..args.len().max(3))
            .map(|i| args.get(i).copied())
            .find(|t| t.is_none_or(|t| t.parse::<i32>().is_err()))
            .flatten();
        send_message(
            world,
            client_id,
            &format!("Failed viewing skill effects: {}", java_parse_error(bad)),
        );
        send_message(
            world,
            client_id,
            "Usage: //viewskilleffects <objectId skillId skillLevel>",
        );
        return;
    };
    let Some(name) = creature_name(world, target) else {
        send_message(
            world,
            client_id,
            &format!("Target with object id {target} not found."),
        );
        return;
    };
    let now = world.tick;
    let skill = world.data.skill_data.get(skill_id, skill_level);
    let sname = skill.map(|s| s.name.clone()).unwrap_or_default();
    let effect_names: Vec<String> = skill.map(|s| s.effect_names.clone()).unwrap_or_default();
    let op = skill.map(|s| s.operate_type);
    // The matching entries (Java `BuffInfo`s); each lists every effect.
    let entries: Vec<u64> = world
        .objects
        .get_component::<Buffs>(&target)
        .map(|b| {
            b.0.iter()
                .filter(|x| {
                    x.passive == passive && x.skill_id == skill_id && x.skill_level == skill_level
                })
                .map(|x| x.expires_at_tick.saturating_sub(now) / 10)
                .collect()
        })
        .unwrap_or_default();
    let count = entries.len() * effect_names.len();
    let (current, pages, start) = buff_page(page, entries.len());
    let time_of = |secs: u64| match op {
        Some(crate::model::skill::target::OperateType::Toggle) => "T".to_string(),
        Some(crate::model::skill::target::OperateType::Passive) => "P".to_string(),
        _ => format!("{secs}s"),
    };
    let mut rows = String::new();
    for (row, secs) in entries.iter().skip(start).take(BUFF_PAGE_SIZE).enumerate() {
        for effect in &effect_names {
            rows.push_str(if row % 2 == 0 {
                "<table width=\"295\" bgcolor=\"000000\">"
            } else {
                "<table width=\"295\">"
            });
            rows.push_str(&format!(
                "<tr><td width=750>{sname} Lv. {skill_level} ({effect})</td><td width=180><center>{}</center></td><td width=200><button value=\"X\" action=\"bypass admin_stopbuff {target} {skill_id}\" width=30 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>",
                time_of(*secs),
            ));
        }
    }
    let r: Vec<(&str, String)> = vec![
        (
            "pages",
            pager_html(
                &format!(
                    "bypass admin_viewskilleffects{}{target} {skill_id} {skill_level}",
                    if passive { "_ps " } else { " " }
                ),
                current,
                pages,
            ),
        ),
        (
            "buffsText",
            if passive {
                "Hide Passives".into()
            } else {
                "Show Passives".into()
            },
        ),
        (
            "passives",
            if passive { String::new() } else { "_ps".into() },
        ),
        ("targetName", name),
        ("targetObjId", target.to_string()),
        ("buffs", rows),
        ("effectSize", count.to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "getbuff_effects.htm", &r);
}

/// `AdminBuffs`'s `//areacancel <radius>` — clear every timed buff from all
/// players within `radius` (Java `Creature::stopAllEffects`).
pub(super) fn admin_areacancel(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(radius) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //areacancel <radius>");
        return;
    };
    for oid in super::creatures_in_range(world, object_id, radius, true, false) {
        crate::game_loop::skills::effects::expire_active_buffs(world, oid);
    }
    send_message(
        world,
        client_id,
        &format!("All effects canceled within radius {radius}"),
    );
}

/// `AdminBuffs`'s `//removereuse [name]` — clear all skill reuse timers for the
/// targeted or named player and resend `SkillCoolTime`.
pub(super) fn admin_removereuse(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let result = removereuse(world, client_id, object_id, args);
    guard::finish(world, client_id, result);
}

fn removereuse(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    // The two lookups refuse differently: a named player who is offline gets
    // free text, an unresolved selection gets THAT_IS_AN_INCORRECT_TARGET.
    let target = match args.first() {
        Some(name) => super::find_online_player(world, name)
            .or_msg(format!("The player {name} is not online."))?,
        None => {
            target::current_player(world, object_id).or_sm(sm_ids::THAT_IS_AN_INCORRECT_TARGET)?
        }
    };
    if let Some(reuses) = world
        .objects
        .get_component_mut::<crate::model::components::skills::Reuses>(&target)
    {
        reuses.0.clear();
    }
    if let Some(cid) = helpers::client_for_player(world, target)
        && let Some(reuses) = world
            .objects
            .get_component::<crate::model::components::skills::Reuses>(&target)
    {
        let packet = crate::network::server_packets::skill_cool_time(
            reuses,
            world.tick,
            &world.data.skill_data,
        );
        send_to_client(world, cid, packet);
    }
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("Skill reuse was removed from {name}."),
    );
    Ok(())
}

/// `AdminBuffs`'s `//stopbuff <objectId> <skillId>` (the `X` buttons of the
/// buff windows) — stop that skill's effects on the creature with that object
/// id ("Removed skill ID: N effects from NAME (oid)." when it had them), then
/// reopen its buff window. A bad or missing number is Java's "Failed removing
/// effect: …" and the usage line; an unknown object id does nothing.
pub(super) fn admin_stopbuff(world: &mut World, client_id: u32, args: &[&str]) {
    let (Some(target), Some(skill_id)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1)) else {
        send_message(
            world,
            client_id,
            &format!(
                "Failed removing effect: {}",
                java_parse_error(first_bad(args, 2))
            ),
        );
        send_message(world, client_id, "Usage: //stopbuff <objectId> <skillId>");
        return;
    };
    let Some(name) = creature_name(world, target) else {
        return;
    };
    if skill_id <= 0 {
        return;
    }
    if crate::game_loop::skills::abnormal::has_buff(world, target, skill_id) {
        crate::game_loop::skills::effects::handle_buff_expire(world, target, skill_id);
        send_message(
            world,
            client_id,
            &format!("Removed skill ID: {skill_id} effects from {name} ({target})."),
        );
    }
    show_buffs_of(world, client_id, target, 0, false);
}

/// `AdminBuffs`'s `//stopallbuffs <objectId>` (confirmDlg) — `stopAllEffects`
/// on that creature (passive pumps are kept), "Removed all effects from NAME
/// (oid)", then its buff window.
pub(super) fn admin_stopallbuffs(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(target) = nth_arg::<i32>(args, 0) else {
        send_message(
            world,
            client_id,
            &format!(
                "Failed removing all effects: {}",
                java_parse_error(first_bad(args, 1))
            ),
        );
        send_message(world, client_id, "Usage: //stopallbuffs <objectId>");
        return;
    };
    let Some(name) = creature_name(world, target) else {
        return;
    };
    crate::game_loop::skills::effects::expire_active_buffs(world, target);
    send_message(
        world,
        client_id,
        &format!("Removed all effects from {name} ({target})"),
    );
    show_buffs_of(world, client_id, target, 0, false);
}

/// `AdminBuffs`'s `//viewblockedeffects <objectId>` — the abnormal types the
/// creature's live `BlockAbnormalSlot` effects block, as Java's built page.
pub(super) fn admin_viewblockedeffects(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(target) = nth_arg::<i32>(args, 0) else {
        send_message(
            world,
            client_id,
            &format!(
                "Failed viewing blocked effects: {}",
                java_parse_error(first_bad(args, 1))
            ),
        );
        send_message(world, client_id, "Usage: //viewblockedeffects <objectId>");
        return;
    };
    let Some(name) = creature_name(world, target) else {
        send_message(
            world,
            client_id,
            &format!("Target with object id {target} not found."),
        );
        return;
    };
    // Java's `Set<AbnormalType>` has no order; sorted here.
    let mut blocked: Vec<String> = world
        .objects
        .get_component::<Buffs>(&target)
        .map(|b| {
            b.0.iter()
                .flat_map(|x| x.blocked_abnormals.iter().cloned())
                .collect()
        })
        .unwrap_or_default();
    blocked.sort();
    blocked.dedup();
    let back = if world.objects.has_component::<Player>(&target) {
        format!(" {name}")
    } else {
        String::new()
    };
    let mut html = format!(
        "<html><table width=\"100%\"><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center><font color=\"LEVEL\">Blocked effects of {name}</font></td><td width=45><button value=\"Back\" action=\"bypass admin_getbuffs{back}\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br>"
    );
    if !blocked.is_empty() {
        html.push_str("<br>Blocked buff slots: ");
        for slot in &blocked {
            html.push_str("<br>");
            html.push_str(slot);
        }
    }
    html.push_str("</html>");
    super::menu::send_admin_html_content(world, client_id, &html);
}
