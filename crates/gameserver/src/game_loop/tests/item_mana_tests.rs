//! The shadow-item mana clock ([`crate::game_loop::items::item_mana`]): a worn
//! item with a `duration` burns one mana a minute and disappears at zero.
//!
//! Essence's datapack has no shadow items, but its Java keeps the clock, so
//! the subject is a real Bastard Sword with a `duration` stamped onto its
//! template.

use super::*;
use crate::game_loop::character::inventory;
use crate::model::inventory::Inventory;

/// Bastard Sword, made a shadow weapon by [`mana_test_world`].
const SHADOW_WEAPON: i32 = 69;
/// The stamped `duration`, in minutes of mana.
const DURATION: i32 = 90;
const PLAYER_OID: i32 = 3001;

/// The real item catalog, with [`SHADOW_WEAPON`] given a [`DURATION`].
fn mana_test_world() -> (World, db::CmdRx) {
    let (mut world, db_rx, _link_rx) = quest_test_world();
    world.data.item_data = dist::items_owned();
    let mut template = world.data.item_data.get(SHADOW_WEAPON).unwrap().clone();
    template.duration = DURATION;
    world.data.item_data.insert_for_test(template);
    world.id_pool = 0x7000_0000..0x7000_1000;
    (world, db_rx)
}

fn mana_of(world: &World, player: i32, item_id: i32) -> Option<i32> {
    inv_item(world, player, item_id).map(|it| it.mana_left)
}

// ---------------------------------------------------------------------------
// The mana clock
// ---------------------------------------------------------------------------

/// Give the player a shadow weapon straight from the catalog and equip it.
/// Returns its object id.
fn equip_shadow_weapon(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    let oid =
        inventory::add_inventory_item(world, PLAYER_OID, SHADOW_WEAPON, 1).expect("granted")[0];
    items::use_equipable_item(world, 1, PLAYER_OID, oid);
    drain(rx);
    oid
}

/// Equipping burns the first point (Java `Player.useEquipableItem`) and arms
/// the 60 s beat; each beat burns one more while it stays on.
#[test]
fn a_worn_shadow_weapon_burns_one_mana_per_minute() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);

    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(89),
        "one point spent the moment it goes on"
    );
    assert!(
        world.item_mana_consuming.contains_key(&item_oid),
        "the beat is armed (Java `_consumingMana`)"
    );

    // One minute of wear.
    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
    );
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(88),
        "the 60 s beat spent another point"
    );
    // …and re-armed itself.
    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
    );
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(87),
        "the beat re-arms while worn"
    );
}

/// A weapon that is *not* worn never starts a beat at all — mana only burns
/// while equipped, which is what makes the 90 minutes usage time rather than
/// wall-clock time.
#[test]
fn an_unworn_shadow_weapon_does_not_burn_mana() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    inventory::add_inventory_item(&mut world, PLAYER_OID, SHADOW_WEAPON, 1);
    drain(&mut rx);

    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS * 5,
    );
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(DURATION),
        "untouched in the bag"
    );
    assert!(world.item_mana_consuming.is_empty(), "no beat was armed");
}

/// At zero the item unequips itself, is destroyed, and the player is told —
/// the whole point of a *shadow* weapon.
#[test]
fn at_zero_mana_the_shadow_weapon_unequips_and_disappears() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    // Fast-forward to the last point.
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER_OID)
        .unwrap()
        .set_mana_left(item_oid, 1);
    drain(&mut rx);

    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
    );
    let pkts = drain(&mut rx);

    assert_eq!(
        item_count(&world, PLAYER_OID, SHADOW_WEAPON),
        0,
        "the item is gone"
    );
    assert!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER_OID)
            .unwrap()
            .paperdoll_slot_of(item_oid)
            .is_none(),
        "and no longer on the paperdoll"
    );
    assert!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_0_AND_THE_ITEM_HAS_DISAPPEARED
        ),
        "the disappearance message is sent"
    );
    assert!(
        !world.item_mana_consuming.contains_key(&item_oid),
        "the beat is dropped with the item"
    );
}

/// The 10/5/1 warnings (Java's `switch (_mana)`), each sent exactly once as
/// the counter passes it.
#[test]
fn the_mana_countdown_warns_at_ten_five_and_one() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER_OID)
        .unwrap()
        .set_mana_left(item_oid, 11);
    drain(&mut rx);

    let mut seen = Vec::new();
    for _ in 0..10 {
        advance_world(
            &mut world,
            crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
        );
        seen.extend(ids_after_opcode(
            &drain(&mut rx),
            server_packets::opcodes::SYSTEM_MESSAGE,
        ));
    }
    for id in [
        server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_10,
        server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_5,
        server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_1_IT_WILL_DISAPPEAR_SOON,
    ] {
        assert_eq!(
            seen.iter().filter(|&&s| s == id).count(),
            1,
            "warning {id} sent exactly once"
        );
    }
}

/// A shadow item can't be melted down for free crystals (Java
/// `RequestCrystallizeItem`'s `isShadowItem()` guard). The Bastard Sword is
/// crystallizable (122 D-grade crystals), so the shadow guard is the only
/// thing that can refuse it.
#[test]
fn a_shadow_weapon_cannot_be_crystallized() {
    const CRYSTAL_D: i32 = 1458;
    let (mut world, _db_rx) = mana_test_world();
    let template = world.data.item_data.get(SHADOW_WEAPON).unwrap();
    assert!(template.crystal_count > 0, "the subject is crystallizable");

    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    let item_oid = inventory::add_inventory_item(&mut world, PLAYER_OID, SHADOW_WEAPON, 1)
        .expect("granted")[0];
    // The Crystallize skill above the D-grade requirement, so only the shadow
    // guard can refuse this.
    world.objects.add_components(
        &PLAYER_OID,
        SkillBook(std::collections::HashMap::from([(248, 5)])),
    );
    // Past the estimate gate too.
    world
        .objects
        .add_components(&PLAYER_OID, crate::model::components::player::InCrystallize);
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_i32(item_oid);
    w.write_i64(1);
    items::crystallize::handle_request_crystallize_item(&mut world, 1, &w.into_bytes());

    assert_eq!(
        item_count(&world, PLAYER_OID, SHADOW_WEAPON),
        1,
        "the shadow weapon survives"
    );
    assert_eq!(
        item_count(&world, PLAYER_OID, CRYSTAL_D),
        0,
        "no D-grade crystals were minted"
    );
}

/// Java `Player.useEquipableItem` spends one point **per equip** and none at
/// all when the item comes off — `decreaseMana(false)` sits inside the
/// `if (item.isEquipped())` half of the branch. Toggling a shadow weapon
/// therefore does cost mana on the way on, and that is upstream behaviour, but
/// it must cost exactly one point and only in that direction.
#[test]
fn each_equip_spends_one_point_and_taking_it_off_spends_none() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(89),
        "the first equip spent one point"
    );

    // Off again — Java's unequip branch never reaches `decreaseMana`.
    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    drain(&mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(89),
        "taking it off is free"
    );

    // …and back on: one more point, not two.
    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    drain(&mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(88),
        "the second equip spent exactly one more"
    );
}

/// `finish_equip_change` is the shared tail of far more than the equip click —
/// an enchant refreshing a worn item's glow, an augment re-applying its
/// options, `//mount` stripping a weapon all end there. Java charges mana in
/// `useEquipableItem` alone, so none of those may cost the wearer a point.
#[test]
fn refreshing_a_worn_shadow_weapon_spends_no_mana() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    let after_equip = mana_of(&world, PLAYER_OID, SHADOW_WEAPON);

    // Exactly what `enchant::apply_success` does to a worn item.
    for _ in 0..3 {
        items::finish_equip_change(&mut world, 1, PLAYER_OID, &[item_oid]);
    }
    drain(&mut rx);

    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        after_equip,
        "a paperdoll refresh is not an equip"
    );
}

/// Java's `_consumingMana` is a field on the `Item`, so a logout throws it away
/// and the next `EnterWorld` re-arms the beat. Ours is keyed by an object id
/// that comes straight back out of the `items` table, so the flag has to be
/// cleared by hand — and the beat the old session left in flight has to be
/// dropped, or the weapon ends up ticking twice a minute.
#[test]
fn a_relog_inside_the_beat_window_leaves_exactly_one_beat_running() {
    let (mut world, _db_rx) = mana_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    let armed_at = crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS;
    assert_eq!(
        world.item_mana_consuming.get(&item_oid),
        Some(&armed_at),
        "the first beat is due 60 s out"
    );

    // Half a minute in, the player logs out and straight back in.
    advance_world(&mut world, armed_at / 2);
    crate::game_loop::items::item_mana::on_player_leave_world(&mut world, PLAYER_OID);
    assert!(
        !world.item_mana_consuming.contains_key(&item_oid),
        "the flag does not outlive the session (Java's `Item` is discarded)"
    );
    crate::game_loop::items::item_mana::on_enter_world(&mut world, PLAYER_OID);
    drain(&mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(88),
        "`EnterWorld`'s sweep spends its point"
    );
    assert_eq!(
        world.item_mana_consuming.get(&item_oid),
        Some(&(world.tick + armed_at)),
        "and re-arms the beat — the whole point of clearing the flag"
    );

    // The old session's beat comes due first and must be ignored.
    advance_world(&mut world, armed_at / 2);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(88),
        "the orphaned beat spends nothing"
    );

    // The new one lands on schedule, and re-arms itself once, not twice.
    advance_world(&mut world, armed_at / 2);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(87),
        "the surviving beat burns a point"
    );
    advance_world(&mut world, armed_at);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_WEAPON),
        Some(86),
        "one point per minute, not two"
    );
}
