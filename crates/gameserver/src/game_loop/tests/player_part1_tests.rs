//! Parity round 10, `Player` lines 1-4000 and `PlayerStat`: the lines
//! `useEquippableItem` sends, the `MaxAdena` cap, `destroyItemByItemId` for
//! adena and for "all", `removeExpAndSp`, and the reputation setter's
//! message and relation broadcast.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::data::item_data::kinds::ItemKind;
use crate::game_loop::character::inventory;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 3101;
const VIEWER: i32 = 3102;
const CID: u32 = 1;
const VIEWER_CID: u32 = 2;
/// Synthetic agathion charms, with no skills to summon anything.
const CHARM_A: i32 = 9_700_001;
const CHARM_B: i32 = 9_700_002;
const CHARM_C: i32 = 9_700_003;
/// A plain stackable etc item.
const PEBBLE: i32 = 9_700_010;
/// A chest piece on the dist (what `equip_effect_tests` wears).
const CHEST: i32 = 23;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    world.data.item_data = dist::items_owned();
    for id in [CHARM_A, CHARM_B, CHARM_C] {
        let mut t = crate::data::item_data::template::ItemTemplate::default();
        t.item_id = id;
        t.name = "Charm".into();
        t.kind = ItemKind::Armor;
        t.body_part = crate::data::item_data::SLOT_AGATHION;
        // No mana and no time limit (`ItemTemplate::default()` has 0 mana,
        // which `on_item_equipped` would burn out on the spot).
        t.duration = -1;
        t.time = -1;
        world.data.item_data.insert_for_test(t);
    }
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = PEBBLE;
    t.name = "Pebble".into();
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    let rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    (world, rx)
}

fn add(world: &mut World, item_id: i32, count: i64) -> i32 {
    inventory::add_inventory_item(world, PLAYER, item_id, count).unwrap()[0]
}

fn use_now(world: &mut World, item_oid: i32) {
    crate::game_loop::items::use_equippable_item_now(world, CID, PLAYER, item_oid);
}

/// The system message ids in a batch, in order, that fall in `range`.
fn sms_in(out: &[Vec<u8>], range: std::ops::RangeInclusive<i16>) -> Vec<i16> {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .map(|p| sm_id(p))
        .filter(|id| range.contains(id))
        .collect()
}

fn player(world: &World) -> &Player {
    world.objects.get_component::<Player>(&PLAYER).unwrap()
}

/// `useEquippableItem`: "You have equipped your $s1." on, "$s1 has been
/// unequipped." off. The port sent neither.
#[test]
fn equipping_and_taking_off_say_so() {
    let (mut world, mut rx) = world();
    let chest = add(&mut world, CHEST, 1);
    drain(&mut rx);
    use_now(&mut world, chest);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .paperdoll_object_id(PaperdollSlot::Chest),
        chest
    );
    assert!(has_sm(&drain(&mut rx), sm_ids::EQUIPPED_S1));
    use_now(&mut world, chest);
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_HAS_BEEN_UNEQUIPPED));
}

/// An agathion into an empty first slot is the primary one (its power
/// unlocked, then "summoned as a Primary Agathion"); the next one is a
/// secondary; taking one off seals its power. With no slot open, "No
/// equipment slot available."
#[test]
fn agathions_are_primary_then_secondary_and_sealed() {
    let (mut world, mut rx) = world();
    // Before `EnterWorld` finishes, five agathion slots are open.
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .entered_world = false;
    let a = add(&mut world, CHARM_A, 1);
    let b = add(&mut world, CHARM_B, 1);
    let c = add(&mut world, CHARM_C, 1);
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_enchant_level(b, 3);
    drain(&mut rx);

    use_now(&mut world, a);
    assert_eq!(
        sms_in(&drain(&mut rx), 4521..=4532),
        [
            sm_ids::S1_S_POWER_WAS_UNLOCKED_THEREBY_ACTIVATING_ALL_ITS_ABILITIES,
            sm_ids::S1_WAS_SUMMONED_AS_A_PRIMARY_AGATHION,
        ]
    );
    use_now(&mut world, b);
    assert_eq!(
        sms_in(&drain(&mut rx), 4521..=4532),
        [
            sm_ids::ONLY_S1_S2_S_UNIQUE_ABILITY_BECOMES_ACTIVE,
            sm_ids::S1_S2_WAS_SUMMONED_AS_A_SECONDARY_AGATHION,
        ]
    );
    use_now(&mut world, b);
    assert_eq!(
        sms_in(&drain(&mut rx), 4521..=4532),
        [sm_ids::S1_S2_S_POWER_WAS_SEALED]
    );

    // In the world with no `AgathionSlots` stat, no slot is open.
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .entered_world = true;
    use_now(&mut world, c);
    assert!(has_sm(&drain(&mut rx), sm_ids::NO_EQUIPMENT_SLOT_AVAILABLE));
    assert!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .paperdoll_slot_of(c)
            .is_none()
    );
}

/// `Player.addAdena`: a gain is held to `MaxAdena - getAdena()`, and a full
/// purse takes nothing.
#[test]
fn adena_gains_stop_at_max_adena() {
    let (mut world, _rx) = world();
    let held = inventory::adena(&world, PLAYER);
    world.cfg.character.max_adena = held + 1000;
    inventory::add_inventory_item(&mut world, PLAYER, ADENA_ID, 900);
    inventory::add_inventory_item(&mut world, PLAYER, ADENA_ID, 500);
    assert_eq!(inventory::adena(&world, PLAYER), held + 1000);
    inventory::add_inventory_item(&mut world, PLAYER, ADENA_ID, 5);
    assert_eq!(inventory::adena(&world, PLAYER), held + 1000);
}

/// `destroyItemByItemId` hands adena to `reduceAdena` (its own messages),
/// and a negative count takes everything of the item.
#[test]
fn destroy_by_item_id_adena_and_all() {
    let (mut world, mut rx) = world();
    add(&mut world, ADENA_ID, 100);
    let held = inventory::adena(&world, PLAYER);
    drain(&mut rx);
    assert!(!inventory::destroy_item_by_item_id(
        &mut world,
        PLAYER,
        ADENA_ID,
        held + 1
    ));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA
    ));
    assert!(inventory::destroy_item_by_item_id(
        &mut world, PLAYER, ADENA_ID, 50
    ));
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_ADENA_DISAPPEARED));
    assert_eq!(inventory::adena(&world, PLAYER), held - 50);

    add(&mut world, PEBBLE, 7);
    drain(&mut rx);
    assert!(inventory::destroy_item_by_item_id(
        &mut world, PLAYER, PEBBLE, -1
    ));
    assert_eq!(inventory::count_of(&world, PLAYER, PEBBLE), 0);
    assert!(has_sm(&drain(&mut rx), sm_ids::S2_S1_S_DISAPPEARED));
}

/// `PlayerStat.removeExpAndSp`: both "decreased" lines, and no delevel at or
/// under `DelevelMinimum` (85 on the dist): the loss stops at the level's
/// threshold. Above it the level follows the exp down.
#[test]
fn remove_exp_and_sp_keeps_the_level_under_delevel_minimum() {
    let (mut world, mut rx) = world();
    let lvl3 = world.data.experience.exp_for_level(3);
    let lvl5 = world.data.experience.exp_for_level(5);
    {
        let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
        p.level = 5;
        p.exp = lvl5 + 500;
        p.sp = 300;
    }
    drain(&mut rx);
    crate::game_loop::death::remove_exp_and_sp(&mut world, PLAYER, 2000, 100, true);
    assert_eq!((player(&world).exp, player(&world).level), (lvl5, 5));
    assert_eq!(player(&world).sp, 200);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOUR_XP_HAS_DECREASED_BY_S1));
    assert!(has_sm(&out, sm_ids::YOUR_SP_HAS_DECREASED_BY_S1));

    world.cfg.character.delevel_minimum = 1;
    crate::game_loop::death::remove_exp_and_sp(&mut world, PLAYER, lvl5 - lvl3, 0, false);
    assert_eq!((player(&world).exp, player(&world).level), (lvl3, 3));
    let out = drain(&mut rx);
    assert!(!has_sm(&out, sm_ids::YOUR_XP_HAS_DECREASED_BY_S1), "quiet");
}

/// Exp worked off a PK's karma goes through `setReputation`: "Your
/// reputation has been changed to $s1.", and a `RelationChanged` to whoever
/// can see them.
#[test]
fn karma_worked_off_by_exp_is_announced() {
    let (mut world, mut rx) = world();
    let mut viewer_rx = ingame_caster(&mut world, VIEWER_CID, VIEWER, 50, 0);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .reputation = -1_000_000;
    drain(&mut rx);
    drain(&mut viewer_rx);
    crate::game_loop::death::add_exp_and_sp(&mut world, PLAYER, 360_000.0, 0.0, false);
    assert!(player(&world).reputation > -1_000_000);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1
    ));
    assert!(
        drain(&mut viewer_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::RELATION_CHANGED),
        "the onlooker hears the new relation"
    );
}
