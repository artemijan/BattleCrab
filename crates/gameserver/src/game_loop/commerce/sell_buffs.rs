//! Sell buffs — port of `instancemanager/SellBuffsManager` +
//! `custom/SellBuff/SellBuff.java`, gated on `Custom/SellBuffs.ini`
//! (`SellBuffEnable = True` on this dist).
//!
//! A character sits down, lists some of their own buffs at a price each, and
//! other players walk up and buy a cast. The shop rides the `PACKAGE_SELL`
//! private-store type — so other clients draw the usual shop label and the
//! seller sits — but everything else is its own: its own list, its own
//! community-board pages, its own bypasses.
//!
//! **The menus are community-board html** (`CommunityBoardHandler.
//! separateAndSend`), not `NpcHtmlMessage`, which is why every page arrives
//! through [`crate::game_loop::community_board`]'s chunked sender.
//!
//! Buying is deliberately asymmetric: the **buyer** pays the price in
//! `PaymentID`, the **seller** pays the MP, and the skill lands on the buyer.
//! A seller too low on MP is refused with a message rather than the cast
//! silently failing.

use crate::game_loop::character::inventory;
use crate::game_loop::combat::duel;
use crate::game_loop::helpers::{
    format_amount, is_dead, nth_arg, player_name_or_empty, send_message,
};
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::known_level;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use network::server_packets as sp;
use std::fmt::Write as _;

/// Java `Npc.INTERACTION_DISTANCE` — how close a buyer must stand.
const INTERACTION_DISTANCE: f64 = 150.0;
/// `SellBuffsManager`'s page size (`ceiling = index + 10`).
const PAGE_SIZE: usize = 10;
/// Java `PrivateStoreType.PACKAGE_SELL`, the type a buff shop wears.
const STORE_TYPE_PACKAGE_SELL: u8 = 8;
/// The html these pages live in.
const HTML_FOLDER: &str = "data/html/mods/SellBuffs/";

/// `SellBuffsManager.sendSellMenu` — also the `.sellbuff` / `.sellbuffs` voiced
/// command. One of two pages, depending on whether the shop is already running.
pub(crate) fn send_sell_menu(world: &World, client_id: u32, player_oid: i32) {
    let selling = is_selling(world, player_oid);
    let page = if selling {
        "BuffMenu_already.html"
    } else {
        "BuffMenu.html"
    };
    let html = read_page(world, player_oid, page);
    crate::game_loop::community_board::send_cb_html(world, client_id, &html);
}

/// The `sellbuff*` bypass family (Java `SellBuff.useBypass`). `rest` is
/// everything after the command word. Returns whether the command was ours.
pub(crate) fn handle_bypass(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    command: &str,
    rest: &str,
) -> bool {
    // Java registers the handlers only when the feature is on, so an unknown
    // bypass simply does nothing.
    if !world.cfg.sell_buffs.enabled {
        return false;
    }
    let args: Vec<&str> = rest.split_whitespace().collect();
    match command {
        "sellbuffstart" => start(world, client_id, player_oid, &args),
        "sellbuffstop" => stop(world, client_id, player_oid),
        "sellbuffadd" => {
            if !is_selling(world, player_oid) {
                let index = args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
                send_buff_choice_menu(world, client_id, player_oid, index);
            }
        }
        "sellbuffedit" => {
            if !is_selling(world, player_oid) {
                send_buff_edit_menu(world, client_id, player_oid);
            }
        }
        "sellbuffaddskill" => add_skill(world, client_id, player_oid, &args),
        "sellbuffchangeprice" => change_price(world, client_id, player_oid, &args),
        "sellbuffremove" => remove_skill(world, client_id, player_oid, &args),
        "sellbuffbuymenu" => buy_menu(world, client_id, player_oid, &args),
        "sellbuffbuyskill" => buy_skill(world, client_id, player_oid, &args),
        _ => return false,
    }
    true
}

/// `SellBuffsManager.startSellBuffs`: sit, flag, wear the package-sell store
/// type with the given title, and re-show the menu. Java checks
/// `canStartSellBuffs` from the html button; the empty-list and title-length
/// gates live in the bypass itself.
fn start(world: &mut World, client_id: u32, player_oid: i32, args: &[&str]) {
    if is_selling(world, player_oid) || args.is_empty() {
        return;
    }
    if sell_list(world, player_oid).is_empty() {
        send_message(
            world,
            client_id,
            "Your list of buffs is empty, please add some buffs first!",
        );
        return;
    }
    // Java builds `"BUFF SELL: "` plus every word followed by a space, and
    // rejects the whole thing over 40 characters — the message says 29 because
    // the prefix is 11 long (the trailing space counts too).
    let mut title = String::from("BUFF SELL: ");
    for word in args {
        title.push_str(word);
        title.push(' ');
    }
    if title.encode_utf16().count() > 40 {
        send_message(
            world,
            client_id,
            "Your title cannot exceed 29 characters in length. Please try again.",
        );
        return;
    }
    if !can_start(world, client_id, player_oid) {
        return;
    }
    crate::game_loop::character::sit_stand::sit_down(world, player_oid);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.selling_buffs = true;
        p.store_type = STORE_TYPE_PACKAGE_SELL;
    }
    // `getSellList().setTitle(title)` / `setPackaged(true)`: the title a
    // player who comes into view later reads (`Player.sendInfo`).
    let mut store = world
        .objects
        .get_component::<data::model::components::commerce::PrivateStore>(&player_oid)
        .cloned()
        .unwrap_or_default();
    store.title.clone_from(&title);
    store.packaged = true;
    world.objects.add_components(&player_oid, store);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
    let packet = sp::ex_private_store_whole_msg(player_oid, &title);
    broadcast::broadcast_including_self(world, player_oid, &packet);
    send_sell_menu(world, client_id, player_oid);
}

/// `SellBuffsManager.stopSellBuffs` — clear the flag and the store type, stand
/// up, re-show the menu. The list itself survives, so a seller can reopen.
fn stop(world: &mut World, client_id: u32, player_oid: i32) {
    if !is_selling(world, player_oid) {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.selling_buffs = false;
        p.store_type = 0;
    }
    crate::game_loop::character::sit_stand::stand_up(world, player_oid);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
    send_sell_menu(world, client_id, player_oid);
}

/// `SellBuffsManager.canStartSellBuffs` — the state gate, message and all.
///
/// J, fixed: Java has this gate but **nothing calls it**, so a dead, chaotic,
/// fishing, mounted or transformed character could open a buff shop anywhere,
/// a jail included. It runs here before the shop opens, as its messages mean.
fn can_start(world: &World, client_id: u32, player_oid: i32) -> bool {
    let refuse = |text: &str| {
        send_message(world, client_id, text);
        false
    };
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    let dead = is_dead(world, player_oid);
    if dead {
        return refuse("You can't sell buffs in fake death!");
    }
    if world.olympiad.in_mode.contains(&player_oid) || world.olympiad.is_registered(player_oid) {
        return refuse("You can't sell buffs with Olympiad status!");
    }
    if p.is_registered_on_event() {
        return refuse("You can't sell buffs while registered in an event!");
    }
    if p.cursed_weapon_equipped_id != 0 || p.reputation < 0 {
        return refuse("You can't sell buffs in Chaotic state!");
    }
    if duel::is_in_duel(world, player_oid) {
        return refuse("You can't sell buffs in Duel state!");
    }
    if world
        .objects
        .get_component::<data::model::components::player::FishingSession>(&player_oid)
        .is_some_and(|f| f.is_fishing)
    {
        return refuse("You can't sell buffs while fishing.");
    }
    if p.is_mounted() {
        return refuse("You can't sell buffs in Mount state!");
    }
    if p.transform_id != 0 {
        return refuse("You can't sell buffs in Transform state!");
    }
    // `isInsideZone(NO_STORE) || !isInsideZone(PEACE) || isJailed()` — all
    // three answer with the same line.
    let no_store = crate::game_loop::commerce::private_store::in_no_store_zone(world, player_oid);
    let in_peace = crate::game_loop::space::zones::has_zone_flag(
        world,
        player_oid,
        data::zone_data::ZoneKind::Peace,
    );
    let jailed = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.jailed);
    if no_store || !in_peace || jailed {
        return refuse("You can't sell buffs here!");
    }
    true
}

// ---------------------------------------------------------------------------
// The seller's own menus
// ---------------------------------------------------------------------------

/// `sendBuffChoiceMenu` — the paged list of *addable* skills: known, on the
/// `SellBuffData.xml` whitelist, and not already listed.
fn send_buff_choice_menu(world: &World, client_id: u32, player_oid: i32, index: usize) {
    let html = read_page(world, player_oid, "BuffChoice.html")
        .replace("%list%", &build_skill_menu(world, player_oid, index));
    crate::game_loop::community_board::send_cb_html(world, client_id, &html);
}

/// `sendBuffEditMenu` — the listed buffs, each with a re-price box and a
/// remove button. Java reuses `BuffChoice.html` for this page too.
fn send_buff_edit_menu(world: &World, client_id: u32, player_oid: i32) {
    let html = read_page(world, player_oid, "BuffChoice.html")
        .replace("%list%", &build_edit_menu(world, player_oid));
    crate::game_loop::community_board::send_cb_html(world, client_id, &html);
}

/// A header cell of the menus' tables: a dead button as a column title.
fn header_cell(value: &str, width: i32) -> String {
    format!(
        "<td> <button action=\"\" value=\"{value}\" width={width} height=23 back=\"L2UI_CT1.OlympiadWnd_DF_Watch_Down\" fore=\"L2UI_CT1.OlympiadWnd_DF_Watch\"> </td>"
    )
}

/// The table every menu opens with, and its header row.
fn table_head(columns: &[(&str, i32)]) -> String {
    let mut sb = String::from(
        "<table border=0 cellpadding=0 cellspacing=0 background=\"L2UI_CH3.refinewnd_back_Pattern\"><tr><td><br><br><br></td></tr><tr><td fixwidth=\"10\"></td>",
    );
    for (value, width) in columns {
        sb.push_str(&header_cell(value, *width));
    }
    sb.push_str("<td fixwidth=\"20\"></td></tr>");
    sb
}

/// A skill row's icon, name (with `+N` past level 100) and level cells.
fn skill_cells(world: &World, skill: &data::model::skill::Skill) -> String {
    let (name_tail, level) = if skill.level > 100 {
        (
            format!("<font color=\"LEVEL\"> + {}</font></td>", skill.level % 100),
            world.data.skill_data.max_level(skill.id),
        )
    } else {
        ("</td>".to_string(), skill.level)
    };
    format!(
        "<td align=center><img src=\"{}\" width=\"32\" height=\"32\"></td><td align=left>{}{name_tail}<td align=center>{level}</td>",
        skill.icon, skill.name
    )
}

/// The previous/next buttons Java puts under a paged menu.
fn pager(bypass: &str, previous: Option<usize>, next: Option<usize>) -> String {
    let mut sb = String::from("<table width=\"250\" border=\"0\"><tr>");
    if let Some(i) = previous {
        let _ = write!(
            sb,
            "<td align=left><button value=\"Previous Page\" action=\"bypass -h {bypass} {i}\" width=\"100\" height=\"30\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>"
        );
    }
    if let Some(i) = next {
        let _ = write!(
            sb,
            "<td align=right><button value=\"Next Page\" action=\"bypass -h {bypass} {i}\" width=\"100\" height=\"30\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>"
        );
    }
    sb.push_str("</tr></table>");
    sb
}

/// Java's paging: a previous page from index 10 on, a next one while more
/// than `index + 10` entries remain.
fn page_links(index: usize, count: usize) -> (Option<usize>, Option<usize>) {
    // The index comes from the client as it is.
    let after = index.saturating_add(PAGE_SIZE);
    let next = (count > PAGE_SIZE && count > after).then_some(after);
    let previous = (index >= PAGE_SIZE).then(|| index - PAGE_SIZE);
    (previous, next)
}

/// `SellBuffsManager.buildSkillMenu`.
fn build_skill_menu(world: &World, player_oid: i32, index: usize) -> String {
    let candidates = addable_skills(world, player_oid);
    let (previous, next) = page_links(index, candidates.len());
    let mut sb = table_head(&[
        ("Icon", 100),
        ("Name", 175),
        ("Level", 150),
        ("Price", 150),
        ("Action", 125),
    ]);
    let page: Vec<_> = candidates
        .iter()
        .skip(index)
        .take(PAGE_SIZE)
        .filter_map(|&(id, level)| skill_by_id(world, id, level))
        .collect();
    if page.is_empty() {
        sb.push_str("</table><br><br><br>At this moment you cannot add any buffs!");
    } else {
        for skill in &page {
            let id = skill.id;
            let _ = write!(
                sb,
                "<tr><td fixwidth=\"20\"></td>{}<td align=center><edit var=\"price_{id}\" width=120 type=\"number\"></td><td align=center fixwidth=\"50\"><button value=\"Add Buff\" action=\"bypass -h sellbuffaddskill {id} $price_{id}\" width=\"85\" height=\"26\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr><tr><td><br><br></td></tr>",
                skill_cells(world, skill)
            );
        }
        sb.push_str("</table>");
    }
    sb.push_str(&pager("sellbuffadd", previous, next));
    sb
}

/// `SellBuffsManager.buildEditMenu`.
fn build_edit_menu(world: &World, player_oid: i32) -> String {
    let list = sell_list(world, player_oid);
    let mut sb = table_head(&[
        ("Icon", 75),
        ("Name", 150),
        ("Level", 75),
        ("Old Price", 100),
        ("New Price", 125),
        ("Action", 125),
        ("Remove", 85),
    ]);
    if list.is_empty() {
        sb.push_str("</table><br><br><br>You don't have added any buffs yet!");
        return sb;
    }
    for &(skill_id, price) in &list {
        let Some(skill) = known_level(world, player_oid, skill_id)
            .and_then(|level| skill_by_id(world, skill_id, level))
        else {
            continue;
        };
        let _ = write!(
            sb,
            "<tr><td fixwidth=\"20\"></td>{}<td align=center> {} </td><td align=center><edit var=\"price_{skill_id}\" width=120 type=\"number\"></td><td align=center><button value=\"Edit\" action=\"bypass -h sellbuffchangeprice {skill_id} $price_{skill_id}\" width=\"85\" height=\"26\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td align=center><button value=\" X \" action=\"bypass -h sellbuffremove {skill_id}\" width=\"26\" height=\"26\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr><tr><td><br><br></td></tr>",
            skill_cells(world, &skill),
            format_amount(price)
        );
    }
    sb.push_str("</table>");
    sb
}

/// The `<skillId> <price>` of a seller still setting up, as (skill id, its known
/// level, price). `None` for a skill they do not know
/// (`getKnownSkill(skillId) == null`) or a price out of bounds, which is said.
fn priced_skill(
    world: &World,
    client_id: u32,
    player_oid: i32,
    args: &[&str],
) -> Option<(i32, i32, i64)> {
    if is_selling(world, player_oid) {
        return None;
    }
    let skill_id = nth_arg::<i32>(args, 0)?;
    let price = nth_arg::<i64>(args, 1)?;
    let level = known_level(world, player_oid, skill_id)?;
    price_allowed(world, client_id, price).then_some((skill_id, level, price))
}

/// `sellbuffaddskill <skillId> <price>` — the price bounds and the list cap are
/// all checked here, each with Java's own message.
fn add_skill(world: &mut World, client_id: u32, player_oid: i32, args: &[&str]) {
    let Some((skill_id, level, price)) = priced_skill(world, client_id, player_oid, args) else {
        return;
    };
    let max_buffs = world.cfg.sell_buffs.max_buffs;
    if sell_list(world, player_oid).len() >= max_buffs {
        send_message(
            world,
            client_id,
            &format!("You already reached max count of buffs! Max buffs is: {max_buffs}"),
        );
        return;
    }
    if sell_list(world, player_oid)
        .iter()
        .any(|(id, _)| *id == skill_id)
    {
        return; // already listed
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.sell_buff_list.push((skill_id, price));
    }
    let name = skill_name(world, skill_id, level);
    send_message(world, client_id, &format!("{name} has been added!"));
    send_buff_choice_menu(world, client_id, player_oid, 0);
}

/// `sellbuffchangeprice <skillId> <price>`.
///
/// Round 9 (J): Java checks no bounds here, only `sellbuffaddskill` does, so a
/// seller could re-price at 0 or below, and a buyer of a negative price lost
/// the whole stack of the payment item (`Quest.takeItems` reads a negative
/// count as "all"). Its overflow branch answers "Too big price! Maximum price
/// is …", so the bounds are meant: the add's checks apply.
fn change_price(world: &mut World, client_id: u32, player_oid: i32, args: &[&str]) {
    let Some((skill_id, level, price)) = priced_skill(world, client_id, player_oid, args) else {
        return;
    };
    let found = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .and_then(|p| {
            p.sell_buff_list
                .iter_mut()
                .find(|(id, _)| *id == skill_id)
                .map(|entry| {
                    entry.1 = price;
                })
        })
        .is_some();
    if found {
        let name = skill_name(world, skill_id, level);
        send_message(
            world,
            client_id,
            &format!("Price of {name} has been changed to {price}!"),
        );
        send_buff_edit_menu(world, client_id, player_oid);
    }
}

/// The price bounds of `sellbuffaddskill`, each refusal with Java's line.
fn price_allowed(world: &World, client_id: u32, price: i64) -> bool {
    let cfg = &world.cfg.sell_buffs;
    let refusal = if price < cfg.min_price {
        format!("Too small price! Minimum price is {}", cfg.min_price)
    } else if price > cfg.max_price {
        format!("Too big price! Maximum price is {}", cfg.max_price)
    } else {
        return true;
    };
    send_message(world, client_id, &refusal);
    false
}

/// `sellbuffremove <skillId>`.
fn remove_skill(world: &mut World, client_id: u32, player_oid: i32, args: &[&str]) {
    if is_selling(world, player_oid) {
        return;
    }
    let Some(skill_id) = nth_arg::<i32>(args, 0) else {
        return;
    };
    let Some(level) = known_level(world, player_oid, skill_id) else {
        return;
    };
    let removed = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .is_some_and(|p| {
            let before = p.sell_buff_list.len();
            p.sell_buff_list.retain(|(id, _)| *id != skill_id);
            before != p.sell_buff_list.len()
        });
    if removed {
        let name = skill_name(world, skill_id, level);
        send_message(world, client_id, &format!("Skill {name} has been removed!"));
        send_buff_edit_menu(world, client_id, player_oid);
    }
}

// ---------------------------------------------------------------------------
// The buyer's side
// ---------------------------------------------------------------------------

/// `sellbuffbuymenu <sellerObjId> [index]` — the shop's page, refused unless
/// the seller is really selling and the buyer is in interaction range.
pub(crate) fn buy_menu(world: &mut World, client_id: u32, player_oid: i32, args: &[&str]) {
    let Some(seller) = nth_arg::<i32>(args, 0) else {
        return;
    };
    let index = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0);
    send_buff_menu(world, client_id, player_oid, seller, index);
}

/// `SellBuffsManager.sendBuffMenu`. The range check is the bypass's
/// (`isInsideRadius3D(seller, INTERACTION_DISTANCE)`), kept here because every
/// caller makes it.
pub(crate) fn send_buff_menu(
    world: &World,
    client_id: u32,
    buyer_oid: i32,
    seller_oid: i32,
    index: usize,
) {
    if !is_selling(world, seller_oid)
        || !crate::game_loop::space::distance::within_3d(
            world,
            buyer_oid,
            seller_oid,
            INTERACTION_DISTANCE,
        )
    {
        return;
    }
    if sell_list(world, seller_oid).is_empty() {
        return;
    }
    let html = read_page(world, buyer_oid, "BuffBuyMenu.html")
        .replace("%list%", &build_buff_menu(world, seller_oid, index));
    crate::game_loop::community_board::send_cb_html(world, client_id, &html);
}

/// `SellBuffsManager.buildBuffMenu`: the seller's MP gauge over ten rows,
/// padded with empty ones, then the page buttons.
fn build_buff_menu(world: &World, seller_oid: i32, index: usize) -> String {
    let list = sell_list(world, seller_oid);
    let (previous, next) = page_links(index, list.len());
    let page: Vec<(i32, i64)> = list.iter().skip(index).take(PAGE_SIZE).copied().collect();
    let mut empty_fields = PAGE_SIZE - page.len();
    let (cur_mp, max_mp) = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&seller_oid)
        .map_or((0, 0), |v| (v.cur_mp.to_i64(), i64::from(v.max_mp)));
    let payment = world
        .data
        .item_data
        .get(world.cfg.sell_buffs.payment_id)
        .map_or_default(|t| t.name.clone());
    let mut sb = String::from("<br>");
    sb.push_str(&crate::game_loop::npc::view::gauge(
        250,
        cur_mp,
        max_mp,
        crate::game_loop::npc::view::GaugeKind::Mp,
    ));
    sb.push_str("<br>");
    sb.push_str(&table_head(&[
        ("Icon", 75),
        ("Name", 175),
        ("Level", 85),
        ("MP Cost", 100),
        ("Price", 200),
        ("Action", 100),
    ]));
    for (skill_id, price) in page {
        let Some(skill) = known_level(world, seller_oid, skill_id)
            .and_then(|level| skill_by_id(world, skill_id, level))
        else {
            empty_fields += 1;
            continue;
        };
        let _ = write!(
            sb,
            "<tr><td fixwidth=\"20\"></td>{}<td align=center> <font color=\"1E90FF\">{}</font></td><td align=center> {} <font color=\"LEVEL\"> {payment}</font> </td><td align=center fixwidth=\"50\"><button value=\"Buy Buff\" action=\"bypass -h sellbuffbuyskill {seller_oid} {skill_id} {index}\" width=\"85\" height=\"26\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr><tr><td><br><br></td></tr>",
            skill_cells(world, &skill),
            skill.mp_consume * world.cfg.sell_buffs.mp_multiplier,
            format_amount(price)
        );
    }
    for _ in 0..empty_fields {
        sb.push_str("<tr><td fixwidth=\"20\" height=\"32\"></td><td align=center></td><td align=left></td><td align=center></td><td align=center></font></td><td align=center></td><td align=center fixwidth=\"50\"></td></tr><tr><td><br><br></td></tr>");
    }
    sb.push_str("</table>");
    sb.push_str(&pager(
        &format!("sellbuffbuymenu {seller_oid}"),
        previous,
        next,
    ));
    sb
}

/// `sellbuffbuyskill <sellerObjId> <skillId> [index]` — the transaction:
/// buyer pays, **seller** pays the MP, and the skill lands on the buyer.
fn buy_skill(world: &mut World, client_id: u32, buyer_oid: i32, args: &[&str]) {
    let (Some(seller_oid), Some(skill_id)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1))
    else {
        return;
    };
    let index = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0);
    let Some(level) = known_level(world, seller_oid, skill_id) else {
        return;
    };
    if !is_selling(world, seller_oid)
        || !crate::game_loop::space::distance::within_3d(
            world,
            buyer_oid,
            seller_oid,
            INTERACTION_DISTANCE,
        )
    {
        return;
    }
    let Some(skill) = skill_by_id(world, skill_id, level) else {
        return;
    };
    // Java checks the seller's MP before it looks for the listing.
    let mp_cost = f64::from(skill.mp_consume * world.cfg.sell_buffs.mp_multiplier);
    let seller_mp = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&seller_oid)
        .map_or(0.0, |v| v.cur_mp);
    if seller_mp < mp_cost {
        let seller_name = player_name_or_empty(world, seller_oid);
        send_message(
            world,
            client_id,
            &format!("{seller_name} has no enough mana for {}!", skill.name),
        );
        send_buff_menu(world, client_id, buyer_oid, seller_oid, index);
        return;
    }
    let Some(price) = sell_list(world, seller_oid)
        .iter()
        .find(|(id, _)| *id == skill_id)
        .map(|(_, price)| *price)
    else {
        // Java still re-shows the menu when the holder is missing.
        send_buff_menu(world, client_id, buyer_oid, seller_oid, index);
        return;
    };
    let payment_id = world.cfg.sell_buffs.payment_id;
    let paid = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&buyer_oid)
        .map_or(0, |inv| inv.count_of(payment_id));
    if paid < price {
        let item_name = world
            .data
            .item_data
            .get(payment_id)
            .map_or_default(|t| t.name.clone());
        let text = if item_name.is_empty() {
            "Not enough items!".to_string()
        } else {
            format!("Not enough {item_name}!")
        };
        send_message(world, client_id, &text);
        send_buff_menu(world, client_id, buyer_oid, seller_oid, index);
        return;
    }
    inventory::take_items(world, client_id, buyer_oid, payment_id, price);
    world.unsaved_moves.link(buyer_oid, seller_oid);
    inventory::add_inventory_item(world, seller_oid, payment_id, price);
    crate::game_loop::helpers::spend_mp(world, seller_oid, mp_cost);
    // `skill.activateSkill(seller, player)` — the *seller* casts it on the
    // buyer, so the buff is attributed to the seller like any other cast.
    crate::game_loop::skills::effects::apply_skill_effects(world, seller_oid, buyer_oid, &skill);
    send_buff_menu(world, client_id, buyer_oid, seller_oid, index);
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub(crate) fn is_selling(world: &World, player_oid: i32) -> bool {
    world.comp_is::<Player>(player_oid, |p| p.selling_buffs)
}

fn sell_list(world: &World, player_oid: i32) -> Vec<(i32, i64)> {
    world.comp_or(player_oid, Vec::new(), |p: &Player| {
        p.sell_buff_list.clone()
    })
}

/// The skills this player could still add: known, whitelisted, not listed yet.
fn addable_skills(world: &World, player_oid: i32) -> Vec<(i32, i32)> {
    let listed = sell_list(world, player_oid);
    let Some(book) = world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&player_oid)
    else {
        return Vec::new();
    };
    let mut out: Vec<(i32, i32)> = book
        .0
        .iter()
        .filter(|(id, _)| world.data.sell_buff_data.allows(**id))
        .filter(|(id, _)| !listed.iter().any(|(listed_id, _)| listed_id == *id))
        .map(|(id, level)| (*id, *level))
        .collect();
    // A `FxHashMap` iteration order would shuffle the page between views.
    out.sort_unstable();
    out
}

fn skill_name(world: &World, skill_id: i32, level: i32) -> String {
    world
        .data
        .skill_data
        .get(skill_id, level)
        .map_or_else(|| format!("Skill {skill_id}"), |s| s.name.clone())
}

fn read_page(world: &World, viewer_oid: i32, file: &str) -> String {
    crate::game_loop::helpers::read_htm_for(
        world,
        viewer_oid,
        format!("{}{HTML_FOLDER}{file}", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>%list%</body></html>".to_string())
}

/// Java `Player.onActionRequest`'s sell-buff branch: clicking a seller opens
/// their buff shop instead of the ordinary private store.
pub(crate) fn on_action(world: &World, client_id: u32, buyer_oid: i32, seller_oid: i32) -> bool {
    if !world.cfg.sell_buffs.enabled || !is_selling(world, seller_oid) {
        return false;
    }
    send_buff_menu(world, client_id, buyer_oid, seller_oid, 0);
    true
}

/// The seller must lose the shop when they stop being able to hold one — Java
/// clears `_isSellingBuffs` from `stopSellBuffs` only, but the flag is also
/// read by `canOpenPrivateStore`, so a stale one would lock a player out of
/// ordinary stores. Called from the logout/teleport teardown.
pub(crate) fn clear(world: &mut World, player_oid: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.selling_buffs = false;
        p.sell_buff_list.clear();
    }
}
