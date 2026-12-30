//! The servitor itself: summoning and dismissing, following and attack
//! orders, summon info, lifetime and upkeep, the leash, the passive/defending
//! modes, betrayal, and the siege weapon's faster upkeep.

use super::*;

/// A servitor spawns at its owner, is linked back to them, and starts at full
/// HP/MP (Java's `setCurrentHp(getMaxHp())`).
#[test]
fn summoning_spawns_a_servitor_owned_by_the_caster() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 100, 200);

    // `new Summon`: `Rnd.get(-100, 100)` on x, then on y.
    world.force_rolls([150, 30]);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).expect("summoned");

    let link = world
        .objects
        .get_component::<ServitorOf>(&oid)
        .expect("linked to its owner");
    assert_eq!(link.owner_object_id, OWNER);
    assert_eq!(
        link.reference_skill, 283,
        "remembers the skill that summoned it"
    );

    let pos = world.objects.get_component::<Position>(&oid).unwrap();
    assert_eq!(
        (pos.x, pos.y),
        (100 + 50, 200 - 70),
        "spawns up to 100 units off its owner, by the world's dice"
    );

    let v = world.objects.get_component::<Vitals>(&oid).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "full HP");
    assert_eq!(v.cur_mp, v.max_mp as f64, "full MP");

    assert_eq!(
        first_servitor(&world, OWNER),
        Some(oid),
        "found by owner lookup"
    );
}

/// Java unsummons any existing servitor before spawning the new one, so
/// re-casting **swaps** rather than stacking.
#[test]
fn resummoning_replaces_rather_than_stacks() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);

    let first = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let second = summon_servitor(&mut world, OWNER, PANTHER + 1, 283, 1200, 0, 0).unwrap();

    assert_ne!(first, second, "a genuinely new entity");
    assert!(
        world.objects.get_component::<ServitorOf>(&first).is_none(),
        "the first one is gone"
    );
    assert_eq!(
        first_servitor(&world, OWNER),
        Some(second),
        "only the newest remains"
    );
}

/// Unsummoning removes the servitor from the world entirely.
#[test]
fn unsummoning_removes_the_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();

    assert_eq!(unsummon(&mut world, oid), Some(oid));
    assert_eq!(first_servitor(&world, OWNER), None, "no servitor left");
    assert!(
        world.objects.get_component::<Vitals>(&oid).is_none(),
        "and the entity is despawned"
    );
}

/// Unsummoning something that is not a summon is a no-op rather than an
/// error.
#[test]
fn unsummoning_nothing_is_harmless() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    assert_eq!(unsummon(&mut world, OWNER), None);
}

/// Only players summon (Java's `if (!effected.isPlayer()) return`).
#[test]
fn an_npc_cannot_summon() {
    let (mut world, _db, _l) = servitor_world();
    add_test_npc(&mut world, NPC_OID, PANTHER, "Monster", 20, 0, 0, 0);
    assert_eq!(
        summon_servitor(&mut world, NPC_OID, PANTHER, 283, 1200, 0, 0),
        None
    );
}

// ---------------------------------------------------------------------------
// The owner's view
// ---------------------------------------------------------------------------

/// A fresh servitor follows (Java's `getFollowStatus()` defaults true) and
/// closes the gap when its owner walks away.
#[test]
fn an_idle_servitor_trails_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    assert!(
        world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "follows by default"
    );

    // Owner walks well beyond the follow range.
    world
        .objects
        .get_component_mut::<Position>(&OWNER)
        .unwrap()
        .x = 900;
    servitor_follow_tick(&mut world, oid);

    let m = world.objects.get_component::<Movement>(&oid);
    assert!(m.is_some(), "the servitor set off after its owner");
}

/// Inside the follow range it stays put rather than jittering.
#[test]
fn a_servitor_already_close_does_not_move() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    // Spawned on the owner: the ±100 spawn offset rolls 0 and 0.
    world.force_rolls([100, 100]);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    // Inside even the smallest `Rnd.get(50, 100)` follow range.
    world
        .objects
        .get_component_mut::<Position>(&OWNER)
        .unwrap()
        .x = 40;
    servitor_follow_tick(&mut world, oid);
    assert!(
        world.objects.get_component::<Movement>(&oid).is_none(),
        "no pointless walk"
    );
}

/// "Hold your ground" stops the following, and toggling again resumes it.
#[test]
fn hold_toggles_following() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert_eq!(
        {
            let s = first_servitor(&world, OWNER).unwrap();
            summon_toggle_follow(&mut world, s)
        },
        Some(false),
        "now holding"
    );
    world
        .objects
        .get_component_mut::<Position>(&OWNER)
        .unwrap()
        .x = 900;
    servitor_follow_tick(&mut world, oid);
    assert!(
        world.objects.get_component::<Movement>(&oid).is_none(),
        "a holding servitor ignores its owner walking off"
    );

    assert_eq!(
        {
            let s = first_servitor(&world, OWNER).unwrap();
            summon_toggle_follow(&mut world, s)
        },
        Some(true),
        "and back to following"
    );
    servitor_follow_tick(&mut world, oid);
    assert!(world.objects.get_component::<Movement>(&oid).is_some());
}

/// An ordered attack seeds hate on the target and switches the servitor to the
/// attack intention, which is what the ordinary NPC attack think drives from.
#[test]
fn an_ordered_attack_targets_the_owners_target() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    assert!(
        {
            let s = first_servitor(&world, OWNER).unwrap();
            summon_attack(&mut world, s, FOE)
        },
        "the order was accepted"
    );

    assert!(hate_on(&world, oid, FOE) > 0.0, "the target is now hated");
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .unwrap()
            .intention,
        NpcIntention::Attack
    );
    assert!(
        !world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "and it stops trailing, or it would drift home between swings"
    );
}

/// Java refuses an order at a target more than 3000 units from the owner and
/// falls back to following, so a stray click doesn't send the summon across the
/// map.
#[test]
fn a_far_target_is_refused_and_the_servitor_keeps_following() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 9_000, 0, 0);

    assert!(
        !{
            let s = first_servitor(&world, OWNER).unwrap();
            summon_attack_order(&mut world, s, FOE, false, OWNER)
        },
        "refused"
    );
    assert!(
        world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "falls back to following"
    );
    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .map(|a| a.0.len()),
        Some(0),
        "and never took the target"
    );
}

/// "Stop" clears the target, halts movement and resumes following.
#[test]
fn stop_cancels_the_attack_and_resumes_following() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    {
        let s = first_servitor(&world, OWNER).unwrap();
        summon_attack(&mut world, s, FOE)
    };

    assert!({
        let s = first_servitor(&world, OWNER).unwrap();
        summon_stop(&mut world, s)
    });
    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .map(|a| a.0.len()),
        Some(0)
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .unwrap()
            .intention,
        NpcIntention::Active
    );
    assert!(
        world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "back to trailing its owner"
    );
}

/// A servitor does **not** hunt on its own — unlike a monster it never seeds
/// hate from an aggro scan, only from its owner's order.
#[test]
fn a_servitor_does_not_pick_its_own_fights() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    // A monster stands right next to it.
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 50, 0, 0);

    advance_world(&mut world, 200);

    assert_eq!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .map(|a| a.0.len()),
        Some(0),
        "no unbidden aggro"
    );
}

// ---------------------------------------------------------------------------
// Visibility to other players (slice 3)
// ---------------------------------------------------------------------------

/// The owner sees `PetInfo`; **everyone else** sees `SummonInfo` (0x8B). Before
/// this slice a servitor was invisible to every player but its summoner.
#[test]
fn other_players_are_sent_summon_info_and_the_owner_is_not() {
    let (mut world, _db, _l) = servitor_world();
    let mut owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut other_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut owner_rx);
    let _ = drain(&mut other_rx);

    summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let owner_ops: Vec<u8> = drain(&mut owner_rx)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();
    let other_ops: Vec<u8> = drain(&mut other_rx)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();

    assert!(
        owner_ops.contains(&server_packets::opcodes::PET_INFO),
        "owner gets PetInfo: {owner_ops:?}"
    );
    assert!(
        !owner_ops.contains(&server_packets::opcodes::SUMMON_INFO),
        "and not the bystander packet as well"
    );
    assert!(
        other_ops.contains(&server_packets::opcodes::SUMMON_INFO),
        "others get SummonInfo: {other_ops:?}"
    );
    assert!(
        !other_ops.contains(&server_packets::opcodes::PET_INFO),
        "and never the owner-only one"
    );
}

/// The packet carries the **owner's name** in its title slot — that is what
/// draws the "of X" label under a summon, and it is the field most likely to be
/// wired to the wrong string.
#[test]
fn summon_info_carries_the_owners_name() {
    let (mut world, _db, _l) = servitor_world();
    let _owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut other_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut other_rx);

    summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let owner_name = world
        .objects
        .get_component::<Player>(&OWNER)
        .unwrap()
        .name
        .clone();
    let pkt = drain(&mut other_rx)
        .into_iter()
        .find(|p| p.first() == Some(&server_packets::opcodes::SUMMON_INFO))
        .expect("SummonInfo sent");
    // The name is UTF-16LE in the packet body.
    let wide: Vec<u8> = owner_name
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    assert!(
        pkt.windows(wide.len()).any(|w| w == wide),
        "the owner's name appears in the packet"
    );
}

/// A servitor that walks into view is introduced with `SummonInfo` too, not
/// `NpcInfo` — the visibility delta path has to make the same choice as the
/// summon path.
#[test]
fn a_servitor_entering_view_is_introduced_as_a_summon() {
    let (mut world, _db, _l) = servitor_world();
    let _owner_rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    // A second player logs in nearby *after* the summon.
    let mut late_rx = ingame_caster(&mut world, 2, OWNER + 1, 60, 0);
    let _ = drain(&mut late_rx);
    visibility::on_enter_world(&world, 2, OWNER + 1);

    let ops: Vec<u8> = drain(&mut late_rx)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();
    assert!(
        ops.contains(&server_packets::opcodes::SUMMON_INFO),
        "introduced as a summon: {ops:?}"
    );
}

// ---------------------------------------------------------------------------
// Lifecycle (slice 4)
// ---------------------------------------------------------------------------

/// A no-expiry servitor (`lifeTime <= 0`) is never reaped by the tick.
#[test]
fn a_permanent_servitor_is_never_reaped() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    world.tick += 10_000_000;
    handle_life_tick(&mut world, oid);
    assert_eq!(
        first_servitor(&world, OWNER),
        Some(oid),
        "no deadline, no expiry"
    );
}

/// The upkeep item is taken from the owner when it falls due, and the servitor
/// carries on.
#[test]
fn the_upkeep_item_is_consumed_when_due() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let gemstone = 2131;
    {
        // Split borrow: the catalog is read while the inventory is written.
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&OWNER)
            .unwrap()
            .add_item(&data.item_data, 7_000_001, gemstone, 5);
    }
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, gemstone, 1).unwrap();

    world.tick = world
        .objects
        .get_component::<ServitorOf>(&oid)
        .unwrap()
        .next_consume_tick;
    handle_life_tick(&mut world, oid);

    assert_eq!(
        count_of_item(&world, OWNER, gemstone),
        4,
        "one gemstone paid"
    );
    assert_eq!(first_servitor(&world, OWNER), Some(oid), "and it stays out");
}

/// Running out of the upkeep item dismisses the servitor — Java's "since you do
/// not have enough items to maintain the servitor's stay".
#[test]
fn running_out_of_the_upkeep_item_dismisses_the_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let gemstone = 2131;
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, gemstone, 1).unwrap();
    // The owner has none.

    world.tick = world
        .objects
        .get_component::<ServitorOf>(&oid)
        .unwrap()
        .next_consume_tick;
    handle_life_tick(&mut world, oid);

    assert_eq!(
        first_servitor(&world, OWNER),
        None,
        "dismissed for non-payment"
    );
}

/// The leash: a servitor stranded far from its owner is pulled back into
/// following, whatever it was doing — an ordered attack cannot leave it
/// abandoned across the map.
#[test]
fn a_stranded_servitor_is_leashed_back_to_following() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    {
        let s = first_servitor(&world, OWNER).unwrap();
        summon_attack(&mut world, s, FOE)
    };
    assert!(
        !world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "off following, mid-order"
    );

    // The owner runs far away.
    world
        .objects
        .get_component_mut::<Position>(&OWNER)
        .unwrap()
        .x = 50_000;
    handle_life_tick(&mut world, oid);

    assert!(
        world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "leashed back into follow"
    );
}

/// A servitor does not outlive its owner's session.
#[test]
fn logging_out_takes_the_servitor_with_you() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    on_owner_leave_world(&mut world, OWNER);

    assert_eq!(
        first_servitor(&world, OWNER),
        None,
        "no ownerless NPC left behind"
    );
    assert!(
        world.objects.get_component::<Vitals>(&oid).is_none(),
        "despawned"
    );
}

/// A dead servitor ends the tick chain rather than rescheduling forever.
#[test]
fn a_dead_servitor_stops_ticking() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 60, 0, 0).unwrap();
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .dead = true;

    // Well past the deadline: a live tick would have unsummoned it and sent
    // the "passed away" notice. A dead one just stops.
    world.tick += 100_000;
    handle_life_tick(&mut world, oid);
    assert!(
        world.objects.get_component::<ServitorOf>(&oid).is_some(),
        "left for the death path to clean up"
    );
}

// ---------------------------------------------------------------------------
// Pets (slice 6)
// ---------------------------------------------------------------------------

/// A party member's summon must appear in everyone else's party window. The
/// count was hard-coded to 0, so it never did — the third hard-coded-zero
/// count found by the sweep that started with `CharInfo`'s cubics.
#[test]
fn the_party_window_carries_a_members_summon() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);

    let before = crate::game_loop::party::member_view(&world, OWNER).unwrap();
    assert!(before.summons.is_empty(), "no summon, no rows");

    summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();

    let after = crate::game_loop::party::member_view(&world, OWNER).unwrap();
    assert_eq!(
        after.summons.len(),
        1,
        "the servitor shows up in the party window"
    );
    assert_eq!(after.summons[0].summon_type, 1, "1 = servitor");
    assert!(
        after.summons[0].max_hp > 0,
        "and carries real vitals for the HP bar"
    );
}

/// The owner→summon link is what makes the lookup readable from `&World`.
/// Unsummoning must clear it, or the party window would keep showing a
/// creature that no longer exists.
#[test]
fn unsummoning_clears_the_owner_link() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    assert!(first_servitor(&world, OWNER).is_some());

    unsummon(&mut world, oid);
    assert!(first_servitor(&world, OWNER).is_none(), "link cleared");
    assert!(
        crate::game_loop::party::member_view(&world, OWNER)
            .unwrap()
            .summons
            .is_empty(),
        "and the party window row goes with it"
    );
}

// ---------------------------------------------------------------------------
// Pet experience (slice 12)
// ---------------------------------------------------------------------------

/// Too few shots left for one hit: nothing is spent and the pet stays
/// uncharged, rather than a partial charge on a partial payment.
#[test]
fn a_partial_stack_buys_nothing() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_beast_soulshot(&mut world);
    let pet_oid = summoned_pet(&mut world);
    give_owner_shots(&mut world, 1); // level 1 costs 2

    assert!(!crate::game_loop::servitor::recharge_shots(
        &mut world, pet_oid, true
    ));
    assert_eq!(owner_shot_count(&world), 1, "the odd shot is not consumed");
}

/// The owner also enters combat stance — Java hands the stance to
/// `getActingPlayer()`, and it is the owner's stance that blocks their own
/// sit/logout, not the summon's.
#[test]
fn a_summon_swing_puts_its_owner_in_combat_stance() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let victim = OWNER + 7;
    let _rx2 = ingame_caster(&mut world, CID + 7, victim, 60, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();

    combat::do_auto_attack(&mut world, servitor, victim);

    let now = world.tick;
    assert!(
        world
            .objects
            .get_component::<model::components::combat::AttackState>(&OWNER)
            .is_some_and(|s| s.stance_until_tick > now),
        "the owner is in combat stance"
    );
}

fn action_use_body(action_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(action_id);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_u8(0);
    w.into_bytes()
}

/// **Betray (1380)** turns somebody's servitor against them. Three things have
/// to happen and a port that only did the first would look plausible: the AI
/// points at the **owner**, the servitor stops taking orders ("your servitor is
/// unresponsive"), and the status bit `0x01` of the owner's `PetSummonInfo`
/// marks it auto-attackable so the owner can kill their own pet.
#[test]
fn betray_turns_a_servitor_against_its_owner_and_it_stops_obeying() {
    let (mut world, _db, _l) = servitor_world();
    let mut out = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 80, 0, 0);
    // `_statusMask` is the packet's last byte.
    let betrayed_bit = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        let info = drain(rx)
            .into_iter()
            .rfind(|p| p[0] == server_packets::opcodes::PET_INFO)
            .expect("PetSummonInfo");
        info.last().unwrap() & 0x01
    };
    assert_eq!(betrayed_bit(&mut out), 0, "loyal when summoned");

    // Before: the servitor obeys an attack order.
    assert!(
        {
            let s = first_servitor(&world, OWNER).unwrap();
            summon_attack(&mut world, s, FOE)
        },
        "an unbetrayed servitor takes orders"
    );

    let caster = OWNER + 1;
    let _c = ingame_player(&mut world, CID + 1, caster, 30, 0, 0);
    let betray = Skill {
        id: 9420,
        level: 1,
        target_type: TargetType::EnemyOnly,
        abnormal_time: 1200,
        abnormal_type: "BETRAY".into(),
        effects: vec![SkillEffect::Betray],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(betray.clone());
    drain(&mut out);
    effects::apply_skill_effects(&mut world, caster, servitor, &betray);

    // 1. The flag is up.
    assert_ne!(
        abnormal::flags_of(&world, servitor) & model::skill::effect_flag::BETRAYED,
        0,
        "the BETRAYED flag lands"
    );
    // 2. It is attacking its owner.
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&servitor)
            .map(|ai| ai.intention),
        Some(NpcIntention::Attack),
        "and it has turned on someone"
    );
    assert!(
        hate_on(&world, servitor, OWNER) > 0.0,
        "specifically its own owner"
    );
    // 3. Its owner's client may attack it.
    drain(&mut out);
    crate::game_loop::servitor::send_pet_info(
        &world,
        OWNER,
        servitor,
        crate::game_loop::servitor::PetInfoKind::Default,
    );
    assert_eq!(betrayed_bit(&mut out), 1, "marked as attackable");
    // 4. It no longer obeys.
    // The order dispatches through `ActionData.xml`'s handler table, which the
    // fixture world ships empty — without the row the refusal below would be
    // "no handler found" rather than "the servitor is unresponsive".
    world.data.action_data.insert_row_for_test(
        crate::game_loop::client::actions::action::SERVITOR_STOP,
        "ServitorStop",
        0,
    );
    crate::game_loop::client::actions::handle_request_action_use(
        &mut world,
        CID,
        &action_use_body(crate::game_loop::client::actions::action::SERVITOR_STOP),
    );
    let pkts = drain(&mut out);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS
        ),
        "a betrayed servitor refuses its owner's commands"
    );
}

/// `Betray.onExit` → `setIntention(IDLE)`: when the betrayal wears off the
/// servitor stops attacking its owner instead of carrying on until the owner
/// dies.
#[test]
fn a_servitor_lets_go_of_its_owner_when_betrayal_ends() {
    let (mut world, _db, _l) = servitor_world();
    let _out = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let caster = OWNER + 1;
    let _c = ingame_player(&mut world, CID + 1, caster, 30, 0, 0);
    let betray = Skill {
        id: 9421,
        level: 1,
        target_type: TargetType::EnemyOnly,
        abnormal_time: 1200,
        abnormal_type: "BETRAY".into(),
        effects: vec![SkillEffect::Betray],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(betray.clone());
    effects::apply_skill_effects(&mut world, caster, servitor, &betray);
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&servitor)
            .map(|ai| ai.intention),
        Some(NpcIntention::Attack)
    );

    effects::handle_buff_expire(&mut world, servitor, 9421);
    assert_ne!(
        world
            .objects
            .get_component::<NpcAi>(&servitor)
            .map(|ai| ai.intention),
        Some(NpcIntention::Attack),
        "the servitor stops attacking"
    );
    assert_eq!(
        hate_on(&world, servitor, OWNER),
        0.0,
        "and forgets its owner"
    );
}

/// **A summon does not fight back on its own.** Java's `Summon` is not an
/// `Attackable`: `SummonAI.onEvtAttacked` retaliates only in the `ServitorMode`
/// defending stance, and a fresh summon starts passive. The port used to run
/// every summon through the ordinary monster reaction, so it always retaliated
/// — this is the gate that stops it.
#[test]
fn a_passive_summon_does_not_fight_back() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    hit(&mut world, oid, FOE);

    assert_eq!(hate_on(&world, oid, FOE), 0.0, "no hate is taken");
    assert_ne!(
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "and it does not switch to attacking"
    );
    // The damage tally is still kept — it is what decides kill credit.
    assert!(
        world
            .objects
            .get_component::<AggroList>(&oid)
            .and_then(|a| a.0.get(&FOE))
            .map(|i| i.damage)
            .unwrap_or(0.0)
            > 0.0,
        "but the damage is recorded"
    );
}

/// `ServitorMode` option 2 — the defending stance. Now the same hit produces
/// the retaliation Java's `defendAttack` does.
#[test]
fn servitor_mode_defending_makes_it_fight_back() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 2, false, false);
    assert!(
        world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .defending,
        "the stance is set"
    );

    hit(&mut world, oid, FOE);

    assert!(hate_on(&world, oid, FOE) > 0.0, "it takes the attacker");
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .unwrap()
            .intention,
        NpcIntention::Attack
    );

    // Option 1 puts it back to passive.
    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 1, false, false);
    assert!(
        !world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .defending
    );
}

/// `defendAttack`'s `owner != attacker` guard: a defending summon does not turn
/// on its own master, however it got hit by them.
#[test]
fn a_defending_summon_never_turns_on_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 2, false, false);

    hit(&mut world, oid, OWNER);

    assert_eq!(hate_on(&world, oid, OWNER), 0.0, "its master is exempt");
}

/// `Summon.instant`'s upkeep period:
///
/// ```java
/// final int consumeItemInterval = (_consumeItemInterval > 0 ? _consumeItemInterval
///     : (template.getRace() != Race.SIEGE_WEAPON ? 240 : 60)) * 1000;
/// ```
///
/// **A siege weapon pays four times as often.** Summon Siege Golem (13) is
/// learnable and costs 40 C-grade gemstones a go, so running the golem on the
/// ordinary 240 s interval quartered the price of the most expensive summon in
/// the game. No skill on this dist declares a `consumeItemInterval` of its own,
/// so the race arm is the whole of it.
#[test]
fn a_siege_weapon_pays_its_upkeep_four_times_as_often() {
    use data::enums::Race;
    use data::model::components::summons::ServitorOf;

    const GOLEM: i32 = 14737;
    const GEMSTONE: i32 = 2131;

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);

    // Two templates that differ only in `<race>`.
    for (npc_id, race) in [(GOLEM, Some(Race::SiegeWeapon as i32)), (PANTHER, None)] {
        let mut t = world
            .data
            .npc_data
            .get(npc_id)
            .cloned()
            .unwrap_or_else(|| data::npc_data::default_template(npc_id));
        t.race = race;
        world.data.npc_data.insert_for_test(t);
    }

    let period = |world: &mut World, npc_id: i32| -> u64 {
        let oid = summon_servitor(world, OWNER, npc_id, 1, 1200, GEMSTONE, 1).expect("summoned");
        let next = world
            .objects
            .get_component::<ServitorOf>(&oid)
            .map(|l| l.next_consume_tick - world.tick)
            .expect("linked");
        crate::game_loop::servitor::unsummon(world, oid);
        next
    };

    // 10 game ticks a second. `Servitor.run` counts down from the first
    // run at 0 s and decrements before it checks, so the first payment falls
    // one 5 s tick early: 55 s and 235 s.
    assert_eq!(period(&mut world, GOLEM), 55 * 10, "siege weapon: 55 s");
    assert_eq!(
        period(&mut world, PANTHER),
        235 * 10,
        "everything else: 235 s"
    );
}

// ---------------------------------------------------------------------------
// Orders: `Summon.canAttack`, the Hold toggle, `Summon.useMagic`
// ---------------------------------------------------------------------------

/// A second player standing by, neither flagged nor at war with anyone.
const BYSTANDER: i32 = OWNER + 5;

fn intention_of(world: &World, oid: i32) -> NpcIntention {
    world
        .objects
        .get_component::<NpcAi>(&oid)
        .unwrap()
        .intention
}

fn is_following(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<ServitorOf>(&oid)
        .unwrap()
        .following
}

pub(crate) fn kill(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .dead = true;
}

/// `Summon.canAttack`: "Summons can attack NPCs even when the owner cannot",
/// but a player who is not open to attack needs Ctrl — without it the owner
/// reads "Invalid target" and the summon stops trailing them
/// (`setFollowStatus(false)`).
#[test]
fn an_attack_order_on_a_peaceful_player_needs_ctrl() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _other = ingame_player(&mut world, CID + 1, BYSTANDER, 100, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    drain(&mut rx);

    assert!(
        !summon_attack_order(&mut world, s, BYSTANDER, false, OWNER),
        "refused without Ctrl"
    );
    assert_eq!(hate_on(&world, s, BYSTANDER), 0.0);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::INVALID_TARGET
    ));
    assert!(
        world.objects.has_component::<SummonHold>(&s),
        "and it no longer trails its owner"
    );

    assert!(
        summon_attack_order(&mut world, s, BYSTANDER, true, OWNER),
        "Ctrl forces it"
    );
    assert!(hate_on(&world, s, BYSTANDER) > 0.0);
}

/// `canAttack`'s first line: never itself, never its owner — Ctrl or not.
#[test]
fn a_summon_is_not_ordered_onto_its_owner_or_itself() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert!(!summon_attack_order(&mut world, s, OWNER, true, OWNER));
    assert!(!summon_attack_order(&mut world, s, s, true, OWNER));
    assert_eq!(hate_on(&world, s, OWNER), 0.0);
    assert_eq!(hate_on(&world, s, s), 0.0);
}

/// `PASSIVE_SUMMONS`: a Sin Eater (12564) answers the attack button with a
/// bare `ActionFailed`.
#[test]
fn a_passive_summon_ignores_the_attack_button() {
    const SIN_EATER: i32 = 12564;
    let (mut world, _db, _l) = servitor_world();
    let mut t = data::npc_data::default_template(SIN_EATER);
    t.type_name = "Servitor".into();
    t.level = 20;
    t.base_hp_max = 400.0;
    t.base_mp_max = 200.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, SIN_EATER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    drain(&mut rx);

    assert!(!summon_attack_order(&mut world, s, FOE, false, OWNER));
    assert_eq!(hate_on(&world, s, FOE), 0.0);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::ACTION_FAIL)),
        "ActionFailed, no message"
    );
}

/// `SummonAI.thinkAttack`: the target is dead, so the summon goes back to
/// trailing its owner (`if (_startFollow) setFollowStatus(true)`).
#[test]
fn a_summon_returns_to_its_owner_when_its_target_dies() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, s, FOE));
    assert!(!is_following(&world, s));

    kill(&mut world, FOE);
    servitor_follow_tick(&mut world, s);

    assert_eq!(intention_of(&world, s), NpcIntention::Active);
    assert!(is_following(&world, s), "back to its owner");
}

/// The same through the AI pass, with a real `Servitor` template (not the
/// Monster-typed one `add_test_npc` leaves on `PANTHER`): a summon is outside
/// the Attackable subtree, and the monster-AI gate used to turn it away before
/// its `SummonAI` branch, so on a live server it never went back to its owner.
#[test]
fn a_servitor_typed_summon_thinks_through_the_ai_pass() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER + 1, 283, 0, 0, 0).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<data::model::npc::Npc>(&s)
            .and_then(|n| n.template(&world.data))
            .map(|t| t.type_name.clone())
            .as_deref(),
        Some("Servitor")
    );
    add_test_npc(&mut world, FOE, 99_100, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, s, FOE));
    assert!(!is_following(&world, s));

    kill(&mut world, FOE);
    advance_world(&mut world, 20);

    assert_eq!(intention_of(&world, s), NpcIntention::Active);
    assert!(is_following(&world, s), "back to its owner");
}

/// Hold is kept apart from the current order: a summon told to hold before
/// the fight stays at the corpse, and Stop does not make it follow either.
#[test]
fn a_summon_on_hold_stays_put_after_the_kill_and_after_stop() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert_eq!(summon_toggle_follow(&mut world, s), Some(false), "on Hold");
    assert!(summon_attack(&mut world, s, FOE));

    kill(&mut world, FOE);
    servitor_follow_tick(&mut world, s);
    assert_eq!(intention_of(&world, s), NpcIntention::Active);
    assert!(!is_following(&world, s), "Hold outlives the fight");

    assert!(summon_stop(&mut world, s));
    assert!(!is_following(&world, s), "and Stop does not lift it");
}

/// `notifyFollowStatusChange` applies the new state only outside a fight:
/// pressed mid-attack it flips the toggle and nothing else.
#[test]
fn hold_pressed_mid_attack_only_flips_the_toggle() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, s, FOE));

    assert_eq!(summon_toggle_follow(&mut world, s), Some(false));
    assert_eq!(
        intention_of(&world, s),
        NpcIntention::Attack,
        "the fight goes on"
    );
    assert!(hate_on(&world, s, FOE) > 0.0);

    kill(&mut world, FOE);
    servitor_follow_tick(&mut world, s);
    assert!(!is_following(&world, s), "it holds where the fight ended");
}

/// `ServitorMove`: `setFollowStatus(false)` + `MOVE_TO` — the attack is
/// dropped and the summon is left on Hold at the spot.
#[test]
fn a_move_order_drops_the_attack_and_leaves_the_summon_on_hold() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, s, FOE));
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMove", 0, false, false);

    assert_eq!(hate_on(&world, s, FOE), 0.0, "no longer attacking");
    assert_eq!(intention_of(&world, s), NpcIntention::Active);
    assert!(world.objects.has_component::<SummonHold>(&s));
    assert!(
        world.objects.get_component::<Movement>(&s).is_some(),
        "walking to the spot"
    );
}

/// `Player.doDie`: every servitor `cancelAction()`s.
#[test]
fn the_owners_death_calls_the_servitor_off() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    assert!(summon_attack(&mut world, s, FOE));

    crate::game_loop::death::player_do_die(&mut world, OWNER, FOE);

    assert_eq!(hate_on(&world, s, FOE), 0.0);
    assert_eq!(intention_of(&world, s), NpcIntention::Active);
}

/// `Player.onTeleported`: the servitor is teleported onto its owner, comes
/// off Hold and trails them again.
#[test]
fn a_servitor_teleports_with_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    assert_eq!(summon_toggle_follow(&mut world, s), Some(false), "on Hold");

    crate::game_loop::death::teleport_player(&mut world, OWNER, 5_000, 5_000, 0);
    crate::game_loop::death::handle_appearing(&mut world, CID);

    let owner = *world.objects.get_component::<Position>(&OWNER).unwrap();
    let pos = *world.objects.get_component::<Position>(&s).unwrap();
    // `teleToLocation(owner)`: the owner's z, snapped to the geodata (none
    // loaded here) and raised 5 — on real ground the two stand level.
    assert_eq!((pos.x, pos.y, pos.z), (owner.x, owner.y, owner.z + 5));
    assert_eq!((pos.x, pos.y), (5_000, 5_000));
    assert!(is_following(&world, s));
    assert!(!world.objects.has_component::<SummonHold>(&s));
}

/// A plain targeted skill for [`PANTHER`], castable from `cast_range`.
fn give_panther_targeted_skill(world: &mut World, skill_id: i32, cast_range: i32, mp: i32) {
    give_panther_skill(world, skill_id);
    world.data.skill_data.insert_for_test(Skill {
        id: skill_id,
        level: 1,
        target_type: TargetType::Target,
        cast_range,
        effect_range: cast_range + 500,
        mp_consume: mp,
        effects: vec![SkillEffect::Heal { power: 1.0 }],
        ..Default::default()
    });
}

/// `Summon.useMagic` tells the owner why: no target is "Your target cannot be
/// found", an empty MP bar "Not enough MP".
#[test]
fn an_ordered_skill_says_why_it_was_refused() {
    const SKILL: i32 = 4710;
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    give_panther_targeted_skill(&mut world, SKILL, 400, 100_000);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 100, 0, 0);
    drain(&mut rx);

    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));

    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));
    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NOT_ENOUGH_MP
    ));
    assert!(!world.objects.has_component::<Casting>(&s));
}

/// `SummonAI.thinkCast`: out of range, the summon walks up before it casts —
/// and with Shift (`dontMove`) it does not, and the target "cannot be found".
#[test]
fn an_ordered_skill_out_of_range_walks_the_summon_in() {
    const SKILL: i32 = 4711;
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    give_panther_targeted_skill(&mut world, SKILL, 100, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 1_000, 0, 0);
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));
    drain(&mut rx);

    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, true);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND
    ));
    assert!(!world.objects.has_component::<SummonCastOrder>(&s));

    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    assert!(
        world.objects.has_component::<SummonCastOrder>(&s),
        "the cast is pending"
    );
    assert!(
        world.objects.get_component::<Movement>(&s).is_some(),
        "and it is walking to its target"
    );
    assert!(!world.objects.has_component::<Casting>(&s));

    // Arrived: the next think casts and the order is spent.
    world.objects.get_component_mut::<Position>(&s).unwrap().x = 950;
    assert!(summon_cast_think(&mut world, s));
    assert!(!world.objects.has_component::<SummonCastOrder>(&s));
}

/// `Summon.unSummon`: the owner's client is told to close the status window
/// (`PetDelete`), and the rest of the party loses the row
/// (`ExPartyPetWindowDelete`); at spawn the party gains it
/// (`ExPartyPetWindowAdd`).
#[test]
fn summon_window_packets_reach_the_owner_and_the_party() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut mate = ingame_player(&mut world, CID + 1, BYSTANDER, 50, 0, 0);
    make_party(&mut world, &[OWNER, BYSTANDER], LootRule::FindersKeepers);
    drain(&mut rx);
    drain(&mut mate);

    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    let owner_pkts = drain(&mut rx);
    assert!(
        owner_pkts
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::PET_STATUS_UPDATE)),
        "PetStatusUpdate rides with PetSummonInfo"
    );
    assert!(
        owner_pkts.iter().any(
            |p| p.first() == Some(&server_packets::opcodes::RELATION_CHANGED)
                && p[2..6] == s.to_le_bytes()
        ),
        "RelationChanged for the summon"
    );
    assert!(
        drain(&mut mate)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PARTY_PET_WINDOW_ADD)),
        "the party sees it appear"
    );

    unsummon(&mut world, s);
    let delete = drain(&mut rx)
        .into_iter()
        .find(|p| p.first() == Some(&server_packets::opcodes::PET_DELETE))
        .expect("PetDelete");
    assert_eq!(delete[5..9], s.to_le_bytes(), "summon type, then its id");
    assert!(
        drain(&mut mate)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_PARTY_PET_WINDOW_DELETE)),
        "and disappear"
    );
}

/// `Summon.instant`: "Summons must have their master buffs upon spawn" — a
/// shared, friendly buff on the owner lands on the new servitor.
#[test]
fn a_new_servitor_takes_its_owners_buffs() {
    use data::model::components::skills::Buffs;
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());
    crate::game_loop::skills::effects::apply_continuous_effects(
        &mut world, OWNER, OWNER, &buff, None,
    );
    assert!(
        world
            .objects
            .get_component::<Buffs>(&OWNER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == buff.id)),
        "the owner carries it"
    );

    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    assert!(
        world
            .objects
            .get_component::<Buffs>(&s)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == buff.id)),
        "and so does its new servitor"
    );
}

// ---------------------------------------------------------------------------
// Taking hits: Transfer Pain, the sidestep, and a death's hate
// ---------------------------------------------------------------------------

/// A buff carrying one plain stat modifier, for the owner or the summon.
fn stat_buff(stat: Stat, mode: model::stats::StatModifierType, amount: f64) -> Skill {
    Skill {
        id: 9_100,
        level: 1,
        abnormal_time: 1200,
        effects: vec![SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat,
                mode,
                amount,
                ..Default::default()
            },
        )],
        ..Default::default()
    }
}

/// `PlayerStatus.reduceHp`: `((int) amount * (int) percent) / 100`, capped at
/// `(int) summon.getCurrentHp() - 1` — integer maths, so a 10.7 hit at 33 %
/// moves 3, not 3.53.
#[test]
fn transfer_pain_moves_an_integer_share_to_the_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let buff = stat_buff(
        Stat::TransferDamageSummonPercent,
        model::stats::StatModifierType::Diff,
        33.0,
    );
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(&mut world, OWNER, OWNER, &buff, None);
    let hp = |world: &World| {
        world
            .objects
            .get_component::<Vitals>(&servitor)
            .unwrap()
            .cur_hp
    };
    let before = hp(&world);

    combat::player_receive_damage(&mut world, OWNER, FOE, 10.7);
    assert_eq!(before - hp(&world), 3.0, "(10 × 33) / 100 = 3");

    // The cap: never more than its HP less one.
    world
        .objects
        .get_component_mut::<Vitals>(&servitor)
        .unwrap()
        .cur_hp = 2.9;
    combat::player_receive_damage(&mut world, OWNER, FOE, 10.7);
    assert_eq!(hp(&world), 1.9, "(int) 2.9 − 1 = 1 moved");
}

/// Round 9: Transfer Pain sits inside `PlayerStatus.reduceHp`'s
/// `attacker != player` block, so a fall or a drowning tick, which name the
/// player as their own attacker, moves nothing to the servitor.
#[test]
fn transfer_pain_moves_nothing_of_a_fall() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let buff = stat_buff(
        Stat::TransferDamageSummonPercent,
        model::stats::StatModifierType::Diff,
        50.0,
    );
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(&mut world, OWNER, OWNER, &buff, None);
    let hp = |world: &World, oid: i32| world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp;
    let (before, owner_before) = (hp(&world, servitor), hp(&world, OWNER));

    combat::player_receive_damage_ex(
        &mut world,
        OWNER,
        OWNER,
        20.0,
        combat::DamageHit {
            direct_to_hp: true,
            ..Default::default()
        },
    );
    assert_eq!(hp(&world, servitor), before, "the servitor took nothing");
    assert_eq!(
        owner_before - hp(&world, OWNER),
        20.0,
        "the owner took it all"
    );
}

/// Round 9: a player whose blow Transfer Pain split is told both shares
/// (`YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR`).
#[test]
fn a_player_attacker_hears_the_servitors_share() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let rival = OWNER + 7;
    let mut rival_rx = ingame_caster(&mut world, CID + 7, rival, 60, 0);
    summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let buff = stat_buff(
        Stat::TransferDamageSummonPercent,
        model::stats::StatModifierType::Diff,
        50.0,
    );
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(&mut world, OWNER, OWNER, &buff, None);
    drain(&mut rival_rx);

    combat::player_receive_damage(&mut world, OWNER, rival, 20.0);
    let pkt = drain(&mut rival_rx)
        .into_iter()
        .find(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p)
                    == server_packets::sm_ids::YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR
        })
        .expect("the split is reported");
    // Opcode, id (i16), count (u8), then two (type u8, int) pairs: 10 to
    // the owner, 10 to the servitor.
    assert_eq!(i32::from_le_bytes(pkt[5..9].try_into().unwrap()), 10);
    assert_eq!(i32::from_le_bytes(pkt[10..14].try_into().unwrap()), 10);
}

/// `attacker.isPlayable()`: a summon's blow on a player meets CP first, as
/// its owner's would. The port asked "not an NPC object id", which a summon
/// is, so its hits went straight to HP.
#[test]
fn a_summons_blow_meets_cp_first() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let victim = OWNER + 7;
    let _rx2 = ingame_caster(&mut world, CID + 7, victim, 60, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    {
        let pv = world
            .objects
            .get_component_mut::<PlayerVitals>(&victim)
            .unwrap();
        (pv.max_cp, pv.cur_cp) = (1000, 1000.0);
    }
    let hp = world
        .objects
        .get_component::<Vitals>(&victim)
        .unwrap()
        .cur_hp;

    combat::player_receive_damage(&mut world, victim, servitor, 100.0);
    assert_eq!(
        world
            .objects
            .get_component::<PlayerVitals>(&victim)
            .unwrap()
            .cur_cp,
        900.0
    );
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&victim)
            .unwrap()
            .cur_hp,
        hp
    );
}

/// `SummonStatus.reduceHp`: a summon under its partyless owner's
/// `TransferDamageToPlayer` buff sends that share to the owner.
#[test]
fn a_shielded_summon_sends_its_share_to_the_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let buff = stat_buff(
        Stat::TransferDamageToPlayer,
        model::stats::StatModifierType::Diff,
        50.0,
    );
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &buff, None);
    world.objects.add_components(
        &servitor,
        model::components::combat::TransferDamageTo(OWNER),
    );
    let hp = |world: &World, oid: i32| world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp;
    let (summon_before, owner_before) = (hp(&world, servitor), hp(&world, OWNER));

    combat::npc_receive_damage(
        &mut world,
        servitor,
        FOE,
        20.0,
        combat::DamageHit::default(),
    );
    assert_eq!(
        owner_before - hp(&world, OWNER),
        10.0,
        "the owner took half"
    );
    assert_eq!(
        summon_before - hp(&world, servitor),
        10.0,
        "the summon the rest"
    );
}

/// `PetStatus.reduceHp`: the owner hears of each blow on the pet, but not of
/// a DoT tick.
#[test]
fn the_owner_hears_of_blows_on_the_pet_but_not_of_dot_ticks() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let pet = summoned_pet(&mut world);
    drain(&mut rx);

    combat::npc_receive_damage(
        &mut world,
        pet,
        FOE,
        1.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert!(!has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1
    ));
    combat::npc_receive_damage(&mut world, pet, FOE, 1.0, combat::DamageHit::default());
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1
    ));
}

/// `Formulas.calcAtkSpdMultiplier` for the summon's `PetSummonInfo`:
/// `dexBonus × (base / 333) × mul + add / 333` — 1.0 was sent whatever the
/// buffs.
#[test]
fn a_summons_attack_speed_multiplier_follows_its_buffs() {
    let (mut world, _db, _l) = servitor_world();
    let mut t = world.data.npc_data.get(PANTHER).unwrap().clone();
    t.base_p_atk_spd = 333.0;
    t.base_dex = 0; // `calcBonus` answers 1
    world.data.npc_data.insert_for_test(t.clone());
    let buff_of = |skill: &Skill| model::skill::active_buff::ActiveBuff {
        skill_id: skill.id,
        effects: skill.stat_modifier_effects(),
        ..test_buff()
    };
    let none = Buffs(vec![]);
    let mul = data::model::npc_stats::npc_atk_spd_multiplier(&world.data, &t, &none);
    assert!((mul - 1.0).abs() < 1e-9, "unbuffed at base 333: {mul}");

    let haste = buff_of(&stat_buff(
        Stat::PhysicalAttackSpeed,
        model::stats::StatModifierType::Per,
        20.0,
    ));
    let flat = buff_of(&stat_buff(
        Stat::PhysicalAttackSpeed,
        model::stats::StatModifierType::Diff,
        33.3,
    ));
    let mul =
        data::model::npc_stats::npc_atk_spd_multiplier(&world.data, &t, &Buffs(vec![haste, flat]));
    assert!((mul - 1.3).abs() < 1e-9, "1.2 × 1 + 33.3 / 333: {mul}");
}

/// `SummonAI.avoidAttack`: a following summon hit by a stranger within 140 of
/// its owner steps to a point 70 from the owner, at `atan2(owner − me)` turned
/// by `Rnd.get(-90, 90)` degrees.
#[test]
fn a_passive_summon_sidesteps_a_strangers_blow() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    // Spawned at (100, 0): `Rnd.get(-100, 100)` → +100, then 0.
    world.force_rolls([200, 100]);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();

    // The owner's own blow never moves it.
    combat::npc_receive_damage(
        &mut world,
        servitor,
        OWNER,
        1.0,
        combat::DamageHit::default(),
    );
    assert!(world.objects.get_component::<Movement>(&servitor).is_none());

    // A stranger's does. A turn of 0° (`Rnd.get(-90, 90)` → 0) heads along
    // `atan2(owner − me)`, so the point is 70 past the owner: (−70, 0). The
    // hit's real-target break rolls first (99: no break).
    // The step waits for the avoid task's next 100 ms run.
    world.force_rolls([99, 90]);
    combat::npc_receive_damage(&mut world, servitor, FOE, 1.0, combat::DamageHit::default());
    assert!(world.objects.get_component::<Movement>(&servitor).is_none());
    world.tick += 1;
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    let m = world
        .objects
        .get_component::<Movement>(&servitor)
        .expect("it stepped aside");
    assert_eq!((m.0.dest_x, m.0.dest_y), (-70, 0));
}

/// The defending stance fights instead, and a summon too far from its owner
/// stays where it is.
#[test]
fn a_defending_or_distant_summon_does_not_sidestep() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    world.force_rolls([200, 100]);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    world
        .objects
        .get_component_mut::<Position>(&servitor)
        .unwrap()
        .x = 141;
    let steps_aside = |world: &mut World| {
        // The hit's real-target break rolls first (99: no break), then the
        // step's turn (90: 0°), had there been one.
        world.force_rolls([99, 90]);
        combat::npc_receive_damage(world, servitor, FOE, 1.0, combat::DamageHit::default());
        world.clear_forced_rolls();
        world
            .objects
            .has_component::<data::model::components::summons::SummonAvoidPending>(&servitor)
    };
    assert!(
        !steps_aside(&mut world),
        "141 from its owner is outside 2 × 70"
    );
    world.tick += 1;
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    assert!(world.objects.get_component::<Movement>(&servitor).is_none());

    world
        .objects
        .get_component_mut::<Position>(&servitor)
        .unwrap()
        .x = 100;
    world
        .objects
        .get_component_mut::<ServitorOf>(&servitor)
        .unwrap()
        .defending = true;
    assert!(
        !steps_aside(&mut world),
        "a defending summon does not sidestep"
    );

    // The same blow in the same place on a passive one.
    world
        .objects
        .get_component_mut::<ServitorOf>(&servitor)
        .unwrap()
        .defending = false;
    assert!(steps_aside(&mut world), "a passive one does");
}

/// `Summon.doDie`: every live monster that had the summon on its aggro list
/// adds that entry's damage and hate to the owner.
#[test]
fn a_dead_summons_hate_passes_to_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 300, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    add_hate(&mut world, FOE, servitor, 50.0, 20.0);
    add_hate(&mut world, FOE, OWNER, 5.0, 1.0);

    crate::game_loop::npc::death::npc_do_die(&mut world, servitor, FOE);
    let info = world
        .objects
        .get_component::<AggroList>(&FOE)
        .unwrap()
        .0
        .get(&OWNER)
        .copied()
        .unwrap();
    assert_eq!((info.hate, info.damage), (55.0, 21.0));
}

/// `Player.sendInfo`'s `RelationChanged` is the `SEND_MULTI` form listing the
/// player **and** its summons, so a newcomer learns the servitor's relation
/// in the same packet as the owner's.
#[test]
fn the_owners_relation_changed_lists_its_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let s = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    let mut late = ingame_player(&mut world, CID + 1, BYSTANDER, 50, 0, 0);
    drain(&mut late);
    visibility::on_enter_world(&world, CID + 1, BYSTANDER);
    let rc = drain(&mut late)
        .into_iter()
        .find(|p| {
            p[0] == server_packets::opcodes::RELATION_CHANGED
                && p[1] == 0x04
                && p[4..8] == OWNER.to_le_bytes()
        })
        .expect("the owner's RelationChanged");
    assert_eq!(
        i16::from_le_bytes(rc[2..4].try_into().unwrap()),
        2,
        "owner + servitor"
    );
    assert_eq!(rc[18..22], s.to_le_bytes(), "the servitor's entry");
}

/// `PlayerAI.onActionAttacked`: "Summons in defending mode defend its master
/// when attacked." A blow on the owner sends a defending servitor after the
/// attacker; a passive one (the default) stays out of it.
#[test]
fn a_defending_servitor_goes_for_whoever_strikes_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);

    combat::apply_attack_damage(&mut world, FOE, OWNER, 10.0, false, false, None, 0);
    assert_ne!(
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "a passive servitor leaves its owner's fight alone"
    );

    handle_servitor_action(&mut world, CID, OWNER, "ServitorMode", 2, false, false);
    combat::apply_attack_damage(&mut world, FOE, OWNER, 10.0, false, false, None, 0);
    assert!(hate_on(&world, oid, FOE) > 0.0, "it takes the attacker");
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&oid)
            .unwrap()
            .intention,
        NpcIntention::Attack
    );
}

/// `CreatureFollowTaskManager.follow`: an owner more than 3000 away ("maybe
/// also teleported") ends the follow with `setFollowStatus(false)`, which goes
/// IDLE and so puts the servitor on Hold where it stands.
#[test]
fn a_servitor_left_3000_behind_stops_and_holds() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();

    world
        .objects
        .get_component_mut::<Position>(&OWNER)
        .unwrap()
        .x = 5000;
    servitor_follow_tick(&mut world, oid);

    assert!(
        world.objects.get_component::<Movement>(&oid).is_none(),
        "no cross-map walk"
    );
    assert!(
        !world
            .objects
            .get_component::<ServitorOf>(&oid)
            .unwrap()
            .following,
        "it stops following"
    );
    assert!(
        world.objects.has_component::<SummonHold>(&oid),
        "and holds its ground"
    );
}

/// `AttackStanceTaskManager`/`clientStartAutoAttack`: the owner's summons
/// draw and stand down with them.
#[test]
fn a_servitor_enters_and_leaves_combat_stance_with_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    drain(&mut rx);

    combat::refresh_attack_stance(&mut world, OWNER);
    let starts: Vec<i32> = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::AUTO_ATTACK_START)
        .map(|p| i32::from_le_bytes([p[1], p[2], p[3], p[4]]))
        .collect();
    assert!(starts.contains(&oid), "the servitor draws");
    assert!(starts.contains(&OWNER), "with its owner");

    world.tick += combat::COMBAT_STANCE_TICKS;
    combat::stance_tick(&mut world);
    let stops: Vec<i32> = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::AUTO_ATTACK_STOP)
        .map(|p| i32::from_le_bytes([p[1], p[2], p[3], p[4]]))
        .collect();
    assert!(stops.contains(&oid), "the servitor stands down");
    assert!(stops.contains(&OWNER), "with its owner");
}
