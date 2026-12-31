use super::npc_tests::assert_shows;
use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::manor::advance_manor_mode;
use crate::game_loop::siege::treasury::{add_to_treasury_no_tax, treasury};
use commons::number::ToNumber;

use data::item_data::ADENA_ID;
use data::manor_data::Seed;
use data::model::components::player::LastFolkNpc;
use data::model::manor::{CropProcure, ManorMode, SeedProduction};
use network::server_packets::sm_ids;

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

fn add_gludio(world: &mut World) {
    world.castles = vec![castle_row(1, "Gludio")];
}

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

fn manor_world(seed: Seed) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world.data.manor.insert_for_test(seed);
    (world, rx)
}

fn gludio_seed() -> Seed {
    seed(1, 5016, 5073, 10)
}

fn flag_with_seed(world: &mut World) -> &mut data::model::npc::Npc {
    let npc = world.comp_mut::<data::model::npc::Npc>(NPC_OID);
    npc.seed_id = 5016;
    npc.seeder_object_id = 100;
    npc
}

fn seed_on_the_mob(world: &World) -> i32 {
    world.comp::<data::model::npc::Npc>(NPC_OID).seed_id
}

#[test]
fn sow_then_harvest_yields_the_crop() {
    use crate::game_loop::skills::effects::gathering::{apply_harvesting, apply_sow};
    use data::model::components::stats::Vitals;
    use data::model::npc::Npc;

    let (mut world, mut rx) = manor_world(gludio_seed());
    add_stackable_item(&mut world, 5073, 50);
    add_stackable_item(&mut world, 5016, 10);
    inventory::add_inventory_item(&mut world, 100, 5016, 2);
    add_sowable_mob(&mut world, 45001, 10);

    flag_with_seed(&mut world);
    world.force_roll(0);
    drain(&mut rx);
    apply_sow(&mut world, 100, NPC_OID);
    {
        let pkts = drain(&mut rx);
        assert!(
            has_sm(&pkts, sm_ids::THE_SEED_WAS_SUCCESSFULLY_SOWN),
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
        let npc = world.comp::<Npc>(NPC_OID);
        assert!(npc.seeded, "the mob is now seeded");
        assert_eq!(
            npc.harvest_item,
            Some((5073, 1)),
            "one crop stashed (RateDropManor = 1)"
        );
    }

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
        world.comp::<Npc>(NPC_OID).harvest_item.is_none(),
        "the crop can't be harvested twice"
    );
}

#[test]
fn harvest_refused_when_not_the_seeder() {
    use crate::game_loop::skills::effects::gathering::apply_harvesting;

    use data::model::npc::Npc;

    let (mut world, _rx) = manor_world(gludio_seed());
    add_stackable_item(&mut world, 5073, 50);
    add_sowable_mob(&mut world, 45001, 10);
    let npc = flag_with_seed(&mut world);
    npc.seeded = true;
    npc.harvest_item = Some((5073, 1));
    world.vitals_mut(NPC_OID).dead = true;

    let mut rx2 = ingame_player(&mut world, 2, 999, 0, 0, 0);
    world.force_roll(0);
    drain(&mut rx2);
    apply_harvesting(&mut world, 999, NPC_OID);
    assert_eq!(inv_count(&world, 5073), 0, "a non-seeder harvests nothing");
    assert!(
        has_sm(&drain(&mut rx2), sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_HARVEST),
        "Java tells the interloper why nothing happened"
    );
    assert!(
        world.comp::<Npc>(NPC_OID).harvest_item.is_some(),
        "the crop is left for the seeder"
    );
}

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

fn seeds_in_stock(world: &World) -> i64 {
    world.manor.seed_product(1, 5016, false).unwrap().amount
}

/// Seed money paid at a castle nobody owns leaves the economy: the buyer is
/// charged and the stock drops, but no treasury gets it.
#[test]
fn buy_seed_trades_adena_for_seeds_and_decrements_stock() {
    for owned in [true, false] {
        let (mut world, mut rx, mut db) = seed_shop_world();
        if !owned {
            world.clans.get_mut(&500).unwrap().castle_id = 0;
        }
        drain_db(&mut db);

        buy_seeds(&mut world, &[(5016, 5)]);

        assert_eq!(inv_count(&world, 5016), 5, "owned {owned}: the seeds");
        assert_eq!(adena_of(&world, 100), 950, "owned {owned}: 50 was taken");
        let stock = seeds_in_stock(&world);
        assert_eq!(stock, 495, "owned {owned}: the manor's stock dropped by 5");
        let out = drain(&mut rx);
        assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S2_S1));
        assert!(has_sm(&out, sm_ids::S1_ADENA_DISAPPEARED));
        assert_eq!(
            treasury(&world, 1),
            if owned { 50 } else { 0 },
            "owned {owned}: the castle's vault (addToTreasuryNoTax)"
        );
        if owned {
            super::castle_treasury_tests::assert_payer_saved_first(&mut db, 950);
        }
    }
}

#[test]
fn selling_crops_pays_the_reward_and_charges_only_other_manors() {
    for (manor, fee) in [(1, 0), (2, 500_000)] {
        let (mut world, mut rx, _db, crop_oid) = crop_sale_world(manor, 1_000_000);

        sell_crops(&mut world, &[(crop_oid, 5073, manor, 10)]);

        assert_eq!(inv_count(&world, 5073), 10, "manor {manor}: 10 were sold");
        assert!(inv_count(&world, 1864) > 0, "manor {manor}: the reward");
        assert_eq!(
            adena_of(&world, 100),
            1_000_000 - fee,
            "manor {manor}: the fee"
        );
        assert_eq!(
            world
                .manor
                .crop_procure_for(manor, 5073, false)
                .unwrap()
                .amount,
            90,
            "manor {manor}: its procurement dropped by 10"
        );
        let out = drain(&mut rx);
        assert!(has_sm(&out, sm_ids::S2_S1_S_DISAPPEARED), "manor {manor}");
        assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S2_S1));
        assert_eq!(has_sm(&out, sm_ids::S1_ADENA_DISAPPEARED), fee > 0);
    }
}

#[test]
fn a_refused_crop_sale_changes_nothing() {
    struct Case {
        label: &'static str,
        manor: i32,
        reward_weight: i32,
        /// `(object id, count)`; the object id 0 stands for the crops held.
        lines: &'static [(i32, i64)],
        told: &'static [i16],
    }
    let cases = [
        Case {
            label: "one stack named twice",
            manor: 1,
            reward_weight: 0,
            lines: &[(0, 19), (0, 20)],
            told: &[],
        },
        Case {
            label: "crops the seller does not hold",
            manor: 1,
            reward_weight: 0,
            lines: &[(999_999, 10)],
            told: &[],
        },
        Case {
            label: "a reward too heavy to carry",
            manor: 1,
            reward_weight: 1_000_000,
            lines: &[(0, 10)],
            told: &[sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT],
        },
        Case {
            label: "no adena for another manor's fee",
            manor: 2,
            reward_weight: 0,
            lines: &[(0, 10)],
            told: &[
                sm_ids::FAILED_IN_TRADING_S2_OF_S1_CROPS,
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA,
            ],
        },
    ];
    for case in cases {
        let (label, manor) = (case.label, case.manor);
        let (mut world, mut rx, _db, crop_oid) = crop_sale_world(manor, 0);
        let mut reward = world.data.item_data.get(1864).unwrap().clone();
        reward.weight = case.reward_weight;
        world.data.item_data.insert_for_test(reward);
        let lines: Vec<_> = case
            .lines
            .iter()
            .map(|&(oid, count)| (if oid == 0 { crop_oid } else { oid }, 5073, manor, count))
            .collect();

        sell_crops(&mut world, &lines);

        assert_eq!(inv_count(&world, 5073), 20, "{label}: the crops stay");
        assert_eq!(inv_count(&world, 1864), 0, "{label}: no reward");
        assert_eq!(
            world
                .manor
                .crop_procure_for(manor, 5073, false)
                .unwrap()
                .amount,
            100,
            "{label}: the procurement"
        );
        assert_eq!(sm_ids_of(&drain(&mut rx)), case.told, "{label}: told");
    }
}

fn chamberlain_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = chamberlain_world_db();
    (world, rx)
}

fn chamberlain_world_db() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    castle_staff_world(35100)
}

#[test]
fn manor_button_gates_on_ownership_and_privilege() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    let mut press = |world: &mut World| {
        bypass(world, 1, "npc_701_Script CastleChamberlain manor");
        served_html(&mut rx).expect("a page is served")
    };

    own_castle(&mut world, 2);
    let html = press(&mut world);
    assert!(
        html.contains("not authorized"),
        "the wrong castle's owner sees chamberlain-21, got: {html}"
    );

    world.clans.get_mut(&500).unwrap().castle_id = 1;
    let html = press(&mut world);
    assert!(
        html.contains("manor_menu_select"),
        "the owner sees manor.html (its buttons send manor_menu_select), got: {html}"
    );

    world.clans.get_mut(&500).unwrap().leader_id = 999;
    world.player_mut(100).clan_privs = 0;
    let html = press(&mut world);
    assert!(
        html.contains("not authorized"),
        "an owner without CS_MANOR_ADMIN is refused, got: {html}"
    );
}

#[test]
fn manor_button_deactivated_when_disabled() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = false;
    own_castle(&mut world, 1);
    drain(&mut rx);

    bypass(&mut world, 1, "npc_701_Script CastleChamberlain manor");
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

#[test]
fn manor_menu_select_request5_sends_default_info() {
    let (mut world, mut rx) = chamberlain_world();
    own_castle(&mut world, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.data.manor.insert_for_test(seed(1, 5017, 5074, 11));
    world.data.manor.insert_for_test(seed(2, 5018, 5073, 10));
    world.objects.add_components(&100, LastFolkNpc(701));

    let mut ask = |world: &mut World, allowed: bool| {
        world.cfg.general.allow_manor = allowed;
        bypass(world, 1, "manor_menu_select?ask=5&state=-1&time=0");
        find_ex_opcode(&mut rx, 0x25)
    };
    assert!(ask(&mut world, false).is_none(), "the manor is disabled");
    let pkt = ask(&mut world, true).expect("ExShowManorDefaultInfo was sent");
    // [0xFE][0x25 0x00][hideButtons][count i32 LE]…
    let count = i32::from_le_bytes(pkt[4..8].try_into().unwrap());
    assert_eq!(count, 2, "two distinct crops in the reference table");
}

#[test]
fn manor_menu_select_requests_3_and_4_send_live_state() {
    let (mut world, mut rx) = chamberlain_world();
    own_castle(&mut world, 1);
    world.cfg.general.allow_manor = true;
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

    for (ask, packet, name, listed) in [
        (3, 0x23, "ExShowSeedInfo", 5016),
        (4, 0x24, "ExShowCropInfo", 5073),
    ] {
        let button = format!("manor_menu_select?ask={ask}&state=-1&time=0");
        bypass(&mut world, 1, &button);
        let pkt = find_ex_opcode(&mut rx, packet).unwrap_or_else(|| panic!("{name} sent"));
        // [0xFE][0x23 or 0x24, 0x00][hide][manorId i32][unknown i32][count i32]…
        assert_eq!(i32_at(&pkt, 12), 1, "{name}: one line");
        assert_eq!(i32_at(&pkt, 16), listed, "{name}: the seed or crop id");
    }
}

#[test]
fn manor_state_loads_at_boot() {
    let (mut world, _db, _l) = quest_test_world();
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));

    handle_db_event(
        &mut world,
        DbEvent::ManorLoaded {
            production: vec![
                db::ManorRow {
                    castle_id: 1,
                    next_period: false,
                    line: SeedProduction {
                        seed_id: 5016,
                        amount: 500,
                        start_amount: 500,
                        price: 3,
                    },
                },
                db::ManorRow {
                    castle_id: 1,
                    next_period: false,
                    line: SeedProduction {
                        seed_id: 999_999,
                        amount: 1,
                        start_amount: 1,
                        price: 1,
                    },
                },
            ],
            procure: vec![
                db::ManorRow {
                    castle_id: 1,
                    next_period: true,
                    line: CropProcure {
                        crop_id: 5073,
                        amount: 20,
                        start_amount: 20,
                        price: 9,
                        reward_type: 1,
                    },
                },
                db::ManorRow {
                    castle_id: 1,
                    next_period: true,
                    line: CropProcure {
                        crop_id: 999_998,
                        amount: 1,
                        start_amount: 1,
                        price: 1,
                        reward_type: 0,
                    },
                },
            ],
        },
    );

    let prod = world.manor.seed_production(1, false);
    assert_eq!(prod.len(), 1, "one known seed loaded, unknown dropped");
    assert_eq!(prod[0].seed_id, 5016);
    assert_eq!(prod[0].amount, 500);
    assert!(world.manor.crop_procure(1, false).is_empty());
    let crops = world.manor.crop_procure(1, true);
    assert_eq!(crops.len(), 1, "one known crop loaded, unknown dropped");
    assert_eq!(crops[0].crop_id, 5073);
    assert_eq!(crops[0].reward_type, 1);
}

#[test]
fn mode_cycle_rolls_owned_castle_production() {
    let (mut world, _rx) = manor_world(seed_full(1, 90001, 91001, 10, 8100, 8100));
    own_castle(&mut world, 1);
    world.manor.set_next_seed_production(1, vec![SEEDS]);
    world.manor.set_mode(ManorMode::Approved);
    assert!(
        world.manor.seed_production(1, false).is_empty(),
        "current empty before roll"
    );

    advance_manor_mode(&mut world);
    assert_eq!(world.manor.mode(), ManorMode::Maintenance);
    let cur = world.manor.seed_production(1, false);
    assert_eq!(cur.len(), 1, "the owner's setup is now the current period");
    assert_eq!(cur[0].seed_id, 90001);

    advance_manor_mode(&mut world);
    assert_eq!(world.manor.mode(), ManorMode::Modifiable);
    advance_manor_mode(&mut world);
    assert_eq!(world.manor.mode(), ManorMode::Approved);
}

#[test]
fn mode_cycle_skips_unowned_castle() {
    let (mut world, _rx) = chamberlain_world();
    world.cfg.general.allow_manor = true;
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    world.manor.set_next_seed_production(1, vec![SEEDS]);
    world.manor.set_mode(ManorMode::Approved);

    advance_manor_mode(&mut world);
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

const SEEDS: SeedProduction = SeedProduction {
    seed_id: 90001,
    amount: 500,
    price: 3,
    start_amount: 500,
};

const CROPS: CropProcure = CropProcure {
    crop_id: 91001,
    amount: 100,
    price: 7,
    start_amount: 100,
    reward_type: 1,
};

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

#[test]
fn manor_setup_views_gated_by_period() {
    let (mut world, mut rx) = chamberlain_world();
    own_castle(&mut world, 1);
    world.cfg.general.allow_manor = true;
    world
        .data
        .manor
        .insert_for_test(seed_full(1, 90001, 91001, 10, 8100, 8100));
    world.objects.add_components(&100, LastFolkNpc(701));

    bypass(&mut world, 1, "manor_menu_select?ask=7&state=-1&time=0");
    assert!(
        find_ex_opcode(&mut rx, 0x26).is_none(),
        "no seed setting during approved period"
    );

    world.manor.set_mode(ManorMode::Modifiable);
    bypass(&mut world, 1, "manor_menu_select?ask=7&state=-1&time=0");
    let pkt = find_ex_opcode(&mut rx, 0x26).expect("ExShowSeedSetting sent when modifiable");
    // [0xFE][0x26 0x00][manorId i32][size i32]…
    assert_eq!(i32_at(&pkt, 7), 1, "one seed line");

    bypass(&mut world, 1, "manor_menu_select?ask=8&state=-1&time=0");
    assert!(
        find_ex_opcode(&mut rx, 0x2B).is_some(),
        "ExShowCropSetting sent when modifiable"
    );
}

#[test]
fn request_set_seed_writes_next_period() {
    let (mut world, _rx) = manor_world(seed_full(1, 90001, 91001, 10, 8100, 8100));
    own_castle(&mut world, 1);
    world.objects.add_components(&100, LastFolkNpc(701));
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(3);
    w.write_i32(90001);
    w.write_i64(500);
    w.write_i64(3);
    w.write_i32(90001);
    w.write_i64(999_999);
    w.write_i64(3);
    w.write_i32(88888);
    w.write_i64(10);
    w.write_i64(3);
    let body = w.into_bytes();

    world.manor.set_mode(ManorMode::Approved);
    crate::game_loop::manor::handle_request_set_seed(&mut world, 1, &body);
    assert!(
        world.manor.seed_production(1, true).is_empty(),
        "no write outside the modifiable period"
    );

    world.manor.set_mode(ManorMode::Modifiable);
    crate::game_loop::manor::handle_request_set_seed(&mut world, 1, &body);
    let next = world.manor.seed_production(1, true);
    assert_eq!(next.len(), 1, "only the valid in-limit seed is stored");
    assert_eq!(next[0].seed_id, 90001);
    assert_eq!(next[0].start_amount, 500);
    assert_eq!(next[0].amount, 500);
    assert_eq!(next[0].price, 3);
}

#[test]
fn sowing_is_gated_on_the_seeds_own_territory() {
    let (mut world, _rx) = manor_world(gludio_seed());
    add_sowable_mob(&mut world, 45001, 10);
    let seed_oid = give_seed_item_targeting_the_mob(&mut world);

    insert_tax_zone_for(&mut world, 2);
    items::handle_use_item(&mut world, 1, &use_item_body(seed_oid));
    assert_eq!(
        seed_on_the_mob(&world),
        0,
        "the mob was never flagged with the seed"
    );

    world.data.zone_data = data::zone_data::ZoneData::empty().into();
    insert_tax_zone_for(&mut world, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(seed_oid));
    assert_eq!(
        seed_on_the_mob(&world),
        5016,
        "sown inside its own castle's territory"
    );
}

fn give_seed_item_targeting_the_mob(world: &mut World) -> i32 {
    add_stackable_item(world, 5016, 10);
    let mut t = world.data.item_data.get(5016).cloned().unwrap();
    t.handler = data::item_data::kinds::ItemHandler::Seed;
    world.data.item_data.insert_for_test(t);
    world.objects.add_components(&100, TargetRef(Some(NPC_OID)));
    inventory::add_inventory_item(world, 100, 5016, 1).expect("the seed was added")[0]
}

fn insert_tax_zone_for(world: &mut World, castle_id: i32) {
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 0,
        name: format!("test_tax_{castle_id}"),
        castle_id,
        sayune_map_id: -1,
        ..test_zone(data::zone_data::ZoneKind::Tax, test_territory())
    });
}

const MATURE_ID: i32 = 91101;

fn seed_with_mature(castle_id: i32, seed_id: i32, crop_id: i32) -> Seed {
    Seed {
        mature_id: MATURE_ID,
        ..seed_full(castle_id, seed_id, crop_id, 10, 8100, 8100)
    }
}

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

/// Sold crops are paid out as mature crops at 90 %; a single crop rounds to 0
/// but becomes 1 on a 90 % roll. A line with `startAmount` 0 is skipped whole.
#[test]
fn rollover_pays_crops_to_the_warehouse_and_refunds_the_treasury() {
    // Label, crops sold, crops left at 7 adena, the roll, paid, refunded.
    let rows = [
        ("60 of 100 sold", 60, 40, None, 54, 40 * 7),
        ("one sold, roll 0", 1, 0, Some(0), 1, 0),
        ("one sold, roll 95", 1, 0, Some(95), 0, 0),
        ("never set up", -40, 40, None, 0, 0),
    ];
    for (label, sold, left, roll, paid, refunded) in rows {
        let (mut world, _rx) = settlement_world(sold, left, 7);
        world.force_rolls(roll);

        advance_manor_mode(&mut world);

        assert_eq!(
            clan_wh_count(&world, 500, MATURE_ID),
            paid,
            "{label}: matured crops in the clan warehouse"
        );
        assert_eq!(treasury(&world, 1), refunded, "{label}: the vault");
    }
}

#[test]
fn the_next_period_is_gated_on_the_treasury() {
    let setup = |world: &mut World| {
        world.manor.set_crop_procure(1, true, vec![CROPS]);
    };

    let (mut world, _rx) = settlement_world(0, 0, 7);
    setup(&mut world);
    advance_manor_mode(&mut world);
    assert!(
        world.manor.crop_procure(1, true).is_empty(),
        "a castle that can't afford the promoted period loses its next setup"
    );

    let (mut world, _rx) = settlement_world(0, 0, 7);
    setup(&mut world);
    add_to_treasury_no_tax(&mut world, 1, 700);
    advance_manor_mode(&mut world);
    assert_eq!(
        world.manor.crop_procure(1, true).len(),
        1,
        "an affordable period keeps its next setup"
    );
}

#[test]
fn the_rollover_persists_the_manor() {
    let (mut world, mut db, _link) = quest_test_world();
    world.cfg.general.allow_manor = true;
    add_test_npc(&mut world, 701, 35100, "Merchant", 75, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    world
        .data
        .manor
        .insert_for_test(seed_with_mature(1, 90001, 91001));
    world.manor.set_next_seed_production(1, vec![SEEDS]);
    add_to_treasury_no_tax(&mut world, 1, 10_000_000);
    world.manor.set_mode(ManorMode::Approved);
    drain_db(&mut db);

    advance_manor_mode(&mut world);

    let stored = drain_db(&mut db)
        .into_iter()
        .find(|c| matches!(c, db::DbCommand::StoreManor { castle_id: 1, .. }));
    let Some(db::DbCommand::StoreManor { production, .. }) = stored else {
        panic!("the rolled castle was stored");
    };
    assert_eq!(production.len(), 2, "both periods are written");
    assert!(
        production.iter().any(|r| !r.next_period) && production.iter().any(|r| r.next_period),
        "one current row and one next row"
    );
}

#[test]
fn maintenance_notifies_the_online_clan_leader() {
    let (mut world, mut rx) = settlement_world(0, 0, 7);
    world.manor.set_mode(ManorMode::Maintenance);
    drain(&mut rx);

    advance_manor_mode(&mut world);

    assert!(
        has_sm(
            &drain(&mut rx),
            sm_ids::THE_MANOR_INFORMATION_HAS_BEEN_UPDATED
        ),
        "the leader is told the manor information has been updated"
    );
}

/// Approval needs both the money and the warehouse room, else the refused debit
/// would let the period run free. A crop already stacked in the warehouse needs
/// no slot.
#[test]
fn approving_needs_the_money_and_the_warehouse_room() {
    // Label, the vault, the item in the warehouse's one slot, the vault after
    // an approved period (`None`: refused).
    let rows = [
        ("a vault that covers it", 1_000, None, Some(300)),
        ("a vault short of it", 500, None, None),
        ("no slot left", 1_000, Some(ADENA_ID), None),
        (
            "the crop joins its stack",
            1_000,
            Some(MATURE_ID),
            Some(300),
        ),
    ];
    for (label, vault, stored_item, approved) in rows {
        let (mut world, mut rx) = settlement_world(0, 0, 7);
        world.manor.set_crop_procure(1, true, vec![CROPS]);
        add_to_treasury_no_tax(&mut world, 1, vault);
        world.cfg.character.warehouse_slots_clan = 1;
        if let Some(item_id) = stored_item {
            let catalog = &world.data.item_data;
            let clan = world.clans.get_mut(&500).unwrap();
            clan.warehouse.0.add_item(catalog, 990_001, item_id, 1);
        }
        world.manor.set_mode(ManorMode::Modifiable);
        drain(&mut rx);

        advance_manor_mode(&mut world);

        assert_eq!(world.manor.mode(), ManorMode::Approved, "{label}");
        assert_eq!(
            world.manor.crop_procure(1, true).len(),
            usize::from(approved.is_some()),
            "{label}: the setup"
        );
        assert_eq!(
            treasury(&world, 1),
            approved.unwrap_or(vault),
            "{label}: the vault"
        );
        assert_eq!(
            has_sm(
                &drain(&mut rx),
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_IN_THE_CLAN_WAREHOUSE_FOR_THE_MANOR_TO_OPERATE
            ),
            approved.is_none(),
            "{label}: the leader is warned"
        );
    }
}

#[track_caller]
fn manor_page(world: &mut World, gm_rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    drain(gm_rx);
    gm(world, 1, "manor");
    raw_html(gm_rx).expect("the manor page")
}

#[test]
fn the_manor_admin_page_reports_the_period_and_the_costs() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.general.allow_manor = true;
    world.castles = vec![castle_row(5, "Aden"), castle_row(1, "Gludio")];
    world.data.manor.insert_for_test(seed(1, 90001, 91001, 10));
    world.manor.set_seed_production(
        1,
        false,
        vec![SeedProduction {
            amount: 30,
            price: 1,
            start_amount: 30,
            ..SEEDS
        }],
    );
    world.manor.set_seed_production(
        1,
        true,
        vec![SeedProduction {
            amount: 70,
            price: 1,
            start_amount: 70,
            ..SEEDS
        }],
    );
    world.manor.set_mode(ManorMode::Approved);

    let page = manor_page(&mut world, &mut gm_rx);
    assert_shows(
        &page,
        &[
            ("APPROVED", "the bare enum name, as Java sends"),
            ("30 Adena", "the current period's cost"),
            ("70 Adena", "and the next period's, separately"),
        ],
    );
    assert!(page.contains("Gludio") && page.contains("Aden"));
    assert!(
        page.find("Gludio").unwrap() < page.find("Aden").unwrap(),
        "castles are listed in id order, not in map order"
    );
    assert!(
        page.contains(&commons::util::format_day_month_time(
            crate::game_loop::manor::next_mode_change_at(&world, commons::util::now_millis())
        )),
        "the page carries the scheduled next mode change"
    );
}

#[test]
fn a_refused_seed_purchase_changes_nothing() {
    // Label, seed weight, what is asked for, the message (else `ActionFailed`).
    type Case = (
        &'static str,
        i32,
        fn(&World) -> Vec<(i32, i64)>,
        Option<i16>,
    );
    let cases: [Case; 4] = [
        (
            "1,010 adena for a buyer with 1,000",
            0,
            |_| vec![(5016, 101)],
            Some(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA),
        ),
        ("501 of the 500 in stock", 0, |_| vec![(5016, 501)], None),
        (
            "too heavy, and 5,000 adena",
            10_000,
            |_| vec![(5016, 500)],
            Some(sm_ids::YOU_HAVE_EXCEEDED_THE_WEIGHT_LIMIT),
        ),
        (
            "one line past the packet limit",
            0,
            |world| {
                let limit = usize::try_from(world.cfg.character.max_item_in_packet()).unwrap();
                vec![(5016, 1); limit + 1]
            },
            None,
        ),
    ];
    for (label, weight, lines, told) in cases {
        let (mut world, mut rx, _db) = seed_shop_world();
        let mut heavy = world.data.item_data.get(5016).unwrap().clone();
        heavy.weight = weight;
        world.data.item_data.insert_for_test(heavy);
        let lines = lines(&world);

        buy_seeds(&mut world, &lines);

        assert_eq!(inv_count(&world, 5016), 0, "{label}: seeds delivered");
        assert_eq!(adena_of(&world, 100), 1_000, "{label}: adena taken");
        assert_eq!(seeds_in_stock(&world), 500, "{label}: the stock");
        let out = drain(&mut rx);
        assert_eq!(sm_ids_of(&out), Vec::from_iter(told), "{label}: told");
        if told.is_none() {
            let failed = server_packets::opcodes::ACTION_FAIL;
            assert!(has_opcode(&out, failed), "{label}: ActionFailed");
        }
    }
}

#[test]
fn the_manor_autosave_writes_every_castle_and_re_arms() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, _rx, mut db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    world.cfg.general.alt_manor_save_all_actions = false;
    world.cfg.general.alt_manor_save_period_rate = 2;
    world.castles = vec![castle_row(1, "Gludio"), castle_row(2, "Dion")];
    world.manor.set_next_seed_production(2, vec![SEEDS]);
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
                    .map(|row| (row.line.seed_id, row.next_period))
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
                price: 10,
                ..SEEDS
            },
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

#[test]
fn the_manor_manager_sells_its_castles_seeds() {
    let (mut world, mut rx) = manager_world();
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 777);
    bypass(&mut world, 1, "manor_menu_select?ask=1&state=-1&time=0");
    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == 0xE9)
        .expect("BuyListSeed");
    assert_eq!(i64::from_le_bytes(pkt[1..9].try_into().unwrap()), 777);
    assert_eq!(i32::from_le_bytes(pkt[13..17].try_into().unwrap()), 1);
    assert_eq!(
        i16::from_le_bytes(pkt[17..19].try_into().unwrap()),
        1,
        "one seed in stock"
    );
}

#[test]
fn the_manor_manager_sells_only_its_own_seeds() {
    let (mut world, mut rx) = manager_world();
    bypass(&mut world, 1, "manor_menu_select?ask=1&state=2&time=0");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::HERE_YOU_CAN_BUY_ONLY_SEEDS_OF_S1_MANOR
    ));
}

#[test]
fn the_manor_manager_lists_the_players_crops() {
    let (mut world, mut rx) = manager_world();
    world.manor.set_crop_procure(
        1,
        false,
        vec![CropProcure {
            crop_id: 5073,
            price: 30,
            ..CROPS
        }],
    );
    inventory::add_inventory_item(&mut world, 100, 5073, 7);
    bypass(&mut world, 1, "manor_menu_select?ask=2&state=-1&time=0");
    let pkt = find_ex_opcode(&mut rx, 0x2C).expect("ExShowSellCropList");
    assert_eq!(i32_at(&pkt, 7), 1, "one crop");
    // …crop id, then the manor's offer and, last, the count of only the first
    // instance in the bag.
    let first = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&100)
        .and_then(|i| i.first_of_item(5073).map(|it| (it.object_id, it.count)))
        .unwrap();
    assert_eq!(i32_at(&pkt, 11), first.0);
    assert_eq!(i32_at(&pkt, 15), 5073);
    assert_eq!(
        i64::from_le_bytes(pkt[pkt.len() - 8..].try_into().unwrap()),
        first.1
    );
    assert_eq!(i32_at(&pkt, 33), 1, "this manor");
    assert_eq!(
        i64::from_le_bytes(pkt[37..45].try_into().unwrap()),
        100,
        "buy residual"
    );
}

#[test]
fn the_manor_manager_is_closed_for_maintenance() {
    let (mut world, mut rx) = manager_world();
    world.manor.set_mode(ManorMode::Maintenance);
    bypass(&mut world, 1, "manor_menu_select?ask=1&state=-1&time=0");
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::THE_MANOR_SYSTEM_IS_CURRENTLY_UNDER_MAINTENANCE
    ));
    assert!(!out.iter().any(|p| p.first() == Some(&0xE9)));
}

#[test]
fn the_manor_manager_greets_its_lord() {
    let (mut world, mut rx) = manager_world();
    world.data.root = data::dist::game_data().root.clone();
    bypass(&mut world, 1, "npc_702_Chat 0");
    let plain = served_html(&mut rx).expect("greeting");
    own_castle(&mut world, 1);
    world.player_mut(100).clan_leader = true;
    bypass(&mut world, 1, "npc_702_Chat 0");
    let lord = served_html(&mut rx).expect("lord's greeting");
    assert!(!plain.contains("manor_menu_select?ask=9"), "{plain}");
    assert_ne!(plain, lord);
}

fn buy_seeds(world: &mut World, lines: &[(i32, i64)]) {
    crate::game_loop::manor::handle_request_buy_seed(world, 1, &buy_body(1, lines));
}

fn procure_body(lines: &[(i32, i32, i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(lines.len().to_i32());
    for &(object_id, crop_id, manor_id, count) in lines {
        w.write_i32(object_id);
        w.write_i32(crop_id);
        w.write_i32(manor_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

fn sell_crops(world: &mut World, lines: &[(i32, i32, i32, i64)]) {
    crate::game_loop::manor::handle_request_procure_crop_list(world, 1, &procure_body(lines));
}

fn seed_shop_world() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, mut rx, db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    add_gludio(&mut world);
    own_castle(&mut world, 1);
    add_manor_manager(&mut world, 702, 35103, 1);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    world.data.manor.insert_for_test(seed(1, 5017, 5068, 13));
    for seed_id in [5016, 5017] {
        add_stackable_item(&mut world, seed_id, 10);
    }
    world.manor.set_seed_production(
        1,
        false,
        [5016, 5017]
            .map(|seed_id| SeedProduction {
                seed_id,
                price: 10,
                ..SEEDS
            })
            .to_vec(),
    );
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 1_000);
    drain(&mut rx);
    (world, rx, db)
}

fn crop_sale_world(
    procure_manor: i32,
    adena: i64,
) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx, i32) {
    let (mut world, mut rx, db) = chamberlain_world_db();
    world.cfg.general.allow_manor = true;
    add_manor_manager(&mut world, 702, 35103, 1);
    // The manager's castle is the nearest one by siege zone, and it must match
    // its `manor_id`.
    insert_siege_zone(&mut world, 1, 10_000, 20_000, 10_000, 20_000);
    world.data.manor.insert_for_test(seed(1, 5016, 5073, 10));
    add_stackable_item(&mut world, 5073, 50);
    add_stackable_item(&mut world, 1864, 20);
    world.manor.set_crop_procure(
        procure_manor,
        false,
        vec![CropProcure {
            crop_id: 5073,
            price: 1_000_000,
            ..CROPS
        }],
    );
    let crop_oid = inventory::add_inventory_item(&mut world, 100, 5073, 20).unwrap()[0];
    if adena > 0 {
        inventory::add_inventory_item(&mut world, 100, ADENA_ID, adena);
    }
    drain(&mut rx);
    (world, rx, db, crop_oid)
}

#[test]
fn a_past_cutover_is_scheduled_for_tomorrow() {
    use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR};
    let (mut world, _rx) = chamberlain_world();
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

    advance_manor_mode(&mut world);

    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreManor { castle_id: 1, .. })),
        "the owned castle's manor was stored"
    );
}

#[test]
fn taking_the_castle_resets_its_manor() {
    let (mut world, ..) = admin_world();
    let _gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.general.allow_manor = true;
    world.castles = vec![castle_row(1, "Gludio")];
    own_castle(&mut world, 1);
    for next in [false, true] {
        world.manor.set_seed_production(1, next, vec![SEEDS]);
        world.manor.set_crop_procure(1, next, vec![CROPS]);
    }

    gm(&mut world, 1, "castlemanage 1 takeCastle");

    for next in [false, true] {
        assert!(world.manor.seed_production(1, next).is_empty());
        assert!(world.manor.crop_procure(1, next).is_empty());
    }
}

#[test]
fn the_manor_admin_page_reports_a_disabled_manor() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 5001, 100);
    world.data.root = data::DIST_GAME.to_string();
    world.castles = vec![castle_row(1, "Gludio")];
    world.manor.set_mode(ManorMode::Disabled);

    let page = manor_page(&mut world, &mut gm_rx);
    assert!(
        page.contains("<font color=FF9900>DISABLED</font>"),
        "{page}"
    );
    assert!(
        page.contains("<font color=FF9900>Disabled</font>"),
        "{page}"
    );
}

#[test]
fn buying_seeds_twice_at_once_is_refused() {
    let (mut world, _rx, _db) = seed_shop_world();
    crate::game_loop::testutils::set_flood_config(
        &mut world,
        "FloodProtectorTransactionInterval = 10\n",
    );
    let body = buy_body(1, &[(5016, 5)]);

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

    advance_ticks(&mut world, 11);
    crate::game_loop::manor::handle_request_buy_seed(&mut world, 1, &body);
    assert_eq!(inv_count(&world, 5016), 10, "a second later it is allowed");
}

#[test]
fn an_over_the_cap_seed_purchase_is_answered_with_action_failed() {
    let (mut world, mut rx, _db) = seed_shop_world();
    world.cfg.character.max_adena = 100;

    buy_seeds(&mut world, &[(5016, 6), (5017, 6)]);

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
    // `DefaultPunish = KICK` kicks five seconds after the act.
    assert!(world.clients.contains_key(&1));
    advance_ticks(&mut world, 51);
    assert!(!world.clients.contains_key(&1), "the buyer is kicked");
}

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
    buy_seeds(&mut world, &[(5016, 5)]);
    assert_eq!(stored(&mut db), vec![1], "the seed shop's castle");

    let (mut world, _rx, mut db, crop_oid) = crop_sale_world(2, 1_000_000);
    world.cfg.general.alt_manor_save_all_actions = true;
    drain_db(&mut db);
    sell_crops(&mut world, &[(crop_oid, 5073, 2, 10)]);
    assert_eq!(inv_count(&world, 5073), 10, "the crops were sold");
    assert_eq!(
        stored(&mut db),
        vec![2],
        "the crop's manor, not the manager's"
    );
}

#[test]
fn the_manor_list_names_every_castle_even_with_the_manor_off() {
    let (mut world, mut rx) = chamberlain_world();
    world.cfg.general.allow_manor = false;
    world.castles = vec![castle_row(2, "Dion"), castle_row(1, "Gludio")];
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        &ex_packet(network::client_packets::ex_opcodes::REQUEST_MANOR_LIST, &[]),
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

#[test]
fn sowing_needs_the_seed_in_the_bag() {
    use crate::game_loop::skills::effects::gathering::apply_sow;
    use data::model::npc::Npc;

    let (mut world, mut rx) = manor_world(gludio_seed());
    add_sowable_mob(&mut world, 45001, 10);
    flag_with_seed(&mut world);
    world.force_roll(0);
    drain(&mut rx);

    apply_sow(&mut world, 100, NPC_OID);

    assert!(!world.comp::<Npc>(NPC_OID).seeded);
    assert_eq!(world.forced_rolls_len(), 1, "the roll was never reached");
    let ids = sm_ids_of(&drain(&mut rx));
    assert!(
        !ids.contains(&sm_ids::THE_SEED_WAS_SUCCESSFULLY_SOWN)
            && !ids.contains(&sm_ids::THE_SEED_WAS_NOT_SOWN),
        "no seed, no sowing: {ids:?}"
    );
}

#[test]
fn a_raid_boss_is_unavailable_for_seeding() {
    let (mut world, mut rx) = manor_world(gludio_seed());
    register_npc_vitals(&mut world, 45002, "RaidBoss", 10, 100.0, 30.0);
    add_test_npc(&mut world, NPC_OID, 45002, "RaidBoss", 10, 0, 0, 0);
    let seed_oid = give_seed_item_targeting_the_mob(&mut world);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(seed_oid));

    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_TARGET_IS_UNAVAILABLE_FOR_SEEDING
    ));
    assert_eq!(seed_on_the_mob(&world), 0);
}

#[test]
fn a_far_out_of_band_sow_still_has_its_one_percent() {
    use crate::game_loop::skills::effects::gathering::apply_sow;
    use data::model::npc::Npc;

    for (roll, sown) in [(0, true), (1, false)] {
        let (mut world, _rx) = manor_world(gludio_seed());
        add_stackable_item(&mut world, 5016, 10);
        inventory::add_inventory_item(&mut world, 100, 5016, 1);
        add_sowable_mob(&mut world, 45001, 80);
        flag_with_seed(&mut world);
        world.force_roll(roll);

        apply_sow(&mut world, 100, NPC_OID);

        assert_eq!(world.comp::<Npc>(NPC_OID).seeded, sown, "roll {roll}");
        assert_eq!(inv_count(&world, 5016), 0, "the seed is spent either way");
    }
}

fn sown_corpse_world(
    level: i32,
    seeded: bool,
    harvest: i64,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut rx) = manor_world(gludio_seed());
    add_stackable_item(&mut world, 5073, 50);
    add_sowable_mob(&mut world, 45001, level);
    let npc = flag_with_seed(&mut world);
    npc.seeded = seeded;
    npc.harvest_item = seeded.then_some((5073, harvest));
    world.vitals_mut(NPC_OID).dead = true;
    world.player_mut(100).level = 10;
    drain(&mut rx);
    (world, rx)
}

#[test]
fn a_failed_harvest_says_why() {
    use crate::game_loop::skills::effects::gathering::apply_harvesting;

    let (mut world, mut rx) = sown_corpse_world(10, false, 0);
    world.force_roll(0);
    apply_harvesting(&mut world, 100, NPC_OID);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN
    ));

    let (mut world, mut rx) = sown_corpse_world(70, true, 1);
    world.force_roll(5);
    apply_harvesting(&mut world, 100, NPC_OID);
    assert!(has_sm(&drain(&mut rx), sm_ids::THE_HARVEST_HAS_FAILED));
    assert_eq!(inv_count(&world, 5073), 0);
}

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
    assert!(has_sm(&drain(&mut mate_rx), sm_ids::C1_HARVESTED_S3_S2_S));
}
