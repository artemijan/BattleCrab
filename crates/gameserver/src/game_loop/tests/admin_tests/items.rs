//! `admin/items.rs` — creating, deleting and enchanting items.

use super::*;

/// `//create_item 57 1000` and `//create_coin adena 100` fill the GM's bag; an
/// unknown id answers "does not exist" and adds nothing.
#[test]
fn admin_create_item_and_coin_fill_the_gms_bag() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7201, 100);

    gm_cmd_confirmed(&mut world, "create_item 57 1000");
    assert_eq!(world.bag(7201).count_of(57), 1000, "1000 adena created");
    gm(&mut world, 1, "create_coin adena 100");
    assert_eq!(world.bag(7201).count_of(57), 1100, "100 more as a coin");

    drain(&mut gm_rx);
    gm_cmd_confirmed(&mut world, "create_item 99999999 5");
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        1,
        "does-not-exist line"
    );
    assert_eq!(world.bag(7201).items().len(), 1, "only the adena");
}

/// `//delete_item <objectId> [count]` trims a stack by the item's object id,
/// and a count of 0 destroys the whole stack (Java's `numval == 0`). An object
/// id nobody online owns is reported and changes nothing (Java's "Item doesn't
/// have owner." / "Player is not online.").
#[test]
fn admin_delete_item_goes_by_the_object_id() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0200..0x4000_0300;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7211, 100);
    gm_cmd_confirmed(&mut world, "create_item 57 1000");
    let adena_oid = item_oid(&world, 7211, 57);
    drain(&mut gm_rx);

    gm(&mut world, 1, "delete_item 123456789 1");
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        1,
        "one message, no destruction"
    );
    assert_eq!(world.bag(7211).count_of(57), 1000, "inventory untouched");

    gm(&mut world, 1, &format!("delete_item {adena_oid} 400"));
    assert_eq!(world.bag(7211).count_of(57), 600, "400 adena destroyed");

    gm(&mut world, 1, &format!("delete_item {adena_oid} 0"));
    assert_eq!(world.bag(7211).count_of(57), 0, "stack destroyed outright");
}

/// `//delete_quest_item <itemId> [count] [charName]`: no count clears the lot,
/// a count trims, and a trailing name overrides the target.
#[test]
fn admin_delete_quest_item_by_template_id() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0400..0x4000_0500;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7213, 100);
    let _p_rx = ingame_player_access(&mut world, 2, 7214, 0);
    let pname = world.player(7214).name.clone();
    world.objects.add_components(&7213, TargetRef(Some(7214)));
    inventory::add_inventory_item(&mut world, 7214, 57, 10);
    drain(&mut gm_rx);

    let held = |w: &World, oid: i32| w.bag(oid).count_of(57);
    assert_eq!(held(&world, 7214), 10, "target stocked");

    // A count trims the target's stack.
    gm(&mut world, 1, "delete_quest_item 57 4");
    assert_eq!(held(&world, 7214), 6, "4 destroyed off the target");

    // No count clears whatever is left.
    gm(&mut world, 1, "delete_quest_item 57");
    assert_eq!(held(&world, 7214), 0, "no count = all of it");

    // A trailing name wins over the target: stock the GM, aim at the player.
    inventory::add_inventory_item(&mut world, 7213, 57, 8);
    assert_eq!(held(&world, 7213), 8, "GM stocked");
    gm(&mut world, 1, &format!("delete_quest_item 57 3 {pname}"));
    assert_eq!(held(&world, 7213), 8, "named player, not the GM");
    gm(&mut world, 1, "delete_quest_item 57 3");
    assert_eq!(held(&world, 7213), 8, "still the target, not the GM");

    // An unheld id reports and destroys nothing.
    drain(&mut gm_rx);
    gm(&mut world, 1, "delete_quest_item 2716");
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 1, "one message");
    assert_eq!(held(&world, 7213), 8, "nothing destroyed");
}

/// `//setew <n>` sets the enchant level of the equipped weapon.
#[test]
fn admin_setew_enchants_equipped_weapon() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8101, 100);
    drain(&mut gm_rx);
    // Equip a weapon (item 1, the starter gloves aside — any weapon id) in RHand.
    let weapon = item_row(50000, 1, 1, model::inventory::PaperdollSlot::RHand);
    world
        .objects
        .add_components(&8101, Inventory::from_rows(&[weapon]));

    gm(&mut world, 1, "setew 10");
    assert_eq!(
        world
            .bag(8101)
            .paperdoll_enchant_level(model::inventory::PaperdollSlot::RHand),
        10,
        "weapon enchanted to +10"
    );
}

/// `//setew` with no weapon equipped is silent (Java's `setEnchant` does
/// nothing for an empty slot), and the enchant menu reopens.
#[test]
fn admin_setew_without_weapon_is_silent_and_reopens_the_menu() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8102, 100);
    drain(&mut gm_rx);

    gm(&mut world, 1, "setew 10");
    let out = drain(&mut gm_rx);
    assert_eq!(count_system_messages(&out), 0, "no line for an empty slot");
    // The test world has no html root: the page answers with its own path.
    let html = last_admin_html(&out).expect("the menu reopens");
    assert!(html.contains("data/html/admin/enchant.htm"), "{html}");
}
