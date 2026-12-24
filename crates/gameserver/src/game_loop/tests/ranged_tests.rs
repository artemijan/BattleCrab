//! Bow / crossbow attacks (G20): ammunition, MP upkeep and the reload delay.

use super::*;

use crate::data::item_data::kinds::{CrystalType, EtcItemType, ItemKind, WeaponType};
use crate::data::item_data::template::ItemTemplate;
use crate::model::components::combat::RangedReload;
use crate::model::inventory::{Inventory, PaperdollSlot};

const ARCHER: i32 = 2001;
const CID: u32 = 1;
const BOW_ID: i32 = 8100;
const ARROW_ID: i32 = 8101;
const WRONG_GRADE_ARROW: i32 = 8102;
const INFINITE_ARROW_ID: i32 = 8103;

fn template(item_id: i32, name: &str, kind: ItemKind, body_part: i64) -> ItemTemplate {
    ItemTemplate {
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        commission_item_type: crate::data::item_data::kinds::COMMISSION_OTHER_ITEM,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        elementable: false,
        attributes: Default::default(),
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: crate::data::item_data::kinds::ActionType::Other,
        item_id,
        name: name.into(),
        kind,
        crystal_type: CrystalType::None,
        blessed: false,
        is_dragon_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        reduced_soulshot: 0,
        reduced_soulshot_chance: 0,
        body_part,
        weight: 0,
        is_stackable: kind == ItemKind::Etc,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: crate::data::item_data::kinds::ItemHandler::None,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: Default::default(),
        is_appearanceable: false,
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        is_magic_weapon: false,
        is_force_equip: false,
    }
}

/// A world with a bow (mp_consume 1, no grade) and matching arrows registered.
fn bow_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();

    let mut bow = template(
        BOW_ID,
        "Test Bow",
        ItemKind::Weapon,
        crate::data::item_data::SLOT_LR_HAND,
    );
    bow.mp_consume = 1;
    world.data.item_data.insert_for_test(bow);
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW_ID, WeaponType::Bow);

    let mut arrow = template(
        ARROW_ID,
        "Test Arrow",
        ItemKind::Etc,
        crate::data::item_data::SLOT_L_HAND,
    );
    arrow.etc_item_type = EtcItemType::Arrow;
    world.data.item_data.insert_for_test(arrow);

    // Same kind, *different* grade — must not be picked up for a no-grade bow.
    let mut wrong = template(
        WRONG_GRADE_ARROW,
        "B-grade Arrow",
        ItemKind::Etc,
        crate::data::item_data::SLOT_L_HAND,
    );
    wrong.etc_item_type = EtcItemType::Arrow;
    wrong.crystal_type = CrystalType::B;
    world.data.item_data.insert_for_test(wrong);

    // An infinite quiver (the dist ships 14: arrows 32249-32255, bolts
    // 32256-32262), which must never be spent.
    let mut endless = template(
        INFINITE_ARROW_ID,
        "Infinite Test Quiver",
        ItemKind::Etc,
        crate::data::item_data::SLOT_L_HAND,
    );
    endless.etc_item_type = EtcItemType::Arrow;
    endless.is_infinite = true;
    world.data.item_data.insert_for_test(endless);

    (world, db, l)
}

/// Equip the bow and give `arrows` of `arrow_id`.
fn arm_archer(world: &mut World, arrows: i64, arrow_id: i32) {
    let bow_obj = give(world, ARCHER, BOW_ID, 1);
    // Disjoint-field split, the same one the equip paths use.
    let (data, objects) = (&world.data, &mut world.objects);
    if let Some(inv) = objects.get_component_mut::<Inventory>(&ARCHER) {
        inv.equip_item(
            &data.item_data,
            bow_obj,
            crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    if arrows > 0 {
        give(world, ARCHER, arrow_id, arrows);
    }
}

/// Add an item straight to the inventory with an explicit object id —
/// `cast_test_world` seeds no id pool, so `inventory::add_inventory_item` would bail
/// on `alloc_object_id`.
fn give(world: &mut World, oid: i32, item_id: i32, count: i64) -> i32 {
    let obj_id = 0x5000_0000 + item_id;
    let World { objects, data, .. } = world;
    objects
        .get_component_mut::<Inventory>(&oid)
        .expect("player has an inventory")
        .add_item(&data.item_data, obj_id, item_id, count);
    obj_id
}

fn arrow_count(world: &World, arrow_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&ARCHER)
        .map(|i| i.count_of(arrow_id))
        .unwrap_or(0)
}

fn shoot(world: &mut World, target: i32) {
    combat::do_auto_attack(world, ARCHER, target);
}

// ---------------------------------------------------------------------------

/// A bow shot auto-equips a matching arrow, spends one, and costs MP —
/// **the G20 gate line "a bow attack consumes an arrow"**.
#[test]
fn bow_shot_consumes_an_arrow_and_mp() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    let mp_before = pvit(&world, ARCHER).cur_mp;
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    assert_eq!(arrow_count(&world, ARROW_ID), 9, "one arrow spent");
    assert!(pvit(&world, ARCHER).cur_mp < mp_before, "the shot cost MP");
    // The arrow was auto-equipped into the left hand (checkAndEquipAmmunition).
    let lhand = world
        .objects
        .get_component::<Inventory>(&ARCHER)
        .unwrap()
        .paperdoll_item_id(PaperdollSlot::LHand);
    assert_eq!(lhand, ARROW_ID, "arrows are equipped in the left hand");
}

/// Firing arms a reload delay, and a second shot inside it is refused (the
/// arrow is not spent twice).
#[test]
fn reload_delay_blocks_the_next_shot() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);
    assert_eq!(arrow_count(&world, ARROW_ID), 9);
    let ready_at = world
        .objects
        .get_component::<RangedReload>(&ARCHER)
        .expect("reload armed")
        .ready_at_tick;
    assert!(ready_at > world.tick, "the reload delay is in the future");

    // Immediately again: refused, no arrow spent.
    shoot(&mut world, NPC_OID);
    assert_eq!(
        arrow_count(&world, ARROW_ID),
        9,
        "no second arrow while reloading"
    );

    // Past the delay it fires again.
    world.tick = ready_at + 1;
    shoot(&mut world, NPC_OID);
    assert_eq!(
        arrow_count(&world, ARROW_ID),
        8,
        "fires again once reloaded"
    );
}

/// With no arrows the shot is refused with "You have run out of arrows" and the
/// attack intention is dropped.
#[test]
fn out_of_arrows_cancels_the_attack() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 0, ARROW_ID); // bow, no ammunition
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    let pkts = drain(&mut out);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_HAVE_RUN_OUT_OF_ARROWS),
        "the player is told they are out of arrows"
    );
    assert!(
        !world.objects.has_component::<Intent>(&ARCHER),
        "the attack intention is dropped"
    );
}

/// Ammunition must match the bow's **grade** — a B-grade arrow is not picked up
/// for a no-grade bow (`findArrowForBow`'s crystal-type test).
#[test]
fn ammunition_must_match_the_bow_grade() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, WRONG_GRADE_ARROW);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    assert_eq!(
        arrow_count(&world, WRONG_GRADE_ARROW),
        10,
        "the wrong-grade stack is untouched"
    );
    let pkts = drain(&mut out);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_HAVE_RUN_OUT_OF_ARROWS),
        "and the shot is refused as if there were none"
    );
}

/// The match is on `getCrystalTypePlus()`: an S84 bow shoots S-grade arrows,
/// the only S ammunition there is.
#[test]
fn a_top_grade_bow_takes_its_base_grade_arrows() {
    let (mut world, _db, _l) = bow_world();
    let mut bow = world.data.item_data.get(BOW_ID).unwrap().clone();
    bow.crystal_type = CrystalType::S84;
    world.data.item_data.insert_for_test(bow);
    let mut arrow = world.data.item_data.get(ARROW_ID).unwrap().clone();
    arrow.crystal_type = CrystalType::S;
    world.data.item_data.insert_for_test(arrow);
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW_ID, WeaponType::Bow);
    let _out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);

    shoot(&mut world, NPC_OID);

    assert_eq!(arrow_count(&world, ARROW_ID), 9, "an S arrow was spent");
}

/// Too little MP refuses the shot without spending an arrow.
#[test]
fn not_enough_mp_refuses_the_shot() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&ARCHER)
        .unwrap()
        .cur_mp = 0.0;
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    assert_eq!(
        arrow_count(&world, ARROW_ID),
        10,
        "no arrow spent when the shot is refused"
    );
    let pkts = drain(&mut out);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::NOT_ENOUGH_MP),
        "the player is told they lack MP"
    );
}

/// A melee weapon is untouched by any of this — no ammunition, no reload.
#[test]
fn melee_attacks_are_unaffected() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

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
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 1, INFINITE_ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    for _ in 0..3 {
        shoot(&mut world, NPC_OID);
        world.objects.remove_component::<RangedReload>(&ARCHER);
    }

    assert_eq!(
        arrow_count(&world, INFINITE_ARROW_ID),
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

/// Every shot tells the client the stack shrank (Java's per-shot
/// `InventoryUpdate` from `updateItemCountNoDbUpdate`), or the quiver counts
/// down only when something else happens to resend the item list.
#[test]
fn each_shot_sends_the_client_an_inventory_update() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    let pkts = drain(&mut out);
    assert!(
        pkts.iter().any(|p| p[0] == 0x21), // InventoryUpdate
        "an InventoryUpdate follows the shot"
    );
}

/// The **last** arrow frees the left hand: Java's `left == 0` branch destroys
/// the stack, and `Inventory.removeItem` unequips the empty quiver.
#[test]
fn the_last_arrow_unequips_the_empty_quiver() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 1, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    assert_eq!(arrow_count(&world, ARROW_ID), 0, "the last arrow is spent");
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

/// **A bow swings on Java's `154` weapon mod, a sword on `77`** — the term
/// `calcAutoAttackDamage` picks from `weapon.getItemType().isRanged()`, and
/// the one the port had been leaving at the melee value. Against the same
/// target with the same pAtk, the arrow lands for twice the sword's hit.
#[test]
fn a_bow_hits_for_twice_the_melee_coefficient() {
    /// The **mean** damage of `tries` swings, misses included as the zeroes
    /// they are.
    ///
    /// Three rolls sit between a swing and its number, and none can be
    /// switched off from here: Java caps the hit chance at 98 %
    /// (`clamp(200, 980)`), so a swing can always miss; crits fire off the
    /// character's own rate; and the ±10 % random spread applies to every hit.
    /// Re-equipping recomputes the character's stats, which puts all three
    /// back however they were zeroed. Averaging is what turns that into a
    /// measurement — the effect under test is a **factor of two**, an order of
    /// magnitude above the noise.
    fn mean_damage(world: &mut World, attacker: i32, target: i32, tries: usize) -> f64 {
        let mut total = 0.0;
        for _ in 0..tries {
            total += swing(world, attacker, target);
            advance_ticks(world, 200);
        }
        total / tries as f64
    }

    /// One swing's damage, read off the target's HP.
    fn swing(world: &mut World, attacker: i32, target: i32) -> f64 {
        let before = world
            .objects
            .get_component::<Vitals>(&target)
            .expect("target")
            .cur_hp;
        combat::do_auto_attack(world, attacker, target);
        // The swing lands on the scheduled `AttackHit`, not on the call.
        advance_ticks(world, 60);
        let after = world
            .objects
            .get_component::<Vitals>(&target)
            .expect("target")
            .cur_hp;
        before - after
    }

    let (mut world, _db, _l) = bow_world();
    let _out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    // Enough arrows for the whole sample — a dry quiver reads as zero
    // damage and would drag the mean down instead of the weapon mod.
    arm_archer(&mut world, 500, ARROW_ID);
    // The two hits must differ only by the weapon mod. Note this does *not*
    // buy "no miss" — see the helper; the mean over 60 swings below is what
    // absorbs the 2 % the formula will not give up.
    pin_swing_damage(&mut world, ARCHER);
    // A target each, so the second swing is not measured against a mob the
    // first one left mid-AI — and both need enough HP to survive the hit, or
    // the "damage" measured is just their health bar running out.
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 40, 0, 0);
    for oid in [NPC_OID, NPC_OID + 1] {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&oid)
            .expect("target");
        v.max_hp = 1_000_000;
        v.cur_hp = 1_000_000.0;
        // Struck targets think in the blow and would fight the archer to
        // death over 120 swings; with the core AI off they only take hits.
        world
            .objects
            .add_components(&oid, model::components::combat::CoreAiDisabled);
    }

    let ranged = mean_damage(&mut world, ARCHER, NPC_OID, 60);
    assert!(ranged > 0.0, "the shot landed");

    // Same archer, same pAtk, sword in hand. The reload/attack-end gates are
    // per-swing, so let them lapse first.
    advance_ticks(&mut world, 200);
    unequip_bow(&mut world);
    let melee = mean_damage(&mut world, ARCHER, NPC_OID + 1, 60);
    assert!(melee > 0.0, "the swing landed");

    // The formula's factor is exactly 154/77 = 2, and
    // `the_ranged_weapon_mod_doubles_and_its_crit_splits` in the parity sweep
    // pins it to the digit. What this test can show is that the term reaches
    // the **game**: through the real swing path the archer also pays MP per
    // shot, spends arrows and waits out a reload beat, so some samples are
    // zero and the observed ratio sits below the formula's. A materially
    // heavier bow is the wiring being live; before the fix this ratio was 1.
    let ratio = ranged / melee;
    assert!(
        ratio > 1.4,
        "a bow should hit materially harder than the same character's sword \
         (154 vs 77), got {ratio} ({ranged} vs {melee})"
    );
}

/// Take the bow off so the same character swings bare-handed-ish: the weapon
/// slot decides `isRanged`, and pAtk is unchanged because these fixtures carry
/// their attack on the character, not the weapon.
fn unequip_bow(world: &mut World) {
    let bow_oid = world
        .objects
        .get_component::<Inventory>(&ARCHER)
        .expect("inventory")
        .paperdoll_object_id(PaperdollSlot::RHand);
    if bow_oid != 0 {
        world
            .objects
            .get_component_mut::<Inventory>(&ARCHER)
            .expect("inventory")
            .unequip_item(bow_oid);
    }
}

/// An NPC archer (`<attack type="BOW">`) runs the reload like anyone else
/// (`_disableRangedAttackEndTime`, `900000 / pAtkSpd`): past its swing but
/// inside the reload it does not swing again. Only ammunition and MP are
/// player-only.
#[test]
fn an_npc_archer_waits_out_its_reload() {
    use crate::model::components::combat::AttackState;
    let (mut world, _db, _l) = bow_world();
    let _out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let mut t = world.data.npc_data.get(20001).unwrap().clone();
    t.rhand = BOW_ID;
    // `getAttackType` reads the template's base type, never the held bow.
    t.base_attack_type = "BOW".into();
    world.data.npc_data.insert_for_test(t);

    combat::do_auto_attack(&mut world, NPC_OID, ARCHER);
    let ready_at = world
        .objects
        .get_component::<RangedReload>(&NPC_OID)
        .expect("the NPC's shot armed a reload")
        .ready_at_tick;
    let swing_end = world
        .objects
        .get_component::<AttackState>(&NPC_OID)
        .unwrap()
        .attack_end_tick;
    assert!(ready_at > swing_end, "the reload outlasts the swing");

    world.tick = swing_end;
    combat::do_auto_attack(&mut world, NPC_OID, ARCHER);
    assert_eq!(
        world
            .objects
            .get_component::<AttackState>(&NPC_OID)
            .unwrap()
            .attack_end_tick,
        swing_end,
        "no new swing inside the reload"
    );
}

/// NOT_ENOUGH_MP re-thinks after Java's 1000 ms, so the attack loop sends the
/// message once per second rather than every tick.
#[test]
fn not_enough_mp_is_not_repeated_every_tick() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 10, ARROW_ID);
    // The bow's reach, which the intent loop reads (the test template has
    // no weapon range of its own).
    world
        .objects
        .get_component_mut::<crate::model::components::stats::CombatStats>(&ARCHER)
        .unwrap()
        .atk_range = 500;
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&ARCHER)
        .unwrap()
        .cur_mp = 0.0;
    handle_action(&mut world, CID, &action_body(NPC_OID, 0));
    drain(&mut out);

    handle_attack_request(&mut world, CID, &attack_request_body(NPC_OID));
    advance_world(&mut world, 5);
    let pk = drain(&mut out);
    let refusals = pk
        .iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::NOT_ENOUGH_MP
        })
        .count();
    assert_eq!(refusals, 1, "one refusal in half a second");
}

/// `onHitTimeNotDual`: an arrow whose target has gone out of sight by the
/// time it lands does nothing — the shooter is told it missed.
#[test]
fn an_arrow_into_a_wall_misses() {
    let (mut world, _db, _l) = bow_world();
    install_wall_region(&mut world);
    let mut out = ingame_caster(&mut world, CID, ARCHER, 8, 8);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 328, 8, 0);
    let before = nvit(&world, NPC_OID).cur_hp;
    drain(&mut out);

    combat::handle_attack_hit(&mut world, ARCHER, NPC_OID, 50, false, false, 0);
    assert_eq!(nvit(&world, NPC_OID).cur_hp, before, "nothing lands");
    assert!(
        drain(&mut out)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_HAVE_MISSED)
    );
}
