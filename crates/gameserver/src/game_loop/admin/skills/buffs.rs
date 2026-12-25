//! Buff commands: give, list, view, cancel, remove reuse and stop.

use crate::game_loop::admin::guard::{self, Guard, OrReject};
use crate::game_loop::helpers;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{nth_arg, send_sm_bare_to_client};
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::skills::Buffs;
use network::server_packets::sm_ids;

use super::{first_bad, java_parse_error};
use crate::game_loop::admin::send_message;
use crate::game_loop::combat::target;

/// `AdminBuffs`'s `//buff <skillId> [level]` — Java `skill.applyEffects(gm,
/// target)` (instant and continuous effects) on the GM's **creature target**
/// (`THAT_IS_AN_INCORRECT_TARGET` without one). The level defaults to the
/// skill's highest; "Admin buffing NAME (id,level)".
pub(in crate::game_loop::admin) fn admin_buff(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(target) = target::current(world, object_id).filter(|t| {
        world
            .objects
            .has_component::<data::model::components::stats::Vitals>(t)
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
pub(in crate::game_loop::admin) fn admin_getbuffs(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    show_buffs(world, client_id, object_id, args, false);
}

/// `AdminBuffs`'s `//getbuffs_ps` — the passive page of the same window.
pub(in crate::game_loop::admin) fn admin_getbuffs_ps(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    show_buffs(world, client_id, object_id, args, true);
}

/// Java `AdminBuffs.PAGE_LIMIT`.
const BUFF_PAGE_SIZE: usize = 7;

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
            crate::game_loop::admin::spawn::default_pager(bypass, current, pages)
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
        Some(name) => match crate::game_loop::admin::lookup::find_online_player(world, name) {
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
                || world.objects.has_component::<data::model::npc::Npc>(oid)
        }) {
            Some(oid) => oid,
            None => {
                crate::game_loop::helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    network::server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET,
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
    let name = helpers::player_or_npc_name(world, target).unwrap_or_default();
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
        let is_passive = op == Some(data::model::skill::target::OperateType::Passive);
        let is_toggle = op == Some(data::model::skill::target::OperateType::Toggle);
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
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "getbuff_skills.htm",
        &r,
    );
}

/// `AdminBuffs`'s `//viewskilleffects[_ps] <objectId> <skillId> <skillLevel>
/// [page]`: one row per effect of that skill's entries on the target, in
/// `getbuff_effects.htm`.
pub(in crate::game_loop::admin) fn admin_viewskilleffects(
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
    let Some(name) = helpers::player_or_npc_name(world, target) else {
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
        Some(data::model::skill::target::OperateType::Toggle) => "T".to_string(),
        Some(data::model::skill::target::OperateType::Passive) => "P".to_string(),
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
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "getbuff_effects.htm",
        &r,
    );
}

/// `AdminBuffs`'s `//areacancel <radius>` — clear every timed buff from all
/// players within `radius` (Java `Creature::stopAllEffects`).
pub(in crate::game_loop::admin) fn admin_areacancel(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(radius) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //areacancel <radius>");
        return;
    };
    for oid in
        crate::game_loop::admin::lookup::creatures_in_range(world, object_id, radius, true, false)
    {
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
pub(in crate::game_loop::admin) fn admin_removereuse(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let result = removereuse(world, client_id, object_id, args);
    guard::finish(world, client_id, result);
}

fn removereuse(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    // The two lookups refuse differently: a named player who is offline gets
    // free text, an unresolved selection gets THAT_IS_AN_INCORRECT_TARGET.
    let target = match args.first() {
        Some(name) => crate::game_loop::admin::lookup::find_online_player(world, name)
            .or_msg(format!("The player {name} is not online."))?,
        None => {
            target::current_player(world, object_id).or_sm(sm_ids::THAT_IS_AN_INCORRECT_TARGET)?
        }
    };
    if let Some(reuses) = world
        .objects
        .get_component_mut::<data::model::components::skills::Reuses>(&target)
    {
        reuses.0.clear();
    }
    if let Some(cid) = helpers::client_for_player(world, target)
        && let Some(reuses) = world
            .objects
            .get_component::<data::model::components::skills::Reuses>(&target)
    {
        let packet =
            network::server_packets::skill_cool_time(reuses, world.tick, &world.data.skill_data);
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
pub(in crate::game_loop::admin) fn admin_stopbuff(
    world: &mut World,
    client_id: u32,
    args: &[&str],
) {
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
    let Some(name) = helpers::player_or_npc_name(world, target) else {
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
pub(in crate::game_loop::admin) fn admin_stopallbuffs(
    world: &mut World,
    client_id: u32,
    args: &[&str],
) {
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
    let Some(name) = helpers::player_or_npc_name(world, target) else {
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
pub(in crate::game_loop::admin) fn admin_viewblockedeffects(
    world: &mut World,
    client_id: u32,
    args: &[&str],
) {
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
    let Some(name) = helpers::player_or_npc_name(world, target) else {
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
    crate::game_loop::admin::menu::send_admin_html_content(world, client_id, &html);
}
