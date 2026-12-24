//! Multi-hit melee swings (G20): dual-weapon split hits and the polearm sweep.

use super::*;

use crate::data::item_data::kinds::{CrystalType, EtcItemType, ItemKind, WeaponType};
use crate::data::item_data::template::ItemTemplate;
use crate::model::inventory::Inventory;
use crate::model::stats::Stat;

pub(super) const ATTACKER: i32 = 2001;
pub(super) const CID: u32 = 1;
const DUAL_ID: i32 = 8200;
const POLE_ID: i32 = 8201;
pub(super) const SWORD_ID: i32 = 8202;

fn weapon_template(item_id: i32, name: &str, radius: i32, angle: i32) -> ItemTemplate {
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
        kind: ItemKind::Weapon,
        crystal_type: CrystalType::None,
        blessed: false,
        is_dragon_weapon: false,
        crystal_count: 0,
        attack_radius: radius,
        attack_angle: angle,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        reduced_soulshot: 0,
        reduced_soulshot_chance: 0,
        body_part: crate::data::item_data::SLOT_LR_HAND,
        weight: 0,
        is_stackable: false,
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

pub(super) fn melee_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    // Real geometry: a polearm reaches 66 with a 120° arc; a sword 40/120.
    world
        .data
        .item_data
        .insert_for_test(weapon_template(DUAL_ID, "Test Duals", 40, 120));
    world
        .data
        .item_data
        .set_weapon_type_for_test(DUAL_ID, WeaponType::Dual);
    world
        .data
        .item_data
        .insert_for_test(weapon_template(POLE_ID, "Test Polearm", 66, 120));
    world
        .data
        .item_data
        .set_weapon_type_for_test(POLE_ID, WeaponType::Pole);
    world
        .data
        .item_data
        .insert_for_test(weapon_template(SWORD_ID, "Test Sword", 40, 120));
    world
        .data
        .item_data
        .set_weapon_type_for_test(SWORD_ID, WeaponType::Sword);
    (world, db, l)
}

pub(super) fn equip(world: &mut World, item_id: i32) {
    let obj_id = 0x5100_0000 + item_id;
    let World { objects, data, .. } = world;
    let inv = objects
        .get_component_mut::<Inventory>(&ATTACKER)
        .expect("inventory");
    inv.add_item(&data.item_data, obj_id, item_id, 1);
    inv.equip_item(
        &data.item_data,
        obj_id,
        crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
}

/// Grant Polearm Mastery's `ATTACK_COUNT_MAX` bonus directly (skill 216 is
/// `HitNumber` amount 5 → 4 extra targets beyond the base 1).
fn grant_hit_number(world: &mut World, extra: f64) {
    set_add_modifier(world, ATTACKER, Stat::AttackCountMax, extra);
}

/// The hits carried by the Attack packet: `(target_id, damage)`, first inline
/// then the additional-hit block.
fn attack_hits(pkts: &[Vec<u8>]) -> Vec<(i32, i32)> {
    let pkt = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::ATTACK)
        .expect("Attack packet");
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    let _attacker = r.read_i32().unwrap();
    let first_target = r.read_i32().unwrap();
    let _ss_substitute = r.read_i32().unwrap();
    let first_damage = r.read_i32().unwrap();
    let _flags = r.read_i32().unwrap();
    let _grade = r.read_i32().unwrap();
    let (_x, _y, _z) = (
        r.read_i32().unwrap(),
        r.read_i32().unwrap(),
        r.read_i32().unwrap(),
    );
    let extra = r.read_i16().unwrap();
    let mut out = vec![(first_target, first_damage)];
    for _ in 0..extra {
        let t = r.read_i32().unwrap();
        let d = r.read_i32().unwrap();
        let _f = r.read_i32().unwrap();
        let _g = r.read_i32().unwrap();
        out.push((t, d));
    }
    out
}

// ---------------------------------------------------------------------------

/// A **dual** weapon strikes the main target twice, each hit at half damage
/// and **independently rolled** (Java calls `generateHit` twice): pin one
/// crit and one plain hit through the forced-roll tape — under the old
/// shared-roll shape the two damages could never differ.
#[test]
fn dual_weapon_strikes_twice_with_independent_rolls() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, DUAL_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    // Per hit: miss(1000), crit(100), random-damage (the mob holds no
    // shield, so no shield roll). Hit 1 crits (roll 0), hit 2 doesn't (roll
    // 99); everything else identical.
    world.force_rolls([0, 0, 0, 0, 99, 0]);
    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    world.clear_forced_rolls();
    let hits = attack_hits(&drain(&mut out));

    assert_eq!(hits.len(), 2, "a dual swing carries two hits: {hits:?}");
    assert!(
        hits.iter().all(|(t, _)| *t == NPC_OID),
        "both land on the main target"
    );
    assert!(
        hits[0].1 > hits[1].1,
        "hit 1 crit, hit 2 didn't — the rolls are independent: {hits:?}"
    );
    assert!(hits[1].1 > 0, "the plain half still lands");
}

/// A single-handed weapon still swings once.
#[test]
fn single_weapon_strikes_once() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, SWORD_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    assert_eq!(attack_hits(&drain(&mut out)).len(), 1);
}

/// Without Polearm Mastery a polearm hits only its target — the sweep is gated
/// on `ATTACK_COUNT_MAX`, not on the weapon type.
#[test]
fn polearm_without_mastery_hits_one_target() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 50, 0, 0);
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    assert_eq!(
        attack_hits(&drain(&mut out)).len(),
        1,
        "no mastery, no sweep"
    );
}

/// **With** mastery the polearm sweeps neighbours inside its radius and arc —
/// the G20 gate line "a polearm hits a line".
#[test]
fn polearm_with_mastery_sweeps_neighbours() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    grant_hit_number(&mut world, 4.0); // 1 base + 4 extra = 5, like skill 216

    // Two mobs straight ahead inside the 66 radius, one far outside it.
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 55, 0, 0);
    add_test_npc(&mut world, NPC_OID + 2, 20001, "Monster", 5, 900, 0, 0);
    // Face them (heading 0 = +x).
    world
        .objects
        .get_component_mut::<Position>(&ATTACKER)
        .unwrap()
        .heading = 0;
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    let hits = attack_hits(&drain(&mut out));
    let targets: Vec<i32> = hits.iter().map(|(t, _)| *t).collect();

    assert!(targets.contains(&NPC_OID), "the main target is hit");
    assert!(
        targets.contains(&(NPC_OID + 1)),
        "the neighbour in the arc is swept: {targets:?}"
    );
    assert!(
        !targets.contains(&(NPC_OID + 2)),
        "the distant mob is not: {targets:?}"
    );
}

/// Each swept target gets a `generateHit` of its own: the main target's hit
/// lands while the neighbour's own miss roll misses — the extra hit no longer
/// copies the main one.
#[test]
fn each_swept_target_rolls_its_own_hit() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    grant_hit_number(&mut world, 1.0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 55, 0, 0);
    world
        .objects
        .get_component_mut::<Position>(&ATTACKER)
        .unwrap()
        .heading = 0;
    drain(&mut out);

    // Main: lands (0), no crit (99), random 0 (no shield, no shield roll).
    // Neighbour: its miss roll (999) misses.
    world.force_rolls([0, 99, 0, 999]);
    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    world.clear_forced_rolls();
    let hits = attack_hits(&drain(&mut out));
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert_eq!(hits[0].0, NPC_OID);
    assert!(hits[0].1 > 0, "the main hit lands: {hits:?}");
    assert_eq!(hits[1], (NPC_OID + 1, 0), "the neighbour's own roll missed");
}

/// The sweep is capped by `ATTACK_COUNT_MAX` — one extra target means two hits
/// total, however many neighbours are in reach.
#[test]
fn sweep_is_capped_by_attack_count() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    grant_hit_number(&mut world, 1.0); // 1 base + 1 extra = 2

    for i in 0..4 {
        add_test_npc(
            &mut world,
            NPC_OID + i,
            20001,
            "Monster",
            5,
            30 + i * 5,
            0,
            0,
        );
    }
    world
        .objects
        .get_component_mut::<Position>(&ATTACKER)
        .unwrap()
        .heading = 0;
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    assert_eq!(
        attack_hits(&drain(&mut out)).len(),
        2,
        "capped at the base + one extra"
    );
}

/// A creature behind the attacker is outside the arc and is not swept up.
#[test]
fn sweep_respects_the_attack_angle() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    grant_hit_number(&mut world, 4.0);

    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0); // ahead (+x)
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, -40, 0, 0); // directly behind
    world
        .objects
        .get_component_mut::<Position>(&ATTACKER)
        .unwrap()
        .heading = 0; // facing +x
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    let targets: Vec<i32> = attack_hits(&drain(&mut out))
        .iter()
        .map(|(t, _)| *t)
        .collect();
    assert!(
        !targets.contains(&(NPC_OID + 1)),
        "a mob 180° behind is outside the 120° arc: {targets:?}"
    );
}

/// **Focus Attack (317)** is a *trade*: accuracy and crit damage in exchange
/// for giving up the sweep. Its two stat halves landed through the effect
/// registry long before the sweep gate did, so until G34 S4 the toggle was a
/// pure bonus with no cost at all — the thing it exists to trade away was
/// still happening.
#[test]
fn focus_attack_gives_up_the_polearm_sweep() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    grant_hit_number(&mut world, 4.0);

    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 55, 0, 0);
    world
        .objects
        .get_component_mut::<Position>(&ATTACKER)
        .unwrap()
        .heading = 0;

    // Focus Attack up: `PHYSICAL_POLEARM_TARGET_SINGLE` above 0.
    set_add_modifier(&mut world, ATTACKER, Stat::PhysicalPolearmTargetSingle, 1.0);
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    let hits = attack_hits(&drain(&mut out));
    let targets: Vec<i32> = hits.iter().map(|(t, _)| *t).collect();

    assert!(targets.contains(&NPC_OID), "the main target is still hit");
    assert!(
        !targets.contains(&(NPC_OID + 1)),
        "but the neighbour is not swept — that is the whole cost: {targets:?}"
    );
}

/// Java `doAutoAttack`: `!isPlayable() && isAttackDisabled()` refuses an NPC
/// still mid-swing (`isAttackingNow()`). The guard AI thinks on every event,
/// so without it a guard fighting a monster re-swung several times a tick —
/// one `Attack` broadcast per call, the client restarting the animation each.
#[test]
fn npc_mid_swing_does_not_swing_again() {
    const GUARD: i32 = 0x4000_0100;
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    add_test_npc(&mut world, GUARD, 20001, "Guard", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    drain(&mut out);

    let swings = |out: &mut _| {
        drain(out)
            .iter()
            .filter(|p| {
                p[0] == server_packets::opcodes::ATTACK
                    && i32::from_le_bytes(p[1..5].try_into().unwrap()) == GUARD
            })
            .count()
    };
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    assert_eq!(swings(&mut out), 1, "one swing while the first is running");

    let end = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&GUARD)
        .expect("swing state")
        .attack_end_tick;
    world.tick = end;
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    assert_eq!(swings(&mut out), 1, "the next swing once it ended");
}

/// Round 8: `Creature.doAttack` refuses a non-GM swing with an
/// `isAttackWeapon="false"` weapon (the flags, the corroded rods): the
/// fishing-rod line for a rod, "That weapon cannot perform any attacks."
/// otherwise — no Attack packet.
#[test]
fn a_non_attack_weapon_cannot_swing() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    world
        .data
        .item_data
        .insert_side_flags_for_test(SWORD_ID, false, false, None);
    equip(&mut world, SWORD_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    let pkts = drain(&mut out);
    assert!(pkts.iter().all(|p| p[0] != server_packets::opcodes::ATTACK));
    assert_eq!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS]
    );

    world
        .data
        .item_data
        .set_weapon_type_for_test(SWORD_ID, WeaponType::FishingRod);
    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    assert_eq!(
        ids_after_opcode(&drain(&mut out), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_LOOK_ODDLY_AT_THE_FISHING_POLE_IN_DISBELIEF_AND_REALIZE_THAT_YOU_CAN_T_ATTACK_ANYTHING_WITH_THIS]
    );
}

/// Round 8: `SkillCaster.checkUseConditions` — a non-GM holding a
/// `useWeaponSkillsOnly="true"` weapon may cast only its NORMAL item skills;
/// one with no `<skills>` at all (Java's null list) gates nothing.
#[test]
fn a_weapon_skills_only_weapon_refuses_other_skills() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    world
        .data
        .item_data
        .insert_side_flags_for_test(SWORD_ID, true, true, None);
    equip(&mut world, SWORD_ID);
    crate::game_loop::combat::target::set_ref(&mut world, ATTACKER, Some(ATTACKER));
    let casting = |world: &World| {
        world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&ATTACKER)
    };

    // No `<skills>` on the weapon: the cast starts.
    crate::game_loop::skills::cast::use_magic(&mut world, CID, ATTACKER, 1068, false, false);
    assert!(casting(&world), "a weapon without skills gates nothing");
    crate::game_loop::skills::cast::stop_casting(&mut world, ATTACKER);

    let mut flagged = weapon_template(SWORD_ID, "Test Sword", 40, 120);
    flagged.item_skills = vec![(3000, 1)];
    world.data.item_data.insert_for_test(flagged);
    drain(&mut out);
    crate::game_loop::skills::cast::use_magic(&mut world, CID, ATTACKER, 1068, false, false);
    assert!(!casting(&world), "only the weapon's own skill may be cast");
    assert_eq!(
        ids_after_opcode(&drain(&mut out), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::THAT_WEAPON_CANNOT_USE_ANY_OTHER_SKILL_EXCEPT_THE_WEAPON_S_SKILL]
    );
}
