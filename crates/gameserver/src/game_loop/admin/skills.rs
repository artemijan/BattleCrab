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

#[derive(bevy_ecs::component::Component, Debug, Clone, Default)]
pub struct AdminSavedSkills(pub rustc_hash::FxHashMap<i32, i32>);

pub(super) fn admin_add_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(target) = target::current_player(world, object_id) else {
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
    // Without this a passive added here stays inert until an equip change or
    // relog.
    super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
    refresh_skill_list(world, target);
    let target_name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You gave the skill {skill_name} to {target_name}."),
    );
    refresh_skill_list(world, object_id);
    show_char_skills(world, client_id, object_id);
}

pub(super) fn admin_remove_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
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
    // Session-only: the skill is not stored.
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
        .map_or_default(|b| b.0.clone());
    let replaced = crate::game_loop::skills::replaced_skills(world, target);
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
    if world
        .clans
        .get(&clan_id)
        .is_none_or(|c| c.leader_id != target)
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

pub(super) fn admin_remove_all_skills(world: &mut World, client_id: u32, object_id: i32) {
    let result = remove_all_skills(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

/// Clan skills live in the transient `ClanSkills`; the clan still owns them and
/// they re-apply on relog.
pub(super) fn strip_all_skills(world: &mut World, target: i32) {
    crate::game_loop::skills::effects::expire_buffs_where(world, target, |_, _| true);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        book.0.clear();
    }
    clans::remove_clan_skills_from_member(world, target);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, target);
}

fn remove_all_skills(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    strip_all_skills(world, target);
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

fn take_skills_of(world: &mut World, source: i32, taker: i32) -> rustc_hash::FxHashMap<i32, i32> {
    let skills = world
        .objects
        .get_component::<SkillBook>(&source)
        .map_or_default(|b| b.0.clone());
    world
        .objects
        .get_component_mut::<SkillBook>(&taker)
        .map_or_default(|book| std::mem::replace(&mut book.0, skills))
}

pub(super) fn admin_get_skills(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if target == object_id {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
    } else {
        let own = take_skills_of(world, target, object_id);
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
        let theirs = take_skills_of(world, object_id, target);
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

/// Without `AcquireSkillList` the client keeps the learn tree it built at
/// login.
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

fn java_parse_error(token: Option<&str>) -> String {
    match token {
        None => "null".to_string(),
        Some(t) => format!("For input string: \"{t}\""),
    }
}

fn first_bad<'a>(args: &[&'a str], wanted: usize) -> Option<&'a str> {
    (0..wanted)
        .map(|i| args.get(i).copied())
        .find(|t| t.is_none_or(|t| t.parse::<i32>().is_err()))
        .flatten()
}
