//! Community board (G30) — synthetic-world tests over the real dist htmls and
//! config. The board button (`_bbshome`), the offline gate, and the heal /
//! teleport actions are driven end-to-end through `handle_parse_command`.

use super::*;
use crate::game_loop::character::inventory;

use crate::game_loop::community_board::handle_parse_command;
use data::config::community_board::CommunityBoardConfig;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;

const DIST: &str = data::DIST_GAME;

/// Point the world at the real dist htmls and load the real community-board
/// config (custom board, buff/teleport whitelists).
fn enable_board(world: &mut World) {
    let general = commons::config::PropertiesParser::load(format!("{DIST}config/General.ini"));
    let cb =
        commons::config::PropertiesParser::load(format!("{DIST}config/Custom/CommunityBoard.ini"));
    world.cfg.community_board = CommunityBoardConfig::from_parsers(&general, &cb);
    world.data.root = DIST.to_string();
}

/// Decode a `ShowBoard` packet's content (skip opcode + show/hide byte + the 8
/// fixed nav strings).
fn cb_content(pkt: &[u8]) -> String {
    assert_eq!(
        pkt[0],
        server_packets::opcodes::SHOW_BOARD,
        "a ShowBoard packet"
    );
    let mut r = commons::network::PacketReader::new(&pkt[2..]);
    for _ in 0..8 {
        r.read_string().unwrap();
    }
    r.read_string().unwrap()
}

#[test]
fn board_button_opens_custom_home_with_navigation() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7001, 0, 0, 0);
    drain(&mut rx);

    // The board button opens at `BBSDefault` (`_bbshome`).
    handle_parse_command(&mut world, 1, "_bbshome");
    let pkts = drain(&mut rx);

    let board: Vec<_> = pkts
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
        .collect();
    assert_eq!(
        board.len(),
        3,
        "sendCBHtml sends three ShowBoard chunks (101/102/103)"
    );

    let content = cb_content(board[0]);
    assert!(
        content.contains("Community Board"),
        "home page body rendered"
    );
    assert!(
        !content.contains("%navigation%"),
        "navigation panel was injected"
    );
    // The navigation markup links back through `_bbs*` bypasses.
    assert!(
        content.contains("_bbs"),
        "nav buttons wired to community-board bypasses"
    );
}

#[test]
fn board_offline_when_disabled_sends_system_message() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    world.cfg.community_board.enabled = false;
    let mut rx = ingame_player(&mut world, 1, 7002, 0, 0, 0);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbshome");
    let pkts = drain(&mut rx);

    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SHOW_BOARD),
        "no board window when the community server is offline"
    );
    assert_eq!(
        count_system_messages(&pkts),
        1,
        "the offline SystemMessage is sent"
    );
}

#[test]
fn heal_action_restores_hp_mp_cp() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7003, 0, 0, 0);

    // Wound the player.
    {
        let v = world.objects.get_component_mut::<Vitals>(&7003).unwrap();
        v.cur_hp = 1.0;
        v.cur_mp = 1.0;
    }
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsheal;");
    let v = pvit(&world, 7003);
    assert_eq!(v.cur_hp, v.max_hp as f64, "HP restored to max");
    assert_eq!(v.cur_mp, v.max_mp as f64, "MP restored to max");
}

#[test]
fn heal_blocked_without_currency() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    world.cfg.community_board.heal_price = 1000; // charge adena the player lacks
    let mut rx = ingame_player(&mut world, 1, 7006, 0, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&7006).unwrap();
        v.cur_hp = 1.0;
    }
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7006).cur_hp,
        1.0,
        "no heal when the player can't pay"
    );
}

#[test]
fn teleport_action_moves_player_and_hides_board() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7004, 0, 0, 0);
    drain(&mut rx);

    let board = &mut world.cfg.community_board;
    board.enable_teleports = true;
    board.teleport_price = 0;
    board
        .available_teleports
        .insert("Test Town".into(), (-12_000, 34_000, -3_000));
    handle_parse_command(&mut world, 1, "_bbsteleport;Test Town");

    let pos = *world.objects.get_component::<Position>(&7004).unwrap();
    assert_eq!(
        (pos.x, pos.y),
        (-12_000, 34_000),
        "player teleported to the destination x/y"
    );

    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SHOW_BOARD && p[1] == 0),
        "the board is hidden (ShowBoard show=0) around the teleport"
    );

    // Java `disableAllSkills()` + `ThreadPool.schedule(enableAllSkills, 3000)`.
    assert!(
        world
            .objects
            .has_component::<model::components::combat::SkillsDisabled>(&7004),
        "skills are locked around the teleport"
    );
    advance_ticks(&mut world, 31);
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::SkillsDisabled>(&7004),
        "the 3 s window re-enables them"
    );
}

fn give_test_item(world: &mut World, player: i32, item_id: i32, count: i64) {
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<Inventory>(&player)
        .unwrap()
        .add_item(&data.item_data, 8_200_000 + item_id, item_id, count);
}

/// `_bbsdelevel` (config-off on this dist; flipped on here): funds first,
/// then the level-1 floor, then the charge and the one-level drop with a full
/// top-up.
#[test]
fn delevel_action_drops_one_level_for_a_fee() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    world.cfg.community_board.enable_delevel = true;
    world.cfg.community_board.delevel_price = 100;
    let mut rx = ingame_player(&mut world, 1, 7010, 0, 0, 0);
    set_level(&mut world, 7010, 10);
    drain(&mut rx);

    // Broke: refused before any level math.
    handle_parse_command(&mut world, 1, "_bbsdelevel");
    assert_eq!(
        world.objects.get_component::<Player>(&7010).unwrap().level,
        10,
        "no funds, no delevel"
    );

    give_test_item(&mut world, 7010, 57, 100);
    handle_parse_command(&mut world, 1, "_bbsdelevel");
    let p = world.objects.get_component::<Player>(&7010).unwrap();
    assert_eq!(p.level, 9, "one level down");
    assert_eq!(
        p.exp,
        world.data.experience.exp_for_level(9),
        "exp pinned to the new level's threshold"
    );
    assert_eq!(item_count(&world, 7010, 57), 0, "the fee was taken");

    // At the floor: refused even with funds.
    set_level(&mut world, 7010, 1);
    give_test_item(&mut world, 7010, 57, 100);
    handle_parse_command(&mut world, 1, "_bbsdelevel");
    assert_eq!(
        world.objects.get_component::<Player>(&7010).unwrap().level,
        1,
        "level 1 is the floor"
    );
    assert_eq!(item_count(&world, 7010, 57), 100, "no charge at the floor");
}

#[test]
fn teleport_to_unlisted_destination_is_refused() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7005, 100, 200, 0);
    drain(&mut rx);

    // Coordinates not present in any gatekeeper html — anti-exploit reject.
    handle_parse_command(&mut world, 1, "_bbsteleport;999999 999999 999999");
    let pos = *world.objects.get_component::<Position>(&7005).unwrap();
    assert_eq!(
        (pos.x, pos.y),
        (100, 200),
        "player did not move for an unlisted destination"
    );
}

#[test]
fn premium_buy_grants_status_and_serves_thankyou() {
    let (mut world, _tx, _rx, _l) = test_world();
    enable_board(&mut world);
    // `EnablePremiumSystem` is False in Java's `Config` defaults (and so in
    // `PremiumConfig::default`); this dist's PremiumSystem.ini turns it on.
    world.cfg.premium.enabled = true;
    // Salvation ships `CommunityPremiumSystem = False` (Java's default too).
    world.cfg.community_board.community_premium_system = true;
    world.cfg.community_board.premium_price_per_day = 0; // free — isolate the grant path
    let mut rx = ingame_player(&mut world, 1, 7101, 0, 0, 0);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbspremium;7");

    // The account behind the test session is "bob" (lowercased in the store).
    assert!(
        world.premium.get("bob").copied().unwrap_or(0) > 0,
        "premium granted for the account"
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SHOW_BOARD),
        "the thank-you page is served"
    );
    assert!(
        count_system_messages(&pkts) >= 1,
        "the status message is sent"
    );
}

/// One adena short of the days asked for buys nothing and costs nothing; the
/// exact price buys the days.
#[test]
fn premium_buy_refused_without_currency() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    enable_board(&mut world);
    world.cfg.premium.enabled = true;
    world.cfg.community_board.community_premium_system = true;
    world.cfg.community_board.premium_price_per_day = 1000;
    let mut rx = ingame_player(&mut world, 1, 7102, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 7102, ADENA_ID, 2_999);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbspremium;3");
    assert_eq!(texts(&drain(&mut rx)), ["Not enough currency!"]);
    assert!(
        world.premium.is_empty(),
        "no premium granted when the player can't pay"
    );
    assert_eq!(item_count(&world, 7102, ADENA_ID), 2_999, "nothing taken");

    inventory::add_inventory_item(&mut world, 7102, ADENA_ID, 1);
    let before = commons::util::now_millis();
    handle_parse_command(&mut world, 1, "_bbspremium;3");
    let after = commons::util::now_millis();
    let three_days = 3 * 86_400_000;
    assert!(
        (before + three_days..=after + three_days).contains(&world.premium["bob"]),
        "three days of premium"
    );
    assert_eq!(item_count(&world, 7102, ADENA_ID), 0, "3 x 1000 taken");
}

/// 1 to 30 days are for sale. Java folds the range into the price check, so
/// a refusal reads "Not enough currency!" even when the days are free.
#[test]
fn premium_buy_rejects_out_of_range_days() {
    for (days, sold) in [(-1, false), (0, false), (1, true), (30, true), (31, false)] {
        let (mut world, ..) = test_world();
        enable_board(&mut world);
        world.cfg.premium.enabled = true;
        world.cfg.community_board.community_premium_system = true;
        world.cfg.community_board.premium_price_per_day = 0;
        let mut rx = ingame_player(&mut world, 1, 7103, 0, 0, 0);
        drain(&mut rx);

        handle_parse_command(&mut world, 1, &format!("_bbspremium;{days}"));
        assert_eq!(world.premium.contains_key("bob"), sold, "{days} days");
        assert_eq!(
            texts(&drain(&mut rx)).contains(&"Not enough currency!".to_string()),
            !sold,
            "{days} days"
        );
    }
}

#[test]
fn homepage_link_serves_homepage() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7200, 0, 0, 0);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbslink");
    let pkts = drain(&mut rx);
    assert_eq!(
        pkts.iter()
            .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
            .count(),
        3,
        "the homepage is sent as three chunks"
    );
    assert!(
        filter_show_board_html_from_bytes(pkts).contains("bbs_Webfolder"),
        "homepage.html body rendered"
    );
}

#[test]
fn getfav_on_empty_renders_the_list_page() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7201, 0, 0, 0);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsgetfav");
    let html = filter_show_board_html(&mut rx);
    assert!(html.contains("Bookmark list"), "favorite.html rendered");
    assert!(
        !html.contains("%fav_list%"),
        "the (empty) list placeholder was substituted"
    );
}

#[test]
fn add_favorite_from_home_persists_and_renders() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7202, 0, 0, 0);
    // Opening the board home queues the "Home" bypass (Java `addBypass`).
    handle_parse_command(&mut world, 1, "_bbshome");
    drain(&mut rx);
    let _ = drain_db(&mut db_rx);

    // The client toolbar's "add to favorites" button.
    handle_parse_command(&mut world, 1, "bbs_add_fav");

    let favs = world.bbs_favorites.get(&7202).expect("favorite registered");
    assert_eq!(favs.len(), 1);
    assert_eq!(favs[0].title, "Home", "favorite bookmarks the board home");
    assert_eq!(favs[0].bypass, "_bbshome");
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            db::DbCommand::StoreFavorite { player_id, title, .. } if *player_id == 7202 && title == "Home"
        )),
        "the favorite is written through to bbs_favorites"
    );
    // The callback re-renders the favorites list with the new row.
    let html = filter_show_board_html(&mut rx);
    assert!(html.contains("Home"), "the new favorite row is rendered");
    assert!(
        html.contains("_bbsdelfav_"),
        "the delete button carries the fav id"
    );
}

#[test]
fn add_favorite_without_queued_bypass_is_noop() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7203, 0, 0, 0);
    drain(&mut rx);

    // No `_bbshome` first → nothing queued, nothing added (Java logs & returns).
    handle_parse_command(&mut world, 1, "bbs_add_fav");
    assert!(
        world.bbs_favorites.get(&7203).is_none_or(|f| f.is_empty()),
        "no favorite added"
    );
}

#[test]
fn delete_favorite_removes_and_writes_through() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7204, 0, 0, 0);
    handle_parse_command(&mut world, 1, "_bbshome");
    handle_parse_command(&mut world, 1, "bbs_add_fav");
    let fav_id = world.bbs_favorites.get(&7204).unwrap()[0].fav_id;
    let _ = drain_db(&mut db_rx);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, &format!("_bbsdelfav_{fav_id}"));
    assert!(
        world.bbs_favorites.get(&7204).unwrap().is_empty(),
        "favorite removed"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::DeleteFavorite { player_id, fav_id: id } if *player_id == 7204 && *id == fav_id)),
        "the delete is written through"
    );
}

// --- Merchant (multisell) ---------------------------------------------------

use crate::game_loop::commerce::multisell;
use crate::game_loop::commerce::multisell::handle_multi_sell_choose;
use crate::game_loop::community_board;
use data::item_data::ADENA_ID;
use data::model::components::commerce::ActiveMultisell;
use data::model::inventory::Inventory;
use data::multisell_data::{Ingredient, MultisellEntry, MultisellList, Product};

/// The board's exchange list: entry 1 is an [`ORE`] for one adena, entry 2 two
/// [`TRINKET`]s for [`TRINKET_COST`].
const BOARD_LIST: i32 = 900_100;
const TRINKET: i32 = 9_100;
const TRINKET_COST: i64 = 1_500;

/// Register an exchange list `npc` may open (-1: the community board). An
/// entry is what it takes and what it gives, as `(item id, count)`.
fn insert_multisell(
    world: &mut World,
    list_id: i32,
    npc: i32,
    entries: &[(&[(i32, i64)], (i32, i64))],
) {
    let entries = entries
        .iter()
        .map(|&(takes, (id, count))| MultisellEntry {
            ingredients: takes
                .iter()
                .map(|&(id, count)| Ingredient {
                    id,
                    count,
                    enchant_level: 0,
                    maintain: false,
                })
                .collect(),
            products: vec![Product {
                id,
                count,
                chance: None,
                enchant_level: 0,
            }],
            stackable: true,
        })
        .collect();
    world.data.multisells.insert_for_test(MultisellList {
        list_id,
        is_chance_multisell: false,
        apply_taxes: false,
        maintain_enchantment: false,
        ingredient_multiplier: 1.0,
        product_multiplier: 1.0,
        entries,
        npcs_allowed: Some([npc].into_iter().collect()),
    });
}

/// Player `player` with `adena` before a board that has [`BOARD_LIST`].
fn exchange_world(player: i32, adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    world.cfg.community_board.enable_multisells = true;
    insert_adena_template(&mut world);
    add_quest_items(
        &mut world,
        &[(ORE, "Ore", false), (TRINKET, "Trinket", false)],
    );
    insert_multisell(
        &mut world,
        BOARD_LIST,
        -1,
        &[
            (&[(ADENA_ID, 1)], (ORE, 1)),
            (&[(ADENA_ID, TRINKET_COST)], (TRINKET, 2)),
        ],
    );
    world.id_pool = 0x7000_0000..0x7000_1000;
    let mut rx = ingame_player(&mut world, 1, player, 0, 0, 0);
    if adena > 0 {
        inventory::add_inventory_item(&mut world, player, ADENA_ID, adena);
    }
    drain(&mut rx);
    (world, rx)
}

fn open_board_list(world: &mut World) {
    handle_parse_command(world, 1, &format!("_bbsmultisell;{BOARD_LIST},_bbstop"));
}

#[test]
fn merchant_multisell_opens_the_exchange_window() {
    let (mut world, mut rx) = exchange_world(7205, 0);

    open_board_list(&mut world);
    let pkts = drain(&mut rx);

    // `_bbstop` names no page file, so the board is not re-rendered...
    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SHOW_BOARD),
        "no board re-render (the page file is absent, like Java's null returnHtml)"
    );
    // ...but the multisell window opens, and the open list is recorded.
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::MULTI_SELL_LIST),
        "the MultiSellList window is sent"
    );
    assert_eq!(
        world
            .objects
            .get_component::<ActiveMultisell>(&7205)
            .map(|a| a.list_id),
        Some(BOARD_LIST),
        "the open list is tracked on the player"
    );
}

/// The entry id counts from 1, and the amount multiplies both the price and
/// the product.
#[test]
fn multisell_choose_exchanges_adena_for_the_product() {
    let (mut world, mut rx) = exchange_world(7206, 3 * TRINKET_COST + 7);
    open_board_list(&mut world);
    drain(&mut rx);

    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(BOARD_LIST, 2, 3));

    let inv = world.objects.get_component::<Inventory>(&7206).unwrap();
    assert_eq!(inv.count_of(ADENA_ID), 7, "three times the price was spent");
    assert_eq!(inv.count_of(TRINKET), 6, "three times two trinkets");
    assert_eq!(inv.count_of(ORE), 0, "entry 1's product");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_MULTISELL_RESULT)),
        "an ExMultiSellResult ack is sent"
    );
}

#[test]
fn multisell_choose_refused_without_enough_adena() {
    let short = 3 * TRINKET_COST - 1;
    let (mut world, mut rx) = exchange_world(7207, short);
    open_board_list(&mut world);
    drain(&mut rx);

    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(BOARD_LIST, 2, 3));

    let inv = world.objects.get_component::<Inventory>(&7207).unwrap();
    assert_eq!(
        inv.count_of(ADENA_ID),
        short,
        "adena untouched on a shortfall"
    );
    assert_eq!(inv.count_of(TRINKET), 0, "nothing granted");
}

/// A choose needs the list it names to be the open one: none open, or another
/// one, and nothing is exchanged.
#[test]
fn multisell_choose_ignored_for_a_stale_list() {
    const OTHER_LIST: i32 = BOARD_LIST + 1;
    let (mut world, _rx) = exchange_world(7208, 10 * TRINKET_COST);
    insert_multisell(
        &mut world,
        OTHER_LIST,
        -1,
        &[(&[(ADENA_ID, 1)], (TRINKET, 1))],
    );
    let adena = |world: &World| {
        world
            .objects
            .get_component::<Inventory>(&7208)
            .unwrap()
            .count_of(ADENA_ID)
    };

    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(BOARD_LIST, 2, 1));
    assert_eq!(adena(&world), 10 * TRINKET_COST, "no list open");

    open_board_list(&mut world);
    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(OTHER_LIST, 1, 1));
    assert_eq!(adena(&world), 10 * TRINKET_COST, "another list is open");
    assert!(
        !world.objects.has_component::<ActiveMultisell>(&7208),
        "the forged choose closes the open one"
    );
}

// --- DropSearchBoard --------------------------------------------------------

/// The item the drop-list pages below are about.
const ORE: i32 = 9001;

/// Fifteen monsters (50001 to 50015, levels 1 to 15) that each drop [`ORE`],
/// the first of which spoils it too; it also drops 9002 to 9015. 9100 matches
/// the same names and drops from nobody.
fn made_up_drops(world: &mut World) {
    let line = |item_id, min, max, chance| data::npc_data::DropHolder {
        item_id,
        min,
        max,
        chance,
        lucky: false,
    };
    for item_id in (ORE..=9015).chain([9100]) {
        let name = format!("Test Ore {item_id}");
        add_quest_items(world, &[(item_id, name.as_str(), false)]);
    }
    for level in 1..=15 {
        let mut t = data::npc_data::default_template(50_000 + level);
        t.level = level;
        t.drop_list_death.push(line(ORE, 2, 5, 12.5));
        if level == 1 {
            t.drop_list_spoil.push(line(ORE, 1, 3, 30.0));
            t.drop_list_death
                .extend((9002..=9015).map(|id| line(id, 1, 1, 100.0)));
        }
        world.data.npc_data.insert_for_test(t);
    }
}

/// The search finds dropped items by part of their name in any case, the 14
/// lowest ids at most.
#[test]
fn drop_search_lists_the_dropped_items_by_name() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    made_up_drops(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7300, 0, 0, 0);
    let mut search = |world: &mut World, command: &str| {
        drain(&mut rx);
        handle_parse_command(world, 1, command);
        filter_show_board_html(&mut rx)
    };

    // The nav "Search" button carries a `;` and opens the empty page.
    let html = search(&mut world, "_bbs_search_item;");
    assert!(html.contains("Drop Search"), "the page is served");
    assert!(!html.contains("_bbs_search_drop"), "with no result on it");

    for query in ["_bbs_search_item ", "_bbs_search_item test ORE"] {
        let html = search(&mut world, query);
        assert_eq!(html.matches("_bbs_search_drop").count(), 14, "{query}");
        assert!(html.contains("_bbs_search_drop 9001 1 "), "{query}");
        assert!(html.contains("_bbs_search_drop 9014 1 "), "{query}");
        assert!(!html.contains("No Match"), "{query}");
    }

    let html = search(&mut world, "_bbs_search_item ore 9003");
    assert_eq!(html.matches("_bbs_search_drop").count(), 1);
    assert!(html.contains("_bbs_search_drop 9003 1 "));

    let html = search(&mut world, "_bbs_search_item ore 9100");
    assert!(html.contains("No Match"), "nobody drops it");
}

/// The drop list of one item: a row per monster by level, tagged Drop or
/// Spoil and shown at that kind's own rates.
#[test]
fn drop_search_rows_show_each_kind_at_its_rates() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    made_up_drops(&mut world);
    world.cfg.rates.death_drop_chance_multiplier = 3.0;
    world.cfg.rates.death_drop_amount_multiplier = 2.0;
    world.cfg.rates.spoil_drop_chance_multiplier = 0.5;
    world.cfg.rates.spoil_drop_amount_multiplier = 4.0;
    let mut rx = ingame_player(&mut world, 1, 7303, 0, 0, 0);
    drain(&mut rx);

    handle_parse_command(
        &mut world,
        1,
        &format!("_bbs_search_drop {ORE} 1 $order $level"),
    );
    let html = filter_show_board_html(&mut rx);
    let rows: Vec<&str> = html.split("_bbs_npc_trace ").skip(1).collect();
    let shows = |row: &str, npc: &str, amount: &str, chance: &str, kind: &str| {
        row.starts_with(npc)
            && row.contains(&format!(">{amount}</td>"))
            && row.contains(&format!(">{chance}%</td>"))
            && row.contains(&format!(">{kind}</td>"))
    };
    // 2-5 at x2 and 12.5% at x3; 1-3 at x4 and 30% at x0.5.
    assert!(
        shows(rows[0], "50001", "4.0-10.0", "37.50", "Drop"),
        "{}",
        rows[0]
    );
    assert!(
        shows(rows[1], "50001", "4.0-12.0", "15.00", "Spoil"),
        "{}",
        rows[1]
    );
    assert!(
        shows(rows[2], "50002", "4.0-10.0", "37.50", "Drop"),
        "{}",
        rows[2]
    );
}

/// Two Java paging bugs, fixed: its page count rounds down, so the rows past
/// the last full page had no link, and a full page showed a 15th row that the
/// next one repeated.
#[test]
fn drop_search_pages_hold_fourteen_rows_and_reach_the_last() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    made_up_drops(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7304, 0, 0, 0);
    // The 16 rows of the ore: 50001 twice (drop and spoil), 50002 to 50015.
    let mut page = |page: i32| -> (Vec<i32>, Vec<i32>) {
        drain(&mut rx);
        handle_parse_command(
            &mut world,
            1,
            &format!("_bbs_search_drop {ORE} {page} $order $level"),
        );
        let html = filter_show_board_html(&mut rx);
        let numbers_after = |marker: &str| -> Vec<i32> {
            html.split(marker)
                .skip(1)
                .map(|t| {
                    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap();
                    t[..end].parse().unwrap()
                })
                .collect()
        };
        (
            numbers_after("_bbs_npc_trace "),
            numbers_after(&format!("_bbs_search_drop {ORE} ")),
        )
    };

    let mut first = vec![50_001];
    first.extend(50_001..=50_013);
    assert_eq!(page(1), (first, vec![1, 2]));
    assert_eq!(page(2), (vec![50_014, 50_015], vec![1, 2]));
}

/// `DropSearchBoard` traces from the spawn table, not from what is alive:
/// the map opens, the marker pair goes out and the radar is pointed at it.
#[test]
fn npc_trace_marks_a_spawn_line() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7301, 0, 0, 0);
    let mut line = super::npc_tests::spawn_line(12345);
    line.loc = Some(data::spawn_data::FixedLoc {
        x: 111,
        y: 222,
        z: 333,
        heading: 0,
    });
    world
        .data
        .spawn_data
        .spawns
        .push(super::npc_tests::spawn_line_template(line));
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbs_npc_trace 12345");
    // The map opens at once; the marker follows 500 ms later.
    assert!(radar_markers(&drain(&mut rx)).is_empty(), "no marker yet");
    world.tick += 5;
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    let pkts = drain(&mut rx);
    let markers = radar_markers(&pkts);
    assert_eq!(
        markers.len(),
        3,
        "addMarker's two RadarControl packets and the closing one"
    );
    // The marker carries the spawn coordinates.
    let (_show, _kind, x, y, z) = markers[0];
    assert_eq!((x, y, z), (111, 222, 333), "marker = spawn position");
}

#[test]
fn npc_trace_without_a_spawn_messages_the_player() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7302, 0, 0, 0);
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbs_npc_trace 999999");
    let pkts = drain(&mut rx);
    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::RADAR_CONTROL),
        "no marker when nothing is spawned"
    );
    assert_eq!(
        count_system_messages(&pkts),
        1,
        "the player is told no spawn was found"
    );
}

/// Java's `_bbsheal` tops up the owner's pet and servitors alongside the
/// player. The leg was deferred while summons didn't exist; it is live now.
#[test]
fn heal_action_also_restores_the_pet() {
    use data::model::components::summons::SummonRef;
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let _rx = ingame_player(&mut world, 1, 7003, 0, 0, 0);
    add_test_npc(&mut world, 7100, 12077, "Pet", 20, 0, 0, 0);
    world.objects.add_components(
        &7003,
        SummonRef {
            servitors: Vec::new(),
            pet: Some(7100),
        },
    );
    // Wound both.
    for oid in [7003, 7100] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = 1.0;
        v.cur_mp = 1.0;
    }

    handle_parse_command(&mut world, 1, "_bbsheal;");

    let pet = world.objects.get_component::<Vitals>(&7100).unwrap();
    assert_eq!(
        pet.cur_hp, pet.max_hp as f64,
        "the pet's HP is restored too"
    );
    assert_eq!(pet.cur_mp, pet.max_mp as f64, "and its MP");
}

// ---------------------------------------------------------------------------
// `HomeBoard.COMBAT_CHECK`
// ---------------------------------------------------------------------------

/// The gate is per-clause, so each one is worth its own assertion: an earlier
/// version of this port only checked casting / pvp-flag / dead, which let a
/// player heal for free mid-duel and mid-siege.
#[test]
fn the_combat_check_refuses_a_custom_action_in_a_duel() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7101, 0, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&7101).unwrap();
        v.cur_hp = 1.0;
    }
    drain(&mut rx);

    // Sanity: without the duel the heal lands, so the assertion below is about
    // the duel and not about a fixture that never heals.
    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7101).cur_hp,
        pvit(&world, 7101).max_hp as f64,
        "baseline: the heal works when not busy"
    );

    world
        .objects
        .get_component_mut::<Vitals>(&7101)
        .unwrap()
        .cur_hp = 1.0;
    // `isInDuel()` is `DuelRef` presence — the same component the duel start
    // path attaches.
    world
        .objects
        .add_components(&7101, model::components::social::DuelRef(1));

    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7101).cur_hp,
        1.0,
        "a duelling player cannot heal from the board"
    );
}

/// `isInsideZone(SIEGE)` is a flag `SiegeZone.onEnter` sets only while the
/// siege runs: standing on castle ground with no siege on blocks nothing.
#[test]
fn castle_ground_without_a_siege_does_not_block_the_board() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7103, 0, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&7103).unwrap();
        v.cur_hp = 1.0;
    }
    world
        .objects
        .get_component_mut::<model::components::space::ZoneFlags>(&7103)
        .unwrap()
        .mask |= data::zone_data::ZoneKind::Siege.bit();
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsheal;");
    // The fixture's bare player has no max HP to speak of, so the heal shows
    // as HP *set to max*, not as HP gained.
    assert_eq!(
        pvit(&world, 7103).cur_hp,
        pvit(&world, 7103).max_hp as f64,
        "the heal went through on quiet castle ground"
    );
    assert_ne!(pvit(&world, 7103).cur_hp, 1.0);
}

/// The other clauses of `HomeBoard.COMBAT_CHECK`, each on its own.
#[test]
fn every_busy_state_refuses_a_custom_action() {
    use data::model::components::combat::{AttackState, PvpState};
    use data::model::components::space::ZoneFlags;
    use data::model::skill::effect_flag;
    use data::zone_data::ZoneKind;

    const ME: i32 = 7108;
    const REFUSED: &str = "You can't use the Community Board right now.";
    let states: [(&str, fn(&mut World)); 10] = [
        ("nothing", |_| {}),
        ("casting", |w| {
            w.objects.add_components(
                &ME,
                Casting(model::CastState {
                    skill_id: 1068,
                    skill_level: 1,
                    skill_sub_level: 0,
                    target_object_id: ME,
                    seq: 1,
                    launched: false,
                    cancel_ms: 0,
                    cool_ms: 0,
                    trigger_item_object_id: 0,
                    item_potion: false,
                    targets: None,
                    shift: false,
                }),
            );
        }),
        ("pvp flag", |w| {
            let expires_tick = w.tick + 100;
            w.objects.add_components(
                &ME,
                PvpState {
                    flag: 1,
                    expires_tick,
                },
            );
        }),
        ("dead", |w| mark_dead(w, ME)),
        ("playing dead", |w| {
            give_flag_buff(w, ME, 60, effect_flag::FAKE_DEATH);
        }),
        ("attack stance", |w| {
            let until = w.tick + 100;
            w.objects
                .get_component_mut::<AttackState>(&ME)
                .unwrap()
                .stance_until_tick = until;
        }),
        ("olympiad", |w| {
            w.olympiad.in_mode.insert(ME);
        }),
        ("running siege", |w| {
            insert_siege_zone(w, 1, -100, 100, -100, 100);
            let mut siege = siege_with_attacker(1);
            siege.in_progress = true;
            w.sieges.insert(1, siege);
        }),
        ("pvp zone", |w| {
            w.objects.get_component_mut::<ZoneFlags>(&ME).unwrap().mask |= ZoneKind::Pvp.bit();
        }),
        ("event", |w| {
            w.objects.get_component_mut::<Player>(&ME).unwrap().on_event = true;
        }),
    ];
    for (state, enter) in states {
        let (mut world, ..) = test_world();
        enable_board(&mut world);
        let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
        enter(&mut world);
        drain(&mut rx);

        handle_parse_command(&mut world, 1, "_bbsheal;");
        let answer = if state == "nothing" {
            "You used heal!"
        } else {
            REFUSED
        };
        assert_eq!(texts(&drain(&mut rx)), [answer], "{state}");
    }
}

/// `HomeBoard.KARMA_CHECK`, behind `CommunityKarmaDisabled`: negative
/// reputation shuts the whole board, its home page included.
#[test]
fn karma_shuts_the_board_while_its_key_is_on() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7109, 0, 0, 0);
    let mut open = |world: &mut World, reputation: i32| {
        world
            .objects
            .get_component_mut::<Player>(&7109)
            .unwrap()
            .reputation = reputation;
        drain(&mut rx);
        handle_parse_command(world, 1, "_bbshome");
        let out = drain(&mut rx);
        let served = has_opcode(&out, server_packets::opcodes::SHOW_BOARD);
        (served, texts(&out))
    };

    world.cfg.community_board.karma_disabled = true;
    assert_eq!(open(&mut world, 0), (true, vec![]));
    let refusal = "Players with Karma cannot use the Community Board.".to_string();
    assert_eq!(open(&mut world, -1), (false, vec![refusal]));

    world.cfg.community_board.karma_disabled = false;
    assert_eq!(open(&mut world, -1), (true, vec![]));
}

/// `_bbsbuff;<id,level>;…;<page>` lands the whitelisted buffs only, and
/// charges for every one asked for, as Java's `price * buffCount` does.
#[test]
fn board_buffs_are_whitelisted_and_paid_for() {
    const MIGHT: i32 = 1068;
    const UNLISTED: i32 = 1040;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    enable_board(&mut world);
    world.cfg.community_board.enable_buffs = true;
    world.cfg.community_board.available_buffs = [MIGHT].into_iter().collect();
    world.cfg.community_board.buff_price = 10;
    // The same buff under an id that is not for sale.
    let might = skill_by_id(&world, MIGHT, 1).unwrap();
    world.data.skill_data.insert_for_test(Skill {
        id: UNLISTED,
        abnormal_type: "PD_UP".into(),
        ..might
    });
    let mut rx = ingame_player(&mut world, 1, 7110, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 7110, ADENA_ID, 19);
    drain(&mut rx);
    let command = format!("_bbsbuff;{MIGHT},1;{UNLISTED},1;");

    handle_parse_command(&mut world, 1, &command);
    assert_eq!(texts(&drain(&mut rx)), ["Not enough currency!"]);
    assert!(live_buffs(&world, 7110).is_empty(), "one adena short");
    assert_eq!(item_count(&world, 7110, ADENA_ID), 19);

    inventory::add_inventory_item(&mut world, 7110, ADENA_ID, 1);
    handle_parse_command(&mut world, 1, &command);
    assert_eq!(live_buffs(&world, 7110), [MIGHT]);
    assert_eq!(item_count(&world, 7110, ADENA_ID), 0, "two buffs asked for");
}

/// `_bbssell` opens the shop window on buylist 423, the buy tab and then the
/// sell tab with what the player carries. Without that list nothing opens.
#[test]
fn board_sell_opens_both_tabs_of_buylist_423() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7111, 0, 0, 0);
    // A Cloth Cap, the only thing in the bag.
    inventory::add_inventory_item(&mut world, 7111, 41, 1);
    drain(&mut rx);
    let mut tabs = |world: &mut World| -> Vec<Vec<u8>> {
        handle_parse_command(world, 1, "_bbssell;");
        let mut out = drain(&mut rx);
        out.retain(|p| is_ex(p, network::trade::EX_BUY_SELL_LIST));
        out
    };
    assert!(tabs(&mut world).is_empty(), "no list, no window");

    world
        .data
        .buy_lists
        .insert_for_test(data::buy_list_data::BuyList {
            list_id: 423,
            npcs: vec![],
            products: vec![data::buy_list_data::Product::unlimited(42, 100, 0)],
        });
    world.cfg.community_board.enable_multisells = false;
    assert!(tabs(&mut world).is_empty(), "`CommunityEnableMultisells`");
    world.cfg.community_board.enable_multisells = true;
    let tabs = tabs(&mut world);
    assert_eq!(tabs.len(), 2);
    let mut buy = commons::network::PacketReader::new(&tabs[0][3..]);
    assert_eq!(buy.read_i32(), Some(0), "the buy tab first");
    assert_eq!(buy.read_i64(), Some(0), "the player's adena");
    assert_eq!(buy.read_i32(), Some(423));
    let mut sell = commons::network::PacketReader::new(&tabs[1][3..]);
    assert_eq!(sell.read_i32(), Some(1), "then the sell tab");
    assert_eq!(sell.read_i32(), Some(1), "one item carried");
    assert_eq!(sell.read_i16(), Some(1), "and it can be sold");
}

/// `isInStoreMode()` — Salvation added it to the predicate.
#[test]
fn the_combat_check_refuses_a_custom_action_in_store_mode() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7105, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&7105)
        .unwrap()
        .cur_hp = 1.0;
    world
        .objects
        .get_component_mut::<Player>(&7105)
        .unwrap()
        .store_type = 1;
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7105).cur_hp,
        1.0,
        "no board actions in store mode"
    );
}

/// `CommunityCombatDisabled = False` lifts the whole predicate.
#[test]
fn the_combat_check_is_gated_by_its_key() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    world.cfg.community_board.combat_disabled = false;
    let mut rx = ingame_player(&mut world, 1, 7106, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&7106)
        .unwrap()
        .cur_hp = 1.0;
    world
        .objects
        .add_components(&7106, model::components::social::DuelRef(1));
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7106).cur_hp,
        pvit(&world, 7106).max_hp as f64,
        "with the check off, a duelling player can heal"
    );
}

/// `CommunityBoardPeaceOnly` (False on this dist): when on, the board is
/// refused outside a peace zone and served inside one.
#[test]
fn peace_only_refuses_the_board_outside_a_peace_zone() {
    let (mut world, ..) = test_world();
    enable_board(&mut world);
    world.cfg.community_board.peace_only = true;
    let mut rx = ingame_player(&mut world, 1, 7107, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&7107)
        .unwrap()
        .cur_hp = 1.0;
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7107).cur_hp,
        1.0,
        "refused outside a peace zone"
    );

    world
        .objects
        .get_component_mut::<model::components::space::ZoneFlags>(&7107)
        .unwrap()
        .mask |= data::zone_data::ZoneKind::Peace.bit();
    handle_parse_command(&mut world, 1, "_bbsheal;");
    assert_eq!(
        pvit(&world, 7107).cur_hp,
        pvit(&world, 7107).max_hp as f64,
        "served inside one"
    );
}

/// `SpecialItemType.CLAN_REPUTATION` as a multisell ingredient, as the Clan
/// Traders ask for it — the only special ingredient the dist actually uses.
///
/// Java's refusal *order* is the part worth pinning: membership, then
/// leadership, then balance. A non-leader in a broke clan is told they are not
/// the leader, never that the clan is poor — reordering the checks would leak
/// the clan's balance to any member who clicked.
#[test]
fn a_multisell_can_charge_clan_reputation_and_refuses_in_javas_order() {
    const PLAYER: i32 = 7290;
    const LIST: i32 = 900_200;
    const TRADER: i32 = 81_010;
    /// `SpecialItemType.CLAN_REPUTATION`'s client id.
    const REPUTATION: i32 = -200;
    const HELM: i32 = 9_200;
    const REP_COST: i32 = 30;
    const ADENA_COST: i64 = 400;
    const CLAN: i32 = 4242;

    let build = |rep: i32, in_clan: bool, leader: bool| {
        let (mut world, ..) = test_world();
        insert_adena_template(&mut world);
        add_quest_items(&mut world, &[(HELM, "Clan Helm", false)]);
        insert_multisell(
            &mut world,
            LIST,
            TRADER,
            &[(
                &[(REPUTATION, i64::from(REP_COST)), (ADENA_ID, ADENA_COST)],
                (HELM, 1),
            )],
        );
        world.id_pool = 0x7100_0000..0x7100_1000;
        let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
        inventory::add_inventory_item(&mut world, PLAYER, ADENA_ID, ADENA_COST);
        if in_clan {
            world.clans.insert(
                CLAN,
                Clan {
                    reputation_score: rep,
                    members: vec![clan_member_p(PLAYER)],
                    ..test_clan(CLAN, PLAYER)
                },
            );
            let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
            p.clan_id = CLAN;
            p.clan_leader = leader;
        }
        // The list names its trader and no `-1` sentinel, so it has to be
        // opened from them.
        const TRADER_OID: i32 = 0x7100_2000;
        add_test_npc(&mut world, TRADER_OID, TRADER, "Merchant", 70, 0, 0, 0);
        // Open the window through the real path so the prepared rows — which
        // the entry id indexes — are built the way the client saw them.
        multisell::separate_and_send(&mut world, 1, PLAYER, Some(TRADER_OID), LIST, false);
        // The exchange asks again for the trader the player last spoke to.
        world.objects.add_components(
            &PLAYER,
            data::model::components::player::LastFolkNpc(TRADER_OID),
        );
        (world, rx)
    };
    let has_helm = |w: &World| {
        w.objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .count_of(HELM)
            > 0
    };
    let buy = |w: &mut World| {
        handle_multi_sell_choose(w, 1, &multisell_choose_body(LIST, 1, 1));
    };

    // Clanless: the membership line, and nothing else.
    let (mut world, mut rx) = build(0, false, false);
    drain(&mut rx);
    buy(&mut world);
    let out = drain(&mut rx);
    assert!(has_system_message(
        &out,
        server_packets::sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_AND_CANNOT_PERFORM_THIS_ACTION
    ));
    assert!(!has_helm(&world));

    // In a rich clan but not the leader: the *leadership* line, not the
    // balance one — and it must not depend on the balance at all.
    let (mut world, mut rx) = build(REP_COST * 10, true, false);
    drain(&mut rx);
    buy(&mut world);
    let out = drain(&mut rx);
    assert!(has_system_message(
        &out,
        server_packets::sm_ids::ONLY_THE_CLAN_LEADER_IS_ENABLED
    ));
    assert!(!has_helm(&world));

    // Leader, but the clan is one point short.
    let (mut world, mut rx) = build(REP_COST - 1, true, true);
    drain(&mut rx);
    buy(&mut world);
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW
    ));
    assert!(!has_helm(&world));
    assert_eq!(
        world.clans.get(&CLAN).unwrap().reputation_score,
        REP_COST - 1,
        "a refused trade spends nothing"
    );

    // Exactly enough: the trade goes through and both ingredients are paid.
    let (mut world, mut rx) = build(REP_COST, true, true);
    drain(&mut rx);
    buy(&mut world);
    assert!(has_helm(&world), "the helm is delivered");
    assert_eq!(
        world.clans.get(&CLAN).unwrap().reputation_score,
        0,
        "the reputation is deducted"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .count_of(ADENA_ID),
        0,
        "and so is the adena — the item ingredient still applies"
    );
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::S1_POINT_S_HAVE_BEEN_DEDUCTED_FROM_THE_CLAN_S_REPUTATION
    ));
}

fn cb_test_clan(id: i32, name: &str, leader: i32, level: i32, castle_id: i32) -> Clan {
    Clan {
        id,
        name: name.into(),
        leader_id: leader,
        level,
        reputation_score: 0,
        castle_id,
        members: vec![clan_member_p(leader)],
        skills: Default::default(),
        sub_pledge_skills: Default::default(),
        warehouse: Default::default(),
        char_penalty_expiry_time: 0,
        dissolving_expiry_time: 0,
        rank_privs: Default::default(),
        new_leader_id: 0,
        sub_pledges: Default::default(),
        ally_id: 0,
        ally_name: String::new(),
        ally_penalty_expiry_time: 0,
        ally_penalty_type: 0,
        blood_oath_count: 0,
        crest_id: 0,
        crest_large_id: 0,
        ally_crest_id: 0,
        variables: Default::default(),
        mastery_skill_tasks: Vec::new(),
        blood_alliance_count: 0,
    }
}
fn filter_show_board_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    filter_show_board_html_from_bytes(drain(rx))
}
fn filter_show_board_html_from_bytes(data: Vec<Vec<u8>>) -> String {
    data.iter()
        .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
        .map(|p| cb_content(p))
        .collect::<String>()
}

/// Vanguard (900), level 2: 7001 leads it on client 1, 7002 is a member on
/// client 2.
fn clan_board_world() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, mut db_rx, _l) = combat_test_world();
    enable_board(&mut world);
    let mut leader = ingame_player(&mut world, 1, 7001, 0, 0, 0);
    let mut member = ingame_player(&mut world, 2, 7002, 0, 0, 0);
    let mut clan = cb_test_clan(900, "Vanguard", 7001, 2, 0);
    clan.members.push(clan_member_p(7002));
    world.clans.insert(900, clan);
    for oid in [7001, 7002] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = 900;
    }
    drain(&mut leader);
    drain(&mut member);
    drain_db(&mut db_rx);
    (world, db_rx, leader, member)
}

/// The `RequestBBSwrite` submit of the notice's edit box.
fn write_notice(world: &mut World, client_id: u32, text: &str) {
    let args = ["Set", "_", text, "", ""].map(String::from);
    community_board::handle_write_command(world, client_id, "Notice", &args);
}

/// The retail clan board (G30): the list shows the clans, the leader's notice
/// flow enables and writes the notice (persisted through `SaveClanNotice`),
/// and a member sees the read-only view.
#[test]
fn clan_board_lists_clans_and_edits_the_notice() {
    let (mut world, mut db_rx, mut rx, mut member_rx) = clan_board_world();

    // The list renders the clan with its home link.
    handle_parse_command(&mut world, 1, "_bbsclan_clanlist");
    let html = filter_show_board_html(&mut rx);
    assert!(html.contains("Vanguard"), "the clan is listed: {html}");

    // The leader enables the notice, then writes it.
    handle_parse_command(&mut world, 1, "_bbsclan_clannotice_enable");
    assert_eq!(
        world.clan_notices.get(&900).map(|(e, _)| *e),
        Some(true),
        "notice enabled"
    );
    assert!(
        filter_show_board_html(&mut rx).contains("Write Notice Set"),
        "the leader gets the edit form"
    );
    drain_db(&mut db_rx);
    write_notice(&mut world, 1, "Raid at nine");
    assert_eq!(
        world.clan_notices.get(&900),
        Some(&(true, "Raid at nine".to_string())),
        "the notice text landed"
    );
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::SaveClanNotice { clan_id: 900, enabled: true, notice } if notice == "Raid at nine"
        )),
        "persisted"
    );

    // The member reads it and has nothing to edit it with.
    handle_parse_command(&mut world, 2, "_bbsclan_clannotice_edit;900;cnotice");
    let html = filter_show_board_html(&mut member_rx);
    assert!(html.contains("Raid at nine"), "{html}");
    assert!(!html.contains("Write Notice Set"), "{html}");
}

/// Java's switch has no leader check, so any member could turn the clan's
/// login popup on or off (J, fixed). Writing the text is the leader's too.
#[test]
fn only_the_clan_leader_switches_or_writes_the_clan_notice() {
    let (mut world, mut db_rx, _leader_rx, _member_rx) = clan_board_world();

    handle_parse_command(&mut world, 2, "_bbsclan_clannotice_enable");
    assert_eq!(world.clan_notices.get(&900), None, "a member cannot enable");

    handle_parse_command(&mut world, 1, "_bbsclan_clannotice_enable");
    write_notice(&mut world, 1, "Raid at nine");
    drain_db(&mut db_rx);
    handle_parse_command(&mut world, 2, "_bbsclan_clannotice_disable");
    write_notice(&mut world, 2, "No raid");
    assert_eq!(
        world.clan_notices.get(&900),
        Some(&(true, "Raid at nine".to_string())),
        "nor disable or rewrite"
    );
    assert!(drain_db(&mut db_rx).is_empty(), "nothing is stored");

    handle_parse_command(&mut world, 1, "_bbsclan_clannotice_disable");
    assert_eq!(
        world.clan_notices.get(&900),
        Some(&(false, "Raid at nine".to_string())),
        "the leader switches it off, the text kept"
    );
}

/// The retail region board (G30): `_bbsloc` renders the nine regions off the
/// castles, each row with its owner clan and buy tax.
#[test]
fn region_board_renders_the_castles() {
    let (mut world, _db, _l) = combat_test_world();
    enable_board(&mut world);
    let mut rx = ingame_player(&mut world, 1, 7001, 0, 0, 0);
    world.castles = (1..=9)
        .map(|id| castle_row(id, &format!("C{id}")))
        .collect();
    // The tax follows the castle's side.
    world.castles[2].side = model::castle::CastleSide::Dark;
    world.cfg.feature.castle_buy_tax_dark = 23;
    world.cfg.feature.castle_buy_tax_neutral = 7;
    world
        .clans
        .insert(901, cb_test_clan(901, "Wardens", 7002, 1, 3));
    drain(&mut rx);

    handle_parse_command(&mut world, 1, "_bbsloc");
    let html = filter_show_board_html(&mut rx);
    let rows: Vec<&str> = html.split("_bbsloc;").skip(1).collect();
    assert_eq!(rows.len(), 9, "nine regions: {html}");
    for (region, row) in rows.iter().enumerate() {
        // Castle 3 is region 2.
        let (owner, tax) = if region == 2 {
            ("_bbsclan_clanhome;901\">Wardens</a>", "23%")
        } else {
            ("NPC", "7%")
        };
        assert!(row.contains(owner), "region {region}: {row}");
        assert!(row.contains(tax), "region {region}: {row}");
    }
}

/// Java `MultisellData.separateAndSend`: a list restricted to its `<npcs>`
/// is not opened without one of them, except for a GM, who is told the list
/// is restricted and gets it all the same.
#[test]
fn a_restricted_multisell_opens_without_its_npc_only_for_a_gm() {
    const PLAYER: i32 = 7291;
    const LIST: i32 = 900_201;

    let (mut world, ..) = test_world();
    insert_adena_template(&mut world);
    add_quest_items(&mut world, &[(TRINKET, "Trinket", false)]);
    insert_multisell(
        &mut world,
        LIST,
        81_010,
        &[(&[(ADENA_ID, 1)], (TRINKET, 1))],
    );
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);

    multisell::separate_and_send(&mut world, 1, PLAYER, None, LIST, false);
    assert!(
        !world.objects.has_component::<ActiveMultisell>(&PLAYER),
        "a player is refused"
    );

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .access_level = world.data.admin.highest_level();
    multisell::separate_and_send(&mut world, 1, PLAYER, None, LIST, false);
    assert_eq!(
        world
            .objects
            .get_component::<ActiveMultisell>(&PLAYER)
            .map(|a| (a.list_id, a.npc_oid)),
        Some((LIST, 0)),
        "a GM gets the list"
    );
}
