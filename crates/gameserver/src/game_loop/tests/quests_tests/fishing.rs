//! Fishing: casting, the win rolls, the shot and premium modifiers, and the
//! zone gate on auto-fish.

use super::*;

/// The bait row every fishing test uses: a guaranteed catch of `fish` after a
/// fixed one-second wait and reel, open to levels 1–100 so the player's level
/// never gates the bite.
fn bait_row(fish: i32, premium_only: bool) -> crate::data::fishing_data::FishingBait {
    crate::data::fishing_data::FishingBait {
        min_player_level: 1,
        max_player_level: 100,
        chance: 40.0,
        time_min: 1000,
        time_max: 1000,
        wait_min: 1000,
        wait_max: 1000,
        premium_only,
        catches: vec![crate::data::fishing_data::FishingCatch {
            item_id: fish,
            chance: 100.0,
            multiplier: 1.0,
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
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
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
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, false);
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    world.force_roll(0);
    world.force_roll(0);
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        1,
        "no fishing outside a fishing zone"
    );
}

/// `castLine`'s premium gates (only with the premium system on), and a player
/// standing in water can't fish.
#[test]
fn fishing_premium_and_underwater_gates() {
    use crate::data::zone_data::ZoneKind;
    use crate::model::components::space::Position;
    use crate::model::inventory::{Inventory, PaperdollSlot};
    use server_packets::sm_ids;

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

    let mut rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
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

    // Both premium gates only exist with the premium system on.
    world.cfg.premium.enabled = true;

    // --- `PremiumOnlyFishing`: no premium, no fishing at all. ---
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_FISH_AS_YOU_DO_NOT_MEET_THE_REQUIREMENTS
    ));

    // --- Premium-only bait, no premium account → the cast never starts. ---
    world.cfg.premium.only_fishing = false;
    world
        .data
        .fishing_data
        .insert_bait_for_test(BAIT, bait(true));
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::FAILED_PLEASE_TRY_AGAIN_USING_THE_CORRECT_BAIT
    ));
    advance_ticks(&mut world, 12);
    assert_eq!(item_count(&world, 3001, FISH), 0, "premium bait blocked");
    assert_eq!(item_count(&world, 3001, BAIT), 10, "no bait consumed");

    // --- Control: the same bait, non-premium, lands a fish. ---
    world
        .data
        .fishing_data
        .insert_bait_for_test(BAIT, bait(false));
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    world.force_roll(0); // win
    world.force_roll(0); // catch
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        1,
        "non-premium bait catches"
    );
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, false);

    // --- Gate 2: standing in the water zone → can't fish. ---
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 500; // inside the water zone (160..1000)
    drain(&mut rx);
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_FISH_WHILE_UNDER_WATER
    ));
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
        ActionType::Fishingshot,
    );
    // `FishShots.onItemUse` refuses an item with no `NORMAL` skills.
    let mut shot = world.data.item_data.get(FISH_SHOT).unwrap().clone();
    shot.item_skills = vec![(2181, 1)];
    world.data.item_data.insert_for_test(shot);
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
    inject(&mut world, 3001, 0x4700_0023, FISH_SHOT, 10);
    insert_zone(&mut world, ZoneKind::Fishing, 0, 160, 0, 1000);
    insert_zone(&mut world, ZoneKind::Water, 160, 1000, 0, 1000);

    // --- No shots: the 40% chance loses on a roll of 41. ---
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    world.force_roll(41); // reel win roll: 41 > 40 → lose
    advance_ticks(&mut world, 12);
    assert_eq!(
        item_count(&world, 3001, FISH),
        0,
        "bare 40%: 41 > 40 → lose"
    );
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, false);

    // --- Fishing shots on: the chance doubles to 80%, so the same 41 wins. ---
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .auto_shots = vec![FISH_SHOT];
    crate::game_loop::activities::fishing::handle_auto_fish(&mut world, 3001, true);
    world.force_roll(41); // reel win roll: 41 ≤ 80 → win
    world.force_roll(0); // catch-table roll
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

/// `FishingZone.onEnter` lights the client's auto-fish button
/// (`ExAutoFishAvailable` YES) and re-checks every 1.5 s; `onExit` dims it.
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

    // Read the latest `ExAutoFishAvailable` flag from the outbound packets.
    let read_avail = |rx: &mut _| -> Option<bool> {
        drain(rx).iter().rev().find_map(|p| {
            (p.first() == Some(&server_packets::opcodes::EX)
                && i16::from_le_bytes(p[1..3].try_into().ok()?)
                    == server_packets::opcodes::EX_AUTO_FISH_AVAILABLE)
                .then(|| p[3] != 0)
        })
    };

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

const ROD: i32 = 45492;
const BAIT: i32 = 47547;
const FISH: i32 = 47550;

/// A level-20 player at (100, 200) with rod and 5 baits on, a fishing zone
/// over x 0..160 and water east of it; outbox drained.
fn fishing_setup() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    (crate::db::CmdRx, UnboundedReceiver<LoginLinkCommand>),
) {
    use crate::data::zone_data::ZoneKind;
    use crate::model::inventory::{Inventory, PaperdollSlot};
    let (mut world, db, l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (ROD, "Fishing Rod", false),
            (BAIT, "Bait", true),
            (FISH, "Ugly Fish", true),
        ],
    );
    install_tackle(&mut world, ROD, BAIT, FISH);
    let mut rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 20;
    let inv = Inventory::from_rows(&[
        item_row(0x4700_0041, ROD, 1, PaperdollSlot::RHand),
        item_row(0x4700_0042, BAIT, 5, PaperdollSlot::LHand),
    ]);
    world.objects.add_components(&3001, inv);
    insert_zone(&mut world, ZoneKind::Fishing, 0, 160, 0, 1000);
    insert_zone(&mut world, ZoneKind::Water, 160, 1000, 0, 1000);
    drain(&mut rx);
    (world, rx, (db, l))
}

fn ex_of(out: &[Vec<u8>], sub: i16) -> Vec<&Vec<u8>> {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::EX && i16::from_le_bytes([p[1], p[2]]) == sub)
        .collect()
}

/// The `ExFishingEnd` reason bytes in `out`.
fn end_reasons(out: &[Vec<u8>]) -> Vec<u8> {
    ex_of(out, server_packets::opcodes::EX_FISHING_END)
        .iter()
        .map(|p| p[7])
        .collect()
}

/// `ExRequestAutoFish`'s byte picks start or stop; `castLine` stops the
/// player, plays the cast sound and says so; `stopFishing(PLAYER_STOP)`
/// reels in with `STOP` and says it too.
#[test]
fn auto_fish_starts_on_a_set_byte_and_stops_on_zero() {
    use crate::game_loop::activities::fishing::{handle_auto_fish, is_fishing};
    use server_packets::{opcodes, sm_ids};
    let (mut world, mut rx, _g) = fishing_setup();

    handle_auto_fish(&mut world, 3001, true);
    let out = drain(&mut rx);
    assert!(is_fishing(&world, 3001));
    assert!(out.iter().any(|p| p[0] == opcodes::STOP_MOVE));
    assert!(out.iter().any(|p| p[0] == opcodes::PLAY_SOUND));
    assert_eq!(ex_of(&out, opcodes::EX_FISHING_START).len(), 1);
    assert_eq!(ex_of(&out, opcodes::EX_USER_INFO_FISHING).len(), 1);
    assert!(has_sm(&out, sm_ids::YOU_CAST_YOUR_LINE_AND_START_TO_FISH));

    // A second start while fishing does nothing.
    handle_auto_fish(&mut world, 3001, true);
    assert!(drain(&mut rx).is_empty());

    handle_auto_fish(&mut world, 3001, false);
    let out = drain(&mut rx);
    assert!(!is_fishing(&world, 3001));
    assert_eq!(end_reasons(&out), vec![2]);
    assert_eq!(ex_of(&out, opcodes::EX_USER_INFO_FISHING).len(), 1);
    assert!(has_sm(&out, sm_ids::YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING));
    // The pending reel is gone with it.
    advance_ticks(&mut world, 12);
    assert_eq!(item_count(&world, 3001, BAIT), 5);

    handle_auto_fish(&mut world, 3001, false);
    assert!(drain(&mut rx).is_empty());
}

/// `FishingEndReason` is LOSE 0, WIN 1; a lost bite still eats the bait and
/// says the fish got away. The line goes back out after the bait's wait.
#[test]
fn a_reel_in_reports_lose_zero_and_win_one() {
    use crate::game_loop::activities::fishing::handle_auto_fish;
    use server_packets::{opcodes, sm_ids};
    let (mut world, mut rx, _g) = fishing_setup();

    handle_auto_fish(&mut world, 3001, true);
    world.force_roll(99); // 99 > 40 → lose
    advance_ticks(&mut world, 12);
    let out = drain(&mut rx);
    assert_eq!(end_reasons(&out), vec![0]);
    assert!(has_sm(
        &out,
        sm_ids::THE_BAIT_HAS_BEEN_LOST_BECAUSE_THE_FISH_GOT_AWAY
    ));
    assert_eq!(item_count(&world, 3001, BAIT), 4);

    // The recast fires after the 1 s wait, then the next reel.
    advance_ticks(&mut world, 10);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CAST_YOUR_LINE_AND_START_TO_FISH
    ));
    world.force_roll(0); // win
    world.force_roll(0); // catch
    advance_ticks(&mut world, 12);
    let out = drain(&mut rx);
    assert_eq!(end_reasons(&out), vec![1]);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1));
    assert_eq!(ex_of(&out, opcodes::EX_USER_INFO_FISHING).len(), 1);
    assert_eq!(item_count(&world, 3001, FISH), 1);
}

/// `castLine` refuses in Java's order, each with its own message, and ends
/// the session.
#[test]
fn cast_line_refusals_name_the_reason() {
    use crate::game_loop::activities::fishing::{handle_auto_fish, is_fishing};
    use crate::model::components::space::Position;
    use crate::model::inventory::{Inventory, PaperdollSlot};
    use server_packets::sm_ids;
    let (mut world, mut rx, _g) = fishing_setup();
    let mut refused = |world: &mut World, sm: i16| {
        handle_auto_fish(world, 3001, true);
        assert!(has_sm(&drain(&mut rx), sm), "expected {sm}");
        assert!(!is_fishing(world, 3001));
    };

    // Out of the bait's level range.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 101;
    refused(
        &mut world,
        sm_ids::YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS,
    );
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 20;

    // A private store.
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .store_type = 1;
    refused(
        &mut world,
        sm_ids::YOU_CANNOT_FISH_WHILE_USING_A_RECIPE_BOOK_PRIVATE_WORKSHOP_OR_PRIVATE_STORE,
    );
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .store_type = 0;

    // Outside the fishing zone.
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 50_000;
    refused(&mut world, sm_ids::YOU_CAN_T_FISH_HERE);
    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 100;

    // No rod: the bait check comes first, so keep the bait on.
    world.objects.add_components(
        &3001,
        Inventory::from_rows(&[item_row(0x4700_0043, BAIT, 5, PaperdollSlot::LHand)]),
    );
    refused(&mut world, sm_ids::YOU_DO_NOT_HAVE_A_FISHING_ROD);

    // No bait at all.
    world
        .objects
        .add_components(&3001, Inventory::from_rows(&[]));
    refused(
        &mut world,
        sm_ids::YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH,
    );
}

/// `FishingBait.getRandom` walks the table and finds nothing past its end.
#[test]
fn a_catch_table_short_of_100_can_come_up_empty() {
    let mut bait = bait_row(FISH, false);
    bait.catches[0].chance = 30.0;
    assert!(bait.pick_catch(29).is_some());
    assert!(bait.pick_catch(30).is_none());
}

/// `FishingZone`'s poll lights the button on entry and every 1.5 s while the
/// player could fish; a fishing player gets no packet; leaving dims it.
#[test]
fn the_fishing_zone_polls_every_one_and_a_half_seconds() {
    use crate::game_loop::activities::fishing::handle_auto_fish;
    use crate::model::components::space::{Position, ZoneFlags};
    use server_packets::opcodes;
    let (mut world, mut rx, _g) = fishing_setup();
    world.objects.add_components(&3001, ZoneFlags::default());
    let avail = |out: &[Vec<u8>]| -> Vec<u8> {
        ex_of(out, opcodes::EX_AUTO_FISH_AVAILABLE)
            .iter()
            .map(|p| p[3])
            .collect()
    };

    zones::revalidate_zone(&mut world, 3001, true);
    assert_eq!(avail(&drain(&mut rx)), vec![1]);
    advance_ticks(&mut world, 15);
    assert_eq!(avail(&drain(&mut rx)), vec![1]);

    handle_auto_fish(&mut world, 3001, true);
    drain(&mut rx);
    advance_ticks(&mut world, 5); // the poll lands before the reel
    assert!(avail(&drain(&mut rx)).is_empty());
    handle_auto_fish(&mut world, 3001, false);

    world
        .objects
        .get_component_mut::<Position>(&3001)
        .unwrap()
        .x = 50_000;
    zones::revalidate_zone(&mut world, 3001, true);
    assert_eq!(avail(&drain(&mut rx)), vec![0]);
    // The chain notices on its next beat, says NO once more, and stops.
    advance_ticks(&mut world, 30);
    assert_eq!(avail(&drain(&mut rx)), vec![0]);
}

/// While fishing: no skills (1448), no items but the fishing shots (1471),
/// no sitting, no moving.
#[test]
fn a_fishing_player_can_do_little_else() {
    use crate::game_loop::activities::fishing::handle_auto_fish;
    use server_packets::sm_ids;
    let (mut world, mut rx, _g) = fishing_setup();
    inject(&mut world, 3001, 0x4700_0050, 1060, 1); // a healing potion
    handle_auto_fish(&mut world, 3001, true);
    drain(&mut rx);

    crate::game_loop::items::handle_use_item(&mut world, 1, &use_item_body(0x4700_0050));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3
    ));

    crate::game_loop::character::sit_stand::handle_sit_stand(&mut world, 3001);
    assert!(!crate::game_loop::character::sit_stand::is_sitting(
        &world, 3001
    ));
    assert!(crate::game_loop::abnormal::is_movement_disabled(
        &world, 3001
    ));
}

/// `checkUseMagicConditions`: any skill while fishing is refused with 1448.
#[test]
fn a_fishing_player_casts_nothing() {
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.objects.add_components(
        &3001,
        crate::model::components::player::FishingSession {
            is_fishing: true,
            ..Default::default()
        },
    );
    crate::game_loop::combat::target::set_ref(&mut world, 3001, Some(3001));
    drain(&mut rx);
    crate::game_loop::skills::cast::use_magic(&mut world, 1, 3001, 1068, false, false);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME
    ));
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&3001)
    );
}
