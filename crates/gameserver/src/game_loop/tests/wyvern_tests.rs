//! Wyvern riding & flight: the ride-speed substitution, the movement/
//! `ValidatePosition` flight exemptions, the dismount gates, and the
//! `WyvernManager` NPC script (`ai/others/WyvernManager`).

use super::*;

use data::model::Player;
use data::model::inventory::{Inventory, PaperdollSlot};
use network::server_packets::sm_ids;

const CRYSTAL_B: i32 = 1460;

/// A wyvern whose `speed_on_ride` is 150 from level 1 up, and a class
/// `RunSpdBoost` of 10: Java's `SpeedFinalizer.getBaseSpeed` adds the two.
fn register_wyvern(world: &mut World) {
    let row = data::pet_data::PetLevel {
        max_meal: 100,
        consume_meal_in_normal: 1,
        consume_meal_in_battle: 1,
        ride_run_spd: 150.0,
        ..Default::default()
    };
    let wyvern = data::pet_data::PetTemplate {
        npc_id: 12621,
        levels: [(1, row)].into_iter().collect(),
        ..Default::default()
    };
    world.data.pet_data.insert_for_test(wyvern);
    world.data.combat_caps.run_spd_boost = 10.0;
}

/// **`//ride_wyvern` produces a flying mount moving at the wyvern's
/// `speed_on_ride`, and dismounting mid-air is refused.** The speed is the
/// ride row's plus the class `RunSpdBoost` ([`register_wyvern`]); hanging
/// above z 10000 the dismount is blocked until the rider lands (Java
/// `Player.dismount`).
#[test]
fn admin_ride_wyvern_flies_at_ride_speed_and_gates_dismount() {
    let (mut world, ..) = admin_world();
    register_wyvern(&mut world);
    let mut gm_rx = ingame_player_access(&mut world, 1, 8920, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("ride_wyvern"));
    {
        let p = world.objects.get_component::<Player>(&8920).unwrap();
        assert_eq!(p.mount_type, 2, "wyvern = MountType 2");
        assert_eq!(p.mount_npc_id, 12621);
        assert!(p.is_flying(), "a wyvern rider is flying");
    }
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&8920)
            .unwrap()
            .run_spd,
        160.0,
        "speed_on_ride 150 + RunSpdBoost 10 replaces the class run speed"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride broadcast sent"
    );

    // Hanging in the sky (z > 10000, no water below): dismount refused.
    world
        .objects
        .get_component_mut::<Position>(&8920)
        .unwrap()
        .z = 15000;
    on_packet(&mut world, 1, build_admin("unride"));
    assert!(
        world
            .objects
            .get_component::<Player>(&8920)
            .unwrap()
            .is_flying(),
        "mid-air dismount is refused"
    );
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|pk| pk[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes(pk[1..3].try_into().unwrap())
                    == sm_ids::YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION),
        "the Java refusal SM is sent"
    );

    // Landed: the dismount goes through and the class speed comes back.
    world
        .objects
        .get_component_mut::<Position>(&8920)
        .unwrap()
        .z = 0;
    on_packet(&mut world, 1, build_admin("unride"));
    let p = world.objects.get_component::<Player>(&8920).unwrap();
    assert_eq!(p.mount_type, 0, "dismounted on the ground");
    assert_ne!(
        world
            .objects
            .get_component::<Speeds>(&8920)
            .unwrap()
            .run_spd,
        160.0,
        "class speed restored"
    );
}

/// **Mounting disarms the rider's hands** (Java `Player.mount` runs
/// `disarmWeapons()`/`disarmShield()` before the `Ride` broadcast). The
/// client renders a mounted paperdoll that still holds a weapon as a
/// ghostly, non-animated mount, so this is part of making the wyvern render
/// at all — and a cursed weapon refuses the whole mount.
#[test]
fn mounting_disarms_the_weapon_and_cursed_refuses() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.pet_data = dist::pets_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8920, 100);

    // Give + equip a Squire's Sword (2369).
    world
        .objects
        .get_component_mut::<Inventory>(&8920)
        .unwrap()
        .add_item(&world.data.item_data, 991_001, 2369, 1);
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&8920)
        .unwrap()
        .equip_item(
            &world.data.item_data,
            991_001,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    assert!(!changed.is_empty(), "the sword equips");
    drain(&mut gm_rx);

    // A cursed weapon blocks the mount outright (Java `disarmWeapons`).
    world
        .objects
        .get_component_mut::<Player>(&8920)
        .unwrap()
        .cursed_weapon_equipped_id = 8190;
    on_packet(&mut world, 1, build_admin("ride_wyvern"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8920)
            .unwrap()
            .mount_type,
        0,
        "cursed weapon refuses the mount"
    );
    world
        .objects
        .get_component_mut::<Player>(&8920)
        .unwrap()
        .cursed_weapon_equipped_id = 0;
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("ride_wyvern"));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&8920)
            .unwrap()
            .paperdoll_item_id(PaperdollSlot::RHand),
        0,
        "the weapon is disarmed by the mount"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8920)
            .unwrap()
            .mount_type,
        2,
        "mounted after the disarm"
    );
    let pkts = drain(&mut gm_rx);
    assert!(
        pkts.iter()
            .any(|pk| pk[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && i16::from_le_bytes(pk[1..3].try_into().unwrap())
                    == sm_ids::S1_HAS_BEEN_UNEQUIPPED),
        "the unequip SM reaches the rider"
    );
    assert!(
        pkts.iter().any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride still broadcast after the disarm"
    );
}

/// **A flying player's move click goes straight through the geodata wall.**
/// The same click that defers a walker to the path worker (see
/// `move_blocked_by_wall_defers_to_path_worker`) starts a direct move for a
/// wyvern rider — Java gates the whole geodata block on `!_isFlying`. A
/// purely vertical click (dx = dy = 0) also moves instead of being canceled
/// as degenerate (`verticalMovementOnly`).
#[test]
fn flying_move_ignores_geodata_and_allows_vertical_flight() {
    let (mut world, ..) = test_world();
    install_wall_region(&mut world);
    let mut rx = ingame_player(&mut world, 1, 4001, 8, 8, 0);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&4001).unwrap();
        speeds.run_spd = 100.0;
        speeds.running = true;
    }
    {
        let p = world.objects.get_component_mut::<Player>(&4001).unwrap();
        p.mount_type = 2;
        p.mount_npc_id = 12621;
    }
    drain(&mut rx);

    // Across the wall at cell 10 — a walker would get PathWait, no Movement.
    handle_move_to_location(&mut world, 1, &move_body((328, 8, 0), (8, 8, 0), 1));
    let md = world
        .objects
        .get_component::<Movement>(&4001)
        .map(|m| m.0.clone())
        .expect("the flight starts immediately");
    assert_eq!(
        (md.dest_x, md.dest_y),
        (328, 8),
        "no geodata clamp while flying"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::space::PathWait>(&4001),
        "no path-worker handoff while flying"
    );
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter(|pk| pk[0] == server_packets::opcodes::MOVE_TO_LOCATION)
            .count(),
        1,
        "MoveToLocation broadcast to the mover"
    );

    // Straight up: dx = dy = 0, dz > 0 — Java's verticalMovementOnly.
    world.objects.remove_component::<Movement>(&4001);
    handle_move_to_location(&mut world, 1, &move_body((8, 8, 500), (8, 8, 0), 1));
    let md = world
        .objects
        .get_component::<Movement>(&4001)
        .map(|m| m.0.clone())
        .expect("vertical flight starts");
    assert!(md.dest_z >= 500, "climbing to the requested z (head level)");
}

/// **`ValidatePosition` trusts a flying client's Z outright.** A +3000 climb
/// report — far outside the walker's ±1500 stairs window — is adopted
/// silently (Java `setXYZ(realX, realY, _z)` for `isFlying()`), where a
/// walker would have been pushed back with `ValidateLocation`.
#[test]
fn validate_position_trusts_flying_client_z() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 4001, 1000, 1000, 0);
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&4001).unwrap();
        speeds.run_spd = 600.0;
        speeds.running = true;
    }
    {
        let p = world.objects.get_component_mut::<Player>(&4001).unwrap();
        p.mount_type = 2;
        p.mount_npc_id = 12621;
    }
    zones::revalidate_zone(&mut world, 4001, true);
    drain(&mut rx);

    handle_validate_position(&mut world, 1, &validate_position_body(1000, 1000, 3000, 0));
    let pos = world.objects.get_component::<Position>(&4001).unwrap();
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (1000, 1000, 3000),
        "the flying client's z is adopted verbatim"
    );
    assert!(
        rx.try_recv().is_err(),
        "no ValidateLocation pushback for a climbing wyvern"
    );
}

// ---------------------------------------------------------------------------
// WyvernManager NPC script
// ---------------------------------------------------------------------------

/// Player 100 + the Gludio castle wyvern manager (35101) as npc oid 701.
fn wyvern_manager_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _link) = quest_test_world();
    add_test_npc(&mut world, 701, 35101, "Merchant", 75, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    (world, rx)
}

/// **Only the owning clan's leader is served, and the default config keeps
/// castle wyverns behind the Seal of Strife block.** A clanless player gets
/// the turn-away page; the castle lord on this dist's config
/// (`AllowRideWyvernAlways = False`) gets the Dusk page — the same dead end
/// Java serves — never the ride console.
#[test]
fn wyvern_manager_gates_on_ownership_and_seal_of_strife() {
    let (mut world, mut rx) = wyvern_manager_world();

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script WyvernManager Return"),
    );
    let html = served_html(&mut rx).expect("a page for the non-owner");
    assert!(
        html.contains("Only you, my lord"),
        "non-owner sees wyvernmanager-02, got: {html}"
    );

    own_castle(&mut world, 1); // Gludio — 35101's castle
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script WyvernManager Return"),
    );
    let html = served_html(&mut rx).expect("a page for the lord");
    assert!(
        html.contains("Seal of Strife"),
        "castle lord on default config sees the Dusk block, got: {html}"
    );

    // The lord of a *different* castle is still a non-owner here.
    world.clans.get_mut(&500).unwrap().castle_id = 2;
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script WyvernManager Return"),
    );
    let html = served_html(&mut rx).expect("a page for the wrong lord");
    assert!(
        html.contains("Only you, my lord"),
        "Dion's lord is refused at Gludio, got: {html}"
    );
}

/// **The full exchange: strider + 25 B-crystals → wyvern.** With the config
/// gate open, RideWyvern refuses a lord who isn't riding a level-55 strider,
/// then — once riding one with the fee in the bags — takes the crystals,
/// swaps the strider for the wyvern (flying, ride speed), and serves the
/// success page.
#[test]
fn wyvern_manager_exchanges_strider_and_crystals_for_wyvern() {
    let (mut world, mut rx) = wyvern_manager_world();
    world.cfg.feature.allow_ride_wyvern_always = true;
    register_wyvern(&mut world);
    own_castle(&mut world, 1);

    // Not riding a strider → wyvernmanager-05 with the placeholders filled.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script WyvernManager RideWyvern"),
    );
    let page = |file: &str| dist_page(&format!("data/scripts/ai/others/WyvernManager/{file}"), 701);
    assert_eq!(
        served_html(&mut rx),
        Some(
            page("wyvernmanager-05.html")
                .replace("%strider_level%", "55")
                .replace("%wyvern_fee%", "25")
        )
    );

    // Riding a level-55 strider but without the fee → wyvernmanager-06.
    {
        let p = world.objects.get_component_mut::<Player>(&100).unwrap();
        p.mount_type = 1;
        p.mount_npc_id = 12526;
        p.mount_level = 55;
    }
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script WyvernManager RideWyvern"),
    );
    assert!(
        world
            .objects
            .get_component::<Player>(&100)
            .unwrap()
            .mount_type
            == 1,
        "no crystals, still on the strider"
    );
    drain(&mut rx);

    // With the 25 crystals: the exchange goes through.
    world
        .objects
        .get_component_mut::<Inventory>(&100)
        .unwrap()
        .add_item(&world.data.item_data, 999_001, CRYSTAL_B, 25);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script WyvernManager RideWyvern"),
    );
    {
        let p = world.objects.get_component::<Player>(&100).unwrap();
        assert_eq!(p.mount_type, 2, "now on the wyvern");
        assert_eq!(p.mount_npc_id, 12621);
        assert!(p.is_flying());
    }
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&100)
            .unwrap()
            .count_of(CRYSTAL_B),
        0,
        "the 25-crystal fee was taken"
    );
    assert_eq!(
        world.objects.get_component::<Speeds>(&100).unwrap().run_spd,
        160.0,
        "wyvern ride speed applied (150 + 10 boost)"
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride broadcast"
    );
    assert!(
        pkts.iter()
            .filter_map(|p| decode_npc_html(p))
            .any(|h| h == page("wyvernmanager-04.html")),
        "wyvernmanager-04 (success) served"
    );
}

/// The hero-glow byte's offset in a captured packet, found by clearing the
/// flag and re-building the same packet: exactly one byte moves, and that is
/// the glow (Java `CharInfo`/`UserInfo`'s `isHero() || (isGM() &&
/// GM_HERO_AURA)`). Located rather than hard-coded so the assertions survive
/// a layout change.
fn glow_offsets(world: &mut World, oid: i32) -> (usize, usize) {
    let build = |world: &World| {
        let v = model::PlayerView::of(&world.objects, oid).unwrap();
        let relation = crate::game_loop::character::player_info::calculate_relation(world, v.p);
        (
            network::user_info::user_info(&v, &world.data, &world.cfg.character, relation),
            server_packets::char_info(&v, &[], &[], &Default::default()),
        )
    };
    let was = world
        .objects
        .get_component::<Player>(&oid)
        .unwrap()
        .hero_aura;
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .hero_aura = true;
    let (ui_on, ci_on) = build(world);
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .hero_aura = false;
    let (ui_off, ci_off) = build(world);
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .hero_aura = was;
    let only_diff = |a: &[u8], b: &[u8]| {
        let d: Vec<usize> = moved_bytes(a, b);
        assert_eq!(d.len(), 1, "the glow flag moves exactly one byte");
        d[0]
    };
    (only_diff(&ui_on, &ui_off), only_diff(&ci_on, &ci_off))
}

/// **The hero glow survives mounting.** Java writes the glow byte as
/// `isHero() || (isGM() && GM_HERO_AURA)` in *both* `UserInfo` (the rider's
/// own client) and `CharInfo` (everyone else's), and `Player.mount` neither
/// touches the flag nor suppresses the byte while mounted — so a hero (or a
/// GM with `GMHeroAura=True`) keeps the glow on a wyvern and after landing.
/// Regression test for a field report of the glow vanishing on a wyvern: the
/// flag is on the wire in every state, mounted included.
#[test]
fn hero_glow_survives_mount_for_gm_and_hero() {
    let (mut world, ..) = admin_world();
    world.data.pet_data = dist::pets_owned();
    world.data.npc_data = dist::npcs_owned();
    world.data.gm.hero_aura = true;

    // The GM (glow from GMHeroAura) and a plain player crowned hero, plus an
    // onlooker whose client receives their CharInfo.
    let mut gm_rx = ingame_player_access(&mut world, 1, 8940, 100);
    let mut hero_rx = ingame_player_access(&mut world, 2, 8941, 0);
    let mut ob_rx = ingame_player_access(&mut world, 3, 8942, 0);
    crate::game_loop::admin::hero::set_hero(&mut world, 8941, true);
    assert!(
        world
            .objects
            .get_component::<Player>(&8941)
            .unwrap()
            .hero_aura,
        "a crowned hero glows without being a GM"
    );
    drain(&mut gm_rx);
    drain(&mut hero_rx);
    drain(&mut ob_rx);

    // The GM rides via `//ride_wyvern`; the hero has no admin rights, so they
    // take the script path the WyvernManager uses (Java `Player.mount`).
    for (is_gm, oid, own_rx) in [(true, 8940i32, &mut gm_rx), (false, 8941, &mut hero_rx)] {
        let (ui_off, ci_off) = glow_offsets(&mut world, oid);
        // Unmounted baseline. (`CharInfo` is coalesced 50 ms out, so tick
        // the scheduler before draining the onlooker.)
        crate::game_loop::character::player_info::broadcast_user_info(&mut world, oid);
        advance_ticks(&mut world, 1);
        let (ui, ci) = (
            drain(own_rx).into_iter().find(|p| p[0] == 0x32).unwrap(),
            drain(&mut ob_rx)
                .into_iter()
                .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
                .unwrap(),
        );
        assert_eq!((ui[ui_off], ci[ci_off]), (1, 1), "{oid}: glows on foot");

        // On the wyvern: the mount swaps speeds/collision, the glow stays.
        if is_gm {
            on_packet(&mut world, 1, build_admin("ride_wyvern"));
        } else {
            crate::game_loop::admin::mounts::mount_player(&mut world, oid, 12621, 2);
        }
        assert!(
            world
                .objects
                .get_component::<Player>(&oid)
                .unwrap()
                .is_flying(),
            "{oid}: on the wyvern"
        );
        fn drain_ob_and_own(
            own_rx: &mut UnboundedReceiver<bytes::Bytes>,
            ob_rx: &mut UnboundedReceiver<bytes::Bytes>,
        ) -> (Vec<u8>, Vec<u8>) {
            (
                drain(own_rx)
                    .into_iter()
                    .rev()
                    .find(|p| p[0] == 0x32)
                    .unwrap(),
                drain(ob_rx)
                    .into_iter()
                    .rev()
                    .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
                    .unwrap(),
            )
        }
        advance_ticks(&mut world, 1);
        let (ui, ci) = drain_ob_and_own(own_rx, &mut ob_rx);
        assert_eq!(
            (ui[ui_off], ci[ci_off]),
            (1, 1),
            "{oid}: the glow byte is still set while mounted"
        );

        // And after landing.
        if is_gm {
            on_packet(&mut world, 1, build_admin("unride"));
        } else {
            crate::game_loop::admin::mounts::dismount(&mut world, oid);
        }
        assert_eq!(
            world
                .objects
                .get_component::<Player>(&oid)
                .unwrap()
                .mount_type,
            0,
            "{oid}: dismounted"
        );
        advance_ticks(&mut world, 1);
        let (ui, ci) = drain_ob_and_own(own_rx, &mut ob_rx);
        assert_eq!(
            (ui[ui_off], ci[ci_off]),
            (1, 1),
            "{oid}: the glow byte survives the dismount"
        );
    }
}

/// **`//settruehero` drives its own packet byte, separate from `//sethero`.**
/// Java's `AdminAdmin` has two distinct commands: `sethero` flips `isHero()`
/// (skill tree + the SOCIAL glow byte) while `settruehero` flips `isTrueHero()`
/// — a second flag written as `100 : 0` at the tail of both `CharInfo` and
/// `UserInfo`. The port had aliased the two commands and hard-coded the true
/// hero byte to 0, so the flag could never reach the client.
#[test]
fn settruehero_is_a_separate_flag_from_sethero() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8950, 100);
    let mut ob_rx = ingame_player_access(&mut world, 2, 8951, 0);
    drain(&mut gm_rx);
    drain(&mut ob_rx);
    // Java's `settruehero` needs a target (INVALID_TARGET otherwise); self.
    world.objects.add_components(&8950, TargetRef(Some(8950)));

    let true_hero_byte = |pk: &[u8]| pk[pk.len() - 3]; // …trueHero, hairAccessory, abilityPoints
    crate::game_loop::character::player_info::broadcast_user_info(&mut world, 8950);
    advance_ticks(&mut world, 1);
    let before = drain(&mut ob_rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
        .unwrap();
    assert_eq!(true_hero_byte(&before), 0, "off by default, as in Java");

    on_packet(&mut world, 1, build_admin("settruehero"));
    {
        let p = world.objects.get_component::<Player>(&8950).unwrap();
        assert!(p.true_hero, "the flag flipped");
        assert!(!p.is_hero, "and it did NOT touch isHero()");
    }
    advance_ticks(&mut world, 1);
    let after = drain(&mut ob_rx)
        .into_iter()
        .rev()
        .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
        .unwrap();
    assert_eq!(true_hero_byte(&after), 100, "Java writes 100, not 1");

    // Toggling back clears it (Java `setTrueHero(!isTrueHero())`).
    on_packet(&mut world, 1, build_admin("settruehero"));
    assert!(
        !world
            .objects
            .get_component::<Player>(&8950)
            .unwrap()
            .true_hero
    );
}
fn moved_bytes(base: &[u8], sitting: &[u8]) -> Vec<usize> {
    base.iter()
        .zip(sitting)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| i)
        .collect()
}
/// **`CharInfo` carries the states an onlooker can only learn from it.** Java
/// fills sitting / in-combat / dead / pvp-flag / noble / cursed-weapon /
/// clan-crest / clan-reputation from live state inside the packet ctor; the
/// port had them hard-coded to 0, so a player who walked into view of someone
/// sitting, flagged or dead saw them standing, clean and alive.
#[test]
fn char_info_reflects_live_player_state() {
    let (mut world, ..) = admin_world();
    let _gm = ingame_player_access(&mut world, 1, 8960, 100);
    let mut ob_rx = ingame_player_access(&mut world, 2, 8961, 0);
    drain(&mut ob_rx);

    // Content test, not a timing one — call the coalesced task's body
    // directly rather than waiting out the 50 ms window.
    let snapshot = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        crate::game_loop::character::player_info::broadcast_char_info_now(world, 8960);
        drain(rx)
            .into_iter()
            .rev()
            .find(|p| p[0] == server_packets::opcodes::CHAR_INFO)
            .expect("CharInfo")
    };
    let base = snapshot(&mut world, &mut ob_rx);

    // Sit down + flag for PvP: both bytes must move.
    {
        let p = world.objects.get_component_mut::<Player>(&8960).unwrap();
        p.sitting = true;
        p.is_noble = true;
    }
    world.objects.add_components(
        &8960,
        model::components::combat::PvpState {
            flag: 1,
            ..Default::default()
        },
    );
    let sitting = snapshot(&mut world, &mut ob_rx);
    let moved: Vec<usize> = moved_bytes(&base, &sitting);
    assert_eq!(
        moved.len(),
        3,
        "exactly the sitting, pvp-flag and noble bytes changed"
    );
    assert!(
        moved.iter().all(|&i| sitting[i] == 1 || base[i] == 1),
        "each flipped between 0 and 1"
    );

    // Dying flips the alike-dead byte (Java `isAlikeDead`).
    world
        .objects
        .get_component_mut::<Vitals>(&8960)
        .unwrap()
        .dead = true;
    let dead = snapshot(&mut world, &mut ob_rx);
    let dead_moved: Vec<usize> = moved_bytes(&sitting, &dead);
    assert_eq!(dead_moved.len(), 1, "only the alike-dead byte changed");
    assert_eq!(dead[dead_moved[0]], 1);
}

/// **A model swap must not eat the character's visual effects.** Field report:
/// a hidden GM who mounts a strider and dismounts is still invisible, but the
/// STEALTH glow is gone from their own view — and Java does the same, because
/// `Player.dismount()` sends `Ride` + `broadcastUserInfo()` and never calls
/// `updateAbnormalVisualEffects`. The client rebuilds the actor around the new
/// model and starts it with no visuals, so the list has to be *re-sent, and
/// late* — Java schedules its own refresh 50 ms out rather than inline.
#[test]
fn mounting_and_dismounting_resend_the_visual_effects() {
    use data::model::skill::abnormal::STEALTH_CLIENT_ID;
    let (mut world, ..) = admin_world();
    world.data.pet_data = dist::pets_owned();
    world.data.npc_data = dist::npcs_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8980, 100);

    // Hide: the GM is invisible and their client knows to draw STEALTH.
    on_packet(&mut world, 1, build_admin("hide on"));
    drain(&mut gm_rx);

    let stealth_packet = |pkts: &[Vec<u8>]| {
        pkts.iter().any(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes(p[1..3].try_into().unwrap())
                    == server_packets::opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT
                && p.windows(2).any(|w| w == STEALTH_CLIENT_ID.to_le_bytes())
        })
    };

    for step in ["ride_strider", "unride"] {
        on_packet(&mut world, 1, build_admin(step));
        // Nothing in the same batch as the model swap — that packet would be
        // applied to the actor the client is tearing down.
        let immediate = drain(&mut gm_rx);
        assert!(
            !stealth_packet(&immediate),
            "{step}: the visual list must not ride along with the swap"
        );
        // One tick later (Java's 50 ms) it arrives.
        advance_ticks(&mut world, 1);
        assert!(
            stealth_packet(&drain(&mut gm_rx)),
            "{step}: the visual list is re-sent after the actor is rebuilt"
        );
        assert!(
            world
                .objects
                .get_component::<AdminFlags>(&8980)
                .is_some_and(|f| f.hidden),
            "{step}: still invisible throughout"
        );
    }
}

/// `AllowRideMountsDuringSiege = False` (this dist) has three consumers, two of
/// which are reachable here: `Player.mount` refuses inside a live siege zone,
/// (telling the rider so, unless they are the castle lord on a Strider) and
/// `SiegeZone.onEnter` dismounts a rider who walks in.
#[test]
fn a_siege_zone_refuses_and_strips_mounts() {
    use data::model::components::space::ZoneFlags;

    let (mut world, _tx, _db, _l) = test_world();
    world.cfg.feature.allow_ride_mounts_during_siege = false;
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    // Give the strider a template so the mount's collision swap resolves.
    register_npc(&mut world, 12526, "Npc", 55);

    // Inside a live siege zone the mount is simply refused.
    world
        .objects
        .get_component_mut::<ZoneFlags>(&3001)
        .unwrap()
        .in_active_siege = true;
    assert!(
        !crate::game_loop::admin::mounts::mount_player(&mut world, 3001, 12526, 1),
        "no mounting inside a siege"
    );
    assert!(
        !world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .is_mounted(),
        "and nothing was applied"
    );

    // Outside it, the same mount works…
    world
        .objects
        .get_component_mut::<ZoneFlags>(&3001)
        .unwrap()
        .in_active_siege = false;
    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, 3001, 12526, 1
    ));
    assert!(
        world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .is_mounted()
    );

    // …until the siege catches up with the rider, which dismounts them
    // (`SiegeZone.onEnter`, reached from `refresh_siege_zone_flag`).
    zones::dismount_for_siege(&mut world, 3001, 0);
    assert!(
        !world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .is_mounted(),
        "SiegeZone.onEnter dismounts"
    );
}

/// A strider template with a feed row, so the mount feed clock has data.
fn register_strider_with_feed(world: &mut World, max_meal: i32, normal: i32, battle: i32) {
    register_npc(world, 12526, "Npc", 55);

    let mut levels = rustc_hash::FxHashMap::default();
    levels.insert(
        55,
        data::pet_data::PetLevel {
            max_meal,
            consume_meal_in_normal: normal,
            consume_meal_in_battle: battle,
            ride_run_spd: 180.0,
            ride_walk_spd: 90.0,
            ..Default::default()
        },
    );
    world
        .data
        .pet_data
        .insert_for_test(data::pet_data::PetTemplate {
            npc_id: 12526,
            hungry_limit: 55,
            levels,
            ..Default::default()
        });
}

/// Java `Player.startFeed` + `PetFeedTask`: mounting fills the gauge, each 10 s
/// tick burns `consume_meal_in_normal`, and the tick that cannot cover the cost
/// force-dismounts with "You are out of feed."
#[test]
fn the_mount_feed_gauge_drains_and_force_dismounts() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    // `setMount(npcId, getLevel())` on this path, so the rider's level selects
    // the mount's feed row.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 55;
    // 25 meal, 10 per tick: full → 15 → 5 → out of feed on the third tick.
    register_strider_with_feed(&mut world, 25, 10, 20);

    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, 3001, 12526, 1
    ));
    let feed = |w: &World| w.objects.get_component::<Player>(&3001).unwrap().mount_feed;
    assert_eq!(feed(&world), 25, "the bar starts full with no pet out");
    // The gauge goes out with the mount.
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SETUP_GAUGE),
        "SetupGauge sent on mounting"
    );

    {
        let due = world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    assert_eq!(feed(&world), 15, "one tick burns the normal rate");
    {
        let due = world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    assert_eq!(feed(&world), 5);

    // 5 left, 10 needed → the mount is cancelled.
    drain(&mut rx);
    {
        let due = world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    assert!(
        !world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .is_mounted(),
        "out of feed → dismounted"
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&sm_ids::YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED),
        "the cancellation message is sent"
    );
}

/// The `Feed` effect's `ride` param tops up a **rider's** gauge (its `normal`
/// param feeds a summoned pet instead), clamped to the mount's maximum.
#[test]
fn mount_food_refills_the_riders_gauge() {
    let (mut world, _tx, _db, _l) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 55;
    register_strider_with_feed(&mut world, 25, 10, 20);
    crate::game_loop::admin::mounts::mount_player(&mut world, 3001, 12526, 1);
    {
        let due = world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    {
        let due = world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    let feed = |w: &World| w.objects.get_component::<Player>(&3001).unwrap().mount_feed;
    assert_eq!(feed(&world), 5, "two ticks burned");

    // The food item's skill: `<effect name="Feed" normal=… ride=… wyvern=…/>`.
    let food = Skill {
        id: 9100,
        level: 1,
        effects: vec![model::skill::effects::SkillEffect::Feed {
            normal: 100,
            ride: 12,
            wyvern: 99,
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, 3001, 3001, &food);
    assert_eq!(feed(&world), 17, "the `ride` param, not `normal`");

    // A second helping clamps at the maximum rather than overfilling.
    effects::apply_skill_effects(&mut world, 3001, 3001, &food);
    assert_eq!(feed(&world), 25, "clamped to max_meal");
}

/// `teleToLocation`: `int z = _isFlying ? zValue : GeoEngine.getHeight(…)` —
/// a wyvern rider teleported into the air stays there; a walker is put on
/// the ground. Both are lifted by 5.
#[test]
fn a_flying_rider_keeps_its_height_on_a_teleport() {
    let (mut world, ..) = test_world();
    let mut engine = geo::GeoEngine::empty();
    engine.set_region(11, 10, geo::synthetic_region(|_, _| (0, geo::NSWE_ALL)));
    let (x, y) = (
        engine.get_world_x(11 * geo::region::REGION_CELLS_X + 5),
        engine.get_world_y(10 * geo::region::REGION_CELLS_Y + 5),
    );
    world.geo = std::sync::Arc::new(engine);
    let _rx = ingame_player(&mut world, 1, 8921, 0, 0, 0);
    let z_after = |world: &mut World, mount_type: u8| {
        world
            .objects
            .get_component_mut::<Player>(&8921)
            .unwrap()
            .mount_type = mount_type;
        crate::game_loop::death::teleport_player(world, 8921, x, y, 3000);
        crate::game_loop::death::handle_appearing(world, 1);
        world
            .objects
            .get_component::<data::model::components::space::Position>(&8921)
            .unwrap()
            .z
    };
    assert_eq!(z_after(&mut world, 2), 3005, "the wyvern stays aloft");
    assert_eq!(z_after(&mut world, 0), 5, "on foot it lands");
}
