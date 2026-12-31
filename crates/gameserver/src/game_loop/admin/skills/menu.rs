//! The skill menu pages: by race, by class, the add list and the remove
//! list.

use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::skills::SkillBook;
use data::model::skill::Skill;
use network::server_packets::sm_ids;

use crate::game_loop::combat::target;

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
pub(in crate::game_loop::admin) fn admin_skill_menu(
    world: &mut World,
    client_id: u32,
    command: &str,
    args: &[&str],
) {
    match command {
        "admin_remove_skills" => {
            if let Some(page) = args.first().and_then(|p| p.parse::<i64>().ok()) {
                remove_skills_page(world, client_id, page.max(0) as usize);
            }
        }
        "admin_skill_index" => {
            if !args.is_empty() {
                crate::game_loop::admin::menu::show_admin_html(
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
                if let Some(class_id) = data::model::class_names::class_id_by_name(name) {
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
                if let Some(class_id) = data::model::class_names::class_id_by_name(name) {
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
/// appearance. Only those with a class the menus list (`lists_class`).
fn skill_list_page(world: &World, client_id: u32) {
    let mut races: Vec<i32> = Vec::new();
    for class_id in data::model::class_names::all_class_ids()
        .filter(|&c| crate::game_loop::admin::menu::lists_class(world, c))
    {
        if let Some(race) = data::model::class_names::class_race(class_id)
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
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_add.htm",
        &[("racelist", sb)],
    );
}

/// `adminAddRaceSkills`: the race's classes that have a skill tree.
fn skill_race_page(world: &World, client_id: u32, race: i32) {
    let mut sb = String::new();
    for class_id in data::model::class_names::all_class_ids() {
        if !crate::game_loop::admin::menu::lists_class(world, class_id)
            || data::model::class_names::class_race(class_id) != Some(race)
            || world.data.skill_trees.complete_entries(class_id).is_empty()
        {
            continue;
        }
        let color = match data::model::class_names::class_level(class_id) {
            1 => "999999",
            2 => "F2B705",
            3 => "F26005",
            4 => "FF0022",
            _ => "777777",
        };
        let enum_name = data::model::class_names::class_name(class_id).unwrap_or_default();
        sb.push_str(&format!(
            "<tr><td><Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass admin_skill_class {enum_name}\"><font color=\"{color}\">{}</font></Button></td></tr>",
            crate::game_loop::admin::editchar::find::class_name(world, class_id)
        ));
    }
    let race_name = enum_to_string(PLAYER_RACES.get(race as usize).copied().unwrap_or_default());
    crate::game_loop::admin::menu::show_admin_html_replace(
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
            crate::game_loop::admin::spawn::default_pager(bypass, current, pages)
        )
    } else {
        String::new()
    };
    (body, pager)
}

/// A skill's icon and its name with `number` behind it, linked to `bypass`.
fn skill_row(skill: &Skill, bypass: &str, number: i32) -> String {
    format!(
        "<tr><td height=40 width=40><img src=\"{}\" width=32 height=32></td><td width=190><font color=\"B09878\"><a action=\"bypass {bypass}\">{} ({number})</a></font></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>",
        skill.icon, skill.name
    )
}

/// `adminAddClassSkills`: one row per skill id of the class's complete tree
/// (Java collects them in a `FxHashSet`, so its order is unspecified; sorted by
/// id here so the pages read the same twice running).
fn skill_class_page(world: &World, client_id: u32, class_id: i32, page: i32) {
    let enum_name = data::model::class_names::class_name(class_id).unwrap_or_default();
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
            let bypass = format!("admin_skill_add_list {enum_name} {}", skill.id);
            skill_row(skill, &bypass, skill.id)
        })
        .collect();
    let (body, pages) = paged(
        &rows,
        page,
        &format!("bypass admin_skill_class {enum_name}"),
    );
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "charskills_class.htm",
        &[
            (
                "classname",
                crate::game_loop::admin::editchar::find::class_name(world, class_id),
            ),
            ("skilllist", body),
            ("pages", pages),
        ],
    );
}

/// `adminAddClassSkillList`: the levels of `skill_id` in the class's complete
/// tree, in level order, each an `admin_add_skill <id> <level>` link.
fn skill_add_list_page(world: &World, client_id: u32, class_id: i32, skill_id: i32, page: i32) {
    let enum_name = data::model::class_names::class_name(class_id).unwrap_or_default();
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
            let bypass = format!("admin_add_skill {} {}", skill.id, skill.level);
            skill_row(skill, &bypass, skill.level)
        })
        .collect();
    let (body, pages) = paged(
        &rows,
        page,
        &format!("bypass admin_skill_add_list {enum_name} {skill_id}"),
    );
    crate::game_loop::admin::menu::show_admin_html_replace(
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
pub(super) fn remove_skills_page(world: &mut World, client_id: u32, page: usize) {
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
    html.push_str(&crate::game_loop::admin::editchar::find::class_name(
        world, p.class_id,
    ));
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
    crate::game_loop::admin::menu::send_admin_html_content(world, client_id, &html);
}
