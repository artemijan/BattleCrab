//! The VIP tiers (`VipManager`, `Player.updateVipPoints`).

use super::*;
use crate::game_loop::character::vip;
use crate::model::components::skills::OptionSkills;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const ME: i32 = 5601;
/// 2026-11-03 10:00:05 UTC.
const NOW: i64 = 1_793_700_005_000;
const DAY_MS: i64 = 24 * 3_600_000;
const L_COIN: i32 = 91663;

fn vip_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.cfg.vip = crate::config::VipSystemConfig {
        enabled: true,
        prime_affect: true,
        l_shop_affect: true,
        max_tier: 7,
    };
    world.id_pool = 0x5100_0000..0x5100_4000;
    let rx = ingame_player(&mut world, 1, ME, 78000, 148000, -3500);
    (world, rx)
}

fn points(world: &World) -> i64 {
    vip::points_of(world, ME)
}

fn expiration(world: &World) -> i64 {
    crate::game_loop::helpers::account_var_int(world, ME, vip::VIP_EXPIRATION, 0i64)
}

fn set_points(world: &mut World, points: i64) {
    crate::game_loop::helpers::set_account_var_int(world, ME, vip::VIP_POINTS, points);
}

fn has_skill(world: &World, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<OptionSkills>(&ME)
        .is_some_and(|o| o.0.contains_key(&skill_id))
}

/// `ReceiveVipInfo`: tier, points, duration, next, depreciated, tier,
/// required.
fn info(pkt: &[u8]) -> (u8, i64, i32, i64, i64, u8, i64) {
    let long = |at: usize| i64::from_le_bytes(pkt[at..at + 8].try_into().unwrap());
    (
        pkt[3],
        long(4),
        i32::from_le_bytes(pkt[12..16].try_into().unwrap()),
        long(16),
        long(24),
        pkt[32],
        long(33),
    )
}

#[test]
fn the_tiers_load_from_the_xml() {
    let data = &dist::game_data_owned().vip;
    assert_eq!(data.len(), 11);
    let zero = data.get(0).unwrap();
    assert_eq!(
        (zero.points_required, zero.skill_id),
        (0, 0),
        "the xsd's default"
    );
    let one = data.get(1).unwrap();
    assert_eq!(
        (one.points_required, one.points_depreciated, one.skill_id),
        (300, 300, 55024)
    );
    assert_eq!(data.skill_id(10), 59725);
}

#[test]
fn the_points_set_the_tier_up_to_the_max() {
    let (mut world, _rx) = vip_world();
    let tier = |world: &mut World, p: i64| {
        set_points(world, p);
        vip::tier_from_account_vars(
            world,
            &world
                .objects
                .get_component::<crate::model::components::player::AccountVariables>(&ME)
                .unwrap()
                .clone(),
        )
    };
    assert_eq!(tier(&mut world, 0), 0);
    assert_eq!(tier(&mut world, 299), 0);
    assert_eq!(tier(&mut world, 300), 1);
    assert_eq!(tier(&mut world, 39_999), 6);
    assert_eq!(tier(&mut world, 40_000), 7);
    assert_eq!(tier(&mut world, 500_000), 7, "MaxVipLevel");
    world.cfg.vip.max_tier = 10;
    assert_eq!(tier(&mut world, 120_000), 10);
    world.cfg.vip.enabled = false;
    assert_eq!(tier(&mut world, 120_000), 0);
}

#[test]
fn reaching_a_tier_gives_its_skill_for_thirty_days() {
    let (mut world, mut rx) = vip_world();
    drain(&mut rx);
    vip::update_points_at(&mut world, ME, 300, NOW);
    assert_eq!(points(&world), 300);
    assert_eq!(vip::tier_of(&world, ME), 1);
    assert_eq!(expiration(&world), NOW + 30 * DAY_MS);
    assert!(has_skill(&world, 55024));
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_VIP_INFO).expect("vip info");
    assert_eq!(
        info(&pkt),
        (1, 300, 30 * 24 * 3600, 1000, 300, 1, 300),
        "tier, points, duration, next, depreciated, tier, required"
    );

    // Tier 2 swaps the skill.
    vip::update_points_at(&mut world, ME, 700, NOW);
    assert_eq!(vip::tier_of(&world, ME), 2);
    assert!(has_skill(&world, 55025));
    assert!(!has_skill(&world, 55024));

    // Points within a tier change nothing else.
    vip::update_points_at(&mut world, ME, 5, NOW + DAY_MS);
    assert_eq!((points(&world), vip::tier_of(&world, ME)), (1005, 2));
    assert_eq!(expiration(&world), NOW + 30 * DAY_MS);
}

#[test]
fn a_drop_keeps_the_old_skill_and_a_drop_to_zero_clears_the_expiry() {
    let (mut world, _rx) = vip_world();
    vip::update_points_at(&mut world, ME, 1000, NOW);
    assert_eq!(vip::tier_of(&world, ME), 2);
    // A jump of two: tier 1's skill was never held, nothing to remove.
    assert!(has_skill(&world, 55025));

    vip::update_points_at(&mut world, ME, -100, NOW + DAY_MS);
    assert_eq!(vip::tier_of(&world, ME), 1);
    assert!(has_skill(&world, 55024));
    assert!(has_skill(&world, 55025), "Java removes only the tier below");
    assert_eq!(
        expiration(&world),
        NOW + 31 * DAY_MS,
        "renewed on a drop too"
    );

    vip::update_points_at(&mut world, ME, -900, NOW + DAY_MS);
    assert_eq!(vip::tier_of(&world, ME), 0);
    assert_eq!(expiration(&world), 0);
    assert!(has_skill(&world, 55024), "nothing is removed at 0");
}

#[test]
fn vip_off_makes_the_gain_scroll_do_nothing() {
    let (mut world, mut rx) = vip_world();
    world.cfg.vip = Default::default();
    world.data.vip = Default::default();
    let scroll = world.data.skill_data.get(56096, 1).cloned().unwrap();
    drain(&mut rx);
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &scroll);
    assert_eq!(points(&world), 0, "Java throws before the write");
    assert!(find_ex_opcode(&mut rx, opcodes::EX_VIP_INFO).is_none());
}

#[test]
fn the_gain_scroll_adds_its_points() {
    let (mut world, _rx) = vip_world();
    let scroll = world.data.skill_data.get(56097, 1).cloned().unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &scroll);
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &scroll);
    assert_eq!(points(&world), 546);
    assert_eq!(vip::tier_of(&world, ME), 1);
}

#[test]
fn enter_world_at_tier_zero_sends_the_info_and_no_gift() {
    let (mut world, mut rx) = vip_world();
    drain(&mut rx);
    vip::on_enter_world_at(&mut world, ME, NOW);
    let out = drain(&mut rx);
    let info_at = out.iter().position(|p| is_ex(p, opcodes::EX_VIP_INFO));
    let icon_at = out
        .iter()
        .position(|p| is_ex(p, opcodes::EX_BR_EXIST_NEW_PRODUCT_ACK));
    assert!(info_at.unwrap() < icon_at.unwrap());
    assert_eq!(&out[icon_at.unwrap()][3..5], &[0, 0]);
}

#[test]
fn enter_world_with_a_tier_gives_the_skill_and_the_gift_mark() {
    let (mut world, mut rx) = vip_world();
    set_points(&mut world, 2000);
    crate::game_loop::helpers::set_account_var_int(
        &mut world,
        ME,
        vip::VIP_EXPIRATION,
        NOW + DAY_MS,
    );
    drain(&mut rx);
    vip::on_enter_world_at(&mut world, ME, NOW);
    assert_eq!(vip::tier_of(&world, ME), 3);
    assert!(has_skill(&world, 55026));
    let out = drain(&mut rx);
    let icon = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_BR_EXIST_NEW_PRODUCT_ACK))
        .unwrap();
    assert_eq!(&icon[3..5], &[1, 0], "the gift is not taken");

    // The gift taken: no mark.
    crate::game_loop::helpers::set_account_var_int(&mut world, ME, vip::VIP_ITEM_BOUGHT, 1);
    drain(&mut rx);
    vip::on_enter_world_at(&mut world, ME, NOW);
    let out = drain(&mut rx);
    let icon = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_BR_EXIST_NEW_PRODUCT_ACK))
        .unwrap();
    assert_eq!(&icon[3..5], &[0, 0]);
}

#[test]
fn an_expired_tier_loses_its_points_at_enter_world() {
    let (mut world, _rx) = vip_world();
    // Tier 3, expired: 660 lost leaves 1340, tier 2, renewed.
    set_points(&mut world, 2000);
    crate::game_loop::helpers::set_account_var_int(&mut world, ME, vip::VIP_EXPIRATION, NOW - 1);
    vip::on_enter_world_at(&mut world, ME, NOW);
    assert_eq!(points(&world), 1340);
    assert_eq!(vip::tier_of(&world, ME), 2);
    assert_eq!(expiration(&world), NOW + 30 * DAY_MS);
    assert!(has_skill(&world, 55025));
    // The expiry check runs before the skill is given: tier 3's never was.
    assert!(!has_skill(&world, 55026));
}

#[test]
fn the_daily_reset_clears_the_gift_and_checks_the_expiry() {
    let (mut world, _rx) = vip_world();
    vip::update_points_at(&mut world, ME, 300, NOW);
    crate::game_loop::helpers::set_account_var_int(&mut world, ME, vip::VIP_ITEM_BOUGHT, 1);

    // Not expired yet: the points stay.
    vip::on_daily_reset_at(&mut world, NOW + DAY_MS);
    assert_eq!(points(&world), 300);
    assert_eq!(
        crate::game_loop::helpers::account_var_int(&world, ME, vip::VIP_ITEM_BOUGHT, 0i64),
        0
    );

    // Expired: tier 1 loses its 300.
    vip::on_daily_reset_at(&mut world, NOW + 31 * DAY_MS);
    assert_eq!(points(&world), 0);
    assert_eq!(vip::tier_of(&world, ME), 0);
    // The drop to 0 zeroed the expiry, then the check renewed it.
    assert_eq!(expiration(&world), NOW + 61 * DAY_MS);
}

#[test]
fn world_chat_shows_no_points_below_tier_one() {
    let (mut world, _rx) = vip_world();
    world.cfg.general.world_chat_min_level = 1;
    world.cfg.general.world_chat_points_per_day = 10;
    assert_eq!(
        crate::game_loop::social::chat::world_chat_points_left(&world, ME),
        0
    );
    vip::update_points_at(&mut world, ME, 300, NOW);
    assert_eq!(
        crate::game_loop::social::chat::world_chat_points_left(&world, ME),
        10
    );
}

#[test]
fn the_limit_shop_adds_points_per_ingredient() {
    let (mut world, mut rx) = vip_world();
    set_level(&mut world, ME, 40);
    // Product 13: one L-coin ingredient; two bought add 2.
    give_item(&mut world, ME, 0x7300_0001, L_COIN, 50);
    crate::game_loop::commerce::limit_shop::handle_buy(&mut world, 1, &{
        let mut body = vec![3u8];
        body.extend(13i32.to_le_bytes());
        body.extend(2i32.to_le_bytes());
        body
    });
    assert_eq!(points(&world), 2);

    // A named choice: four alternatives in one slot and the essence. The
    // slot pays once, so 2 for one craft.
    world.tick += 10;
    give_item(&mut world, ME, 0x7300_0002, 57, 1_200_000_000);
    give_item(&mut world, ME, 0x7300_0003, 98136, 3);
    give_item(&mut world, ME, 0x7300_0004, 103875, 1);
    let body: Vec<u8> = [6736, 1, 0, 0, 0x7300_0004, 0, 0, 0, 0]
        .into_iter()
        .flat_map(i32::to_le_bytes)
        .collect();
    drain(&mut rx);
    crate::game_loop::commerce::limit_shop::handle_craft(&mut world, 1, &body);
    assert_eq!(points(&world), 4);

    // Without LShopAffectPoints, none.
    world.tick += 10;
    world.cfg.vip.l_shop_affect = false;
    crate::game_loop::commerce::limit_shop::handle_buy(&mut world, 1, &{
        let mut body = vec![3u8];
        body.extend(13i32.to_le_bytes());
        body.extend(1i32.to_le_bytes());
        body
    });
    assert_eq!(points(&world), 4);
}

#[test]
fn the_requests_answer_with_the_info_and_the_short_counts() {
    let (mut world, mut rx) = vip_world();
    vip::update_points_at(&mut world, ME, 300, NOW);
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_VIP_INFO, &[]));
    assert!(find_ex_opcode(&mut rx, opcodes::EX_VIP_INFO).is_some());

    give_item(&mut world, ME, 0x7300_0001, 57, 70_000);
    give_item(&mut world, ME, 0x7300_0002, L_COIN, 12);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_LUCKY_GAME_INFO, &[]),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_LUCKY_GAME_INFO).expect("lucky game info");
    assert_eq!(pkt[3], 1);
    assert_eq!(
        i16::from_le_bytes([pkt[4], pkt[5]]),
        70_000u32 as i16,
        "cut to a short"
    );
    assert_eq!(i16::from_le_bytes([pkt[6], pkt[7]]), 12);

    // With VIP off, Java's info packet is empty: nothing goes.
    world.cfg.vip.enabled = false;
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_VIP_INFO, &[]));
    assert!(find_ex_opcode(&mut rx, opcodes::EX_VIP_INFO).is_none());
}
