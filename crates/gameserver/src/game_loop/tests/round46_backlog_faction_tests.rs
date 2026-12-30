//! Round 46 backlog, "faction" slice: the rest of the Good-vs-Evil custom
//! (`Custom/FactionSystem.ini`, `EnableFactionSystem = False` on the dist) —
//! the PvP legs, the kill check, the base respawn, the chat split, Unstuck,
//! the login colours and balance, the starting point and the faction manager.
//! Each test runs the system off first: nothing changes on the dist.
//! Deterministic: the one roll (the scrambled general chat) comes from a
//! seeded world rng and is asserted only on what it keeps.

use super::*;
use crate::game_loop::character::good_evil;
use crate::game_loop::combat::pvp;
use crate::game_loop::social::chat;
use data::enums::ChatType;
use data::model::Player;

const GOOD: i32 = 4601;
const EVIL: i32 = 4602;
const GOOD2: i32 = 4603;
const MANAGER_OID: i32 = NPC_OID + 4_600;

fn set_side(world: &mut World, oid: i32, good: bool, evil: bool) {
    let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
    p.is_good = good;
    p.is_evil = evil;
}

fn player(world: &World, oid: i32) -> &Player {
    world.objects.get_component::<Player>(&oid).unwrap()
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

/// A good and an evil player side by side (`cast_test_world`, no zones).
fn two_sides() -> World {
    let (mut world, _db, _l) = cast_test_world();
    let _g = ingame_caster(&mut world, 1, GOOD, 0, 0);
    let _e = ingame_caster(&mut world, 2, EVIL, 50, 0);
    set_side(&mut world, GOOD, true, false);
    set_side(&mut world, EVIL, false, true);
    world
}

/// `Player.isAutoAttackable`'s faction leg and `updatePvPStatus(target)`'s:
/// with the system on, the other side is open to a plain attack and hitting
/// it raises no flag. Off (the dist), a clean player is closed and hitting
/// them flags the attacker.
#[test]
fn the_other_side_is_open_and_raises_no_flag() {
    for enabled in [false, true] {
        let mut world = two_sides();
        world.cfg.custom_misc.faction_system_enabled = enabled;
        assert_eq!(
            pvp::is_player_auto_attackable(&world, GOOD, EVIL),
            enabled,
            "on: the other side is open"
        );
        pvp::update_pvp_status_target(&mut world, GOOD, EVIL);
        assert_eq!(
            pvp::flag_of(&world, GOOD) > 0,
            !enabled,
            "on: no flag for fighting the other side"
        );
    }
    // The same side stays closed and flags, system on.
    let mut world = two_sides();
    world.cfg.custom_misc.faction_system_enabled = true;
    set_side(&mut world, EVIL, true, false);
    assert!(!pvp::is_player_auto_attackable(&world, GOOD, EVIL));
    pvp::update_pvp_status_target(&mut world, GOOD, EVIL);
    assert!(pvp::flag_of(&world, GOOD) > 0);
}

/// `onPlayerKill`'s faction branch: only a kill on one's own side costs karma
/// and counts as a PK. Off, every unflagged kill does.
#[test]
fn only_a_kill_on_ones_own_side_is_a_pk() {
    let outcome = |enabled: bool, same: bool| {
        let mut world = two_sides();
        world.cfg.custom_misc.faction_system_enabled = enabled;
        if same {
            set_side(&mut world, EVIL, true, false);
        }
        pvp::on_kill_update_pvp_reputation(&mut world, GOOD, EVIL);
        let p = player(&world, GOOD);
        (p.reputation < 0, p.pk_kills)
    };
    assert_eq!(outcome(false, false), (true, 1), "off: a PK");
    assert_eq!(
        outcome(true, false),
        (false, 0),
        "on: the other side is fair"
    );
    assert_eq!(outcome(true, true), (true, 1), "on: one's own side is a PK");
}

/// `updatePvpTitleAndColor` stands down while the system is on: the sides
/// wear their own colours.
#[test]
fn the_pvp_title_ladder_stands_down_for_the_sides() {
    for enabled in [false, true] {
        let mut world = two_sides();
        world.cfg.pvp_title_color.enabled = true;
        // The test config ships no rungs; give the ladder one so the off case
        // really sets a title.
        world.cfg.pvp_title_color.ranks = vec![data::config::custom_pvp::PvpRank {
            kills: 1,
            color: 0x00FF00,
            title: "Fighter".to_string(),
        }];
        world.cfg.custom_misc.faction_system_enabled = enabled;
        world
            .objects
            .get_component_mut::<Player>(&GOOD)
            .unwrap()
            .pvp_kills = 100_000;
        pvp::update_pvp_title_and_color(&mut world, GOOD, false);
        assert_eq!(
            player(&world, GOOD).title.contains('®'),
            !enabled,
            "on: no ladder title"
        );
    }
}

/// `getTeleToLocation`'s faction leg: with the system and
/// `RespawnAtFactionBase` on, a player of a side respawns at its base.
#[test]
fn a_player_of_a_side_respawns_at_its_base() {
    use crate::game_loop::combat::death::restart::town_location;
    let mut world = two_sides();
    let good_base = world.cfg.custom_misc.faction_good_base_location;
    let evil_base = world.cfg.custom_misc.faction_evil_base_location;
    assert_ne!(town_location(&world, GOOD, 0), Some(good_base), "off");
    world.cfg.custom_misc.faction_system_enabled = true;
    assert_eq!(town_location(&world, GOOD, 0), Some(good_base));
    assert_eq!(town_location(&world, EVIL, 0), Some(evil_base));
    world.cfg.custom_misc.faction_respawn_at_base = false;
    assert_ne!(town_location(&world, GOOD, 0), Some(good_base), "key off");
}

/// `Unstuck`: a player on no side is refused while the system is on.
#[test]
fn unstuck_refuses_a_neutral_player() {
    const NEUTRAL: &str = "You cannot use this function while you are neutral.";
    for enabled in [false, true] {
        let (mut world, ..) = test_world();
        let mut rx = ingame_player(&mut world, 1, GOOD, 0, 0, 0);
        world.cfg.custom_misc.faction_system_enabled = enabled;
        drain(&mut rx);
        crate::game_loop::client::user_commands::handle_bypass_user_cmd(
            &mut world,
            1,
            &user_cmd_body(52),
        );
        assert_eq!(texts(&drain(&mut rx)).iter().any(|t| t == NEUTRAL), enabled);
    }
}

/// Three players together: good (speaker), evil, good.
fn three_speakers(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let s = ingame_player(world, 1, GOOD, 0, 0, 0);
    let e = ingame_player(world, 2, EVIL, 100, 0, 0);
    let g = ingame_player(world, 3, GOOD2, 200, 0, 0);
    set_side(world, GOOD, true, false);
    set_side(world, EVIL, false, true);
    set_side(world, GOOD2, true, false);
    (s, e, g)
}

fn said(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .map(|p| parse_creature_say(p).3)
        .collect()
}

/// The chat split (`EnableFactionChat`): shout reaches the speaker's side
/// only, general chat reaches the other side scrambled, a whisper across
/// sides is refused. Off, everyone hears everything.
#[test]
fn the_chat_channels_keep_the_sides_apart() {
    const LINE: &str = "Hello there, friends.";
    for enabled in [false, true] {
        let (mut world, ..) = test_world();
        *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
        let (mut s, mut e, mut g) = three_speakers(&mut world);
        world.cfg.custom_misc.faction_system_enabled = enabled;
        for rx in [&mut s, &mut e, &mut g] {
            drain(rx);
        }

        chat::handle_say2(
            &mut world,
            1,
            &say2_body(LINE, ChatType::Shout.client_id(), None),
        );
        assert_eq!(said(&drain(&mut g)), vec![LINE], "the own side hears");
        assert_eq!(
            said(&drain(&mut e)).len(),
            usize::from(!enabled),
            "on: the other side does not"
        );
        drain(&mut s);

        chat::handle_say2(
            &mut world,
            1,
            &say2_body(LINE, ChatType::General.client_id(), None),
        );
        assert_eq!(said(&drain(&mut g)), vec![LINE]);
        let heard = said(&drain(&mut e));
        assert_eq!(heard.len(), 1);
        if enabled {
            assert_ne!(heard[0], LINE, "scrambled for the other side");
            assert_eq!(heard[0].len(), LINE.len());
            assert_eq!(heard[0].find(", "), LINE.find(", "), "the comma stays");
        } else {
            assert_eq!(heard[0], LINE);
        }
        drain(&mut s);

        chat::handle_say2(
            &mut world,
            1,
            &say2_body("psst", ChatType::Whisper.client_id(), Some("P4602")),
        );
        assert_eq!(said(&drain(&mut e)).len(), usize::from(!enabled));
        assert_eq!(
            texts(&drain(&mut s))
                .iter()
                .any(|t| t == "Player belongs to the opposing faction."),
            enabled
        );
    }
}

/// `EnterWorld`'s faction block: the side's colours and the welcome; nothing
/// for a player of no side or with the system off.
#[test]
fn a_player_of_a_side_logs_in_in_its_colours() {
    let world = two_sides();
    let mut p = player(&world, GOOD).clone();
    let before = (p.name_color, p.title_color);
    good_evil::enter_world_colors(&world, &mut p);
    assert_eq!((p.name_color, p.title_color), before, "off");
    assert_eq!(good_evil::enter_world_greeting(&world, &p), None);

    let mut world = world;
    world.cfg.custom_misc.faction_system_enabled = true;
    good_evil::enter_world_colors(&world, &mut p);
    assert_eq!((p.name_color, p.title_color), (0x00FF00, 0x00FF00));
    assert_eq!(
        good_evil::enter_world_greeting(&world, &p).as_deref(),
        Some("Welcome P4601, you are fighting for the Good faction.")
    );
    let mut e = player(&world, EVIL).clone();
    good_evil::enter_world_colors(&world, &mut e);
    assert_eq!(e.name_color, 0x0000FF);
    p.is_good = false;
    assert_eq!(good_evil::enter_world_greeting(&world, &p), None, "no side");
}

/// `CharacterSelect`'s balance: a character of the side that already has
/// `BalancePlayerExceedLimit` more online stays at the list with
/// `ExceededOnlineLimit.htm`.
#[test]
fn the_crowded_side_waits_at_the_character_list() {
    for enabled in [false, true] {
        let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
        world.data.root = data::DIST_GAME.to_string();
        world.cfg.custom_misc.faction_system_enabled = enabled;
        // 0 + 0 >= 0: the good side is already "full".
        world.cfg.custom_misc.faction_balance_player_exceed_limit = 0;
        let mut chr = dummy_char(555, "Hero");
        chr.faction = 1;
        let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
        world.clients.insert(
            1,
            ClientSession::InLobby(lobby_session(1, out_tx, "bob", vec![chr])),
        );
        select_unchanged(&mut world, 1, 0);
        let pages: Vec<String> = drain(&mut out_rx)
            .iter()
            .filter_map(|p| decode_npc_html(p))
            .collect();
        assert_eq!(
            matches!(world.clients.get(&1), Some(ClientSession::InLobby(_))),
            enabled,
            "on: refused"
        );
        assert_eq!(
            pages
                .iter()
                .any(|h| h.contains("more Good than Evil players online")),
            enabled
        );
    }
}

/// `initNewChar`: with the system on every new character starts at
/// `StartingLocation`.
#[test]
fn a_new_character_starts_at_the_faction_start() {
    use crate::game_loop::client::lobby::create::handle_character_create;
    for enabled in [false, true] {
        let (mut world, mut db, _link) = combat_test_world();
        world.cfg.custom_misc.faction_system_enabled = enabled;
        let (out, _rx) = tokio::sync::mpsc::unbounded_channel();
        world.clients.insert(
            9,
            ClientSession::InLobby(lobby_session(9, out, "acct", vec![])),
        );
        while db.try_recv().is_ok() {}
        handle_character_create(&mut world, 9, &character_create_body("Newbie", 0));
        let data = std::iter::from_fn(|| db.try_recv().ok())
            .find_map(|cmd| match cmd {
                db::DbCommand::CreateCharacter { data, .. } => Some(data),
                _ => None,
            })
            .expect("created");
        assert_eq!(
            (data.x, data.y, data.z) == (85332, 16199, -1252),
            enabled,
            "on: the faction start"
        );
    }
}

/// The faction manager next to a player, with only the manager script.
fn manager_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    world.quests = std::sync::Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        std::sync::Arc::new(crate::scripts::custom::faction_system::FactionSystem),
    ]));
    let mut rx = ingame_player(&mut world, 1, GOOD, 0, 0, 0);
    let _e = ingame_player(&mut world, 2, EVIL, 300, 0, 0);
    register_npc(&mut world, 500, "Folk", 80);
    add_test_npc(&mut world, MANAGER_OID, 500, "Folk", 80, 50, 0, 0);
    drain(&mut rx);
    (world, rx)
}

/// The manager's page names the player and both sides; choosing Good sets
/// the side, its colours and title, sends the player to the good base, and is
/// stored with the character (`characters.faction` 1).
#[test]
fn the_faction_manager_sets_the_side_and_it_is_stored() {
    let (mut world, mut rx) = manager_world();
    {
        let cfg = &mut world.cfg.custom_misc;
        cfg.faction_good_team_name = "Dawn".into();
        cfg.faction_evil_team_name = "Dusk".into();
        cfg.faction_good_name_color = 0x123456;
        cfg.faction_good_base_location = (1_200, 3_400, 0);
    }
    crate::game_loop::quests::notify_first_talk(&mut world, 1, GOOD, MANAGER_OID, 500);
    let page = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("manager page");
    assert!(page.contains("What will your destiny be P4601?"), "{page}");
    assert!(page.contains("I choose Dawn!") && page.contains("I choose Dusk!"));

    // The balance is a key of its own: off here, so an empty server lets
    // anyone in.
    world.cfg.custom_misc.faction_balance_online_players = false;
    crate::game_loop::quests::dispatch::process_quest_event(
        &mut world,
        1,
        GOOD,
        MANAGER_OID,
        "FactionSystem",
        "selectGoodFaction",
    );
    let p = player(&world, GOOD);
    assert!(p.is_good && !p.is_evil);
    assert_eq!((p.name_color, p.title_color), (0x123456, 0x123456));
    assert_eq!(p.title, "Dawn");
    let (x, y, _) = crate::game_loop::space::position::pos_of(&world, GOOD).unwrap();
    assert_eq!((x, y), (1_200, 3_400), "sent to the good base");
    assert!(
        texts(&drain(&mut rx))
            .iter()
            .any(|t| t == "You are now fighting for the Dawn faction."),
    );
    let pos = *world
        .objects
        .get_component::<data::model::components::space::Position>(&GOOD)
        .unwrap();
    let vitals = *world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&GOOD)
        .unwrap();
    let pvitals = *world
        .objects
        .get_component::<data::model::components::stats::PlayerVitals>(&GOOD)
        .unwrap();
    let snapshot = db::PlayerSnapshot::of(player(&world, GOOD), &pos, &vitals, &pvitals);
    assert_eq!(snapshot.faction, 1, "written back as good");
}

/// `BalanceOnlinePlayers`: the manager turns a player away from the side with
/// `BalancePlayerExceedLimit` more online, with `onlinelimit.html`.
#[test]
fn the_faction_manager_turns_away_from_the_crowded_side() {
    let (mut world, mut rx) = manager_world();
    set_side(&mut world, EVIL, true, false);
    world.cfg.custom_misc.faction_balance_player_exceed_limit = 1;
    // One good online, no evil: 1 >= 0 + 1.
    crate::game_loop::quests::dispatch::process_quest_event(
        &mut world,
        1,
        GOOD,
        MANAGER_OID,
        "FactionSystem",
        "selectGoodFaction",
    );
    let page = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("refusal page");
    assert!(
        page.contains("more Good than Evil players online"),
        "{page}"
    );
    assert!(!player(&world, GOOD).is_good, "no side taken");
    // The other side is open.
    crate::game_loop::quests::dispatch::process_quest_event(
        &mut world,
        1,
        GOOD,
        MANAGER_OID,
        "FactionSystem",
        "selectEvilFaction",
    );
    assert!(player(&world, GOOD).is_evil);
}

/// The online counts follow the live sides: a player who switches at the
/// manager counts on the new side only (**J, fixed**: Java's maps kept them
/// on both).
#[test]
fn a_side_switcher_counts_once() {
    let (mut world, _rx) = manager_world();
    world.cfg.custom_misc.faction_balance_online_players = false;
    set_side(&mut world, GOOD, false, true);
    assert_eq!(good_evil::online_counts(&world), (0, 1));
    good_evil::choose(&mut world, GOOD, true);
    assert_eq!(good_evil::online_counts(&world), (1, 0));
}

/// The manager is spawned at boot only with the system on.
#[test]
fn the_manager_is_spawned_only_with_the_system_on() {
    for enabled in [false, true] {
        let (mut world, ..) = test_world();
        register_npc(&mut world, 500, "Folk", 80);
        world.cfg.custom_misc.faction_system_enabled = enabled;
        crate::scripts::custom::faction_system::spawn_at_boot(&mut world);
        assert_eq!(!world.npcs_with_id(500).is_empty(), enabled);
    }
}
