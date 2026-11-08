//! `admin/items.rs` — creating, deleting and enchanting items.

use super::*;

/// `//create_item 57 1000` puts 1000 adena in the GM's inventory.
#[test]
fn admin_create_item_adds_to_gm_inventory() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7201, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("create_item 57 1000"));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&7201)
            .unwrap()
            .count_of(57),
        1000,
        "1000 adena created"
    );
}

/// `//delete_item <objectId> [count]` trims a stack by the item's object id,
/// and a count of 0 destroys the whole stack (Java's `numval == 0`).
#[test]
fn admin_delete_item_trims_a_stack_by_object_id() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0200..0x4000_0300;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7211, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("create_item 57 1000"));
    fn inv(w: &World) -> &Inventory {
        w.objects.get_component::<Inventory>(&7211).unwrap()
    }
    let adena_oid = item_oid(&world, 7211, 57);

    // Partial: 400 off the 1000.
    on_packet(
        &mut world,
        1,
        build_admin(&format!("delete_item {adena_oid} 400")),
    );
    assert_eq!(inv(&world).count_of(57), 600, "400 adena destroyed");

    // Count 0 means the whole remaining stack.
    on_packet(
        &mut world,
        1,
        build_admin(&format!("delete_item {adena_oid} 0")),
    );
    assert_eq!(inv(&world).count_of(57), 0, "stack destroyed outright");
}

/// `//delete_item` on an id that is no object throws in Java (`findObject`
/// is `null`): nothing is answered and nothing changes.
#[test]
fn admin_delete_item_on_no_object_is_the_handlers_npe() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0300..0x4000_0400;
    let mut gm_rx = ingame_player_access(&mut world, 1, 7212, 100);
    on_packet(&mut world, 1, build_admin("create_item 57 50"));
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("delete_item 123456789 1"));
    let texts: Vec<String> = drain(&mut gm_rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert_eq!(
        texts,
        [
            "Exception during execution of  'admin_delete_item 123456789 1': java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.item.instance.Item.getOwnerId()\" because \"item\" is null"
        ]
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&7212)
            .unwrap()
            .count_of(57),
        50,
        "inventory untouched"
    );
}

/// `//create_item` with a bogus id answers "does not exist" and adds nothing.
#[test]
fn admin_create_item_rejects_unknown_id() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7204, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("create_item 99999999 5"));
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        1,
        "does-not-exist line"
    );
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

    on_packet(&mut world, 1, build_admin("setew 10"));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&8101)
            .unwrap()
            .paperdoll_enchant_level(model::inventory::PaperdollSlot::RHand),
        10,
        "weapon enchanted to +10"
    );
}

/// `//setew` with no weapon equipped says nothing, as Java's does.
#[test]
fn admin_setew_without_weapon_is_silent() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8102, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("setew 10"));
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        0,
        "an empty slot says nothing"
    );
}

/// `//create_coin Adena <n>` gives adena (item 57) to the GM; the names are
/// case-sensitive, and an unknown one with a count says nothing.
#[test]
fn admin_create_coin_gives_adena() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut gm_rx = ingame_player_access(&mut world, 1, 8911, 100);
    drain(&mut gm_rx);
    on_packet(&mut world, 1, build_admin("create_coin adena 100"));
    assert_eq!(count_system_messages(&drain(&mut gm_rx)), 0);
    on_packet(&mut world, 1, build_admin("create_coin Adena 100"));
    let inv = world.objects.get_component::<Inventory>(&8911).unwrap();
    assert_eq!(inv.count_of(57), 100, "adena added");
}

/// `AdminEnchant`'s value parsing: no value at all sets 0 and says so, a
/// word is not a number, past 127 is refused; the GM and
/// the owner both hear the change, by the item's name.
#[test]
fn admin_set_enchant_parses_like_java() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8103, 100);
    drain(&mut gm_rx);
    let weapon = item_row(50001, 1, 1, model::inventory::PaperdollSlot::RHand);
    world
        .objects
        .add_components(&8103, Inventory::from_rows(&[weapon]));
    let enchant = |world: &World| {
        world
            .objects
            .get_component::<Inventory>(&8103)
            .unwrap()
            .paperdoll_enchant_level(model::inventory::PaperdollSlot::RHand)
    };
    let texts = |pkts: &[Vec<u8>]| -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    };
    let name = world.data.item_data.get(1).unwrap().name.clone();

    on_packet(&mut world, 1, build_admin("setew 7"));
    assert_eq!(enchant(&world), 7);
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        [
            format!("Changed enchantment of P8103's {name} from 0 to 7."),
            format!("Admin has changed the enchantment of your {name} from 0 to 7."),
        ]
    );
    on_packet(&mut world, 1, build_admin("setew 128"));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["New enchant value can only be 0 - 127."]
    );
    on_packet(&mut world, 1, build_admin("setew x"));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Please specify a valid new enchant value."]
    );
    assert_eq!(enchant(&world), 7);
    on_packet(&mut world, 1, build_admin("setew"));
    assert_eq!(enchant(&world), 0);
    assert_eq!(texts(&drain(&mut gm_rx))[0], "Auto-Set Enchant value to 0.");
}

/// `//agathion` fills the five agathion slots: a blank icon and enchant for
/// an empty one.
#[test]
fn admin_agathion_page_fills_every_slot() {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8104, 100);
    drain(&mut gm_rx);
    on_packet(&mut world, 1, build_admin("agathion"));
    let html = last_admin_html(&drain(&mut gm_rx)).expect("enchantAgathion.htm");
    assert!(!html.contains("%ag"), "every slot filled: {html}");
    assert!(html.contains("L2UI_CT1.Windows.Windows_DF_TooltipBG"));
}

/// `AdminCreateItem` and `AdminDestroyItems`, against Java.
mod against_java {
    use super::*;

    fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
        pkts.iter().filter_map(|p| system_message_text(p)).collect()
    }

    fn setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
        let (mut world, ..) = admin_world();
        world.data.item_data = dist::items_owned();
        world.id_pool = 0x4100_0000..0x4100_1000;
        let mut gm_rx = ingame_player_access(&mut world, 1, oid, 100);
        drain(&mut gm_rx);
        (world, gm_rx)
    }

    fn gm(world: &mut World, cmd: &str) {
        crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
    }

    fn held(world: &World, oid: i32, item_id: i32) -> i64 {
        world
            .objects
            .get_component::<Inventory>(&oid)
            .map_or(0, |i| i.count_of(item_id))
    }

    /// `//create_item <id> <count> <enchant> …` reads three tokens; a stackable
    /// item takes no enchant and says so, and the GM line names the target.
    #[test]
    fn create_item_reads_three_tokens() {
        let (mut world, mut gm_rx) = setup(8601);
        gm(&mut world, "admin_create_item 57 5 3 junk");
        assert_eq!(held(&world, 8601, 57), 5);
        let name = world.data.item_data.get(57).unwrap().name.clone();
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![
                "This item is not enchantable, no enchant applied.".to_owned(),
                format!("You have spawned 5 {name}(57) in P8601 inventory."),
            ]
        );
        gm(&mut world, "admin_create_item 57 x");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["Specify a valid number."]);
    }

    /// The enchant form enchants an enchantable item.
    #[test]
    fn create_item_with_an_enchant() {
        let (mut world, mut gm_rx) = setup(8602);
        world.cfg.character.over_enchant_protection = false;
        let id = world
            .data
            .item_data
            .all()
            .find(|t| t.is_enchantable() && !t.is_stackable)
            .map(|t| t.item_id)
            .unwrap();
        gm(&mut world, &format!("admin_create_item {id} 1 4"));
        drain(&mut gm_rx);
        let inv = world.objects.get_component::<Inventory>(&8602).unwrap();
        assert_eq!(inv.first_of_item(id).map(|i| i.enchant_level), Some(4));
    }

    /// `//give_item_target` refuses a non-player target before reading the
    /// arguments, and tells the target about the gift.
    #[test]
    fn give_item_target() {
        let (mut world, mut gm_rx) = setup(8603);
        gm(&mut world, "admin_give_item_target 57 3");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["Invalid target."]);
        let mut p_rx = ingame_player_access(&mut world, 2, 8604, 0);
        drain(&mut p_rx);
        world.objects.add_components(&8603, TargetRef(Some(8604)));
        gm(&mut world, "admin_give_item_target 57 3");
        assert_eq!(held(&world, 8604, 57), 3);
        let name = world.data.item_data.get(57).unwrap().name.clone();
        assert_eq!(
            texts(&drain(&mut p_rx)),
            vec![format!("Admin spawned 3 {name} in your inventory.")]
        );
    }

    /// `//give_item_to_all` skips the GM, tells each player, and counts them.
    #[test]
    fn give_item_to_all() {
        let (mut world, mut gm_rx) = setup(8605);
        let mut p_rx = ingame_player_access(&mut world, 2, 8606, 0);
        drain(&mut p_rx);
        gm(&mut world, "admin_give_item_to_all 57 2");
        assert_eq!(held(&world, 8605, 57), 0);
        assert_eq!(held(&world, 8606, 57), 2);
        let name = world.data.item_data.get(57).unwrap().name.clone();
        assert_eq!(
            texts(&drain(&mut gm_rx)),
            vec![format!("1 players rewarded with {name}")]
        );
        gm(&mut world, "admin_give_item_to_all 99999999");
        assert_eq!(texts(&drain(&mut gm_rx)), vec!["This item doesn't exist."]);
    }

    /// `//delete_item` with nothing after it throws (`substring(18)`).
    #[test]
    fn delete_item_and_use_item_throws() {
        let (mut world, mut gm_rx) = setup(8607);
        let cases = [
            (
                "admin_delete_item",
                "java.lang.StringIndexOutOfBoundsException: begin 18, end 17, length 17",
            ),
            (
                "admin_use_item",
                "java.lang.StringIndexOutOfBoundsException: begin 15, end 14, length 14",
            ),
            (
                "admin_use_item x",
                "java.lang.NumberFormatException: For input string: \"x\"",
            ),
            (
                "admin_delete_item 1 y",
                "java.lang.NumberFormatException: For input string: \"y\"",
            ),
            (
                "admin_give_item_to_all z",
                "java.lang.NumberFormatException: For input string: \"z\"",
            ),
            (
                "admin_use_item 8607",
                "java.lang.ClassCastException: class org.l2jmobius.gameserver.entity.actor.Player cannot be cast to class org.l2jmobius.gameserver.entity.item.instance.Item (org.l2jmobius.gameserver.entity.actor.Player and org.l2jmobius.gameserver.entity.item.instance.Item are in unnamed module of loader 'app')",
            ),
        ];
        for (cmd, exception) in cases {
            gm(&mut world, cmd);
            assert_eq!(
                texts(&drain(&mut gm_rx)),
                [format!(
                    "Exception during execution of  '{cmd}': {exception}"
                )],
                "{cmd}"
            );
        }
    }

    /// `//destroy_items` keeps worn gear and answers no message;
    /// `//destroy_all_items` takes it too.
    #[test]
    fn destroy_items() {
        let (mut world, mut gm_rx) = setup(8608);
        let weapon = item_row(50100, 1, 1, model::inventory::PaperdollSlot::RHand);
        world
            .objects
            .add_components(&8608, Inventory::from_rows(&[weapon]));
        gm(&mut world, "admin_create_item 57 10");
        drain(&mut gm_rx);
        gm(&mut world, "admin_destroy_items");
        assert!(texts(&drain(&mut gm_rx)).is_empty());
        assert_eq!(held(&world, 8608, 57), 0);
        assert_eq!(held(&world, 8608, 1), 1, "the worn weapon stays");
        gm(&mut world, "admin_destroy_all_items");
        assert_eq!(held(&world, 8608, 1), 0);
    }
}

/// `AdminAugment`: the usage and lookup lines, an unknown option becoming no
/// option, the string-compared slot, and a bad slot clearing the third
/// option of an augmented item.
#[test]
fn augment_follows_java() {
    use model::inventory::PaperdollSlot;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.options = crate::data::option_data::OptionData::load_from(crate::data::DIST_GAME);
    let mut gm_rx = ingame_player_access(&mut world, 1, 8101, 100);
    let weapon = item_row(50000, 1, 1, PaperdollSlot::RHand);
    world
        .objects
        .add_components(&8101, Inventory::from_rows(&[weapon]));
    drain(&mut gm_rx);
    let gm = |world: &mut World, cmd: &str| {
        crate::game_loop::admin::use_admin_command(world, 1, cmd, false);
    };
    let texts = |rx: &mut UnboundedReceiver<bytes::Bytes>| -> Vec<String> {
        drain(rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect()
    };
    let opts = |world: &World| {
        world
            .objects
            .get_component::<Inventory>(&8101)
            .unwrap()
            .by_object_id(50000)
            .unwrap()
            .augment_options()
    };

    gm(&mut world, "admin_augment 1 1");
    assert_eq!(
        texts(&mut gm_rx),
        vec!["Usage: //augment <item id> <augment slot> <option id>"]
    );
    gm(&mut world, "admin_augment x 1 1");
    assert_eq!(texts(&mut gm_rx), vec!["No item with id x"]);
    gm(&mut world, "admin_augment 2 1 1");
    assert_eq!(texts(&mut gm_rx), vec!["No equipped item with id 2"]);
    gm(&mut world, "admin_augment 1 1 y");
    assert_eq!(texts(&mut gm_rx), vec!["No option with id y"]);

    gm(&mut world, "admin_augment 1 2 2");
    assert_eq!(opts(&world), [0, 2, 0]);
    assert!(!drain(&mut gm_rx).is_empty(), "the item list goes out");
    gm(&mut world, "admin_augment 1 3 3");
    assert_eq!(opts(&world), [0, 2, 3]);
    gm(&mut world, "admin_augment 1 1 1");
    assert_eq!(opts(&world), [1, 2, 3]);
    // An unknown option id is no option.
    gm(&mut world, "admin_augment 1 1 999999999");
    assert_eq!(opts(&world), [0, 2, 3]);
    // A slot that is not "1"/"2"/"3" falls to option 3 with nothing.
    gm(&mut world, "admin_augment 1 01 1");
    assert_eq!(opts(&world), [0, 2, 0]);
}

/// `AdminElement`: `//setlw fire 150` gives the worn weapon the attribute and
/// reports it; clearing it once the item has held one throws in Java's
/// report, which the caught usage line replaces; a bad element or value
/// answers the plain usage, a missing word the caught one.
#[test]
fn admin_setlw_sets_and_clears_a_weapon_attribute() {
    use crate::model::stats::Element;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8103, 100);
    drain(&mut gm_rx);
    let weapon = item_row(50001, 1, 1, model::inventory::PaperdollSlot::RHand);
    world
        .objects
        .add_components(&8103, Inventory::from_rows(&[weapon]));
    let fire = |world: &World| {
        world
            .objects
            .get_component::<Inventory>(&8103)
            .unwrap()
            .by_object_id(50001)
            .unwrap()
            .elementals
            .get(Element::Fire)
    };
    let mut said = |world: &mut World, cmd: &str| {
        on_packet(world, 1, build_admin(cmd));
        drain(&mut gm_rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>()
    };
    const CAUGHT: &str =
        "Usage: //setlh/setlc/setlg/setlb/setll/setlw/setls <element>[0-5] <value>[0-450]";
    const PLAIN: &str =
        "Usage: //setlh/setlc/setlg/setlb/setll/setlw/setls <element> <value>[0-450]";

    assert_eq!(
        said(&mut world, "setlw fire 150"),
        ["Changed elemental power of P8103's Short Sword from None to FIRE +150."]
    );
    assert_eq!(fire(&world), Some(150));
    assert_eq!(
        said(&mut world, "setlw FIRE 200"),
        ["Changed elemental power of P8103's Short Sword from FIRE +150 to FIRE +200."]
    );
    assert_eq!(said(&mut world, "setlw ice 10"), [PLAIN]);
    assert_eq!(said(&mut world, "setlw fire 451"), [PLAIN]);
    assert_eq!(said(&mut world, "setlw fire"), [CAUGHT]);
    assert_eq!(fire(&world), Some(200), "the rejected ones change nothing");
    assert_eq!(said(&mut world, "setlw fire 0"), [CAUGHT]);
    assert_eq!(fire(&world), None, "cleared before the report threw");
}
