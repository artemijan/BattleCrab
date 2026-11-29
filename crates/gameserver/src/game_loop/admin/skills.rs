//! `AdminSkill`, ported against Java.
//!
//! **`AdminSkill` is one if-chain over the raw command** ([`admin_skill`]),
//! in Java's order. `startsWith` arms catch longer words, so `//remove_skills`
//! is checked before `//remove_skill`, and `//cast…` covers `//castnow`.
//!
//! Java's quirks, kept as written:
//!
//! - **Arms that run off the end answer nothing**: `//remove_skills` and
//!   `//skill_index` with nothing after them (their `catch` takes only
//!   `StringIndexOutOfBoundsException`).
//! - **Everything else that throws reaches the command handler**, whose
//!   `Exception during execution of  '…'` line carries Java's exception
//!   text: a bad number in `//remove_skills`, `//setskill`, `//skill_class`
//!   or `//skill_add_list`, a missing `//setskill` argument, and an unknown
//!   race or class name. The class name is resolved before the page number.
//! - **A non-player target gets `INVALID_TARGET` twice** from `//add_skill`
//!   and `//add_clan_skill`: once from the command, once from the page it
//!   reopens.
//! - **`//get_skills` keeps one saved skill set for the whole server**
//!   (`adminSkills` is `static`), which `//reset_skills` gives back to
//!   whichever GM runs it. On yourself it is `YOU_CANNOT_USE_THIS_ON_YOURSELF`.
//! - **`//remove_skill` refreshes the GM's skill list**, not the player's.
//! - **`//add_clan_skill` tells the target twice**: the command sends
//!   `THE_CLAN_SKILL_S1_HAS_BEEN_ADDED` to the target and the online
//!   members, then `Clan.addNewSkill` sends it again to the members it
//!   applies to. Only ids 370–391 at levels 1–3 pass.
//! - **The class skill pages paint every row dark**: the row counter is
//!   never incremented. A class page lists each skill once at level 1.
//!
//! Port choices: the class page lists skills by id (Java's `HashSet` order is
//! arbitrary) and skips a skill with no level 1, where Java's render would
//! throw. `//setskill`'s skill is stored with the rest (Java's
//! `Creature.addSkill` leaves it out of the database). `//give_all_skills`
//! does not run the tree's `removeSkill` entries; no Essence skill is
//! `learnedByFS`, so `_fs` differs only in taking book-gated skills.

use crate::game_loop::clans;
use crate::game_loop::combat::target;
use crate::game_loop::helpers;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::helpers::send_to_client;
use crate::model::Player;
use crate::model::class_names;
use crate::model::components::skills::SkillBook;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

use super::{send_message, send_sys_message};

/// `AdminSkill.PAGE_LIMIT`: rows per class skill page.
pub(super) const PAGE_LIMIT: usize = 7;

/// `activeChar.getTarget()` when it is a player.
fn target_player(world: &World, gm: i32) -> Option<i32> {
    target::current(world, gm).filter(|t| world.objects.has_component::<Player>(t))
}

/// `ClassListData.getClass(id).getClassName()`.
fn class_display_name(world: &World, class_id: i32) -> String {
    world
        .data
        .class_list
        .name(class_id)
        .unwrap_or_default()
        .to_string()
}

/// `AdminSkill.useAdminCommand`.
pub(super) fn admin_skill(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full == "admin_show_skills" {
        show_main_page(world, client_id, object_id);
    } else if full.starts_with("admin_remove_skills") {
        // `substring(20)` past the end is caught; a bad number is not.
        if let Some(val) = full.get(20..) {
            match val.parse::<i32>() {
                Ok(page) => remove_skills_page(world, client_id, object_id, page, full),
                Err(_) => super::handler_nfe(world, client_id, full, val),
            }
        }
    } else if full.starts_with("admin_skill_list") {
        add_skills_page(world, client_id);
    } else if full.starts_with("admin_skill_race") {
        let split = commons::util::java_split(full, " ");
        if split.len() == 2 {
            match crate::enums::Race::from_name(split[1]) {
                Some(race) => race_skills_page(world, client_id, race),
                None => no_enum_constant(world, client_id, full, RACE_ENUM, split[1]),
            }
        } else {
            add_skills_page(world, client_id);
        }
    } else if full.starts_with("admin_skill_class") {
        let split = commons::util::java_split(full, " ");
        if split.len() > 1 {
            // Java evaluates `Enum.valueOf` before the page's `parseInt`.
            let Some(class_id) = class_names::class_id_by_name(split[1]) else {
                no_enum_constant(world, client_id, full, PLAYER_CLASS_ENUM, split[1]);
                return;
            };
            let page = match split.get(2).map(|p| (p, p.parse::<i32>())) {
                Some((_, Ok(page))) => page,
                Some((p, Err(_))) => return super::handler_nfe(world, client_id, full, p),
                None => 0,
            };
            class_skills_page(world, client_id, class_id, page);
        } else {
            add_skills_page(world, client_id);
        }
    } else if full.starts_with("admin_skill_add_list") {
        let split = commons::util::java_split(full, " ");
        if split.len() > 1 {
            let Some(class_id) = class_names::class_id_by_name(split[1]) else {
                no_enum_constant(world, client_id, full, PLAYER_CLASS_ENUM, split[1]);
                return;
            };
            let skill_id = match split.get(2).map(|p| (p, p.parse::<i32>())) {
                Some((_, Ok(id))) => id,
                Some((p, Err(_))) => return super::handler_nfe(world, client_id, full, p),
                None => 1,
            };
            let page = match split.get(3).map(|p| (p, p.parse::<i32>())) {
                Some((_, Ok(page))) => page,
                Some((p, Err(_))) => return super::handler_nfe(world, client_id, full, p),
                None => 0,
            };
            class_skill_levels_page(world, client_id, class_id, skill_id, page);
        } else {
            add_skills_page(world, client_id);
        }
    } else if full.starts_with("admin_skill_index") {
        if let Some(val) = full.get(18..) {
            super::menu::show_admin_html(world, client_id, &format!("skills/{val}.htm"));
        }
    } else if let Some(val) = full.strip_prefix("admin_add_skill") {
        add_skill(world, client_id, object_id, val);
    } else if full.starts_with("admin_remove_skill") {
        match full.get(19..).map(str::parse::<i32>) {
            Some(Ok(id)) => remove_skill(world, client_id, object_id, id),
            _ => send_sys_message(world, client_id, "Usage: //remove_skill <skill_id>"),
        }
    } else if full == "admin_get_skills" {
        get_skills(world, client_id, object_id);
    } else if full == "admin_reset_skills" {
        reset_skills(world, client_id, object_id);
    } else if full == "admin_give_all_skills" {
        give_all_skills(world, client_id, object_id, false);
    } else if full == "admin_give_all_skills_fs" {
        give_all_skills(world, client_id, object_id, true);
    } else if full == "admin_give_clan_skills" {
        give_clan_skills(world, client_id, object_id, false);
    } else if full == "admin_give_all_clan_skills" {
        give_clan_skills(world, client_id, object_id, true);
    } else if full == "admin_remove_all_skills" {
        remove_all_skills(world, client_id, object_id);
    } else if full.starts_with("admin_add_clan_skill") {
        let val = commons::util::java_split(full, " ");
        match (
            val.get(1).map(|v| v.parse::<i32>()),
            val.get(2).map(|v| v.parse::<i32>()),
        ) {
            (Some(Ok(id)), Some(Ok(level))) => {
                add_clan_skill(world, client_id, object_id, id, level)
            }
            _ => send_sys_message(
                world,
                client_id,
                "Usage: //add_clan_skill <skill_id> <level>",
            ),
        }
    } else if full.starts_with("admin_setskill") {
        let split = commons::util::java_split(full, " ");
        let mut values = [0; 2];
        for (i, value) in values.iter_mut().enumerate() {
            let Some(token) = split.get(i + 1) else {
                return super::handler_exception(
                    world,
                    client_id,
                    full,
                    &format!(
                        "java.lang.ArrayIndexOutOfBoundsException: Index {} out of bounds for length {}",
                        i + 1,
                        split.len()
                    ),
                );
            };
            match token.parse::<i32>() {
                Ok(v) => *value = v,
                Err(_) => return super::handler_nfe(world, client_id, full, token),
            }
        }
        set_skill(world, client_id, object_id, values[0], values[1]);
    } else if full.starts_with("admin_cast") {
        cast(world, client_id, object_id, full);
    }
}

/// Java's `Race` and `PlayerClass`, as `Enum.valueOf` names them.
const RACE_ENUM: &str = "org.l2jmobius.gameserver.entity.actor.enums.creature.Race";
const PLAYER_CLASS_ENUM: &str = "org.l2jmobius.gameserver.entity.actor.enums.player.PlayerClass";

/// An uncaught `Enum.valueOf` miss, as the command handler reports it.
fn no_enum_constant(world: &World, client_id: u32, full: &str, enum_name: &str, name: &str) {
    super::handler_exception(
        world,
        client_id,
        full,
        &format!("java.lang.IllegalArgumentException: No enum constant {enum_name}.{name}"),
    );
}

/// `AdminSkill.showMainPage`: `charskills.htm` for the GM's player target.
fn show_main_page(world: &mut World, client_id: u32, gm: i32) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("class", class_display_name(world, p.class_id)),
    ];
    super::menu::show_admin_html_replace(world, client_id, "charskills.htm", &r);
}

/// `player.sendPacket(new AcquireSkillList(player))`.
pub(crate) fn send_acquire_skill_list(world: &World, player: i32) {
    let (Some(cid), Some(p), Some(book)) = (
        helpers::client_for_player(world, player),
        world.objects.get_component::<Player>(&player),
        world.objects.get_component::<SkillBook>(&player),
    ) else {
        return;
    };
    let pkt = crate::network::enter_world::acquire_skill_list(
        p,
        book,
        world
            .objects
            .get_component::<crate::model::components::skills::ReplacedSkills>(&player),
        &world.data,
        world.cfg.character.maximum_player_level,
    );
    send_to_client(world, cid, pkt);
}

/// `Player.addSkill(skill, true)`: learned, stored, its passive applied.
pub(crate) fn learn_skill(world: &mut World, player: i32, id: i32, level: i32) {
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player) {
        book.0.insert(id, level);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player);
}

/// `Player.removeSkill(skill)`: forgotten, its effects stopped, its
/// shortcuts dropped.
pub(super) fn forget_skill(world: &mut World, player: i32, id: i32) {
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&player) {
        book.0.remove(&id);
    }
    crate::game_loop::skills::effects::handle_buff_expire(world, player, id);
    crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, player, id);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, player);
}

/// `getAllSkills()`, by id.
fn all_skills(world: &World, player: i32) -> Vec<(i32, i32)> {
    let mut skills: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&player)
        .map(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect())
        .unwrap_or_default();
    skills.sort_unstable();
    skills
}

fn skill_name(world: &World, id: i32, level: i32) -> Option<String> {
    world.data.skill_data.get(id, level).map(|s| s.name.clone())
}

/// `AdminSkill.removeSkillsPage`: the target's skills, 30 to a page.
///
/// Java's paging is kept: the links pass the 0-based page, and a page past
/// the end is clamped to the page count, one past the last, which lists
/// nothing. A negative page throws on its first row (`full` is the command,
/// for the handler's line).
fn remove_skills_page(world: &mut World, client_id: u32, gm: i32, page: i32, full: &str) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    let Some(p) = world.objects.get_component::<Player>(&player).cloned() else {
        return;
    };
    let skills = all_skills(world, player);
    const PER_PAGE: i32 = 30;
    let len = skills.len() as i32;
    let mut max_pages = len / PER_PAGE;
    if len > PER_PAGE * max_pages {
        max_pages += 1;
    }
    let page = page.min(max_pages);
    // Java's `int` arithmetic: a negative page wraps rather than panics, and
    // the row loop then reads `skills[start]` and throws.
    let start = PER_PAGE.wrapping_mul(page);
    let mut end = len;
    if end.wrapping_sub(start) > PER_PAGE {
        end = start.wrapping_add(PER_PAGE);
    }
    if start < 0 && start < end {
        super::handler_exception(
            world,
            client_id,
            full,
            &format!(
                "java.lang.ArrayIndexOutOfBoundsException: Index {start} out of bounds for length {len}"
            ),
        );
        return;
    }

    let mut html = String::new();
    html.push_str(&format!(
        "<html><body><table width=260><tr><td width=40><button value=\"Main\" action=\"bypass admin_admin\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center>Character Selection Menu</center></td><td width=40><button value=\"Back\" action=\"bypass -h admin_show_skills\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br><br><center>Editing <font color=\"LEVEL\">{}</font></center><br><table width=270><tr><td>Lv: {} {}</td></tr></table><br><table width=270><tr><td>Note: Do not forget that modifying players skills can</td></tr><tr><td>ruin the game...</td></tr></table><br><center>Click on the skill you wish to remove:</center><br><center><table width=270><tr>",
        p.name,
        p.level,
        class_display_name(world, p.class_id),
    ));
    for x in 0..max_pages {
        html.push_str(&format!(
            "<td><a action=\"bypass -h admin_remove_skills {x}\">P{}</a></td>",
            x + 1
        ));
    }
    html.push_str("</tr></table></center><br><table width=270><tr><td width=80>Name:</td><td width=60>Level:</td><td width=40>Id:</td></tr>");
    for i in start..end {
        let (id, lvl) = skills[i as usize];
        let name = skill_name(world, id, lvl).unwrap_or_default();
        html.push_str(&format!(
            "<tr><td width=80><a action=\"bypass -h admin_remove_skill {id}\">{name}</a></td><td width=60>{lvl}</td><td width=40>{id}</td></tr>"
        ));
    }
    html.push_str("</table><br><center><table>Remove skill by ID :<tr><td>Id: </td><td><edit var=\"id_to_remove\" width=110></td></tr></table></center><center><button value=\"Remove skill\" action=\"bypass -h admin_remove_skill $id_to_remove\" width=110 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center><br><center><button value=\"Back\" action=\"bypass -h admin_current_player\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>");
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `StringUtil.enumToString`: `DARK_ELF` → `Dark Elf`.
fn enum_to_string(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut capitalize = true;
    for c in name.to_lowercase().chars() {
        if c == '_' {
            out.push(' ');
            capitalize = true;
        } else if capitalize {
            out.extend(c.to_uppercase());
            capitalize = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// `AdminSkill.adminAddSkills`: one button per race of `PlayerClass`, in
/// enum order.
fn add_skills_page(world: &mut World, client_id: u32) {
    let mut races: Vec<crate::enums::Race> = Vec::new();
    for class_id in class_names::all_classes() {
        if let Some(race) = class_names::race(class_id)
            && !races.contains(&race)
        {
            races.push(race);
        }
    }
    let mut sb = String::new();
    for race in races {
        sb.push_str(&format!(
            "<tr><td><Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass admin_skill_race {}\">{}</Button></td></tr>",
            race.name(),
            enum_to_string(race.name())
        ));
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_add.htm",
        &[("racelist", sb)],
    );
}

/// `AdminSkill.adminAddRaceSkills`: the race's classes that have a skill
/// tree, coloured by class level.
fn race_skills_page(world: &mut World, client_id: u32, race: crate::enums::Race) {
    let mut sb = String::new();
    for class_id in class_names::all_classes() {
        if class_names::race(class_id) != Some(race)
            || world.data.skill_trees.complete_entries(class_id).is_empty()
        {
            continue;
        }
        let color = match class_names::level(class_id) {
            1 => "999999",
            2 => "F2B705",
            3 => "F26005",
            4 => "FF0022",
            _ => "777777",
        };
        sb.push_str(&format!(
            "<tr><td><Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass admin_skill_class {}\"><font color=\"{color}\">{}</font></Button></td></tr>",
            class_names::class_name(class_id).unwrap_or_default(),
            class_display_name(world, class_id)
        ));
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_race.htm",
        &[("racename", enum_to_string(race.name())), ("classlist", sb)],
    );
}

/// `PageBuilder.build()` with `DefaultPageHandler` and `ButtonsStyle`, `limit`
/// rows a page: the page's rows and the pager (empty for one page). A page
/// past the end is clamped to the last.
///
/// Java draws the pager before the clamp and hands it `pages - 1`, so the
/// last page never gets a button, and the clamp tests `>` (a typed page equal
/// to the count lists nothing).
pub(super) fn page_of<T>(
    items: &[T],
    page: i32,
    bypass: &str,
    limit: usize,
) -> (std::ops::Range<usize>, String, i32) {
    let len = items.len();
    let pages = len.div_ceil(limit) as i32;
    let page = page.max(0);
    let pager = if pages > 1 {
        super::spawn::default_pager(bypass, page, pages - 1)
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (limit as i32 * current).max(0) as usize;
    let range = start.min(len)..(start + limit).min(len);
    (range, pager, pages)
}

/// `AdminSkill.adminAddClassSkills`: every skill of the class's complete
/// tree, once, at level 1.
fn class_skills_page(world: &mut World, client_id: u32, class_id: i32, page: i32) {
    let mut ids: Vec<i32> = world
        .data
        .skill_trees
        .complete_entries(class_id)
        .iter()
        .map(|l| l.skill_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let skills: Vec<(i32, String, String)> = ids
        .into_iter()
        .filter_map(|id| {
            let s = world.data.skill_data.get(id, 1)?;
            Some((id, s.name.clone(), s.icon.clone()))
        })
        .collect();
    let class_enum = class_names::class_name(class_id).unwrap_or_default();
    let (range, pager, pages) = page_of(
        &skills,
        page,
        &format!("bypass admin_skill_class {class_enum}"),
        PAGE_LIMIT,
    );
    let mut body = String::new();
    for (id, name, icon) in &skills[range] {
        body.push_str(&format!(
            "<table width=\"295\" bgcolor=\"000000\"><tr><td height=40 width=40><img src=\"{icon}\" width=32 height=32></td><td width=190><font color=\"B09878\"><a action=\"bypass admin_skill_add_list {class_enum} {id}\">{name} ({id})</a></font></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>"
        ));
    }
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_class.htm",
        &[
            ("classname", class_display_name(world, class_id)),
            ("skilllist", body),
            ("pages", pages_html),
        ],
    );
}

/// `AdminSkill.adminAddClassSkillList`: the levels of one skill in the
/// class's complete tree, ascending, each an `//add_skill` link.
fn class_skill_levels_page(
    world: &mut World,
    client_id: u32,
    class_id: i32,
    skill_id: i32,
    page: i32,
) {
    let mut levels: Vec<i32> = world
        .data
        .skill_trees
        .complete_entries(class_id)
        .iter()
        .filter(|l| l.skill_id == skill_id)
        .map(|l| l.skill_level)
        .collect();
    levels.sort_unstable();
    levels.dedup();
    let skills: Vec<(i32, String, String)> = levels
        .into_iter()
        .filter_map(|level| {
            let s = world.data.skill_data.get(skill_id, level)?;
            Some((level, s.name.clone(), s.icon.clone()))
        })
        .collect();
    let class_enum = class_names::class_name(class_id).unwrap_or_default();
    let (range, pager, pages) = page_of(
        &skills,
        page,
        &format!("bypass admin_skill_add_list {class_enum} {skill_id}"),
        PAGE_LIMIT,
    );
    let mut body = String::new();
    for (level, name, icon) in &skills[range] {
        body.push_str(&format!(
            "<table width=\"295\" bgcolor=\"000000\"><tr><td height=40 width=40><img src=\"{icon}\" width=32 height=32></td><td width=190><font color=\"B09878\"><a action=\"bypass admin_add_skill {skill_id} {level}\">{name} ({level})</a></font></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>"
        ));
    }
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_add_list.htm",
        &[
            ("skillid", skill_id.to_string()),
            ("skilllist", body),
            ("classId", class_enum.to_string()),
            ("pages", pages_html),
        ],
    );
}

/// `AdminSkill.adminAddSkill`: `<id> [level] [sublevel]` (1 to 3 tokens) on
/// the player target, then the main page.
fn add_skill(world: &mut World, client_id: u32, gm: i32, value: &str) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        show_main_page(world, client_id, gm);
        return;
    };
    let st: Vec<&str> = value.split_whitespace().collect();
    if st.is_empty() || st.len() > 3 {
        show_main_page(world, client_id, gm);
        return;
    }
    let parsed = (|| -> Option<(i32, i32, i32)> {
        let id = st[0].parse().ok()?;
        let level = match st.get(1) {
            Some(l) => l.parse().ok()?,
            None => 1,
        };
        let sub = match st.get(2) {
            Some(s) => s.parse().ok()?,
            None => 0,
        };
        Some((id, level, sub))
    })();
    let skill = parsed.and_then(|(id, level, sub)| {
        let s = if sub == 0 {
            world.data.skill_data.get(id, level)
        } else {
            world.data.skill_data.get_enchanted(id, level, sub)
        }?;
        Some((id, level, s.name.clone()))
    });
    match skill {
        Some((id, level, name)) => {
            if let Some(tc) = helpers::client_for_player(world, player) {
                send_message(world, tc, &format!("Admin gave you the skill {name}."));
            }
            learn_skill(world, player, id, level);
            // `player.sendSkillList()` is the 300 ms folded send, not an immediate one.
            send_skill_list(world, player);
            let player_name = player_name_or_empty(world, player);
            send_sys_message(
                world,
                client_id,
                &format!("You gave the skill {name} to {player_name}."),
            );
            send_skill_list(world, gm);
        }
        None => send_sys_message(world, client_id, "Error: there is no such skill."),
    }
    show_main_page(world, client_id, gm);
}

/// `AdminSkill.adminRemoveSkill`: the skill at the level the target knows,
/// then the first remove page.
fn remove_skill(world: &mut World, client_id: u32, gm: i32, id: i32) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let known = world
        .objects
        .get_component::<SkillBook>(&player)
        .and_then(|b| b.0.get(&id).copied());
    match known.and_then(|level| skill_name(world, id, level)) {
        Some(name) => {
            if let Some(tc) = helpers::client_for_player(world, player) {
                send_message(
                    world,
                    tc,
                    &format!("Admin removed the skill {name} from your skills list."),
                );
            }
            forget_skill(world, player, id);
            let player_name = player_name_or_empty(world, player);
            send_sys_message(
                world,
                client_id,
                &format!("You removed the skill {name} from {player_name}."),
            );
            send_skill_list(world, gm);
        }
        None => send_sys_message(world, client_id, "Error: there is no such skill."),
    }
    remove_skills_page(world, client_id, gm, 0, "");
}

/// `AdminSkill.adminGetSkills`: the GM swaps their skills for the target's,
/// saving their own in the server-wide slot.
fn get_skills(world: &mut World, client_id: u32, gm: i32) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if player_name_or_empty(world, player) == player_name_or_empty(world, gm) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
    } else {
        let skills = all_skills(world, player);
        let own = all_skills(world, gm);
        world.admin_saved_skills = Some(own.clone());
        for &(id, _) in &own {
            forget_skill(world, gm, id);
        }
        for &(id, level) in &skills {
            learn_skill(world, gm, id, level);
        }
        let name = player_name_or_empty(world, player);
        send_sys_message(
            world,
            client_id,
            &format!("You now have all the skills of {name}."),
        );
        send_skill_list(world, gm);
    }
    show_main_page(world, client_id, gm);
}

/// `AdminSkill.adminResetSkills`: the target gets the GM's current skills
/// and the GM gets the saved set back (after losing the target's old ones).
fn reset_skills(world: &mut World, client_id: u32, gm: i32) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    match world.admin_saved_skills.take() {
        None => send_sys_message(
            world,
            client_id,
            "You must get the skills of someone in order to do this.",
        ),
        Some(saved) => {
            let skills = all_skills(world, player);
            for &(id, _) in &skills {
                forget_skill(world, player, id);
            }
            for (id, level) in all_skills(world, gm) {
                learn_skill(world, player, id, level);
            }
            for &(id, _) in &skills {
                forget_skill(world, gm, id);
            }
            for &(id, level) in &saved {
                learn_skill(world, gm, id, level);
            }
            let gm_name = player_name_or_empty(world, gm);
            if let Some(tc) = helpers::client_for_player(world, player) {
                send_message(world, tc, &format!("[GM]{gm_name} updated your skills."));
            }
            send_sys_message(world, client_id, "You now have all your skills back.");
            send_skill_list(world, gm);
            send_skill_list(world, player);
        }
    }
    show_main_page(world, client_id, gm);
}

/// `AdminSkill.adminGiveAllSkills` → `Player.giveAvailableSkills`: every
/// skill the target can learn at their level; the count is the skills new to
/// them.
fn give_all_skills(world: &mut World, client_id: u32, gm: i32, include_required_items: bool) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let (class_id, level, is_gm) = match world.objects.get_component::<Player>(&player) {
        Some(p) => (p.class_id, p.level, p.is_gm(&world.data)),
        None => return,
    };
    let known = world
        .objects
        .get_component::<SkillBook>(&player)
        .map(|b| b.0.clone())
        .unwrap_or_default();
    let mut grants = world.data.skill_trees.all_available_skills(
        class_id,
        level,
        &known,
        include_required_items,
        world.cfg.character.auto_learn_divine_inspiration || is_gm,
    );
    grants.sort_unstable();
    let mut counter = 0;
    for (id, level) in grants {
        if crate::game_loop::skills::replace::replacement_skill(world, player, id) != id {
            continue;
        }
        if !known.contains_key(&id) {
            counter += 1;
        }
        learn_skill(world, player, id, level);
    }
    let name = player_name_or_empty(world, player);
    send_sys_message(
        world,
        client_id,
        &format!("You gave {counter} skills to {name}"),
    );
    send_skill_list(world, player);
    send_acquire_skill_list(world, player);
}

/// `AdminSkill.adminGiveClanSkills`: the clan's pledge skills, the target
/// told when they are not its leader.
fn give_clan_skills(world: &mut World, client_id: u32, gm: i32, include_squad: bool) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(clan_id) = clans::clan_of(world, player) else {
        send_sm_bare_to_client(world, client_id, sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER);
        return;
    };
    let player_name = player_name_or_empty(world, player);
    if world
        .clans
        .get(&clan_id)
        .is_none_or(|c| c.leader_id != player)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_IS_NOT_A_CLAN_LEADER,
            &[SmParam::Text(player_name.clone())],
        );
    }
    let count = clans::give_clan_skills(world, clan_id, include_squad);
    let clan_name = clans::clan_name_or_empty(world, clan_id);
    send_sys_message(
        world,
        client_id,
        &format!("You gave {count} skills to {player_name}'s clan {clan_name}."),
    );
    if let Some(cid) = helpers::client_for_player(world, player) {
        send_message(world, cid, &format!("Your clan received {count} skills."));
    }
}

/// `admin_remove_all_skills`: every effect and every skill off the target.
fn remove_all_skills(world: &mut World, client_id: u32, gm: i32) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    crate::game_loop::skills::effects::expire_active_buffs(world, player);
    for (id, _) in all_skills(world, player) {
        forget_skill(world, player, id);
    }
    // `getAllSkills()` also holds the clan and residence skills.
    clans::remove_clan_skills_from_member(world, player);
    let name = player_name_or_empty(world, player);
    send_sys_message(
        world,
        client_id,
        &format!("You have removed all skills from {name}."),
    );
    if let Some(cid) = helpers::client_for_player(world, player) {
        send_message(world, cid, "Admin removed all skills from you.");
    }
    send_skill_list(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    send_acquire_skill_list(world, player);
}

/// `AdminSkill.adminAddClanSkill`.
fn add_clan_skill(world: &mut World, client_id: u32, gm: i32, id: i32, level: i32) {
    let Some(player) = target_player(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        show_main_page(world, client_id, gm);
        return;
    };
    let clan_id = clans::clan_of(world, player);
    let leader = clan_id
        .and_then(|c| world.clans.get(&c))
        .is_some_and(|c| c.leader_id == player);
    let Some(clan_id) = clan_id.filter(|_| leader) else {
        let name = player_name_or_empty(world, player);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_IS_NOT_A_CLAN_LEADER,
            &[SmParam::Text(name)],
        );
        show_main_page(world, client_id, gm);
        return;
    };
    if !(370..=391).contains(&id) || !(1..=3).contains(&level) {
        send_sys_message(
            world,
            client_id,
            "Usage: //add_clan_skill <skill_id> <level>",
        );
        show_main_page(world, client_id, gm);
        return;
    }
    let Some(name) = skill_name(world, id, level) else {
        send_sys_message(world, client_id, "Error: there is no such skill.");
        return;
    };
    let sm = |world: &World, oid: i32| {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::THE_CLAN_SKILL_S1_HAS_BEEN_ADDED,
            &[SmParam::SkillName { id, level }],
        );
    };
    sm(world, player);
    for member in clans::online_members(world, clan_id) {
        sm(world, member);
    }
    clans::add_clan_skill(world, clan_id, id, level);
    let clan_name = clans::clan_name_or_empty(world, clan_id);
    send_sys_message(
        world,
        client_id,
        &format!("You gave the Clan Skill: {name} to the clan {clan_name}."),
    );
    let pkt = clans::pledge_skill_list_packet(world, clan_id);
    for member in clans::online_members(world, clan_id) {
        helpers::send_to_player(world, member, pkt.clone());
        send_skill_list(world, member);
    }
    show_main_page(world, client_id, gm);
}

/// `admin_setskill <id> <level>`: the GM learns the skill.
fn set_skill(world: &mut World, client_id: u32, gm: i32, id: i32, level: i32) {
    match skill_name(world, id, level) {
        Some(name) => {
            learn_skill(world, gm, id, level);
            send_skill_list(world, gm);
            send_sys_message(
                world,
                client_id,
                &format!("You added yourself skill {name}({id}) level {level}"),
            );
            send_acquire_skill_list(world, gm);
        }
        None => send_sys_message(
            world,
            client_id,
            &format!("No such skill found. Id: {id} Level: {level}"),
        ),
    }
}

/// `admin_cast` / `admin_castnow <id> [level]`. The level defaults to the
/// skill's highest. `//cast` casts it (`doCast`); `//castnow` resolves the
/// target as a forced use and activates the skill on each affected
/// creature at once, one activation per creature.
fn cast(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split_whitespace();
    let command = st.next().unwrap_or("");
    let Some(id_token) = st.next() else {
        send_sys_message(world, client_id, "Skill Id and level are not specified.");
        send_sys_message(world, client_id, "Usage: //cast <skillId> <skillLevel>");
        return;
    };
    let failed = |world: &World, token: &str| {
        send_sys_message(
            world,
            client_id,
            &format!("Failed casting: For input string: \"{token}\""),
        );
        send_sys_message(world, client_id, "Usage: //cast <skillId> <skillLevel>");
    };
    let Ok(skill_id) = id_token.parse::<i32>() else {
        failed(world, id_token);
        return;
    };
    let skill_level = match st.next() {
        Some(token) => match token.parse::<i32>() {
            Ok(level) => level,
            Err(_) => {
                failed(world, token);
                return;
            }
        },
        None => world.data.skill_data.max_level(skill_id),
    };
    let Some(skill) = world.data.skill_data.get(skill_id, skill_level).cloned() else {
        send_sys_message(
            world,
            client_id,
            &format!("Skill with id: {skill_id}, level: {skill_level} not found."),
        );
        return;
    };
    if command.eq_ignore_ascii_case("admin_castnow") {
        send_sys_message(
            world,
            client_id,
            &format!(
                "Admin instant casting {} ({skill_id},{skill_level})",
                skill.name
            ),
        );
        let (Some(p), Some(pos)) = (
            world.objects.get_component::<Player>(&gm).cloned(),
            crate::game_loop::space::position::maybe_position(world, gm),
        ) else {
            return;
        };
        let selected = target::current(world, gm);
        match crate::game_loop::skills::cast::target::resolve_cast_target(
            world, &p, &pos, selected, &skill, true, false,
        ) {
            Ok(t) => {
                for o in crate::game_loop::skills::affect::targets_affected(world, gm, t, &skill) {
                    crate::game_loop::skills::cast::activate_skill(world, gm, &[o], &skill);
                }
            }
            Err(sm) => send_sm_bare_to_client(world, client_id, sm),
        }
    } else {
        send_sys_message(
            world,
            client_id,
            &format!("Admin casting {} ({skill_id},{skill_level})", skill.name),
        );
        crate::game_loop::skills::cast::use_magic_skill(
            world, client_id, gm, skill, false, false, None,
        );
    }
}

/// `Player.sendSkillList()`: the list, the learnable skills and the shortcut
/// visuals, 300 ms out and folded into one while a send is pending.
pub(crate) fn send_skill_list(world: &mut World, object_id: i32) {
    use crate::model::components::stats::SkillListPending;
    if world.objects.has_component::<SkillListPending>(&object_id) {
        return;
    }
    world.objects.add_components(&object_id, SkillListPending);
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(300),
        crate::scheduler::ScheduledTask::SkillList { object_id },
    );
}

/// The task body.
pub(crate) fn run_send_skill_list(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<crate::model::components::stats::SkillListPending>(&object_id);
    refresh_skill_list(world, object_id);
    let Some(cid) = helpers::client_for_player(world, object_id) else {
        return;
    };
    if let Some(v) = crate::model::PlayerView::of_world(world, object_id)
        && let Some(skills) = world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&object_id)
    {
        let pkt = crate::network::enter_world::acquire_skill_list(
            v.p,
            skills,
            world
                .objects
                .get_component::<crate::model::components::skills::ReplacedSkills>(&object_id),
            &world.data,
            world.cfg.character.maximum_player_level,
        );
        send_to_client(world, cid, pkt);
    }
    crate::game_loop::automation::auto_shortcuts::restore_auto_shortcut_visual(world, object_id);
}

/// Resend a player's `SkillList` after a skill-book change.
pub(crate) fn refresh_skill_list(world: &World, target: i32) {
    let Some(cid) = helpers::client_for_player(world, target) else {
        return;
    };
    let Some(packet) = helpers::skill_list_packet(world, target, 0) else {
        return;
    };
    send_to_client(world, cid, packet);
}
