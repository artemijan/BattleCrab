use super::*;
use crate::game_loop::character::inventory;
use commons::number::ToNumber;

use crate::game_loop::npc::area::{
    self, BLACKSMITH_OF_MAMMON, MERCHANT_OF_MAMMON, PRIEST_OF_MAMMON,
};
use data::model::components::commerce::ActiveMultisell;
use data::zone_data::ZoneData;

const DIST: &str = data::DIST_GAME;

const BLACKSMITH_LIST: i32 = 31_126_001;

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

#[test]
fn mammons_spawn_together_and_move_without_duplicating() {
    let (mut world, _db, _l) = combat_test_world();
    register_mammon_templates(&mut world);

    world.force_roll(2);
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

#[test]
fn mammon_spawn_announces_the_town() {
    let (mut world, _db, _l) = combat_test_world();
    register_mammon_templates(&mut world);
    world.data.zone_data = ZoneData::load_from(DIST).into();
    world.castles = vec![castle_row(3, "Giran"), castle_row(5, "Aden")];
    world.cfg.npc.announce_mammon_spawn = true;
    let mut rx = ingame_player(&mut world, 1, 8804, 0, 0, 0);
    drain(&mut rx);

    world.force_roll(1);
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

use data::model::clan::{CS_MERCENARIES, CS_OPEN_DOOR};
use data::model::siege::{Siege, SiegeClanType};

const GLUDIO_BLACKSMITH: i32 = 35098;
const GLUDIO_WAREHOUSE: i32 = 35099;
const GLUDIO_MERC_MANAGER: i32 = 35102;
const GLUDIO_DOORMAN_OUTER: i32 = 35096;
const BLACKSMITH_POS: (i32, i32, i32) = (-17680, 109_519, -2656);
const DOORMAN_POS: (i32, i32, i32) = (-18452, 113_261, -2750);
const GLUDIO: i32 = 1;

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

fn make_castle_lord(world: &mut World) {
    own_castle(world, GLUDIO);
    world.player_mut(100).clan_leader = true;
}

fn talk_to_npc(world: &mut World, client_id: u32, rx: &mut PktRx) -> String {
    handle_action(world, client_id, &action_body(NPC_OID, 0));
    handle_action(world, client_id, &action_body(NPC_OID, 0));
    served_html(rx).unwrap_or_default()
}

type PktRx = UnboundedReceiver<bytes::Bytes>;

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

    let html = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        !html.is_empty() && !html.contains("Script CastleBlacksmith"),
        "the refusal page has no console buttons: {html}"
    );

    make_castle_lord(&mut world);
    let html = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        html.contains("Script CastleBlacksmith"),
        "the lord sees the console: {html}"
    );
}

#[test]
fn castle_doorman_opens_the_gates_except_during_a_siege() {
    use data::door_data::DoorOpenMethod;
    let (mut world, _db, _l) = castle_world(GLUDIO_DOORMAN_OUTER, DOORMAN_POS);
    let (door1, door2) = (19_210_001, 19_210_002);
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

    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 1");
    assert!(!world.geo.doors.is_open(door1), "a stranger opens nothing");

    make_castle_lord(&mut world);
    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 1");
    assert!(world.geo.doors.is_open(door1), "gate 1 opened");
    assert!(world.geo.doors.is_open(door2), "gate 2 opened");

    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 0");
    assert!(!world.geo.doors.is_open(door1), "gate 1 closed");

    world.sieges.get_mut(&GLUDIO).unwrap().in_progress = true;
    drain(&mut rx);
    event(&mut world, NPC_OID, "CastleDoorManager", "manageDoors 1");
    assert!(
        !world.geo.doors.is_open(door1),
        "the gates are frozen during a siege"
    );
}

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
    let html = served_html(&mut rx).expect("limit page");
    assert!(
        html.contains("1001001") && !html.contains("%feud_name%"),
        "Gludio's feud name (1001000 + 1) in place of the placeholder: {html}"
    );
}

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

    event(&mut world, NPC_OID, "CastleWarehouse", "Receive");
    assert_eq!(inv_count(&world, BLOOD_ALLIANCE), 2, "no second payout");
}

#[test]
fn mass_teleport_ousts_only_the_restart_territory() {
    let (mut world, _db, _l) = castle_world(35095, BLACKSMITH_POS);
    let zone_point = (-16700, 109_300, -1700);
    let outside = (-20000, 120_000, -2000);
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

    let peace = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        !peace.contains("teleportMe"),
        "no battlefield teleports outside a siege: {peace}"
    );

    {
        let siege = world.sieges.get_mut(&GLUDIO).unwrap();
        siege.in_progress = true;
        siege.add_clan(500, SiegeClanType::Owner);
    }
    world.player_mut(100).siege_state = 2;
    let at_war = talk_to_npc(&mut world, 1, &mut rx);
    assert!(
        at_war.contains("teleportMe"),
        "defenders get the posts: {at_war}"
    );
}

use crate::game_loop::quests;

#[test]
fn a_wounded_mob_may_polymorph_into_its_next_form() {
    const TRANSCENDER_1: i32 = 21261;
    const TRANSCENDER_2: i32 = 21262;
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

#[test]
fn timak_leader_calls_privates_one_at_a_time() {
    const LEADER: i32 = 20767;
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

    let fallen = npcs_of(&mut world, PRIVATES[0])[0];
    mark_dead(&mut world, fallen);
    assert_eq!(swing(&mut world), [2, 1, 1, 0], "its place is taken");
}

#[test]
fn an_elpy_flees_from_its_attacker() {
    const ELPY: i32 = 22228;
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, ELPY, "Monster", 20, 100, 0, 0);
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

/// Quest 421's swarm of 20 comes on top of the 20 guardians: both scripts react
/// to the same kill.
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

use crate::game_loop;
use crate::game_loop::npc::spawn_scripts;

const IN_GAME_NIGHT: i64 = 0;
const IN_GAME_DAY: i64 = 360 * 10_000;

const DAY_MOB: i32 = 24052;
const NIGHT_MOB: i32 = 24055;

fn day_night_world() -> World {
    let (mut world, ..) = combat_test_world();
    register_npc_kind(&mut world, DAY_MOB, "Monster");
    register_npc_kind(&mut world, NIGHT_MOB, "Monster");
    world.data.spawn_data.spawns = vec![day_night_test_template(DAY_MOB, NIGHT_MOB)];
    world
}

#[test]
fn only_the_in_phase_half_of_a_day_night_template_stands() {
    let mut world = day_night_world();

    spawn_scripts::on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 1, "night mob is out");
    assert_eq!(npc_count(&mut world, DAY_MOB), 0, "day mob is not");

    spawn_scripts::on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, DAY_MOB), 1, "day mob took over");
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 0, "night mob went away");

    spawn_scripts::on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 1);
    assert_eq!(npc_count(&mut world, DAY_MOB), 0);
}

#[test]
fn boot_activation_keeps_one_in_phase_half_of_default_groups() {
    for (now, stays, goes) in [
        (IN_GAME_DAY, DAY_MOB, NIGHT_MOB),
        (IN_GAME_NIGHT, NIGHT_MOB, DAY_MOB),
    ] {
        let mut world = day_night_world();
        world.forced_now_millis = Some(now);
        for g in &mut world.data.spawn_data.spawns[0].groups {
            g.spawn_by_default = true;
        }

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

#[test]
fn a_phase_change_shows_the_new_half_to_players_already_there() {
    let mut world = day_night_world();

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

#[test]
fn the_boot_pass_skips_groups_a_script_owns() {
    let mut world = day_night_world();

    game_loop::npc::spawn::spawn_all(&mut world);

    assert_eq!(npc_count(&mut world, DAY_MOB), 0, "day half waits");
    assert_eq!(npc_count(&mut world, NIGHT_MOB), 0, "night half waits");
}

#[test]
fn an_out_of_phase_respawn_is_refused() {
    for (now, back) in [(IN_GAME_DAY, [1, 0]), (IN_GAME_NIGHT, [0, 1])] {
        let mut world = day_night_world();
        world.forced_now_millis = Some(now);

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

const ADENA: i32 = 57;

#[test]
fn arena_manager_charges_for_cp_recovery() {
    const ARENA_MANAGER: i32 = 31226;
    let (mut world, _db, _l) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, ARENA_MANAGER, "Folk", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 8850, 60, 0, 0);
    drain(&mut rx);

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

    area::handle_guard_random_walk(&mut world, oid);
    assert!(
        world.objects.has_component::<Movement>(&oid),
        "the guard set off"
    );
    // Counted, because the first beat is still in the heap.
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

use crate::game_loop::commerce::multisell::handle_multi_sell_choose;
use data::model::inventory::Inventory;

fn choose_enchanted_body(list_id: i32, entry_id: i32, amount: i64, enchant: i16) -> Vec<u8> {
    let mut body = multisell_choose_body(list_id, entry_id, amount);
    body[16..18].copy_from_slice(&enchant.to_le_bytes());
    body
}

fn rows_of(world: &World, player: i32) -> Vec<model::components::commerce::PreparedRow> {
    world.comp_or(player, Vec::new(), |a: &ActiveMultisell| a.rows.clone())
}

const EXCHANGE_NPC: i32 = 30298;
const EXCHANGE_LIST: i32 = 311_262_506;
const SEALED_BREASTPLATE: i32 = 5287;

fn exchange_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    load_real_multisell_data(&mut world, DIST);
    add_test_npc(&mut world, NPC_OID, EXCHANGE_NPC, "Merchant", 70, 100, 0, 0);
    world.id_pool = 0x7000_0000..0x7000_1000;
    let rx = ingame_player(&mut world, 1, 8801, 60, 0, 0);
    (world, rx)
}

fn exchange_rows(world: &mut World) -> Vec<model::components::commerce::PreparedRow> {
    let command = format!("npc_{NPC_OID}_exc_multisell {EXCHANGE_LIST}");
    bypass(world, 1, &command);
    rows_of(world, 8801)
}

#[test]
fn an_exchange_window_lists_only_the_players_own_items() {
    let (mut world, mut rx) = exchange_world();
    let oids = inventory::add_inventory_item(&mut world, 8801, SEALED_BREASTPLATE, 1)
        .expect("sealed armour");
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&8801) {
        inv.set_item_enchant(oids[0], 5);
    }
    drain(&mut rx);

    let rows = exchange_rows(&mut world);
    assert_eq!(rows.len(), 1, "only the held weapon's row is shown");
    assert_eq!(rows[0].item_object_id, oids[0], "paired to that instance");
    assert_eq!(rows[0].enchant_level, 5, "with its enchant level");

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

    assert!(
        exchange_rows(&mut world).is_empty(),
        "an equipped item is not exchangeable"
    );
}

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

    let rows = exchange_rows(&mut world);
    assert_eq!(rows.len(), 2, "one row per instance");
    let plain_row = rows.iter().position(|r| r.item_object_id == plain).unwrap();

    handle_multi_sell_choose(
        &mut world,
        1,
        &choose_enchanted_body(EXCHANGE_LIST, plain_row.to_i32() + 1, 1, 0),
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

#[test]
fn a_mismatched_echo_is_refused() {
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

#[test]
fn maintain_enchantment_carries_the_enchant_over() {
    let (mut world, ..) = test_world();
    load_real_multisell_data(&mut world, DIST);
    add_test_npc(&mut world, NPC_OID, 30298, "Merchant", 70, 100, 0, 0);
    world.id_pool = 0x7000_0000..0x7000_1000;
    let mut rx2 = ingame_player(&mut world, 1, 8802, 60, 0, 0);

    let (ingredient_id, product_id) = {
        let list = world.data.multisells.get(1005).expect("list 1005");
        let entry = &list.entries[0];
        (entry.ingredients[0].id, entry.products[0].id)
    };
    let oid =
        inventory::add_inventory_item(&mut world, 8802, ingredient_id, 1).expect("ingredient")[0];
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
        &choose_enchanted_body(1005, row.to_i32() + 1, 1, 7),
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

    send(&mut world, 1, cop::ACTION, action_body(ticket, 0));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(&654),
        "SM 654: no authority to cancel mercenary positioning"
    );
    assert!(
        !world.objects.has_component::<Intent>(&8815),
        "no pickup intent for the unprivileged"
    );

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
