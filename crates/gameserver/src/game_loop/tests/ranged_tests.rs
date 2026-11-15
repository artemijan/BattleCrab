//! Bow, crossbow and pistol attacks (G20, E7): ammunition, MP upkeep and the
//! reload delay.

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
const PISTOLS_ID: i32 = 8104;
const ORB_ID: i32 = 8105;

fn template(item_id: i32, name: &str, kind: ItemKind, body_part: i64) -> ItemTemplate {
    ItemTemplate {
        allow_self_resurrection: false,
        attributes: Default::default(),
        additional_name: String::new(),
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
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
        immortality_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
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
        etc_item_type: EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        gear_score: 0,
        is_magic_weapon: false,
        is_appearanceable: false,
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

    let mut pistols = template(
        PISTOLS_ID,
        "Test Pistols",
        ItemKind::Weapon,
        crate::data::item_data::SLOT_LR_HAND,
    );
    pistols.mp_consume = 1;
    world.data.item_data.insert_for_test(pistols);
    world
        .data
        .item_data
        .set_weapon_type_for_test(PISTOLS_ID, WeaponType::Pistols);
    let mut orb = template(ORB_ID, "Test Orb", ItemKind::Etc, 0);
    orb.etc_item_type = EtcItemType::ElementalOrb;
    orb.is_infinite = true;
    world.data.item_data.insert_for_test(orb);

    (world, db, l)
}

/// Equip the bow and give `arrows` of `arrow_id`.
fn arm_archer(world: &mut World, arrows: i64, arrow_id: i32) {
    arm_with(world, BOW_ID, arrows, arrow_id);
}

/// Equip `weapon_id` and give `count` of `ammo_id`.
fn arm_with(world: &mut World, weapon_id: i32, count: i64, ammo_id: i32) {
    let bow_obj = give(world, ARCHER, weapon_id, 1);
    // Disjoint-field split, the same one the equip paths use.
    let (data, objects) = (&world.data, &mut world.objects);
    if let Some(inv) = objects.get_component_mut::<Inventory>(&ARCHER) {
        inv.equip_item(
            &data.item_data,
            bow_obj,
            crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    if count > 0 {
        give(world, ARCHER, ammo_id, count);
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

/// A bow shot finds a matching arrow in the bag, spends one, and costs MP —
/// **the G20 gate line "a bow attack consumes an arrow"**. Essence never
/// equips the arrows.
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
    let lhand = world
        .objects
        .get_component::<Inventory>(&ARCHER)
        .unwrap()
        .paperdoll_item_id(PaperdollSlot::LHand);
    assert_eq!(lhand, 0, "the arrows stay in the bag");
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

/// The **last** arrow destroys the stack, and the client is told it is gone.
#[test]
fn the_last_arrow_is_destroyed() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_archer(&mut world, 1, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    assert_eq!(arrow_count(&world, ARROW_ID), 0, "the last arrow is spent");
    assert!(
        world
            .objects
            .get_component::<Inventory>(&ARCHER)
            .is_some_and(|inv| inv.first_of_item(ARROW_ID).is_none()),
        "and the stack is gone"
    );
    assert!(
        drain(&mut out).iter().any(|p| p[0] == 0x21),
        "an InventoryUpdate names it"
    );
}

/// Pistols need an elemental orb of their grade: without one the shot is
/// refused with the orb message; with one it fires, costs MP and arms the
/// reload, but spends nothing and shows no gauge.
#[test]
fn pistols_need_an_orb_and_never_spend_it() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    arm_with(&mut world, PISTOLS_ID, 0, ORB_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    drain(&mut out);

    shoot(&mut world, NPC_OID);
    let pkts = drain(&mut out);
    assert!(pkts.iter().any(|p| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && sm_id(p)
                == server_packets::sm_ids::YOU_CANNOT_ATTACK_BECAUSE_YOU_DON_T_HAVE_AN_ELEMENTAL_ORB
    }));
    assert!(!world.objects.has_component::<RangedReload>(&ARCHER));

    give(&mut world, ARCHER, ORB_ID, 1);
    let mp_before = pvit(&world, ARCHER).cur_mp;
    shoot(&mut world, NPC_OID);
    assert_eq!(arrow_count(&world, ORB_ID), 1, "the orb is not spent");
    assert!(pvit(&world, ARCHER).cur_mp < mp_before, "the shot cost MP");
    assert!(world.objects.has_component::<RangedReload>(&ARCHER));
    assert!(
        !drain(&mut out)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SETUP_GAUGE),
        "no reload gauge"
    );
}

/// `CHEAPSHOT` (Silent Mind 946, a passive) makes the shot free.
#[test]
fn a_cheap_shot_costs_no_mp() {
    use crate::model::skill::Skill;
    use crate::model::skill::effects::SkillEffect;
    let (mut world, _db, _l) = bow_world();
    world.data.skill_data.insert_for_test(Skill {
        id: 946,
        level: 1,
        operate_type: crate::model::skill::target::OperateType::Passive,
        effects: vec![SkillEffect::CheapShot],
        ..Default::default()
    });
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&ARCHER)
        .unwrap()
        .0
        .insert(946, 1);
    arm_archer(&mut world, 10, ARROW_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
    let mp_before = pvit(&world, ARCHER).cur_mp;
    drain(&mut out);

    shoot(&mut world, NPC_OID);

    assert_eq!(arrow_count(&world, ARROW_ID), 9, "the arrow is still spent");
    assert_eq!(pvit(&world, ARCHER).cur_mp, mp_before, "but no MP");
}

/// `EnterWorld`'s old-ammunition check takes a quiver an older save left in
/// the left hand off again.
#[test]
fn an_old_saves_quiver_comes_off_at_enter_world() {
    let (mut world, _db, _l) = bow_world();
    let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
    let arrows = give(&mut world, ARCHER, ARROW_ID, 10);
    world
        .objects
        .get_component_mut::<Inventory>(&ARCHER)
        .unwrap()
        .seat_for_test(PaperdollSlot::LHand, arrows);
    drain(&mut out);

    combat::ranged::unequip_old_ammunition(&mut world, CID, ARCHER);

    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&ARCHER)
            .unwrap()
            .paperdoll_object_id(PaperdollSlot::LHand),
        0
    );
    assert_eq!(arrow_count(&world, ARROW_ID), 10);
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

/// `calcAtkBreak`'s `ALT_GAME_CANCEL_BOW` branch: with `AltGameCancelByHit =
/// bow` a hit on an archer mid-shot (roll pinned low) aborts the swing and says so; with the default `cast` it does not.
#[test]
fn a_hit_breaks_an_archers_shot_only_with_cancel_by_hit_bow() {
    let broken = |bow: bool| -> bool {
        let (mut world, _db, _l) = bow_world();
        world.cfg.character.alt_game_cancel_bow = bow;
        let mut out = ingame_caster(&mut world, CID, ARCHER, 0, 0);
        arm_archer(&mut world, 10, ARROW_ID);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 300, 0, 0);
        shoot(&mut world, NPC_OID);
        drain(&mut out);
        let seq_before = world
            .objects
            .get_component::<crate::model::components::combat::AttackState>(&ARCHER)
            .unwrap()
            .swing_seq;
        // Roll 0 always lands under the break rate (>= 1).
        world.force_roll(0);
        combat::player_receive_damage(&mut world, ARCHER, NPC_OID, 10.0);
        let seq_after = world
            .objects
            .get_component::<crate::model::components::combat::AttackState>(&ARCHER)
            .map(|s| s.swing_seq);
        let _ = drain(&mut out);
        seq_after != Some(seq_before)
    };
    assert!(broken(true), "bow mode breaks the shot");
    assert!(!broken(false), "cast mode leaves the shot alone");
}
