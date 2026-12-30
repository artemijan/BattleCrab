//! Enchanting: the scroll's success and failure, support items, the
//! random-range roll, and the punishment for pressing too fast.

use super::*;
use data::EnchantData;
use data::enchant_data::{EnchantScroll, TargetGates};
use data::item_data::kinds::{CrystalType, EtcItemType, ItemHandler, ItemKind};
use data::item_data::template::ItemTemplate;

/// A D-grade sword worth [`BLADE_CRYSTALS`] crystals.
const BLADE: i32 = 50001;
const BLADE_CRYSTALS: i32 = 101;
/// A plain scroll for D weapons: a step of one, no bonus.
const SCROLL: i32 = 50002;
/// The same, but a success adds 1 to 3.
const STEP_SCROLL: i32 = 50003;
/// Adds 20% to a D weapon's chance, from +3 on.
const SUPPORT: i32 = 50004;

/// Weapons are sure up to +2 and stand at 40% from +3.
const GROUPS: &str = r#"<list>
    <enchantRateGroup name="FIGHTER_WEAPON_GROUP">
        <current enchant="0-2" chance="100" />
        <current enchant="3-9" chance="40" />
    </enchantRateGroup>
    <enchantScrollGroup id="0">
        <enchantRate group="FIGHTER_WEAPON_GROUP"><item slot="rhand" /></enchantRate>
    </enchantScrollGroup>
</list>"#;
const SCROLLS: &str = r#"<list>
    <enchant id="50002" targetGrade="D" />
    <enchant id="50003" targetGrade="D" randomEnchantMin="1" randomEnchantMax="3" />
    <support id="50004" targetGrade="D" minEnchant="3" maxEnchant="9" bonusRate="20" />
</list>"#;

/// `player` in game, with the sword, the scrolls and the support registered.
fn enchant_world(player: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.enchant = with_datapack_files(
        &[
            (data::enchant_data::GROUPS_FILE, GROUPS),
            (data::enchant_data::ITEMS_FILE, SCROLLS),
        ],
        EnchantData::load_from,
    )
    .into();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let items = &mut world.data.item_data;
    items.insert_for_test(ItemTemplate {
        item_id: BLADE,
        kind: ItemKind::Weapon,
        type2: data::item_data::TYPE2_WEAPON,
        body_part: data::item_data::SLOT_R_HAND,
        crystal_type: CrystalType::D,
        crystal_count: BLADE_CRYSTALS,
        enchant_enabled: true,
        ..ItemTemplate::for_test()
    });
    let crystals = CrystalType::D.crystal_item_id().unwrap();
    for (item_id, etc_item_type, handler) in [
        (SCROLL, EtcItemType::EnchtWp, ItemHandler::EnchantScrolls),
        (
            STEP_SCROLL,
            EtcItemType::EnchtWp,
            ItemHandler::EnchantScrolls,
        ),
        (
            SUPPORT,
            EtcItemType::EnchtAttrIncPropEnchtWp,
            ItemHandler::None,
        ),
        (crystals, EtcItemType::Other, ItemHandler::None),
    ] {
        items.insert_for_test(ItemTemplate {
            item_id,
            type2: data::item_data::TYPE2_OTHER,
            is_stackable: true,
            etc_item_type,
            handler,
            ..ItemTemplate::for_test()
        });
    }
    let mut rx = ingame_player_access(&mut world, 1, player, 0);
    drain(&mut rx);
    (world, rx)
}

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
    ex_packet(
        cp::ex_opcodes::REQUEST_EX_TRY_TO_PUT_ENCHANT_TARGET_ITEM,
        &int_body(target_oid),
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

/// The full flow: use scroll → add scroll → put target → enchant. Success bumps
/// +1; a failure at +4 destroys the weapon and returns crystals.
#[test]
fn enchant_scroll_success_and_failure() {
    use data::model::components::commerce::EnchantRequest;
    const PLAYER: i32 = 9800;
    let (mut world, _rx) = enchant_world(PLAYER);
    inventory::add_inventory_item(&mut world, PLAYER, SCROLL, 5).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, BLADE, 1).unwrap();
    let scroll_oid = item_oid(&world, PLAYER, SCROLL);
    let sword_oid = item_oid(&world, PLAYER, BLADE);

    // Use the scroll → opens the enchant request.
    on_packet(&mut world, 1, use_item_packet(scroll_oid));
    assert!(
        world.objects.has_component::<EnchantRequest>(&PLAYER),
        "enchant window opened"
    );

    on_packet(&mut world, 1, add_scroll_packet(scroll_oid, sword_oid));
    on_packet(&mut world, 1, put_target_packet(sword_oid));

    // Java's anti-autoenchant guard punishes an Enchant pressed within 2 s of
    // the last window interaction, so the window has to age before the press.
    world.tick += 20;
    world.force_roll(999_999); // 99.9999 < 100
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    assert_eq!(
        enchant_level(&world, PLAYER, sword_oid),
        Some(1),
        "success: +0 → +1"
    );
    assert_eq!(item_count(&world, PLAYER, SCROLL), 4, "one scroll consumed");

    // At +4 the chance is 40%, so a roll of 50% fails → weapon destroyed,
    // crystals returned.
    world.bag_mut(PLAYER).set_item_enchant(sword_oid, 4);
    on_packet(&mut world, 1, add_scroll_packet(scroll_oid, sword_oid));
    on_packet(&mut world, 1, put_target_packet(sword_oid));
    world.tick += 20;
    world.force_rolls([500_000, 999_999]); // the enchant, then `tryLuck`
    on_packet(&mut world, 1, do_enchant_packet(sword_oid, 0));
    assert_eq!(
        item_count(&world, PLAYER, BLADE),
        0,
        "failed enchant destroyed the sword"
    );
    // `item.getCrystalCount()` counts the enchant — a D weapon's +4 adds
    // 90 × (2 × 4 − 3) — less half the bare count, rounded up.
    assert_eq!(
        item_count(&world, PLAYER, CrystalType::D.crystal_item_id().unwrap()),
        i64::from(BLADE_CRYSTALS + 90 * 5 - 51),
        "crystals returned on break"
    );
    assert_eq!(
        item_count(&world, PLAYER, SCROLL),
        3,
        "second scroll consumed"
    );
}

/// Enchant with a support item: its +20 bonus rate flips a roll that would miss
/// the bare 40% group chance at +3, and the support is consumed.
#[test]
fn enchant_support_item_bonus_and_consume() {
    let (mut world, mut rx) = enchant_world(9850);
    for item_id in [SCROLL, BLADE, SUPPORT] {
        inventory::add_inventory_item(&mut world, 9850, item_id, 1).unwrap();
    }
    let (scroll, sword, support) = (
        item_oid(&world, 9850, SCROLL),
        item_oid(&world, 9850, BLADE),
        item_oid(&world, 9850, SUPPORT),
    );
    // The support requires the target already at +3.
    world.bag_mut(9850).set_item_enchant(sword, 3);

    arm_enchant(&mut world, scroll, sword);
    // Support: body is (supportObjId, enchantObjId).
    let put_support = {
        let mut w = PacketWriter::new();
        w.write_i32(support);
        w.write_i32(sword);
        w.into_bytes()
    };
    drain(&mut rx);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_EX_TRY_TO_PUT_ENCHANT_SUPPORT_ITEM,
        &put_support,
    );
    let put_out = drain(&mut rx);
    assert!(
        put_out.iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_ENCHANT_SUPPORT_ITEM_RESULT
        )),
        "support accepted"
    );

    // Roll 50%: the bare 40% would fail, the support's 60% succeeds.
    // Age the window past Java's 2 s anti-autoenchant guard first.
    world.tick += 20;
    world.force_rolls([500_000, 999_999]); // the enchant; `tryLuck` if it fails
    on_packet(&mut world, 1, do_enchant_packet(sword, support));

    assert_eq!(
        enchant_level(&world, 9850, sword),
        Some(4),
        "support bonus carried the +3 → +4 enchant"
    );
    assert_eq!(item_count(&world, 9850, SUPPORT), 0, "support consumed");
    assert_eq!(item_count(&world, 9850, SCROLL), 0, "scroll consumed");
}

/// `randomEnchantMin`/`Max` on the **scroll** — the success step is a roll over
/// an inclusive range, not a flat `+1`.
///
/// Java `RequestEnchantItem`'s SUCCESS arm is
/// `Rnd.get(randomEnchantMin, randomEnchantMax)` capped at `maxEnchant`. The
/// port had this on the support side only and hard-coded the scroll side to
/// `+1`, which is correct for every scroll that omits the attributes (Java
/// defaults min to 1 and max to min) and wrong for those that carry them.
#[test]
fn a_scroll_with_a_random_range_rolls_its_enchant_step() {
    const PLAYER: i32 = 9801;
    let (mut world, _rx) = enchant_world(PLAYER);
    inventory::add_inventory_item(&mut world, PLAYER, STEP_SCROLL, 5).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, BLADE, 1).unwrap();
    let scroll_oid = item_oid(&world, PLAYER, STEP_SCROLL);
    let sword_oid = item_oid(&world, PLAYER, BLADE);
    let level = |w: &World| enchant_level(w, PLAYER, sword_oid).unwrap();

    let arm = |world: &mut World| arm_enchant(world, scroll_oid, sword_oid);
    let do_enchant = |world: &mut World| on_packet(world, 1, do_enchant_packet(sword_oid, 0));

    // Roll order per attempt: the success check (`roll_f64`) consumes one
    // forced value, then the step roll consumes the next. `roll(3)` returns an
    // index in 0..3, so the step is `min + index`.
    arm(&mut world);
    // Java's anti-autoenchant guard punishes an Enchant pressed within 2 s of
    // the last window interaction, so the window has to age before the press.
    world.tick += 20;
    world.force_roll(0); // success
    world.force_roll(2); // index 2 → step 1 + 2 = 3
    do_enchant(&mut world);
    assert_eq!(level(&world), 3, "the top of the range is +3, not +1");

    arm(&mut world);
    world.tick += 20;
    world.force_roll(0); // success
    world.force_roll(0); // index 0 → step 1
    do_enchant(&mut world);
    assert_eq!(level(&world), 4, "the bottom of the range is +1");

    assert_eq!(
        item_count(&world, PLAYER, STEP_SCROLL),
        3,
        "one scroll per attempt"
    );
}

/// Java's anti-autoenchant guard: pressing Enchant within 2 s of the last
/// window interaction is treated as a bot — punished, and the attempt consumes
/// nothing.
///
/// The heuristic is coarse and deliberately so: `RequestEnchantItem` compares
/// against `AbstractRequest._timestamp`, which the four `RequestEx*Enchant*`
/// packets stamp on their success path, so it measures "time since the player
/// last touched the window" rather than anything about the enchant itself.
#[test]
fn pressing_enchant_within_two_seconds_is_punished_and_costs_nothing() {
    use data::model::components::commerce::EnchantRequest;
    const PLAYER: i32 = 9805;
    let (mut world, mut rx) = enchant_world(PLAYER);
    // Start well clear of tick 0 so "stamped at tick 0" and "never stamped"
    // cannot be confused — the bug this test caught in the first place.
    world.tick = 500;
    inventory::add_inventory_item(&mut world, PLAYER, SCROLL, 3).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, BLADE, 1).unwrap();
    let scroll_oid = item_oid(&world, PLAYER, SCROLL);
    let sword_oid = item_oid(&world, PLAYER, BLADE);
    let level = |w: &World| enchant_level(w, PLAYER, sword_oid).unwrap();
    let scrolls_left = |w: &World| item_count(w, PLAYER, SCROLL);

    let arm = |world: &mut World| arm_enchant(world, scroll_oid, sword_oid);
    let press = |world: &mut World| on_packet(world, 1, do_enchant_packet(sword_oid, 0));

    // Straight from arming the window to pressing Enchant: 0 ticks elapsed.
    arm(&mut world);
    drain(&mut rx);
    world.force_roll(0); // would be a guaranteed success
    press(&mut world);

    assert_eq!(level(&world), 0, "the enchant never happened");
    assert_eq!(scrolls_left(&world), 3, "and cost no scroll");
    assert!(
        !world.objects.has_component::<EnchantRequest>(&PLAYER),
        "Java drops the request on this branch, unlike a plain validation error"
    );
    assert!(
        !drain(&mut rx).is_empty(),
        "the punishment's warning line goes out"
    );
    // The forced roll was never reached — the guard returns before the roll.
    assert_eq!(
        world.forced_rolls_len(),
        1,
        "the guard bails before the success roll is drawn"
    );
    world.clear_forced_rolls();

    // One tick short of the window is still a bot. This is what pins the
    // threshold at 2 s rather than "some delay": with only the 0-tick and
    // 20-tick cases below, a guard that fired at 100 ms would pass too.
    arm(&mut world);
    world.tick += 19;
    press(&mut world);
    assert_eq!(level(&world), 0, "19 ticks (1.9 s) is inside the window");
    assert_eq!(scrolls_left(&world), 3, "still no scroll spent");

    // Wait the window out and the identical sequence succeeds, which is what
    // makes the assertions above about the guard rather than about the setup.
    arm(&mut world);
    world.tick += 20;
    world.force_roll(0);
    press(&mut world);
    assert_eq!(level(&world), 1, "past the 2 s window it enchants normally");
    assert_eq!(scrolls_left(&world), 2, "and now a scroll is consumed");
}

fn weapon(enchant_limit: i32) -> ItemTemplate {
    ItemTemplate {
        item_id: 91720,
        kind: ItemKind::Weapon,
        type2: data::item_data::TYPE2_WEAPON,
        crystal_type: CrystalType::A,
        enchant_enabled: true,
        enchant_limit,
        ..Default::default()
    }
}

fn scroll() -> EnchantScroll {
    EnchantScroll {
        id: 729,
        target_grade: CrystalType::A,
        min_enchant: 0,
        max_enchant: 127,
        safe_enchant: 0,
        bonus_rate: 0.0,
        scroll_group_id: 0,
        random_min: 1,
        random_max: 1,
        item_ids: Default::default(),
    }
}

/// `AbstractEnchantItem.isValid` refuses an item at its template enchant
/// limit whatever `DisableOverEnchanting` says; the port had gated it on the
/// config.
#[test]
fn an_item_at_its_enchant_limit_is_never_valid() {
    let data = EnchantData::empty();
    let gates = TargetGates::default();
    assert!(data.is_target_valid(&scroll(), true, &weapon(10), 9, gates));
    assert!(!data.is_target_valid(&scroll(), true, &weapon(10), 10, gates));
    assert!(data.is_target_valid(&scroll(), true, &weapon(0), 10, gates));
}

/// `EnchantScroll.addItem(id, altScrollGroupId)`: a whitelisted item reads its
/// own scroll group when the row names one.
#[test]
fn a_whitelisted_item_reads_its_alternative_scroll_group() {
    let mut s = scroll();
    s.scroll_group_id = 3;
    s.item_ids.insert(1, 7);
    s.item_ids.insert(2, 3);
    assert_eq!(s.scroll_group_for(1), 7);
    assert_eq!(s.scroll_group_for(2), 3);
    assert_eq!(s.scroll_group_for(99), 3);
}
