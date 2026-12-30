//! `ai/others` slice 1 — the `multisell` NPC bypass and the Mammons.

use super::*;
use crate::game_loop::character::inventory;

use crate::game_loop::npc::area::{
    self, BLACKSMITH_OF_MAMMON, MERCHANT_OF_MAMMON, PRIEST_OF_MAMMON,
};
use data::model::components::commerce::ActiveMultisell;
use data::zone_data::ZoneData;

const DIST: &str = data::DIST_GAME;

/// The Blacksmith of Mammon's first exchange list — `<npcs><npc>31126</npc>`,
/// i.e. openable *only* from him.
const BLACKSMITH_LIST: i32 = 31126001;

/// The list is npc-restricted: `bypass -h npc_<oid>_multisell 31126001` opens
/// it on the Blacksmith of Mammon, as the bypass passes the NPC through to
/// `separateAndSend`; the wrong NPC is refused (Java's
/// `!isNpcAllowed(npc.getId())`), and so is the npc-less community-board
/// path.
#[test]
fn an_npc_restricted_list_opens_only_from_its_npc() {
    for (npc, opens) in [
        (Some(BLACKSMITH_OF_MAMMON), true),
        (Some(MERCHANT_OF_MAMMON), false),
        (None, false),
    ] {
        let (mut world, ..) = test_world();
        load_real_multisell_data(&mut world, DIST);
        let mut rx = ingame_player(&mut world, 1, 8801, 60, 0, 0);
        drain(&mut rx);

        if let Some(npc_id) = npc {
            add_test_npc(&mut world, NPC_OID, npc_id, "Merchant", 70, 100, 0, 0);
            let command = format!("npc_{NPC_OID}_multisell {BLACKSMITH_LIST}");
            bypass(&mut world, 1, &command);
        } else {
            crate::game_loop::commerce::multisell::separate_and_send(
                &mut world,
                1,
                8801,
                None,
                BLACKSMITH_LIST,
                false,
            );
        }

        assert_eq!(
            has_opcode(&drain(&mut rx), server_packets::opcodes::MULTI_SELL_LIST),
            opens,
            "{npc:?}: the MultiSellList window"
        );
        // Recorded for the follow-up `MultiSellChoose`.
        let open = world.objects.get_component::<ActiveMultisell>(&8801);
        assert_eq!(
            open.map(|a| a.list_id),
            opens.then_some(BLACKSMITH_LIST),
            "{npc:?}: the list recorded as open"
        );
    }
}

fn register_mammon_templates(world: &mut World) {
    for npc_id in [MERCHANT_OF_MAMMON, BLACKSMITH_OF_MAMMON, PRIEST_OF_MAMMON] {
        register_npc_kind(world, npc_id, "Merchant");
    }
}

/// Boot places one of each Mammon, all in the same town, and the hourly beat
/// moves the three together instead of piling up copies (Java deletes
/// `_mammons` first).
#[test]
fn mammons_spawn_together_and_move_without_duplicating() {
    let (mut world, _db, _l) = combat_test_world();
    register_mammon_templates(&mut world);

    world.force_roll(2); // Rune
    area::spawn_at_boot(&mut world);
    for npc_id in [MERCHANT_OF_MAMMON, BLACKSMITH_OF_MAMMON, PRIEST_OF_MAMMON] {
        let at = insert_positions_for(&mut world, npc_id);
        assert_eq!(at.len(), 1, "exactly one {npc_id} after boot");
        assert!((42_700..42_900).contains(&at[0].0), "{npc_id} is in Rune");
    }

    for town in [0, 1, 0] {
        world.force_roll(town);
        area::respawn_mammons(&mut world);
        for npc_id in [MERCHANT_OF_MAMMON, BLACKSMITH_OF_MAMMON, PRIEST_OF_MAMMON] {
            let at = insert_positions_for(&mut world, npc_id);
            assert_eq!(at.len(), 1, "the move never duplicates {npc_id}");
            let x = if town == 0 {
                146_800..146_900
            } else {
                81_200..81_300
            };
            assert!(x.contains(&at[0].0), "{npc_id} moved to town {town}");
        }
    }
}

/// The script deletes the copies it placed (`World.mammon_spawns`), never
/// another NPC with a Mammon's id.
#[test]
fn moving_the_mammons_leaves_other_copies_alone() {
    let (mut world, _db, _l) = combat_test_world();
    register_mammon_templates(&mut world);
    add_test_npc(
        &mut world,
        NPC_OID,
        PRIEST_OF_MAMMON,
        "Merchant",
        70,
        111_385,
        220_888,
        -3536,
    );

    area::spawn_at_boot(&mut world);
    for _ in 0..3 {
        area::respawn_mammons(&mut world);
        assert_eq!(
            insert_positions_for(&mut world, PRIEST_OF_MAMMON).len(),
            2,
            "the other Priest plus exactly one script copy"
        );
    }
    assert!(
        world
            .objects
            .get_component::<model::npc::Npc>(&NPC_OID)
            .is_some(),
        "the other Priest is never the one deleted"
    );
}

/// With `AnnounceMammonSpawn` on, each move announces the Blacksmith's town.
#[test]
fn mammon_spawn_announces_the_town() {
    let (mut world, _db, _l) = combat_test_world();
    register_mammon_templates(&mut world);
    world.data.zone_data = ZoneData::load_from(DIST).into();
    world.castles = vec![castle_row(3, "Giran"), castle_row(5, "Aden")];
    world.cfg.npc.announce_mammon_spawn = true;
    let mut rx = ingame_player(&mut world, 1, 8804, 0, 0, 0);
    drain(&mut rx);

    world.force_roll(1); // Giran
    area::respawn_mammons(&mut world);

    let said: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .collect();
    assert_eq!(said.len(), 1, "one announcement per move");
    assert!(
        contains_utf16(&said[0], "Mammon's has been spawned in Town of Giran."),
        "the line names the Blacksmith's castle"
    );

    world.cfg.npc.announce_mammon_spawn = false;
    area::respawn_mammons(&mut world);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SAY2),
        "AnnounceMammonSpawn=False keeps the move quiet"
    );
}

/// First talk opens `<npcId>.html`, and the Blacksmith's page buttons
/// (`Script Mammons 31126-01.html`) are served; a page Java's `onEvent` does
/// not list is not.
#[test]
fn the_mammons_pages_open() {
    let (mut world, _db, _l) = quest_test_world();
    register_mammon_templates(&mut world);
    add_test_npc(
        &mut world,
        NPC_OID,
        BLACKSMITH_OF_MAMMON,
        "Merchant",
        70,
        100,
        0,
        0,
    );
    let mut rx = ingame_player(&mut world, 1, 8805, 60, 0, 0);
    drain(&mut rx);
    let page = |file: &str| dist_page(&format!("data/scripts/ai/others/Mammons/{file}"), NPC_OID);

    assert_eq!(talk_to_npc(&mut world, 1, &mut rx), page("31126.html"));

    bypass(&mut world, 1, "Script Mammons 31126-01.html");
    assert_eq!(served_html(&mut rx), Some(page("31126-01.html")));

    bypass(&mut world, 1, "Script Mammons 33511.html");
    assert_eq!(served_html(&mut rx), None, "not one of the event's pages");
}

// ---------------------------------------------------------------------------
// Slice 2 — the castle staff
// ---------------------------------------------------------------------------

use data::model::clan::{CS_MERCENARIES, CS_OPEN_DOOR};
use data::model::siege::{Siege, SiegeClanType};

/// Gludio's castle staff, at their real dist spawn points (inside the castle,
/// so `nearest_castle_at` resolves castle 1).
const GLUDIO_BLACKSMITH: i32 = 35098;
const GLUDIO_WAREHOUSE: i32 = 35099;
const GLUDIO_MERC_MANAGER: i32 = 35102;
const GLUDIO_DOORMAN_OUTER: i32 = 35096;
const BLACKSMITH_POS: (i32, i32, i32) = (-17680, 109519, -2656);
const DOORMAN_POS: (i32, i32, i32) = (-18452, 113261, -2750);
const GLUDIO: i32 = 1;

/// A world with the real castle zones + htmls, one castle, and a clan that owns
/// it whose leader is the test player.
fn castle_world(
    npc_id: i32,
    npc_pos: (i32, i32, i32),
) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = quest_test_world();
    world.data.zone_data = ZoneData::load_from(DIST).into();
    world.castles = vec![castle_row(GLUDIO, "Gludio")];
    world.sieges.insert(GLUDIO, Siege::new(GLUDIO));
    add_test_npc(
        &mut world, NPC_OID, npc_id, "Folk", 70, npc_pos.0, npc_pos.1, npc_pos.2,
    );
    (world, db, l)
}

/// The lord of the castle: player 100, whose clan owns Gludio. `own_castle`
/// leaves the player's own `isClanLeader()` as it is.
fn make_castle_lord(world: &mut World) {
    own_castle(world, GLUDIO);
    world.player_mut(100).clan_leader = true;
}

/// Click an NPC (Java's target-then-interact pair) and return the html it sent.
fn talk_to_npc(world: &mut World, client_id: u32, rx: &mut PktRx) -> String {
    handle_action(world, client_id, &action_body(NPC_OID, 0));
    handle_action(world, client_id, &action_body(NPC_OID, 0));
    drain(rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .unwrap_or_default()
}

type PktRx = UnboundedReceiver<bytes::Bytes>;

/// The blacksmith serves the castle's lord and nobody else (Java `hasRights`).
#[test]
fn castle_blacksmith_answers_only_the_castle_lord() {
    let (mut world, _db, _l) = castle_world(GLUDIO_BLACKSMITH, BLACKSMITH_POS);
    let mut rx = ingame_player(
        &mut world,
        1,
        100,
        BLACKSMITH_POS.0 + 40,
        BLACKSMITH_POS.1,
        BLACKSMITH_POS.2,
    );
    drain(&mut rx);

    // A clanless passer-by is turned away.
    let html = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        !html.is_empty() && !html.contains("Script CastleBlacksmith"),
        "the refusal page has no console buttons: {html}"
    );

    // The castle's lord gets the console.
    make_castle_lord(&mut world);
    let html = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        html.contains("Script CastleBlacksmith"),
        "the lord sees the console: {html}"
    );
}

/// The doorman works the gates for the owning clan, refuses everyone else, and
/// freezes while the castle is under siege.
#[test]
fn castle_doorman_opens_the_gates_except_during_a_siege() {
    use data::door_data::DoorOpenMethod;
    let (mut world, _db, _l) = castle_world(GLUDIO_DOORMAN_OUTER, DOORMAN_POS);
    // Gludio's outer gate pair, named by the doorman's template parameters.
    let (door1, door2) = (19_210_001, 19_210_002);
    // Where the gates stand, in Gludio's siege zone: `Castle.openCloseDoor`
    // moves the castle's own doors only.
    for (door, x) in [(door1, -18481), (door2, -18219)] {
        let mut t = test_door(door, DoorOpenMethod::None);
        (t.x, t.y, t.z) = (x, 113_065, -2476);
        crate::game_loop::npc::doors::spawn_door_for_test(&mut world, t);
    }
    {
        let mut t = data::npc_data::default_template(GLUDIO_DOORMAN_OUTER);
        t.type_name = "Folk".into();
        t.ai_params.insert("DoorId1".to_string(), door1.to_string());
        t.ai_params.insert("DoorId2".to_string(), door2.to_string());
        world.data.npc_data.insert_for_test(t);
    }
    let mut rx = ingame_player(
        &mut world,
        1,
        100,
        DOORMAN_POS.0 + 40,
        DOORMAN_POS.1,
        DOORMAN_POS.2,
    );
    drain(&mut rx);

    // Not the owner: the gates stay shut.
    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 1");
    assert!(!world.geo.doors.is_open(door1), "a stranger opens nothing");

    // The owning clan opens both gates.
    make_castle_lord(&mut world);
    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 1");
    assert!(world.geo.doors.is_open(door1), "gate 1 opened");
    assert!(world.geo.doors.is_open(door2), "gate 2 opened");

    // Closing works the same way.
    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 0");
    assert!(!world.geo.doors.is_open(door1), "gate 1 closed");

    // With the siege running the console refuses instead of toggling.
    world.sieges.get_mut(&GLUDIO).unwrap().in_progress = true;
    drain(&mut rx);
    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 1");
    assert!(
        !world.geo.doors.is_open(door1),
        "the gates are frozen during a siege"
    );
}

/// The leader holds every privilege implicitly, but a plain member of the
/// owning clan must be granted the one each console needs.
#[test]
fn a_member_needs_the_privilege_for_a_castle_console() {
    for (npc_id, at, privilege, button) in [
        (
            GLUDIO_DOORMAN_OUTER,
            DOORMAN_POS,
            CS_OPEN_DOOR,
            "manageDoors",
        ),
        (
            GLUDIO_MERC_MANAGER,
            BLACKSMITH_POS,
            CS_MERCENARIES,
            "Script CastleMercenaryManager",
        ),
    ] {
        let (mut world, _db, _l) = castle_world(npc_id, at);
        let mut rx = ingame_player(&mut world, 1, 8812, at.0 + 40, at.1, at.2);
        drain(&mut rx);
        let mut clan = test_clan(78, 9999);
        clan.castle_id = GLUDIO;
        world.clans.insert(78, clan);
        let p = world.player_mut(8812);
        p.clan_id = 78;

        for (privileges, offered) in [(0, false), (privilege, true)] {
            world.player_mut(8812).clan_privs = privileges;
            let html = talk_to_npc(&mut world, 1, &mut rx);
            assert!(!html.is_empty(), "npc {npc_id}: a page either way");
            assert_eq!(
                html.contains(button),
                offered,
                "npc {npc_id}, privileges {privileges}: {html}"
            );
        }
    }
}

/// The mercenary manager's limit page names the castle through the client
/// string `1001000 + residenceId` (Java's `%feud_name%` replacement).
#[test]
fn mercenary_manager_limit_page_names_the_castle() {
    let (mut world, _db, _l) = castle_world(GLUDIO_MERC_MANAGER, BLACKSMITH_POS);
    let mut rx = ingame_player(
        &mut world,
        1,
        100,
        BLACKSMITH_POS.0 + 40,
        BLACKSMITH_POS.1,
        BLACKSMITH_POS.2,
    );
    make_castle_lord(&mut world);
    drain(&mut rx);

    event(&mut world, NPC_OID, "CastleMercenaryManager", "limit");
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("limit page");
    assert!(
        html.contains("1001001"),
        "Gludio's feud name (1001000 + 1): {html}"
    );
    assert!(!html.contains("%feud_name%"), "no leftover placeholder");
}

/// The warehouse keeper hands the castle's lord the Blood Alliances the clan
/// earned defending it — once; the counter is reset with the payout.
#[test]
fn castle_warehouse_pays_out_blood_alliances_once() {
    const BLOOD_ALLIANCE: i32 = 9911;
    let (mut world, mut db, _l) = castle_world(GLUDIO_WAREHOUSE, BLACKSMITH_POS);
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_player(
        &mut world,
        1,
        100,
        BLACKSMITH_POS.0 + 40,
        BLACKSMITH_POS.1,
        BLACKSMITH_POS.2,
    );
    make_castle_lord(&mut world);
    world.clans.get_mut(&500).unwrap().blood_alliance_count = 2;
    drain(&mut rx);
    drain_db(&mut db);

    event(&mut world, NPC_OID, "CastleWarehouse", "Receive");
    assert_eq!(
        inv_count(&world, BLOOD_ALLIANCE),
        2,
        "both Blood Alliances handed over"
    );
    assert_eq!(
        world.clans.get(&500).unwrap().blood_alliance_count,
        0,
        "the clan's counter is spent"
    );

    // A second claim finds nothing left.
    event(&mut world, NPC_OID, "CastleWarehouse", "Receive");
    assert_eq!(inv_count(&world, BLOOD_ALLIANCE), 2, "no second payout");
}

/// `MASS_TELEPORT`: everyone standing in the owner-restart territory is pulled
/// to the inner castle; players outside it are left alone.
#[test]
fn mass_teleport_ousts_only_the_restart_territory() {
    let (mut world, _db, _l) = castle_world(35095, BLACKSMITH_POS);
    let zone_point = (-16700, 109300, -1700); // inside Gludio's restart polygon
    let outside = (-20000, 120000, -2000);
    let spawn = world.data.zone_data.residence_teleport_spawns(GLUDIO)[0];

    let mut rx_in = ingame_player(
        &mut world,
        1,
        8816,
        zone_point.0,
        zone_point.1,
        zone_point.2,
    );
    let mut rx_out = ingame_player(&mut world, 2, 8817, outside.0, outside.1, outside.2);
    drain(&mut rx_in);
    drain(&mut rx_out);

    area::handle_castle_mass_teleport(&mut world, NPC_OID);

    let pos_in = *world.position(8816);
    // `ResidenceTeleportZone.oustAllPlayers`: `teleToLocation(getSpawnLoc(),
    // 200)`, scattered within 200 of the point.
    assert!(
        (pos_in.x - spawn.0).abs() <= 200 && (pos_in.y - spawn.1).abs() <= 200,
        "the player inside the territory was pulled to the oust point"
    );
    let pos_out = *world.position(8817);
    assert_eq!(
        (pos_out.x, pos_out.y),
        (outside.0, outside.1),
        "the player outside it stayed put"
    );
}

/// A castle teleporter only serves the owning clan's defenders **while their
/// siege runs** (Java's `getSiegeState() == 2`).
#[test]
fn castle_teleporter_serves_defenders_during_a_siege() {
    let (mut world, _db, _l) = castle_world(35092, BLACKSMITH_POS);
    let mut rx = ingame_player(
        &mut world,
        1,
        100,
        BLACKSMITH_POS.0 + 40,
        BLACKSMITH_POS.1,
        BLACKSMITH_POS.2,
    );
    make_castle_lord(&mut world);
    drain(&mut rx);

    // Peacetime: the owner still gets the refusal page (no siege state).
    let peace = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        !peace.contains("teleportMe"),
        "no battlefield teleports outside a siege: {peace}"
    );

    // Siege running with the clan registered as the owner-defender.
    {
        let siege = world.sieges.get_mut(&GLUDIO).unwrap();
        siege.in_progress = true;
        siege.add_clan(500, SiegeClanType::Owner);
    }
    // `getSiegeState()` is the player's own flag, stamped on the clan's
    // members when the siege starts (`updatePlayerSiegeStateFlags`).
    world.player_mut(100).siege_state = 2;
    let at_war = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        at_war.contains("teleportMe"),
        "defenders get the posts: {at_war}"
    );
}

// ---------------------------------------------------------------------------
// Slice 3 — the small combat behaviours
// ---------------------------------------------------------------------------

use crate::game_loop::quests;

/// An Ol Mahum Transcender sheds into its next stage on the chance roll, and
/// the new form is already hating whoever was hitting the old one. A failed
/// roll changes nothing — the morph is a chance, not a threshold.
#[test]
fn a_wounded_mob_may_polymorph_into_its_next_form() {
    const TRANSCENDER_1: i32 = 21261;
    const TRANSCENDER_2: i32 = 21262;
    // A 20% chance: a roll of 20 misses. The bark group rolls next.
    for (rolls, morphs) in [(vec![19, 0], true), (vec![20], false)] {
        let (mut world, _db, _l) = combat_test_world();
        register_npc_kind(&mut world, TRANSCENDER_2, "Monster");
        add_test_npc(&mut world, NPC_OID, TRANSCENDER_1, "Monster", 40, 100, 0, 0);
        let _rx = ingame_player(&mut world, 1, 8830, 60, 0, 0);

        world.force_rolls(rolls);
        quests::notify_attack(&mut world, 8830, NPC_OID, TRANSCENDER_1, None, false, 1.0);

        let stand = [TRANSCENDER_1, TRANSCENDER_2].map(|id| npc_count(&mut world, id));
        assert_eq!(stand, if morphs { [0, 1] } else { [1, 0] });
        if morphs {
            let new = npcs_of(&mut world, TRANSCENDER_2)[0];
            assert!(
                world.comp::<AggroList>(new).0.contains_key(&8830),
                "the new form is set on the attacker"
            );
        }
    }
}

/// The Timak leader calls in one private per successful roll, and stops at
/// three (Java's `countSpawnedMinions() < 3`) until one of them falls.
#[test]
fn timak_leader_calls_privates_one_at_a_time() {
    const LEADER: i32 = 20767;
    /// One more kind than may stand at once.
    const PRIVATES: [i32; 4] = [20768, 20769, 20770, 20771];
    let (mut world, _db, _l) = combat_test_world();
    let mut t = data::npc_data::default_template(LEADER);
    t.type_name = "Monster".into();
    t.ai_params
        .insert("SummonPrivateRate".to_string(), "100".to_string());
    for npc_id in PRIVATES {
        t.minions.push(data::npc_data::MinionHolder {
            npc_id,
            count: 1,
            group: "Privates".to_string(),
        });
        register_npc_kind(&mut world, npc_id, "Monster");
    }
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, LEADER, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 8833, 60, 0, 0);
    // Rate 100 always passes; the second roll picks the bark.
    let swing = |world: &mut World| {
        world.clear_forced_rolls();
        world.force_rolls([0, 0]);
        quests::notify_attack(world, 8833, NPC_OID, LEADER, None, false, 1.0);
        PRIVATES.map(|npc_id| npc_count(world, npc_id))
    };

    assert_eq!(swing(&mut world), [1, 0, 0, 0], "one, not the whole group");
    assert_eq!(swing(&mut world), [1, 1, 0, 0], "the next swing, the next");
    assert_eq!(swing(&mut world), [1, 1, 1, 0]);
    assert_eq!(swing(&mut world), [1, 1, 1, 0], "three is the limit");

    // One falls (its corpse still counts below): there is room again, and the
    // first kind not standing is the fallen one's.
    let fallen = npcs_of(&mut world, PRIVATES[0])[0];
    mark_dead(&mut world, fallen);
    assert_eq!(swing(&mut world), [2, 1, 1, 0], "its place is taken");
}

/// A Grey Elpy runs directly away from whoever hit it, roughly 500 units, and
/// commits to the walk (`MOVE_TO`) so the AI doesn't drag it back.
#[test]
fn an_elpy_flees_from_its_attacker() {
    const ELPY: i32 = 22228;
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, ELPY, "Monster", 20, 100, 0, 0);
    // The attacker stands to the west, so the mob should run east.
    let _rx = ingame_player(&mut world, 1, 8834, -100, 0, 0);

    quests::notify_attack(&mut world, 8834, NPC_OID, ELPY, None, false, 1.0);

    let intention = world
        .objects
        .get_component::<NpcAi>(&NPC_OID)
        .map(|ai| ai.intention);
    assert_eq!(
        intention,
        Some(NpcIntention::MoveTo),
        "the mob commits to the flight"
    );
    let dest = world
        .objects
        .get_component::<Movement>(&NPC_OID)
        .map(|m| (m.0.dest_x, m.0.dest_y));
    let (dx, _dy) = dest.expect("the mob is walking somewhere");
    assert!(
        dx > 100,
        "it ran away from the attacker, not towards them: {dest:?}"
    );
}

/// Felling a fairy tree from close up releases 20 guardians — on top of the
/// 20 that quest 421 (`Little Wing's Big Adventure`) swarms the killer with,
/// since Java registers **both** scripts on the same kill and this port now
/// does too. Beyond 1500 units neither reacts.
#[test]
fn a_fairy_tree_felled_close_up_releases_its_guardians() {
    const SOUL_GUARDIAN: i32 = 27189;
    for (tree, killer_x, guardians) in [(27185, 100, 40), (27186, 100, 40), (27186, 2000, 0)] {
        let (mut world, _db, _l) = combat_test_world();
        register_npc_kind(&mut world, SOUL_GUARDIAN, "Monster");
        add_test_npc(&mut world, NPC_OID, tree, "Monster", 40, 0, 0, 0);
        let _rx = ingame_player(&mut world, 1, 8835, killer_x, 0, 0);

        quests::notify_kill(&mut world, 8835, NPC_OID, tree, false);
        assert_eq!(
            npc_count(&mut world, SOUL_GUARDIAN),
            guardians,
            "tree {tree}, felled from {killer_x}"
        );
    }
}

/// A fairy tree is rooted where it stands (Java `setImmobilized(true)` +
/// `setRandomWalking(false)`).
#[test]
fn a_fairy_tree_is_immobile() {
    const FAIRY_TREE: i32 = 27187;
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, FAIRY_TREE, "Monster");
    let oid =
        game_loop::npc::spawn::spawn_npc_at(&mut world, FAIRY_TREE, 0, 0, 0, 0).expect("spawned");
    assert!(
        abnormal::is_movement_disabled(&world, oid),
        "the tree cannot move"
    );
}

/// The siege Headquarters is exempt from lethal blows: its script marks it at
/// its spawn, and the `Lethal` effect honours the mark. Both NPCs are
/// `Monster`s here, whose HP a lethal takes, so only the mark tells them
/// apart.
#[test]
fn the_siege_headquarters_ignores_a_lethal_blow() {
    const HEADQUARTERS: i32 = 35062;
    const ORDINARY: i32 = 35999;
    const ATTACKER: i32 = 8840;
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ATTACKER, 0, 0);
    let lethal = Skill {
        id: 9820,
        level: 1,
        magic_level: 99,
        operate_type: data::model::skill::target::OperateType::Active,
        effects: vec![data::model::skill::effects::SkillEffect::Lethal {
            full_lethal: 100.0,
            half_lethal: 0.0,
        }],
        ..Default::default()
    };

    for (npc_id, struck) in [(ORDINARY, true), (HEADQUARTERS, false)] {
        register_npc_hp(&mut world, npc_id, "Monster", 80, 1_000.0);
        let oid =
            game_loop::npc::spawn::spawn_npc_at(&mut world, npc_id, 50, 0, 0, 0).expect("spawned");
        let before = hp(&world, oid);
        assert!(before > 1.0);
        drain(&mut rx);

        effects::apply_skill_effects(&mut world, ATTACKER, oid, &lethal);

        let left = if struck { 1.0 } else { before };
        assert_eq!(hp(&world, oid), left, "npc {npc_id}");
        assert_eq!(
            has_sm(
                &drain(&mut rx),
                server_packets::sm_ids::HIT_WITH_LETHAL_STRIKE
            ),
            struck,
            "npc {npc_id}: the attacker hears of the strike"
        );
    }
}

// ---------------------------------------------------------------------------
// Slice 4 — day/night spawn groups + NoRandomActivity
// ---------------------------------------------------------------------------

use crate::game_loop;
use crate::game_loop::npc::spawn_scripts;

/// Moments of the in-game clock (a game minute is 10 s; night is before
/// 6:00): midnight, and 6:00 sharp.
const IN_GAME_NIGHT: i64 = 0;
const IN_GAME_DAY: i64 = 360 * 10_000;

/// The phase swap: exactly one half stands at a time, and a transition
/// replaces it rather than stacking.
#[test]
fn only_the_in_phase_half_of_a_day_night_template_stands() {
    const DAY_MOB: i32 = 24052;
    const NIGHT_MOB: i32 = 24055;
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, DAY_MOB, "Monster");
    register_npc_kind(&mut world, NIGHT_MOB, "Monster");
    world
        .data
        .spawn_data
        .spawns
        .push(day_night_test_template(DAY_MOB, NIGHT_MOB));

    // Nightfall: the night half spawns, the day half is absent.
    spawn_scripts::on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 1, "night mob is out");
    assert_eq!(npc_count(&mut world, DAY_MOB), 0, "day mob is not");

    // Daybreak: they trade places — no stacking.
    spawn_scripts::on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, DAY_MOB), 1, "day mob took over");
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 0, "night mob went away");

    // And back again, still one apiece.
    spawn_scripts::on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 1);
    assert_eq!(npc_count(&mut world, DAY_MOB), 0);
}

/// F20: Salvation's phase groups mostly spawn by default, so the boot pass
/// has already placed them when the script activates. Java's activation then
/// spawns the in-phase group a second time and leaves the other standing until
/// the first transition; the port ends boot with exactly the in-phase half.
#[test]
fn boot_activation_keeps_one_in_phase_half_of_default_groups() {
    const DAY_MOB: i32 = 24052;
    const NIGHT_MOB: i32 = 24055;
    for (now, stays, goes) in [
        (IN_GAME_DAY, DAY_MOB, NIGHT_MOB),
        (IN_GAME_NIGHT, NIGHT_MOB, DAY_MOB),
    ] {
        let (mut world, _db, _l) = combat_test_world();
        world.forced_now_millis = Some(now);
        register_npc_kind(&mut world, DAY_MOB, "Monster");
        register_npc_kind(&mut world, NIGHT_MOB, "Monster");
        let mut template = day_night_test_template(DAY_MOB, NIGHT_MOB);
        for g in &mut template.groups {
            g.spawn_by_default = true;
        }
        world.data.spawn_data.spawns = vec![template];

        crate::game_loop::npc::spawn::spawn_all(&mut world);
        assert_eq!(
            npc_count(&mut world, DAY_MOB) + npc_count(&mut world, NIGHT_MOB),
            2
        );
        spawn_scripts::activate_at_boot(&mut world);

        assert_eq!(npc_count(&mut world, stays), 1, "the in-phase half, once");
        assert_eq!(npc_count(&mut world, goes), 0, "the other half is gone");
    }
}

/// **A phase change under a live player has to be visible.** Placing an NPC
/// and telling the people standing there about it are two steps (Java's
/// `Spawn.doSpawn` does both); the boot pass skips the second because there is
/// no audience yet, and the phase swap used to inherit that — so nightfall put
/// the night mobs in the world and the player saw an empty field until they
/// walked out of the region and back. (GitHub #1's sibling: the same hole the
/// `//respawnall` report found.)
#[test]
fn a_phase_change_shows_the_new_half_to_players_already_there() {
    const DAY_MOB: i32 = 24052;
    const NIGHT_MOB: i32 = 24055;
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, DAY_MOB, "Monster");
    register_npc_kind(&mut world, NIGHT_MOB, "Monster");
    world
        .data
        .spawn_data
        .spawns
        .push(day_night_test_template(DAY_MOB, NIGHT_MOB));

    // A player standing where the template spawns (100, 100).
    let mut rx = ingame_caster(&mut world, 1, 3001, 100, 100);
    drain(&mut rx);

    spawn_scripts::on_day_night_change(&mut world, true);

    let npc_infos = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::NPC_INFO)
        .count();
    assert!(
        npc_infos >= 1,
        "the night mob announced itself to the player already standing there"
    );
}

/// The boot pass leaves both halves alone — before this slice it placed *both*,
/// so every day/night map stood with a double population.
#[test]
fn the_boot_pass_skips_groups_a_script_owns() {
    const DAY_MOB: i32 = 24052;
    const NIGHT_MOB: i32 = 24055;
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, DAY_MOB, "Monster");
    register_npc_kind(&mut world, NIGHT_MOB, "Monster");
    world
        .data
        .spawn_data
        .spawns
        .push(day_night_test_template(DAY_MOB, NIGHT_MOB));

    game_loop::npc::spawn::spawn_all(&mut world);

    assert_eq!(npc_count(&mut world, DAY_MOB), 0, "day half waits");
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 0, "night half waits");
}

/// A mob killed just before its phase ended does not climb back out during the
/// other half: the scheduled respawn is refused while out of phase.
#[test]
fn an_out_of_phase_respawn_is_refused() {
    const DAY_MOB: i32 = 24052;
    const NIGHT_MOB: i32 = 24055;
    for (now, back) in [(IN_GAME_DAY, [1, 0]), (IN_GAME_NIGHT, [0, 1])] {
        let (mut world, _db, _l) = combat_test_world();
        world.forced_now_millis = Some(now);
        register_npc_kind(&mut world, DAY_MOB, "Monster");
        register_npc_kind(&mut world, NIGHT_MOB, "Monster");
        world.data.spawn_data.spawns = vec![day_night_test_template(DAY_MOB, NIGHT_MOB)];

        // Both halves' respawns come due: group 0 is the day's, 1 the night's.
        for group in [0, 1] {
            crate::game_loop::npc::death::handle_npc_respawn(&mut world, 0, group, 0, None);
        }

        assert_eq!(
            [DAY_MOB, NIGHT_MOB].map(|npc_id| npc_count(&mut world, npc_id)),
            back,
            "only the in-phase one respawns (at {now})"
        );
    }
}

/// `NoRandomActivity`: the template's `disableRandomWalk` overrides the NPC
/// template's own flag, per spawned NPC.
#[test]
fn no_random_activity_pins_its_npcs_down() {
    const GUARD: i32 = 22138;
    let (mut world, _db, _l) = combat_test_world();
    {
        let mut t = data::npc_data::default_template(GUARD);
        t.type_name = "Monster".into();
        t.random_walk = true;
        t.random_animation = true;
        world.data.npc_data.insert_for_test(t);
    }
    let mut template = day_night_test_template(GUARD, GUARD);
    template.ai = Some("NoRandomActivity".to_string());
    template
        .parameters
        .insert("disableRandomWalk".to_string(), "true".to_string());
    template.groups[0].spawn_by_default = true;
    world.data.spawn_data.spawns.push(template);
    let template_idx = world.data.spawn_data.spawns.len() - 1;

    let oid = game_loop::npc::spawn::spawn_one(&mut world, template_idx, 0, 0).expect("spawned");
    assert!(
        !spawn_scripts::random_walk_enabled(&world, oid, true),
        "the guard does not wander"
    );
    assert!(
        spawn_scripts::random_animation_enabled(&world, oid, true),
        "animations were not disabled, so the template flag stands"
    );
}

// ---------------------------------------------------------------------------
// Slice 5 — the talk/utility tail
// ---------------------------------------------------------------------------

const ADENA: i32 = 57;

/// The arena attendant charges for the recovery up front and casts it two
/// seconds later; a broke customer gets the refusal and keeps their adena.
#[test]
fn arena_manager_charges_for_cp_recovery() {
    const ARENA_MANAGER: i32 = 31226;
    let (mut world, _db, _l) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, ARENA_MANAGER, "Folk", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 8850, 60, 0, 0);
    drain(&mut rx);

    // Broke: nothing is taken.
    event(&mut world, NPC_OID, "ArenaManager", "CPrecovery");
    assert_eq!(adena_of(&world, 8850), 0, "nothing to take");

    world.data.item_data = dist::items_owned();
    give_item(&mut world, 8850, 990_001, ADENA, 5_000);
    event(&mut world, NPC_OID, "ArenaManager", "CPrecovery");
    assert_eq!(
        adena_of(&world, 8850),
        4_000,
        "1000 adena for the CP recovery"
    );
}

/// The buff package costs 2000 adena. Round 9: it is six trigger casts, so
/// every buff lands; a cast with hit time each would leave only the last
/// (Berserker Spirit) on.
#[test]
fn arena_manager_sells_the_buff_package() {
    const PLAYER: i32 = 8851;
    for manager in [31225, 31226] {
        let (mut world, _db, _l) = quest_test_world();
        world.data.skill_data = dist::skills_owned();
        world.data.item_data = dist::items_owned();
        add_test_npc(&mut world, NPC_OID, manager, "Folk", 70, 100, 0, 0);
        let mut rx = ingame_player(&mut world, 1, PLAYER, 60, 0, 0);
        give_item(&mut world, PLAYER, 990_001, ADENA, 5_000);
        drain(&mut rx);

        event(&mut world, NPC_OID, "ArenaManager", "Buff");
        assert_eq!(adena_of(&world, PLAYER), 3_000, "the package's price");
        let casts = drain(&mut rx)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
            .count();
        assert!(casts >= 6, "all six buffs are cast, saw {casts}");
        for skill in [6805, 6806, 6807, 6808, 6804, 6812] {
            assert!(
                crate::game_loop::skills::abnormal::has_buff(&world, PLAYER, skill),
                "manager {manager}: arena buff {skill} is on"
            );
        }
    }
}

/// The dye NPC greets with its own page, and that page's two buttons open the
/// client's dye windows (Java's `onEvent` cases `Draw` and `Remove`).
#[test]
fn symbol_maker_opens_the_dye_window() {
    const MARSDEN: i32 = 31046;
    let (mut world, _db, _l) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, MARSDEN, "Folk", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 8854, 60, 0, 0);
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    let html = served_html(&mut rx).expect("symbol maker window");

    for (event, window) in [
        ("Draw", server_packets::opcodes::HENNA_EQUIP_LIST),
        ("Remove", server_packets::opcodes::HENNA_UNEQUIP_LIST),
    ] {
        let button = format!("Script SymbolMaker {event}");
        assert!(html.contains(&button), "the dye page: {html}");
        bypass(&mut world, 1, &button);
        assert!(
            has_opcode(&drain(&mut rx), window),
            "{event} opens its window"
        );
    }
}

/// A village guard strolls around its post and keeps the beat going. (`Guard`
/// NPCs have random walking off by default, which is why the script exists.)
#[test]
fn village_guards_stroll_around_their_post() {
    const GUARD: i32 = 31032;
    let (mut world, _db, _l) = combat_test_world();
    {
        let mut t = data::npc_data::default_template(GUARD);
        t.type_name = "Guard".into();
        t.can_move = true;
        t.base_run_spd = 120.0;
        world.data.npc_data.insert_for_test(t);
    }
    let oid = game_loop::npc::spawn::spawn_npc_at(&mut world, GUARD, 0, 0, 0, 0).expect("spawned");

    // The spawn hook armed the first stroll; fire it.
    area::handle_guard_random_walk(&mut world, oid);
    assert!(
        world.objects.has_component::<Movement>(&oid),
        "the guard set off"
    );
    // And the beat re-armed itself: the spawn hook queued one, firing it
    // queues the next (counting, because the first is still in the heap).
    let armed = world
        .scheduler
        .pending_tasks_for_test()
        .iter()
        .filter(|t| {
            **t == crate::game_loop::scheduler::ScheduledTask::GuardRandomWalk { npc_oid: oid }
        })
        .count();
    assert_eq!(armed, 2, "the stroll beat keeps going");
}

// --- The Mammon economy: inventory-only (`exc_multisell`) exchange windows ---

use crate::game_loop::commerce::multisell::handle_multi_sell_choose;
use data::model::inventory::Inventory;

/// [`multisell_choose_body`] with the enchant level the client echoes back for
/// an item-paired row.
fn choose_enchanted_body(list_id: i32, entry_id: i32, amount: i64, enchant: i16) -> Vec<u8> {
    let mut body = multisell_choose_body(list_id, entry_id, amount);
    body[16..18].copy_from_slice(&enchant.to_le_bytes());
    body
}

fn rows_of(world: &World, player: i32) -> Vec<model::components::commerce::PreparedRow> {
    world
        .objects
        .get_component::<ActiveMultisell>(&player)
        .map(|a| a.rows.clone())
        .unwrap_or_default()
}

/// Pinter (Blacksmith) and his unsealing exchange list.
const EXCHANGE_NPC: i32 = 30298;
const EXCHANGE_LIST: i32 = 311262506;
/// Sealed Dark Crystal Breastplate: 1 + 347,250 adena → Dark Crystal Breastplate.
const SEALED_BREASTPLATE: i32 = 5287;

fn exchange_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    load_real_multisell_data(&mut world, DIST);
    add_test_npc(&mut world, NPC_OID, EXCHANGE_NPC, "Merchant", 70, 100, 0, 0);
    world.id_pool = 0x7000_0000..0x7000_1000;
    let rx = ingame_player(&mut world, 1, 8801, 60, 0, 0);
    (world, rx)
}

/// **An `exc_multisell` window shows only what the player is carrying.** The
/// blacksmith's unsealing list has 153 entries; a player holding one sealed
/// Dark Crystal Breastplate (5287) sees exactly the row for it, carrying that
/// instance's enchant level. The plain `multisell` verb still opens the whole
/// list.
#[test]
fn an_exchange_window_lists_only_the_players_own_items() {
    let (mut world, mut rx) = exchange_world();
    let oids = inventory::add_inventory_item(&mut world, 8801, SEALED_BREASTPLATE, 1)
        .expect("sealed armour");
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&8801) {
        inv.set_item_enchant(oids[0], 5);
    }
    drain(&mut rx);

    bypass(
        &mut world,
        1,
        &format!("npc_{NPC_OID}_exc_multisell {EXCHANGE_LIST}"),
    );

    let rows = rows_of(&world, 8801);
    assert_eq!(rows.len(), 1, "only the held weapon's row is shown");
    assert_eq!(rows[0].item_object_id, oids[0], "paired to that instance");
    assert_eq!(rows[0].enchant_level, 5, "with its enchant level");

    // The unfiltered verb still opens everything.
    bypass(
        &mut world,
        1,
        &format!("npc_{NPC_OID}_multisell {EXCHANGE_LIST}"),
    );
    assert!(
        rows_of(&world, 8801).len() > 100,
        "`multisell` is unfiltered"
    );
}

/// **An equipped item is not offered for exchange** (Java skips
/// `item.isEquipped()`), so a player wearing their only sealed armour sees an
/// empty window.
#[test]
fn an_equipped_item_is_not_offered() {
    let (mut world, mut rx) = exchange_world();
    let oids = inventory::add_inventory_item(&mut world, 8801, SEALED_BREASTPLATE, 1)
        .expect("sealed armour");
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&8801).unwrap();
        inv.equip_item(
            &data.item_data,
            oids[0],
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    drain(&mut rx);

    bypass(
        &mut world,
        1,
        &format!("npc_{NPC_OID}_exc_multisell {EXCHANGE_LIST}"),
    );

    assert!(
        rows_of(&world, 8801).is_empty(),
        "an equipped item is not exchangeable"
    );
}

/// **The exchange consumes the exact instance the row was paired with.** With
/// two sealed breastplates of different enchant in the bag, taking the row for
/// the +0 one leaves the +5 alone — the case that fails if the ingredient is
/// taken by item id.
#[test]
fn the_exchange_consumes_the_paired_instance() {
    let (mut world, mut rx) = exchange_world();
    let plain =
        inventory::add_inventory_item(&mut world, 8801, SEALED_BREASTPLATE, 1).expect("first")[0];
    let enchanted =
        inventory::add_inventory_item(&mut world, 8801, SEALED_BREASTPLATE, 1).expect("second")[0];
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&8801) {
        inv.set_item_enchant(enchanted, 5);
    }
    inventory::add_inventory_item(&mut world, 8801, 57, 347_250);
    drain(&mut rx);

    bypass(
        &mut world,
        1,
        &format!("npc_{NPC_OID}_exc_multisell {EXCHANGE_LIST}"),
    );
    let rows = rows_of(&world, 8801);
    assert_eq!(rows.len(), 2, "one row per instance");
    let plain_row = rows.iter().position(|r| r.item_object_id == plain).unwrap();

    handle_multi_sell_choose(
        &mut world,
        1,
        &choose_enchanted_body(EXCHANGE_LIST, plain_row as i32 + 1, 1, 0),
    );

    let inv = world.bag(8801);
    assert!(
        inv.item_by_object_id(plain).is_none(),
        "the chosen instance is gone"
    );
    assert!(
        inv.item_by_object_id(enchanted).is_some(),
        "the other one is untouched"
    );
    assert_eq!(
        inv.count_of(365),
        1,
        "and the Dark Crystal Breastplate arrived"
    );
}

/// **A forged choose on an item-paired row is refused.** Java compares the
/// client's echoed stats against the paired item and drops the window; an amount
/// above 1 is refused the same way. Neither takes anything, though the player
/// can pay.
#[test]
fn a_mismatched_echo_is_refused() {
    // The row's item is +0: claim +9, then ask for two of it.
    for (amount, enchant) in [(1, 9), (2, 0)] {
        let (mut world, mut rx) = exchange_world();
        let oid = inventory::add_inventory_item(&mut world, 8801, SEALED_BREASTPLATE, 1)
            .expect("sealed armour")[0];
        inventory::add_inventory_item(&mut world, 8801, ADENA, 1_000_000);
        drain(&mut rx);
        bypass(
            &mut world,
            1,
            &format!("npc_{NPC_OID}_exc_multisell {EXCHANGE_LIST}"),
        );
        assert_eq!(rows_of(&world, 8801).len(), 1, "the window is open");

        handle_multi_sell_choose(
            &mut world,
            1,
            &choose_enchanted_body(EXCHANGE_LIST, 1, amount, enchant),
        );

        let inv = world.bag(8801);
        assert!(
            inv.item_by_object_id(oid).is_some(),
            "x{amount} +{enchant}: the armour was not taken"
        );
        assert_eq!(inv.count_of(ADENA), 1_000_000, "nor any adena");
        assert!(
            world
                .objects
                .get_component::<ActiveMultisell>(&8801)
                .is_none(),
            "x{amount} +{enchant}: and the window is dropped"
        );
    }
}

/// **`maintainEnchantment` carries the enchant onto the new item.** List 1005
/// (the town blacksmiths' weapon-SA exchange) declares it, so a +7 Bow of
/// Peril comes back out as a +7 SA version.
#[test]
fn maintain_enchantment_carries_the_enchant_over() {
    let (mut world, ..) = test_world();
    load_real_multisell_data(&mut world, DIST);
    // Pinter (30298) is on list 1005's `<npcs>` allow-list.
    add_test_npc(&mut world, NPC_OID, 30298, "Merchant", 70, 100, 0, 0);
    world.id_pool = 0x7000_0000..0x7000_1000;
    let mut rx2 = ingame_player(&mut world, 1, 8802, 60, 0, 0);

    // The list's first entry: find an ingredient the player can hold.
    let (ingredient_id, product_id) = {
        let list = world.data.multisells.get(1005).expect("list 1005");
        let entry = &list.entries[0];
        (entry.ingredients[0].id, entry.products[0].id)
    };
    let oid =
        inventory::add_inventory_item(&mut world, 8802, ingredient_id, 1).expect("ingredient")[0];
    // Everything else the entry wants (adena and the like).
    let extras: Vec<(i32, i64)> = {
        let list = world.data.multisells.get(1005).expect("list 1005");
        list.entries[0]
            .ingredients
            .iter()
            .skip(1)
            .map(|i| (i.id, i.count * 10))
            .collect()
    };
    for (id, count) in extras {
        inventory::add_inventory_item(&mut world, 8802, id, count);
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&8802) {
        inv.set_item_enchant(oid, 7);
    }
    drain(&mut rx2);

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_exc_multisell 1005"));
    let rows = rows_of(&world, 8802);
    let row = rows
        .iter()
        .position(|r| r.item_object_id == oid)
        .expect("the held weapon has a row");

    handle_multi_sell_choose(
        &mut world,
        1,
        &choose_enchanted_body(1005, row as i32 + 1, 1, 7),
    );

    let inv = world.bag(8802);
    let produced = inv
        .items()
        .iter()
        .find(|i| i.item_id == product_id)
        .expect("the exchanged weapon");
    assert_eq!(
        produced.enchant_level, 7,
        "the enchant level came along (maintainEnchantment)"
    );
}

/// `ItemAction`'s mercenary-ticket refusal: a posting ticket lying inside a
/// castle's siege zone can only be picked up by an owning-clan member with
/// `CS_MERCENARIES` — everyone else gets SM 654 and no pickup walk. The gate
/// has no siege-active requirement, as in Java.
#[test]
fn mercenary_ticket_pickup_needs_the_privilege() {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};
    use data::model::components::combat::Intent;

    let (mut world, _db, _l, _link) = test_world();
    insert_siege_zone(&mut world, GLUDIO, -500, 500, -500, 500);
    world.data.castle_siege_guards.insert_for_test(3960, GLUDIO);
    let mut rx = ingame_player(&mut world, 1, 8815, 0, 0, 0);
    let ticket = spawn_ground_item(&mut world, 3960, 1, 0, 50, 0, 0, 8815, DropSource::Player);
    drain(&mut rx);

    // A clanless passer-by: refused, no walk starts.
    send(&mut world, 1, cop::ACTION, action_body(ticket, 0));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(&654),
        "SM 654: no authority to cancel mercenary positioning"
    );
    assert!(
        !world.objects.has_component::<Intent>(&8815),
        "no pickup intent for the unprivileged"
    );

    // Owning-clan member with CS_MERCENARIES: the pickup walk starts.
    let mut clan = test_clan(79, 9999);
    clan.castle_id = GLUDIO;
    world.clans.insert(79, clan);
    {
        let p = world.player_mut(8815);
        p.clan_id = 79;
        p.clan_privs = CS_MERCENARIES;
    }
    send(&mut world, 1, cop::ACTION, action_body(ticket, 0));
    assert!(
        world.objects.has_component::<Intent>(&8815),
        "the privileged owner walks to the ticket"
    );
}
