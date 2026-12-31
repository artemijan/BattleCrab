//! `AdminInstance` — the GM instance panel (G27). Port of the datapack
//! `admincommandhandlers/AdminInstance`: an overview page (`//instance`), a
//! template list + per-template detail (`//listinstances` / `//instancelist
//! id=N`), and create / teleport / destroy, each of which redraws the detail
//! page. `AdminInstanceZone`'s per-player reuse view sits at the bottom.

use super::menu::show_admin_html_replace;
use super::send_message;
use crate::game_loop::helpers::nth_arg;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::instance_data::InstanceTemplate;
use std::fmt::Write as _;

/// Templates the retail panel hides from the list — the Olympiad arenas and the
/// Chambers of Delusion, all driven by their own managers (Java
/// `IGNORED_TEMPLATES`).
const IGNORED_TEMPLATES: &[i32] = &[127, 128, 129, 130, 131, 132, 147, 148, 149, 150];

/// `//instance` / `//instances`: the overview page (live-instance + template
/// counts).
pub(super) fn admin_instance_panel(world: &World, client_id: u32) {
    show_admin_html_replace(
        world,
        client_id,
        "instances.htm",
        &[
            ("instCount", world.instances.len().to_string()),
            ("tempCount", world.data.instance_templates.len().to_string()),
        ],
    );
}

/// `//listinstances` / `//instancelist [id=N] [page=N]`: `id>0` opens the
/// template detail, otherwise the template list (Java `processBypass`).
pub(super) fn admin_instance_list(world: &World, client_id: u32, args: &[&str]) {
    let template_id = kv_int(args, "id").unwrap_or(0);
    let page = kv_int(args, "page").unwrap_or(0);
    if template_id > 0 {
        send_template_details(world, client_id, template_id);
    } else {
        send_template_list(world, client_id, page);
    }
}

/// `//instancecreate <templateId> [Alone|Party|CommandChannel]`: build an
/// instance from the template and move the chosen group into it, then redraw
/// its detail page.
pub(super) fn admin_instance_create(world: &mut World, client_id: u32, gm_oid: i32, args: &[&str]) {
    // `StringUtil.parseNextInt(st, 0)`: a missing or bad id is template 0,
    // which does not exist.
    let template_id = nth_arg::<i32>(args, 0).unwrap_or(0);
    if world.data.instance_templates.get(template_id).is_none() {
        send_message(world, client_id, "Wrong parameters! Please try again.");
        return;
    }
    // Java's enter groups: the channel falls back to the party, the party to
    // the GM alone.
    let members: Vec<i32> = match args.get(1).copied().unwrap_or("Alone") {
        "Alone" => vec![gm_oid],
        "Party" => crate::game_loop::party::group_or_self(world, gm_oid),
        "CommandChannel" => {
            use crate::game_loop::party::command_channel as cc;
            cc::party_id_of(world, gm_oid)
                .and_then(|party| cc::cc_id_of_party(world, party))
                .map_or_else(
                    || crate::game_loop::party::group_or_self(world, gm_oid),
                    |channel| cc::cc_members(world, channel),
                )
        }
        _ => {
            send_message(
                world,
                client_id,
                "Wrong enter group usage! Please use those values: Alone, Party or CommandChannel.",
            );
            return;
        }
    };

    let Some(instance_id) = instances::create_from_template(world, template_id) else {
        send_message(world, client_id, "Wrong parameters! Please try again.");
        return;
    };
    for member in members {
        instances::enter(world, member, instance_id);
    }
    send_template_details(world, client_id, template_id);
}

/// The live instance a `parseNextInt(st, -1)` id names, as its template id.
/// Java answers a missing, bad or unknown id with nothing.
fn live_instance_template(world: &World, args: &[&str]) -> Option<(i32, i32)> {
    let id = nth_arg::<i32>(args, 0).unwrap_or(-1);
    world.instances.get(id).map(|i| (id, i.template_id))
}

/// `//instanceteleport <instanceId>`: enter an existing instance, then redraw
/// its detail page.
pub(super) fn admin_instance_teleport(
    world: &mut World,
    client_id: u32,
    gm_oid: i32,
    args: &[&str],
) {
    let Some((id, template_id)) = live_instance_template(world, args) else {
        return;
    };
    instances::enter(world, gm_oid, id);
    send_template_details(world, client_id, template_id);
}

/// `//instancedestroy <instanceId>`: tear an instance down (ousting anyone
/// inside), then redraw its template detail page.
pub(super) fn admin_instance_destroy(world: &mut World, client_id: u32, args: &[&str]) {
    let Some((id, template_id)) = live_instance_template(world, args) else {
        return;
    };
    let count = world.instances.member_count(id);
    // Java warns everyone inside before the teleport-out.
    let members: Vec<i32> = world
        .instances
        .get(id)
        .map_or_default(|i| i.members.keys().copied().collect());
    for member in members {
        crate::game_loop::helpers::send_to_player(
            world,
            member,
            network::server_packets::ex_show_screen_message(
                "Your instance has been destroyed by Game Master!",
                2,
                10_000,
            ),
        );
    }
    instances::destroy(world, id);
    send_message(
        world,
        client_id,
        &format!("You destroyed Instance {id} with {count} players inside."),
    );
    send_template_details(world, client_id, template_id);
}

/// Templates per page of `//instancelist` (Java's `PageBuilder.newBuilder(…, 4, …)`).
const TEMPLATES_PER_PAGE: usize = 4;

/// Java `sendTemplateList`: the non-ignored templates, most-populated first,
/// four a page under the next/prev strip.
fn send_template_list(world: &World, client_id: u32, page: i32) {
    let mut templates: Vec<&InstanceTemplate> = world
        .data
        .instance_templates
        .iter()
        .filter(|t| !IGNORED_TEMPLATES.contains(&t.id))
        .collect();
    templates.sort_by_key(|t| std::cmp::Reverse(world.instances.world_count(t.id)));

    let pages = templates.len().div_ceil(TEMPLATES_PER_PAGE).to_i32();
    let current = page.clamp(0, (pages - 1).max(0));
    // Java wraps the pager whenever there is a page at all (`getPages() > 0`).
    let page_links = if pages > 0 {
        format!(
            "<center><table width=\"100%\" cellspacing=0><tr>{}</tr></table></center>",
            super::spawn::next_prev_pager("bypass -h admin_instancelist", current, pages, " page=")
        )
    } else {
        String::new()
    };

    let mut data = String::new();
    for t in templates
        .into_iter()
        .skip(current.to_usize() * TEMPLATES_PER_PAGE)
        .take(TEMPLATES_PER_PAGE)
    {
        let _ = write!(
            data,
            "<table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"250\"><font color=\"LEVEL\">{name} ({id})</font></td></tr></table>\
             <table border=0 cellpadding=0 cellspacing=0 bgcolor=\"363636\">\
             <tr><td align=center fixwidth=\"83\">Active worlds:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\">{worlds}</td></tr>\
             <tr><td align=center fixwidth=\"83\">Detailed info:</td><td align=center fixwidth=\"83\"></td>\
             <td align=center fixwidth=\"83\"><button value=\"Show me!\" action=\"bypass -h admin_instancelist id={id}\" width=\"85\" height=\"20\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br>",
            name = template_name(t),
            id = t.id,
            worlds = fmt_worlds(world, t)
        );
    }
    show_admin_html_replace(
        world,
        client_id,
        "instances_list.htm",
        &[("pages", page_links), ("data", data)],
    );
}

/// Java `sendTemplateDetails`: the template's stats plus the live instances made
/// from it, each with Teleport / Destroy buttons.
fn send_template_details(world: &World, client_id: u32, template_id: i32) {
    let Some(t) = world.data.instance_templates.get(template_id) else {
        send_message(
            world,
            client_id,
            &format!("Instance template with id {template_id} does not exist!"),
        );
        admin_instance_panel(world, client_id);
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
        .of_template(template_id)
        .map(|(id, inst)| (id, inst.members.len()))
        .collect();
    live.sort_by_key(|(_, count)| *count); // Java sorts by player count
    for (id, _) in live {
        let _ = write!(
            instance_list,
            "<table border=0 cellpadding=2 cellspacing=0 bgcolor=\"363636\"><tr>\
             <td fixwidth=\"83\">{id}</td>\
             <td fixwidth=\"83\"><button value=\"Teleport!\" action=\"bypass -h admin_instanceteleport {id}\" width=75 height=18 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>\
             <td fixwidth=\"83\"><button value=\"Destroy!\" action=\"bypass -h admin_instancedestroy {id}\" width=75 height=18 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td></tr></table>"
        );
    }

    show_admin_html_replace(
        world,
        client_id,
        "instances_detail.htm",
        &[
            ("templateId", template_id.to_string()),
            ("templateName", template_name(t).to_string()),
            ("activeWorlds", fmt_worlds(world, t)),
            ("duration", format!("{} minutes", t.duration_min)),
            ("emptyDuration", format!("{} minutes", t.empty_destroy_min)),
            // Eject time and remove-buff aren't modeled yet (unused by the
            // lifecycle); shown as their retail defaults.
            ("ejectDuration", "0 minutes".to_string()),
            ("removeBuff", "false".to_string()),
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

/// The display name (Java's field defaults to "`UnknownInstance`" when the XML
/// has no `name` attribute).
fn template_name(t: &InstanceTemplate) -> &str {
    t.name.as_deref().unwrap_or("UnknownInstance")
}

/// The GM's party members, or just the GM when they aren't in one.
/// `id=N` / `page=N`-style bypass argument (Java `BypassParser`).
fn kv_int(args: &[&str], key: &str) -> Option<i32> {
    args.iter().find_map(|a| {
        let (k, v) = a.split_once('=')?;
        if k == key {
            v.trim().parse().ok()
        } else {
            None
        }
    })
}

// ---------------------------------------------------------------------------
// `AdminInstanceZone` — the per-character instance-reuse view
// ---------------------------------------------------------------------------

/// `//instancezone [playername]` — the reuse ("re-enter") times a character is
/// holding, as a page with a Clear button per row. Without a name it is the
/// targeted player's page; a target that is no player shows nothing, and no
/// target at all the GM's own.
pub(super) fn admin_instancezone(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let subject = match args.first() {
        Some(name) => {
            if let Some(oid) = super::lookup::find_online_player(world, name) {
                oid
            } else {
                send_message(
                    world,
                    client_id,
                    &format!("The player {name} is not online"),
                );
                send_message(world, client_id, "Usage: //instancezone [playername]");
                return;
            }
        }
        None => match crate::game_loop::combat::target::current(world, object_id) {
            Some(t) if world.objects.has_component::<data::model::Player>(&t) => t,
            Some(_) => return,
            None => object_id,
        },
    };
    display_instance_times(world, client_id, subject);
}

/// `//instancezone_clear <playername> <instanceId>` — drop one reuse entry,
/// tell the GM and the player, and redraw the GM's own page (Java's
/// `display(activeChar, activeChar)`). Any failure is Java's catch: "Failed
/// clearing instance time: " with the exception's message, then the usage
/// line.
pub(super) fn admin_instancezone_clear(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let fail = |world: &World, why: String| {
        send_message(
            world,
            client_id,
            &format!("Failed clearing instance time: {why}"),
        );
        send_message(
            world,
            client_id,
            "Usage: //instancezone_clear <playername> [instanceId]",
        );
    };
    // Java's order: the player token, then `parseInt` of the id (a missing
    // token's `NoSuchElementException` has no message, a bad one is
    // `NumberFormatException`'s `For input string: "x"`), then the offline
    // player's null dereference. J, fixed: that last one prints the NPE's
    // message, whose wording hangs on the JVM's helpful-NPE setting; the
    // port says what it means, in `//instancezone`'s words.
    let (Some(name), Some(id_token)) = (args.first(), args.get(1)) else {
        fail(world, "null".to_string());
        return;
    };
    let Ok(template_id) = id_token.parse::<i32>() else {
        fail(world, format!("For input string: \"{id_token}\""));
        return;
    };
    let Some(target) = super::lookup::find_online_player(world, name) else {
        fail(world, format!("The player {name} is not online"));
        return;
    };
    // `InstanceManager.getInstanceName` (`InstanceNames.xml`), Java's
    // `null` printed as such.
    let instance_name: String = world
        .data
        .instance_templates
        .instance_name(template_id)
        .unwrap_or("null")
        .to_string();
    crate::game_loop::space::instances::delete_instance_time(world, target, template_id);
    let player_name = crate::game_loop::helpers::player_name_or_empty(world, target);
    send_message(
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

/// `AdminInstanceZone.display` — the page itself.
fn display_instance_times(world: &mut World, client_id: u32, subject: i32) {
    let name = crate::game_loop::helpers::player_name_or_empty(world, subject);
    let now = world.now_millis();
    let mut rows = String::new();
    for (id, end) in crate::game_loop::space::instances::all_instance_times(world, subject) {
        let left = ((end - now) / 1000).max(0);
        let instance = world
            .data
            .instance_templates
            .instance_name(id)
            .unwrap_or("null");
        let _ = write!(
            rows,
            "<tr><td>{instance}</td><td>{}:{}</td><td><button value=\"Clear\" \
             action=\"bypass -h admin_instancezone_clear {name} {id}\" width=60 height=15 \
             back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>",
            left / 3600,
            (left % 3600) / 60
        );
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
