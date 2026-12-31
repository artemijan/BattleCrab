//! Sell buffs (`Custom/SellBuffs.ini`) — the player buff shop: listing, the
//! price/count gates, the transaction, and who pays what.

use super::*;
use crate::game_loop::character::inventory::count_of;

use data::model::components::skills::SkillBook;

const SELLER: i32 = 3001;
const BUYER: i32 = 3002;
const ADENA: i32 = 57;
/// A cheap buff the seller knows and the whitelist allows.
const BUFF: i32 = 1204;

/// A world with the feature on, both players in range, and one sellable buff.
fn sell_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4A00_0000..0x4A00_0100;
    world.cfg.sell_buffs.enabled = true;
    world.cfg.sell_buffs.min_price = 100;
    world.cfg.sell_buffs.max_price = 10_000;
    world.cfg.sell_buffs.max_buffs = 2;
    world.cfg.sell_buffs.payment_id = ADENA;
    world.cfg.sell_buffs.mp_multiplier = 1;
    world.data.sell_buff_data.insert_for_test(BUFF);

    let mut adena = data::item_data::template::ItemTemplate::default();
    adena.item_id = ADENA;
    adena.name = "Adena".into();
    adena.is_stackable = true;
    world.data.item_data.insert_for_test(adena);

    let skill = Skill {
        id: BUFF,
        name: "Wind Walk".into(),
        mp_consume: 50,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill);

    let seller_rx = ingame_player(&mut world, 1, SELLER, 0, 0, 0);
    let buyer_rx = ingame_player(&mut world, 2, BUYER, 50, 0, 0);
    world.comp_mut::<SkillBook>(SELLER).0.insert(BUFF, 1);
    // The seller needs a peace zone to open in and MP to spend.
    for oid in [SELLER, BUYER] {
        world
            .comp_mut::<model::components::space::ZoneFlags>(oid)
            .mask |= data::zone_data::ZoneKind::Peace.bit();
    }
    let v = world.vitals_mut(SELLER);
    v.max_mp = 500;
    v.cur_mp = 500.0;
    (world, seller_rx, buyer_rx)
}

/// A button of the shop, pressed by the seller (client 1) or the buyer.
fn shop_bypass(world: &mut World, client_id: u32, cmd: &str) {
    let (c, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
    let oid = if client_id == 1 { SELLER } else { BUYER };
    crate::game_loop::commerce::sell_buffs::handle_bypass(world, client_id, oid, c, rest);
}

/// Whether a line sent since the last drain contains `line`.
fn told(rx: &mut UnboundedReceiver<bytes::Bytes>, line: &str) -> bool {
    let out = drain(rx);
    let mut lines = out.iter().filter_map(|p| sysmsg_text(p));
    lines.any(|t| t.contains(line))
}

fn listed(world: &World) -> Vec<(i32, i64)> {
    world.player(SELLER).sell_buff_list.clone()
}

/// The price bounds and the list cap, each with its own refusal.
#[test]
fn listing_a_buff_respects_the_price_and_count_limits() {
    let (mut world, mut rx, _b) = sell_world();
    drain(&mut rx);

    // Under the minimum.
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 50"));
    assert!(listed(&world).is_empty(), "too cheap");
    assert!(told(&mut rx, "Too small price"));

    // Over the maximum.
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 99999"));
    assert!(listed(&world).is_empty(), "too dear");
    assert!(told(&mut rx, "Too big price"));

    // Just right.
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 500"));
    assert_eq!(listed(&world), vec![(BUFF, 500)]);

    // A skill the seller doesn't know is refused outright.
    shop_bypass(&mut world, 1, "sellbuffaddskill 9999 500");
    assert_eq!(listed(&world).len(), 1, "unknown skill ignored");

    // Re-pricing works within the same bounds (J: Java checked none, so a seller could
    // ask a negative price and take the buyer's whole stack).
    shop_bypass(&mut world, 1, &format!("sellbuffchangeprice {BUFF} 700"));
    assert_eq!(listed(&world), vec![(BUFF, 700)], "re-priced");
    drain(&mut rx);
    for (price, refusal) in [(-1, "Too small price"), (99_999, "Too big price")] {
        shop_bypass(
            &mut world,
            1,
            &format!("sellbuffchangeprice {BUFF} {price}"),
        );
        assert_eq!(listed(&world), vec![(BUFF, 700)], "not to {price}");
        assert!(told(&mut rx, refusal), "{refusal}");
    }

    // Removing empties the list again.
    shop_bypass(&mut world, 1, &format!("sellbuffremove {BUFF}"));
    commons::assert_empty!(listed(&world));

    // `MaxBuffs` (2 here) caps the list; the next one is told so.
    for id in [BUFF + 1, BUFF + 2] {
        let skill = Skill {
            id,
            level: 1,
            ..Default::default()
        };
        learn_skill(&mut world, SELLER, &skill);
    }
    for id in [BUFF, BUFF + 1] {
        shop_bypass(&mut world, 1, &format!("sellbuffaddskill {id} 500"));
    }
    drain(&mut rx);
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {} 500", BUFF + 2));
    assert_eq!(
        listed(&world),
        vec![(BUFF, 500), (BUFF + 1, 500)],
        "full at two"
    );
    assert!(told(&mut rx, "Max buffs is: 2"));
}

/// The shop opens only with a non-empty list, and opening seats the seller and
/// sets the package-sell store type other clients render.
#[test]
fn starting_the_shop_seats_the_seller() {
    let (mut world, mut rx, _b) = sell_world();

    // Empty list → refusal, no shop.
    shop_bypass(&mut world, 1, "sellbuffstart My Shop");
    assert!(!crate::game_loop::commerce::sell_buffs::is_selling(
        &world, SELLER
    ));
    assert!(told(&mut rx, "list of buffs is empty"));

    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 500"));
    shop_bypass(&mut world, 1, "sellbuffstart My Shop");
    assert!(crate::game_loop::commerce::sell_buffs::is_selling(
        &world, SELLER
    ));
    let p = world.player(SELLER);
    assert!(p.sitting, "a seller sits");
    assert_eq!(p.store_type, 8, "PACKAGE_SELL");

    // …and stopping puts it all back.
    shop_bypass(&mut world, 1, "sellbuffstop");
    let p = world.player(SELLER);
    assert!(!p.selling_buffs && p.store_type == 0);
    assert_eq!(listed(&world).len(), 1, "the list survives a stop");
}

/// The transaction: the **buyer** pays the price, the **seller** pays the MP,
/// and the buff lands on the buyer.
#[test]
fn buying_a_buff_moves_money_mana_and_the_skill() {
    let (mut world, _s, mut buyer_rx) = sell_world();
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 500"));
    shop_bypass(&mut world, 1, "sellbuffstart Shop");
    give_item(&mut world, BUYER, 0x4A00_0050, ADENA, 2000);
    let mp_of = |w: &World| w.vitals(SELLER).cur_mp;

    drain(&mut buyer_rx);
    shop_bypass(
        &mut world,
        2,
        &format!("sellbuffbuyskill {SELLER} {BUFF} 0"),
    );
    assert_eq!(count_of(&world, BUYER, ADENA), 1500, "the buyer paid");
    assert_eq!(count_of(&world, SELLER, ADENA), 500, "the seller was paid");
    assert!(
        world.unsaved_moves.take(SELLER).contains(&BUYER),
        "saved together"
    );
    assert_eq!(mp_of(&world), 450.0, "the seller paid the MP");

    // A seller out of mana refuses with a message rather than casting.
    world.vitals_mut(SELLER).cur_mp = 10.0;
    drain(&mut buyer_rx);
    shop_bypass(
        &mut world,
        2,
        &format!("sellbuffbuyskill {SELLER} {BUFF} 0"),
    );
    assert_eq!(adena_of(&world, BUYER), 1500, "no charge when refused");
    assert!(told(&mut buyer_rx, "no enough mana"));
}

/// Out of interaction range, the shop is not reachable at all — neither the
/// menu nor the purchase.
#[test]
fn a_distant_buyer_cannot_reach_the_shop() {
    let (mut world, _s, mut buyer_rx) = sell_world();
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 500"));
    shop_bypass(&mut world, 1, "sellbuffstart Shop");
    give_item(&mut world, BUYER, 0x4A00_0051, ADENA, 2000);
    let menu = format!("sellbuffbuymenu {SELLER}");
    drain(&mut buyer_rx);
    shop_bypass(&mut world, 2, &menu);
    assert!(
        has_opcode(&drain(&mut buyer_rx), server_packets::opcodes::SHOW_BOARD),
        "beside the seller the menu opens"
    );
    world.position_mut(BUYER).x = 5000;

    shop_bypass(&mut world, 2, &menu);
    assert!(
        !has_opcode(&drain(&mut buyer_rx), server_packets::opcodes::SHOW_BOARD),
        "no menu across the map"
    );
    shop_bypass(
        &mut world,
        2,
        &format!("sellbuffbuyskill {SELLER} {BUFF} 0"),
    );
    assert_eq!(
        adena_of(&world, BUYER),
        2000,
        "nothing changed hands across the map"
    );
}

/// A buff seller may not also open an ordinary private store — Java's
/// `canOpenPrivateStore` reads `!_isSellingBuffs`.
#[test]
fn a_buff_seller_cannot_open_a_normal_store() {
    let (mut world, ..) = sell_world();
    assert!(crate::game_loop::commerce::private_store::can_open_private_store(&world, 1, SELLER));
    shop_bypass(&mut world, 1, &format!("sellbuffaddskill {BUFF} 500"));
    shop_bypass(&mut world, 1, "sellbuffstart Shop");
    assert!(
        !crate::game_loop::commerce::private_store::can_open_private_store(&world, 1, SELLER),
        "the buff shop blocks the ordinary one"
    );
}

/// The page index comes from the client: the next page after the last possible
/// one overflowed.
#[test]
fn the_buff_menu_takes_any_page_index() {
    let (mut world, mut rx, _buyer) = sell_world();
    for id in BUFF + 1..=BUFF + 12 {
        world.data.sell_buff_data.insert_for_test(id);
        let skill = Skill {
            id,
            level: 1,
            ..Default::default()
        };
        learn_skill(&mut world, SELLER, &skill);
    }
    drain(&mut rx);
    shop_bypass(&mut world, 1, &format!("sellbuffadd {}", usize::MAX));
    assert!(!drain(&mut rx).is_empty(), "the menu still comes");
}
