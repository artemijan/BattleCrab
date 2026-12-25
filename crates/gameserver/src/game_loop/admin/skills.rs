//! Skill & buff commands — `AdminSkill`'s `//add_skill`/`//remove_skill` and
//! `AdminBuffs`' `//buff`/`//getbuffs`/`//stopbuff`/`//stopallbuffs`.

use super::guard::{self, Guard, OrReject};
use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{nth_arg, send_sm_bare_to_client};
use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers};
use data::model::Player;
use data::model::components::skills::SkillBook;
use network::server_packets::sm_ids;

use super::send_message;
use crate::game_loop::combat::target;

pub(super) mod buffs;
pub(super) mod cast;
pub(super) mod menu;

use menu::remove_skills_page;

/// `AdminSkill.adminSkills`: the GM's own skill set, parked by `//get_skills`
/// so `//reset_skills` can give it back. Java keeps one static array for the
/// whole server, so a second GM's `//get_skills` overwrote the first one's
/// skills (J, fixed: one per GM).
#[derive(bevy_ecs::component::Component, Debug, Clone, Default)]
pub struct AdminSavedSkills(pub rustc_hash::FxHashMap<i32, i32>);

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
        .remove_component::<data::model::components::skills::AdminSessionSkills>(&object_id)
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
    let replaced: rustc_hash::FxHashSet<i32> = world
        .objects
        .get_component::<data::model::components::skills::ReplacedSkills>(&target)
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
    use network::server_packets::SmParam;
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
        (
            "class",
            super::editchar::find::class_name(world, p.class_id),
        ),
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
