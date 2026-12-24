//! Round 17 parity audit: map, info and premium packets (core-network batch
//! 13, second half; `docs/salvation/parity-audit-2026-12-24-round17-map-info-premium-packets.md`).

use super::*;

use crate::data::item_data::kinds::ItemKind;
use crate::data::item_data::template::ItemTemplate;
use crate::game_loop::client::dispatch::on_packet;
use crate::model::components::social::{PremiumItem, PremiumItems};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes as sop, sm_ids};

const PLAYER: i32 = 9701;

fn inzone_template_id(rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    let pkt = drain(rx)
        .into_iter()
        .find(|p| is_ex(p, sop::EX_INZONE_WAITING_INFO))
        .expect("ExInzoneWaiting");
    i32::from_le_bytes(pkt[4..8].try_into().unwrap())
}

/// `ExInzoneWaiting` names `getPlayerInstance(player, false)`: the instance
/// that *allows* the player, wherever they stand. One bound to a live
/// instance sees its template from the overworld; one merely standing in an
/// instance that does not list them sees -1.
#[test]
fn the_inzone_window_names_the_instance_the_player_is_bound_to() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    drain(&mut rx);
    let request = ex_packet(exop::REQUEST_IN_ZONE_WAITING_TIME, &[1]);

    let bound = world.instances.create(127);
    world.instances.add_allowed(bound, PLAYER);
    on_packet(&mut world, 1, request.clone());
    assert_eq!(inzone_template_id(&mut rx), 127, "bound, standing outside");

    world.instances.destroy(bound);
    let visited = world.instances.create(128);
    world.objects.add_components(
        &PLAYER,
        crate::model::components::space::InstanceId(visited),
    );
    on_packet(&mut world, 1, request);
    assert_eq!(inzone_template_id(&mut rx), -1, "inside, not allowed");
}

/// `RequestWithDrawPremiumItem` gives through `addItem(…, true)`: "You have
/// obtained", and an item that leaves the bag past its slot limit drops at
/// the player's feet.
#[test]
fn a_dimensional_item_past_the_slot_limit_drops_at_the_feet() {
    const TUNIC: i32 = 7_770_901;
    let (mut world, ..) = quest_test_world();
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: TUNIC,
        name: "Tunic".into(),
        kind: ItemKind::Armor,
        body_part: crate::data::item_data::SLOT_CHEST,
        type1: crate::data::item_data::TYPE1_SHIELD_ARMOR,
        type2: 1,
        ..ItemTemplate::for_test()
    });
    let mut rx = ingame_player(&mut world, 1, PLAYER, 1000, 1000, -3000);
    let used = world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .non_quest_size(&world.data.item_data) as i32;
    // Under 90 % before the withdrawal, one slot short after it.
    let limit = used + 2;
    assert!(f64::from(used) <= f64::from(limit) * 0.9);
    world.cfg.character.inventory_max_no_dwarf = limit;
    world.cfg.character.inventory_max_dwarf = limit;
    world
        .objects
        .get_component_mut::<PremiumItems>(&PLAYER)
        .unwrap()
        .0
        .insert(
            1,
            PremiumItem {
                item_id: TUNIC,
                count: 3,
                sender: "Shop".into(),
            },
        );
    drain(&mut rx);

    let mut body = Vec::new();
    body.extend_from_slice(&1i32.to_le_bytes());
    body.extend_from_slice(&PLAYER.to_le_bytes());
    body.extend_from_slice(&3i64.to_le_bytes());
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_WITHDRAW_PREMIUM_ITEM, &body),
    );

    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert_eq!(inv.count_of(TUNIC), 2, "two kept");
    let mut grounded = 0;
    world
        .objects
        .for_each_mut::<(&crate::model::components::commerce::GroundItem,)>(|(g,)| {
            grounded += i32::from(g.item_id == TUNIC);
        });
    assert_eq!(grounded, 1, "the third is on the ground");
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S2_S1));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_DROPPED_S1));
    assert!(has_sm(
        &out,
        sm_ids::THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND
    ));
}

/// `PremiumExpireTask`: premium that runs out while the character is online
/// takes the badge off (`setPremiumStatus(false)` → `ExBrPremiumState`).
#[test]
fn premium_running_out_online_sends_the_state() {
    let (mut world, _tx, _db, _l) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    world.cfg.premium.enabled = true;
    drain(&mut rx);

    crate::game_loop::admin::premium::add_premium_time(&mut world, "bob", 200);
    let states = |out: Vec<Vec<u8>>| -> Vec<u8> {
        out.into_iter()
            .filter(|p| is_ex(p, sop::EX_BR_PREMIUM_STATE))
            .map(|p| p[7])
            .collect()
    };
    assert_eq!(states(drain(&mut rx)), vec![1], "granted");

    advance_ticks(&mut world, 5);
    assert_eq!(states(drain(&mut rx)), vec![0], "ran out");
}
