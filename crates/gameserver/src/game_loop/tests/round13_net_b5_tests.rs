//! Round 13, network batch 5: the pet window packets (`PetItemList`,
//! `PetSummonInfo`), `ExPCCafePointInfo` on entering the world, the
//! `DlgAnswer` routing (the mercenary listener, the zone save, the offline
//! exit gate) and `MailType.PRIME_SHOP_GIFT`.

use super::*;

use crate::model::components::player::ZoneBuilder;
use crate::model::components::stats::Speeds;
use crate::model::inventory::{Inventory, OpenSlots};

const OWNER: i32 = 9301;
const CID: u32 = 1;

const SHORT_SWORD: i32 = 1; // rhand
const ADENA: i32 = 57;

fn ex_sub(p: &[u8]) -> Option<i16> {
    (p.len() >= 3 && p[0] == server_packets::opcodes::EX).then(|| i16::from_le_bytes([p[1], p[2]]))
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

// ---------------------------------------------------------------------------
// PetItemList
// ---------------------------------------------------------------------------

/// `PetItemList` writes each row through `ItemInfo(item)`, whose equipped
/// short is `isEquipped()`: what the pet wears shows worn, the rest does not.
#[test]
fn a_pets_worn_gear_is_listed_equipped() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let data = &world.data;
    let mut inv = Inventory::default();
    inv.add_item(&data.item_data, 701, SHORT_SWORD, 1);
    inv.add_item(&data.item_data, 702, ADENA, 10);
    inv.equip_item(&data.item_data, 701, OpenSlots::BEFORE_ENTER_WORLD);
    inv.take_paperdoll_events();

    let pkt = server_packets::pet_item_list(&inv, data, &Default::default());
    assert_eq!(pkt[0], 0xB3);
    assert_eq!(i16::from_le_bytes([pkt[1], pkt[2]]), 2);
    // Row: mask u8, object id, item id, T1 u8, count i64, type2 u8,
    // customType1 u8, then the equipped short.
    let mut at = 3;
    let mut seen = Vec::new();
    for _ in 0..2 {
        let oid = i32_at(&pkt, at + 1);
        let equipped = i16::from_le_bytes([pkt[at + 20], pkt[at + 21]]);
        seen.push((oid, equipped));
        // The fixed part of a row with no masked blocks.
        at += 1 + 4 + 4 + 1 + 8 + 1 + 1 + 2 + 8 + 1 + 1 + 4 + 4 + 1 + 2;
    }
    seen.sort_unstable();
    assert_eq!(seen, vec![(701, 1), (702, 0)]);
}

// ---------------------------------------------------------------------------
// PetSummonInfo
// ---------------------------------------------------------------------------

const PANTHER: i32 = 14799;

fn summon_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = crate::data::npc_data::default_template(PANTHER);
    t.type_name = "Servitor".into();
    t.name = "Panther".into();
    t.level = 20;
    t.base_hp_max = 400.0;
    t.base_mp_max = 200.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    (world, db, l)
}

/// `PetSummonInfo` divides the speeds by `getMovementSpeedMultiplier()` (the
/// live speed over the template base) and writes that multiplier, as
/// `SummonInfo` does: a hasted servitor's owner saw it at double speed with
/// its legs at the base cadence.
#[test]
fn pet_info_divides_speeds_by_the_live_move_multiplier() {
    let (mut world, _db, _l) = summon_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let summon =
        crate::game_loop::servitor::summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0)
            .expect("summoned");
    let expected = {
        let s = world.objects.get_component_mut::<Speeds>(&summon).unwrap();
        s.running = true;
        s.swimming = false;
        s.base_run_spd = 100.0;
        s.run_spd = 200.0;
        s.move_multiplier = 1.0;
        (s.client_speed_fields(), s.client_move_multiplier())
    };
    assert!((expected.1 - 2.0).abs() < 1e-9, "200 over a base of 100");
    let _ = drain(&mut rx);

    crate::game_loop::servitor::send_pet_info(
        &world,
        OWNER,
        summon,
        crate::game_loop::servitor::PetInfoKind::Default,
    );
    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PET_INFO)
        .expect("PetSummonInfo");
    // opcode, type u8, object id, npc id, x, y, z, heading, mAtkSpd, pAtkSpd.
    let speeds_at = 1 + 1 + 4 * 8;
    let run = i16::from_le_bytes([pkt[speeds_at], pkt[speeds_at + 1]]);
    assert_eq!(run, expected.0[0]);
    assert_eq!(
        run, 100,
        "the wire speed is the live one over the multiplier"
    );
    let mult_at = speeds_at + 2 * 8;
    let mult = f64::from_le_bytes(pkt[mult_at..mult_at + 8].try_into().unwrap());
    assert!((mult - 2.0).abs() < 1e-9, "multiplier {mult}");
}

// ---------------------------------------------------------------------------
// ExPCCafePointInfo on EnterWorld
// ---------------------------------------------------------------------------

fn pccafe_packets(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<Vec<u8>> {
    drain(rx)
        .into_iter()
        .filter(|p| ex_sub(p) == Some(server_packets::opcodes::EX_PCCAFE_POINT_INFO))
        .collect()
}

/// With `PcCafeEnabled`, `EnterWorld` shows the counter: the points held
/// (period 1), or the all-zero packet (period 0) for none.
#[test]
fn the_pc_cafe_counter_shows_on_entering_the_world() {
    let (mut world, _db, _l) = combat_test_world();
    world.cfg.premium.pc_cafe_enabled = true;
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _ = drain(&mut rx);

    crate::game_loop::character::pc_cafe::on_enter_world(&mut world, OWNER);
    let sent = pccafe_packets(&mut rx);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0], server_packets::ex_pccafe_point_info_empty());
    assert_eq!(sent[0][3..], [0u8; 18], "every field zero, period 0");

    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .pccafe_points = 50;
    crate::game_loop::character::pc_cafe::on_enter_world(&mut world, OWNER);
    let sent = pccafe_packets(&mut rx);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0], server_packets::ex_pccafe_point_info(50, 0, 1));
    assert_eq!(i32_at(&sent[0], 3), 50);
    assert_eq!(sent[0][11], 1, "period 1");
}

/// Off (this dist's setting), nothing is sent.
#[test]
fn the_pc_cafe_counter_stays_hidden_while_disabled() {
    let (mut world, _db, _l) = combat_test_world();
    world.cfg.premium.pc_cafe_enabled = false;
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _ = drain(&mut rx);
    crate::game_loop::character::pc_cafe::on_enter_world(&mut world, OWNER);
    assert!(pccafe_packets(&mut rx).is_empty());
}

// ---------------------------------------------------------------------------
// DlgAnswer
// ---------------------------------------------------------------------------

fn answer(world: &mut World, message_id: i32, yes: bool) {
    on_packet(
        world,
        CID,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(message_id, i32::from(yes), 0),
        ]
        .concat(),
    );
}

/// `MercTicket`'s `OnPlayerDlgAnswer` listener runs on every answer, ahead of
/// `DlgAnswer`'s own branches and without stopping them: answering any dialog
/// settles a pending placement, and the dialog's own branch still runs. The
/// port used to let the Summon Friend branch claim the answer first, leaving
/// the ticket pending.
#[test]
fn any_dialog_answer_settles_a_pending_mercenary_placement() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&OWNER).unwrap();
        p.pending_mercenary_ticket = Some(4321);
        p.summon_request = Some(crate::model::SummonRequest {
            summoner_object_id: 5555,
            x: 0,
            y: 0,
            z: 0,
        });
    }

    answer(
        &mut world,
        server_packets::sm_ids::C1_WISHES_TO_SUMMON_YOU_FROM_S2_DO_YOU_ACCEPT as i32,
        false,
    );
    let p = world.objects.get_component::<Player>(&OWNER).unwrap();
    assert_eq!(p.pending_mercenary_ticket, None, "the listener ran");
    assert!(p.summon_request.is_none(), "and so did the dialog's branch");
}

/// The zone save is Java's `S1_3` branch: an answer to any other dialog does
/// not consume it.
#[test]
fn a_zone_save_waits_for_its_own_dialog() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world.objects.add_components(
        &OWNER,
        ZoneBuilder {
            points: Vec::new(),
            save_pending: true,
        },
    );

    // `.offline`'s exit dialog, with offline trade off: no branch takes it.
    world.cfg.offline_trade.trade_enable = false;
    world.cfg.offline_trade.craft_enable = false;
    answer(
        &mut world,
        server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME as i32,
        false,
    );
    assert!(
        world
            .objects
            .get_component::<ZoneBuilder>(&OWNER)
            .unwrap()
            .save_pending,
        "another dialog's answer leaves the save pending"
    );

    answer(&mut world, server_packets::S1_3_MESSAGE_ID, false);
    assert!(
        !world
            .objects
            .get_component::<ZoneBuilder>(&OWNER)
            .unwrap()
            .save_pending,
        "its own dialog's answer takes it"
    );
}

fn enable_offline_with_a_store(world: &mut World) {
    let cfg = &mut world.cfg.offline_trade;
    cfg.trade_enable = true;
    cfg.craft_enable = true;
    cfg.mode_in_peace_zone = false;
    cfg.enable_offline_command = true;
    world.objects.add_components(
        &OWNER,
        crate::model::components::commerce::PrivateStore {
            items: Vec::new(),
            title: "shop".into(),
            packaged: false,
            locked: false,
        },
    );
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .store_type = 1;
}

/// `DlgAnswer`'s exit branch refuses `isInVehicle()` (a boat, airship or
/// shuttle) and `!canLogout()`: the port checked only the instance and the
/// attack stance, so a shop could go offline aboard a boat.
#[test]
fn the_offline_exit_is_refused_aboard_a_vehicle() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    enable_offline_with_a_store(&mut world);
    world.objects.add_components(
        &OWNER,
        crate::model::boat::InVehicle {
            boat_object_id: 77,
            seat_x: 0,
            seat_y: 0,
            seat_z: 0,
        },
    );

    answer(
        &mut world,
        server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME as i32,
        true,
    );
    assert!(world.clients.contains_key(&CID), "still connected");
    assert!(!world.offline_traders.contains_key(&OWNER));
}

/// The same gate's `canLogout()`: an open item window keeps the player in.
#[test]
fn the_offline_exit_is_refused_with_an_item_window_open() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    enable_offline_with_a_store(&mut world);
    assert!(crate::game_loop::net::can_logout(&world, OWNER));
    world.objects.add_components(
        &OWNER,
        crate::model::components::commerce::EnchantItemAttributeRequest {
            stone_oid: 0,
            processing: false,
        },
    );
    assert!(!crate::game_loop::net::can_logout(&world, OWNER));

    answer(
        &mut world,
        server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME as i32,
        true,
    );
    assert!(world.clients.contains_key(&CID), "still connected");
}

// ---------------------------------------------------------------------------
// MailType.PRIME_SHOP_GIFT
// ---------------------------------------------------------------------------

fn custom_row(items: &str) -> db::CustomMailRow {
    db::CustomMailRow {
        date: "2026-12-23 12:00:00".into(),
        receiver: OWNER,
        subject: "A gift".into(),
        message: "Enjoy.".into(),
        items: items.into(),
    }
}

/// `CustomMailManager` sends a row carrying items as `PRIME_SHOP_GIFT`
/// (ordinal 7), a system type: no sender name, and its attachments cannot be
/// sent back. One without items stays `REGULAR`.
#[test]
fn a_custom_mail_with_items_is_a_prime_shop_gift() {
    use crate::model::mail::MailType;
    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x4C10_0000..0x4C10_0100;
    let _rx = ingame_player(&mut world, CID, OWNER, 0, 0, 0);
    insert_adena_template(&mut world);

    crate::game_loop::mail::custom::apply_loaded(&mut world, vec![custom_row("57 1000")]);
    crate::game_loop::mail::custom::apply_loaded(&mut world, vec![custom_row("")]);

    let mut types: Vec<(bool, MailType)> = world
        .mail
        .messages
        .values()
        .map(|m| (m.has_attachments, m.mail_type))
        .collect();
    types.sort_by_key(|(a, _)| *a);
    assert_eq!(
        types,
        vec![(false, MailType::Regular), (true, MailType::PrimeShopGift)]
    );
    assert_eq!(MailType::PrimeShopGift.id(), 7);
    assert_eq!(MailType::from_id(7), MailType::PrimeShopGift);
    assert!(MailType::PrimeShopGift.is_system());
}
