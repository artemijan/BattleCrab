//! Essence milestone 6: the `custom/` scripts on the real dist.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::quests;

const ME: i32 = 6601;
const GIRAN: (i32, i32, i32) = (83400, 148600, -3400);

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    (world, rx)
}

fn my_count(world: &World, item_id: i32) -> i64 {
    inventory::count_of(world, ME, item_id)
}

fn texts(sent: &[Vec<u8>]) -> Vec<String> {
    sent.iter().filter_map(|p| system_message_text(p)).collect()
}

const GOLD_BAR: i32 = 3470;

/// Off, adena piles up untouched; on, the arrival that takes the bag over
/// the limit pays one deposit's worth for the bars.
#[test]
fn adena_over_the_limit_turns_into_gold_bars() {
    let (mut world, mut rx) = setup();
    world.cfg.banking.adena = 1_000;
    world.cfg.banking.goldbars = 2;
    world.cfg.banking.auto_convert_adena_limit = 5_000;

    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 6_000);
    assert_eq!(my_count(&world, ADENA_ID), 6_000, "off on this dist");
    assert_eq!(my_count(&world, GOLD_BAR), 0);

    world.cfg.banking.auto_convert = true;
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 4_000);
    assert_eq!(
        my_count(&world, ADENA_ID),
        9_000,
        "one exchange per arrival"
    );
    assert_eq!(my_count(&world, GOLD_BAR), 2);
    assert!(
        texts(&drain(&mut rx))
            .contains(&"Automatically converted 1000 Adena to 2 Gold Bars.".to_string())
    );

    // At the limit, not over it, nothing changes.
    world.cfg.banking.auto_convert_adena_limit = 9_100;
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 100);
    assert_eq!(my_count(&world, GOLD_BAR), 2);

    // A bag that can't pay still gets the bar (Java leaves `reduceAdena`
    // unchecked).
    world.cfg.banking.adena = 1_000_000;
    world.cfg.banking.goldbars = 1;
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 1);
    assert_eq!(my_count(&world, ADENA_ID), 9_101);
    assert_eq!(my_count(&world, GOLD_BAR), 3);
    assert!(
        texts(&drain(&mut rx))
            .contains(&"Automatically converted 1000000 Adena to 1 Gold Bar.".to_string())
    );
}

const JEADIN: i32 = 1002000;
const GOLD_EINHASAD: i32 = 4356;

fn put_at_level(world: &mut World, level: i32, extra: i64) {
    let exp = world.data.experience.exp_for_level(level) + extra;
    let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
    p.level = level;
    p.exp = exp;
}

fn delevel(world: &mut World, jeadin: i32) {
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(jeadin));
    handle_request_bypass_to_server(world, 1, &bypass_body("Script DelevelManager delevel"));
}

/// Jeadin greets with his page; switched on, he takes two Gold Einhasad for
/// a level, landing the player at the bottom of the level under, and turns
/// away a player without the fee or at the minimum.
#[test]
fn jeadin_takes_a_level_for_two_gold_einhasad() {
    let (mut world, mut rx) = setup();
    let jeadin =
        game_loop::npc::spawn_npc_at(&mut world, JEADIN, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0)
            .expect("Jeadin's template ships in stats/npcs/custom");
    quests::dispatch::notify_first_talk(&mut world, 1, ME, jeadin, JEADIN);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("Script DelevelManager delevel"));

    put_at_level(&mut world, 30, 500);
    inventory::add_inventory_item(&mut world, ME, GOLD_EINHASAD, 3);
    delevel(&mut world, jeadin);
    assert_eq!(my_count(&world, GOLD_EINHASAD), 3, "off on this dist");
    drain(&mut rx);

    // `DelevelMinimum` is 9 on the dist; the test world carries Java's
    // default 85, under which `removeExp` stops at the level's threshold.
    world.cfg.character.delevel_minimum = 85;
    world.cfg.custom_npc.delevel_manager_enabled = true;
    delevel(&mut world, jeadin);
    assert_eq!(
        world.objects.get_component::<Player>(&ME).unwrap().level,
        30
    );
    assert_eq!(
        my_count(&world, GOLD_EINHASAD),
        1,
        "the fee goes all the same"
    );
    inventory::add_inventory_item(&mut world, ME, GOLD_EINHASAD, 2);
    drain(&mut rx);

    world.cfg.character.delevel_minimum = 9;
    delevel(&mut world, jeadin);
    let p = world.objects.get_component::<Player>(&ME).unwrap();
    assert_eq!(p.level, 29);
    assert_eq!(p.exp, world.data.experience.exp_for_level(29));
    assert_eq!(my_count(&world, GOLD_EINHASAD), 1);
    let sent = drain(&mut rx);
    assert!(has_system_message(
        &sent,
        server_packets::sm_ids::YOUR_XP_HAS_DECREASED_BY_S1
    ));
    assert!(has_system_message(
        &sent,
        server_packets::sm_ids::YOUR_SP_HAS_DECREASED_BY_S1
    ));
    let page: String = sent.iter().filter_map(|p| decode_npc_html(p)).collect();
    assert!(page.contains("You want to De-level?"));

    delevel(&mut world, jeadin);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("You do not have enough"));
    assert_eq!(
        world.objects.get_component::<Player>(&ME).unwrap().level,
        29
    );

    put_at_level(&mut world, 20, 0);
    delevel(&mut world, jeadin);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("You are too young"));
}

const ENEMY: i32 = 6602;
const MANAGER: i32 = 500;
const SENTINEL: i32 = 501;
const CENTURION: i32 = 502;

fn faction_on(world: &mut World) {
    world.cfg.faction.enabled = true;
}

fn choose(world: &mut World, manager: i32, event: &str) {
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(manager));
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("Script FactionSystem {event}")),
    );
}

/// The manager names both sides; choosing Good colors the player, titles
/// them, sends them to the Good base and counts them, and a side
/// `BalancePlayerExceedLimit` ahead turns the next chooser away.
#[test]
fn the_faction_manager_signs_a_player_up_for_a_side() {
    let (mut world, mut rx) = setup();
    faction_on(&mut world);
    let manager =
        game_loop::npc::spawn_npc_at(&mut world, MANAGER, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0)
            .expect("the manager's template ships in stats/npcs/custom");
    quests::dispatch::notify_first_talk(&mut world, 1, ME, manager, MANAGER);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("Will you choose to be Good? ...or maybe Evil?"));
    assert!(page.contains("Script FactionSystem selectGoodFaction"));

    choose(&mut world, manager, "selectGoodFaction");
    let p = world.objects.get_component::<Player>(&ME).unwrap();
    assert_eq!(p.faction, crate::model::FACTION_GOOD);
    assert_eq!(
        (p.title.as_str(), p.name_color, p.title_color),
        ("Good", 0x00FF00, 0x00FF00)
    );
    let pos = crate::game_loop::space::position::pos_of(&world, ME).unwrap();
    assert_eq!((pos.0, pos.1), (45306, 48878), "at the Good base");
    assert!(world.faction_good_players.contains(&ME));
    assert!(
        texts(&drain(&mut rx)).contains(&"You are now fighting for the Good faction.".to_string())
    );

    // One Good, no Evil: with a limit of 1, Good is full.
    world.cfg.faction.balance_player_exceed_limit = 1;
    crate::game_loop::combat::death::teleport_player(&mut world, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    choose(&mut world, manager, "selectGoodFaction");
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(
        page.contains("more Good than Evil players online"),
        "{page}"
    );
}

fn two_sides(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    faction_on(world);
    let rx = ingame_player(world, 2, ENEMY, GIRAN.0 + 100, GIRAN.1, GIRAN.2);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .faction = crate::model::FACTION_GOOD;
    world
        .objects
        .get_component_mut::<Player>(&ENEMY)
        .unwrap()
        .faction = crate::model::FACTION_EVIL;
    for oid in [ME, ENEMY] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .level = 40;
        crate::game_loop::character::faction::add_to_world(world, oid);
    }
    rx
}

fn said(sent: &[Vec<u8>]) -> Vec<String> {
    sent.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .map(|p| parse_creature_say(p).3)
        .collect()
}

/// With faction chat, the other side hears General scrambled and Shout not
/// at all, and a whisper across is refused.
#[test]
fn the_other_side_hears_nothing_plain() {
    let (mut world, mut rx) = setup();
    let mut enemy_rx = two_sides(&mut world);
    drain(&mut rx);

    game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("hello there", 0, None));
    let heard = said(&drain(&mut enemy_rx));
    assert_eq!(heard.len(), 1);
    assert_ne!(heard[0], "hello there");
    assert_eq!(heard[0].len(), "hello there".len());
    assert_eq!(heard[0].chars().nth(5), Some(' '), "spaces stay");
    assert_eq!(said(&drain(&mut rx)), vec!["hello there".to_string()]);

    game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("shout", 1, None));
    assert!(said(&drain(&mut enemy_rx)).is_empty());
    assert_eq!(said(&drain(&mut rx)), vec!["shout".to_string()]);

    let name = world
        .objects
        .get_component::<Player>(&ENEMY)
        .unwrap()
        .name
        .clone();
    game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("psst", 2, Some(&name)));
    assert!(said(&drain(&mut enemy_rx)).is_empty());
    assert!(
        texts(&drain(&mut rx)).contains(&"Player belongs to the opposing faction.".to_string())
    );
}

/// The two sides fight without flags or karma, and each side's guards take
/// the other side for an enemy.
#[test]
fn the_sides_and_their_guards_are_enemies() {
    let (mut world, _rx) = setup();
    let _enemy_rx = two_sides(&mut world);
    // Out of Giran's peace zone, on the road south.
    for oid in [ME, ENEMY] {
        crate::game_loop::combat::death::teleport_player(&mut world, oid, 83400, 175000, -3400);
    }
    assert!(game_loop::combat::pvp::is_player_auto_attackable(
        &world, ME, ENEMY
    ));

    game_loop::combat::pvp::update_pvp_status_target(&mut world, ME, ENEMY);
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::combat::PvpState>(&ME)
            || world
                .objects
                .get_component::<crate::model::components::combat::PvpState>(&ME)
                .unwrap()
                .flag
                == 0
    );

    game_loop::combat::pvp::on_kill_update_pvp_reputation(&mut world, ME, ENEMY);
    let p = world.objects.get_component::<Player>(&ME).unwrap();
    assert_eq!((p.reputation, p.pk_kills, p.total_kills), (0, 0, 0));

    let centurion =
        game_loop::npc::spawn_npc_at(&mut world, CENTURION, GIRAN.0 - 100, GIRAN.1, GIRAN.2, 0)
            .unwrap();
    let sentinel =
        game_loop::npc::spawn_npc_at(&mut world, SENTINEL, GIRAN.0 - 100, GIRAN.1, GIRAN.2, 0)
            .unwrap();
    let faction = |w: &World, guard, player| {
        crate::game_loop::character::faction::guard_is_enemy(w, guard, player)
    };
    assert!(
        faction(&world, centurion, ME),
        "the Evil guard is Good's enemy"
    );
    assert!(!faction(&world, sentinel, ME));
    assert!(faction(&world, sentinel, ENEMY));
    assert!(game_loop::combat::target::is_auto_attackable(
        &world, ME, centurion
    ));
    assert!(!game_loop::combat::target::is_auto_attackable(
        &world, ME, sentinel
    ));

    world.cfg.faction.enabled = false;
    assert!(
        !faction(&world, centurion, ME),
        "nothing with the system off"
    );
}

/// A sided player respawns at their base; a player of no side may not use
/// `/unstuck`; the login greets the side in its color.
#[test]
fn a_side_has_a_base_a_color_and_a_welcome() {
    let (mut world, mut rx) = setup();
    let _enemy_rx = two_sides(&mut world);
    assert_eq!(
        crate::game_loop::character::faction::base_location(&world, ENEMY),
        Some((-44037, -113283, -237))
    );
    world
        .objects
        .get_component_mut::<Player>(&ENEMY)
        .unwrap()
        .reputation = -10;
    assert_eq!(
        crate::game_loop::character::faction::base_location(&world, ENEMY),
        None,
        "the karma respawn comes first"
    );

    drain(&mut rx);
    crate::game_loop::character::faction::on_enter_world(&mut world, ME);
    let p = world.objects.get_component::<Player>(&ME).unwrap();
    assert_eq!(p.name_color, 0x00FF00);
    let name = p.name.clone();
    assert!(texts(&drain(&mut rx)).contains(&format!(
        "Welcome {name}, you are fighting for the Good faction."
    )));

    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .faction = 0;
    game_loop::client::user_commands::handle_bypass_user_cmd(&mut world, 1, &52i32.to_le_bytes());
    assert!(
        texts(&drain(&mut rx))
            .contains(&"You cannot use this function while you are neutral.".to_string())
    );
}

// --- Transmog -------------------------------------------------------------

const ZUMZI: i32 = 900009;
const SHORT_SWORD: i32 = 1;
const LONG_SWORD: i32 = 2;
const CLUB: i32 = 4;
const PARTY_MASK: i32 = 5808;

/// [`setup`] with the DB commands kept.
fn setup_db() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _, db_rx, _) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    (world, rx, db_rx)
}

/// The whispers sent, as (sender name, text): `CreatureSay` from no one
/// carries no whisper tail.
fn whispers(sent: &[Vec<u8>]) -> Vec<(String, String)> {
    sent.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .filter_map(|p| {
            let mut r = commons::network::PacketReader::new(&p[1..]);
            r.read_i32()?;
            (r.read_i32()? == crate::enums::ChatType::Whisper.client_id()).then_some(())?;
            let name = r.read_string()?;
            r.read_i32()?;
            Some((name, r.read_string()?))
        })
        .collect()
}

fn transmog(world: &mut World, zumzi: i32, event: &str) {
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(zumzi));
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("Script Transmog {event}")));
}

fn worn(
    world: &World,
    slot: crate::model::inventory::PaperdollSlot,
) -> Option<crate::model::inventory::ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&ME)
        .and_then(|inv| inv.paperdoll_item(slot).copied())
}

/// Off, nothing is collected; on, a weapon or armor joins the collection
/// under its body part once, whispered by "[Transmog]", and adena or a
/// banned id does not.
#[test]
fn weapons_and_armor_join_the_collection_once() {
    let (mut world, mut rx) = setup();
    inventory::add_inventory_item(&mut world, ME, LONG_SWORD, 1);
    assert!(world.transmogs.is_empty(), "off on this dist");
    drain(&mut rx);

    world.cfg.transmog.enabled = true;
    world.cfg.transmog.banned_item_ids.insert(CLUB);
    inventory::add_inventory_item(&mut world, ME, LONG_SWORD, 1);
    assert_eq!(
        whispers(&drain(&mut rx)),
        [(
            "[Transmog]".to_string(),
            "Long Sword has been added to your appearance collection.".to_string()
        )]
    );
    for id in [LONG_SWORD, ADENA_ID, CLUB] {
        inventory::add_inventory_item(&mut world, ME, id, 1);
    }
    assert!(whispers(&drain(&mut rx)).is_empty());
    assert_eq!(
        game_loop::character::transmog::collection(&world, ME, crate::data::item_data::SLOT_R_HAND),
        [LONG_SWORD]
    );
    assert_eq!(world.transmogs[&ME].len(), 1);
}

/// The collection comes from the owner the config names and goes back under
/// it at logout.
#[test]
fn the_collection_is_loaded_and_saved_by_owner() {
    let (mut world, _rx, mut db_rx) = setup_db();
    world.cfg.transmog.enabled = true;
    let rows = [(false, LONG_SWORD), (true, CLUB), (false, PARTY_MASK)];
    game_loop::character::transmog::on_enter_world(&mut world, ME, &rows);
    assert_eq!(world.transmogs[&ME].len(), 2, "the hand and the hair");
    drain_db(&mut db_rx);
    game_loop::character::transmog::on_leave_world(&mut world, ME);
    assert!(!world.transmogs.contains_key(&ME));
    let stored: Vec<_> = drain_db(&mut db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreTransmogs { owner, item_ids } => Some((owner, item_ids)),
            _ => None,
        })
        .collect();
    assert_eq!(stored, [(ME.to_string(), vec![LONG_SWORD, PARTY_MASK])]);

    world.cfg.transmog.share_account = true;
    game_loop::character::transmog::on_enter_world(&mut world, ME, &rows);
    assert_eq!(
        game_loop::character::transmog::collection(&world, ME, crate::data::item_data::SLOT_R_HAND),
        [CLUB]
    );
}

/// Zumzi lists the slot's looks on the board, sets one on the worn weapon
/// for the apply cost, and takes it off for the remove cost; short of
/// adena, nothing changes. The look shows in the paperdoll packets and
/// keeps the weapon from being traded, sold or dropped.
#[test]
fn zumzi_puts_a_collected_look_on_the_worn_weapon() {
    use crate::model::inventory::PaperdollSlot;
    let (mut world, mut rx, mut db_rx) = setup_db();
    world.cfg.transmog.enabled = true;
    world.cfg.transmog.apply_cost = 1000;
    world.cfg.transmog.remove_cost = 500;
    let zumzi = game_loop::npc::spawn_npc_at(&mut world, ZUMZI, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0)
        .expect("Zumzi's template ships in stats/npcs/custom");
    quests::dispatch::notify_first_talk(&mut world, 1, ME, zumzi, ZUMZI);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("Script Transmog menu"));

    let sword = grant_and_equip(&mut world, ME, 1, SHORT_SWORD);
    inventory::add_inventory_item(&mut world, ME, LONG_SWORD, 1);
    drain(&mut rx);
    transmog(&mut world, zumzi, "R_HAND");
    let board = board_html(&drain(&mut rx));
    assert!(board.contains("Transmog (1 of 1)"));
    assert!(board.contains("set!R_HAND!1!2\">Long Sword</a>"));
    assert!(board.contains("set!R_HAND!1!1\">Short Sword</a>"));

    transmog(&mut world, zumzi, "set!R_HAND!1!2");
    let sent = drain(&mut rx);
    assert!(has_system_message(
        &sent,
        server_packets::sm_ids::NOT_ENOUGH_ADENA_2
    ));
    assert!(
        board_html(&sent).contains("Transmog (1 of 1)"),
        "the page again"
    );
    assert_eq!(worn(&world, PaperdollSlot::RHand).unwrap().transmog_id, 0);

    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 5000);
    drain_db(&mut db_rx);
    transmog(&mut world, zumzi, "set!R_HAND!1!2");
    let sent = drain(&mut rx);
    assert!(texts(&sent).contains(&"You have set your item transmog to Long Sword.".to_string()));
    assert_eq!(my_count(&world, ADENA_ID), 4000);
    let item = worn(&world, PaperdollSlot::RHand).unwrap();
    assert_eq!((item.object_id, item.transmog_id), (sword, LONG_SWORD));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::SetItemTransmog { object_id, transmog_id: LONG_SWORD } if *object_id == sword
    )));

    // The look in the paperdoll, and the locks, only while switched on.
    let inv = world.objects.get_component::<Inventory>(&ME).unwrap();
    assert_eq!(
        inv.paperdoll_display_id(PaperdollSlot::RHand, true),
        LONG_SWORD
    );
    assert_eq!(
        inv.paperdoll_display_id(PaperdollSlot::RHand, false),
        SHORT_SWORD
    );
    let t = world.data.item_data.get(SHORT_SWORD).unwrap();
    assert!(item.transmog_locked(t, true));
    assert!(!item.transmog_locked(t, false));

    // A look not collected is refused without a word or a fee.
    transmog(&mut world, zumzi, "set!R_HAND!1!4");
    assert_eq!(my_count(&world, ADENA_ID), 4000);
    assert_eq!(
        worn(&world, PaperdollSlot::RHand).unwrap().transmog_id,
        LONG_SWORD
    );
    drain(&mut rx);

    transmog(&mut world, zumzi, "rem!R_HAND!1");
    let sent = drain(&mut rx);
    assert!(texts(&sent).contains(&"You have removed your Long Sword transmog.".to_string()));
    assert_eq!(my_count(&world, ADENA_ID), 3500);
    assert_eq!(worn(&world, PaperdollSlot::RHand).unwrap().transmog_id, 0);
}

/// Java quirks: the hair-all slot takes the hair item off and finds nothing
/// worn, and page 2 starts on page 1's last look.
#[test]
fn hair_all_strips_the_hair_and_pages_overlap() {
    use crate::model::inventory::PaperdollSlot;
    let (mut world, mut rx) = setup();
    world.cfg.transmog.enabled = true;
    let zumzi =
        game_loop::npc::spawn_npc_at(&mut world, ZUMZI, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0).unwrap();
    grant_and_equip(&mut world, ME, 1, PARTY_MASK);
    assert!(worn(&world, PaperdollSlot::Hair).is_some());
    drain(&mut rx);
    transmog(&mut world, zumzi, "rem!HAIRALL!1");
    assert!(texts(&drain(&mut rx)).contains(&"No item equipped in this slot.".to_string()));
    assert!(worn(&world, PaperdollSlot::Hair).is_none(), "off for good");

    // Seventeen right-hand looks.
    let mut ids: Vec<i32> = world
        .data
        .item_data
        .all()
        .filter(|t| t.body_part == crate::data::item_data::SLOT_R_HAND && t.item_id < 300)
        .map(|t| t.item_id)
        .collect();
    ids.sort_unstable();
    ids.truncate(17);
    assert_eq!(ids.len(), 17);
    world.transmogs.insert(
        ME,
        [(
            crate::data::item_data::SLOT_R_HAND,
            ids.iter().copied().collect(),
        )]
        .into(),
    );
    let link = |id: i32, page: i32| format!("set!R_HAND!{page}!{id}\"");
    transmog(&mut world, zumzi, "R_HAND!1");
    let page1 = board_html(&drain(&mut rx));
    assert!(page1.contains("Transmog (1 of 2)"));
    assert!(page1.contains(&link(ids[15], 1)) && !page1.contains(&link(ids[16], 1)));
    transmog(&mut world, zumzi, "R_HAND!2");
    let page2 = board_html(&drain(&mut rx));
    assert!(page2.contains("Transmog (2 of 2)"));
    assert!(page2.contains(&link(ids[15], 2)), "the 16th again");
    assert!(page2.contains(&link(ids[16], 2)));
    assert!(page2.contains("R_HAND!2\">Next</a>"));
}

// --- Wedding --------------------------------------------------------------

const ANDROMEDA: i32 = 50007;
const FORMAL_WEAR: i32 = 6408;

fn say(world: &mut World, client_id: u32, text: &str) {
    game_loop::social::chat::handle_say2(world, client_id, &say2_body(text, 0, None));
}

/// ME (male) and ENEMY (female) side by side, wedding on, ME on ENEMY's
/// friends list.
fn sweethearts(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    world.cfg.wedding.enabled = true;
    let rx = ingame_player(world, 2, ENEMY, GIRAN.0 + 100, GIRAN.1, GIRAN.2);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .is_female = false;
    world
        .objects
        .get_component_mut::<Player>(&ENEMY)
        .unwrap()
        .is_female = true;
    rx
}

fn befriend(world: &mut World) {
    world.objects.add_components(
        &ENEMY,
        crate::model::components::social::Friends(vec![crate::db::FriendInfo {
            char_id: ME,
            name: "me".into(),
            level: 1,
            class_id: 0,
        }]),
    );
}

/// ME targets ENEMY and asks; ENEMY answers the dialog.
fn engage(world: &mut World, answer: i32) {
    game_loop::combat::target::set_target(world, 1, ME, Some(ENEMY));
    say(world, 1, ".engage");
    on_packet(
        world,
        2,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, answer, 0),
        ]
        .concat(),
    );
}

/// `.engage` needs a target on whose friends list the asker is; the
/// accepted dialog makes the couple, a refused one does not, and asking
/// again while engaged is punished.
#[test]
fn engage_asks_a_friend_and_makes_a_couple() {
    let (mut world, mut rx, mut db_rx) = setup_db();
    let mut her_rx = sweethearts(&mut world);
    drain(&mut rx);
    game_loop::combat::target::set_target(&mut world, 1, ME, Some(ENEMY));
    say(&mut world, 1, ".engage");
    assert!(
        texts(&drain(&mut rx))
            .iter()
            .any(|t| t.starts_with("The player you want to ask is not on your friends list"))
    );
    assert!(
        drain(&mut her_rx)
            .iter()
            .all(|p| p[0] != server_packets::opcodes::CONFIRM_DLG)
    );

    befriend(&mut world);
    engage(&mut world, 0);
    assert!(
        drain(&mut her_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
    );
    assert!(texts(&drain(&mut rx)).contains(&"Request to Engage has been >DENIED<!".to_string()));
    assert!(world.couples.is_empty());

    drain_db(&mut db_rx);
    engage(&mut world, 1);
    assert!(texts(&drain(&mut rx)).contains(&"Request to Engage has been >ACCEPTED<".to_string()));
    assert_eq!(world.couples.len(), 1);
    let couple = world.couples[0].clone();
    assert_eq!(
        (couple.player1_id, couple.player2_id, couple.married),
        (ME, ENEMY, false)
    );
    let (me, her) = (
        game_loop::character::wedding::state(&world, ME),
        game_loop::character::wedding::state(&world, ENEMY),
    );
    assert_eq!((me.partner_id, me.couple_id), (ENEMY, couple.id));
    assert_eq!((her.partner_id, her.couple_id), (ME, couple.id));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::InsertCouple { couple: c } if *c == couple))
    );

    say(&mut world, 1, ".engage");
    assert!(texts(&drain(&mut rx)).contains(&"You are already engaged.".to_string()));
    assert!(
        game_loop::skills::abnormal::has_buff(&world, ME, 4361),
        "the fighter's debuff"
    );
}

/// Andromeda wants both in formal wear and the fee from both; the asked
/// partner's first click only re-asks; the second marries them.
#[test]
fn andromeda_marries_an_engaged_couple() {
    let (mut world, mut rx, mut db_rx) = setup_db();
    let mut her_rx = sweethearts(&mut world);
    befriend(&mut world);
    engage(&mut world, 1);
    world.cfg.wedding.price = 1000;
    let andromeda =
        game_loop::npc::spawn_npc_at(&mut world, ANDROMEDA, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0)
            .expect("Andromeda's template ships in stats/npcs/custom");
    for oid in [ME, ENEMY] {
        world.objects.add_components(
            &oid,
            crate::model::components::player::LastFolkNpc(andromeda),
        );
    }
    let event = |world: &mut World, client_id: u32, event: &str| {
        handle_request_bypass_to_server(
            world,
            client_id,
            &bypass_body(&format!("Script Wedding {event}")),
        );
    };
    let pages = |rx: &mut UnboundedReceiver<bytes::Bytes>| -> String {
        drain(rx)
            .iter()
            .filter_map(|p| decode_npc_html(p))
            .collect()
    };
    drain(&mut rx);
    drain(&mut her_rx);

    event(&mut world, 1, "ask");
    assert!(pages(&mut rx).contains("not wearing formal wear"));
    assert!(pages(&mut her_rx).contains("not wearing formal wear"));

    grant_and_equip(&mut world, ME, 1, FORMAL_WEAR);
    grant_and_equip(&mut world, ENEMY, 2, FORMAL_WEAR);
    drain(&mut rx);
    drain(&mut her_rx);
    event(&mut world, 1, "ask");
    assert!(pages(&mut rx).contains("You requested"));
    assert!(pages(&mut her_rx).contains("asked to marry you"));
    event(&mut world, 1, "ask");
    assert!(pages(&mut rx).contains("wait till your partner"));

    event(&mut world, 2, "accept");
    assert!(
        pages(&mut her_rx).contains("asked to marry you"),
        "asked again"
    );
    event(&mut world, 2, "accept");
    assert!(pages(&mut her_rx).contains("You need 1000 Adena."));
    for oid in [ME, ENEMY] {
        inventory::add_inventory_item(&mut world, oid, ADENA_ID, 1500);
    }
    drain(&mut rx);
    drain_db(&mut db_rx);
    event(&mut world, 2, "accept");
    let mine = drain(&mut rx);
    assert!(texts(&mine).contains(&"Congratulations you are married!".to_string()));
    assert!(pages(&mut her_rx).contains("Congratulations you are married"));
    let announced = mine
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .any(|p| {
            let mut r = commons::network::PacketReader::new(&p[1..]);
            r.read_i32();
            r.read_i32();
            r.read_string();
            r.read_i32();
            r.read_string()
                .is_some_and(|t| t.ends_with("They have been married."))
        });
    assert!(announced);
    for oid in [ME, ENEMY] {
        assert!(game_loop::character::wedding::state(&world, oid).married);
        assert_eq!(inventory::count_of(&world, oid, ADENA_ID), 500);
    }
    assert!(world.couples[0].married);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::MarryCouple { .. }))
    );
}

/// Married, `.gotolove` takes the fee, locks the skills and lands on the
/// partner when the timer runs out; `.divorce` hands the partner a fifth of
/// the divorcer's adena and ends the couple.
#[test]
fn the_married_go_to_love_and_divorce() {
    let (mut world, mut rx, mut db_rx) = setup_db();
    let _her_rx = sweethearts(&mut world);
    befriend(&mut world);
    engage(&mut world, 1);
    let couple_id = world.couples[0].id;
    for oid in [ME, ENEMY] {
        game_loop::character::wedding::state_mut(&mut world, oid).married = true;
    }
    drain(&mut rx);
    say(&mut world, 1, ".gotolove");
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA
    ));
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::combat::SkillsDisabled>(&ME)
    );

    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 51_000);
    drain(&mut rx);
    say(&mut world, 1, ".gotolove");
    assert!(
        texts(&drain(&mut rx))
            .contains(&"You will be teleported to your partner in 1 minute.".to_string())
    );
    assert_eq!(my_count(&world, ADENA_ID), 1000);
    assert!(
        world
            .objects
            .has_component::<crate::model::components::combat::SkillsDisabled>(&ME)
    );
    let token = game_loop::character::wedding::state(&world, ME).teleport_token;
    let to = (GIRAN.0 + 100, GIRAN.1, GIRAN.2);
    game_loop::character::wedding::on_teleport(&mut world, ME, token, to);
    let pos = *world
        .objects
        .get_component::<crate::model::components::space::Position>(&ME)
        .unwrap();
    assert_eq!((pos.x, pos.y), (to.0, to.1));
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::combat::SkillsDisabled>(&ME)
    );

    drain(&mut rx);
    drain_db(&mut db_rx);
    say(&mut world, 1, ".divorce");
    assert!(texts(&drain(&mut rx)).contains(&"You are now divorced.".to_string()));
    assert_eq!(my_count(&world, ADENA_ID), 800);
    assert_eq!(inventory::count_of(&world, ENEMY, ADENA_ID), 200);
    assert!(world.couples.is_empty());
    for oid in [ME, ENEMY] {
        assert_eq!(
            game_loop::character::wedding::state(&world, oid).partner_id,
            0
        );
    }
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteCouple { id } if *id == couple_id))
    );
}

const EVI: i32 = 80000;

/// Fake players on, Evi beside ME.
fn evi_beside_me(world: &mut World) -> i32 {
    world.cfg.fake_players.enabled = true;
    world.cfg.fake_players.chat = true;
    game_loop::npc::spawn_npc_at(world, EVI, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0).unwrap()
}

fn fpc_whispers(sent: &[Vec<u8>]) -> Vec<(i32, String, String)> {
    sent.iter()
        .filter(|p| p.first() == Some(&server_packets::opcodes::SAY2))
        .map(|p| parse_creature_say(p))
        .filter(|s| s.1 == crate::enums::ChatType::Whisper.client_id())
        .map(|(oid, _, name, text, _)| (oid, name, text))
        .collect()
}

/// A fake player is drawn with `ExCharInfo`, as a player is.
#[test]
fn a_fake_player_is_drawn_as_a_player() {
    let (mut world, mut rx) = setup();
    drain(&mut rx);
    let evi = evi_beside_me(&mut world);
    game_loop::npc::introduce_npc(&mut world, evi);
    let sent = drain(&mut rx);
    assert!(
        sent.iter()
            .any(|p| is_char_info(p) && p.get(5..9) == Some(&evi.to_le_bytes()[..])),
        "Evi comes as ExCharInfo"
    );
    assert!(game_loop::npc::fake_player::is_fake_player(&world, evi));
}

/// A whisper to a fake player echoes like one to a player, and the chat
/// data answers it 5–15 s later; "can you see me" gets the tricky answer.
#[test]
fn a_fake_player_answers_a_whisper() {
    let (mut world, mut rx) = setup();
    let evi = evi_beside_me(&mut world);
    drain(&mut rx);
    game_loop::social::chat::handle_say2(&mut world, 1, &say2_body("hi", 2, Some("evi")));
    let echo = fpc_whispers(&drain(&mut rx));
    assert_eq!(echo.len(), 1);
    assert_eq!(echo[0].1, "->Evi");
    assert_eq!(echo[0].2, "hi");

    advance_ticks(&mut world, 151);
    let answer = fpc_whispers(&drain(&mut rx));
    assert_eq!(answer.len(), 1, "one matching line");
    assert_eq!((answer[0].0, answer[0].1.as_str()), (evi, "Evi"));
    assert!(["hello", "hi", "hi there", "hello there"].contains(&answer[0].2.as_str()));

    game_loop::npc::fake_player::on_chat_task(&mut world, ME, "Evi", "Can you see me?");
    let tricky = fpc_whispers(&drain(&mut rx));
    assert!(["i am not blind", "of course i can", "yes"].contains(&tricky[0].2.as_str()));
}

/// A party invitation to a fake player is shown as sent, then turned down
/// 10 s later; a second request while it is pending waits.
#[test]
fn a_fake_player_turns_a_party_invitation_down() {
    let (mut world, mut rx) = setup();
    evi_beside_me(&mut world);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        [vec![cop::REQUEST_JOIN_PARTY], join_party_body("Evi", 1)].concat(),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::C1_HAS_BEEN_INVITED_TO_THE_PARTY
    ));
    on_packet(
        &mut world,
        1,
        [vec![cop::REQUEST_JOIN_PARTY], join_party_body("Evi", 1)].concat(),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::WAITING_FOR_ANOTHER_REPLY
    ));
    advance_ticks(&mut world, 101);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THE_PARTY_HAS_DISPERSED
    ));
}

/// No one may create a character under a fake player's name.
#[test]
fn a_fake_players_name_is_taken() {
    let (mut world, _rx) = setup();
    world.cfg.fake_players.enabled = true;
    assert_eq!(
        game_loop::npc::fake_player::proper_name(&world, "eVI").as_deref(),
        Some("Evi")
    );
    world.cfg.fake_players.enabled = false;
    assert_eq!(
        game_loop::npc::fake_player::proper_name(&world, "Evi"),
        None
    );
}

/// Striking a player flags the fake player; with no player left as its
/// target the flag blinks `PvpFlagTime - 20 s` later and is gone 20 s after.
#[test]
fn a_fake_players_flag_blinks_then_clears() {
    let (mut world, mut rx) = setup();
    let evi = evi_beside_me(&mut world);
    world.cfg.pvp.pvp_normal_time_ms = 40_000;
    let script_value = |world: &World| {
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&evi)
            .unwrap()
            .script_value
    };
    world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&evi)
        .unwrap()
        .target = ME;
    game_loop::npc::fake_player::on_attack(&mut world, evi, ME);
    assert_eq!(script_value(&world), 1);
    assert!(
        drain(&mut rx).iter().any(|p| is_char_info(p)),
        "redrawn flagged"
    );

    // While ME stays its target, the 5 s check keeps the flag up.
    advance_ticks(&mut world, 250);
    assert_eq!(script_value(&world), 1);
    world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&evi)
        .unwrap()
        .target = 0;
    advance_ticks(&mut world, 201);
    assert_eq!(script_value(&world), 2, "blinking");
    advance_ticks(&mut world, 200);
    assert_eq!(script_value(&world), 0, "cleared");
}

/// `//fakechat` whispers a player as the fake player.
#[test]
fn fakechat_whispers_as_the_fake_player() {
    let (mut world, mut rx) = setup();
    let evi = evi_beside_me(&mut world);
    let me = crate::game_loop::helpers::object_name(&world, ME);
    drain(&mut rx);
    game_loop::npc::fake_player::admin_fakechat(
        &mut world,
        1,
        &format!("admin_fakechat {me} evi hello  there"),
    );
    let sent = drain(&mut rx);
    let w = fpc_whispers(&sent);
    assert_eq!(
        w,
        vec![(evi, "Evi".to_string(), "hello  there ".to_string())],
        "the doubled space is an empty word, kept"
    );
    assert!(texts(&sent).contains(&"Your message has been sent.".to_string()));
    game_loop::npc::fake_player::admin_fakechat(
        &mut world,
        1,
        &format!("admin_fakechat {me} nobody x"),
    );
    assert!(texts(&drain(&mut rx)).contains(&"Fake player not found.".to_string()));
    game_loop::npc::fake_player::admin_fakechat(&mut world, 1, "admin_fakechat");
    assert!(texts(&drain(&mut rx)).contains(
        &"Exception during execution of  'admin_fakechat': java.lang.StringIndexOutOfBoundsException: begin 15, end 14, length 14".to_string()
    ));
}

/// Every announcement line in `sent`.
fn announcements(sent: &[Vec<u8>]) -> Vec<String> {
    sent.iter()
        .filter(|p| p.first() == Some(&server_packets::opcodes::SAY2))
        .map(|p| parse_creature_say(p))
        .filter(|s| s.1 == crate::enums::ChatType::Announcement.client_id())
        .map(|s| s.3)
        .collect()
}

fn ground_items_of(world: &World, owner: i32) -> Vec<i32> {
    world
        .ground_item_regions
        .values()
        .flatten()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<crate::model::components::commerce::GroundItem>(oid)
                .is_some_and(|g| g.owner_id == owner)
        })
        .collect()
}

fn gm(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, command: &str) -> Vec<Vec<u8>> {
    on_packet(
        world,
        1,
        [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body(command)].concat(),
    );
    drain(rx)
}

fn make_me_gm(world: &mut World) {
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .access_level = 100;
}

/// `//event_menu` lists every event script; `//event_start`/`//event_stop`
/// answer as Java's `AdminEvents` does.
#[test]
fn the_event_commands_drive_every_event() {
    let (mut world, mut rx) = setup();
    make_me_gm(&mut world);
    world.cfg.general.custom_npc_data = true;
    let menu = gm(&mut world, &mut rx, "event_menu");
    let html = menu
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the menu");
    for name in ["TvT", "Elpies", "Rabbits", "Race", "Deathmatch"] {
        assert!(
            html.contains(&format!("admin_event_start_menu {name}")),
            "{name}"
        );
    }
    let sent = gm(&mut world, &mut rx, "event_start Elpies");
    assert!(texts(&sent).contains(&"Event Elpies started.".to_string()));
    let sent = gm(&mut world, &mut rx, "event_start Elpies");
    assert!(texts(&sent).contains(&"There is problem starting Elpies event.".to_string()));
    let sent = gm(&mut world, &mut rx, "event_stop Elpies");
    assert!(texts(&sent).contains(&"Event Elpies stopped.".to_string()));
    assert!(announcements(&sent).contains(&"Elpy Event finished!".to_string()));
}

/// A hundred Elpies invade a town; a kill drops two stacks the killer owns
/// and counts down; after two minutes the event ends and the Elpies leave.
#[test]
fn elpies_invade_and_drop_for_their_killer() {
    use game_loop::events::elpies;
    let (mut world, mut rx) = setup();
    world.cfg.general.custom_npc_data = true;
    drain(&mut rx);
    assert!(elpies::event_start(&mut world, ME));
    let elpies_out = world.npcs_with_id(elpies::ELPY).to_vec();
    assert_eq!(elpies_out.len(), 100);
    let said = announcements(&drain(&mut rx));
    assert_eq!(said[0], "*Squeak Squeak*");
    assert!(said[1].starts_with("Elpy invasion in "));
    assert_eq!(said[3], "You have 2 minutes!");

    game_loop::npc::npc_do_die(&mut world, elpies_out[0], ME);
    assert_eq!(world.events.elpies.count, 99);
    assert_eq!(
        ground_items_of(&world, ME).len(),
        2,
        "a consumable and a crystal"
    );

    advance_ticks(&mut world, 1201);
    let said = announcements(&drain(&mut rx));
    assert!(said.contains(&"Time is up!".to_string()));
    assert!(said.contains(&"Elpy Event finished!".to_string()));
    assert!(!world.events.elpies.active);
    assert!(
        world.npcs_with_id(elpies::ELPY).is_empty(),
        "their own despawn"
    );

    // With the custom NPC table off it refuses, telling the GM.
    world.cfg.general.custom_npc_data = false;
    assert!(!elpies::event_start(&mut world, ME));
    assert!(texts(&drain(&mut rx)).contains(
        &"Event Elpies can't be started because custom NPC table is disabled!".to_string()
    ));
}

/// The manager and 76 hidden chests, all on one line; hitting a chest
/// curses the attacker; the stop clears them.
#[test]
fn rabbits_hide_chests_on_fantasy_isle() {
    use game_loop::events::rabbits;
    let (mut world, mut rx) = setup();
    world.cfg.general.custom_npc_data = true;
    assert!(rabbits::event_start(&mut world, ME));
    let chests = world.npcs_with_id(rabbits::CHEST).to_vec();
    assert_eq!(chests.len(), 76);
    assert_eq!(world.npcs_with_id(rabbits::NPC_MANAGER).len(), 1);
    for &chest in &chests {
        assert!(game_loop::space::visibility::is_hidden(&world, chest));
        let pos = game_loop::space::position::position(&world, chest);
        assert_eq!(pos.y, -55830);
    }
    drain(&mut rx);
    assert!(!rabbits::event_start(&mut world, ME));
    assert!(texts(&drain(&mut rx)).contains(&"Event Rabbits is already started!".to_string()));

    rabbits::on_attack(&mut world, chests[0], ME, None);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&ME)
            .is_some_and(|b| b.0.iter().any(|e| e.skill_id == rabbits::RAID_CURSE))
    );

    assert!(rabbits::event_stop(&mut world));
    assert!(world.npcs_with_id(rabbits::CHEST).is_empty());
    assert!(world.npcs_with_id(rabbits::NPC_MANAGER).is_empty());
}

/// Sign up, start beside the manager, reach Finish under the race skill:
/// the winner is paid and everyone goes back to the start. A racer who
/// wandered off is dropped. With the shipped Frog skill missing, the start
/// stops at the first racer.
#[test]
fn a_race_from_dion_to_the_finish() {
    use game_loop::events::race;
    let (mut world, mut rx) = setup();
    world.cfg.general.custom_npc_data = true;
    assert!(race::event_start(&mut world, ME));
    let start = world.events.race.start_npc;
    assert_eq!(
        race::on_first_talk(&world, ME, race::START_NPC),
        "900103-0.htm"
    );
    assert_eq!(
        race::on_event(&mut world, ME, "signup").as_deref(),
        Some("900103-signup.htm")
    );
    assert_eq!(
        race::on_event(&mut world, ME, "signup").as_deref(),
        Some("900103-onlist.htm")
    );
    assert_eq!(
        race::on_first_talk(&world, ME, race::START_NPC),
        "900103-1.htm"
    );

    // Frog (6201) is not in the Essence data: the start stops at the racer.
    game_loop::combat::death::teleport_player(&mut world, ME, 18429, 145861, -3090);
    drain(&mut rx);
    advance_ticks(&mut world, 3001);
    assert!(world.events.race.started);
    let armed = world.scheduler.pending_tasks_for_test().iter().any(|t| {
        matches!(
            t,
            crate::scheduler::ScheduledTask::EventTimer {
                timer: "timeUp",
                ..
            }
        )
    });
    assert!(!armed, "no time-up after the throw");
    assert!(race::event_stop(&mut world));
    assert!(world.npcs_with_id(race::STOP_NPC).is_empty());
    assert!(world.npcs_with_id(race::START_NPC).is_empty());
    assert!(
        !world
            .objects
            .has_component::<crate::model::npc::Npc>(&start)
    );

    // With a skill that exists, the race runs to a winner.
    world.events.race.skill = 1204; // Wind Walk
    assert!(race::event_start(&mut world, ME));
    race::on_event(&mut world, ME, "signup");
    game_loop::combat::death::teleport_player(&mut world, ME, 18429, 145861, -3090);
    advance_ticks(&mut world, 3001);
    assert!(world.events.race.started);
    assert_eq!(
        race::on_first_talk(&world, ME, race::STOP_NPC),
        "900104-1.htm"
    );
    let codex_before: i64 = [
        6622, 9625, 9626, 9627, 9546, 9547, 9548, 9549, 9550, 9551, 9574, 9575, 9576,
    ]
    .iter()
    .map(|&id| my_count(&world, id))
    .sum();
    drain(&mut rx);
    assert_eq!(
        race::on_event(&mut world, ME, "finish").as_deref(),
        Some("900104-winner.htm")
    );
    let after: i64 = [
        6622, 9625, 9626, 9627, 9546, 9547, 9548, 9549, 9550, 9551, 9574, 9575, 9576,
    ]
    .iter()
    .map(|&id| my_count(&world, id))
    .sum();
    assert!(after > codex_before, "a reward, never the Revita Pop");
    let said = announcements(&drain(&mut rx));
    assert!(said.iter().any(|s| s.ends_with(" is a winner!")));
    assert!(said.contains(&"* Race Event finished *".to_string()));
    assert!(!world.events.race.active);
}

/// Four level-85 players at the Giran manager.
fn deathmatch_entrants(world: &mut World) -> Vec<i32> {
    let mut oids = vec![ME];
    for i in 2..=4u32 {
        let oid = 6600 + i as i32;
        ingame_player(world, i, oid, GIRAN.0 + 20, GIRAN.1, GIRAN.2);
        oids.push(oid);
    }
    for &oid in &oids {
        set_level(world, oid, 85);
    }
    oids
}

fn frozen(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::components::combat::Immobilized>(&oid)
}

/// A minute of registration at Giran, a shuffle into the coliseum's three
/// battle zones, twenty frozen seconds, three minutes of every player for
/// themselves, and a million adena to the top scorer.
#[test]
fn a_deathmatch_from_registration_to_the_reward() {
    use game_loop::events::deathmatch;
    let (mut world, mut rx) = setup();
    world.cfg.general.custom_npc_data = true;
    drain(&mut rx);
    assert!(deathmatch::event_start(&mut world));
    assert!(!deathmatch::event_start(&mut world), "already running");
    let said = announcements(&drain(&mut rx));
    assert_eq!(
        said,
        [
            "Deathmatch Event: Registration opened for 1 minutes.",
            "Deathmatch Event: You can register at Giran Event Manager."
        ]
    );
    let manager = world.npcs_with_id(deathmatch::MANAGER).to_vec();
    assert_eq!(manager.len(), 1);

    let oids = deathmatch_entrants(&mut world);
    let html = deathmatch::on_first_talk(&world, ME, manager[0]).unwrap();
    assert!(html.contains("Deathmatch Event"), "manager-register.html");
    for (i, &oid) in oids.iter().enumerate() {
        let cid = i as u32 + 1;
        let page = deathmatch::on_event(&mut world, cid, oid, "Participate");
        assert_eq!(page.as_deref(), Some("registration-success.html"));
    }
    let page = deathmatch::on_event(&mut world, 1, ME, "Participate");
    assert_eq!(page.as_deref(), Some("registration-failed.html"));
    assert!(
        texts(&drain(&mut rx)).contains(&"You are already registered on this event.".to_string())
    );
    assert!(
        world
            .objects
            .get_component::<Player>(&ME)
            .unwrap()
            .registered_on_event
    );

    // Registration closes: all four in the arena, frozen, and the manager gone.
    advance_ticks(&mut world, 601);
    let arena = world.events.deathmatch.world_id.expect("the coliseum");
    for &oid in &oids {
        assert_eq!(game_loop::helpers::instance_of(&world, oid), arena);
        let p = world.objects.get_component::<Player>(&oid).unwrap();
        assert!(p.on_event && p.on_solo_event && !p.registered_on_event);
        assert!(frozen(&world, oid));
        let pos = game_loop::space::position::maybe_position(&world, oid).unwrap();
        assert!(
            world
                .data
                .zone_data
                .zones_at(pos.x, pos.y, pos.z)
                .any(|z| z.name.starts_with("colosseum_battle")),
            "{oid} at {pos:?}"
        );
    }
    assert!(world.npcs_with_id(deathmatch::MANAGER).is_empty());

    // Twenty seconds later the fight begins.
    advance_ticks(&mut world, 200);
    assert!(oids.iter().all(|&oid| !frozen(&world, oid)));

    // ME scores on 6602, who is back on a battle zone ten seconds later.
    game_loop::death::player_do_die(&mut world, 6602, ME);
    assert_eq!(world.events.deathmatch.scores[&ME], 1);
    advance_ticks(&mut world, 101);
    assert!(!game_loop::helpers::is_dead(&world, 6602));
    assert_eq!(game_loop::helpers::instance_of(&world, 6602), arena);
    // An NPC's kill counts for no one and leaves the corpse lying.
    game_loop::death::player_do_die(&mut world, 6603, manager[0]);
    advance_ticks(&mut world, 101);
    assert!(game_loop::helpers::is_dead(&world, 6603));

    // Java's quirk: only a respawn arms the inactivity clock and nothing
    // resets it, so 6602 is warned at 1:20 and kicked at 2:20 after rising.
    advance_ticks(&mut world, 1500 - 202 - 1);
    assert!(world.events.deathmatch.player_list.contains(&6602));
    advance_ticks(&mut world, 1);
    assert!(!world.events.deathmatch.player_list.contains(&6602));
    assert_eq!(game_loop::helpers::instance_of(&world, 6602), 0);
    assert!(
        !world
            .objects
            .get_component::<Player>(&6602)
            .unwrap()
            .on_event
    );

    // Three minutes in: the fight ends, the dead stand up and ME is paid.
    let adena = my_count(&world, ADENA_ID);
    advance_ticks(&mut world, 1800 - 1500);
    assert!(!game_loop::helpers::is_dead(&world, 6603));
    assert_eq!(my_count(&world, ADENA_ID), adena + 1_000_000);
    for &oid in &[ME, 6603, 6604] {
        assert!(frozen(&world, oid), "{oid}");
    }

    // Seven seconds later everyone is out and thawed.
    advance_ticks(&mut world, 71);
    assert!(world.events.deathmatch.world_id.is_none());
    assert!(!world.events.deathmatch.active);
    for &oid in &[ME, 6603, 6604] {
        assert_eq!(game_loop::helpers::instance_of(&world, oid), 0);
        assert!(!frozen(&world, oid));
        let p = world.objects.get_component::<Player>(&oid).unwrap();
        assert!(!p.on_event && !p.on_solo_event);
    }
}

/// Fewer than four at the close cancels; `//event_stop` cancels too.
#[test]
fn a_deathmatch_short_of_players_is_canceled() {
    use game_loop::events::deathmatch;
    let (mut world, mut rx) = setup();
    world.cfg.general.custom_npc_data = true;
    set_level(&mut world, ME, 85);
    assert!(deathmatch::event_start(&mut world));
    deathmatch::on_event(&mut world, 1, ME, "Participate");
    drain(&mut rx);
    advance_ticks(&mut world, 601);
    assert_eq!(
        announcements(&drain(&mut rx)),
        ["Deathmatch Event: Event was canceled, not enough participants."]
    );
    assert!(!world.events.deathmatch.active);
    assert!(
        !world
            .objects
            .get_component::<Player>(&ME)
            .unwrap()
            .registered_on_event
    );

    assert!(deathmatch::event_start(&mut world));
    assert!(world.events.deathmatch.player_list.is_empty(), "cleared");
    deathmatch::on_event(&mut world, 1, ME, "Participate");
    drain(&mut rx);
    assert!(deathmatch::event_stop(&mut world));
    assert_eq!(
        announcements(&drain(&mut rx)),
        ["Deathmatch Event: Event was canceled."]
    );
    assert!(world.npcs_with_id(deathmatch::MANAGER).is_empty());
    assert!(
        !world
            .objects
            .get_component::<Player>(&ME)
            .unwrap()
            .registered_on_event
    );
    advance_ticks(&mut world, 601);
    assert!(
        world.events.deathmatch.world_id.is_none(),
        "timers cancelled"
    );
}
