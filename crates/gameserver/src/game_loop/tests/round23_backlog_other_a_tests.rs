//! Round 23 backlog, "Other" first half: shield roll shape and arc, the
//! mid-leg speed rebase, and the `OffsetOnTeleportEnabled` fold.

use super::*;

use data::model::components::space::{Movement, Position};
use data::model::components::stats::Speeds;
use data::model::formulas::physical::{SHIELD_NONE, SHIELD_PERFECT};
use data::model::movement::MoveData;

const A: i32 = 23_101;
const B: i32 = 23_102;

fn two_players() -> World {
    let (mut world, _db, _l) = cast_test_world();
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 50, 0);
    world
}

fn place(world: &mut World, oid: i32, x: i32, y: i32, heading: i32) {
    let p = world.objects.get_component_mut::<Position>(&oid).unwrap();
    p.x = x;
    p.y = y;
    p.heading = heading;
}

fn rolls_left(world: &World) -> usize {
    world.forced_rolls.borrow().len()
}

/// `calcShldUse` returns before `Rnd.get` when the target holds no shield:
/// the port used to spend both rolls anyway.
#[test]
fn a_target_without_a_shield_spends_no_block_roll() {
    let mut world = two_players();
    world.force_rolls([77]);
    let shield = crate::game_loop::combat::roll_shield_use(&mut world, A, B);
    assert_eq!(shield, SHIELD_NONE);
    assert_eq!(rolls_left(&world), 1, "no roll was spent");
}

/// The swing and the skills share the 120° front arc: an attacker 90° off
/// the target's facing is not blocked and spends nothing; one in front rolls
/// the block, and the perfect-block roll only after a block landed.
#[test]
fn the_block_arc_and_roll_shape_follow_calc_shld_use() {
    let mut world = two_players();
    // B at the origin facing +x (heading 0).
    place(&mut world, B, 0, 0, 0);

    // A to B's side: outside the arc.
    place(&mut world, A, 0, 50, 0);
    world.force_rolls([0, 0]);
    let side = crate::game_loop::combat::roll_block(&mut world, (A, B), true, 100.0, 1.0, false);
    assert_eq!(side, SHIELD_NONE);
    assert_eq!(rolls_left(&world), 2, "a side attacker spends no roll");
    world.forced_rolls.borrow_mut().clear();

    // A in front: block roll 0 < 100, perfect roll 99 > 100 - 2.
    place(&mut world, A, 50, 0, 0);
    world.force_rolls([0, 99]);
    let front = crate::game_loop::combat::roll_block(&mut world, (A, B), true, 100.0, 1.0, false);
    assert_eq!(front, SHIELD_PERFECT);
    assert_eq!(rolls_left(&world), 0);

    // A missed block roll leaves the perfect-block roll unspent.
    world.force_rolls([50, 7]);
    let missed = crate::game_loop::combat::roll_block(&mut world, (A, B), true, 10.0, 1.0, false);
    assert_eq!(missed, SHIELD_NONE);
    assert_eq!(rolls_left(&world), 1);

    // No shield at all: nothing rolled, wherever A stands.
    world.forced_rolls.borrow_mut().clear();
    world.force_rolls([0]);
    let bare = crate::game_loop::combat::roll_block(&mut world, (A, B), false, 100.0, 1.0, false);
    assert_eq!(bare, SHIELD_NONE);
    assert_eq!(rolls_left(&world), 1);
}

/// `updatePosition` reads the live move speed each tick: the speed a leg was
/// started with does not matter, so a leg stored at half the mover's speed
/// moves and arrives in step with the same leg stored at the full speed.
#[test]
fn a_speed_change_mid_leg_moves_at_the_live_speed() {
    let mut world = two_players();
    place(&mut world, A, 0, 0, 0);
    place(&mut world, B, 0, 0, 0);
    let speed = world
        .objects
        .get_component::<Speeds>(&A)
        .map(Speeds::move_speed)
        .unwrap();
    assert!(speed > 0.0);
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&B)
            .map(Speeds::move_speed),
        Some(speed)
    );
    let start = world.tick;
    for (oid, stored) in [(A, speed / 2.0), (B, speed)] {
        world.objects.add_components(
            &oid,
            Movement(MoveData {
                start_x: 0,
                start_y: 0,
                start_z: 0,
                dest_x: 1000,
                dest_y: 0,
                dest_z: 0,
                start_tick: start,
                total_ticks: (10.0 * 1000.0 / stored) as u64,
                speed: stored,
                geo_path: None,
                progress: None,
                last_broadcast_tick: None,
            }),
        );
    }
    let x = |world: &World, oid: i32| world.objects.get_component::<Position>(&oid).unwrap().x;
    world.tick = start + 10;
    crate::game_loop::space::movement::tick(&mut world);
    assert!(x(&world, A) > 0, "on its way");
    assert_eq!(
        x(&world, A),
        x(&world, B),
        "the live speed, not the stored one"
    );
    let mut arrived = None;
    for _ in 0..1000 {
        world.tick += 1;
        let out = crate::game_loop::space::movement::tick(&mut world);
        assert_eq!(
            out.arrived.contains(&A),
            out.arrived.contains(&B),
            "they arrive together"
        );
        if out.arrived.contains(&A) {
            arrived = Some(world.tick);
            break;
        }
        assert_eq!(x(&world, A), x(&world, B));
    }
    assert!(arrived.is_some(), "the leg ends");
    assert_eq!(x(&world, A), 1000);
}

/// Java's `teleToLocation(…, int randomOffset, …)` runs its scatter block
/// when `OffsetOnTeleportEnabled` is on or the offset is above 0: with the
/// flag on, an offset of 0 still spends its two rolls; with it off, nothing.
/// The boolean overload's radius is `MaxOffsetOnTeleport` whatever the flag.
#[test]
fn the_offset_flag_only_adds_the_scatter_block_to_an_offset_0_call() {
    let mut world = two_players();
    world.cfg.character.offset_on_teleport_enabled = true;
    world.force_rolls([0, 0, 5]);
    let spot = crate::game_loop::combat::death::restart::teleport_offset_spot_for_test(
        &world,
        A,
        (100, 100, 0),
        0,
    );
    assert_eq!((spot.0, spot.1), (100, 100));
    assert_eq!(rolls_left(&world), 1, "Rnd.get(0, 0) twice");

    world.cfg.character.offset_on_teleport_enabled = false;
    world.forced_rolls.borrow_mut().clear();
    world.force_rolls([5]);
    let exact = crate::game_loop::combat::death::restart::teleport_offset_spot_for_test(
        &world,
        A,
        (100, 100, 0),
        0,
    );
    assert_eq!(exact, (100, 100, 0));
    assert_eq!(rolls_left(&world), 1);
    assert_eq!(world.cfg.character.teleport_offset(), 50);
}

/// Round 23 — the Provisional Hall Manager (33360): Java `Npc.getClanHall()`
/// finds its hall by `ClanHallZone`, and `ClanHallManager` gives it the
/// `-01b` / `-11b` pages and the hall's own buylists.
mod clan_hall {
    use super::*;

    use crate::game_loop::clans::hall_auction::hall_of_npc;
    use data::clan_hall_data::load_clan_halls;
    use data::residence_function_data::ResidenceFunctionData;
    use data::zone_data::ZoneData;

    const DIST: &str = data::DIST_GAME;
    const DAY_MS: i64 = 86_400_000;

    const MAID: i32 = 33360;
    /// Orchid Hall 2 — its zone is a 1000-radius cylinder at (-117013, -122052),
    /// z -5900..-5300.
    const ORCHID_2: i32 = 189;
    const ORCHID_1: i32 = 186;
    const HALL_X: i32 = -117013;
    const HALL_Y: i32 = -122052;
    const HALL_Z: i32 = -5845;

    const CLAN: i32 = 2300;
    const OTHER_CLAN: i32 = 2301;
    const PLAYER: i32 = 23_000;

    fn clan(id: i32, leader: i32) -> model::clan::Clan {
        let mut c = test_clan(id, leader);
        c.members.push(clan_member_p(leader));
        c
    }

    /// The halls, functions and zones loaded; `PLAYER` (leader of `CLAN`) in game
    /// as client 1 inside Orchid Hall 2, and a maid next to them.
    fn maid_world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
        let (mut world, _db, _l) = combat_test_world();
        world.data.root = DIST.to_string();
        world.clan_halls = load_clan_halls(DIST);
        world.data.residence_functions = ResidenceFunctionData::load_from(DIST).into();
        world.data.zone_data = ZoneData::load_from(DIST).into();
        world.clans.insert(CLAN, clan(CLAN, PLAYER));
        let rx = ingame_player(&mut world, 1, PLAYER, HALL_X, HALL_Y, HALL_Z);
        world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
            .clan_id = CLAN;
        let npc = NPC_OID + 700;
        add_test_npc(
            &mut world,
            npc,
            MAID,
            "Merchant",
            85,
            HALL_X + 50,
            HALL_Y,
            HALL_Z,
        );
        (world, rx, npc)
    }

    fn own(world: &mut World, hall_id: i32, clan_id: i32, paid_until: i64) {
        let h = world.clan_halls.get_mut(&hall_id).unwrap();
        h.owner_id = clan_id;
        h.paid_until = paid_until;
    }

    /// Java `Npc.getClanHall()`: **the maid's hall is the hall whose zone she
    /// stands in**, a zone without a hall passed over; out of every zone she
    /// falls back on the `<npcs>` lookup, which (as Java's map order) gives the
    /// lowest hall listing her. Any other agent ignores the zone.
    #[test]
    fn the_maids_hall_is_found_by_zone() {
        const AGENT: i32 = 40_394;
        let (mut world, _db, _l) = combat_test_world();
        for (id, npc) in [(11, MAID), (12, MAID), (13, AGENT)] {
            let mut h = hall(id, 0, (0, 0, 0));
            h.npcs = vec![npc];
            world.clan_halls.insert(id, h);
        }
        // Hall 12's zone, under one that names no loaded hall.
        for clan_hall_id in [99, 12] {
            insert_zone(
                &mut world,
                data::zone_data::ZoneKind::ClanHall,
                -100,
                100,
                -100,
                100,
            );
            let zone = world.data.zone_data.zones.last_mut().unwrap();
            zone.clan_hall_id = clan_hall_id;
        }
        let mut hall_at = |slot: i32, npc_id: i32, x: i32| {
            let npc = NPC_OID + 700 + slot;
            add_test_npc(&mut world, npc, npc_id, "Merchant", 85, x, 0, 0);
            hall_of_npc(&world, npc, npc_id)
        };
        assert_eq!(hall_at(0, MAID, 0), Some(12), "the zone's hall");
        assert_eq!(hall_at(1, MAID, 5_000), Some(11), "the lowest listing her");
        assert_eq!(hall_at(2, AGENT, 0), Some(13), "an agent keeps its own");
    }

    /// **The owning clan gets the provisional console `-01b`** — even with the
    /// rent overdue, which on a regular hall shows the payment notice — and
    /// `index` returns to it; a clan owning another provisional hall is a
    /// stranger here (`-03`).
    #[test]
    fn the_maid_opens_the_provisional_console() {
        let (mut world, mut rx, npc) = maid_world();
        let now = commons::util::now_millis();
        own(&mut world, ORCHID_2, CLAN, now - 3 * DAY_MS);
        drain(&mut rx);

        first_talk(&mut world, PLAYER, npc);
        let html = served_html(&mut rx).expect("the console");
        assert!(html.contains("ProvisionalHalls leave"), "-01b: {html}");
        assert!(
            !html.contains("manageDoors"),
            "-01b has no door button: {html}"
        );

        event(&mut world, npc, "ClanHallManager", "index");
        let html = served_html(&mut rx).expect("index while overdue");
        assert!(html.contains("ProvisionalHalls leave"), "-01b: {html}");

        own(&mut world, ORCHID_2, 0, 0);
        world.clans.insert(OTHER_CLAN, clan(OTHER_CLAN, PLAYER + 1));
        own(&mut world, ORCHID_1, CLAN, now + DAY_MS);
        first_talk(&mut world, PLAYER, npc);
        let html = served_html(&mut rx).expect("the stranger page");
        assert!(html.contains("cup of tea"), "-03: {html}");
    }

    /// **`manageFunctions` opens `-11b`**, the menu without the decor category.
    #[test]
    fn the_maids_function_menu_has_no_decor() {
        let (mut world, mut rx, npc) = maid_world();
        own(
            &mut world,
            ORCHID_2,
            CLAN,
            commons::util::now_millis() + DAY_MS,
        );
        drain(&mut rx);

        event(&mut world, npc, "ClanHallManager", "manageFunctions");
        let html = served_html(&mut rx).expect("the function menu");
        assert!(html.contains("[Manage Clan Hall]"), "{html}");
        assert!(html.contains("manageFunctions recovery"), "{html}");
        assert!(!html.contains("manageFunctions decor"), "-11b: {html}");
    }

    /// **`//zone_check` prints the GM's clan hall restart point** — Java
    /// `getTeleToLocation(CLANHALL)` is the hall's `ownerRestartPoint` for a
    /// clan holding one, the town point for a flier.
    #[test]
    fn zone_check_names_the_clan_hall_restart() {
        const GM: i32 = 23_100;
        let (mut world, _db_tx, _db_rx, _link) = admin_world();
        world.data.root = DIST.to_string();
        world.clan_halls = load_clan_halls(DIST);
        let mut gm = ingame_player_access(&mut world, 1, GM, 100);
        world.clans.insert(CLAN, clan(CLAN, GM));
        world
            .objects
            .get_component_mut::<Player>(&GM)
            .unwrap()
            .clan_id = CLAN;
        own(
            &mut world,
            ORCHID_2,
            CLAN,
            commons::util::now_millis() + DAY_MS,
        );
        drain(&mut gm);

        let line = |world: &mut World, gm: &mut UnboundedReceiver<bytes::Bytes>| {
            on_packet(world, 1, build_admin("zone_check"));
            texts(&drain(gm))
                .into_iter()
                .find(|l| l.starts_with("TeleToLocation (ClanHall)"))
                .expect("the clan hall line")
        };
        // Orchid Hall 2's `<ownerRestartPoint>`.
        let (x, y, z) = world.clan_halls[&ORCHID_2].owner_restart;
        assert_eq!(
            line(&mut world, &mut gm),
            format!("TeleToLocation (ClanHall): x:{x} y:{y} z:{z}")
        );

        world
            .objects
            .get_component_mut::<Player>(&GM)
            .unwrap()
            .mount_type = 2;
        let town = line(&mut world, &mut gm);
        assert!(
            !town.ends_with(&format!("x:{x} y:{y} z:{z}")),
            "a flier gets the town point: {town}"
        );
    }
}

/// Round 23: Java's other `inObserverMode()` call sites. Java's flag covers
/// both spectators, the Broadcasting Tower's (`Observing`) and the
/// Olympiad's (`OlympiadObserver`); these pin the legs the port had for only
/// one of the two.
mod observers {
    use super::*;

    use crate::game_loop::skills::effects::summoning::check_summon_target_status;
    use data::model::components::player::{Observing, OlympiadObserver};
    use network::server_packets::sm_ids;

    const ME: i32 = 7601;
    const NPC: i32 = 7602;

    fn watch_olympiad(world: &mut World, oid: i32) {
        world.objects.add_components(
            &oid,
            OlympiadObserver {
                return_pos: (0, 0, 0),
                arena: 0,
            },
        );
    }

    /// `Action.runImpl`: an Olympiad spectator clicks nothing and is told so.
    #[test]
    fn an_olympiad_spectator_cannot_click() {
        let (mut world, ..) = test_world();
        let mut rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
        add_test_npc(&mut world, NPC, 30001, "Merchant", 70, 1020, 1000, 0);
        watch_olympiad(&mut world, ME);
        drain(&mut rx);

        handle_action(&mut world, 1, &action_body(NPC, 0));
        assert!(
            world
                .objects
                .get_component::<TargetRef>(&ME)
                .and_then(|t| t.0)
                .is_none()
        );
        assert!(
            drain(&mut rx)
                .iter()
                .any(|p| sysmsg_id(p) == Some(sm_ids::OBSERVERS_CANNOT_PARTICIPATE))
        );
    }

    /// `Creature.doAttack`: a spectator's `AttackRequest` starts no attack.
    #[test]
    fn an_olympiad_spectator_cannot_attack() {
        let (mut world, ..) = test_world();
        let mut rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
        add_test_npc(&mut world, NPC, 20001, "Monster", 10, 1020, 1000, 0);
        watch_olympiad(&mut world, ME);
        // Selected first: a request on an unselected target only selects it.
        crate::game_loop::combat::target::set_target(&mut world, 1, ME, Some(NPC));
        drain(&mut rx);

        handle_attack_request(&mut world, 1, &attack_request_body(NPC));
        assert!(!world.objects.has_component::<Intent>(&ME));
        assert!(
            drain(&mut rx)
                .iter()
                .any(|p| sysmsg_id(p) == Some(sm_ids::OBSERVERS_CANNOT_PARTICIPATE))
        );
    }

    /// `CallPc.checkSummonTargetStatus`: a Broadcasting Tower spectator is in
    /// "an area which blocks summoning", like the Olympiad's.
    #[test]
    fn a_tower_spectator_cannot_be_summoned() {
        let (mut world, ..) = test_world();
        let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
        assert!(check_summon_target_status(&world, ME).is_none());
        world.objects.add_components(
            &ME,
            Observing {
                return_pos: (0, 0, 0),
            },
        );
        assert_eq!(
            check_summon_target_status(&world, ME).map(|r| r.0),
            Some(sm_ids::C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING_2)
        );
    }
}
