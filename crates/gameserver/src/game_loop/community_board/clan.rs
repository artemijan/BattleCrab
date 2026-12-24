//! The retail clan and region boards: clan list, clan home and the clan
//! notice page.

use super::read_html;
use super::send_cb_html;
use crate::game_loop::clans;
use crate::game_loop::helpers::send_to_client;
use crate::world::World;

/// The `<a>` to a clan's home page that `RegionBoard` puts in its owning-clan
/// cells.
fn clan_home_link(clan_id: i32, clan_name: &str) -> String {
    format!("<a action=\"bypass _bbsclan_clanhome;{clan_id}\">{clan_name}</a>")
}

/// `RegionBoard.onCommand`: `_bbsloc` renders the nine regions off the
/// castles — name fstring, owning clan (a link to its home page) + alliance,
/// buy-tax — and `_bbsloc;<id>` the detail page of one region.
pub(super) fn show_region_board(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    if let Some(id) = command.strip_prefix("_bbsloc;") {
        return show_region(world, client_id, object_id, command, id);
    }
    if command != "_bbsloc" {
        return;
    }
    world
        .cb_last_bypass
        .insert(object_id, ("Region".to_string(), command.to_string()));
    // The region-name npcstring ids, castle 1..=9 (Java `REGIONS`).
    const REGIONS: [i32; 9] = [1049, 1052, 1053, 1057, 1060, 1059, 1248, 1247, 1056];
    let Some(row_tpl) = read_html(
        world,
        client_id,
        "data/html/CommunityBoard/region_list.html",
    ) else {
        return;
    };
    let mut rows = String::new();
    for (i, name) in REGIONS.iter().enumerate() {
        let castle_id = i as i32 + 1;
        let owner = crate::game_loop::siege::owner_clan_id_opt(world, castle_id)
            .and_then(|id| world.clans.get(&id));
        // No owner reads "NPC" / "None"; an owner outside any alliance "None".
        let clan_cell = owner
            .map(|c| clan_home_link(c.id, &c.name))
            .unwrap_or("NPC".to_string());
        let ally_cell = owner
            .filter(|c| !c.ally_name.is_empty())
            .map(|c| c.ally_name.clone())
            .unwrap_or("None".to_string());
        let tax = crate::game_loop::siege::treasury::tax_percent(
            world,
            castle_id,
            crate::model::castle::TaxType::Buy,
        );
        rows.push_str(
            &row_tpl
                .replace("%region_id%", &i.to_string())
                .replace("%region_name%", &name.to_string())
                .replace("%region_owning_clan%", &clan_cell)
                .replace("%region_owning_clan_alliance%", &ally_cell)
                .replace("%region_tax_rate%", &format!("{tax}%")),
        );
    }
    let Some(html) = read_html(world, client_id, "data/html/CommunityBoard/region.html") else {
        return;
    };
    send_cb_html(world, client_id, &html.replace("%region_list%", &rows));
}

/// `RegionBoard`'s `_bbsloc;<id>` branch: `region_show.html` for the castle
/// `id + 1` — lord, owning clan, alliance, tax and the next siege date — and
/// the region's clan hall table.
fn show_region(world: &mut World, client_id: u32, object_id: i32, command: &str, id: &str) {
    world
        .cb_last_bypass
        .insert(object_id, ("Region>".to_string(), command.to_string()));
    // `StringUtil.isNumeric`: digits only, then the range check against the
    // castle count. Both failures are Java's warn and nothing sent.
    let region_id = if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        id.parse::<usize>().ok()
    } else {
        None
    };
    let Some(region_id) = region_id.filter(|&r| r < world.castles.len()) else {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "region-board",
            &format!(
                "CommunityBoard: player {object_id} sent an invalid region bypass [{command}]."
            ),
        );
        return;
    };
    let castle_id = region_id as i32 + 1;
    let Some((castle_name, siege_date)) = world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .map(|c| (c.name.clone(), c.siege_date))
    else {
        return;
    };
    let owner = crate::game_loop::siege::owner_clan_id_opt(world, castle_id)
        .and_then(|id| world.clans.get(&id));
    let lord = owner
        .map(|c| c.leader_name().to_string())
        .unwrap_or("NPC".to_string());
    let clan_cell = owner
        .map(|c| clan_home_link(c.id, &c.name))
        .unwrap_or("NPC".to_string());
    let ally_cell = owner
        .filter(|c| !c.ally_name.is_empty())
        .map(|c| c.ally_name.clone())
        .unwrap_or("None".to_string());
    let tax = crate::game_loop::siege::treasury::tax_percent(
        world,
        castle_id,
        crate::model::castle::TaxType::Buy,
    );
    // `SimpleDateFormat("dd-MM-yyyy HH:mm")`; UTC here, like the port's other
    // date formatters.
    let (year, month, day, hour, minute, _) = commons::util::civil_from_millis(siege_date);
    let siege_date = format!("{day:02}-{month:02}-{year:04} {hour:02}:{minute:02}");
    let Some(html) = read_html(
        world,
        client_id,
        "data/html/CommunityBoard/region_show.html",
    ) else {
        return;
    };
    // The clan hall table. Java fills it from `SELECT id, name, ownerId,
    // location FROM clanhall WHERE location = ?`, but this dist's `clanhall`
    // table has neither a `name` nor a `location` column, so the query fails
    // and every region shows the empty line. The port has no hall-to-region
    // mapping either, so it renders that same outcome.
    let halls_list = "<br><br><table width=610 bgcolor=A7A19A><tr><td width=5></td>\
         <td width=200>Clan Hall Name</td><td width=200>Owning Clan</td>\
         <td width=200>Clan Leader Name</td><td width=5></td></tr></table><br1>\
         <table width=610><tr><td align=\"left\">There are no clan halls in this region.</td></tr></table>";
    let html = html
        .replace("%regionName%", &castle_name)
        .replace("%tax%", &format!("{tax}%"))
        .replace("%lord%", &lord)
        .replace("%clanName%", &clan_cell)
        .replace("%allyName%", &ally_cell)
        .replace("%siegeDate%", &siege_date)
        .replace("%hallsList%", halls_list);
    send_cb_html(world, client_id, &html);
}

/// `ClanBoard.onCommand`: the clan list, the clan home page, and the notice
/// edit/enable/disable flow. Every `_bbsclan*` command lands here, as Java's
/// prefix lookup sends it; one that matches no branch gets Java's "need
/// development" page.
pub(super) fn show_clan_board(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    let my_clan = clans::clan_of(world, object_id);
    let add_bypass = |world: &mut World, title: &str| {
        world
            .cb_last_bypass
            .insert(object_id, (title.to_string(), command.to_string()));
    };
    // `Integer.parseInt(command.split(";")[1])`.
    let arg = command
        .split(';')
        .nth(1)
        .and_then(|a| a.parse::<i32>().ok());
    if command == "_bbsclan" {
        add_bypass(world, "Clan");
        let eligible = my_clan
            .and_then(|id| world.clans.get(&id))
            .is_some_and(|c| c.level >= 2);
        match my_clan {
            Some(clan_id) if eligible => clan_home(world, client_id, object_id, clan_id),
            _ => clan_list(world, client_id, object_id, 1),
        }
    } else if command.starts_with("_bbsclan_clanlist") {
        add_bypass(world, "Clan List");
        if command == "_bbsclan_clanlist" {
            clan_list(world, client_id, object_id, 1);
        } else if command.starts_with("_bbsclan_clanlist;") {
            // A page that does not parse is Java's page 1.
            clan_list(world, client_id, object_id, arg.unwrap_or(1));
        }
    } else if command.starts_with("_bbsclan_clanhome") {
        add_bypass(world, "Clan Home");
        // `clanHome(player)` for the bare command and for an id that does not
        // parse: the viewer's own clan (nothing for a clanless viewer, where
        // Java throws).
        let target = if command == "_bbsclan_clanhome" {
            my_clan
        } else if command.starts_with("_bbsclan_clanhome;") {
            arg.or(my_clan)
        } else {
            None
        };
        if let Some(id) = target {
            clan_home(world, client_id, object_id, id);
        }
    } else if command.starts_with("_bbsclan_clannotice_edit;") {
        add_bypass(world, "Clan Edit");
        clan_notice_page(world, client_id, object_id);
    } else if command.starts_with("_bbsclan_clannotice_enable")
        || command.starts_with("_bbsclan_clannotice_disable")
    {
        let enable = command.starts_with("_bbsclan_clannotice_enable");
        add_bypass(
            world,
            if enable {
                "Clan Notice Enable"
            } else {
                "Clan Notice Disable"
            },
        );
        // Only the leader toggles the notice. Java's `setNoticeEnabled` here
        // has no leader check, so any member could switch the clan's login
        // popup on or off — a Java bug, fixed.
        let leads = my_clan
            .and_then(|id| world.clans.get(&id))
            .is_some_and(|c| c.leader_id == object_id);
        if let Some(clan_id) = my_clan.filter(|_| leads) {
            // `storeNotice(getNotice(), enabled)`: the row is rewritten with
            // the sanitised text.
            let text = world
                .clan_notices
                .get(&clan_id)
                .map(|(_, t)| clans::announce::sanitised_notice(t))
                .unwrap_or_default();
            world.clan_notices.insert(clan_id, (enable, text.clone()));
            let _ = world.db.send(crate::db::DbCommand::SaveClanNotice {
                clan_id,
                enabled: enable,
                notice: text,
            });
        }
        clan_notice_page(world, client_id, object_id);
    } else {
        send_cb_html(
            world,
            client_id,
            &format!(
                "<html><body><br><br><center>Command {command} need development.</center><br><br></body></html>"
            ),
        );
    }
}

/// `ClanBoard.writeCommunityBoardCommand` — `Write Notice Set _ Content
/// Content Content`: the leader stores `arg3` as the clan notice
/// (`Clan.setNotice`, cut at 8192 characters) and gets SM 1556.
pub(super) fn write_clan_notice(world: &mut World, client_id: u32, object_id: i32, text: &str) {
    // Java `SystemMessageId.YOUR_CLAN_NOTICE_HAS_BEEN_SAVED` (1556); not in
    // `sm_ids` yet.
    use crate::network::server_packets::sm_ids::YOUR_CLAN_NOTICE_HAS_BEEN_SAVED;
    let Some(clan_id) = clans::clan_of(world, object_id) else {
        return;
    };
    let is_leader = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.leader_id == object_id);
    if !is_leader {
        return;
    }
    let notice = clans::announce::truncated_notice(text.to_string());
    let enabled = world
        .clan_notices
        .get(&clan_id)
        .map(|(e, _)| *e)
        .unwrap_or(false);
    world
        .clan_notices
        .insert(clan_id, (enabled, notice.clone()));
    let _ = world.db.send(crate::db::DbCommand::SaveClanNotice {
        clan_id,
        enabled,
        notice,
    });
    send_to_client(
        world,
        client_id,
        crate::network::server_packets::system_message_with(YOUR_CLAN_NOTICE_HAS_BEEN_SAVED, &[]),
    );
}

/// Rows per page of the clan list.
const CLANS_PER_PAGE: i32 = 7;

/// Java `ClanBoard.clanList` — the breadcrumb, the GO TO MY CLAN bar, 7 clans
/// per page, the page strip and the search row.
///
/// Three Java bugs are fixed here rather than copied: its row window runs
/// from `(page-1)*7` through `(page+1)*7`, so a page shows up to 15 rows and
/// overlaps the next two; its page count divides by 8 while the pages step by
/// 7, so the last clans can sit on a page the strip never links; and its
/// "previous" button omits the `bypass` word, so it does nothing.
pub(super) fn clan_list(world: &mut World, client_id: u32, object_id: i32, page: i32) {
    let page = page.max(1);
    let my_clan = clans::clan_of_or_zero(world, object_id);
    let mut clans: Vec<(i32, String, String, i32, usize)> = world
        .clans
        .values()
        .map(|c| {
            (
                c.id,
                c.name.clone(),
                c.leader_name().to_string(),
                c.level,
                c.members.len(),
            )
        })
        .collect();
    clans.sort_by_key(|c| c.0);
    let mut html = format!(
        "<html><body><br><br><center><br1><br1><table border=0 cellspacing=0 cellpadding=0><tr>\
         <td FIXWIDTH=15>&nbsp;</td><td width=610 height=30 align=left>\
         <a action=\"bypass _bbshome\">HOME</a> &nbsp;&gt;\
         <a action=\"bypass _bbsclan_clanlist\"> CLAN COMMUNITY </a></td></tr></table>\
         <table border=0 cellspacing=0 cellpadding=0 width=610 bgcolor=434343><tr><td height=10></td></tr>\
         <tr><td fixWIDTH=5></td><td fixWIDTH=600>\
         <a action=\"bypass _bbsclan_clanhome;{my_clan}\">[GO TO MY CLAN]</a>&nbsp;&nbsp;</td>\
         <td fixWIDTH=5></td></tr><tr><td height=10></td></tr></table><br>\
         <table border=0 cellspacing=0 cellpadding=2 bgcolor=5A5A5A width=610><tr><td FIXWIDTH=5></td>\
         <td FIXWIDTH=200 align=center>CLAN NAME</td><td FIXWIDTH=200 align=center>CLAN LEADER</td>\
         <td FIXWIDTH=100 align=center>CLAN LEVEL</td><td FIXWIDTH=100 align=center>CLAN MEMBERS</td>\
         <td FIXWIDTH=5></td></tr></table><img src=\"L2UI.Squareblank\" width=\"1\" height=\"5\">",
    );
    let first = ((page - 1) * CLANS_PER_PAGE) as usize;
    for (id, name, leader, level, members) in clans.iter().skip(first).take(CLANS_PER_PAGE as usize)
    {
        html.push_str(&format!(
            "<img src=\"L2UI.SquareBlank\" width=\"610\" height=\"3\">\
             <table border=0 cellspacing=0 cellpadding=0 width=610><tr> <td FIXWIDTH=5></td>\
             <td FIXWIDTH=200 align=center><a action=\"bypass _bbsclan_clanhome;{id}\">{name}</a></td>\
             <td FIXWIDTH=200 align=center>{leader}</td>\
             <td FIXWIDTH=100 align=center>{level}</td>\
             <td FIXWIDTH=100 align=center>{members}</td><td FIXWIDTH=5></td></tr>\
             <tr><td height=5></td></tr></table>\
             <img src=\"L2UI.SquareBlank\" width=\"610\" height=\"3\">\
             <img src=\"L2UI.SquareGray\" width=\"610\" height=\"1\">",
        ));
    }
    html.push_str(
        "<img src=\"L2UI.SquareBlank\" width=\"610\" height=\"2\"><table cellpadding=0 cellspacing=2 border=0><tr>",
    );
    if page == 1 {
        html.push_str(
            "<td><button action=\"\" back=\"l2ui_ch3.prev1_down\" fore=\"l2ui_ch3.prev1\" width=16 height=16 ></td>",
        );
    } else {
        html.push_str(&format!(
            "<td><button action=\"bypass _bbsclan_clanlist;{}\" back=\"l2ui_ch3.prev1_down\" fore=\"l2ui_ch3.prev1\" width=16 height=16 ></td>",
            page - 1
        ));
    }
    // The page count: the clans over the page size, rounded up.
    let pages = (clans.len() as i32 + CLANS_PER_PAGE - 1) / CLANS_PER_PAGE;
    for i in 1..=pages {
        if i == page {
            html.push_str(&format!("<td> {i} </td>"));
        } else {
            html.push_str(&format!(
                "<td><a action=\"bypass _bbsclan_clanlist;{i}\"> {i} </a></td>"
            ));
        }
    }
    if page >= pages {
        html.push_str(
            "<td><button action=\"\" back=\"l2ui_ch3.next1_down\" fore=\"l2ui_ch3.next1\" width=16 height=16 ></td>",
        );
    } else {
        html.push_str(&format!(
            "<td><button action=\"bypass _bbsclan_clanlist;{}\" back=\"l2ui_ch3.next1_down\" fore=\"l2ui_ch3.next1\" width=16 height=16 ></td>",
            page + 1
        ));
    }
    // The search row. Its `Write 5 -1 0 Search keyword keyword` submit is a
    // Java TODO: the write handler answers it "not implemented yet".
    html.push_str(
        "</tr></table><table border=0 cellspacing=0 cellpadding=0><tr><td width=610>\
         <img src=\"sek.cbui141\" width=\"610\" height=\"1\"></td></tr></table><table border=0><tr>\
         <td><combobox width=65 var=keyword list=\"Name;Ruler\"></td>\
         <td><edit var = \"Search\" width=130 height=11 length=\"16\"></td>\
         <td><button value=\"&$420;\" action=\"Write 5 -1 0 Search keyword keyword\" \
         back=\"l2ui_ch3.smallbutton2_down\" width=65 height=20 fore=\"l2ui_ch3.smallbutton2\"> </td> \
         </tr></table><br><br></center></body></html>",
    );
    send_cb_html(world, client_id, &html);
}

/// Java's level-2 refusal, shared by `clanHome` and `clanNotice`: SM 1050,
/// then `onCommand("_bbsclan_clanlist")`.
fn refuse_below_level_2(world: &mut World, client_id: u32, object_id: i32) {
    send_to_client(
        world,
        client_id,
        crate::network::server_packets::system_message_with(
            crate::network::server_packets::sm_ids::THERE_ARE_NO_COMMUNITIES_IN_MY_CLAN_CLAN_COMMUNITIES_ARE_ALLOWED_FOR_CLANS_WITH_SKILL_LEVELS_OF_2_AND_HIGHER,
            &[],
        ),
    );
    show_clan_board(world, client_id, object_id, "_bbsclan_clanlist");
}

/// Java `ClanBoard.clanHome` — the clan info page (level ≥ 2, else back to
/// the list with SM 1050): breadcrumb, the announcement / bulletin / mail /
/// notice links, and the name, level, members, leader and alliance rows.
pub(super) fn clan_home(world: &mut World, client_id: u32, object_id: i32, clan_id: i32) {
    let Some((name, level, members, leader, ally)) = world.clans.get(&clan_id).map(|c| {
        (
            c.name.clone(),
            c.level,
            c.members.len(),
            c.leader_name().to_string(),
            c.ally_name.clone(),
        )
    }) else {
        return;
    };
    if level < 2 {
        return refuse_below_level_2(world, client_id, object_id);
    }
    let html = format!(
        "<html><body><center><br><br><br1><br1><table border=0 cellspacing=0 cellpadding=0><tr>\
         <td FIXWIDTH=15>&nbsp;</td><td width=610 height=30 align=left>\
         <a action=\"bypass _bbshome\">HOME</a> &nbsp;&gt; \
         <a action=\"bypass _bbsclan_clanlist\"> CLAN COMMUNITY </a> &nbsp;&gt; \
         <a action=\"bypass _bbsclan_clanhome;{clan_id}\"> &amp;$802; </a></td></tr></table>\
         <table border=0 cellspacing=0 cellpadding=0 width=610 bgcolor=434343><tr><td height=10></td></tr>\
         <tr><td fixWIDTH=5></td><td fixwidth=600>\
         <a action=\"bypass _bbsclan_clanhome;{clan_id};announce\">[CLAN ANNOUNCEMENT]</a> \
         <a action=\"bypass _bbsclan_clanhome;{clan_id};cbb\">[CLAN BULLETIN BOARD]</a>\
         <a action=\"bypass _bbsclan_clanhome;{clan_id};cmail\">[CLAN MAIL]</a>&nbsp;&nbsp;\
         <a action=\"bypass _bbsclan_clannotice_edit;{clan_id};cnotice\">[CLAN NOTICE]</a>&nbsp;&nbsp;</td>\
         <td fixWIDTH=5></td></tr><tr><td height=10></td></tr></table>\
         <table border=0 cellspacing=0 cellpadding=0 width=610><tr><td height=10></td></tr>\
         <tr><td fixWIDTH=5></td><td fixwidth=290 valign=top></td><td fixWIDTH=5></td>\
         <td fixWIDTH=5 align=center valign=top><img src=\"l2ui.squaregray\" width=2  height=128></td>\
         <td fixWIDTH=5></td><td fixwidth=295>\
         <table border=0 cellspacing=0 cellpadding=0 width=295>\
         <tr><td fixWIDTH=100 align=left>CLAN NAME</td><td fixWIDTH=195 align=left>{name}</td></tr>\
         <tr><td height=7></td></tr>\
         <tr><td fixWIDTH=100 align=left>CLAN LEVEL</td><td fixWIDTH=195 align=left height=16>{level}</td></tr>\
         <tr><td height=7></td></tr>\
         <tr><td fixWIDTH=100 align=left>CLAN MEMBERS</td><td fixWIDTH=195 align=left height=16>{members}</td></tr>\
         <tr><td height=7></td></tr>\
         <tr><td fixWIDTH=100 align=left>CLAN LEADER</td><td fixWIDTH=195 align=left height=16>{leader}</td></tr>\
         <tr><td height=7></td></tr><tr><td height=7></td></tr>\
         <tr><td fixWIDTH=100 align=left>ALLIANCE</td><td fixWIDTH=195 align=left height=16>{ally}</td></tr>\
         </table></td><td fixWIDTH=5></td></tr><tr><td height=10></td></tr></table>\
         <img src=\"L2UI.squareblank\" width=\"1\" height=\"5\">\
         <img src=\"L2UI.squaregray\" width=\"610\" height=\"1\"><br></center><br> <br></body></html>",
    );
    send_cb_html(world, client_id, &html);
}

/// Java `ClanBoard.clanNotice` — the leader's edit form (the on/off toggle
/// and the `Write Notice Set` MultiEdit, pre-filled with the current notice)
/// or the member's read view. The notice text is `Clan.getNotice()` in both:
/// sanitised, so a stored notice cannot put markup on the page.
pub(super) fn clan_notice_page(world: &mut World, client_id: u32, object_id: i32) {
    let Some(clan_id) = clans::clan_of(world, object_id) else {
        return;
    };
    let Some((level, is_leader)) = world
        .clans
        .get(&clan_id)
        .map(|c| (c.level, c.leader_id == object_id))
    else {
        return;
    };
    if level < 2 {
        return refuse_below_level_2(world, client_id, object_id);
    }
    let (enabled, text) = world
        .clan_notices
        .get(&clan_id)
        .map(|(e, t)| (*e, clans::announce::sanitised_notice(t)))
        .unwrap_or((false, String::new()));
    let mut html = format!(
        "<html><body><br><br><table border=0 width=610><tr><td width=10></td><td width=600 align=left>\
         <a action=\"bypass _bbshome\">HOME</a> &gt; \
         <a action=\"bypass _bbsclan_clanlist\"> CLAN COMMUNITY </a>  &gt; \
         <a action=\"bypass _bbsclan_clanhome;{clan_id}\"> &amp;$802; </a></td></tr></table>",
    );
    if is_leader {
        let toggle = if enabled {
            "<tr><td fixwidth=610> Clan Notice Function:&nbsp;&nbsp;&nbsp;on&nbsp;&nbsp;&nbsp;/&nbsp;&nbsp;&nbsp;<a action=\"bypass _bbsclan_clannotice_disable\">off</a>"
        } else {
            "<tr><td fixwidth=610> Clan Notice Function:&nbsp;&nbsp;&nbsp;<a action=\"bypass _bbsclan_clannotice_enable\">on</a>&nbsp;&nbsp;&nbsp;/&nbsp;&nbsp;&nbsp;off"
        };
        html.push_str(
            "<br><br><center><table width=610 border=0 cellspacing=0 cellpadding=0><tr><td fixwidth=610>\
             <font color=\"AAAAAA\">The Clan Notice function allows the clan leader to send messages \
             through a pop-up window to clan members at login.</font> </td></tr><tr><td height=20></td></tr>",
        );
        html.push_str(toggle);
        html.push_str(
            "</td></tr></table><img src=\"L2UI.Squaregray\" width=\"610\" height=\"1\"><br> <br>\
             <table width=610 border=0 cellspacing=2 cellpadding=0><tr><td>Edit Notice: </td></tr>\
             <tr><td height=5></td></tr>\
             <tr><td><MultiEdit var =\"Content\" width=610 height=100></td></tr></table><br>\
             <table width=610 border=0 cellspacing=0 cellpadding=0><tr><td height=5></td></tr><tr>\
             <td align=center FIXWIDTH=65><button value=\"&$140;\" \
             action=\"Write Notice Set _ Content Content Content\" back=\"l2ui_ch3.smallbutton2_down\" \
             width=65 height=20 fore=\"l2ui_ch3.smallbutton2\" ></td><td align=center FIXWIDTH=45></td>\
             <td align=center FIXWIDTH=500></td></tr></table></center></body></html>",
        );
        // `HtmlUtil.sendCBHtml(player, html, fillMultiEdit)`: the page goes
        // out as the single `1001` packet, followed by `fillMultiEditContent`
        // — the `1002` argument list that puts the current notice in the
        // edit box (`ShowBoard(List<String>)`: each argument followed by
        // `\u0008`).
        super::record_cb_html(world, client_id, &html);
        send_to_client(
            world,
            client_id,
            crate::network::server_packets::show_board("1001", Some(&html)),
        );
        let player_name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
        let account = super::account_of(world, client_id).unwrap_or_default();
        let object_id_text = object_id.to_string();
        let args: [&str; 17] = [
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            &player_name,
            &object_id_text,
            &account,
            "9",
            " ",
            " ",
            &text,
            "0",
            "0",
            "0",
            "0",
        ];
        let mut content = String::new();
        for arg in args {
            content.push_str(arg);
            content.push('\u{0008}');
        }
        send_to_client(
            world,
            client_id,
            crate::network::server_packets::show_board("1002", Some(&content)),
        );
    } else {
        html.push_str(
            "<img src=\"L2UI.squareblank\" width=\"1\" height=\"10\"><center>\
             <table border=0 cellspacing=0 cellpadding=0><tr><td>You are not your clan's leader, \
             and therefore cannot change the clan notice</td></tr></table>",
        );
        if enabled {
            html.push_str(&format!(
                "<table border=0 cellspacing=0 cellpadding=0><tr><td>The current clan notice:</td></tr>\
                 <tr><td fixwidth=5></td><td FIXWIDTH=600 align=left>{text}</td><td fixqqwidth=5></td></tr></table>",
            ));
        }
        html.push_str("</center></body></html>");
        send_cb_html(world, client_id, &html);
    }
}
