//! `Player.doPickupItem` and `Item.pickupMe`: drop protection, the refusals,
//! herbs, the "Attention" line, and the party's share of what is lifted.

use super::*;
use crate::game_loop::items::ground_items::{self, DropSource, spawn_ground_item};
use crate::model::components::commerce::GroundItem;
use crate::model::party::LootRule;
use crate::network::server_packets::sm_ids;

const PICKER: i32 = 9200;
const OTHER: i32 = 9201;
/// Short Sword — a plain, droppable weapon.
const SWORD: i32 = 1;

fn two_players() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut a = ingame_player_access(&mut world, 1, PICKER, 0);
    let mut b = ingame_player_access(&mut world, 2, OTHER, 0);
    drain(&mut a);
    drain(&mut b);
    (world, a, b)
}

/// An item lying where both players stand.
fn floor_item(world: &mut World, item_id: i32, count: i64) -> i32 {
    spawn_ground_item(world, item_id, count, 0, 1, 2, 3, 0, DropSource::Npc)
}

fn held(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| inv.count_of(item_id))
}

/// `DropProtection`: an NPC's drop is held for its killer (and the killer's
/// party) for 15 s; anyone else gets 56 and the item stays put.
#[test]
fn a_protected_drop_refuses_a_stranger_for_15_seconds() {
    let (mut world, mut a, _b) = two_players();
    let item = floor_item(&mut world, SWORD, 1);
    ground_items::protect(&mut world, item, OTHER);

    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1
    ));
    assert!(world.objects.has_component::<GroundItem>(&item));

    world.tick += crate::scheduler::ms_to_ticks(15_000u64);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);
    assert!(!world.objects.has_component::<GroundItem>(&item));
    assert_eq!(held(&world, PICKER, SWORD), 1);
}

/// The protecting player's party may take it straight away.
#[test]
fn a_protected_drop_is_free_to_the_protectors_party() {
    let (mut world, _a, _b) = two_players();
    make_party(&mut world, &[PICKER, OTHER], LootRule::FindersKeepers);
    let item = floor_item(&mut world, SWORD, 1);
    ground_items::protect(&mut world, item, OTHER);

    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);
    assert_eq!(held(&world, PICKER, SWORD), 1);
}

/// "You cannot pick up or use items while trading."
#[test]
fn no_pickup_while_trading() {
    let (mut world, mut a, _b) = two_players();
    world.objects.add_components(
        &PICKER,
        (crate::model::components::commerce::Trade {
            partner: OTHER,
            items: Vec::new(),
            confirmed: false,
            locked: false,
        },),
    );
    let item = floor_item(&mut world, SWORD, 1);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING
    ));
    assert!(world.objects.has_component::<GroundItem>(&item));
}

/// A weapon or armour pickup is announced to everyone who sees the picker,
/// and the picker gets `Player.addItem`'s "You have obtained".
#[test]
fn a_weapon_pickup_is_announced_to_onlookers() {
    let (mut world, mut a, mut b) = two_players();
    let item = floor_item(&mut world, SWORD, 1);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);

    let mine = drain(&mut a);
    assert!(has_sm(&mine, sm_ids::YOU_HAVE_OBTAINED_S1));
    assert!(has_sm(&mine, sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2));
    assert!(has_sm(
        &drain(&mut b),
        sm_ids::ATTENTION_C1_HAS_PICKED_UP_S2
    ));
}

/// In a party the lifted item goes through `Party.distributeItem`: by turn,
/// the cursor moves on to the next member, and the rest of the party hears
/// who got it.
#[test]
fn a_party_pickup_goes_to_the_next_by_turn_member() {
    let (mut world, mut a, _b) = two_players();
    make_party(&mut world, &[PICKER, OTHER], LootRule::ByTurn);
    let item = floor_item(&mut world, SWORD, 1);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);

    assert_eq!(held(&world, PICKER, SWORD), 0);
    assert_eq!(held(&world, OTHER, SWORD), 1);
    assert!(has_sm(&drain(&mut a), sm_ids::C1_HAS_OBTAINED_S2));
}

/// Picked-up adena in a party is split around the picker, the odd adena
/// handed out from a random member onwards.
#[test]
fn party_adena_is_split_with_the_remainder() {
    let (mut world, _a, _b) = two_players();
    make_party(&mut world, &[PICKER, OTHER], LootRule::FindersKeepers);
    let item = floor_item(&mut world, 57, 101);
    world.force_roll(1);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);

    assert_eq!(held(&world, PICKER, 57), 50);
    assert_eq!(
        held(&world, OTHER, 57),
        51,
        "the remainder starts at index 1"
    );
}

/// A herb (`ex_immediate_effect`) is used on the spot, never pocketed.
#[test]
fn a_picked_herb_is_not_kept() {
    // Material: Leather Scraps — a real ex_immediate item that monsters drop.
    const LEATHER_SCRAPS: i32 = 92911;
    let (mut world, _a, _b) = two_players();
    let item = floor_item(&mut world, LEATHER_SCRAPS, 1);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);

    assert!(!world.objects.has_component::<GroundItem>(&item));
    assert_eq!(held(&world, PICKER, LEATHER_SCRAPS), 0);
}

/// Java `validateCapacity(Item)`: a full bag refuses a new line with 129 and
/// the item stays on the ground.
#[test]
fn a_full_inventory_refuses_the_pickup() {
    let (mut world, mut a, _b) = two_players();
    world.cfg.character.inventory_max_no_dwarf = 0;
    world.cfg.character.inventory_max_dwarf = 0;
    let item = floor_item(&mut world, SWORD, 1);
    ground_items::pickup_ground_item(&mut world, 1, PICKER, item);

    assert!(has_sm(&drain(&mut a), sm_ids::YOUR_INVENTORY_IS_FULL));
    assert!(world.objects.has_component::<GroundItem>(&item));
}

/// `Player.addItem(LOOT, herb)`: the herb's skills fire on the looter and
/// nothing lands in the bag.
#[test]
fn an_auto_looted_herb_is_not_kept() {
    const LEATHER_SCRAPS: i32 = 92911;
    let (mut world, _a, _b) = two_players();
    let got = crate::game_loop::character::inventory::add_item_by_id(
        &mut world,
        PICKER,
        LEATHER_SCRAPS,
        1,
        -1,
        false,
        true,
    );
    assert_eq!(got, None);
    assert_eq!(held(&world, PICKER, LEATHER_SCRAPS), 0);
}

/// A sweep in a party: under `RANDOM` the spoil stays with the sweeper, and
/// the others hear the sweeper line.
#[test]
fn party_sweep_loot_stays_with_the_sweeper_under_random() {
    let (mut world, _a, mut b) = two_players();
    let party = make_party(&mut world, &[PICKER, OTHER], LootRule::Random);
    crate::game_loop::party::distribute_item(&mut world, party, PICKER, SWORD, 1, true, PICKER);

    assert_eq!(held(&world, PICKER, SWORD), 1);
    assert!(has_sm(
        &drain(&mut b),
        sm_ids::C1_HAS_OBTAINED_S2_BY_USING_SWEEPER
    ));
}

/// Under `RANDOM_INCLUDING_SPOIL` the spoil goes to a random member with
/// room and in range.
#[test]
fn party_sweep_loot_is_shared_under_random_including_spoil() {
    let (mut world, _a, _b) = two_players();
    let party = make_party(&mut world, &[PICKER, OTHER], LootRule::RandomIncludingSpoil);
    world.force_roll(1);
    crate::game_loop::party::distribute_item(&mut world, party, PICKER, SWORD, 1, true, PICKER);

    assert_eq!(held(&world, OTHER, SWORD), 1);
}
