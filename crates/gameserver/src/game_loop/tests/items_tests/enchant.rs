//! Enchanting: the scroll's success and failure, support items, the
//! random-range roll, cursed scrolls, the rate lists and the announce.

use super::*;

/// `RequestExAddEnchantScrollItem` — drop `scroll_oid` into the enchant window
/// against `target_oid`.
fn add_scroll_packet(scroll_oid: i32, target_oid: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(scroll_oid);
    w.write_i32(target_oid);
    ex_packet(
        cp::ex_opcodes::REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM,
        &w.into_bytes(),
    )
}

/// `RequestExTryToPutEnchantTargetItem` — name the item the scroll will hit.
fn put_target_packet(target_oid: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(target_oid);
    ex_packet(
        cp::ex_opcodes::REQUEST_EX_TRY_TO_PUT_ENCHANT_TARGET_ITEM,
        &w.into_bytes(),
    )
}

/// `RequestEnchantItem` — the button press itself. `support_oid` is 0 unless a
/// support item is sitting in the window.
fn do_enchant_packet(target_oid: i32, support_oid: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_ENCHANT_ITEM);
    w.write_i32(target_oid);
    w.write_i32(support_oid);
    w.into_bytes()
}

/// Everything a test does before pressing enchant: use the scroll to open the
/// window, drop the scroll in, then the target item.
fn arm_enchant(world: &mut World, scroll_oid: i32, target_oid: i32) {
    on_packet(world, 1, use_item_packet(scroll_oid));
    on_packet(world, 1, add_scroll_packet(scroll_oid, target_oid));
    on_packet(world, 1, put_target_packet(target_oid));
}

/// Full enchant flow with real data: use scroll → add scroll → put target →
/// enchant. Success bumps +1; a forced failure at +4 destroys the weapon and
/// returns crystals.
#[test]
fn enchant_scroll_success_and_failure() {
    use crate::model::components::commerce::EnchantRequest;
    use crate::model::inventory::Inventory;
    const DIST: &str = crate::data::DIST_GAME;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant = crate::data::EnchantData::load_from(DIST);
    world.id_pool = 0x4000_0000..0x4000_0200;

    // Scroll: Enchant Weapon (D-grade) 955; Bastard Sword 69 (D weapon, enchantable).
    let sword_cc = world.data.item_data.get(69).unwrap().crystal_count;
    let crystal_id = world
        .data
        .item_data
        .get(69)
        .unwrap()
        .crystal_type
        .crystal_item_id()
        .unwrap();

    let mut rx = ingame_player_access(&mut world, 1, 9800, 0);
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, 9800, 955, 5).unwrap();
    inventory::add_inventory_item(&mut world, 9800, 69, 1).unwrap();
    let scroll_oid = item_oid(&world, 9800, 955);
    let sword_oid = item_oid(&world, 9800, 69);

    // Use the scroll → opens the enchant request.
    on_packet(&mut world, 1, use_item_packet(scroll_oid));
    assert!(
        world.objects.has_component::<EnchantRequest>(&9800),
        "enchant window opened"
    );

    on_packet(&mut world, 1, add_scroll_packet(scroll_oid, sword_oid));
    on_packet(&mut world, 1, put_target_packet(sword_oid));

    // +0 weapon is a guaranteed (100%) success → +1. Pressed at once:
    // Essence's anti-autoenchant check is commented out.
    world.force_roll(0); // roll_f64 = 0.0 < 100
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    let level = |w: &World| enchant_level(w, 9800, sword_oid);
    assert_eq!(level(&world), Some(1), "success: +0 → +1");
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9800)
            .unwrap()
            .count_of(955),
        4,
        "one scroll consumed"
    );

    // Bump to +4 (70% group chance), then force a failing roll (90%) →
    // weapon destroyed, crystals returned.
    world
        .objects
        .get_component_mut::<Inventory>(&9800)
        .unwrap()
        .set_item_enchant(sword_oid, 4);
    on_packet(&mut world, 1, add_scroll_packet(scroll_oid, sword_oid));
    on_packet(&mut world, 1, put_target_packet(sword_oid));
    drain(&mut rx);
    world.force_roll(900_000); // roll_f64 = 90.0 > 70 → fail
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    let inv = world.objects.get_component::<Inventory>(&9800).unwrap();
    assert_eq!(inv.count_of(69), 0, "failed enchant destroyed the sword");
    // `getCrystalCount(4)` for a D weapon: 1170 + 90 * (2 * 4 - 3), less half
    // the base count.
    assert_eq!(sword_cc, 1170);
    assert_eq!(
        inv.count_of(crystal_id),
        1170 + 450 - 585,
        "crystals of the +4 sword returned on break"
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_HAVE_OBTAINED_S1_X_S2
    ));
    assert_eq!(inv.count_of(955), 3, "second scroll consumed");
}

/// Enchant with a support item: its +20 bonus rate flips a roll that would miss
/// the bare 70% group chance at +4, and the support is consumed. Essence's
/// EnchantItemData.xml ships no `<support>`, so the definition is inserted on
/// the real weapon support stone 93368 (`ENCHT_ATTR_INC_PROP_ENCHT_WP`).
#[test]
fn enchant_support_item_bonus_and_consume() {
    use crate::model::inventory::Inventory;
    const SUPPORT: i32 = 93368;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant = crate::data::EnchantData::load_from(crate::data::DIST_GAME);
    world
        .data
        .enchant
        .insert_support_for_test(crate::data::enchant_data::EnchantSupport {
            id: SUPPORT,
            target_grade: crate::data::item_data::kinds::CrystalType::D,
            min_enchant: 4,
            max_enchant: 9,
            bonus_rate: 20.0,
            random_min: 1,
            random_max: 1,
            random_chance: 50,
        });
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, 9850, 0);
    drain(&mut rx);

    // Bastard Sword 69 (D weapon), Enchant Weapon D scroll 955, and the
    // support (+20 bonus, valid at +4..9).
    inventory::add_inventory_item(&mut world, 9850, 955, 1).unwrap();
    inventory::add_inventory_item(&mut world, 9850, 69, 1).unwrap();
    inventory::add_inventory_item(&mut world, 9850, SUPPORT, 1).unwrap();
    let (scroll, sword, support) = (
        item_oid(&world, 9850, 955),
        item_oid(&world, 9850, 69),
        item_oid(&world, 9850, SUPPORT),
    );
    // The support requires the target already at +4.
    world
        .objects
        .get_component_mut::<Inventory>(&9850)
        .unwrap()
        .set_item_enchant(sword, 4);

    arm_enchant(&mut world, scroll, sword);
    // Support: body is (supportObjId, enchantObjId).
    let put_support = {
        let mut w = PacketWriter::new();
        w.write_i32(support);
        w.write_i32(sword);
        w.into_bytes()
    };
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::REQUEST_EX_TRY_TO_PUT_ENCHANT_SUPPORT_ITEM,
            &put_support,
        ),
    );
    let put_out = drain(&mut rx);
    assert!(
        put_out.iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_ENCHANT_SUPPORT_ITEM_RESULT
        )),
        "support accepted"
    );

    // Roll 80%: the bare 70 would fail, but +20 support → 90 succeeds.
    world.force_roll(800_000);
    on_packet(&mut world, 1, do_enchant_packet(sword, support));

    let inv = world.objects.get_component::<Inventory>(&9850).unwrap();
    let level = inv.by_object_id(sword).unwrap().enchant_level;
    // Kept from Java: a support success adds its own step (1) and then the
    // `else` branch's extra level, so +4 lands on +6.
    assert_eq!(level, 6, "support bonus carried the +4 → +6 enchant");
    assert_eq!(inv.count_of(SUPPORT), 0, "support consumed");
    assert_eq!(inv.count_of(955), 0, "scroll consumed");
}

/// The dist's items and enchant data, and an online player holding `items`.
fn enchant_world(player: i32, items: &[(i32, i64)]) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant = crate::data::EnchantData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4100_0000..0x4100_0200;
    let mut rx = ingame_player_access(&mut world, 1, player, 0);
    for &(item_id, count) in items {
        inventory::add_inventory_item(&mut world, player, item_id, count).unwrap();
    }
    drain(&mut rx);
    (world, rx)
}

fn set_level(world: &mut World, player: i32, item_oid: i32, level: i32) {
    world
        .objects
        .get_component_mut::<crate::model::inventory::Inventory>(&player)
        .unwrap()
        .set_item_enchant(item_oid, level);
}

/// The ints of an `EX` packet's body, after the opcode and sub-opcode.
fn ex_ints(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect()
}

/// `randomEnchantMin`/`Max`/`Chance` on the **scroll**: with
/// `randomEnchantChance` percent the step is rolled over the inclusive range,
/// otherwise it is the minimum.
///
/// Driven with 33808 "Giant's Scroll: Enchant Weapon (B-grade)" — `min 1 max 3
/// chance 10`.
#[test]
fn a_scroll_with_a_random_range_rolls_its_enchant_step() {
    const SCROLL: i32 = 33808;
    const SWORD: i32 = 78; // Great Sword — B-grade weapon
    const PLAYER: i32 = 9801;
    let (mut world, _rx) = enchant_world(PLAYER, &[(SCROLL, 5), (SWORD, 1)]);

    let tpl = world.data.enchant.scroll(SCROLL).expect("33808 loaded");
    assert_eq!(
        (tpl.random_min, tpl.random_max, tpl.random_chance),
        (1, 3, 10)
    );

    let scroll_oid = item_oid(&world, PLAYER, SCROLL);
    let sword_oid = item_oid(&world, PLAYER, SWORD);
    let level = |w: &World| enchant_level(w, PLAYER, sword_oid).unwrap();
    let enchant = |world: &mut World| {
        arm_enchant(world, scroll_oid, sword_oid);
        on_packet(world, 1, do_enchant_packet(sword_oid, 0));
    };

    // Roll order: the success check, `Rnd.get(1, 100)` against the chance,
    // then the range.
    world.force_roll(0); // success
    world.force_roll(8); // 9 < 10: the range
    world.force_roll(2); // index 2 → step 3
    enchant(&mut world);
    assert_eq!(level(&world), 3, "the top of the range is +3");

    world.force_roll(0); // success
    world.force_roll(9); // 10 >= 10: the minimum, no range roll
    enchant(&mut world);
    assert_eq!(
        level(&world),
        4,
        "outside the chance the step is the minimum"
    );
    assert_eq!(world.forced_rolls_len(), 0);
}

/// A cursed scroll's success takes a level off (95704 "Cursed Scroll: Enchant
/// D-grade Weapon", `safeEnchant 16`, so it always succeeds below +16).
#[test]
fn a_cursed_scroll_success_takes_a_level_off() {
    const CURSED: i32 = 95704;
    const PLAYER: i32 = 9802;
    let (mut world, mut rx) = enchant_world(PLAYER, &[(CURSED, 1), (69, 1)]);
    let scroll_oid = item_oid(&world, PLAYER, CURSED);
    let sword_oid = item_oid(&world, PLAYER, 69);
    set_level(&mut world, PLAYER, sword_oid, 5);

    arm_enchant(&mut world, scroll_oid, sword_oid);
    drain(&mut rx);
    world.force_roll(500_000);
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));

    assert_eq!(enchant_level(&world, PLAYER, sword_oid), Some(4));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::THE_ENCHANT_VALUE_IS_DECREASED_BY_1
    ));
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::ENCHANT_RESULT
                && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == 0)
    );
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&PLAYER)
            .unwrap()
            .count_of(CURSED),
        0,
        "the scroll is spent"
    );
}

/// The target window answers with both rate lists (one opcode, two layouts),
/// and the `ENCHANT_RATE` stat shows in them and lifts the real roll.
#[test]
fn the_target_window_sends_the_rates_and_the_enchant_rate_stat_counts() {
    use crate::model::stats::Stat;
    const PLAYER: i32 = 9803;
    let (mut world, mut rx) = enchant_world(PLAYER, &[(955, 2), (69, 1)]);
    let scroll_oid = item_oid(&world, PLAYER, 955);
    let sword_oid = item_oid(&world, PLAYER, 69);
    set_level(&mut world, PLAYER, sword_oid, 4);
    set_add_modifier(&mut world, PLAYER, Stat::EnchantRate, 5.0);

    arm_enchant(&mut world, scroll_oid, sword_oid);
    let lists: Vec<Vec<i32>> = drain(&mut rx)
        .iter()
        .filter(|p| {
            is_ex(
                p,
                server_packets::opcodes::EX_CHANGED_ENCHANT_TARGET_ITEM_PROB_LIST,
            )
        })
        .map(|p| ex_ints(p))
        .collect();
    // +4 D weapon: 70%. `ChangedEnchantTargetItemProbabilityList` scales the
    // base by the 5% stat (7000 * 500 / 10000);
    // `ExChangedEnchantTargetItemProbList` adds the stat instead.
    assert_eq!(
        lists,
        vec![
            vec![1, sword_oid, 7350, 7000, 0, 350, 0],
            vec![1, sword_oid, 7500, 7000, 0, 500],
        ]
    );

    // A roll of 72 misses 70 but lands under 75.
    world.force_roll(720_000);
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    assert_eq!(enchant_level(&world, PLAYER, sword_oid), Some(5));
}

/// A target the scroll can't take is refused, but the window stays: the
/// target clears and the scroll is handed back to the client.
#[test]
fn an_unfit_target_is_refused_and_the_window_stays() {
    use crate::model::components::commerce::EnchantRequest;
    const PLAYER: i32 = 9804;
    // A D-grade scroll on a B-grade sword.
    let (mut world, mut rx) = enchant_world(PLAYER, &[(955, 1), (78, 1)]);
    let scroll_oid = item_oid(&world, PLAYER, 955);
    let sword_oid = item_oid(&world, PLAYER, 78);

    arm_enchant(&mut world, scroll_oid, sword_oid);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::DOES_NOT_FIT_STRENGTHENING_CONDITIONS_OF_THE_SCROLL
    ));
    assert!(out.iter().any(|p| is_ex(
        p,
        server_packets::opcodes::EX_PUT_ENCHANT_SCROLL_ITEM_RESULT
    ) && ex_ints(p) == vec![1]));
    let q = world
        .objects
        .get_component::<EnchantRequest>(&PLAYER)
        .expect("the request stays");
    assert_eq!((q.scroll_oid, q.item_oid), (scroll_oid, 0));
}

/// A success within the announce range (weapons +7..=30) is broadcast,
/// announced server-wide and fireworked.
#[test]
fn an_announced_success_is_broadcast_and_fireworked() {
    const PLAYER: i32 = 9806;
    let (mut world, mut rx) = enchant_world(PLAYER, &[(955, 2), (69, 1)]);
    let scroll_oid = item_oid(&world, PLAYER, 955);
    let sword_oid = item_oid(&world, PLAYER, 69);

    // +5 → +6 is below the range.
    set_level(&mut world, PLAYER, sword_oid, 5);
    arm_enchant(&mut world, scroll_oid, sword_oid);
    drain(&mut rx);
    world.force_roll(0);
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    assert_eq!(enchant_level(&world, PLAYER, sword_oid), Some(6));
    assert!(!has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::C1_HAS_ENCHANTED_S3_UP_TO_S2
    ));

    // +6 → +7 is in it.
    arm_enchant(&mut world, scroll_oid, sword_oid);
    drain(&mut rx);
    world.force_roll(0);
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    assert_eq!(enchant_level(&world, PLAYER, sword_oid), Some(7));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::C1_HAS_ENCHANTED_S3_UP_TO_S2
    ));
    let announce = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_ITEM_ANNOUNCE))
        .expect("ExItemAnnounce");
    assert_eq!(announce[3], server_packets::ITEM_ANNOUNCE_ENCHANT);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE
                && i32::from_le_bytes([p[13], p[14], p[15], p[16]]) == 5965)
    );
}

/// Cancel answers with an error result and drops the request; a player in a
/// private store can't enchant, and spends nothing trying.
#[test]
fn cancel_and_the_store_mode_refusal() {
    use crate::model::components::commerce::EnchantRequest;
    const PLAYER: i32 = 9807;
    let (mut world, mut rx) = enchant_world(PLAYER, &[(955, 1), (69, 1)]);
    let scroll_oid = item_oid(&world, PLAYER, 955);
    let sword_oid = item_oid(&world, PLAYER, 69);

    arm_enchant(&mut world, scroll_oid, sword_oid);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_EX_CANCEL_ENCHANT_ITEM, &[]),
    );
    assert!(!world.objects.has_component::<EnchantRequest>(&PLAYER));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ENCHANT_RESULT
                && i32::from_le_bytes([p[1], p[2], p[3], p[4]]) == 2)
    );

    arm_enchant(&mut world, scroll_oid, sword_oid);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    drain(&mut rx);
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    ));
    assert!(!world.objects.has_component::<EnchantRequest>(&PLAYER));
    assert_eq!(enchant_level(&world, PLAYER, sword_oid), Some(0));
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&PLAYER)
            .unwrap()
            .count_of(955),
        1
    );
}

const RARE_SCROLL: i32 = 94383; // Scroll: Enchant Rare Accessories
const CORE_RING: i32 = 6662; // challenge group 1

/// `ExRequestSetEnchantChallengePoint`.
fn set_challenge_packet(option: i32, use_ticket: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(option);
    w.write_u8(use_ticket as u8);
    ex_packet(
        cp::ex_opcodes::EX_SET_ENCHANT_CHALLENGE_POINT,
        &w.into_bytes(),
    )
}

fn challenge_world(
    player: i32,
    ring_level: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, i32, i32) {
    let (mut world, rx) = enchant_world(player, &[(RARE_SCROLL, 3), (CORE_RING, 1)]);
    world.data.enchant_challenge =
        crate::data::enchant_challenge_data::EnchantChallengeData::load_from(
            crate::data::DIST_GAME,
            &world.data.item_data,
        );
    let scroll_oid = item_oid(&world, player, RARE_SCROLL);
    let ring_oid = item_oid(&world, player, CORE_RING);
    set_level(&mut world, player, ring_oid, ring_level);
    (world, rx, scroll_oid, ring_oid)
}

fn challenge(world: &World, player: i32) -> crate::model::components::player::ChallengePoints {
    world
        .objects
        .get_component::<crate::model::components::player::ChallengePoints>(&player)
        .unwrap()
        .clone()
}

fn give_points(world: &mut World, player: i32, group: i32, points: i32) {
    world
        .objects
        .get_component_mut::<crate::model::components::player::ChallengePoints>(&player)
        .unwrap()
        .points
        .insert(group, points);
}

/// The `ResetEnchantItemFailRewardInfo` ints, or `None` if none was sent.
fn fail_reward_info(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    item: i32,
) -> Option<Vec<i32>> {
    let mut w = PacketWriter::new();
    w.write_i32(item);
    on_packet(
        world,
        1,
        ex_packet(
            cp::ex_opcodes::EX_REQ_ENCHANT_FAIL_REWARD_INFO,
            &w.into_bytes(),
        ),
    );
    drain(rx)
        .iter()
        .find(|p| {
            is_ex(
                p,
                server_packets::opcodes::EX_RES_ENCHANT_ITEM_FAIL_REWARD_INFO,
            )
        })
        .map(|p| ex_ints(p))
}

/// A destroyed Ring of Core at +4 earns group 1 its 4 points. Java's
/// `handleFailure` then reports them to the failure preview as the
/// **group** (it sets `_nowGroup` twice), once.
#[test]
fn a_destroyed_item_earns_its_group_challenge_points() {
    const PLAYER: i32 = 9810;
    let (mut world, mut rx, scroll_oid, ring_oid) = challenge_world(PLAYER, 4);
    inventory::add_inventory_item(&mut world, PLAYER, CORE_RING, 1).unwrap();
    let second_ring = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .find(|it| it.item_id == CORE_RING && it.object_id != ring_oid)
        .unwrap()
        .object_id;

    arm_enchant(&mut world, scroll_oid, ring_oid);
    drain(&mut rx);
    // An ungraded ring leaves nothing on a failure.
    assert_eq!(
        fail_reward_info(&mut world, &mut rx, ring_oid),
        Some(vec![ring_oid, 0, 0, 0])
    );

    world.force_roll(900_000); // 90 > 20: destroyed
    on_packet(&mut world, 1, do_enchant_packet(ring_oid, 0));
    assert_eq!(challenge(&world, PLAYER).points.get(&1), Some(&4));
    // `BlackCouponManager.createNewRecord`: kept for the next save.
    let record = world.black_coupon.to_store.last().expect("recorded").row;
    assert_eq!(
        (record.owner_id, record.item_id, record.enchant_level),
        (PLAYER, CORE_RING, 4)
    );
    let info = drain(&mut rx)
        .into_iter()
        .rfind(|p| is_ex(p, server_packets::opcodes::EX_ENCHANT_CHALLENGE_POINT_INFO))
        .expect("ExEnchantChallengePointInfo");
    assert_eq!(ex_ints(&info), vec![1, 1, 4, 0, 0, 0, 0, 0, 0]);

    arm_enchant(&mut world, scroll_oid, second_ring);
    drain(&mut rx);
    assert_eq!(
        fail_reward_info(&mut world, &mut rx, second_ring),
        Some(vec![second_ring, 4, 0, 0]),
        "the points come back as the group"
    );
    assert_eq!(
        fail_reward_info(&mut world, &mut rx, second_ring),
        Some(vec![second_ring, 0, 0, 0]),
        "and are read once"
    );
}

/// Buying the protect option takes its fee and arms it; the failure it saves
/// keeps the level and spends the recharge. With no recharge left, the ticket
/// is refused.
#[test]
fn a_bought_protect_option_saves_a_failure_and_spends_its_recharge() {
    const PLAYER: i32 = 9811;
    let (mut world, mut rx, scroll_oid, ring_oid) = challenge_world(PLAYER, 3);
    give_points(&mut world, PLAYER, 1, 150);
    arm_enchant(&mut world, scroll_oid, ring_oid);
    drain(&mut rx);

    on_packet(&mut world, 1, set_challenge_packet(5, false));
    let out = drain(&mut rx);
    assert!(
        out.iter().any(
            |p| is_ex(p, server_packets::opcodes::EX_SET_ENCHANT_CHALLENGE_POINT) && p[3] == 1
        )
    );
    let cp = challenge(&world, PLAYER);
    assert_eq!(cp.points.get(&1), Some(&50), "150 less the 100 fee");
    assert_eq!((cp.recharges_of(1, 5), cp.pending), (1, (1, 5)));

    world.force_roll(900_000); // 90 > 30: a failure
    world.force_roll(10); // 10 < 30: protected
    on_packet(&mut world, 1, do_enchant_packet(ring_oid, 0));
    assert_eq!(
        enchant_level(&world, PLAYER, ring_oid),
        Some(3),
        "the level is kept"
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::ENCHANT_FAILED_THE_ENCHANT_SKILL_FOR_THE_CORRESPONDING_ITEM_WILL_BE_EXACTLY_RETAINED
    ));
    let cp = challenge(&world, PLAYER);
    assert_eq!((cp.recharges_of(1, 5), cp.pending), (0, (-1, -1)));

    on_packet(&mut world, 1, set_challenge_packet(5, true));
    assert!(
        drain(&mut rx)
            .iter()
            .any(
                |p| is_ex(p, server_packets::opcodes::EX_SET_ENCHANT_CHALLENGE_POINT) && p[3] == 0
            )
    );
}

/// The reset option (100% for group 1 up to +3) keeps a failed ring at 0.
#[test]
fn a_reset_option_keeps_the_item_at_zero() {
    const PLAYER: i32 = 9812;
    let (mut world, mut rx, scroll_oid, ring_oid) = challenge_world(PLAYER, 2);
    give_points(&mut world, PLAYER, 1, 30);
    arm_enchant(&mut world, scroll_oid, ring_oid);
    on_packet(&mut world, 1, set_challenge_packet(3, false));
    assert_eq!(challenge(&world, PLAYER).points.get(&1), Some(&0));
    drain(&mut rx);

    world.force_roll(900_000); // 90 > 40: a failure
    world.force_roll(99); // under 100
    on_packet(&mut world, 1, do_enchant_packet(ring_oid, 0));
    assert_eq!(
        enchant_level(&world, PLAYER, ring_oid),
        Some(0),
        "kept, at 0"
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THE_BLESSED_ENCHANT_FAILED_THE_ENCHANT_VALUE_OF_THE_ITEM_BECAME_0
    ));
}

/// A chance option shows in the rates when set, and putting the target
/// again shows it once more and disarms it, so it never reaches the roll.
/// Reset and cancel disarm too.
#[test]
fn a_chance_option_shows_in_the_rates_and_is_disarmed_by_the_target_window() {
    const PLAYER: i32 = 9813;
    let (mut world, mut rx, scroll_oid, ring_oid) = challenge_world(PLAYER, 1);
    give_points(&mut world, PLAYER, 1, 150);
    let rates = |rx: &mut UnboundedReceiver<bytes::Bytes>| -> Vec<Vec<i32>> {
        drain(rx)
            .iter()
            .filter(|p| {
                is_ex(
                    p,
                    server_packets::opcodes::EX_CHANGED_ENCHANT_TARGET_ITEM_PROB_LIST,
                )
            })
            .map(|p| ex_ints(p))
            .filter(|ints| ints.len() == 6)
            .collect()
    };
    arm_enchant(&mut world, scroll_oid, ring_oid);
    drain(&mut rx);

    // Option 1: +8% at +1..+2 on the 50% of a +1 ring.
    on_packet(&mut world, 1, set_challenge_packet(1, false));
    assert_eq!(rates(&mut rx), vec![vec![1, ring_oid, 5800, 5000, 800, 0]]);
    assert_eq!(challenge(&world, PLAYER).pending, (1, 1));

    on_packet(&mut world, 1, put_target_packet(ring_oid));
    assert_eq!(rates(&mut rx), vec![vec![1, ring_oid, 5800, 5000, 800, 0]]);
    assert_eq!(challenge(&world, PLAYER).pending, (-1, -1), "disarmed");

    on_packet(&mut world, 1, set_challenge_packet(1, true));
    assert_eq!(
        challenge(&world, PLAYER).pending,
        (1, 1),
        "armed from the recharge"
    );
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_RESET_ENCHANT_CHALLENGE_POINT, &[0]),
    );
    assert_eq!(challenge(&world, PLAYER).pending, (-1, -1));
    assert_eq!(rates(&mut rx), vec![vec![1, ring_oid, 5000, 5000, 0, 0]]);

    on_packet(&mut world, 1, set_challenge_packet(1, true));
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_EX_CANCEL_ENCHANT_ITEM, &[]),
    );
    assert_eq!(challenge(&world, PLAYER).pending, (-1, -1));
}

// ---------------------------------------------------------------------------
// Item handlers restored with row 6 (`Book`, `RollingDice`, `PetFood`)
// ---------------------------------------------------------------------------

/// `ChallengePointsCoupon`: the +50 rare-accessory coupon adds 50 to group 1
/// and is spent; one that would reach the 150 cap exactly is refused
/// (`canAddPoints` is strict) and kept.
#[test]
fn a_challenge_points_coupon_adds_to_its_group_under_the_cap() {
    const COUPON: i32 = 97125;
    let (mut world, mut rx, ..) = challenge_world(3001, 0);
    inventory::add_inventory_item(&mut world, 3001, COUPON, 2).unwrap();
    let coupon = item_oid(&world, 3001, COUPON);
    drain(&mut rx);

    items::use_equipable_item(&mut world, 1, 3001, coupon);
    assert_eq!(challenge(&world, 3001).points.get(&1), Some(&50));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes(p[1..3].try_into().unwrap())
                    == server_packets::opcodes::EX_ENCHANT_CHALLENGE_POINT_INFO)
    );

    give_points(&mut world, 3001, 1, 100);
    items::use_equipable_item(&mut world, 1, 3001, coupon);
    assert_eq!(challenge(&world, 3001).points.get(&1), Some(&100));
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&3001)
            .unwrap()
            .count_of(COUPON),
        1,
        "the refused coupon stays"
    );
}
