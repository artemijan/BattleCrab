//! Round 14, core-model batch 13: summons and pets — the summon-type byte,
//! the Freya tamed beast, the pet manager's verbs, the mount feed's wyvern
//! leg, a pet's revive, the owner's re-show and `SummonStat`'s speed boost.

use super::servitor_tests::{CID, OWNER, PANTHER, give_collar, park_collar, servitor_world};
use super::*;

use crate::game_loop::servitor::{summon_pet, summon_servitor, unsummon};
use data::model::Player;
use data::model::components::stats::{Speeds, Vitals};
use data::model::inventory::Inventory;
use network::server_packets::sm_ids;

/// The pet manager the verbs are asked of (Lundy).
const MANAGER: i32 = NPC_OID + 30;

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

// ---------------------------------------------------------------------------
// The summon-type byte
// ---------------------------------------------------------------------------

/// `Servitor.getSummonType()` is 1 and `Pet.getSummonType()` 2, and
/// `PetDelete` carries it as its first int.
#[test]
fn pet_delete_carries_javas_summon_type() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    drain(&mut rx);
    unsummon(&mut world, servitor);
    let delete = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PET_DELETE)
        .expect("PetDelete for the servitor");
    assert_eq!(i32_at(&delete, 1), 1, "a servitor is type 1");
    assert_eq!(i32_at(&delete, 5), servitor);

    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    drain(&mut rx);
    unsummon(&mut world, pet);
    let delete = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PET_DELETE)
        .expect("PetDelete for the pet");
    assert_eq!(i32_at(&delete, 1), 2, "a pet is type 2");
}

// ---------------------------------------------------------------------------
// TamedBeast (the Freya beast)
// ---------------------------------------------------------------------------

/// `TamedBeast.isAutoAttackable` is `!_isFreyaBeast`, and its `onAction`
/// answers a second click on a beast nobody may auto-attack with an
/// `ActionFailed` — it neither talks nor is attacked.
#[test]
fn a_freya_beast_is_never_auto_attackable_and_never_talks() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _stranger = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID + 40, 18869, "TamedBeast", 83, 50, 0, 0);
    world.objects.add_components(
        &(NPC_OID + 40),
        model::components::summons::TamedBeastOf {
            owner: 3001,
            food_item: 15474,
        },
    );

    for player in [3001, 3002] {
        assert!(
            !crate::game_loop::combat::target::attackable::is_auto_attackable(
                &world,
                player,
                NPC_OID + 40
            ),
            "nobody auto-attacks a Freya beast"
        );
    }
    drain(&mut rx);
    crate::game_loop::combat::target::npc_chat::interact_with_npc(
        &mut world,
        1,
        3001,
        NPC_OID + 40,
    );
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "the click is an ActionFailed"
    );
    assert!(
        !world
            .objects
            .has_component::<model::components::combat::Intent>(&3001),
        "and no attack starts"
    );
}

// ---------------------------------------------------------------------------
// PetManager
// ---------------------------------------------------------------------------

/// `exchange` belongs to `PetManager.onBypassFeedback`: another NPC ignores
/// it. At the manager the ticket goes with its disappear message, the collar
/// comes with "You have obtained", and the manager's page is shown again.
#[test]
fn the_ticket_exchange_is_the_pet_managers_and_says_so() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4500_0000..0x4500_0100;
    add_test_npc(&mut world, MANAGER, 30827, "PetManager", 5, 60, 0, 0);
    add_test_npc(&mut world, NPC_OID + 31, 30001, "Merchant", 5, 60, 0, 0);
    crate::game_loop::character::inventory::add_inventory_item(&mut world, OWNER, 7585, 1).unwrap();
    let count_of = |w: &World, id: i32| {
        w.objects
            .get_component::<Inventory>(&OWNER)
            .unwrap()
            .count_of(id)
    };

    crate::game_loop::servitor::evolve::handle_exchange(
        &mut world,
        CID,
        OWNER,
        NPC_OID + 31,
        "exchange 1",
    );
    assert_eq!(count_of(&world, 7585), 1, "a merchant takes no ticket");

    drain(&mut rx);
    crate::game_loop::servitor::evolve::handle_exchange(
        &mut world,
        CID,
        OWNER,
        MANAGER,
        "exchange 1",
    );
    assert_eq!(count_of(&world, 7585), 0);
    assert_eq!(count_of(&world, 6650), 1);
    let pkts = drain(&mut rx);
    let messages = ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE);
    assert!(messages.contains(&sm_ids::S1_DISAPPEARED));
    assert!(messages.contains(&sm_ids::YOU_HAVE_OBTAINED_S1));
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE),
        "the manager's page comes back"
    );

    crate::game_loop::servitor::evolve::handle_exchange(
        &mut world,
        CID,
        OWNER,
        MANAGER,
        "exchange 1",
    );
    assert_eq!(count_of(&world, 6650), 1, "no ticket, no collar");
}

// ---------------------------------------------------------------------------
// PetFeedTask
// ---------------------------------------------------------------------------

/// `PetFeedTask`: a wyvern that runs out of feed in the air dismounts its
/// rider and drops them in the nearest town.
#[test]
fn a_wyvern_out_of_feed_lands_its_rider_in_town() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    with_town(&mut world);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 55;
    register_npc(&mut world, 12621, "Npc", 55);
    let mut levels = rustc_hash::FxHashMap::default();
    levels.insert(
        55,
        data::pet_data::PetLevel {
            max_meal: 5,
            consume_meal_in_normal: 10,
            consume_meal_in_battle: 10,
            ride_run_spd: 180.0,
            ride_walk_spd: 90.0,
            ..Default::default()
        },
    );
    world
        .data
        .pet_data
        .insert_for_test(data::pet_data::PetTemplate {
            npc_id: 12621,
            hungry_limit: 55,
            levels,
            ..Default::default()
        });
    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, 3001, 12621, 2
    ));
    assert!(
        world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .is_flying()
    );
    drain(&mut rx);
    world.force_roll(0);
    {
        let due = world
            .objects
            .get_component::<Player>(&3001)
            .unwrap()
            .mount_feed_due;
        crate::game_loop::admin::mounts::handle_mount_feed_tick(&mut world, 3001, due);
    }
    let p = world.objects.get_component::<Player>(&3001).unwrap();
    assert!(!p.is_mounted(), "out of feed → dismounted");
    let pos = crate::game_loop::space::position::maybe_position(&world, 3001).unwrap();
    assert!(
        (pos.x - 5000).abs() <= 500 && (pos.y - 6000).abs() <= 500,
        "and sent to town, not left in the air at ({}, {})",
        pos.x,
        pos.y
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&sm_ids::YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED)
    );
}

// ---------------------------------------------------------------------------
// Pet.doRevive
// ---------------------------------------------------------------------------

/// `Pet.doRevive` → `Creature.doRevive`: `broadcastPacket(new Revive(this))`.
#[test]
fn a_revived_pet_stands_up_for_its_viewers() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    world
        .objects
        .get_component_mut::<Vitals>(&pet)
        .unwrap()
        .dead = true;
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .revive_request = Some(model::ReviveRequest {
        reviver: OWNER,
        restore_percent: 0.0,
        hp_percent: 0,
        mp_percent: 0,
        cp_percent: 0,
        is_pet: true,
    });
    drain(&mut rx);
    assert!(crate::game_loop::death::handle_revive_answer(
        &mut world, OWNER, true
    ));
    assert!(!world.objects.get_component::<Vitals>(&pet).unwrap().dead);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::REVIVE && i32_at(p, 1) == pet),
        "Revive for the pet"
    );
}

// ---------------------------------------------------------------------------
// Summon.sendInfo
// ---------------------------------------------------------------------------

/// `Summon.sendInfo(owner)`: `PetSummonInfo(isDead() ? 0 : 1)` and, for a
/// pet, `PetItemList` — no status window, no party rows.
#[test]
fn the_owner_re_sees_a_pet_with_its_bag_and_nothing_else() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    drain(&mut rx);

    crate::game_loop::servitor::send_info_to_owner(&world, OWNER, pet);
    let pkts = drain(&mut rx);
    let opcodes: Vec<u8> = pkts.iter().map(|p| p[0]).collect();
    assert_eq!(opcodes, vec![server_packets::opcodes::PET_INFO, 0xB3]);

    // A dead one goes out with the value 0 (the byte after the three
    // weapon/armour ints, which follow the two collision doubles).
    let alive_value = value_byte(&pkts[0]);
    assert_eq!(alive_value, 1);
    world
        .objects
        .get_component_mut::<Vitals>(&pet)
        .unwrap()
        .dead = true;
    crate::game_loop::servitor::send_info_to_owner(&world, OWNER, pet);
    let pkts = drain(&mut rx);
    assert_eq!(value_byte(&pkts[0]), 0);
}

/// `PetSummonInfo`'s `value` byte: opcode, type, then 6 ints, 2 ints of
/// attack speed, 8 shorts of speed, 4 doubles, 3 ints.
fn value_byte(p: &[u8]) -> u8 {
    p[1 + 1 + 4 * 6 + 4 * 2 + 2 * 8 + 8 * 4 + 4 * 3]
}

// ---------------------------------------------------------------------------
// SummonStat
// ---------------------------------------------------------------------------

/// `SummonStat.getRunSpeed`/`getWalkSpeed`: `RunSpeedBoost` on top of the
/// finalizer, then the `MaxRunSpeedSummon` cap again.
#[test]
fn a_summon_takes_the_run_speed_boost_under_its_cap() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world.data.combat_caps.run_spd_boost = 0.0;
    let plain = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    let base = *world.objects.get_component::<Speeds>(&plain).unwrap();
    unsummon(&mut world, plain);

    world.data.combat_caps.run_spd_boost = 20.0;
    let boosted = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    let s = *world.objects.get_component::<Speeds>(&boosted).unwrap();
    assert_eq!(s.run_spd, (base.run_spd + 20.0).min(350.0));
    assert_eq!(s.walk_spd, (base.walk_spd + 20.0).min(350.0));
    unsummon(&mut world, boosted);

    world.data.combat_caps.run_spd_boost = 1000.0;
    let capped = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    let s = *world.objects.get_component::<Speeds>(&capped).unwrap();
    assert_eq!(s.run_spd, world.data.combat_caps.max_run_speed_summon);
}
