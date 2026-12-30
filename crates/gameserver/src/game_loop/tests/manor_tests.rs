//! Castle manor (G26) — the chamberlain's manor menu entry and the
//! `manor_menu_select` display bypass. Seven Signs is removed from this dist;
//! the manor is config-disabled (`AllowManor=False`) but fully wired so an
//! operator can enable it.

use super::*;
use crate::game_loop::character::inventory;

use data::item_data::ADENA_ID;
use data::manor_data::Seed;
use data::model::Player;
use data::model::components::player::LastFolkNpc;
use data::model::manor::{CropProcure, ManorMode, SeedProduction};
use network::server_packets::sm_ids;

/// Register + place a Manor Manager (a Merchant with a `manor_id` param) and
/// make it the player's last folk NPC (so the trader gate passes).
fn add_manor_manager(world: &mut World, oid: i32, npc_id: i32, manor_id: i32) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Merchant".into();
    t.level = 75;
    t.base_hp_max = 100.0;
    t.base_mp_max = 50.0;
    t.ai_params.insert("manor_id".into(), manor_id.to_string());
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, oid, npc_id, "Merchant", 75, 0, 0, 0);
    world.objects.add_components(&100, LastFolkNpc(oid));
}

/// Put Gludio (castle 1) on the world so the manor sale has a vault to pay.
fn add_gludio(world: &mut World) {
    world.castles = vec![castle_row(1, "Gludio")];
}

/// Register + place a sowable monster (a `canBeSown` Monster) at the origin.
/// Uses `NPC_OID` so `is_npc_oid` (which range-checks the object id) accepts it.
fn add_sowable_mob(world: &mut World, npc_id: i32, level: i32) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Monster".into();
    t.level = level;
    t.base_hp_max = 100.0;
    t.base_mp_max = 30.0;
    t.can_be_sown = true;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, NPC_OID, npc_id, "Monster", level, 0, 0, 0);
}

/// **Sow a seed on a monster, then harvest the crop from its corpse.** A
/// successful `Sow` marks the mob seeded and stashes the crop; a successful
/// `Harvesting` on the dead mob hands it over (and clears it).
#[test]
fn sow_then_harvest_yields_the_crop() {
    use crate::game_loop::skills::effects::gathering::{apply_harvesting, apply_sow};
    use data::model::components::stats::Vitals;
    use data::model::npc::Npc;

    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10)); // seed 5016 → crop 5073, lvl 10
    add_stackable_item(&mut world, 5073, 50);
    add_stackable_item(&mut world, 5016, 10);
    inventory::add_inventory_item(&mut world, 100, 5016, 2);
    add_sowable_mob(&mut world, 45001, 10);

    // The Seed item handler flags the mob (seed + seeder) before the Sow skill.
    {
        let npc = world.objects.get_component_mut::<Npc>(&NPC_OID).unwrap();
        npc.seed_id = 5016;
        npc.seeder_object_id = 100;
    }
    // Sow: a forced roll of 0 is under any positive chance → success.
    world.force_roll(0);
    drain(&mut rx);
    apply_sow(&mut world, 100, NPC_OID);
    {
        // Java's success leg: the item-get sound, then the result message —
        // sent solo here because this sower has no party.
        let pkts = drain(&mut rx);
        assert!(
            ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
                .contains(&server_packets::sm_ids::THE_SEED_WAS_SUCCESSFULLY_SOWN),
            "the sower is told the seed took"
        );
        assert!(
            pkts.iter()
                .any(|p| p[0] == server_packets::opcodes::PLAY_SOUND),
            "ITEMSOUND_QUEST_ITEMGET accompanies a successful sow"
        );
    }
    assert_eq!(inv_count(&world, 5016), 1, "the Sow effect spent one seed");
    {
        let npc = world.objects.get_component::<Npc>(&NPC_OID).unwrap();
        assert!(npc.seeded, "the mob is now seeded");
        assert_eq!(
            npc.harvest_item,
            Some((5073, 1)),
            "one crop stashed (RateDropManor = 1)"
        );
    }

    // The mob dies; the seeder harvests its corpse.
    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .dead = true;
    world.force_roll(0);
    apply_harvesting(&mut world, 100, NPC_OID);
    assert_eq!(
        inv_count(&world, 5073),
        1,
        "the harvester received the crop"
    );
    assert!(
        world
            .objects
            .get_component::<Npc>(&NPC_OID)
            .unwrap()
            .harvest_item
            .is_none(),
        "the crop can't be harvested twice"
    );
}

/// **Only the seeder may harvest.** A different player's `Harvesting` cast on a
/// sown corpse yields nothing and leaves the crop stashed.
#[test]
fn harvest_refused_when_not_the_seeder() {
    use crate::game_loop::skills::effects::gathering::apply_harvesting;
    use data::model::components::stats::Vitals;
    use data::model::npc::Npc;

    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    add_stackable_item(&mut world, 5073, 50);
    add_sowable_mob(&mut world, 45001, 10);
    // Already sown+seeded by player 100, and dead.
    {
        let npc = world.objects.get_component_mut::<Npc>(&NPC_OID).unwrap();
        npc.seed_id = 5016;
        npc.seeder_object_id = 100;
        npc.seeded = true;
        npc.harvest_item = Some((5073, 1));
    }
    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .dead = true;

    // A different, real player (999, not the seeder) tries to harvest.
    let mut rx2 = ingame_player(&mut world, 2, 999, 0, 0, 0);
    world.force_roll(0);
    drain(&mut rx2);
    apply_harvesting(&mut world, 999, NPC_OID);
    assert_eq!(inv_count(&world, 5073), 0, "a non-seeder harvests nothing");
    assert!(
        ids_after_opcode(&drain(&mut rx2), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_HARVEST),
        "Java tells the interloper why nothing happened"
    );
    assert!(
        world
            .objects
            .get_component::<Npc>(&NPC_OID)
            .unwrap()
            .harvest_item
            .is_some(),
        "the crop is left for the seeder"
    );
}

/// The test world's `item_data` is `empty()`; register a stackable Etc item
/// (cloned from the always-present Adena template) so crops/rewards stack and
/// carry a reference price.
fn add_stackable_item(world: &mut World, item_id: i32, price: i64) {
    let mut t = world
        .data
        .item_data
        .get(ADENA_ID)
        .cloned()
        .expect("adena template present");
    t.item_id = item_id;
    t.name = format!("TestItem{item_id}");
    t.price = price;
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
}

/// A player buys seeds at a Manor Manager: adena leaves, the seeds arrive, and
/// the manor's current-period stock drops by the amount bought.
#[test]
fn buy_seed_trades_adena_for_seeds_and_decrements_stock() {
    let (mut world, _rx, mut db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    // The sale needs a castle with an owner for the vault to exist.
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    // Gludio Manor Manager (35103), manor_id 1. Seed 5016 is a real item.
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 5016,
            amount: 500,
            price: 10,
            start_amount: 500,
        }],
    );
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 1_000);
    drain_db(&mut db);

    // Buy 5 of seed 5016 (price 10 → 50 adena).
    let mut w = PacketWriter::new();
    w.write_i32(1); // manor id
    w.write_i32(1); // count
    w.write_i32(5016);
    w.write_i64(5);
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &w.into_bytes());

    assert_eq!(inv_count(&world, 5016), 5, "the buyer received 5 seeds");
    assert_eq!(inv_count(&world, ADENA_ID), 950, "50 adena was taken");
    assert_eq!(
        world.manor.seed_product(1, 5016, false).unwrap().amount,
        495,
        "the manor's stock dropped by 5"
    );
    assert_eq!(
        crate::game_loop::siege::treasury::treasury(&world, 1),
        50,
        "and the sale went into the castle's vault (addToTreasuryNoTax)"
    );
    super::castle_treasury_tests::assert_payer_saved_first(&mut db, 950);
}

/// **Seed money paid at a castle nobody owns leaves the economy.** Java's
/// `addToTreasuryNoTax` returns early on `_ownerId <= 0`, so the buyer is still
/// charged and the stock still drops — the adena just goes nowhere.
#[test]
fn buy_seed_at_an_unowned_castle_banks_nothing() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    add_gludio(&mut world); // …but no owning clan
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 5016,
            amount: 500,
            price: 10,
            start_amount: 500,
        }],
    );
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 1_000);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(1);
    w.write_i32(5016);
    w.write_i64(5);
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &w.into_bytes());

    assert_eq!(inv_count(&world, ADENA_ID), 950, "the buyer still paid");
    assert_eq!(crate::game_loop::siege::treasury::treasury(&world, 1), 0);
}

/// The purchase is refused (no adena taken, no stock change) when the buyer
/// can't afford it.
#[test]
fn buy_seed_refused_without_adena() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 5016,
            amount: 500,
            price: 10,
            start_amount: 500,
        }],
    );
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 10); // far short of 50

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(1);
    w.write_i32(5016);
    w.write_i64(5);
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &w.into_bytes());

    assert_eq!(inv_count(&world, 5016), 0, "no seeds delivered");
    assert_eq!(inv_count(&world, ADENA_ID), 10, "no adena taken");
    assert_eq!(
        world.manor.seed_product(1, 5016, false).unwrap().amount,
        500,
        "stock unchanged"
    );
}

/// Buying more than the manor stocks is refused outright (Java's
/// `sp.getAmount() < count` guard).
#[test]
fn buy_seed_refused_when_overdrawing_stock() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 5016,
            amount: 3,
            price: 10,
            start_amount: 500,
        }],
    );
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 1_000);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(1);
    w.write_i32(5016);
    w.write_i64(10); // only 3 in stock
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &w.into_bytes());

    assert_eq!(inv_count(&world, 5016), 0, "no seeds delivered on overdraw");
    assert_eq!(inv_count(&world, ADENA_ID), 1_000, "no adena taken");
    assert_eq!(
        world.manor.seed_product(1, 5016, false).unwrap().amount,
        3,
        "stock unchanged"
    );
}

/// A player sells crops at the crop's own Manor Manager: the reward item
/// arrives, the crops leave the inventory, the procurement stock drops, and
/// **no** cross-manor fee is charged.
#[test]
fn sell_crop_same_manor_pays_reward_without_fee() {
    // Manager's castle = manor 1, the crop's procure set at manor 1 too.
    let (mut world, _rx, _db, crop_oid) = crop_sale_world(1, 10_000);

    // Sell 10 crops registered at manor 1.
    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 1, 10)]),
    );

    assert_eq!(inv_count(&world, 5073), 10, "10 crops were sold");
    assert!(inv_count(&world, 1864) > 0, "the reward item was paid out");
    assert_eq!(
        inv_count(&world, ADENA_ID),
        10_000,
        "no fee at the crop's own manor"
    );
    assert_eq!(
        world.manor.crop_procure_for(1, 5073, false).unwrap().amount,
        90,
        "procurement stock dropped by 10"
    );
}

/// Selling a crop at a *different* castle's Manor Manager charges the Java 5 %
/// adena fee.
#[test]
fn sell_crop_cross_manor_charges_five_percent_fee() {
    // The crop's procurement is registered at manor 2, not the manager's 1.
    let (mut world, _rx, _db, crop_oid) = crop_sale_world(2, 1_000_000);

    // Sell 10 crops registered at manor 2 → price 10,000,000 → fee 500,000.
    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 2, 10)]),
    );

    assert_eq!(inv_count(&world, 5073), 10, "10 crops were sold");
    assert!(inv_count(&world, 1864) > 0, "the reward item was paid out");
    assert_eq!(
        inv_count(&world, ADENA_ID),
        500_000,
        "the 5% cross-manor fee (500,000) was taken"
    );
    assert_eq!(
        world.manor.crop_procure_for(2, 5073, false).unwrap().amount,
        90,
        "manor 2's procurement dropped by 10"
    );
}

/// One crop stack named on two lines (19, then all 20) is refused whole: it
/// used to be paid for 39 crops.
#[test]
fn sell_crop_refuses_one_stack_named_twice() {
    let (mut world, _rx, _db, crop_oid) = crop_sale_world(1, 0);
    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 1, 19), (crop_oid, 5073, 1, 20)]),
    );

    assert_eq!(inv_count(&world, 1864), 0, "nothing was paid");
    assert_eq!(inv_count(&world, 5073), 20, "the crops stay");
    assert_eq!(
        world.manor.crop_procure_for(1, 5073, false).unwrap().amount,
        100,
        "procurement stock unchanged"
    );
}

/// A sell for crops the player doesn't hold is rejected outright (no stock
/// change), matching Java's item-validation `ActionFailed` + return.
#[test]
fn sell_crop_rejected_when_item_missing() {
    let (mut world, _rx, _db, _crop_oid) = crop_sale_world(1, 0);
    // Object id 999999 is bogus: the player holds no such crop.
    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(999_999, 5073, 1, 10)]),
    );

    assert_eq!(inv_count(&world, 1864), 0, "no reward paid on a bogus sell");
    assert_eq!(
        world.manor.crop_procure_for(1, 5073, false).unwrap().amount,
        100,
        "procurement stock unchanged"
    );
}

/// Gludio's Chamberlain of Light (35100) at the origin, plus an in-game player
/// standing on it. Returns the world and the player's packet receiver.
fn chamberlain_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = chamberlain_world_db();
    (world, rx)
}

/// [`chamberlain_world`] keeping the database command queue, for the tests
/// that check what gets written.
fn chamberlain_world_db() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, db, _link) = quest_test_world();
    add_test_npc(&mut world, 701, 35100, "Merchant", 75, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    (world, rx, db)
}

/// **The chamberlain's manor button gates on castle ownership specifically.**
/// A clan *leader* (who holds every privilege) who owns a *different* castle is
/// still refused at Gludio's chamberlain — it's the ownership check, not the
/// privilege check, doing the gating. The Gludio owner gets the console.
#[test]
fn manor_button_gates_on_ownership() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;

    // Leader of a clan that owns Dion (castle 2), not Gludio (castle 1) → the
    // privilege check passes (leader) but ownership does not → refusal page.
    own_castle(&mut world, 2);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script CastleChamberlain manor"),
    );
    let html = served_html(&mut rx).expect("a page is served to a non-owner");
    assert!(
        html.contains("not authorized"),
        "the wrong castle's owner sees chamberlain-21 (not authorized), got: {html}"
    );

    // Now that same clan owns Gludio (castle 1 — the chamberlain 35100's
    // castle) → the console.
    world.clans.get_mut(&500).unwrap().castle_id = 1;
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script CastleChamberlain manor"),
    );
    let html = served_html(&mut rx).expect("a page is served to the owner");
    assert!(
        html.contains("manor_menu_select"),
        "the owner sees manor.html (its buttons send manor_menu_select), got: {html}"
    );
}

/// **The manor button also gates on the `CS_MANOR_ADMIN` privilege.** A clan
/// member who owns the castle but lacks the manor-admin privilege is refused.
#[test]
fn manor_button_gates_on_privilege() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    own_castle(&mut world, 1);
    // Demote player 100 from leader to a privilege-less member: ownership holds
    // but `CS_MANOR_ADMIN` does not.
    world.clans.get_mut(&500).unwrap().leader_id = 999;
    let p = world.objects.get_component_mut::<Player>(&100).unwrap();
    p.clan_privs = 0;

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script CastleChamberlain manor"),
    );
    let html = served_html(&mut rx).expect("a page is served");
    assert!(
        html.contains("not authorized"),
        "an owner without CS_MANOR_ADMIN is refused, got: {html}"
    );
}

/// **When the manor is disabled the button only chats "deactivated".** No
/// console page is served (Java's `player.sendMessage` branch).
#[test]
fn manor_button_deactivated_when_disabled() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = false; // the dist default
    own_castle(&mut world, 1);
    drain(&mut rx);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("npc_701_Script CastleChamberlain manor"),
    );
    let out = drain(&mut rx);
    assert!(
        !out.iter().any(|p| decode_any_html(p).is_some()),
        "a disabled manor serves no console page"
    );
    assert_eq!(
        out.iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec!["Manor system is deactivated."]
    );
}

/// **The manor "Seeds/Crops status" button sends the reference table.** Request
/// 5 (`manor_menu_select?ask=5`) → `ExShowManorDefaultInfo` with one line per
/// distinct crop id (Java `CastleManorManager.getCrops`).
#[test]
fn manor_menu_select_request5_sends_default_info() {
    let (mut world, mut rx) = chamberlain_world();
    own_castle(&mut world, 1); // Java's `isOwner` gate on the chamberlain's manor bypass
    world.cfg.general.allow_manor = true;
    // Two distinct crops (5073, 5074) plus a duplicate of 5073 in another
    // castle — the reference table dedupes by crop id.
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.data.manor.insert_for_test(seed(1, 5017, 5074, 11));
    world.data.manor.insert_for_test(seed(2, 5018, 5073, 10)); // dup crop 5073
    // The manor menu resolves its NPC through the last folk NPC (the
    // chamberlain the player just clicked).
    world.objects.add_components(&100, LastFolkNpc(701));

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=5&state=-1&time=0"),
    );
    let pkt = default_info_packet(&mut rx).expect("ExShowManorDefaultInfo was sent");
    // [0xFE][0x25 0x00][hideButtons][count i32 LE]…
    let count = i32::from_le_bytes(pkt[4..8].try_into().unwrap());
    assert_eq!(count, 2, "two distinct crops in the reference table");
}

/// **A disabled manor sends no reference table.** The `manor_menu_select`
/// bypass no-ops when `AllowManor=False`.
#[test]
fn manor_menu_select_gated_when_disabled() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = false;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.objects.add_components(&100, LastFolkNpc(701));

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=5&state=-1&time=0"),
    );
    assert!(
        default_info_packet(&mut rx).is_none(),
        "no manor packet when the manor is disabled"
    );
}

/// **Requests 3/4 send the castle's live seed-production / crop-procure state.**
/// The "Seed Purchase" view (request 3) → `ExShowSeedInfo`; "Crop Sales"
/// (request 4) → `ExShowCropInfo`, each carrying the runtime `ManorState` list.
#[test]
fn manor_menu_select_requests_3_and_4_send_live_state() {
    let (mut world, mut rx) = chamberlain_world();
    own_castle(&mut world, 1); // Java's `isOwner` gate on the chamberlain's manor bypass
    world.cfg.general.allow_manor = true;
    // Catalogue (for level/reward resolution) + live state for Gludio.
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 5016,
            amount: 700,
            price: 3,
            start_amount: 1000,
        }],
    );
    world.manor.set_crop_procure(
        1,
        false,
        vec![CropProcure {
            crop_id: 5073,
            amount: 40,
            price: 9,
            start_amount: 50,
            reward_type: 1,
        }],
    );
    world.objects.add_components(&100, LastFolkNpc(701));

    // Request 3 → ExShowSeedInfo (0x23), one seed line.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=3&state=-1&time=0"),
    );
    let pkt = ex_packet(&mut rx, 0x23).expect("ExShowSeedInfo sent");
    // [0xFE][0x23 0x00][hide][manorId i32][unknown i32][count i32]…
    assert_eq!(i32::from_le_bytes(pkt[12..16].try_into().unwrap()), 1);
    assert_eq!(
        i32::from_le_bytes(pkt[16..20].try_into().unwrap()),
        5016,
        "the seed id"
    );

    // Request 4 → ExShowCropInfo (0x24), one crop line.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=4&state=-1&time=0"),
    );
    let pkt = ex_packet(&mut rx, 0x24).expect("ExShowCropInfo sent");
    assert_eq!(i32::from_le_bytes(pkt[12..16].try_into().unwrap()), 1);
    assert_eq!(
        i32::from_le_bytes(pkt[16..20].try_into().unwrap()),
        5073,
        "the crop id"
    );
}

/// **The manor state loads at boot, grouped by castle/period and filtered to
/// known ids** (Java `CastleManorManager.loadDb`'s "don't load unknown"). An
/// unknown seed row and unknown crop row are dropped.
#[test]
fn manor_state_loads_at_boot() {
    let (mut world, _db, _l) = quest_test_world();
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));

    handle_db_event(
        &mut world,
        DbEvent::ManorLoaded {
            production: vec![
                // Known seed, current period.
                db::ManorProductionRow {
                    castle_id: 1,
                    seed_id: 5016,
                    amount: 500,
                    start_amount: 500,
                    price: 3,
                    next_period: false,
                },
                // Unknown seed → dropped.
                db::ManorProductionRow {
                    castle_id: 1,
                    seed_id: 999_999,
                    amount: 1,
                    start_amount: 1,
                    price: 1,
                    next_period: false,
                },
            ],
            procure: vec![
                // Known crop, next period.
                db::ManorProcureRow {
                    castle_id: 1,
                    crop_id: 5073,
                    amount: 20,
                    start_amount: 20,
                    price: 9,
                    reward_type: 1,
                    next_period: true,
                },
                // Unknown crop → dropped.
                db::ManorProcureRow {
                    castle_id: 1,
                    crop_id: 999_998,
                    amount: 1,
                    start_amount: 1,
                    price: 1,
                    reward_type: 0,
                    next_period: true,
                },
            ],
        },
    );

    // The known seed is in the current period; the unknown one was dropped.
    let prod = world.manor.seed_production(1, false);
    assert_eq!(prod.len(), 1, "one known seed loaded, unknown dropped");
    assert_eq!(prod[0].seed_id, 5016);
    assert_eq!(prod[0].amount, 500);
    // The crop was a next-period row → current period is empty.
    assert!(world.manor.crop_procure(1, false).is_empty());
    let proc = world.manor.crop_procure(1, true);
    assert_eq!(proc.len(), 1, "one known crop loaded, unknown dropped");
    assert_eq!(proc[0].crop_id, 5073);
    assert_eq!(proc[0].reward_type, 1);
}

/// **The daily mode cycle advances and rolls an owned castle's production.**
/// APPROVED → MAINTENANCE promotes the next-period setup to current; the cycle
/// then continues MAINTENANCE → MODIFIABLE → APPROVED.
#[test]
fn mode_cycle_rolls_owned_castle_production() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    own_castle(&mut world, 1); // clan 500 owns Gludio
    // Owner set up next-period seed production; current is empty.
    world.manor.set_next_seed_production(
        1,
        vec![SeedProduction {
            seed_id: 90001,
            amount: 500,
            price: 3,
            start_amount: 500,
        }],
    );
    // Mode starts Approved (the settled daytime period).
    world.manor.set_mode(ManorMode::Approved);
    assert!(
        world.manor.seed_production(1, false).is_empty(),
        "current empty before roll"
    );

    // APPROVED → MAINTENANCE: the next-period setup rolls into current.
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(world.manor.mode(), ManorMode::Maintenance);
    let cur = world.manor.seed_production(1, false);
    assert_eq!(cur.len(), 1, "the owner's setup is now the current period");
    assert_eq!(cur[0].seed_id, 90001);

    // The cycle continues.
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(world.manor.mode(), ManorMode::Modifiable);
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(world.manor.mode(), ManorMode::Approved);
}

/// **An unowned castle's manor does not roll.** Java skips castles with no owner
/// in `changeMode`, so a next-period setup on an ownerless castle stays put.
#[test]
fn mode_cycle_skips_unowned_castle() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    // No clan owns castle 1.
    world.manor.set_next_seed_production(
        1,
        vec![SeedProduction {
            seed_id: 90001,
            amount: 500,
            price: 3,
            start_amount: 500,
        }],
    );
    world.manor.set_mode(ManorMode::Approved);

    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert!(
        world.manor.seed_production(1, false).is_empty(),
        "an unowned castle's manor is not rolled"
    );
    assert_eq!(
        world.manor.seed_production(1, true).len(),
        1,
        "and its next-period setup stays put"
    );
    assert_eq!(
        world.manor.mode(),
        ManorMode::Maintenance,
        "while the period itself moves on"
    );
}

fn seed(castle_id: i32, seed_id: i32, crop_id: i32, level: i32) -> Seed {
    seed_full(castle_id, seed_id, crop_id, level, 0, 0)
}

fn seed_full(
    castle_id: i32,
    seed_id: i32,
    crop_id: i32,
    level: i32,
    limit_seeds: i32,
    limit_crops: i32,
) -> Seed {
    Seed {
        castle_id,
        seed_id,
        crop_id,
        mature_id: 0,
        level,
        reward1: 1864,
        reward2: 1878,
        alternative: false,
        limit_seeds,
        limit_crops,
    }
}

/// **The owner setup views (requests 7/8) are gated to the modifiable period.**
/// During the settled (`Approved`) period nothing is shown; once the manor is
/// `Modifiable` the seed/crop setup windows are sent.
#[test]
fn manor_setup_views_gated_by_period() {
    let (mut world, mut rx) = chamberlain_world();
    own_castle(&mut world, 1); // Java's `isOwner` gate on the chamberlain's manor bypass
    world.cfg.general.allow_manor = true;
    // Seed id 90001 is not a real item ⇒ reference price defaults to 1.
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    world.objects.add_components(&100, LastFolkNpc(701));

    // Approved (the default) → no setup window for request 7 or 8.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=7&state=-1&time=0"),
    );
    assert!(
        ex_packet(&mut rx, 0x26).is_none(),
        "no seed setting during approved period"
    );

    // Modifiable → the seed setup (0x26) and crop setup (0x2B) are sent.
    world.manor.set_mode(ManorMode::Modifiable);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=7&state=-1&time=0"),
    );
    let pkt = ex_packet(&mut rx, 0x26).expect("ExShowSeedSetting sent when modifiable");
    // [0xFE][0x26 0x00][manorId i32][size i32]…
    assert_eq!(
        i32::from_le_bytes(pkt[7..11].try_into().unwrap()),
        1,
        "one seed line"
    );

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=8&state=-1&time=0"),
    );
    assert!(
        ex_packet(&mut rx, 0x2B).is_some(),
        "ExShowCropSetting sent when modifiable"
    );
}

/// **RequestSetSeed writes the owner's next-period seed setup, filtering bad
/// lines.** A valid seed within its limit/price band is stored; an unknown
/// seed and an over-limit sale are dropped.
#[test]
fn request_set_seed_writes_next_period() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.manor.set_mode(ManorMode::Modifiable);
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    own_castle(&mut world, 1);
    world.objects.add_components(&100, LastFolkNpc(701));

    // Three lines: a valid seed, an over-limit valid seed, and an unknown seed.
    let mut w = PacketWriter::new();
    w.write_i32(1); // manor id
    w.write_i32(3); // count
    w.write_i32(90001);
    w.write_i64(500); // sales within the 8100 limit
    w.write_i64(3); // price within [0, 10]
    w.write_i32(90001);
    w.write_i64(999_999); // over the limit → dropped
    w.write_i64(3);
    w.write_i32(88888); // unknown seed → dropped
    w.write_i64(10);
    w.write_i64(3);
    crate::game_loop::manor::handle_request_set_seed(&mut world, 1, &w.into_bytes());

    let next = world.manor.seed_production(1, true);
    assert_eq!(next.len(), 1, "only the valid in-limit seed is stored");
    assert_eq!(next[0].seed_id, 90001);
    assert_eq!(next[0].start_amount, 500);
    assert_eq!(next[0].amount, 500);
    assert_eq!(next[0].price, 3);
}

/// **RequestSetSeed is refused outside the modifiable period.** In the settled
/// period the write is dropped (Java's `!isModifiablePeriod` → ActionFailed).
#[test]
fn request_set_seed_refused_when_not_modifiable() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    // Mode stays Approved (the default).
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    own_castle(&mut world, 1);
    world.objects.add_components(&100, LastFolkNpc(701));

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(1);
    w.write_i32(90001);
    w.write_i64(500);
    w.write_i64(3);
    crate::game_loop::manor::handle_request_set_seed(&mut world, 1, &w.into_bytes());

    assert!(
        world.manor.seed_production(1, true).is_empty(),
        "no write outside the modifiable period"
    );
}

/// Find the `ExShowManorDefaultInfo` packet (EX 0xFE, sub-op 0x25) among the
/// drained output.
fn default_info_packet(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<Vec<u8>> {
    ex_packet(rx, 0x25)
}

/// Find an EX packet (0xFE) with the given single-byte sub-op among the drained
/// output.
fn ex_packet(rx: &mut UnboundedReceiver<bytes::Bytes>, subop: u8) -> Option<Vec<u8>> {
    drain(rx)
        .into_iter()
        .find(|p| p.len() >= 8 && is_ex(p, subop as i16))
}

/// **A seed may only be sown inside its own castle's territory.** Java's Seed
/// item handler refuses when the target's `TaxZone` doesn't name the seed's
/// castle (`THIS_SEED_MAY_NOT_BE_SOWN_HERE`); the mob is left unflagged, so the
/// Sow skill never runs. Inside the right territory the same use flags it.
#[test]
fn sowing_is_gated_on_the_seeds_own_territory() {
    use data::model::npc::Npc;

    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10)); // a Gludio seed
    add_sowable_mob(&mut world, 45001, 10);
    let seed_oid = give_seed_item_targeting_the_mob(&mut world);

    // The mob stands in *Dion's* tax territory — wrong castle, refused.
    insert_tax_zone_for(&mut world, 2);
    items::handle_use_item(&mut world, 1, &use_item_body(seed_oid));
    assert_eq!(
        world
            .objects
            .get_component::<Npc>(&NPC_OID)
            .map(|n| n.seed_id),
        Some(0),
        "the mob was never flagged with the seed"
    );

    // Re-home the zone to Gludio: the same use now flags the mob.
    world.data.zone_data = data::zone_data::ZoneData::empty().into();
    insert_tax_zone_for(&mut world, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(seed_oid));
    assert_eq!(
        world
            .objects
            .get_component::<Npc>(&NPC_OID)
            .map(|n| n.seed_id),
        Some(5016),
        "sown inside its own castle's territory"
    );
}

/// Seed 5016 as an item carrying Java's `Seed` handler, one of it in player
/// 100's bag, and the player targeting [`NPC_OID`]. Returns the seed's object id.
fn give_seed_item_targeting_the_mob(world: &mut World) -> i32 {
    add_stackable_item(world, 5016, 10);
    let mut t = world.data.item_data.get(5016).cloned().unwrap();
    t.handler = data::item_data::kinds::ItemHandler::Seed;
    world.data.item_data.insert_for_test(t);
    world.objects.add_components(&100, TargetRef(Some(NPC_OID)));
    inventory::add_inventory_item(world, 100, 5016, 1).expect("the seed was added")[0]
}

/// A `TaxZone` around the origin paying `castle_id`.
fn insert_tax_zone_for(world: &mut World, castle_id: i32) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 0,
        name: format!("test_tax_{castle_id}"),
        kind: data::zone_data::ZoneKind::Tax,
        territory: test_territory(),
        castle_id,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
}

// --- The rollover settlement (Java `CastleManorManager.changeMode`) ----------

const MATURE_ID: i32 = 91101;

/// A seed line whose crop matures into [`MATURE_ID`].
fn seed_with_mature(castle_id: i32, seed_id: i32, crop_id: i32) -> Seed {
    Seed {
        mature_id: MATURE_ID,
        ..seed_full(castle_id, seed_id, crop_id, 10, 8100, 8100)
    }
}

/// A world holding Gludio (owned by player 100's clan), the mature-crop item
/// template, and a closing period whose crops were partly sold.
fn settlement_world(sold: i64, left: i64, price: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    world
        .data
        .manor
        .insert_for_test(seed_with_mature(1, 90001, 91001));
    add_stackable_item(&mut world, MATURE_ID, 1);
    world.manor.set_crop_procure(
        1,
        false,
        vec![CropProcure {
            crop_id: 91001,
            amount: left,
            price,
            start_amount: sold + left,
            reward_type: 1,
        }],
    );
    world.manor.set_mode(ManorMode::Approved);
    (world, rx)
}

fn clan_wh_count(world: &World, clan_id: i32, item_id: i32) -> i64 {
    world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.warehouse.0.count_of(item_id))
}

/// **The closing period pays the owner and refunds the vault.** Crops players
/// sold are paid into the clan warehouse as *mature* crops at 90 %, and the
/// adena still reserved for crops nobody sold goes back to the treasury.
#[test]
fn rollover_pays_crops_to_the_warehouse_and_refunds_the_treasury() {
    // 60 of 100 crops sold at 7 adena, 40 still reserved.
    let (mut world, _rx) = settlement_world(60, 40, 7);

    crate::game_loop::manor::advance_manor_mode(&mut world);

    assert_eq!(
        clan_wh_count(&world, 500, MATURE_ID),
        54,
        "60 sold × 0.9 matured crops reached the clan warehouse"
    );
    assert_eq!(
        crate::game_loop::siege::treasury::treasury(&world, 1),
        40 * 7,
        "the unspent reservation went back to the vault"
    );
}

/// **A payout that rounds to nothing is Java's 90 % consolation item.** One crop
/// sold gives `(1 × 0.9) = 0`, which becomes 1 when `Rnd.get(99) < 90` — and
/// stays 0 on the other roll.
#[test]
fn a_rounded_down_payout_is_one_item_ninety_percent_of_the_time() {
    let (mut world, _rx) = settlement_world(1, 0, 7);
    world.force_roll(0); // < 90 → consolation item
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(clan_wh_count(&world, 500, MATURE_ID), 1, "consolation item");

    let (mut world, _rx) = settlement_world(1, 0, 7);
    world.force_roll(95); // ≥ 90 → nothing at all
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(clan_wh_count(&world, 500, MATURE_ID), 0, "no payout");
}

/// **A line that was never set up is skipped whole** (Java's
/// `startAmount > 0` guard) — no payout, no refund.
#[test]
fn an_unset_crop_line_settles_nothing() {
    let (mut world, _rx) = settlement_world(0, 0, 7);
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(clan_wh_count(&world, 500, MATURE_ID), 0);
    assert_eq!(crate::game_loop::siege::treasury::treasury(&world, 1), 0);
}

/// **The next period is wiped when the treasury can't cover the one just
/// promoted.** With a full vault the setup survives the rollover.
#[test]
fn the_next_period_is_gated_on_the_treasury() {
    // A next-period crop setup worth 100 × 7 = 700 adena.
    let setup = |world: &mut World| {
        world.manor.set_crop_procure(
            1,
            true,
            vec![CropProcure {
                crop_id: 91001,
                amount: 100,
                price: 7,
                start_amount: 100,
                reward_type: 1,
            }],
        );
    };

    // Empty vault (the closing period refunds nothing): next is cleared.
    let (mut world, _rx) = settlement_world(0, 0, 7);
    setup(&mut world);
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert!(
        world.manor.crop_procure(1, true).is_empty(),
        "a castle that can't afford the promoted period loses its next setup"
    );

    // Same setup, but the vault covers the promoted period's 700 adena.
    let (mut world, _rx) = settlement_world(0, 0, 7);
    setup(&mut world);
    crate::game_loop::siege::treasury::add_to_treasury_no_tax(&mut world, 1, 700);
    crate::game_loop::manor::advance_manor_mode(&mut world);
    assert_eq!(
        world.manor.crop_procure(1, true).len(),
        1,
        "an affordable period keeps its next setup"
    );
}

/// **The rollover is written through.** Java `storeMe()`s after the APPROVED
/// transition; the port sends one `StoreManor` per rolled castle carrying both
/// periods.
#[test]
fn the_rollover_persists_the_manor() {
    let (mut world, _db, _link) = quest_test_world();
    world.cfg.general.allow_manor = true;
    add_test_npc(&mut world, 701, 35100, "Merchant", 75, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    world
        .data
        .manor
        .insert_for_test(seed_with_mature(1, 90001, 91001));
    world.manor.set_next_seed_production(
        1,
        vec![SeedProduction {
            seed_id: 90001,
            amount: 500,
            price: 3,
            start_amount: 500,
        }],
    );
    crate::game_loop::siege::treasury::add_to_treasury_no_tax(&mut world, 1, 10_000_000);
    world.manor.set_mode(ManorMode::Approved);
    let mut db = _db;
    drain_db(&mut db);

    crate::game_loop::manor::advance_manor_mode(&mut world);

    let stored = drain_db(&mut db).into_iter().find_map(|c| match c {
        db::DbCommand::StoreManor {
            castle_id: 1,
            production,
            ..
        } => Some(production),
        _ => None,
    });
    let production = stored.expect("the rolled castle was stored");
    assert_eq!(production.len(), 2, "both periods are written");
    assert!(
        production.iter().any(|r| !r.next_period) && production.iter().any(|r| r.next_period),
        "one current row and one next row"
    );
}

/// **Maintenance tells the owner's online leader the manor was updated**
/// (SM 884).
#[test]
fn maintenance_notifies_the_online_clan_leader() {
    let (mut world, mut rx) = settlement_world(0, 0, 7);
    world.manor.set_mode(ManorMode::Maintenance);
    drain(&mut rx);

    crate::game_loop::manor::advance_manor_mode(&mut world);

    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THE_MANOR_INFORMATION_HAS_BEEN_UPDATED),
        "the leader is told the manor information has been updated"
    );
}

/// **Approving the new period charges its cost to the treasury.**
#[test]
fn approving_charges_the_manor_cost() {
    let (mut world, _rx) = settlement_world(0, 0, 7);
    world.manor.set_crop_procure(
        1,
        true,
        vec![CropProcure {
            crop_id: 91001,
            amount: 100,
            price: 7,
            start_amount: 100,
            reward_type: 1,
        }],
    );
    crate::game_loop::siege::treasury::add_to_treasury_no_tax(&mut world, 1, 1_000);
    world.manor.set_mode(ManorMode::Modifiable);

    crate::game_loop::manor::advance_manor_mode(&mut world);

    assert_eq!(world.manor.mode(), ManorMode::Approved);
    assert_eq!(
        crate::game_loop::siege::treasury::treasury(&world, 1),
        300,
        "1000 − the period's 700 adena cost"
    );
    assert_eq!(
        world.manor.crop_procure(1, true).len(),
        1,
        "the setup stands"
    );
}

/// **A castle whose clan warehouse has no room for the crops loses the period
/// and is warned, though its vault could pay.** A crop whose mature stack is
/// already in the warehouse needs no slot.
#[test]
fn a_castle_with_a_full_clan_warehouse_loses_its_setup() {
    // The warehouse has one slot, taken by an item; the vault holds 1,000 for
    // a 700-adena period.
    let approve = |stored_item: i32| {
        let (mut world, mut rx) = settlement_world(0, 0, 7);
        world.manor.set_crop_procure(
            1,
            true,
            vec![CropProcure {
                crop_id: 91001,
                amount: 100,
                price: 7,
                start_amount: 100,
                reward_type: 1,
            }],
        );
        crate::game_loop::siege::treasury::add_to_treasury_no_tax(&mut world, 1, 1_000);
        world.cfg.character.warehouse_slots_clan = 1;
        let catalog = &world.data.item_data;
        world
            .clans
            .get_mut(&500)
            .unwrap()
            .warehouse
            .0
            .add_item(catalog, 990_001, stored_item, 1);
        world.manor.set_mode(ManorMode::Modifiable);
        drain(&mut rx);

        crate::game_loop::manor::advance_manor_mode(&mut world);

        (
            world.manor.crop_procure(1, true).len(),
            crate::game_loop::siege::treasury::treasury(&world, 1),
            sm_ids_of(&drain(&mut rx)).contains(
                &sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_IN_THE_CLAN_WAREHOUSE_FOR_THE_MANOR_TO_OPERATE,
            ),
        )
    };

    assert_eq!(
        approve(ADENA_ID),
        (0, 1_000, true),
        "no slot left: setup cleared, nothing charged, leader warned"
    );
    assert_eq!(
        approve(MATURE_ID),
        (1, 300, false),
        "the crop joins its stack: setup kept and charged"
    );
}

/// **`//manor` shows the period state and each castle's bill.** Java's
/// `AdminManor` is a read-only page; the parts worth pinning are that the two
/// costs come from the *current* and *next* period lists (they differ), the
/// castles are listed in id order, and the mode name is the bare enum constant.
#[test]
fn the_manor_admin_page_reports_the_period_and_the_costs() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    // The page is a real dist html, so the datapack root has to be set.
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.general.allow_manor = true;
    // Two castles, deliberately inserted out of id order.
    world.castles = vec![castle_row(5, "Aden"), castle_row(1, "Gludio")];
    // Seed id 90001 is not a real item ⇒ its reference price defaults to 1, so
    // the cost is just the start amount — 30 now, 70 next period. The two must
    // not be read off the same list.
    world.data.manor.insert_for_test(seed(1, 90001, 91001, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 90001,
            amount: 30,
            start_amount: 30,
            price: 1,
        }],
    );
    world.manor.set_seed_production(
        1,
        true,
        vec![SeedProduction {
            seed_id: 90001,
            amount: 70,
            start_amount: 70,
            price: 1,
        }],
    );
    world.manor.set_mode(ManorMode::Approved);
    drain(&mut gm_rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body("manor")].concat(),
    );

    let page = raw_html(&mut gm_rx).expect("the manor page");
    assert!(
        page.contains("APPROVED"),
        "the bare enum name, as Java sends"
    );
    assert!(page.contains("30 Adena"), "the current period's cost");
    assert!(
        page.contains("70 Adena"),
        "and the next period's, separately"
    );
    assert!(page.contains("Gludio") && page.contains("Aden"));
    assert!(
        page.find("Gludio").unwrap() < page.find("Aden").unwrap(),
        "castles are listed in id order, not in map order"
    );
    // The next-change stamp is `dd/MM HH:mm:ss` — no year (Java's format).
    assert!(
        page.contains(&commons::util::format_day_month_time(
            crate::game_loop::manor::next_mode_change_at(&world, commons::util::now_millis())
        )),
        "the page carries the scheduled next mode change"
    );
}

/// **An overweight buyer is refused before the adena check.** Java validates
/// weight, then slots, then adena, and the order is visible: a player who is
/// both overloaded and broke is told about the weight.
#[test]
fn buy_seed_refused_when_it_would_exceed_the_weight_limit() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            seed_id: 5016,
            amount: 500,
            price: 1,
            start_amount: 500,
        }],
    );
    // Give the seed a real weight and the buyer plenty of adena, so weight is
    // the only thing that can refuse the purchase.
    {
        let mut t = world.data.item_data.get(ADENA_ID).unwrap().clone();
        t.item_id = 5016;
        t.name = "Seed".into();
        t.weight = 10_000;
        t.is_stackable = true;
        world.data.item_data.insert_for_test(t);
    }
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 1_000_000);
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(1);
    w.write_i32(5016);
    w.write_i64(500);
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &w.into_bytes());

    assert_eq!(inv_count(&world, 5016), 0, "no seeds delivered");
    assert_eq!(
        world.manor.seed_product(1, 5016, false).unwrap().amount,
        500,
        "stock unchanged"
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT),
        "the buyer is told it is the weight, not the money"
    );
}

/// **The manor autosave writes every castle and re-arms itself**, which is how
/// the owner's setup reaches the database at all with `AltManorSaveAllActions`
/// off (this dist).
#[test]
fn the_manor_autosave_writes_every_castle_and_re_arms() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, _rx, mut db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    world.cfg.general.alt_manor_save_all_actions = false;
    world.cfg.general.alt_manor_save_period_rate = 2;
    world.castles = vec![castle_row(1, "Gludio"), castle_row(2, "Dion")];
    world.manor.set_next_seed_production(
        2,
        vec![SeedProduction {
            seed_id: 90001,
            amount: 500,
            price: 3,
            start_amount: 500,
        }],
    );
    world
        .scheduler
        .schedule(world.tick + 1, ScheduledTask::ManorAutosave);
    drain_db(&mut db);

    advance_ticks(&mut world, 1);

    let stored: Vec<(i32, Vec<(i32, bool)>)> = drain_db(&mut db)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreManor {
                castle_id,
                production,
                ..
            } => Some((
                castle_id,
                production
                    .iter()
                    .map(|row| (row.seed_id, row.next_period))
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(stored, vec![(1, vec![]), (2, vec![(90001, true)])]);
    let timers: Vec<u64> = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter(|(_, t)| matches!(t, ScheduledTask::ManorAutosave))
        .map(|(due, _)| due)
        .collect();
    assert_eq!(timers, vec![world.tick + 2 * 36_000], "again in two hours");
}

/// **The manor autosave is armed at boot** only with `AltManorSaveAllActions`
/// off. With it on, Java never schedules the timer.
#[test]
fn manor_autosave_is_armed_only_when_per_action_saving_is_off() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.cfg.general.alt_manor_save_all_actions = false;
    world.cfg.general.alt_manor_save_period_rate = 2;
    crate::game_loop::manor::schedule_manor_at_boot(&mut world);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .into_iter()
            .any(|t| matches!(t, ScheduledTask::ManorAutosave)),
        "autosave armed when per-action saving is off"
    );

    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.cfg.general.alt_manor_save_all_actions = true;
    crate::game_loop::manor::schedule_manor_at_boot(&mut world);
    assert!(
        !world
            .scheduler
            .pending_tasks_for_test()
            .into_iter()
            .any(|t| matches!(t, ScheduledTask::ManorAutosave)),
        "per-action saving replaces the timer, as in Java's load()"
    );
}

/// The packet whose first byte is `opcode` (a non-EX packet).
fn plain_packet(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> Option<Vec<u8>> {
    drain(rx).into_iter().find(|p| p.first() == Some(&opcode))
}

fn manager_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    add_gludio(&mut world);
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![
            SeedProduction {
                seed_id: 5016,
                amount: 500,
                price: 10,
                start_amount: 500,
            },
            // Sold out: not on the shelf.
            SeedProduction {
                seed_id: 5017,
                amount: 0,
                price: 10,
                start_amount: 500,
            },
        ],
    );
    (world, rx)
}

/// The Manor Manager's seed shop lists its castle's seeds in stock.
#[test]
fn the_manor_manager_sells_its_castles_seeds() {
    let (mut world, mut rx) = manager_world();
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 777);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=1&state=-1&time=0"),
    );
    let pkt = plain_packet(&mut rx, 0xE9).expect("BuyListSeed");
    assert_eq!(i64::from_le_bytes(pkt[1..9].try_into().unwrap()), 777);
    assert_eq!(i32::from_le_bytes(pkt[13..17].try_into().unwrap()), 1);
    assert_eq!(
        i16::from_le_bytes(pkt[17..19].try_into().unwrap()),
        1,
        "one seed in stock"
    );
}

/// Another castle's seeds are refused with its own manor named.
#[test]
fn the_manor_manager_sells_only_its_own_seeds() {
    let (mut world, mut rx) = manager_world();
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=1&state=2&time=0"),
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::HERE_YOU_CAN_BUY_ONLY_SEEDS_OF_S1_MANOR
    ));
}

/// The crop sale lists the crops in the bag, with this manor's offer.
#[test]
fn the_manor_manager_lists_the_players_crops() {
    let (mut world, mut rx) = manager_world();
    world.manor.set_crop_procure(
        1,
        false,
        vec![CropProcure {
            crop_id: 5073,
            amount: 100,
            price: 30,
            start_amount: 100,
            reward_type: 1,
        }],
    );
    inventory::add_inventory_item(&mut world, 100, 5073, 7);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=2&state=-1&time=0"),
    );
    let pkt = ex_packet(&mut rx, 0x2C).expect("ExShowSellCropList");
    assert_eq!(
        i32::from_le_bytes(pkt[7..11].try_into().unwrap()),
        1,
        "one crop"
    );
    // …crop id, then the manor's offer and, last, the count of the first
    // instance in the bag (`getItemByItemId`).
    let first = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&100)
        .and_then(|i| i.first_of_item(5073).map(|it| (it.object_id, it.count)))
        .unwrap();
    assert_eq!(i32::from_le_bytes(pkt[11..15].try_into().unwrap()), first.0);
    assert_eq!(i32::from_le_bytes(pkt[15..19].try_into().unwrap()), 5073);
    assert_eq!(
        i64::from_le_bytes(pkt[pkt.len() - 8..].try_into().unwrap()),
        first.1
    );
    assert_eq!(
        i32::from_le_bytes(pkt[33..37].try_into().unwrap()),
        1,
        "this manor"
    );
    assert_eq!(
        i64::from_le_bytes(pkt[37..45].try_into().unwrap()),
        100,
        "buy residual"
    );
}

/// Under maintenance the manager answers with the maintenance message only.
#[test]
fn the_manor_manager_is_closed_for_maintenance() {
    let (mut world, mut rx) = manager_world();
    world.manor.set_mode(ManorMode::Maintenance);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body("manor_menu_select?ask=1&state=-1&time=0"),
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::THE_MANOR_SYSTEM_IS_CURRENTLY_UNDER_MAINTENANCE
    ));
    assert!(!out.iter().any(|p| p.first() == Some(&0xE9)));
}

/// The castle lord is greeted with the lord's page; anyone else with the
/// plain one.
#[test]
fn the_manor_manager_greets_its_lord() {
    let (mut world, mut rx) = manager_world();
    world.data.root = data::dist::game_data().root.clone();
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("npc_702_Chat 0"));
    let plain = served_html(&mut rx).expect("greeting");
    own_castle(&mut world, 1);
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .clan_leader = true;
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("npc_702_Chat 0"));
    let lord = served_html(&mut rx).expect("lord's greeting");
    assert!(!plain.contains("manor_menu_select?ask=9"), "{plain}");
    assert_ne!(plain, lord);
}

// --- Parity audit 4 --

/// A `RequestBuySeed` body: `manorId, count, [seedId, count]*`.
fn buy_seed_body(manor_id: i32, lines: &[(i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(manor_id);
    w.write_i32(lines.len() as i32);
    for &(seed_id, count) in lines {
        w.write_i32(seed_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// A `RequestProcureCropList` body: `count, [objectId, cropId, manorId, count]*`.
fn procure_body(lines: &[(i32, i32, i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(lines.len() as i32);
    for &(object_id, crop_id, manor_id, count) in lines {
        w.write_i32(object_id);
        w.write_i32(crop_id);
        w.write_i32(manor_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// Gludio's Manor Manager selling seed 5016 (price 10, 500 in stock) to player
/// 100, who carries 1,000 adena.
fn seed_shop_world() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, mut rx, db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.data.manor.insert_for_test(seed(1, 5017, 5068, 13));
    world.manor.set_seed_production(
        1,
        false,
        [5016, 5017]
            .map(|seed_id| SeedProduction {
                seed_id,
                amount: 500,
                price: 10,
                start_amount: 500,
            })
            .to_vec(),
    );
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 1_000);
    drain(&mut rx);
    (world, rx, db)
}

/// Gludio's Manor Manager buying crop 5073 for reward 1864 (reference price
/// 20), the procure set at `procure_manor` for 1,000,000 a crop; player 100
/// carries 20 crops and `adena`. Returns the crops' object id too.
fn crop_sale_world(
    procure_manor: i32,
    adena: i64,
) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx, i32) {
    let (mut world, mut rx, db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    add_manor_manager(&mut world, 702, 35103, 1);
    // Gludio's siege zone, off to one side: `npc.getCastle()` of the manager
    // at the origin is its nearest castle, which must match its `manor_id`.
    insert_siege_zone(&mut world, 1, 10_000, 20_000, 10_000, 20_000);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    add_stackable_item(&mut world, 5073, 50);
    add_stackable_item(&mut world, 1864, 20);
    world.manor.set_crop_procure(
        procure_manor,
        false,
        vec![CropProcure {
            crop_id: 5073,
            amount: 100,
            price: 1_000_000,
            start_amount: 100,
            reward_type: 1,
        }],
    );
    let crop_oid = inventory::add_inventory_item(&mut world, 100, 5073, 20).unwrap()[0];
    if adena > 0 {
        inventory::add_inventory_item(&mut world, 100, ADENA_ID, adena);
    }
    drain(&mut rx);
    (world, rx, db, crop_oid)
}

/// The system message ids among `pkts`.
fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

/// Audit 1.1/1.2: **a cutover already past today is tomorrow's**, for every
/// mode — Java's `scheduleModeChange` rolls all three, so a late boot waits
/// for the next cutover instead of rolling the period over at once.
#[test]
fn a_past_cutover_is_scheduled_for_tomorrow() {
    use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR};
    let (mut world, _rx) = chamberlain_world();
    // The dist's cutovers: refresh 20:00 for 6 minutes, approve 04:30.
    let g = &mut world.cfg.general;
    (g.alt_manor_refresh_time, g.alt_manor_refresh_min) = (20, 0);
    g.alt_manor_maintenance_min = 6;
    (g.alt_manor_approve_time, g.alt_manor_approve_min) = (4, 30);
    let day = 20_000 * MILLIS_PER_DAY;
    world.manor.set_mode(ManorMode::Approved);
    assert_eq!(
        crate::game_loop::manor::next_mode_change_at(&world, day + 21 * MILLIS_PER_HOUR),
        day + MILLIS_PER_DAY + 20 * MILLIS_PER_HOUR,
        "approved at 21:00: the next refresh is tomorrow's 20:00"
    );
    assert_eq!(
        crate::game_loop::manor::next_mode_change_at(&world, day + 10 * MILLIS_PER_HOUR),
        day + 20 * MILLIS_PER_HOUR,
        "approved at 10:00: today's 20:00"
    );
}

/// Audit 1.3: **with per-action saving on, approving the period writes the
/// manor**, as Java's `storeMe()` in the MODIFIABLE case does.
#[test]
fn approving_writes_the_manor_when_every_action_is_saved() {
    let (mut world, _rx, mut db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    world.cfg.general.alt_manor_save_all_actions = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    world.manor.set_mode(ManorMode::Modifiable);
    drain_db(&mut db);

    crate::game_loop::manor::advance_manor_mode(&mut world);

    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreManor { castle_id: 1, .. })),
        "the owned castle's manor was stored"
    );
}

/// Audit 1.4: **a castle whose vault can't pay loses its setup even with
/// warehouse room.** Java's `&&` lets it through and the debit is then
/// refused, so the period would run free.
#[test]
fn a_castle_that_cannot_pay_loses_its_setup_even_with_warehouse_room() {
    let (mut world, mut rx) = settlement_world(0, 0, 7);
    world.manor.set_crop_procure(
        1,
        true,
        vec![CropProcure {
            crop_id: 91001,
            amount: 100,
            price: 7,
            start_amount: 100,
            reward_type: 1,
        }],
    );
    crate::game_loop::siege::treasury::add_to_treasury_no_tax(&mut world, 1, 500);
    world.manor.set_mode(ManorMode::Modifiable);
    drain(&mut rx);

    crate::game_loop::manor::advance_manor_mode(&mut world);

    assert!(
        world.manor.crop_procure(1, true).is_empty(),
        "the 700-adena setup a 500-adena vault can't cover is cleared"
    );
    assert_eq!(
        crate::game_loop::siege::treasury::treasury(&world, 1),
        500,
        "nothing was charged"
    );
    assert!(
        sm_ids_of(&drain(&mut rx)).contains(
            &sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_IN_THE_CLAN_WAREHOUSE_FOR_THE_MANOR_TO_OPERATE
        ),
        "and the leader is warned"
    );
}

/// Audit 2.1: **taking a castle from its owner clears its manor**
/// (`updateOwnerInDB(null)` → `resetManorData`).
#[test]
fn taking_the_castle_resets_its_manor() {
    let (mut world, ..) = admin_world();
    let _gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.general.allow_manor = true;
    world.castles = vec![castle_row(1, "Gludio")];
    own_castle(&mut world, 1);
    for next in [false, true] {
        world.manor.set_seed_production(
            1,
            next,
            vec![SeedProduction {
                seed_id: 5016,
                amount: 10,
                price: 3,
                start_amount: 10,
            }],
        );
        world.manor.set_crop_procure(
            1,
            next,
            vec![CropProcure {
                crop_id: 5073,
                amount: 10,
                price: 3,
                start_amount: 10,
                reward_type: 1,
            }],
        );
    }

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("castlemanage 1 takeCastle"),
        ]
        .concat(),
    );

    for next in [false, true] {
        assert!(world.manor.seed_production(1, next).is_empty());
        assert!(world.manor.crop_procure(1, next).is_empty());
    }
}

/// Audit 2.2: **`//manor` says "Disabled" for the next change when the manor
/// is off** (`getNextModeChange()` with no change scheduled).
#[test]
fn the_manor_admin_page_reports_a_disabled_manor() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    world.data.root = data::DIST_GAME.to_string();
    world.castles = vec![castle_row(1, "Gludio")];
    world.manor.set_mode(ManorMode::Disabled);
    drain(&mut gm_rx);

    on_packet(
        &mut world,
        1,
        [vec![cop::SEND_BYPASS_BUILD_CMD], build_cmd_body("manor")].concat(),
    );

    let page = raw_html(&mut gm_rx).expect("the manor page");
    assert!(
        page.contains("<font color=FF9900>DISABLED</font>"),
        "{page}"
    );
    assert!(
        page.contains("<font color=FF9900>Disabled</font>"),
        "{page}"
    );
}

/// Audit 3.1: **bought seeds come with "You have obtained"**
/// (`addItem(BUY, …, true)`), and the total with "S1 adena disappeared".
#[test]
fn buying_seeds_says_what_was_obtained() {
    let (mut world, mut rx, _db) = seed_shop_world();

    crate::game_loop::manor::handle_request_buy_seed(
        &mut world,
        1,
        &buy_seed_body(1, &[(5016, 5)]),
    );

    assert_eq!(inv_count(&world, 5016), 5);
    let ids = sm_ids_of(&drain(&mut rx));
    assert!(ids.contains(&sm_ids::YOU_HAVE_OBTAINED_S2_S1), "{ids:?}");
    assert!(ids.contains(&sm_ids::S1_ADENA_DISAPPEARED), "{ids:?}");
}

/// Audit 3.2: **seed purchases go through the transaction flood protector**:
/// a second buy in the same instant is refused.
#[test]
fn buying_seeds_twice_at_once_is_refused() {
    let (mut world, _rx, _db) = seed_shop_world();
    // The fixtures run with the protectors off; this one wants the dist's.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::load_from(data::DIST_GAME);
    let body = buy_seed_body(1, &[(5016, 5)]);

    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &body);
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &body);

    assert_eq!(
        inv_count(&world, 5016),
        5,
        "only the first buy went through"
    );
    assert_eq!(
        world.manor.seed_product(1, 5016, false).unwrap().amount,
        495
    );
}

/// Audit 3.3: **a purchase over the adena cap is punished and answered with
/// `ActionFailed`**, and nothing is sold.
#[test]
fn an_over_the_cap_seed_purchase_is_answered_with_action_failed() {
    let (mut world, mut rx, _db) = seed_shop_world();
    // Each line alone fits (100 / 6 ≥ 10); together they pass 100.
    world.cfg.character.max_adena = 100;

    crate::game_loop::manor::handle_request_buy_seed(
        &mut world,
        1,
        &buy_seed_body(1, &[(5016, 6), (5017, 6)]),
    );

    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::ACTION_FAIL
    ));
    assert_eq!(adena_of(&world, 100), 1_000, "nothing is paid");
    for seed_id in [5016, 5017] {
        assert_eq!(inv_count(&world, seed_id), 0);
        assert_eq!(
            world.manor.seed_product(1, seed_id, false).unwrap().amount,
            500,
            "the stock is untouched"
        );
    }
    // `DefaultPunish = KICK`, five seconds after the act.
    assert!(world.clients.contains_key(&1));
    advance_ticks(&mut world, 51);
    assert!(!world.clients.contains_key(&1), "the buyer is kicked");
}

/// Audit 3.4/3.9: **with per-action saving on, a trade writes the manor whose
/// stock it changed**: the seed shop's castle on a purchase, and the crop's
/// own manor on a sale (Java writes the manager's castle for every line).
#[test]
fn per_action_saving_writes_the_manor_a_trade_changed() {
    let stored = |db: &mut db::CmdRx| -> Vec<i32> {
        drain_db(db)
            .into_iter()
            .filter_map(|c| match c {
                db::DbCommand::StoreManor { castle_id, .. } => Some(castle_id),
                _ => None,
            })
            .collect()
    };

    let (mut world, _rx, mut db) = seed_shop_world();
    world.cfg.general.alt_manor_save_all_actions = true;
    drain_db(&mut db);
    crate::game_loop::manor::handle_request_buy_seed(
        &mut world,
        1,
        &buy_seed_body(1, &[(5016, 5)]),
    );
    assert_eq!(stored(&mut db), vec![1], "the seed shop's castle");

    let (mut world, _rx, mut db, crop_oid) = crop_sale_world(2, 1_000_000);
    world.cfg.general.alt_manor_save_all_actions = true;
    drain_db(&mut db);
    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 2, 10)]),
    );
    assert_eq!(inv_count(&world, 5073), 10, "the crops were sold");
    assert_eq!(
        stored(&mut db),
        vec![2],
        "the crop's manor, not the manager's"
    );
}

/// Audit 3.5: **a batch longer than `MAX_ITEM_IN_PACKET` is refused whole**
/// before anything is looked at.
#[test]
fn a_seed_batch_past_the_packet_limit_is_refused() {
    let (mut world, mut rx, _db) = seed_shop_world();
    let cap = world.cfg.character.max_item_in_packet() as usize;
    let lines: Vec<(i32, i64)> = vec![(5016, 1); cap + 1];

    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &buy_seed_body(1, &lines));

    let out = drain(&mut rx);
    assert_eq!(inv_count(&world, 5016), 0);
    assert!(has_opcode(&out, server_packets::opcodes::ACTION_FAIL));
    assert!(
        !sm_ids_of(&out).contains(&sm_ids::YOUR_INVENTORY_IS_FULL),
        "refused as malformed, not looked at line by line"
    );
}

/// Audit 3.6: **selling crops says what happened**: the fee "S1 adena
/// disappeared", the crops "S2 S1(s) disappeared", the reward "You have
/// obtained S2 S1".
#[test]
fn selling_crops_reports_the_fee_the_crops_and_the_reward() {
    let (mut world, mut rx, _db, crop_oid) = crop_sale_world(2, 1_000_000);

    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 2, 10)]),
    );

    let ids = sm_ids_of(&drain(&mut rx));
    assert!(ids.contains(&sm_ids::S1_ADENA_DISAPPEARED), "{ids:?}");
    assert!(ids.contains(&sm_ids::S2_S1_S_DISAPPEARED), "{ids:?}");
    assert!(ids.contains(&sm_ids::YOU_HAVE_OBTAINED_S2_S1), "{ids:?}");
}

/// Audit 3.7: **a crop sale whose rewards the seller can't carry is refused**
/// with the weight message, and nothing changes hands.
#[test]
fn a_crop_sale_too_heavy_to_carry_is_refused() {
    let (mut world, mut rx, _db, crop_oid) = crop_sale_world(1, 0);
    let mut t = world.data.item_data.get(1864).cloned().unwrap();
    t.weight = 1_000_000;
    world.data.item_data.insert_for_test(t);

    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 1, 10)]),
    );

    assert_eq!(inv_count(&world, 5073), 20, "the crops stay");
    assert_eq!(inv_count(&world, 1864), 0, "no reward");
    assert_eq!(
        world.manor.crop_procure_for(1, 5073, false).unwrap().amount,
        100
    );
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT));
}

/// Audit 3.8: **a seller short of the cross-manor fee is told the trade
/// failed, then why.**
#[test]
fn a_seller_short_of_the_fee_is_told_the_trade_failed() {
    let (mut world, mut rx, _db, crop_oid) = crop_sale_world(2, 0);

    crate::game_loop::manor::handle_request_procure_crop_list(
        &mut world,
        1,
        &procure_body(&[(crop_oid, 5073, 2, 10)]),
    );

    assert_eq!(inv_count(&world, 5073), 20, "the crops stay");
    let ids = sm_ids_of(&drain(&mut rx));
    let failed = ids
        .iter()
        .position(|&id| id == sm_ids::FAILED_IN_TRADING_S2_OF_S1_CROPS);
    let no_adena = ids
        .iter()
        .position(|&id| id == sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
    assert!(
        failed.is_some() && failed < no_adena,
        "the failed trade first, then the adena: {ids:?}"
    );
}

/// Audit 3.10: **`RequestManorList` lists every castle**, the manor on or off.
#[test]
fn the_manor_list_names_every_castle_even_with_the_manor_off() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = false;
    world.castles = vec![castle_row(2, "Dion"), castle_row(1, "Gludio")];
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        super::ex_packet(network::client_packets::ex_opcodes::REQUEST_MANOR_LIST, &[]),
    );

    let out = drain(&mut rx);
    let pkt = out
        .iter()
        .find(|p| {
            p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_SEND_MANOR_LIST
        })
        .expect("ExSendManorList");
    let mut r = commons::network::PacketReader::new(&pkt[3..]);
    assert_eq!(
        (r.read_i32(), r.read_i32(), r.read_i32()),
        (Some(2), Some(1), Some(2))
    );
}

/// Audit 4.1: **sowing spends the seed, and without one nothing happens.**
#[test]
fn sowing_needs_the_seed_in_the_bag() {
    use crate::game_loop::skills::effects::gathering::apply_sow;
    use data::model::npc::Npc;

    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    add_sowable_mob(&mut world, 45001, 10);
    {
        let npc = world.objects.get_component_mut::<Npc>(&NPC_OID).unwrap();
        npc.seed_id = 5016;
        npc.seeder_object_id = 100;
    }
    world.force_roll(0);
    drain(&mut rx);

    apply_sow(&mut world, 100, NPC_OID);

    assert!(!world.objects.get_component::<Npc>(&NPC_OID).unwrap().seeded);
    assert_eq!(world.forced_rolls_len(), 1, "the roll was never reached");
    let ids = sm_ids_of(&drain(&mut rx));
    assert!(
        !ids.contains(&sm_ids::THE_SEED_WAS_SUCCESSFULLY_SOWN)
            && !ids.contains(&sm_ids::THE_SEED_WAS_NOT_SOWN),
        "no seed, no sowing: {ids:?}"
    );
}

/// Audit 4.2: **a raid boss is "unavailable for seeding"**, not an invalid
/// target, and the seed is not set on it.
#[test]
fn a_raid_boss_is_unavailable_for_seeding() {
    use data::model::npc::Npc;

    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    let mut t = data::npc_data::default_template(45002);
    t.type_name = "RaidBoss".into();
    t.level = 10;
    t.base_hp_max = 100.0;
    t.base_mp_max = 30.0;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 45002, "RaidBoss", 10, 0, 0, 0);
    let seed_oid = give_seed_item_targeting_the_mob(&mut world);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(seed_oid));

    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING));
    assert_eq!(
        world
            .objects
            .get_component::<Npc>(&NPC_OID)
            .map(|n| n.seed_id),
        Some(0)
    );
}

/// Audit 4.3: **the sow chance never drops below 1 %**: a mob far above the
/// seed's band still takes on the luckiest roll, and on no other.
#[test]
fn a_far_out_of_band_sow_still_has_its_one_percent() {
    use crate::game_loop::skills::effects::gathering::apply_sow;
    use data::model::npc::Npc;

    for (roll, sown) in [(0, true), (1, false)] {
        let (mut world, _rx) = chamberlain_world();
        world.cfg.general.allow_manor = true;
        world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
        add_stackable_item(&mut world, 5016, 10);
        inventory::add_inventory_item(&mut world, 100, 5016, 1);
        add_sowable_mob(&mut world, 45001, 80);
        {
            let npc = world.objects.get_component_mut::<Npc>(&NPC_OID).unwrap();
            npc.seed_id = 5016;
            npc.seeder_object_id = 100;
        }
        world.force_roll(roll);

        apply_sow(&mut world, 100, NPC_OID);

        assert_eq!(
            world.objects.get_component::<Npc>(&NPC_OID).unwrap().seeded,
            sown,
            "roll {roll}"
        );
        assert_eq!(inv_count(&world, 5016), 0, "the seed is spent either way");
    }
}

/// A dead level-`level` corpse at [`NPC_OID`] that player 100 (level 10) sowed
/// with seed 5016, `seeded` or not, holding `harvest` crops 5073 when seeded.
fn sown_corpse_world(
    level: i32,
    seeded: bool,
    harvest: i64,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    use data::model::components::stats::Vitals;
    use data::model::npc::Npc;

    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    add_stackable_item(&mut world, 5073, 50);
    add_sowable_mob(&mut world, 45001, level);
    {
        let npc = world.objects.get_component_mut::<Npc>(&NPC_OID).unwrap();
        npc.seed_id = 5016;
        npc.seeder_object_id = 100;
        npc.seeded = seeded;
        npc.harvest_item = seeded.then_some((5073, harvest));
    }
    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .dead = true;
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .level = 10;
    drain(&mut rx);
    (world, rx)
}

/// Audit 4.4: **a harvest that fails says so**: on a corpse whose seed did not
/// take, and on a failed roll.
#[test]
fn a_failed_harvest_says_why() {
    use crate::game_loop::skills::effects::gathering::apply_harvesting;

    let (mut world, mut rx) = sown_corpse_world(10, false, 0);
    world.force_roll(0);
    apply_harvesting(&mut world, 100, NPC_OID);
    assert!(
        sm_ids_of(&drain(&mut rx))
            .contains(&sm_ids::THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN)
    );

    // Sixty levels apart: the 1 % floor, and roll 5 misses it.
    let (mut world, mut rx) = sown_corpse_world(70, true, 1);
    world.force_roll(5);
    apply_harvesting(&mut world, 100, NPC_OID);
    assert!(sm_ids_of(&drain(&mut rx)).contains(&sm_ids::THE_HARVEST_HAS_FAILED));
    assert_eq!(inv_count(&world, 5073), 0);
}

/// Audit 4.5: **the harvester's party hears what was harvested**
/// (`C1_HARVESTED_S3_S2_S`), the harvester gets "You have obtained".
#[test]
fn the_party_hears_of_a_harvest() {
    use crate::game_loop::skills::effects::gathering::apply_harvesting;

    let (mut world, mut rx) = sown_corpse_world(10, true, 3);
    let mut mate_rx = ingame_player(&mut world, 2, 999, 0, 0, 0);
    make_party(&mut world, &[100, 999], LootRule::FindersKeepers);
    drain(&mut mate_rx);
    world.force_roll(0);

    apply_harvesting(&mut world, 100, NPC_OID);

    assert_eq!(inv_count(&world, 5073), 3);
    let own = sm_ids_of(&drain(&mut rx));
    assert!(own.contains(&sm_ids::YOU_HAVE_OBTAINED_S2_S1), "{own:?}");
    assert!(
        !own.contains(&sm_ids::C1_HARVESTED_S3_S2_S),
        "not to the harvester"
    );
    assert!(sm_ids_of(&drain(&mut mate_rx)).contains(&sm_ids::C1_HARVESTED_S3_S2_S));
}
