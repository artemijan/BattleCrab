//! Bow / crossbow attacks (G20): ammunition, MP upkeep and the reload delay.

use super::*;

use data::item_data::kinds::{CrystalType, EtcItemType, ItemKind, WeaponType};
use data::item_data::template::ItemTemplate;
use data::model::components::combat::RangedReload;
use data::model::inventory::{Inventory, PaperdollSlot};

const ARCHER: i32 = 2001;
const CID: u32 = 1;
const BOW_ID: i32 = 8100;
const ARROW_ID: i32 = 8101;
const WRONG_GRADE_ARROW: i32 = 8102;
const INFINITE_ARROW_ID: i32 = 8103;

/// An archer with a no-grade bow and `arrows` of `arrow_id`, a monster 300
/// away and the queue read. All the ammunition kinds are registered.
fn archer(arrows: i64, arrow_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    let mut bow = gear(BOW_ID, ItemKind::Weapon, data::item_data::SLOT_LR_HAND);
    bow.mp_consume = 1;
    world.data.item_data.insert_for_test(bow);
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW_ID, WeaponType::Bow);
    let arrow = |item_id| ItemTemplate {
        is_stackable: true,
        etc_item_type: EtcItemType::Arrow,
        ..gear(item_id, ItemKind::Etc, data::item_data::SLOT_L_HAND)
    };
    for template in [
        arrow(ARROW_ID),
        ItemTemplate {
            crystal_type: CrystalType::B,
            ..arrow(WRONG_GRADE_ARROW)
        },
        ItemTemplate {
            is_infinite: true,
            ..arrow(INFINITE_ARROW_ID)
        },
    ] {
        world.data.item_data.insert_for_test(template);
    }
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, arrows, arrow_id);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);
    (world, out)
}

/// Equip the bow and give `arrows` of `arrow_id`.
fn arm_archer(world: &mut World, arrows: i64, arrow_id: i32) {
    const BOW_OID: i32 = 0x5000_0000;
    give_item(world, ARCHER, BOW_OID, BOW_ID, 1);
    // Disjoint-field split, the same one the equip paths use.
    let (data, objects) = (&world.data, &mut world.objects);
    if let Some(inv) = objects.get_component_mut::<Inventory>(&ARCHER) {
        inv.equip_item(
            &data.item_data,
            BOW_OID,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    if arrows > 0 {
        give_item(world, ARCHER, BOW_OID + 1, arrow_id, arrows);
    }
}

fn shoot(world: &mut World, target: i32) {
    combat::do_auto_attack(world, ARCHER, target);
}

// ---------------------------------------------------------------------------

/// A bow shot auto-equips a matching arrow, spends one and costs MP. The
/// client is told the stack shrank (Java's per-shot `InventoryUpdate` from
/// `updateItemCountNoDbUpdate`), or the quiver counts down only when something
/// else happens to resend the item list.
#[test]
fn a_bow_shot_spends_an_arrow_and_mp_and_tells_the_client() {
    let (mut world, mut out) = archer(10, ARROW_ID);
    let mp_before = mp_of(&world, ARCHER);

    shoot(&mut world, NPC_OID);

    assert_eq!(item_count(&world, ARCHER, ARROW_ID), 9, "one arrow spent");
    assert!(mp_of(&world, ARCHER) < mp_before, "the shot cost MP");
    // `checkAndEquipAmmunition`.
    let lhand = world.bag(ARCHER).paperdoll_item_id(PaperdollSlot::LHand);
    assert_eq!(lhand, ARROW_ID, "arrows are equipped in the left hand");
    assert!(
        has_opcode(
            &drain(&mut out),
            0x21, // InventoryUpdate
        ),
        "an InventoryUpdate follows the shot"
    );
}

/// Firing arms a reload delay, and a second shot inside it is refused (the
/// arrow is not spent twice).
#[test]
fn reload_delay_blocks_the_next_shot() {
    let (mut world, _out) = archer(10, ARROW_ID);

    shoot(&mut world, NPC_OID);
    assert_eq!(item_count(&world, ARCHER, ARROW_ID), 9);
    let ready_at = world.comp::<RangedReload>(ARCHER).ready_at_tick;
    assert!(ready_at > world.tick, "the reload delay is in the future");

    // Immediately again: refused, no arrow spent.
    shoot(&mut world, NPC_OID);
    assert_eq!(
        item_count(&world, ARCHER, ARROW_ID),
        9,
        "no second arrow while reloading"
    );

    // Past the delay it fires again.
    world.tick = ready_at + 1;
    shoot(&mut world, NPC_OID);
    assert_eq!(
        item_count(&world, ARCHER, ARROW_ID),
        8,
        "fires again once reloaded"
    );
}

/// A shot that cannot be made spends no ammunition, says why and gives up the
/// attack unless only MP is short (Java re-thinks that one a second later).
/// Arrows of another grade are no arrows (`findArrowForBow`'s crystal test).
#[test]
fn a_refused_shot_says_why_and_spends_nothing() {
    use server_packets::sm_ids::{NOT_ENOUGH_MP, YOU_HAVE_RUN_OUT_OF_ARROWS};
    for (case, arrows, arrow_id, mp, why, keeps_attacking) in [
        (
            "no arrows",
            0,
            ARROW_ID,
            50.0,
            YOU_HAVE_RUN_OUT_OF_ARROWS,
            false,
        ),
        (
            "B-grade arrows for a no-grade bow",
            10,
            WRONG_GRADE_ARROW,
            50.0,
            YOU_HAVE_RUN_OUT_OF_ARROWS,
            false,
        ),
        ("no MP", 10, ARROW_ID, 0.0, NOT_ENOUGH_MP, true),
    ] {
        let (mut world, mut out) = archer(arrows, arrow_id);
        world.vitals_mut(ARCHER).cur_mp = mp;
        world.objects.add_components(
            &ARCHER,
            Intent(data::model::PlayerIntent::Attack {
                target_object_id: NPC_OID,
            }),
        );

        shoot(&mut world, NPC_OID);

        assert_eq!(item_count(&world, ARCHER, arrow_id), arrows, "{case}");
        assert!(has_sm(&drain(&mut out), why), "{case}: the player is told");
        assert_eq!(
            world.objects.has_component::<Intent>(&ARCHER),
            keeps_attacking,
            "{case}: the attack intention"
        );
    }
}

/// The match is on `getCrystalTypePlus()`: an S84 bow shoots S-grade arrows,
/// the only S ammunition there is.
#[test]
fn a_top_grade_bow_takes_its_base_grade_arrows() {
    let (mut world, _out) = archer(10, ARROW_ID);
    for (item_id, grade) in [(BOW_ID, CrystalType::S84), (ARROW_ID, CrystalType::S)] {
        let mut template = world.data.item_data.get(item_id).unwrap().clone();
        template.crystal_type = grade;
        world.data.item_data.insert_for_test(template);
    }
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW_ID, WeaponType::Bow);

    shoot(&mut world, NPC_OID);

    assert_eq!(
        item_count(&world, ARCHER, ARROW_ID),
        9,
        "an S arrow was spent"
    );
}

/// A melee weapon is untouched by any of this — no ammunition, no reload.
#[test]
fn melee_attacks_are_unaffected() {
    let (mut world, ..) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);

    // Unarmed (no bow equipped) — the ranged gate must not engage.
    shoot(&mut world, NPC_OID);
    assert!(
        !world.objects.has_component::<RangedReload>(&ARCHER),
        "a melee swing arms no reload delay"
    );
}

/// **An infinite quiver is never spent.** Java `reduceArrowCount` returns
/// before the decrement on `getEtcItem().isInfinite()`. This dist ships 14 such
/// items (arrows 32249-32255, bolts 32256-32262); the port had no `is_infinite`
/// at all, so every shot ate one.
#[test]
fn an_infinite_quiver_is_never_consumed() {
    let (mut world, _out) = archer(1, INFINITE_ARROW_ID);

    for _ in 0..3 {
        shoot(&mut world, NPC_OID);
        world.objects.remove_component::<RangedReload>(&ARCHER);
    }

    assert_eq!(
        item_count(&world, ARCHER, INFINITE_ARROW_ID),
        1,
        "the quiver still holds its single infinite entry"
    );
    assert!(
        world
            .objects
            .get_component::<Inventory>(&ARCHER)
            .is_some_and(|inv| inv.paperdoll_object_id(PaperdollSlot::LHand) != 0),
        "and stays equipped"
    );
}

/// The **last** arrow frees the left hand: Java's `left == 0` branch destroys
/// the stack, and `Inventory.removeItem` unequips the empty quiver.
#[test]
fn the_last_arrow_unequips_the_empty_quiver() {
    let (mut world, mut out) = archer(1, ARROW_ID);

    shoot(&mut world, NPC_OID);

    assert_eq!(
        item_count(&world, ARCHER, ARROW_ID),
        0,
        "the last arrow is spent"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&ARCHER)
            .map(|inv| inv.paperdoll_object_id(PaperdollSlot::LHand)),
        Some(0),
        "the empty quiver left the left hand"
    );
    // Freeing the slot is not enough, and asserting only that proves nothing:
    // a bare `remove_item` clears the paperdoll too. What separates Java's
    // destroy branch is that the client is *told* — `ExUserInfoEquipSlot`
    // (0xFE:0x156) is the only packet carrying paperdoll ids, so without it the
    // archer keeps rendering a quiver they no longer own.
    let pkts = drain(&mut out);
    assert!(
        pkts.iter().any(|p| is_ex(p, 0x156)),
        "the emptied left hand is pushed to the client"
    );
}

/// **A bow swings on Java's `154` weapon mod, a bare hand on `77`** — the term
/// `calcAutoAttackDamage` picks from `weapon.getItemType().isRanged()`, and
/// the one the port had been leaving at the melee value. The formula itself is
/// pinned in the parity sweep; this is its wiring to a real swing.
#[test]
fn a_bow_hits_for_twice_the_melee_coefficient() {
    /// The damage of one swing that hits, without a crit or a random spread.
    fn swing(world: &mut World) -> f64 {
        // Equipping recomputes the stats, so they are set before each swing.
        pin_swing_damage(world, ARCHER);
        world.comp_mut::<CombatStats>(ARCHER).p_atk = 1000.0;
        let before = hp(world, NPC_OID);
        // Under the 980 a hit is capped at, over any crit rate.
        world.force_rolls([700; 10]);
        shoot(world, NPC_OID);
        world.clear_forced_rolls();
        // The swing lands on the scheduled `AttackHit`, not on the call.
        for _ in 0..60 {
            advance_ticks(world, 1);
            if hp(world, NPC_OID) < before {
                break;
            }
        }
        before - hp(world, NPC_OID)
    }

    let (mut world, _out) = archer(10, ARROW_ID);
    let v = world.vitals_mut(NPC_OID);
    v.max_hp = 1_000_000;
    v.cur_hp = 1_000_000.0;
    // A struck monster thinks in the blow; it only takes hits here.
    world
        .objects
        .add_components(&NPC_OID, model::components::combat::CoreAiDisabled);

    let ranged = swing(&mut world);
    // Let the reload and the swing itself lapse, then put the bow away.
    advance_ticks(&mut world, 200);
    let bow = world.bag(ARCHER).paperdoll_object_id(PaperdollSlot::RHand);
    world.bag_mut(ARCHER).unequip_item(bow);
    let melee = swing(&mut world);

    assert!(melee > 1.0, "the swing landed");
    // Damage is cut to a whole number, so twice it may be one short.
    assert!(
        (0.0..=1.0).contains(&(ranged - 2.0 * melee)),
        "154 against 77: {ranged} and {melee}"
    );
}

/// `NOT_ENOUGH_MP` re-thinks after Java's 1000 ms, so the attack loop sends the
/// message once per second rather than every tick.
#[test]
fn not_enough_mp_is_not_repeated_every_tick() {
    let (mut world, mut out) = archer(10, ARROW_ID);
    // The bow's reach, which the intent loop reads (the test template has
    // no weapon range of its own).
    world.comp_mut::<CombatStats>(ARCHER).atk_range = 500;
    world.vitals_mut(ARCHER).cur_mp = 0.0;
    handle_action(&mut world, CID, &action_body(NPC_OID, 0));
    drain(&mut out);

    handle_attack_request(&mut world, CID, &attack_request_body(NPC_OID));
    advance_world(&mut world, 5);
    let refusals = drain(&mut out)
        .iter()
        .filter(|p| sysmsg_id(p) == Some(server_packets::sm_ids::NOT_ENOUGH_MP))
        .count();
    assert_eq!(refusals, 1, "one refusal in half a second");
}

/// `onHitTimeNotDual`: an arrow whose target has gone out of sight by the
/// time it lands does nothing — the shooter is told it missed.
#[test]
fn an_arrow_into_a_wall_misses() {
    let (mut world, mut out) = archer(10, ARROW_ID);
    install_wall_region(&mut world);
    set_position(&mut world, ARCHER, (8, 8, 0));
    set_position(&mut world, NPC_OID, (328, 8, 0));
    let before = hp(&world, NPC_OID);
    drain(&mut out);

    combat::handle_attack_hit(&mut world, ARCHER, NPC_OID, 50, false, false, 0);
    assert_eq!(hp(&world, NPC_OID), before, "nothing lands");
    assert!(has_sm(
        &drain(&mut out),
        server_packets::sm_ids::YOU_HAVE_MISSED
    ));
}
