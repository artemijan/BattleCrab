//! Round 12 parity (scripts-handlers batch 8): the NPC bypass handlers, the
//! retail board tabs, the user commands, the daily missions and the
//! punishment handlers.

use super::*;

use crate::game_loop::character::inventory;
use crate::game_loop::client::user_commands;
use crate::game_loop::moderation::punishment;
use data::model::command_channel::CommandChannel;
use data::model::components::player::Observing;
use data::model::party::LootRule;
use data::model::punishment::{PunishmentAffect, PunishmentType};

fn cmd(world: &mut World, client_id: u32, id: i32) {
    user_commands::handle_bypass_user_cmd(world, client_id, &user_cmd_body(id));
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    pkts.iter().filter_map(|p| sysmsg_id(p)).collect()
}

fn htmls(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| decode_npc_html(p)).collect()
}

fn board_pages(pkts: &[Vec<u8>]) -> usize {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SHOW_BOARD)
        .count()
}

// --- User commands -----------------------------------------------------------

/// **`/loc` inside a `RespawnZone` names the restart region**, not the map
/// tile's (`Loc.java` → `getRestartRegionLocId(player, zone HUMAN point)`).
#[test]
fn loc_inside_a_respawn_zone_names_the_restart_region() {
    use data::map_region::{MapRegion, RespawnZone};
    use data::spawn_data::{Territory, ZoneForm};
    let (mut world, ..) = test_world();
    let region = |name: &str, loc_id: i32, tiles: Vec<(i32, i32)>| MapRegion {
        name: name.into(),
        loc_id,
        bbs: 0,
        respawn_points: vec![(0, 0, 0)],
        tiles,
    };
    let zone = RespawnZone {
        name: "test_respawn".into(),
        territory: Territory {
            form: ZoneForm::Cuboid {
                x1: -1000,
                x2: 1000,
                y1: -1000,
                y2: 1000,
            },
            min_z: -5000,
            max_z: 5000,
        },
        race_points: [(data::enums::Race::Human, "zone_town".to_string())]
            .into_iter()
            .collect(),
    };
    world.data.map_region = data::MapRegionData::from_parts(
        vec![
            region("tile_town", 924, vec![(20, 18)]),
            region("zone_town", 1000, vec![]),
        ],
        vec![zone],
    )
    .into();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut out_rx = ingame_player(&mut world, 2, 3002, 5000, 5000, 0);
    drain(&mut rx);
    drain(&mut out_rx);

    cmd(&mut world, 1, 0);
    assert_eq!(sm_ids_of(&drain(&mut rx)), vec![1000], "the zone's region");
    cmd(&mut world, 2, 0);
    assert_eq!(
        sm_ids_of(&drain(&mut out_rx)),
        vec![924],
        "outside the zone, the map tile's"
    );
}

/// **`/unstuck` refuses a jailed player with Java's line, and an observer
/// silently.** Neither starts the escape.
#[test]
fn unstuck_refuses_jailed_players_and_observers() {
    let (mut world, ..) = test_world();
    world.data.skill_data.insert_for_test(Skill {
        id: 2099,
        name: "Escape".into(),
        magic_type: 2,
        hit_time: 300_000,
        ..Default::default()
    });
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .cur_hp = 100.0;
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .jailed = true;
    drain(&mut rx);

    cmd(&mut world, 1, 52);
    let pkts = drain(&mut rx);
    assert_eq!(
        texts(&pkts),
        vec!["You cannot use this function while you are jailed.".to_string()]
    );
    assert!(!world.objects.has_component::<Casting>(&3001));

    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .jailed = false;
    world.objects.add_components(
        &3001,
        Observing {
            return_pos: (0, 0, 0),
        },
    );
    cmd(&mut world, 1, 52);
    assert!(drain(&mut rx).is_empty(), "an observer is refused silently");
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// **At the stock 300 s interval `/unstuck` sends the retail line** ("You are
/// stuck. You will be transported to the nearest village in five min.")
/// before the unmodified cast.
#[test]
fn unstuck_at_the_stock_interval_sends_the_retail_line() {
    let (mut world, ..) = test_world();
    world.cfg.character.unstuck_interval = 300;
    world.data.skill_data.insert_for_test(Skill {
        id: 2099,
        name: "Escape".into(),
        magic_type: 2,
        hit_time: 300_000,
        ..Default::default()
    });
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .cur_hp = 100.0;
    drain(&mut rx);

    cmd(&mut world, 1, 52);
    let pkts = drain(&mut rx);
    assert!(sm_ids_of(&pkts).contains(
        &server_packets::sm_ids::YOU_ARE_STUCK_YOU_WILL_BE_TRANSPORTED_TO_THE_NEAREST_VILLAGE_IN_FIVE_MIN
    ));
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "cast started"
    );
}

/// **`/channelleave` unhooks the party first**: the parties still in the
/// channel hear whose party left, the leaving party does not.
#[test]
fn channel_leave_tells_only_the_parties_that_stay() {
    let (mut world, ..) = test_world();
    let mut rxs: Vec<_> = (0..3u32)
        .map(|i| ingame_player(&mut world, i + 1, 3001 + i as i32, 0, 0, 0))
        .collect();
    let parties: Vec<u32> = (0..3)
        .map(|i| make_party(&mut world, &[3001 + i], LootRule::FindersKeepers))
        .collect();
    let mut channel = CommandChannel::new(3001, parties[0], 1);
    channel.parties.push(parties[1]);
    channel.parties.push(parties[2]);
    world.command_channels.insert(1, channel);
    for rx in &mut rxs {
        drain(rx);
    }

    // The third party's leader leaves.
    cmd(&mut world, 3, 96);

    let left = server_packets::sm_ids::C1_S_PARTY_HAS_LEFT_THE_COMMAND_CHANNEL;
    let leaver = sm_ids_of(&drain(&mut rxs[2]));
    assert!(leaver.contains(&server_packets::sm_ids::YOU_HAVE_QUIT_THE_COMMAND_CHANNEL));
    assert!(!leaver.contains(&left), "the leaving party is already out");
    assert!(sm_ids_of(&drain(&mut rxs[0])).contains(&left));
    assert!(sm_ids_of(&drain(&mut rxs[1])).contains(&left));
}

// --- Punishments -------------------------------------------------------------

/// **A chat ban says "Chat disabled." and its length in hours and minutes;
/// lifting it says "Chat enabled."** (`ChatBanHandler`; Java's "hour's"
/// plural fixed).
#[test]
fn chat_ban_messages_follow_the_handler() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    let expiration = commons::util::now_millis() + 2 * 3_600_000 + 5 * 60_000 + 30_000;
    assert!(punishment::start_punishment(
        &mut world,
        "3001".into(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        expiration,
        "spam".into(),
        "gm".into(),
    ));
    let pkts = drain(&mut rx);
    assert!(sm_ids_of(&pkts).contains(&server_packets::sm_ids::CHAT_DISABLED));
    assert!(
        texts(&pkts).contains(&"You've been chat banned for 2 hours and 5 minutes.".to_string()),
        "got {:?}",
        texts(&pkts)
    );

    assert!(punishment::stop_punishment(
        &mut world,
        "3001",
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
    ));
    let pkts = drain(&mut rx);
    assert!(sm_ids_of(&pkts).contains(&server_packets::sm_ids::CHAT_ENABLED));
    assert!(texts(&pkts).is_empty(), "no plain-text line any more");
}

/// **A jail shows `jail_in.htm` with the reason and who applied it, and the
/// length through `TimeUtil.formatDuration`; the release shows
/// `jail_out.htm`.**
#[test]
fn jail_shows_the_reason_page_and_the_length() {
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut rx = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);
    drain(&mut rx);

    assert!(punishment::jail_character(
        &mut world,
        3001,
        1,
        "botting".into(),
        "GM Bob".into()
    ));
    let pkts = drain(&mut rx);
    let page = htmls(&pkts).pop().expect("jail_in.htm");
    assert!(page.contains("Reason: botting"), "got {page}");
    assert!(page.contains("Applied by: GM Bob"), "got {page}");
    assert!(
        texts(&pkts).contains(&"You've been jailed for 1 minute!".to_string()),
        "got {:?}",
        texts(&pkts)
    );

    assert!(punishment::unjail_character(&mut world, 3001));
    let page = htmls(&drain(&mut rx)).pop().expect("jail_out.htm");
    assert!(page.contains("You're free for now."), "got {page}");
}

/// **An account ban also drops a session still at character select**
/// (`BanHandler`'s ACCOUNT arm: `Disconnection.of(client)` when the client
/// has no player).
#[test]
fn an_account_ban_drops_a_lobby_session() {
    let (mut world, ..) = test_world();
    let (out_tx, _out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        9,
        ClientSession::InLobby(lobby_session(9, out_tx, "mallory", vec![])),
    );
    assert!(punishment::start_punishment(
        &mut world,
        "mallory".into(),
        PunishmentAffect::Account,
        PunishmentType::Ban,
        0,
        "r".into(),
        "gm".into(),
    ));
    assert!(!world.clients.contains_key(&9), "the lobby session is gone");
}

// --- Community board ---------------------------------------------------------

/// **The toolbar's mail and friends tabs reach the board** (Java's
/// `isCommunityBoardCommand` is a prefix test over every board's commands,
/// not just `_bbs*`), and each remembers its own title for `bbs_add_fav`.
#[test]
fn the_mail_and_friends_tabs_reach_the_board() {
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.community_board.enabled = true;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);

    for (command, title) in [
        ("_maillist", "Mail Command"),
        ("_friendlist", "Friends List"),
        ("_friendblocklist", "Ignore list"),
    ] {
        handle_request_bypass_to_server(&mut world, 1, &bypass_body(command));
        assert_eq!(board_pages(&drain(&mut rx)), 3, "{command} serves a page");
        assert_eq!(
            world.cb_last_bypass.get(&3001),
            Some(&(title.to_string(), command.to_string()))
        );
    }
}

// --- NPC bypasses ------------------------------------------------------------

/// **The tutorial window runs any target-less bypass handler**, and a bare
/// `tutorial_close` bypass closes it (`BypassHandler.getHandler(..)
/// .onCommand(.., null)`).
#[test]
fn tutorial_buttons_reach_the_targetless_handlers() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    crate::game_loop::helpers::send_to_client(
        &world,
        1,
        server_packets::tutorial_show_html(
            "<a action=\"bypass -h player_help zz_missing.htm\">Help</a>",
        ),
    );
    drain(&mut rx);

    crate::game_loop::quests::handle_tutorial_bypass(
        &mut world,
        1,
        "player_help zz_missing.htm",
        true,
    );
    let page = htmls(&drain(&mut rx)).pop().expect("the help page");
    assert!(
        page.contains("My Text is missing:<br>data/html/help/zz_missing.htm"),
        "setFile's missing-page text, got {page}"
    );

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("tutorial_close"));
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::TUTORIAL_CLOSE_HTML
    ));
}

/// **A help link whose item id does not parse sends nothing** (Java's
/// `Integer.parseInt` throws inside the handler's `try`); the same link with
/// a number gets its page.
#[test]
fn a_help_link_with_a_bad_item_id_sends_nothing() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("player_help 1.htm#x"));
    assert!(htmls(&drain(&mut rx)).is_empty());
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("player_help 1.htm#7"));
    assert_eq!(htmls(&drain(&mut rx)).len(), 1);
}

fn drop_mob_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    world.data.item_data = dist::items_owned();
    let mut t = data::npc_data::default_template(30001);
    t.name = "Test Mob".into();
    t.type_name = "Monster".into();
    t.drop_list_death = vec![data::npc_data::DropHolder {
        item_id: 57,
        min: 1,
        max: 1,
        chance: 50.0,
        lucky: false,
    }];
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    (world, rx)
}

/// **The drop-list scope is Java's `DropType` name**: case-sensitive, LUCKY
/// reads the death drops, and a kind the NPC has no list of draws nothing.
#[test]
fn the_drop_list_scope_is_the_drop_type_name() {
    let (mut world, mut rx) = drop_mob_world();
    let mut view = |world: &mut World, tail: &str| {
        handle_request_bypass_to_server(
            world,
            1,
            &bypass_body(&format!("NpcViewMod dropList {tail}")),
        );
        board_pages(&drain(&mut rx)) > 0
    };
    assert!(view(&mut world, &format!("DROP {NPC_OID}")));
    assert!(view(&mut world, &format!("LUCKY {NPC_OID}")));
    assert!(
        !view(&mut world, &format!("drop {NPC_OID}")),
        "case-sensitive"
    );
    assert!(
        !view(&mut world, &format!("SPOIL {NPC_OID}")),
        "no spoil list"
    );
    assert!(!view(&mut world, &format!("DROP {NPC_OID} x")), "bad page");
}

/// **`NpcViewMod view <id>` with an id that does not parse returns** rather
/// than falling back to the current target.
#[test]
fn npc_view_with_a_bad_id_does_not_fall_back_to_the_target() {
    let (mut world, mut rx) = drop_mob_world();
    world.objects.add_components(
        &3001,
        data::model::components::combat::TargetRef(Some(NPC_OID)),
    );
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("NpcViewMod view abc"));
    assert!(htmls(&drain(&mut rx)).is_empty());
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("NpcViewMod view"));
    assert_eq!(htmls(&drain(&mut rx)).len(), 1, "no argument: the target");
}

/// **A Broadcasting Tower seat is charged through `reduceAdena`** — "80 Adena
/// disappeared" — and a player registered for an event hears Java's line.
#[test]
fn a_tower_seat_is_charged_with_its_message() {
    const TOWER_OID: i32 = 5301;
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4900_0000..0x4900_0200;
    let mut t = data::npc_data::default_template(31031);
    t.type_name = "BroadcastingTower".into();
    world.data.npc_data.insert_for_test(t);
    add_test_npc(
        &mut world,
        TOWER_OID,
        31031,
        "BroadcastingTower",
        70,
        0,
        0,
        0,
    );
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 3001, 57, 1000).unwrap();
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .registered_on_event = true;
    drain(&mut rx);

    let observe = |world: &mut World| {
        handle_request_bypass_to_server(
            world,
            1,
            &bypass_body(&format!("npc_{TOWER_OID}_observe 18")),
        );
    };
    observe(&mut world);
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Cannot use while registered on an event.".to_string()]
    );

    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .registered_on_event = false;
    observe(&mut world);
    let pkts = drain(&mut rx);
    assert!(
        pkts.contains(&server_packets::system_message_with(
            server_packets::sm_ids::S1_ADENA_DISAPPEARED,
            &[server_packets::SmParam::Long(80)],
        )),
        "80 Adena disappeared"
    );
    assert_eq!(adena_of(&world, 3001), 920);
    assert!(world.objects.has_component::<Observing>(&3001));
}
