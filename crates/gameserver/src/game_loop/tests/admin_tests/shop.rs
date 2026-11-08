//! `AdminShop` — `//buy`, `//gmshop`, `//multisell` and `//exc_multisell`.

use super::*;

use crate::data::buy_list_data::{BuyList, Product};
use crate::data::multisell_data::MultisellList;
use crate::network::trade::EX_BUY_SELL_LIST;

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn ex_types(pkts: &[Vec<u8>]) -> Vec<i32> {
    pkts.iter()
        .filter(|p| p[0] == 0xFE && i16::from_le_bytes([p[1], p[2]]) == EX_BUY_SELL_LIST)
        .map(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()))
        .collect()
}

fn shop_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.buy_lists.insert_for_test(BuyList {
        list_id: 77,
        npcs: vec![30001],
        products: vec![Product::unlimited(57, 1, 0)],
    });
    world.data.multisells.insert_for_test(MultisellList {
        list_id: 88,
        is_chance_multisell: false,
        apply_taxes: false,
        maintain_enchantment: false,
        ingredient_multiplier: 1.0,
        product_multiplier: 1.0,
        entries: Vec::new(),
        npcs_allowed: Some([30001].into()),
    });
    let mut rx = ingame_player_access(&mut world, 1, 7990, 100);
    drain(&mut rx);
    (world, rx)
}

/// **`//buy` parses `substring(10)`** and opens the three tabs; a missing
/// list is only `ActionFailed`.
#[test]
fn buy_follows_java() {
    let (mut world, mut rx) = shop_world();
    on_packet(&mut world, 1, build_admin("buy"));
    assert_eq!(texts(&drain(&mut rx)), vec!["Please specify buylist."]);
    on_packet(&mut world, 1, build_admin("buy x"));
    let pkts = drain(&mut rx);
    assert!(ex_types(&pkts).is_empty());
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL)
    );
    on_packet(&mut world, 1, build_admin("buy 77"));
    let pkts = drain(&mut rx);
    assert_eq!(ex_types(&pkts), vec![0, 1, 3], "buy, sell and tax tabs");
    let tax = pkts
        .iter()
        .find(|p| p[0] == 0xFE && i16::from_le_bytes([p[1], p[2]]) == EX_BUY_SELL_LIST && p[3] == 3)
        .unwrap();
    // Three castles: Giran, Goddard, Aden, none loaded here so 0 %.
    assert_eq!(&tax[7..11], &3i32.to_le_bytes());
    assert_eq!(&tax[11..15], &3i32.to_le_bytes());
    assert_eq!(&tax[19..23], &7i32.to_le_bytes());
    assert_eq!(&tax[27..31], &5i32.to_le_bytes());
    assert_eq!(tax.len(), 35);
}

/// **`//gmshop` is `equals`**: an argument shows nothing.
#[test]
fn gmshop_needs_the_bare_command() {
    let (mut world, mut rx) = shop_world();
    on_packet(&mut world, 1, build_admin("gmshop x"));
    assert!(drain(&mut rx).is_empty());
    on_packet(&mut world, 1, build_admin("gmshop"));
    assert!(last_admin_html(&drain(&mut rx)).is_some());
}

/// **`//multisell` opens a restricted list for a GM** with Java's notice.
#[test]
fn multisell_opens_for_a_gm() {
    let (mut world, mut rx) = shop_world();
    on_packet(&mut world, 1, build_admin("multisell"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Please specify multisell list ID."]
    );
    on_packet(&mut world, 1, build_admin("multisell x"));
    assert_eq!(
        texts(&drain(&mut rx)),
        vec!["Please specify multisell list ID."]
    );
    on_packet(&mut world, 1, build_admin("exc_multisell 88"));
    let pkts = drain(&mut rx);
    assert_eq!(
        texts(&pkts),
        vec![
            "Multisell 88 is restricted. Under current conditions cannot be used. Only GMs are allowed to use it."
        ]
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::MULTI_SELL_LIST)
    );
}
