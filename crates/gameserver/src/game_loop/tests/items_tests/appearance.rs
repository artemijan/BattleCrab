//! Appearance stones — `handlers/items/Appearance`, the shape-shifting
//! packets and the timed modification's end.

use super::*;
use crate::game_loop::items::appearance;
use data::appearance_data::AppearanceData;
use data::model::components::commerce::ShapeShiftRequest;
use data::model::inventory::ItemAppearance;
use network::client_packets::ex_opcodes as exop;
use network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 8930;
const CID: u32 = 1;
/// A-grade swords: the one restyled and the one whose look it borrows.
const TALLUM_BLADE: i32 = 80;
const DARK_LEGIONS_EDGE: i32 = 2500;
/// S-grade sword.
const CELESTIAL_BLADE: i32 = 82;
/// C-grade legs.
const CHAIN_GAITERS: i32 = 381;
/// Scroll: Modify Weapon (A-grade) — NORMAL, A-grade weapons.
const MODIFY_WEAPON_A: i32 = 36576;
/// Weapon Restoration Stone (A-grade) — RESTORE.
const RESTORE_WEAPON_A: i32 = 22416;
/// Metal Suit Pants Appearance Stone — FIXED, legs, look 23449.
const METAL_PANTS_STONE: i32 = 23494;
const METAL_SUIT_PANTS: i32 = 23449;

const TARGET_OID: i32 = 9701;
const EXTRACT_OID: i32 = 9702;
const STONE_OID: i32 = 9703;
const ADENA_OID: i32 = 9704;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.appearance =
        AppearanceData::load_from(data::DIST_GAME, &world.data.item_data).into();
    world.id_pool = 0x4b00_0000..0x4b00_0100;
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    give_item(
        &mut world,
        PLAYER,
        ADENA_OID,
        data::item_data::ADENA_ID,
        10_000_000,
    );
    (world, rx)
}

fn appearance_of(world: &World, oid: i32) -> Option<ItemAppearance> {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .and_then(|inv| inv.by_object_id(oid))
        .map(|it| it.appearance)
}

fn set_appearance(world: &mut World, oid: i32, a: ItemAppearance) {
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_item_appearance(oid, a);
}

fn has_item(world: &World, oid: i32) -> bool {
    appearance_of(world, oid).is_some()
}

fn use_stone(world: &mut World, stone_id: i32) {
    give_item(world, PLAYER, STONE_OID, stone_id, 1);
    on_packet(world, CID, use_item_packet(STONE_OID));
}

fn put_target(world: &mut World) {
    on_packet(
        world,
        CID,
        ex_packet(
            exop::REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM,
            &TARGET_OID.to_le_bytes(),
        ),
    );
}

fn put_extract(world: &mut World) {
    let body = [TARGET_OID.to_le_bytes(), EXTRACT_OID.to_le_bytes()].concat();
    on_packet(
        world,
        CID,
        ex_packet(
            exop::REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_ENCHANT_SUPPORT_ITEM,
            &body,
        ),
    );
}

fn apply(world: &mut World) {
    on_packet(
        world,
        CID,
        ex_packet(exop::REQUEST_SHAPE_SHIFTING_ITEM, &TARGET_OID.to_le_bytes()),
    );
}

fn ex_i32s(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| i32::from_le_bytes(*c))
        .collect()
}

/// A NORMAL stone opens the window, takes a target and an extract of the same
/// kind, and spends both the stone and the extract for the extract's look.
#[test]
fn a_normal_stone_lends_the_extracts_look() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    give_item(&mut world, PLAYER, EXTRACT_OID, DARK_LEGIONS_EDGE, 1);

    use_stone(&mut world, MODIFY_WEAPON_A);
    let choose = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM))
        .expect("window opens");
    // WEAPON (1), NORMAL (1), the stone.
    assert_eq!(ex_i32s(&choose), [1, 1, MODIFY_WEAPON_A]);
    assert!(world.objects.has_component::<ShapeShiftRequest>(&PLAYER));

    put_target(&mut world);
    let target = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT))
        .unwrap();
    assert_eq!(i32::from_le_bytes(target[3..7].try_into().unwrap()), 1);

    put_extract(&mut world);
    let extract = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT))
        .unwrap();
    assert_eq!(ex_i32s(&extract), [1]);

    apply(&mut world);
    let out = drain(&mut rx);
    let result = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_SHAPE_SHIFTING_RESULT))
        .unwrap();
    assert_eq!(ex_i32s(result), [1, TALLUM_BLADE, DARK_LEGIONS_EDGE]);
    assert_eq!(
        appearance_of(&world, TARGET_OID).unwrap().visual_id,
        DARK_LEGIONS_EDGE
    );
    assert!(!has_item(&world, EXTRACT_OID), "NORMAL spends the extract");
    assert!(!has_item(&world, STONE_OID), "the stone is spent");
    assert!(!world.objects.has_component::<ShapeShiftRequest>(&PLAYER));
}

/// The item block carries the look under mask bit 0x08, after the enchant
/// options and before the soul crystals.
#[test]
fn the_item_block_writes_the_visual_id() {
    let (mut world, _rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: DARK_LEGIONS_EDGE,
            ..Default::default()
        },
    );
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    let item = inv.by_object_id(TARGET_OID).unwrap();
    let template = world.data.item_data.get(TALLUM_BLADE).unwrap();
    let mut w = commons::network::PacketWriter::new();
    network::enter_world::write_item_entry(&mut w, item, template, false);
    let bytes = w.into_bytes();
    assert_eq!(bytes[0] & 0x08, 0x08);
    assert_eq!(
        i32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap()),
        DARK_LEGIONS_EDGE
    );
}

/// A higher-grade item cannot lend its look.
#[test]
fn a_higher_grade_extract_is_refused() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    give_item(&mut world, PLAYER, EXTRACT_OID, CELESTIAL_BLADE, 1);
    use_stone(&mut world, MODIFY_WEAPON_A);
    put_target(&mut world);
    drain(&mut rx);

    put_extract(&mut world);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_EXTRACT_FROM_ITEMS_THAT_ARE_HIGHER_GRADE_THAN_ITEMS_TO_BE_MODIFIED
    ));
    assert_eq!(
        world
            .objects
            .get_component::<ShapeShiftRequest>(&PLAYER)
            .unwrap()
            .extract_oid,
        0
    );
}

/// A second stone is refused while the window is open.
#[test]
fn a_second_stone_waits_for_the_first() {
    let (mut world, mut rx) = world();
    use_stone(&mut world, MODIFY_WEAPON_A);
    drain(&mut rx);
    // Opening the window spends nothing: the same stone is used again.
    on_packet(&mut world, CID, use_item_packet(STONE_OID));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::APPEARANCE_MODIFICATION_OR_RESTORATION_IN_PROGRESS_PLEASE_TRY_AGAIN_AFTER_COMPLETING_THIS_TASK
    ));
}

/// Cancelling closes the request with `FAILED`.
#[test]
fn cancel_drops_the_request() {
    let (mut world, mut rx) = world();
    use_stone(&mut world, MODIFY_WEAPON_A);
    drain(&mut rx);
    on_packet(
        &mut world,
        CID,
        ex_packet(exop::REQUEST_EX_CANCEL_SHAPE_SHIFTING_ITEM, &[]),
    );
    let result = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_SHAPE_SHIFTING_RESULT))
        .unwrap();
    assert_eq!(ex_i32s(&result), [0, 0, 0]);
    assert!(!world.objects.has_component::<ShapeShiftRequest>(&PLAYER));
}

/// A FIXED stone sets its own look and records itself as the stone.
#[test]
fn a_fixed_stone_sets_its_own_look() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, CHAIN_GAITERS, 1);
    use_stone(&mut world, METAL_PANTS_STONE);
    put_target(&mut world);
    apply(&mut world);
    let result = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, opcodes::EX_SHAPE_SHIFTING_RESULT))
        .unwrap();
    assert_eq!(ex_i32s(&result), [1, CHAIN_GAITERS, METAL_SUIT_PANTS]);
    assert_eq!(
        appearance_of(&world, TARGET_OID).unwrap(),
        ItemAppearance {
            visual_id: METAL_SUIT_PANTS,
            stone_id: METAL_PANTS_STONE,
            life_time: 0,
        }
    );
}

/// A FIXED stone for legs refuses a weapon with Java's "armor only".
#[test]
fn a_fixed_armor_stone_refuses_a_weapon() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    use_stone(&mut world, METAL_PANTS_STONE);
    drain(&mut rx);
    put_target(&mut world);
    assert!(has_sm(&drain(&mut rx), sm_ids::ARMOR_ONLY));
}

/// A RESTORE stone puts the item's own look back, with Java's "temporary
/// modification has expired" message.
#[test]
fn a_restore_stone_ends_the_modification() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: DARK_LEGIONS_EDGE,
            ..Default::default()
        },
    );
    use_stone(&mut world, RESTORE_WEAPON_A);
    put_target(&mut world);
    apply(&mut world);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::S1_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED
    ));
    assert_eq!(
        appearance_of(&world, TARGET_OID).unwrap(),
        ItemAppearance::default()
    );
}

/// Restoring an unmodified item is refused.
#[test]
fn restore_refuses_an_unmodified_item() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    use_stone(&mut world, RESTORE_WEAPON_A);
    drain(&mut rx);
    put_target(&mut world);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_RESTORE_ITEMS_THAT_HAVE_NOT_BEEN_MODIFIED
    ));
}

/// The sweep ends a timed modification that ran out, with the enchanted
/// variant of the message for an enchanted item.
#[test]
fn the_sweep_ends_a_spent_modification() {
    let (mut world, mut rx) = world();
    give_item(&mut world, PLAYER, TARGET_OID, TALLUM_BLADE, 1);
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_item_enchant(TARGET_OID, 3);
    let now = commons::util::now_millis();
    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: DARK_LEGIONS_EDGE,
            stone_id: 0,
            life_time: now + 3_600_000,
        },
    );
    appearance::sweep(&mut world);
    assert_eq!(
        appearance_of(&world, TARGET_OID).unwrap().visual_id,
        DARK_LEGIONS_EDGE
    );

    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: DARK_LEGIONS_EDGE,
            stone_id: 0,
            life_time: now - 1,
        },
    );
    drain(&mut rx);
    appearance::sweep(&mut world);
    assert_eq!(
        appearance_of(&world, TARGET_OID).unwrap(),
        ItemAppearance::default()
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::S1_S2_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED
    ));
}

/// At load, a modification already past its time is dropped.
#[test]
fn restore_drops_a_spent_modification() {
    let mut row = data::model::char_data::ItemRow {
        appearance: ItemAppearance {
            visual_id: DARK_LEGIONS_EDGE,
            stone_id: 0,
            life_time: 1_000,
        },
        ..item_row_at(TARGET_OID, TALLUM_BLADE, 1, "INVENTORY", 0)
    };
    data::model::player_load::restore_item_appearance(&mut row, 2_000);
    assert_eq!(row.appearance, ItemAppearance::default());

    row.appearance = ItemAppearance {
        visual_id: DARK_LEGIONS_EDGE,
        stone_id: 0,
        life_time: 3_000,
    };
    data::model::player_load::restore_item_appearance(&mut row, 2_000);
    assert_eq!(row.appearance.visual_id, DARK_LEGIONS_EDGE);
}

/// `getVisualId()` hides a FIXED look whose stone keeps the owner's race out,
/// by its `raceNot` or by a `race` list without it. No stone, or one that is
/// not loaded, hides nothing.
#[test]
fn a_race_barred_stone_hides_the_look() {
    use data::appearance_data::AppearanceStone;
    use data::enums::Race;
    const LOOK: i32 = 500;
    let mut data = AppearanceData::default();
    data.insert_for_test(AppearanceStone {
        id: 1,
        races_not: vec![Race::Ertheia],
        ..Default::default()
    });
    data.insert_for_test(AppearanceStone {
        id: 2,
        races: vec![Race::Ertheia],
        ..Default::default()
    });
    // (stone, look on a Human, look on an Ertheia)
    for (stone_id, human, ertheia) in [(1, LOOK, 0), (2, 0, LOOK), (0, LOOK, LOOK), (3, LOOK, LOOK)]
    {
        let a = ItemAppearance {
            visual_id: LOOK,
            stone_id,
            life_time: 0,
        };
        let seen = [Race::Human, Race::Ertheia].map(|r| data.visual_id(&a, r as i32));
        assert_eq!(seen, [human, ertheia], "stone {stone_id}");
    }
}

/// Metal Suit set (291, `Visual_Sets.xml`): Resurrection Device per piece.
const RESURRECTION_DEVICE: i32 = 22918;

fn with_sets(world: &mut World) {
    world.data.armor_sets = data::armor_set_data::ArmorSetData::load_from(data::DIST_GAME).into();
}

fn skill_level(world: &World, id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&PLAYER)
        .and_then(|b| b.0.get(&id).copied())
}

/// A worn item with a FIXED look that is a visual-set piece counts towards the
/// set, through `getVisualId`.
#[test]
fn a_fixed_look_counts_as_a_visual_set_piece() {
    let (mut world, _rx) = world();
    with_sets(&mut world);
    give_item(&mut world, PLAYER, TARGET_OID, CHAIN_GAITERS, 1);
    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: METAL_SUIT_PANTS,
            stone_id: METAL_PANTS_STONE,
            life_time: 0,
        },
    );
    items::use_equipable_item(&mut world, CID, PLAYER, TARGET_OID);
    assert_eq!(skill_level(&world, RESURRECTION_DEVICE), Some(1));

    items::use_equipable_item(&mut world, CID, PLAYER, TARGET_OID);
    assert_eq!(skill_level(&world, RESURRECTION_DEVICE), None);
}

/// A look not set by a FIXED stone (NORMAL/BLESSED copy) does not count.
#[test]
fn a_copied_look_is_not_a_set_piece() {
    let (mut world, _rx) = world();
    with_sets(&mut world);
    give_item(&mut world, PLAYER, TARGET_OID, CHAIN_GAITERS, 1);
    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: METAL_SUIT_PANTS,
            ..Default::default()
        },
    );
    items::use_equipable_item(&mut world, CID, PLAYER, TARGET_OID);
    assert_eq!(skill_level(&world, RESURRECTION_DEVICE), None);
}

/// Java never reads `visual="true"`: the real piece completes the set too.
#[test]
fn a_real_visual_set_piece_counts() {
    let (mut world, _rx) = world();
    with_sets(&mut world);
    give_item(&mut world, PLAYER, TARGET_OID, METAL_SUIT_PANTS, 1);
    items::use_equipable_item(&mut world, CID, PLAYER, TARGET_OID);
    assert_eq!(skill_level(&world, RESURRECTION_DEVICE), Some(1));
}

/// Applying the FIXED stone to worn gear grants the set skill; the look
/// running out takes it away.
#[test]
fn restyling_worn_gear_moves_the_set_skill() {
    let (mut world, _rx) = world();
    with_sets(&mut world);
    give_item(&mut world, PLAYER, TARGET_OID, CHAIN_GAITERS, 1);
    items::use_equipable_item(&mut world, CID, PLAYER, TARGET_OID);
    use_stone(&mut world, METAL_PANTS_STONE);
    put_target(&mut world);
    apply(&mut world);
    assert_eq!(skill_level(&world, RESURRECTION_DEVICE), Some(1));

    let now = commons::util::now_millis();
    set_appearance(
        &mut world,
        TARGET_OID,
        ItemAppearance {
            visual_id: METAL_SUIT_PANTS,
            stone_id: METAL_PANTS_STONE,
            life_time: now - 1,
        },
    );
    appearance::sweep(&mut world);
    assert_eq!(skill_level(&world, RESURRECTION_DEVICE), None);
}
