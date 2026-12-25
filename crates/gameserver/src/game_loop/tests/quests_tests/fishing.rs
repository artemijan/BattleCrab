//! Fishing: casting, the win rolls, the shot and premium modifiers, and the
//! zone gate on auto-fish.

use super::*;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::activities::fishing;
use crate::network::server_packets::sm_ids;

const ROD: i32 = 45492;
const BAIT: i32 = 47547;
const FISH: i32 = 47550;
const ANGLER: i32 = 3001;

/// The bait row every fishing test uses: a guaranteed catch of `fish` after a
/// fixed one-second wait and reel, open to levels 1–100 so the player's level
/// never gates the bite.
fn bait_row(fish: i32, premium_only: bool) -> crate::data::fishing_data::FishingBait {
    crate::data::fishing_data::FishingBait {
        min_player_level: 1,
        max_player_level: 100,
        chance: 40,
        time_min: 1000,
        time_max: 1000,
        wait_min: 1000,
        wait_max: 1000,
        premium_only,
        catches: vec![crate::data::fishing_data::FishingCatch {
            item_id: fish,
            chance: 100,
            multiplier: 1,
        }],
    }
}

/// Register the tackle a fishing test needs: `rod` as a fishing weapon with a
/// default rod row, and `bait` loaded with [`bait_row`].
fn install_tackle(world: &mut World, rod: i32, bait: i32, fish: i32) {
    world
        .data
        .item_data
        .set_weapon_type_for_test(rod, crate::data::item_data::kinds::WeaponType::FishingRod);
    world
        .data
        .fishing_data
        .insert_rod_for_test(rod, crate::data::fishing_data::FishingRod::default());
    world
        .data
        .fishing_data
        .insert_bait_for_test(bait, bait_row(fish, false));
    // One bait distance (the dist's 90), so no cast draws for it.
    world.data.fishing_data.bait_distance_max = world.data.fishing_data.bait_distance_min;
}

/// Fishing (G32) — the gate line: **cast, hook, and land a fish.** With a rod
/// equipped and a bait hooked, toggling auto-fish casts the line; after the
/// bait's reel time the cast lands (forced win), consuming one bait and awarding
/// a fish + XP.
#[test]
fn fishing_cast_hook_and_land_a_fish() {
    use crate::model::inventory::{Inventory, PaperdollSlot};

    const ROD: i32 = 45492;
    const BAIT: i32 = 47547;
    const FISH: i32 = 47550;

    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (ROD, "Fishing Rod", false),
            (BAIT, "Bait", true),
            (FISH, "Ugly Fish", true),
        ],
    );
    install_tackle(&mut world, ROD, BAIT, FISH);

    let _rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 20;
    // Equip the rod (right hand) and hook the bait (left hand), 5 baits held.
    let inv = Inventory::from_rows(&[
        item_row(0x4700_0001, ROD, 1, PaperdollSlot::RHand),
        item_row(0x4700_0002, BAIT, 5, PaperdollSlot::LHand),
    ]);
    world.objects.add_components(&3001, inv);
    // The shore fishing zone holds the player (100,200); the adjacent water zone
    // holds the bob (the heading-0 cast lands 90 units east, at ~190,200). They
    // must not overlap — a player standing *in* water can't fish.
    insert_zone(
        &mut world,
        crate::data::zone_data::ZoneKind::Fishing,
        0,
        160,
        0,
        1000,
    );
    insert_zone(
        &mut world,
        crate::data::zone_data::ZoneKind::Water,
        160,
        1000,
        0,
        1000,
    );

    // Cast: the reel is scheduled for the bait's time (1000 ms → tick +10).
    fishing::request_auto_fish(&mut world, 3001, true);
    assert_eq!(item_count(&world, 3001, FISH), 0, "no catch mid-cast");

    // Force a win (roll ≤ 40) then the first catch (roll → Ugly Fish).
    world.force_roll(0); // reel win roll
    world.force_roll(0); // catch-table roll
    advance_ticks(&mut world, 12); // past the 10-tick reel time

    assert_eq!(item_count(&world, 3001, FISH), 1, "landed a fish");
    assert_eq!(item_count(&world, 3001, BAIT), 4, "one bait consumed");

    // --- Away from any fishing zone, the cast can't start. ---
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 50_000; // out of the synthetic zones
    fishing::request_auto_fish(&mut world, 3001, false); // stop (was still fishing)
    fishing::request_auto_fish(&mut world, 3001, true); // try to start
    world.force_roll(0);
    world.force_roll(0);
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        1,
        "no fishing outside a fishing zone"
    );
}

/// Fishing (G32) `canFish` gates: premium-only bait needs a premium account
/// while the premium system is on, and a player standing in water can't fish.
#[test]
fn fishing_premium_and_underwater_gates() {
    use crate::data::zone_data::ZoneKind;
    use crate::model::components::space::Position;
    use crate::model::inventory::{Inventory, PaperdollSlot};

    const ROD: i32 = 45492;
    const BAIT: i32 = 47547;
    const FISH: i32 = 47550;

    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (ROD, "Fishing Rod", false),
            (BAIT, "Bait", true),
            (FISH, "Ugly Fish", true),
        ],
    );
    install_tackle(&mut world, ROD, BAIT, FISH);
    let bait = |premium: bool| bait_row(FISH, premium);

    let _rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 20;
    let inv = Inventory::from_rows(&[
        item_row(0x4700_0011, ROD, 1, PaperdollSlot::RHand),
        item_row(0x4700_0012, BAIT, 10, PaperdollSlot::LHand),
    ]);
    world.objects.add_components(&3001, inv);
    insert_zone(&mut world, ZoneKind::Fishing, 0, 160, 0, 1000);
    insert_zone(&mut world, ZoneKind::Water, 160, 1000, 0, 1000);

    // --- Gate 1: premium-only bait, no premium account → the cast never starts
    // (the bait gate is part of the premium system, so that is on). ---
    world.cfg.premium.enabled = true;
    world.cfg.premium.only_fishing = false;
    world
        .data
        .fishing_data
        .insert_bait_for_test(BAIT, bait(true));
    fishing::request_auto_fish(&mut world, 3001, true);
    advance_ticks(&mut world, 12);
    assert_eq!(item_count(&world, 3001, FISH), 0, "premium bait blocked");
    assert_eq!(item_count(&world, 3001, BAIT), 10, "no bait consumed");

    // --- Control: the same bait, non-premium, lands a fish. ---
    world
        .data
        .fishing_data
        .insert_bait_for_test(BAIT, bait(false));
    world.force_roll(0); // win
    world.force_roll(0); // catch
    fishing::request_auto_fish(&mut world, 3001, true);
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        1,
        "non-premium bait catches"
    );
    fishing::request_auto_fish(&mut world, 3001, false); // stop the auto-recast

    // --- Gate 2: standing in the water zone → can't fish. ---
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 500; // inside the water zone (160..1000)
    fishing::request_auto_fish(&mut world, 3001, true);
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        1,
        "no fishing while in water"
    );
}

/// Fishing (G32) — fishing shots double the win chance. The *same* reel roll (41)
/// loses at the bare 40% chance but wins at the shot-doubled 80%.
#[test]
fn fishing_shots_double_the_win_chance() {
    use crate::data::item_data::kinds::{ActionType, ItemHandler};
    use crate::data::zone_data::ZoneKind;
    use crate::model::inventory::{Inventory, PaperdollSlot};

    const ROD: i32 = 45492;
    const BAIT: i32 = 47547;
    const FISH: i32 = 47550;
    const FISH_SHOT: i32 = 6535; // Corroded Fishing Shot

    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (ROD, "Fishing Rod", false),
            (BAIT, "Bait", true),
            (FISH, "Ugly Fish", true),
        ],
    );
    add_shot_item(
        &mut world,
        FISH_SHOT,
        "Corroded Fishing Shot",
        ItemHandler::FishShots,
        ActionType::Other,
    );
    install_tackle(&mut world, ROD, BAIT, FISH);

    let _rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 20;
    let inv = Inventory::from_rows(&[
        item_row(0x4700_0021, ROD, 1, PaperdollSlot::RHand),
        item_row(0x4700_0022, BAIT, 5, PaperdollSlot::LHand),
    ]);
    world.objects.add_components(&3001, inv);
    give_item(&mut world, 3001, 0x4700_0023, FISH_SHOT, 10);
    insert_zone(&mut world, ZoneKind::Fishing, 0, 160, 0, 1000);
    insert_zone(&mut world, ZoneKind::Water, 160, 1000, 0, 1000);

    // --- No shots: the 40% chance loses on a roll of 41. ---
    world.force_roll(41); // reel win roll: 41 > 40 → lose
    fishing::request_auto_fish(&mut world, 3001, true);
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        0,
        "bare 40%: 41 > 40 → lose"
    );
    fishing::request_auto_fish(&mut world, 3001, false); // stop the auto-recast

    // --- Fishing shots on: the chance doubles to 80%, so the same 41 wins. ---
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .auto_shots = vec![FISH_SHOT];
    world.force_roll(41); // reel win roll: 41 ≤ 80 → win
    world.force_roll(0); // catch-table roll
    fishing::request_auto_fish(&mut world, 3001, true);
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        1,
        "shot-doubled 80%: 41 ≤ 80 → win"
    );
    assert!(
        item_count(&world, 3001, FISH_SHOT) < 10,
        "the fishing shot was spent"
    );
}

/// Fishing (G32) — entering a fishing zone (rod + bait ready) lights the client's
/// auto-fish button (`ExAutoFishAvailable` YES); leaving dims it (NO).
#[test]
fn fishing_zone_toggles_auto_fish_available() {
    use crate::data::zone_data::ZoneKind;
    use crate::model::components::space::{Position, ZoneFlags};
    use crate::model::inventory::{Inventory, PaperdollSlot};

    const ROD: i32 = 45492;
    const BAIT: i32 = 47547;
    const FISH: i32 = 47550;

    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[(ROD, "Fishing Rod", false), (BAIT, "Bait", true)],
    );
    install_tackle(&mut world, ROD, BAIT, FISH);

    let mut rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 20;
    let inv = Inventory::from_rows(&[
        item_row(0x4700_0031, ROD, 1, PaperdollSlot::RHand),
        item_row(0x4700_0032, BAIT, 5, PaperdollSlot::LHand),
    ]);
    world.objects.add_components(&3001, inv);
    world.objects.add_components(&3001, ZoneFlags::default());
    // The fishing zone covers x 400..600 — the player starts outside it (100,200).
    insert_zone(&mut world, ZoneKind::Fishing, 400, 600, 0, 1000);

    let read_avail = last_auto_fish_available;

    // Outside the zone: no availability packet (it was never lit).
    zones::revalidate_zone(&mut world, 3001, true);
    assert_eq!(read_avail(&mut rx), None, "no packet while outside");

    // Move into the fishing zone → YES.
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 500;
    zones::revalidate_zone(&mut world, 3001, true);
    assert_eq!(
        read_avail(&mut rx),
        Some(true),
        "entering lights the button"
    );

    // Move back out → NO.
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 100;
    zones::revalidate_zone(&mut world, 3001, true);
    assert_eq!(read_avail(&mut rx), Some(false), "leaving dims it");
}

/// The latest `ExAutoFishAvailable` flag among the queued packets (drains).
fn last_auto_fish_available(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<bool> {
    drain(rx)
        .iter()
        .rev()
        .find(|p| is_ex(p, server_packets::opcodes::EX_AUTO_FISH_AVAILABLE))
        .map(|p| p[3] != 0)
}

/// The reason byte of the last `ExFishingEnd` in `out`.
fn end_reason(out: &[Vec<u8>]) -> Option<u8> {
    out.iter()
        .rev()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FISHING_END))
        .map(|p| p[7])
}

/// Whether `out` carries an `ExUserInfoFishing` turning the flag off.
fn user_info_fishing_off(out: &[Vec<u8>]) -> bool {
    out.iter()
        .any(|p| is_ex(p, server_packets::opcodes::EX_USER_INFO_FISHING) && p[7] == 0)
}

/// A level-5 angler (`ingame_caster`, so it knows skill 1177) at (100, 200)
/// on the shore of a synthetic fishing ground, the water starting at x 160:
/// rod in hand, five baits hooked, a one-second reel and wait, a bob 90 ahead.
fn shore_angler(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    use crate::model::inventory::{Inventory, PaperdollSlot};
    add_quest_items(
        world,
        &[
            (ROD, "Fishing Rod", false),
            (BAIT, "Bait", true),
            (FISH, "Ugly Fish", true),
        ],
    );
    install_tackle(world, ROD, BAIT, FISH);
    let rx = ingame_caster(world, 1, ANGLER, 100, 200);
    let inv = Inventory::from_rows(&[
        item_row(0x4700_0041, ROD, 1, PaperdollSlot::RHand),
        item_row(0x4700_0042, BAIT, 5, PaperdollSlot::LHand),
    ]);
    world.objects.add_components(&ANGLER, inv);
    insert_zone(world, ZoneKind::Fishing, 0, 160, 0, 1000);
    insert_zone(world, ZoneKind::Water, 160, 1000, 0, 1000);
    rx
}

/// `Fishing.castLine` / `reelIn` / `stopFishing` packets: the cast line, the
/// bob (fish type -1), the sound; a lost reel says so and ends LOSE (0), a
/// landed one ends WIN (1), each followed by the fishing flag off; the
/// player's stop ends STOP (2) with "You reel your line in".
#[test]
fn fishing_cast_reel_and_stop_send_javas_packets() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = shore_angler(&mut world);
    drain(&mut rx);

    fishing::request_auto_fish(&mut world, ANGLER, true);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_CAST_YOUR_LINE_AND_START_TO_FISH));
    let start = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FISHING_START))
        .expect("ExFishingStart");
    assert_eq!(start[7], 0xFF, "fish type -1");
    assert_eq!(
        i32::from_le_bytes(start[8..12].try_into().unwrap()),
        190,
        "the bob lands 90 ahead"
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::PLAY_SOUND),
        "sf_p_01"
    );

    // A lost reel: 41 > 40.
    world.force_roll(41);
    advance_ticks(&mut world, 10);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::THE_BAIT_HAS_BEEN_LOST_BECAUSE_THE_FISH_GOT_AWAY
    ));
    assert_eq!(end_reason(&out), Some(0), "LOSE");
    assert!(user_info_fishing_off(&out));
    assert_eq!(
        item_count(&world, ANGLER, BAIT),
        4,
        "the lost fish took the bait"
    );

    // The recast after the one-second wait, then a landed fish.
    advance_ticks(&mut world, 10);
    drain(&mut rx);
    world.force_rolls([0, 0]); // win, catch
    advance_ticks(&mut world, 10);
    let out = drain(&mut rx);
    assert_eq!(end_reason(&out), Some(1), "WIN");
    assert!(user_info_fishing_off(&out));
    assert_eq!(item_count(&world, ANGLER, FISH), 1);

    fishing::request_auto_fish(&mut world, ANGLER, false);
    let out = drain(&mut rx);
    assert_eq!(end_reason(&out), Some(2), "STOP");
    assert!(has_sm(&out, sm_ids::YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING));
    assert!(!fishing::is_fishing(&world, ANGLER));
}

fn set_angler_x(world: &mut World, x: i32) {
    world
        .objects
        .get_component_mut::<Position>(&ANGLER)
        .unwrap()
        .x = x;
}

fn angler(world: &mut World) -> &mut Player {
    world.objects.get_component_mut::<Player>(&ANGLER).unwrap()
}

/// Start the cast and report whether it was refused with `message_id`: the
/// session ended, the message sent, no line cast.
fn refused_with(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    message_id: i16,
) -> bool {
    drain(rx);
    fishing::request_auto_fish(world, ANGLER, true);
    let out = drain(rx);
    !fishing::is_fishing(world, ANGLER)
        && has_sm(&out, message_id)
        && !has_sm(&out, sm_ids::YOU_CAST_YOUR_LINE_AND_START_TO_FISH)
}

/// Every `castLine` refusal names its reason (the port used to end the
/// session silently, and never said "you can't fish here" at all).
#[test]
fn fishing_refusals_name_their_reason() {
    use crate::model::inventory::{Inventory, PaperdollSlot};
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = shore_angler(&mut world);

    angler(&mut world).sitting = true;
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED
    ));
    angler(&mut world).sitting = false;

    world.cfg.premium.enabled = true;
    world.cfg.premium.only_fishing = true;
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::FISHING_IS_AVAILABLE_TO_PREMIUM_USERS_ONLY
    ));
    world.cfg.premium.enabled = false;

    angler(&mut world).level = 101;
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS
    ));
    angler(&mut world).level = 5;

    angler(&mut world).transform_id = 1;
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_CANNOT_FISH_WHEN_TRANSFORMED_OR_WHILE_RIDING_AS_A_PASSENGER_OF_A_BOAT_IT_S_AGAINST_THE_RULES
    ));
    angler(&mut world).transform_id = 0;

    angler(&mut world).store_type = 1;
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_CANNOT_FISH_WHILE_USING_A_RECIPE_BOOK_PRIVATE_WORKSHOP_OR_PRIVATE_STORE
    ));
    angler(&mut world).store_type = 0;

    set_angler_x(&mut world, 50_000);
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_CAN_T_FISH_HERE_YOUR_CHARACTER_IS_NOT_FACING_WATER_OR_YOU_ARE_NOT_IN_A_FISHING_GROUND
    ));
    set_angler_x(&mut world, 500);
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_CANNOT_FISH_WHILE_UNDER_WATER
    ));
    set_angler_x(&mut world, 100);

    let bait_only = Inventory::from_rows(&[item_row(0x4700_0042, BAIT, 5, PaperdollSlot::LHand)]);
    world.objects.add_components(&ANGLER, bait_only);
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_DO_NOT_HAVE_A_FISHING_POLE_EQUIPPED
    ));
    let rod_only = Inventory::from_rows(&[item_row(0x4700_0041, ROD, 1, PaperdollSlot::RHand)]);
    world.objects.add_components(&ANGLER, rod_only);
    assert!(refused_with(
        &mut world,
        &mut rx,
        sm_ids::YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH
    ));
}

/// The bob distance, the reel time and the wait are drawn from their windows
/// at the cast (Java `Rnd.get(min, max)` each), not pinned to the minimum.
#[test]
fn fishing_cast_draws_distance_reel_time_and_wait() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = shore_angler(&mut world);
    world.data.fishing_data.bait_distance_max = 100; // 90..100
    let mut bait = bait_row(FISH, false);
    bait.time_max = 3000;
    bait.wait_max = 3000;
    world.data.fishing_data.insert_bait_for_test(BAIT, bait);
    drain(&mut rx);

    world.force_rolls([10, 2000, 0]); // distance 100, reel 3000 ms, wait 1000 ms
    fishing::request_auto_fish(&mut world, ANGLER, true);
    let out = drain(&mut rx);
    let start = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FISHING_START))
        .expect("ExFishingStart");
    assert_eq!(i32::from_le_bytes(start[8..12].try_into().unwrap()), 200);

    world.force_roll(41); // the reel loses
    advance_ticks(&mut world, 29);
    assert_eq!(
        end_reason(&drain(&mut rx)),
        None,
        "still waiting for the bite"
    );
    advance_ticks(&mut world, 1);
    assert_eq!(end_reason(&drain(&mut rx)), Some(0), "reeled at 3 s");

    world.force_rolls([0, 0, 0]); // the next cast's distance, reel, wait
    advance_ticks(&mut world, 9);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_FISHING_START))
    );
    advance_ticks(&mut world, 1);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_FISHING_START)),
        "recast after the 1 s wait rolled with the first cast"
    );
}

/// A landed fish pays XP/SP from the rate window times the rod's multipliers
/// (no vitality); a catch roll past a table that sums below 100 lands nothing
/// but still ends WIN and spends the bait.
#[test]
fn fishing_win_pays_rod_multiplied_xp_and_may_catch_nothing() {
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = shore_angler(&mut world);
    world.data.experience =
        crate::data::ExperienceData::from_table(vec![0, 0, 1_000_000_000, 2_000_000_000], 3).into();
    angler(&mut world).level = 1;
    let fd = &mut world.data.fishing_data;
    (
        fd.xp_rate_min,
        fd.xp_rate_max,
        fd.sp_rate_min,
        fd.sp_rate_max,
    ) = (1.0, 3.0, 1.0, 1.0);
    fd.insert_rod_for_test(
        ROD,
        crate::data::fishing_data::FishingRod {
            reduce_fishing_time: 0,
            xp_multiplier: 2.5,
            sp_multiplier: 2.5,
        },
    );
    let mut bait = bait_row(FISH, false);
    bait.catches[0].chance = 70;
    bait.catches[0].multiplier = 1000;
    fd.insert_bait_for_test(BAIT, bait);

    let (exp0, sp0) = {
        let p = world.objects.get_component::<Player>(&ANGLER).unwrap();
        (p.exp, p.sp)
    };
    fishing::request_auto_fish(&mut world, ANGLER, true);
    // Win, catch, then the XP rate 1 + 2 * 0.5 = 2.
    world.force_rolls([0, 0, 500_000]);
    advance_ticks(&mut world, 10);
    let p = world.objects.get_component::<Player>(&ANGLER).unwrap();
    assert_eq!(p.exp - exp0, 5000, "2 * 1^2.2 * 1000, times the rod's 2.5");
    assert_eq!(p.sp - sp0, 2500, "1 * 1000, times 2.5");
    assert_eq!(item_count(&world, ANGLER, FISH), 1);

    // The next cast: win, but the catch roll 80 is past the 70 % row.
    advance_ticks(&mut world, 10);
    drain(&mut rx);
    world.force_rolls([0, 80]);
    advance_ticks(&mut world, 10);
    let out = drain(&mut rx);
    assert_eq!(end_reason(&out), Some(1), "still a WIN");
    assert_eq!(item_count(&world, ANGLER, FISH), 1, "nothing caught");
    assert_eq!(item_count(&world, ANGLER, BAIT), 3, "the bait is spent");
}

/// While fishing the player cannot move (`Player.isMovementDisabled`), cast
/// ("Only fishing skills may be used"), duel or sit; once the line is in,
/// sitting works again (it used to stay blocked for the whole session).
#[test]
fn fishing_blocks_moving_casting_dueling_and_sitting_until_it_stops() {
    use crate::game_loop::character::sit_stand;
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = shore_angler(&mut world);
    assert_eq!(
        crate::game_loop::combat::duel::can_duel(&world, ANGLER),
        Ok(())
    );

    fishing::request_auto_fish(&mut world, ANGLER, true);
    assert!(fishing::is_fishing(&world, ANGLER));
    assert!(crate::game_loop::skills::abnormal::is_movement_disabled(
        &world, ANGLER
    ));
    assert_eq!(
        crate::game_loop::combat::duel::can_duel(&world, ANGLER),
        Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_FISHING)
    );
    drain(&mut rx);
    crate::game_loop::skills::cast::handle_request_magic_skill_use(
        &mut world,
        1,
        &magic_skill_use_body(1177, false),
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME
    ));
    sit_stand::sit_down(&mut world, ANGLER);
    assert!(!sit_stand::is_sitting(&world, ANGLER));

    fishing::request_auto_fish(&mut world, ANGLER, false);
    assert!(!crate::game_loop::skills::abnormal::is_movement_disabled(
        &world, ANGLER
    ));
    sit_stand::sit_down(&mut world, ANGLER);
    assert!(
        sit_stand::is_sitting(&world, ANGLER),
        "free to sit after fishing"
    );
}

/// `FishingZone`'s poll: the button lights for anyone in the zone who can fish
/// (no rod needed: the cast names what is missing), not while seated, and
/// lights on a later beat once the player stands.
#[test]
fn fishing_zone_poll_lights_the_button_once_the_player_can_fish() {
    use crate::model::components::space::ZoneFlags;
    let (mut world, _db, _l) = quest_test_world();
    let mut rx = shore_angler(&mut world);
    world
        .objects
        .add_components(&ANGLER, crate::model::inventory::Inventory::from_rows(&[]));
    world.objects.add_components(&ANGLER, ZoneFlags::default());
    set_angler_x(&mut world, 50_000);
    zones::revalidate_zone(&mut world, ANGLER, true);
    angler(&mut world).sitting = true;
    drain(&mut rx);

    set_angler_x(&mut world, 100);
    zones::revalidate_zone(&mut world, ANGLER, true);
    assert_eq!(
        last_auto_fish_available(&mut rx),
        None,
        "seated: no answer yet"
    );

    angler(&mut world).sitting = false;
    advance_ticks(&mut world, 15);
    assert_eq!(
        last_auto_fish_available(&mut rx),
        Some(true),
        "the next beat lights it"
    );
}
