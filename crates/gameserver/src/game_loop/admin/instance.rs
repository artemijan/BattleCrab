//! `AdminInstance` and `AdminInstanceZone`: the GM instance panel and the
//! per-character reuse view.
//!
//! `AdminInstance`'s quirks, kept as written:
//!
//! - **`//instancelist` is always the template list.** Its "Show me!"
//!   buttons pass `id=N`, which nothing reads, so they redraw the list; the
//!   detail page is reached only after a create, teleport or destroy.
//! - **The failures are silent** but for create's: an unknown or missing
//!   instance id does nothing, and a teleport into an instance without an
//!   enter location neither moves the GM nor redraws.
//! - **The enter location is drawn once** and every member of the enter group
//!   goes there; a template without one creates the instance and moves no one.
//! - **The empty time is shown through `toMinutes` of its milliseconds**, so
//!   the never-destroy -1 reads "0 minutes"; the duration's -1 is shown as is.

use super::{send_message, send_sys_message};
use crate::data::instance_data::{InstanceTemplate, RemoveBuffType};
use crate::game_loop::space::instances;
use crate::world::World;

/// Templates the panel hides from the list — the Chambers of Delusion and the
/// Olympiad arenas (Java `IGNORED_TEMPLATES`).
const IGNORED_TEMPLATES: &[i32] = &[127, 128, 129, 130, 131, 132, 147, 149, 150, 148];

/// `AdminInstance.onCommand`, on the command's first word in lower case.
/// The tokens are split on spaces only (`StringTokenizer(command, " ")`).
pub(super) fn admin_instance(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let Some(command) = st.next() else {
        return;
    };
    match command.to_lowercase().as_str() {
        "admin_instance" | "admin_instances" => admin_instance_panel(world, client_id),
        "admin_instancelist" => {
            let page = super::spawn::scan_int(full, "page", 0);
            send_template_list(world, client_id, page);
        }
        "admin_instancecreate" => {
            let template_id = parse_next_int(&mut st, 0);
            instance_create(world, client_id, object_id, full, template_id, st.next());
        }
        "admin_instanceteleport" => {
            let id = parse_next_int(&mut st, -1);
            instance_teleport(world, client_id, object_id, full, id);
        }
        "admin_instancedestroy" => {
            let id = parse_next_int(&mut st, -1);
            instance_destroy(world, client_id, full, id);
        }
        _ => {}
    }
}

/// `StringUtil.parseNextInt`: the next token, trimmed, or the default when
/// there is none or it isn't a number.
fn parse_next_int<'a>(st: &mut impl Iterator<Item = &'a str>, default: i32) -> i32 {
    st.next()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(default)
}

/// `//instance` / `//instances`: the overview page.
fn admin_instance_panel(world: &World, client_id: u32) {
    super::menu::send_admin_file(
        world,
        client_id,
        "instances.htm",
        &[
            ("instCount", world.instances.len().to_string()),
            ("tempCount", world.data.instance_templates.len().to_string()),
        ],
    );
}

/// `//instancecreate <templateId> [Alone|Party|CommandChannel]`.
fn instance_create(
    world: &mut World,
    client_id: u32,
    gm: i32,
    full: &str,
    template_id: i32,
    enter_group: Option<&str>,
) {
    if world.data.instance_templates.get(template_id).is_none() {
        send_sys_message(world, client_id, "Wrong parameters! Please try again.");
        return;
    }
    let party_or_self = |world: &World| crate::game_loop::party::group_or_self(world, gm);
    let members: Vec<i32> = match enter_group.unwrap_or("Alone") {
        "Alone" => vec![gm],
        "Party" => party_or_self(world),
        "CommandChannel" => {
            use crate::game_loop::party::command_channel::{
                cc_id_of_party, cc_members, party_id_of,
            };
            match party_id_of(world, gm).and_then(|p| cc_id_of_party(world, p)) {
                Some(cc) => cc_members(world, cc),
                None => party_or_self(world),
            }
        }
        _ => {
            send_sys_message(
                world,
                client_id,
                "Wrong enter group usage! Please use those values: Alone, Party or CommandChannel.",
            );
            return;
        }
    };
    let Some(instance_id) = instances::create_from_template(world, template_id, gm) else {
        return;
    };
    let loc = enter_location(world, template_id);
    if loc.is_some() {
        for member in members {
            if let Some(inst) = world.instances.get_mut(instance_id) {
                inst.allowed.insert(member);
            }
            instances::enter_at(world, member, instance_id, loc);
        }
    }
    send_template_details(world, client_id, full, template_id);
}

/// `instance.getEnterLocation()`, drawn once.
fn enter_location(world: &mut World, template_id: i32) -> Option<(i32, i32, i32)> {
    let template = world.data.instance_templates.get(template_id)?.clone();
    template.enter_location(|n| world.roll(n))
}

/// `//instanceteleport <instanceId>`.
fn instance_teleport(world: &mut World, client_id: u32, gm: i32, full: &str, id: i32) {
    let Some(template_id) = world.instances.get(id).map(|i| i.template_id) else {
        return;
    };
    let Some(loc) = enter_location(world, template_id) else {
        return;
    };
    if let Some(inst) = world.instances.get_mut(id) {
        inst.allowed.insert(gm);
    }
    instances::enter_at(world, gm, id, Some(loc));
    send_template_details(world, client_id, full, template_id);
}

/// `//instancedestroy <instanceId>`: the players inside are told, the GM
/// gets the count, then the instance goes and its template's page is drawn.
fn instance_destroy(world: &mut World, client_id: u32, full: &str, id: i32) {
    let Some(template_id) = world.instances.get(id).map(|i| i.template_id) else {
        return;
    };
    let mut members: Vec<i32> = world
        .instances
        .get(id)
        .map(|i| i.members.keys().copied().collect())
        .unwrap_or_default();
    members.sort_unstable();
    for &member in &members {
        crate::game_loop::helpers::send_to_player(
            world,
            member,
            crate::network::server_packets::ex_show_screen_message(
                "Your instance has been destroyed by Game Master!",
                2,
                10_000,
            ),
        );
    }
    send_sys_message(
        world,
        client_id,
        &format!(
            "You destroyed Instance {id} with {} players inside.",
            members.len()
        ),
    );
    instances::destroy(world, id);
    send_template_details(world, client_id, full, template_id);
}

/// `sendTemplateList`: four templates a page, the busiest first, through
/// `PageBuilder` with the next/prev strip. The `%pages%` table is there
/// whenever a page is, even with no strip in it.
fn send_template_list(world: &World, client_id: u32, page: i32) {
    const PER_PAGE: i32 = 4;
    let ids = crate::data::pet_data::java_hash_order(
        world.data.instance_templates.iter().map(|t| t.id).collect(),
    );
    let mut templates: Vec<&InstanceTemplate> = ids
        .iter()
        .filter_map(|&id| world.data.instance_templates.get(id))
        .collect();
    templates.sort_by_key(|t| std::cmp::Reverse(world.instances.world_count(t.id)));
    templates.retain(|t| !IGNORED_TEMPLATES.contains(&t.id));

    let count = templates.len() as i32;
    let pages = count / PER_PAGE + i32::from(count % PER_PAGE > 0);
    let page = page.max(0);
    let strip = if pages > 1 {
        super::spawn::next_prev_pager("bypass -h admin_instancelist", page, pages - 1)
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (PER_PAGE * current).max(0) as usize;

    let mut data = String::new();
    for t in templates.iter().skip(start).take(PER_PAGE as usize) {
        data.push_str(&format!(
            "<table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"250\"><font color=\"LEVEL\">{name} ({id})</font></td></tr></table>\
             <table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"83\">Active worlds:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\">{worlds}</td></tr>\
             <tr><td align=center fixwidth=\"83\">Detailed info:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\"><button value=\"Show me!\" action=\"bypass -h admin_instancelist id={id}\" width=\"85\" height=\"20\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br>",
            name = t.name.as_deref().unwrap_or("null"),
            id = t.id,
            worlds = fmt_worlds(world, t),
        ));
    }
    let pages_html = if pages > 0 {
        format!("<center><table width=\"100%\" cellspacing=0><tr>{strip}</tr></table></center>")
    } else {
        String::new()
    };
    super::menu::send_admin_file(
        world,
        client_id,
        "instances_list.htm",
        &[("pages", pages_html), ("data", data)],
    );
}

/// `sendTemplateDetails`: the template's stats and its live instances, the
/// emptiest first, each with Teleport and Destroy buttons. An unknown
/// template is the message and the overview page.
fn send_template_details(world: &mut World, client_id: u32, full: &str, template_id: i32) {
    let Some(t) = world.data.instance_templates.get(template_id) else {
        send_message(
            world,
            client_id,
            &format!("Instance template with id {template_id} does not exist!"),
        );
        admin_instance_panel(world, client_id);
        return;
    };
    // A template with no name anywhere is `replace(…, null)`'s exception.
    let Some(name) = t.name.clone() else {
        super::handler_exception(
            world,
            client_id,
            full,
            "java.lang.NullPointerException: Cannot invoke \"String.replaceAll(String, String)\" because \"value\" is null",
        );
        return;
    };

    let mut instance_list = String::from(
        "<table border=0 cellpadding=2 cellspacing=0 bgcolor=\"363636\"><tr>\
         <td fixwidth=\"83\"><font color=\"LEVEL\">Instance ID</font></td>\
         <td fixwidth=\"83\"><font color=\"LEVEL\">Teleport</font></td>\
         <td fixwidth=\"83\"><font color=\"LEVEL\">Destroy</font></td></tr></table>",
    );
    let mut live: Vec<(i32, usize)> = world
        .instances
        .iter()
        .filter(|(_, inst)| inst.template_id == template_id)
        .map(|(id, inst)| (id, inst.members.len()))
        .collect();
    live.sort_by_key(|&(id, count)| (count, id));
    for (id, _) in live {
        instance_list.push_str(&format!(
            "<table border=0 cellpadding=2 cellspacing=0 bgcolor=\"363636\"><tr>\
             <td fixwidth=\"83\">{id}</td>\
             <td fixwidth=\"83\"><button value=\"Teleport!\" action=\"bypass -h admin_instanceteleport {id}\" width=75 height=18 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>\
             <td fixwidth=\"83\"><button value=\"Destroy!\" action=\"bypass -h admin_instancedestroy {id}\" width=75 height=18 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td></tr></table>",
        ));
    }
    // `TimeUnit.MILLISECONDS.toMinutes(-1)` is 0.
    let empty_min = t.empty_destroy_min.max(0);
    let eject = t.eject_time(world.cfg.general.eject_dead_player_time_min);
    super::menu::send_admin_file(
        world,
        client_id,
        "instances_detail.htm",
        &[
            ("templateId", template_id.to_string()),
            ("templateName", name),
            ("activeWorlds", fmt_worlds(world, t)),
            ("duration", format!("{} minutes", t.duration_min)),
            ("emptyDuration", format!("{empty_min} minutes")),
            ("ejectDuration", format!("{eject} minutes")),
            (
                "removeBuff",
                (t.remove_buff != RemoveBuffType::None).to_string(),
            ),
            ("instanceList", instance_list),
        ],
    );
}

/// `"<worldCount> / <maxWorlds>"`, with -1 shown as "Unlimited".
fn fmt_worlds(world: &World, t: &InstanceTemplate) -> String {
    let cap = if t.max_worlds == -1 {
        "Unlimited".to_string()
    } else {
        t.max_worlds.to_string()
    };
    format!("{} / {}", world.instances.world_count(t.id), cap)
}

// ---------------------------------------------------------------------------
// `AdminInstanceZone` — the per-character instance-reuse view
// ---------------------------------------------------------------------------

/// `//instancezone [playername]` — the reuse ("re-enter") times a character is
/// holding, as a page with a Clear button per row: the named player, else the
/// target, else the GM.
///
/// Kept from Java: a target that is not a player shows nothing at all.
pub(super) fn admin_instancezone(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let subject = match args.first() {
        Some(name) => match super::find_online_player(world, name) {
            Some(oid) => oid,
            None => {
                send_sys_message(
                    world,
                    client_id,
                    &format!("The player {name} is not online"),
                );
                send_sys_message(world, client_id, "Usage: //instancezone [playername]");
                return;
            }
        },
        None => match crate::game_loop::combat::target::current(world, object_id) {
            Some(t) if world.objects.has_component::<crate::model::Player>(&t) => t,
            Some(_) => return,
            None => object_id,
        },
    };
    display_instance_times(world, client_id, subject);
}

/// `//instancezone_clear <playername> <instanceId>` — drop one reuse entry,
/// tell the GM and the player, and redraw the GM's own page. The name is
/// `InstanceNames.xml`'s, Java's `"null"` when it has none.
///
/// Kept from Java: every failure is "Failed clearing instance time: " with
/// the exception's message (`null` for a missing word, the
/// `NumberFormatException`'s for a bad id, and for an offline player the
/// `NullPointerException` of `player.getName()`, after the reuse row went
/// unchanged), then the usage line.
pub(super) fn admin_instancezone_clear(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let fail = |world: &World, message: &str| {
        send_sys_message(
            world,
            client_id,
            &format!("Failed clearing instance time: {message}"),
        );
        send_sys_message(
            world,
            client_id,
            "Usage: //instancezone_clear <playername> [instanceId]",
        );
    };
    let Some(name) = args.first() else {
        return fail(world, "null");
    };
    let player = super::find_online_player(world, name);
    let template_id = match args.get(1).map(|t| (t, t.parse::<i32>())) {
        None => return fail(world, "null"),
        Some((_, Ok(id))) => id,
        Some((t, Err(_))) => return fail(world, &format!("For input string: \"{t}\"")),
    };
    let Some(target) = player else {
        return fail(
            world,
            "Cannot invoke \"org.l2jmobius.gameserver.entity.actor.Player.getName()\" because \"player\" is null",
        );
    };
    let instance_name = world
        .data
        .instance_templates
        .instance_name(template_id)
        .unwrap_or("null")
        .to_string();
    crate::game_loop::space::instances::delete_instance_time(world, target, template_id);
    let player_name = crate::game_loop::helpers::player_name_or_empty(world, target);
    send_sys_message(
        world,
        client_id,
        &format!("Instance zone {instance_name} cleared for player {player_name}"),
    );
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, target) {
        send_message(
            world,
            cid,
            &format!("Admin cleared instance zone {instance_name} for you"),
        );
    }
    // "for refreshing instance window" — Java redraws the *GM's* own page.
    display_instance_times(world, client_id, object_id);
}

/// `AdminInstanceZone.display` — the page itself, one row per live penalty.
fn display_instance_times(world: &mut World, client_id: u32, subject: i32) {
    let name = crate::game_loop::helpers::player_name_or_empty(world, subject);
    let now = commons::util::now_millis();
    let mut rows = String::new();
    for (id, time) in crate::game_loop::space::instances::all_instance_times(world, subject) {
        let remaining = (time - now) / 1000;
        let (hours, minutes) = if remaining > 0 {
            (remaining / 3600, (remaining % 3600) / 60)
        } else {
            (0, 0)
        };
        let instance = world
            .data
            .instance_templates
            .instance_name(id)
            .unwrap_or("null");
        rows.push_str(&format!(
            "<tr><td>{instance}</td><td>{hours}:{minutes}</td><td><button value=\"Clear\" \
             action=\"bypass -h admin_instancezone_clear {name} {id}\" width=60 height=15 \
             back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        ));
    }
    let html = format!(
        "<html><title>Instances</title><center><table width=260>\
         <tr><td width=40><button value=\"Main\" action=\"bypass admin_admin\" width=40 height=21 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td width=180><center>Character Instances</center></td>\
         <td width=40><button value=\"Back\" action=\"bypass -h admin_current_player\" width=40 \
         height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br>\
         <font color=\"LEVEL\">Instances for {name}</font><center><br>\
         <table><tr><td width=150>Name</td><td width=50>Time</td><td width=70>Action</td></tr>\
         {rows}</table></html>"
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}
