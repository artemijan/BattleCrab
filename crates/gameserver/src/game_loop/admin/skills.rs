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

/// `AdminSkill`'s `//add_skill <id> [level]` — grant a skill to the targeted
/// player (or self) and refresh their skill list.
///
/// (A marker here claimed passives only applied on the next recompute. They
/// have applied immediately since the `refresh_conditioned_passives` call
/// below — the marker was describing the code as it was before its own
/// function body.)
pub(super) fn admin_add_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(skill_id) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //add_skill <id> [level]");
        return;
    };
    let level = nth_arg::<i32>(args, 1).unwrap_or(1).max(1);
    if world.data.skill_data.get(skill_id, level).is_none() {
        send_message(
            world,
            client_id,
            &format!("Skill {skill_id} level {level} does not exist."),
        );
        return;
    }
    let target = target::current_player(world, object_id).unwrap_or(object_id);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        book.0.insert(skill_id, level);
    }
    // Java's `addSkill` applies a passive's effects as it is learned. Without
    // this a `//add_skill`-ed passive sat inert until the next equip change or
    // relog, which makes testing one look like the skill is broken.
    super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
    refresh_skill_list(world, target);
    // Java tells both sides by name, and refreshes the *admin's* skill list too
    // (`activeChar.sendSkillList()`) — harmless when the GM granted to someone
    // else, load-bearing when they granted to themselves through a target.
    let skill_name = world
        .data
        .skill_data
        .get(skill_id, level)
        .map(|s| s.name.clone())
        .unwrap_or_default();
    if let Some(tc) = helpers::client_for_player(world, target) {
        send_message(
            world,
            tc,
            &format!("Admin gave you the skill {skill_name}."),
        );
    }
    let target_name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You gave the skill {skill_name} to {target_name}."),
    );
    refresh_skill_list(world, object_id);
    show_char_skills(world, client_id, target);
}

/// `AdminSkill`'s `//remove_skill <id>` — remove a skill from the targeted
/// player (or self).
pub(super) fn admin_remove_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(skill_id) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //remove_skill <id>");
        return;
    };
    let target = target::current_player(world, object_id).unwrap_or(object_id);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        book.0.remove(&skill_id);
    }
    super::super::stats::passive_skills::refresh_conditioned_passives(world, target);
    refresh_skill_list(world, target);
    send_message(world, client_id, &format!("Removed skill {skill_id}."));
    show_char_skills(world, client_id, target);
}

/// `AdminSkill`'s `//setskill <id> <level>` — add a skill to the GM
/// themselves (Java always targets `activeChar`), then refresh their list.
pub(super) fn admin_setskill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let (Some(id), Some(level)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1)) else {
        send_message(world, client_id, "Usage: //setskill <id> <level>");
        return;
    };
    if world.data.skill_data.get(id, level).is_none() {
        send_message(
            world,
            client_id,
            &format!("No such skill found. Id: {id} Level: {level}"),
        );
        return;
    }
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id) {
        book.0.insert(id, level);
    }
    refresh_skill_list(world, object_id);
    send_message(
        world,
        client_id,
        &format!("You added yourself skill {id} level {level}."),
    );
}

/// `AdminSkill`'s `//give_all_skills` / `//give_all_skills_fs` — grant the
/// targeted player every skill their class can learn at their level (Java
/// `giveAvailableSkills`). Reuses the class-tree grant path. The `_fs`
/// (forgotten-scroll) variant is identical here — forgotten-scroll skills
/// aren't modelled separately yet.
pub(super) fn admin_give_all_skills(world: &mut World, client_id: u32, object_id: i32) {
    let result = give_all_skills(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn give_all_skills(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    super::death::reward_skills(world, target);
    refresh_skill_list(world, target);
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("Gave available skills to {name}."),
    );
    show_char_skills(world, client_id, target);
    Ok(())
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

/// `AdminSkill`'s `//remove_all_skills` — strip every skill from the targeted
/// player.
pub(super) fn admin_remove_all_skills(world: &mut World, client_id: u32, object_id: i32) {
    let result = remove_all_skills(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn remove_all_skills(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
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
    refresh_skill_list(world, target);
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You have removed all skills from {name}."),
    );
    show_char_skills(world, client_id, target);
    Ok(())
}

/// `AdminSkill`'s `//get_skills` — replace the GM's skill set with the targeted
/// player's (Java `adminGetSkills`: removes the GM's own skills, then adds the
/// target's; `//reset_skills` re-derives class skills). Ends on the char-skills
/// window (Java `showMainPage`).
pub(super) fn admin_get_skills(world: &mut World, client_id: u32, object_id: i32) {
    let result = get_skills(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn get_skills(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    // Java refuses self-targeting with free text, not a system message.
    (target != object_id)
        .then_some(())
        .or_msg("You cannot use this on yourself.")?;
    let src = world
        .objects
        .get_component::<SkillBook>(&target)
        .cloned()
        .unwrap_or_default();
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id) {
        // Java removes the GM's own skills first, then adds the target's.
        book.0.clear();
        for (&id, &lvl) in &src.0 {
            book.0.insert(id, lvl);
        }
    }
    refresh_skill_list(world, object_id);
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You now have all the skills of {name}."),
    );
    show_char_skills(world, client_id, target);
    Ok(())
}

/// Java `AdminSkill.showMainPage` — the `charskills.htm` management window for
/// the GM's current target (name / level / class). Several skill commands end
/// by refreshing it.
pub(super) fn show_char_skills(world: &mut World, client_id: u32, target: i32) {
    // Left as a `let-else`: this is a *tail* helper the success paths call after
    // their own work, so it has no early-return of its own to fold into — a
    // wrapper for one guard would be more scaffolding than it removes.
    let Some(p) = world.objects.get_component::<Player>(&target).cloned() else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("class", p.class_id.to_string()),
    ];
    super::menu::show_admin_html_replace(world, client_id, "charskills.htm", &r);
}

/// `AdminSkill`'s `//reset_skills` — restore the targeted player's class skills
/// (Java pairs this with `//get_skills`; here it re-grants the class-tree
/// skills the character should have at its level, a documented simplification).
pub(super) fn admin_reset_skills(world: &mut World, client_id: u32, object_id: i32) {
    let result = reset_skills(world, client_id, object_id);
    guard::finish(world, client_id, result);
}

fn reset_skills(world: &mut World, client_id: u32, object_id: i32) -> Guard<()> {
    let target = target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?;
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
        book.0.clear();
    }
    super::death::reward_skills(world, target);
    refresh_skill_list(world, target);
    send_message(world, client_id, "Skills reset to class defaults.");
    show_char_skills(world, client_id, target);
    Ok(())
}

/// `AdminSkill`'s `//cast` / `//castnow <id> [level]` — apply a skill's effects
/// to the GM's current target (or self). Java's `//cast` runs the full cast
/// (with animation delay) and `//castnow` applies instantly to every affected
/// target; both land on the same effect pipeline here (documented
/// simplification — no cast bar for the admin path).
pub(super) fn admin_cast(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(id) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //cast <skillId> <skillLevel>");
        return;
    };
    let level = nth_arg::<i32>(args, 1).unwrap_or_else(|| world.data.skill_data.max_level(id));
    let Some(skill) = skill_by_id(world, id, level) else {
        send_message(
            world,
            client_id,
            &format!("Skill with id: {id}, level: {level} not found."),
        );
        return;
    };
    let target = target::current(world, object_id).unwrap_or(object_id);
    send_message(
        world,
        client_id,
        &format!("Admin casting {} ({id},{level})", skill.name),
    );
    crate::game_loop::skills::effects::apply_skill_effects(world, object_id, target, &skill);
}

/// `AdminSkill`'s HTML-menu commands (`//show_skills`, `//skill_list`,
/// `//skill_index <n>`, `//remove_skills [page]`) — open the corresponding
/// admin HTML page.
pub(super) fn admin_skill_menu(world: &mut World, client_id: u32, command: &str, args: &[&str]) {
    if command == "admin_remove_skills" {
        let page = nth_arg::<usize>(args, 0).unwrap_or(0);
        remove_skills_page(world, client_id, page);
        return;
    }
    let path = match command {
        "admin_skill_list" | "admin_show_skills" => "skills.htm".to_string(),
        "admin_skill_index" => format!("skills/{}.htm", args.first().copied().unwrap_or("1")),
        // `//remove_skills [page]` is a *generated* per-character list, not a
        // file — handled before this match.
        _ => "skills.htm".to_string(),
    };
    super::menu::show_admin_html(world, client_id, &path);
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
    html.push_str(&p.class_id.to_string());
    html.push_str("</td></tr></table><br><table width=270><tr><td>Note: Dont forget that modifying players skills can</td></tr><tr><td>ruin the game...</td></tr></table><br><center>Click on the skill you wish to remove:</center><br><center><table width=270><tr>");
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

/// `AdminBuffs`'s `//buff <skillId> [level]` — apply a skill's effects to the
/// target (any creature) or self, exactly as a cast would (reuses the cast
/// effect pipeline, so buffs/heals broadcast correctly).
pub(super) fn admin_buff(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(skill_id) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //buff <skillId> [level]");
        return;
    };
    let level = nth_arg::<i32>(args, 1).unwrap_or(1).max(1);
    let Some(skill) = skill_by_id(world, skill_id, level) else {
        send_message(
            world,
            client_id,
            &format!("Skill {skill_id} level {level} does not exist."),
        );
        return;
    };
    let target = target::current(world, object_id).unwrap_or(object_id);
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
    let name = creature_name(world, target).unwrap_or_default();
    let now = world.tick;
    let page: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);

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
        send_message(world, client_id, "Failed viewing skill effects.");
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
    // free text, an unresolved selection gets INVALID_TARGET.
    let target = match args.first() {
        Some(name) => super::find_online_player(world, name)
            .or_msg(format!("The player {name} is not online."))?,
        None => target::current_player(world, object_id).or_sm(sm_ids::INVALID_TARGET)?,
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

/// `AdminBuffs`'s `//stopbuff <skillId>` — remove a single buff from the target
/// (reuses the buff-expiry path: stat revert + rebroadcast).
pub(super) fn admin_stopbuff(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(skill_id) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //stopbuff <skillId>");
        return;
    };
    let target = target::current(world, object_id).unwrap_or(object_id);
    crate::game_loop::skills::effects::handle_buff_expire(world, target, skill_id);
    send_message(world, client_id, &format!("Removed buff {skill_id}."));
}

/// `AdminBuffs`'s `//stopallbuffs` (confirmDlg) — remove every timed buff from
/// the target (passive grade-penalty pumps are kept). Each removal reverts its
/// stat contribution through the buff-expiry path.
pub(super) fn admin_stopallbuffs(world: &mut World, client_id: u32, object_id: i32) {
    let target = target::current(world, object_id).unwrap_or(object_id);
    let count = crate::game_loop::skills::effects::expire_active_buffs(world, target);
    send_message(world, client_id, &format!("Removed {count} buff(s)."));
}
