use super::*;
use crate::game_loop::character::player_info;
use crate::game_loop::combat::pvp;
use crate::game_loop::npc::doors;
use data::model::siege::Siege;

fn siege_in_progress(castle_id: i32) -> Siege {
    let mut siege = Siege::new(castle_id);
    siege.in_progress = true;
    siege
}

/// (auto-attackable, relation bits) for the RelationChanged about `about`:
/// the `SEND_MULTI` form, whose first entry starts after the count.
fn relation_about(pkts: &[Vec<u8>], about: i32) -> Option<(u8, i32)> {
    let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    pkts.iter()
        .find(|p| {
            p[0] == server_packets::opcodes::RELATION_CHANGED && p[1] == 0x04 && int(p, 4) == about
        })
        .map(|p| (p[12], int(p, 8)))
}

/// Melee-attacking a player inside a peace zone is refused with the peaceful-
/// zone message (`Creature.onForcedAttack`), and no attack intent is set;
/// outside one the same attack sets it (the swing then flags the attacker on
/// landing, covered by the combat path).
#[test]
fn melee_on_a_player_is_refused_only_in_a_peace_zone() {
    use data::model::PlayerIntent;
    use data::model::components::space::ZoneFlags;
    let (mut world, ..) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 5002, 30, 0, 0);
    for oid in [5001, 5002] {
        world.comp_mut::<ZoneFlags>(oid).mask = data::zone_data::ZoneKind::Peace.bit();
    }
    combat::start_attack_intent(&mut world, 1, 5001, 5002);

    assert!(
        !world.objects.has_component::<Intent>(&5001),
        "no attack intent in a peace zone"
    );
    assert_eq!(
        sm_id(&a_rx.try_recv().unwrap()),
        server_packets::sm_ids::YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE
    );
    assert_eq!(
        a_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );

    for oid in [5001, 5002] {
        world.comp_mut::<ZoneFlags>(oid).mask = 0;
    }
    combat::start_attack_intent(&mut world, 1, 5001, 5002);
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&5001).map(|i| i.0),
            Some(PlayerIntent::Attack {
                target_object_id: 5002
            })
        ),
        "attack intent against the player target",
    );
}

/// Hostile casts between players are refused while either side stands in a
/// peace zone (`Enemy`/`EnemyOnly.java` → SM 2167), and go through once both
/// stand outside; friendly skills still land either way. Revalidation pushes
/// the peace compass code.
#[test]
fn peace_zone_blocks_hostile_casts_between_players() {
    use server_packets::compass_zone;
    for (what, caster_x, target_x, refused) in [
        ("both inside", 100, 150, true),
        ("only the target inside", 0, 100, true),
        ("only the caster inside", 100, 0, true),
        ("both outside", 0, 30, false),
    ] {
        let (mut world, ..) = cast_test_world();
        insert_zone(
            &mut world,
            data::zone_data::ZoneKind::Peace,
            60,
            200,
            -500,
            500,
        );
        let mut a_rx = ingame_caster(&mut world, 1, 3001, caster_x, 0);
        let mut b_rx = ingame_caster(&mut world, 2, 3002, target_x, 0);
        zones::revalidate_zone(&mut world, 3001, true);
        zones::revalidate_zone(&mut world, 3002, true);

        // The initial revalidate reports the compass code.
        let compass: Vec<_> = drain(&mut a_rx)
            .iter()
            .filter_map(|p| compass_code(p))
            .collect();
        let code = if caster_x == 100 {
            compass_zone::PEACE
        } else {
            compass_zone::GENERAL
        };
        assert_eq!(compass, [code], "{what}");

        handle_action(&mut world, 1, &action_body(3002, 0));
        drain(&mut a_rx);
        drain(&mut b_rx);

        // Force-use nuke on the player target.
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
        assert_eq!(
            world.objects.has_component::<Casting>(&3001),
            !refused,
            "{what}"
        );
        if !refused {
            continue;
        }
        assert_eq!(
            sm_id(&a_rx.try_recv().unwrap()),
            server_packets::sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE,
            "{what}"
        );
        assert_eq!(
            a_rx.try_recv().unwrap()[0],
            server_packets::opcodes::ACTION_FAIL,
            "{what}"
        );
        assert!(
            b_rx.try_recv().is_err(),
            "{what}: the target hears nothing about the refused cast"
        );

        // A friendly skill (Battle Heal, TARGET type) is not gated.
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
        assert!(
            world.objects.has_component::<Casting>(&3001),
            "{what}: heal must start casting"
        );
    }
}

/// Entering/leaving a `WaterZone` flips the swim-speed branch
/// (`Creature.getMoveSpeed`'s water case) and re-broadcasts `UserInfo`,
/// with the compass staying GENERAL.
#[test]
fn water_zone_flips_swim_state_and_speeds() {
    let (mut world, ..) = cast_test_world();
    insert_zone(
        &mut world,
        data::zone_data::ZoneKind::Water,
        5000,
        6000,
        -500,
        500,
    );
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    {
        let speeds = world.comp_mut::<Speeds>(3001);
        speeds.run_spd = 120.0;
        speeds.swim_run_spd = 50.0;
    }
    zones::revalidate_zone(&mut world, 3001, true);
    let pkts = drain(&mut rx);
    assert_eq!(
        pkts.iter()
            .filter_map(|p| compass_code(p))
            .collect::<Vec<_>>(),
        vec![server_packets::compass_zone::GENERAL],
        "the first revalidate pushes GENERAL (Java's _lastCompassZone starts at 0; \
         without a valid code the client won't open the world map)"
    );
    assert_eq!(world.comp::<Speeds>(3001).move_speed(), 120.0);

    // Wade in: swim speeds take over and a fresh UserInfo goes out.
    world.position_mut(3001).x = 5500;
    zones::revalidate_zone(&mut world, 3001, false);
    let speeds = *world.comp::<Speeds>(3001);
    assert!(speeds.swimming);
    assert_eq!(speeds.move_speed(), 50.0);
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter().any(|p| p[0] == 0x32),
        "UserInfo re-broadcast on water enter"
    );
    assert!(
        pkts.iter().all(|p| compass_code(p).is_none()),
        "water does not change the compass"
    );

    // Wade out: ground speeds return.
    world.position_mut(3001).x = 0;
    zones::revalidate_zone(&mut world, 3001, false);
    let speeds = *world.comp::<Speeds>(3001);
    assert!(!speeds.swimming);
    assert_eq!(speeds.move_speed(), 120.0);
    assert!(drain(&mut rx).iter().any(|p| p[0] == 0x32));
}

/// `SiegeZone.onEnter`/`onExit`: entering an active siege zone sends the
/// combat-zone message (no flag while inside); leaving sends the exit message
/// and raises the PvP flag, which then blinks out.
#[test]
fn siege_zone_combat_messages_and_leave_flag() {
    use data::model::components::combat::PvpState;
    use data::model::components::space::ZoneFlags;
    let (mut world, ..) = cast_test_world();
    insert_siege_zone(&mut world, 3, 5000, 6000, -500, 500);
    world.sieges.insert(3, siege_in_progress(3));
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0); // outside
    zones::revalidate_zone(&mut world, 3001, true); // baseline, no transition
    drain(&mut rx);

    // Enter the active siege zone → combat-zone message, still unflagged.
    world.position_mut(3001).x = 5500;
    zones::revalidate_zone(&mut world, 3001, false);
    assert!(world.comp::<ZoneFlags>(3001).in_active_siege);
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE),
        "entered-combat-zone message"
    );
    assert_eq!(world.comp::<PvpState>(3001).flag, 0, "no flag while inside");

    // Leave → exit message + the flag is raised (the leave-blink).
    world.position_mut(3001).x = 0;
    zones::revalidate_zone(&mut world, 3001, false);
    assert!(!world.comp::<ZoneFlags>(3001).in_active_siege);
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE),
        "left-combat-zone message"
    );
    assert_eq!(
        world.comp::<PvpState>(3001).flag,
        1,
        "flagged on leaving the siege zone"
    );
}

/// Entering an active siege zone broadcasts the attackable relation both ways
/// with everyone already in the zone — without it the client never shows
/// combatants as attackable.
///
/// **The siege *icon* is a different question from attackability.** Java's
/// `getRelation` sets INSIEGE off the viewer's own `_siegeState`, which only a
/// registered participant has, while `isAutoAttackable` makes the whole active
/// siege zone hostile (its "siege PvP zone" arm). So two clanless bystanders
/// caught in the battlefield *are* attackable but carry **no** siege bits —
/// which is what this asserts, and what the port used to get wrong by deriving
/// the icon from the zone.
#[test]
fn siege_zone_broadcasts_attackable_relation_on_enter() {
    let (mut world, ..) = cast_test_world();
    insert_siege_zone(&mut world, 3, 5000, 6000, -500, 500);
    world.sieges.insert(3, siege_in_progress(3));
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 5500, 0); // already inside
    zones::revalidate_zone(&mut world, 3001, true);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 0, 0); // outside
    zones::revalidate_zone(&mut world, 3002, true);
    drain(&mut a_rx);
    drain(&mut b_rx);

    // B walks into the active siege zone (keep its region cell in sync).
    world.position_mut(3002).x = 5500;
    world.set_player_region(3002, data::model::region::region_of(5500, 0, 0));
    zones::revalidate_zone(&mut world, 3002, false);

    let (a_attackable, a_rel) = relation_about(&drain(&mut a_rx), 3002).expect("A is told about B");
    let (b_attackable, b_rel) = relation_about(&drain(&mut b_rx), 3001).expect("B is told about A");
    assert_eq!(a_attackable, 1, "A sees B as attackable");
    assert_eq!(b_attackable, 1, "B sees A as attackable");
    assert_eq!(
        a_rel & (0x200 | 0x1000),
        0,
        "…but with no siege bits: neither is registered for this siege"
    );
    assert_eq!(b_rel & (0x200 | 0x1000), 0);

    // Give them opposing sides and the icon appears: INSIEGE both ways, ENEMY
    // because the states differ, and ATTACKER on the besieger's own crown.
    world.player_mut(3001).siege_state = 2;
    world.player_mut(3002).siege_state = 1;
    pvp::broadcast_siege_relation(&world, 3002);
    let (_, rel) = relation_about(&drain(&mut a_rx), 3002).expect("A is told about B again");
    assert_eq!(
        rel & (0x200 | 0x1000 | 0x400),
        0x200 | 0x1000 | 0x400,
        "INSIEGE | ENEMY | ATTACKER for an attacker seen by a defender"
    );
}

/// A clan leader's siege `RelationChanged` carries the leader bit (`0x80`,
/// `RELATION_LEADER`) that draws the on-head crown — the RelationChanged layout,
/// distinct from UserInfo's (where the leader bit is `0x40`).
#[test]
fn siege_relation_carries_clan_leader_crown_bit() {
    let (mut world, ..) = cast_test_world();
    insert_siege_zone(&mut world, 3, 5000, 6000, -500, 500);
    world.sieges.insert(3, siege_in_progress(3));
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 5500, 0); // clan leader, inside
    {
        let p = world.player_mut(3001);
        p.clan_id = 42;
        p.clan_leader = true;
    }
    zones::revalidate_zone(&mut world, 3001, true);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 0, 0); // outside
    zones::revalidate_zone(&mut world, 3002, true);
    drain(&mut a_rx);
    drain(&mut b_rx);

    // B walks into the active siege zone; the relation broadcast about the leader
    // (3001) must set the crown bit alongside the siege enemy bits.
    world.position_mut(3002).x = 5500;
    world.set_player_region(3002, data::model::region::region_of(5500, 0, 0));
    zones::revalidate_zone(&mut world, 3002, false);

    // RELATION_LEADER (crown).
    let (_, rel) = relation_about(&drain(&mut b_rx), 3001).expect("B is told about the leader");
    assert!(
        rel & 0x80 != 0,
        "the leader's siege RelationChanged sets the 0x80 crown bit"
    );
}

/// The UserInfo relation's in-siege bit (0x80 — the siege crown) is set for a
/// registered siege participant standing in the active siege zone, and only
/// then: not for a non-participant in the same zone, and not once the siege ends.
#[test]
fn user_info_relation_sets_in_siege_crown_bit_for_participant() {
    use data::model::siege::SiegeClanType;
    let (mut world, ..) = cast_test_world();
    insert_siege_zone(&mut world, 3, 5000, 6000, -500, 500);
    world.sieges.insert(3, {
        let mut s = siege_in_progress(3);
        s.add_clan(77, SiegeClanType::Attacker);
        s
    });
    // Registered attacker (clan 77) and a non-participant (clan 88), both inside.
    let _rx = ingame_caster(&mut world, 1, 3001, 5500, 0);
    world.player_mut(3001).clan_id = 77;
    let _rx2 = ingame_caster(&mut world, 2, 3002, 5500, 0);
    world.player_mut(3002).clan_id = 88;

    let rel = |world: &World, oid: i32| {
        let p = world.player(oid).clone();
        player_info::calculate_relation(world, &p)
    };
    assert!(
        rel(&world, 3001) & 0x80 != 0,
        "registered participant in the active siege zone gets the crown bit"
    );
    assert!(
        rel(&world, 3002) & 0x80 == 0,
        "a non-participant in the zone does not"
    );

    // Siege no longer in progress → the bit clears.
    world.sieges.get_mut(&3).unwrap().in_progress = false;
    assert!(
        rel(&world, 3001) & 0x80 == 0,
        "the crown bit clears once the siege ends"
    );
}

/// The 100-unit revalidation filter: a small drift does not re-run the zone
/// query (the water flag stays stale until a real move), a forced call does.
#[test]
fn zone_revalidation_distance_filter() {
    let (mut world, ..) = cast_test_world();
    insert_zone(
        &mut world,
        data::zone_data::ZoneKind::Water,
        5000,
        6000,
        -500,
        500,
    );
    let _rx = ingame_caster(&mut world, 1, 3001, 5990, 0);
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(world.comp::<Speeds>(3001).swimming);

    // A 50-unit drift out of the zone edge: unforced revalidate is skipped.
    world.position_mut(3001).x = 6040;
    zones::revalidate_zone(&mut world, 3001, false);
    assert!(
        world.comp::<Speeds>(3001).swimming,
        "filtered — still stale"
    );
    zones::revalidate_zone(&mut world, 3001, true);
    assert!(!world.comp::<Speeds>(3001).swimming, "forced — recomputed");
}

/// Enter-world burst includes StaticObjectInfo + DoorStatusUpdate for a
/// nearby door (and nothing for a far one).
#[test]
fn enter_world_sends_door_info_for_nearby_doors() {
    let (mut world, ..) = test_world();
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, data::door_data::DoorOpenMethod::None),
    );
    let mut far = test_door(9002, data::door_data::DoorOpenMethod::None);
    far.x = 50_000;
    far.node_x = [49_998, 50_002, 50_002, 49_998];
    crate::game_loop::npc::doors::spawn_door_for_test(&mut world, far);

    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    visibility::on_enter_world(&world, 1, 3001);
    let pkts = drain(&mut rx);
    let so: Vec<_> = pkts.iter().filter(|p| is_static_object_info(p)).collect();
    let dsu: Vec<_> = pkts.iter().filter(|p| is_door_status(p)).collect();
    assert_eq!(so.len(), 1, "only the nearby door renders");
    assert_eq!(dsu.len(), 1);
    assert_eq!(door_packet_closed(so[0]), 1, "closed by default");
    // StaticObjectInfo leads with the door template id.
    assert_eq!(i32::from_le_bytes(so[0][1..5].try_into().unwrap()), 9001);
}

/// A closed door refuses casts through it (SM 181 via `can_see_target`);
/// opening it broadcasts the state change and un-blocks the cast.
#[test]
fn closed_door_blocks_cast_los_until_opened() {
    let (mut world, ..) = cast_test_world();
    let door_oid = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, data::door_data::DoorOpenMethod::None),
    );
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 200, 0);

    handle_action(&mut world, 1, &action_body(3002, 0));
    drain(&mut a_rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert_eq!(
        sm_id(&a_rx.try_recv().unwrap()),
        server_packets::sm_ids::CANNOT_SEE_TARGET
    );
    assert!(!world.objects.has_component::<Casting>(&3001));

    // Open the door: both nearby players get the status packets…
    doors::open_door(&mut world, door_oid);
    let pkts = drain(&mut a_rx);
    assert!(
        pkts.iter()
            .any(|p| is_static_object_info(p) && door_packet_closed(p) == 0)
    );
    assert!(
        pkts.iter()
            .any(|p| is_door_status(p) && door_packet_closed(p) == 0)
    );

    // …and the cast now starts.
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(world.objects.has_component::<Casting>(&3001));
}

/// A script-opened door with a `closeTime` shuts itself (`AutoClose`), and
/// a re-close before the timer makes the stale task a no-op.
#[test]
fn opened_door_auto_closes_after_close_time() {
    let (mut world, ..) = test_world();
    let door_oid = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, data::door_data::DoorOpenMethod::None),
    );

    doors::open_door(&mut world, door_oid);
    assert!(world.geo.doors.is_open(9001));
    // closeTime = 2 s = 20 ticks.
    advance_ticks(&mut world, 19);
    assert!(world.geo.doors.is_open(9001));
    advance_ticks(&mut world, 1);
    assert!(!world.geo.doors.is_open(9001), "auto-closed");

    // Re-open, close by hand, then let the (stale) auto-close fire: no flip.
    doors::open_door(&mut world, door_oid);
    doors::close_door(&mut world, door_oid);
    doors::open_door(&mut world, door_oid);
    doors::close_door(&mut world, door_oid);
    assert!(!world.geo.doors.is_open(9001));
    advance_ticks(&mut world, 40);
    assert!(
        !world.geo.doors.is_open(9001),
        "stale auto-close is a no-op"
    );
}

/// BY_TIME doors cycle on their own: closed → open after `closeTime`,
/// open → closed after `openTime` (Java `TimerOpen`), forever.
#[test]
fn by_time_door_cycles() {
    let (mut world, ..) = test_world();
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, data::door_data::DoorOpenMethod::ByTime),
    );
    doors::start_time_cycles(&mut world);

    assert!(!world.geo.doors.is_open(9001));
    // Initial delay while closed = closeTime (2 s).
    advance_ticks(&mut world, 20);
    assert!(world.geo.doors.is_open(9001), "opened by the cycle");
    // Now open: next toggle after closeTime (2 s) per TimerOpen's delay pick.
    advance_ticks(&mut world, 20);
    assert!(!world.geo.doors.is_open(9001), "closed again");
    // Closed: next toggle after openTime (3 s).
    advance_ticks(&mut world, 30);
    assert!(world.geo.doors.is_open(9001), "cycle keeps running");
}

/// Static objects (town maps/thrones) render on enter world with the Java
/// `StaticObjectInfo(StaticObject)` field shape, scoped by region.
#[test]
fn enter_world_sends_static_object_info_nearby() {
    let (mut world, ..) = test_world();
    world
        .data
        .static_object_data
        .objects
        .push(data::static_object_data::StaticObjectTemplate {
            id: 17250001,
            name: "town_map".into(),
            kind: 0,
            texture: String::new(),
            map: (0, 0),
            x: 100,
            y: 100,
            z: 0,
        });
    world
        .data
        .static_object_data
        .objects
        .push(data::static_object_data::StaticObjectTemplate {
            id: 17250002,
            name: "far_map".into(),
            kind: 0,
            texture: String::new(),
            map: (0, 0),
            x: 60_000,
            y: 60_000,
            z: 0,
        });
    crate::game_loop::space::static_objects::spawn_static_objects(&mut world);

    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    visibility::on_enter_world(&world, 1, 3001);
    let pkts = drain(&mut rx);
    let so: Vec<_> = pkts.iter().filter(|p| is_static_object_info(p)).collect();
    assert_eq!(so.len(), 1, "only the nearby panel renders");
    assert_eq!(
        i32::from_le_bytes(so[0][1..5].try_into().unwrap()),
        17250001
    );
    // type field (offset 9..13) is 0, targetable (13..17) is 1.
    assert_eq!(i32::from_le_bytes(so[0][9..13].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(so[0][13..17].try_into().unwrap()), 1);
}

/// Java `Creature.isInsidePeaceZone(attacker, target)` in full: a servitor
/// standing in town is as protected as its owner (playable on either side),
/// and an attacker whose access level has `allowPeaceAttack` is let through.
#[test]
fn peace_zone_covers_summons_and_yields_to_allow_peace_attack() {
    let (mut world, ..) = admin_world();
    insert_zone(
        &mut world,
        data::zone_data::ZoneKind::Peace,
        -500,
        500,
        -500,
        500,
    );
    // Attackers outside the zone, the owner and its servitor inside it.
    let _user = ingame_player_access(&mut world, 1, 3001, 0);
    let _gm = ingame_player_access(&mut world, 2, 3002, 100);
    let _owner = ingame_player_access(&mut world, 3, 3003, 0);
    for (oid, x) in [(3001, 2000), (3002, 2000), (3003, 0)] {
        world.position_mut(oid).x = x;
        zones::revalidate_zone(&mut world, oid, true);
    }
    let summon = 9_100;
    add_test_npc(&mut world, summon, 12077, "Servitor", 5, 100, 0, 0);
    world.set_summon_owner(summon, servitor_of(3003));
    assert!(world.data.admin.access_level(100).allow_peace_attack);

    assert!(zones::is_inside_peace_zone(&world, 3001, 3003), "the owner");
    assert!(
        zones::is_inside_peace_zone(&world, 3001, summon),
        "a servitor in town is protected too"
    );
    assert!(
        zones::is_inside_peace_zone(&world, summon, 3001),
        "and a servitor in town cannot strike out of it"
    );
    assert!(
        !zones::is_inside_peace_zone(&world, 3002, summon),
        "allowPeaceAttack lets the GM through"
    );
    assert!(
        !zones::is_inside_peace_zone(&world, 3002, 3003),
        "allowPeaceAttack lets the GM through"
    );
}

/// A castle door during its siege: `Door.isEnemy()` (residence door, active
/// siege zone, HP shown) and `getDamage()`'s crack grade reach the client,
/// and `broadcastStatusUpdate` sends the residence door's `StaticObjectInfo`
/// targetable even to a non-GM. Outside any residence the grade stays 0.
#[test]
fn a_castle_door_under_siege_is_an_enemy_with_cracks() {
    let (mut world, ..) = test_world();
    let mut template = test_door(9001, data::door_data::DoorOpenMethod::None);
    template.show_hp = true;
    let door_oid = crate::game_loop::npc::doors::spawn_door_for_test(&mut world, template);
    world.comp_mut::<model::door::Door>(door_oid).current_hp = 500;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    let int = |p: &[u8], at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    // No residence: no cracks, not an enemy, the plain (untargetable) info.
    doors::broadcast_status(&world, door_oid);
    let pkts = drain(&mut rx);
    let dsu = pkts.iter().find(|p| is_door_status(p)).unwrap();
    assert_eq!((int(dsu, 9), int(dsu, 13)), (0, 0), "damage grade, isEnemy");
    let so = pkts.iter().find(|p| is_static_object_info(p)).unwrap();
    assert_eq!(int(so, 13), 0, "untargetable");

    insert_siege_zone(&mut world, 3, -500, 500, -500, 500);
    world.sieges.insert(3, siege_in_progress(3));
    doors::broadcast_status(&world, door_oid);
    let pkts = drain(&mut rx);
    let dsu = pkts.iter().find(|p| is_door_status(p)).unwrap();
    assert_eq!(int(dsu, 9), 3, "half HP: the third crack");
    assert_eq!(int(dsu, 13), 1, "an enemy door while the siege runs");
    let so = pkts.iter().find(|p| is_static_object_info(p)).unwrap();
    assert_eq!(int(so, 13), 1, "a residence door is sent targetable");
}
